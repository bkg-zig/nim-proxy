//! Background model prober.
//!
//! When `router.model_probe_enabled` is true, this task wakes up every
//! `model_probe_interval_seconds` and:
//!
//! 1. Fetches `/v1/models` from the upstream to get the current model list.
//! 2. Sends a minimal chat-completion probe to every model concurrently.
//! 3. Collects all models that responded successfully (2xx).
//! 4. Writes the responsive models back into `StoredConfig.router.models`
//!    (one entry per responsive model, route_key = model_id, description =
//!    "auto-probed") and rebuilds the semantic router atomically.
//!
//! The probe never removes manually configured models — it only adds new
//! ones and marks existing auto-probed entries as still alive.  Manually
//! configured entries (description ≠ "auto-probed") are preserved verbatim.
//!
//! Invariant: a failed probe cycle leaves the route table unchanged.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use crate::config::ModelEntry;
use crate::AppState;

#[derive(Debug, Default)]
pub struct ProbeState {
    pub running: AtomicBool,
    pub cycles_total: AtomicU64,
    pub discovered: AtomicU64,
    pub probed: AtomicU64,
    pub responsive: AtomicU64,
    pub failed: AtomicU64,
    pub last_started: AtomicU64,
    pub last_completed: AtomicU64,
    pub last_duration_ms: AtomicU64,
    pub last_error: std::sync::Mutex<Option<String>>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProbeSnapshot {
    pub running: bool,
    pub cycles_total: u64,
    pub discovered: u64,
    pub probed: u64,
    pub responsive: u64,
    pub failed: u64,
    pub last_started: u64,
    pub last_completed: u64,
    pub last_duration_ms: u64,
    pub last_error: Option<String>,
}

impl ProbeState {
    pub fn snapshot(&self) -> ProbeSnapshot {
        ProbeSnapshot {
            running: self.running.load(Ordering::Relaxed),
            cycles_total: self.cycles_total.load(Ordering::Relaxed),
            discovered: self.discovered.load(Ordering::Relaxed),
            probed: self.probed.load(Ordering::Relaxed),
            responsive: self.responsive.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
            last_started: self.last_started.load(Ordering::Relaxed),
            last_completed: self.last_completed.load(Ordering::Relaxed),
            last_duration_ms: self.last_duration_ms.load(Ordering::Relaxed),
            last_error: self.last_error.lock().unwrap().clone(),
        }
    }
}

/// Spawn the background prober task.  Returns a `watch::Sender<bool>` that
/// can be used to signal shutdown (send `true`).
pub fn spawn(state: Arc<AppState>) -> watch::Sender<bool> {
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    tokio::spawn(run(state, shutdown_rx));
    shutdown_tx
}

async fn run(state: Arc<AppState>, mut shutdown_rx: watch::Receiver<bool>) {
    loop {
        // Read current probe config without holding any lock across await.
        let (enabled, interval_secs, prompt, timeout_secs) = {
            let store = state.store.lock().unwrap();
            let r = &store.router;
            (
                r.model_probe_enabled,
                r.model_probe_interval_seconds.max(60), // floor at 60 s
                r.model_probe_prompt.clone(),
                r.model_probe_timeout_seconds.max(5),
            )
        };

        if enabled {
            probe_once(&state, &prompt, timeout_secs).await;
        }
        // Sleep until the next cycle, but wake immediately on shutdown.
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(interval_secs)) => {}
            _ = state.model_probe_wake.notified() => {}
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        }
    }
    tracing::debug!("[ModelProber] task stopped");
}

/// Run one full probe cycle: discover → probe each → update route table.
async fn probe_once(state: &AppState, prompt: &str, timeout_secs: u64) {
    let started = std::time::Instant::now();
    let unix_started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    state.model_probe.running.store(true, Ordering::Relaxed);
    state
        .model_probe
        .last_started
        .store(unix_started, Ordering::Relaxed);
    metrics::gauge!("nimproxy_model_probe_running").set(1.0);

    // 1. Discover models from upstream.
    let model_ids = {
        let maybe_router = state.semantic_router.read().unwrap().clone();
        match maybe_router {
            Some(ref router) => router.discover_models().await,
            None => {
                // No router — use the raw HTTP client directly.
                discover_models_direct(state).await
            }
        }
    };

    if model_ids.is_empty() {
        let message = "no models discovered".to_string();
        *state.model_probe.last_error.lock().unwrap() = Some(message.clone());
        metrics::counter!("nimproxy_model_probe_failures_total", "reason" => "discovery")
            .increment(1);
        finish_cycle(state, started);
        tracing::warn!("[ModelProber] /v1/models returned no models — skipping probe cycle");
        return;
    }
    state
        .model_probe
        .discovered
        .store(model_ids.len() as u64, Ordering::Relaxed);
    metrics::gauge!("nimproxy_model_probe_discovered_models").set(model_ids.len() as f64);
    tracing::info!(
        "[ModelProber] probing {} models: {}",
        model_ids.len(),
        model_ids.join(", ")
    );

    // 2. Probe each model concurrently.
    let key = pick_key(state);
    if key.is_empty() {
        let message = "no API key available".to_string();
        *state.model_probe.last_error.lock().unwrap() = Some(message.clone());
        metrics::counter!("nimproxy_model_probe_failures_total", "reason" => "no_key").increment(1);
        finish_cycle(state, started);
        tracing::warn!("[ModelProber] no API key available — skipping probe cycle");
        return;
    }

    let timeout = Duration::from_secs(timeout_secs);
    let responsive = probe_all(state, &model_ids, &key, prompt, timeout).await;
    state
        .model_probe
        .probed
        .store(model_ids.len() as u64, Ordering::Relaxed);
    state
        .model_probe
        .responsive
        .store(responsive.len() as u64, Ordering::Relaxed);
    state.model_probe.failed.store(
        model_ids.len().saturating_sub(responsive.len()) as u64,
        Ordering::Relaxed,
    );
    metrics::gauge!("nimproxy_model_probe_probed_models").set(model_ids.len() as f64);
    metrics::gauge!("nimproxy_model_probe_responsive_models").set(responsive.len() as f64);
    metrics::gauge!("nimproxy_model_probe_failed_models")
        .set(model_ids.len().saturating_sub(responsive.len()) as f64);

    if responsive.is_empty() {
        *state.model_probe.last_error.lock().unwrap() = Some("no models responded".to_string());
        metrics::counter!("nimproxy_model_probe_failures_total", "reason" => "no_responsive_models").increment(1);
        finish_cycle(state, started);
        tracing::warn!("[ModelProber] no models responded — route table unchanged");
        return;
    }
    tracing::info!(
        "[ModelProber] {} / {} models responsive: {}",
        responsive.len(),
        model_ids.len(),
        responsive.join(", ")
    );

    // 3. Merge into route table and persist.
    update_route_table(state, &responsive).await;
    *state.model_probe.last_error.lock().unwrap() = None;
    metrics::counter!("nimproxy_model_probe_cycles_total").increment(1);
    finish_cycle(state, started);
}

fn finish_cycle(state: &AppState, started: std::time::Instant) {
    let duration_ms = started.elapsed().as_millis() as u64;
    let completed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    state
        .model_probe
        .last_completed
        .store(completed, Ordering::Relaxed);
    state
        .model_probe
        .last_duration_ms
        .store(duration_ms, Ordering::Relaxed);
    state
        .model_probe
        .cycles_total
        .fetch_add(1, Ordering::Relaxed);
    state.model_probe.running.store(false, Ordering::Relaxed);
    metrics::gauge!("nimproxy_model_probe_running").set(0.0);
    metrics::histogram!("nimproxy_model_probe_duration_seconds")
        .record(started.elapsed().as_secs_f64());
}

/// Probe all models sequentially with a small delay to avoid flooding upstream.
async fn probe_all(
    state: &AppState,
    model_ids: &[String],
    key: &str,
    prompt: &str,
    timeout: Duration,
) -> Vec<String> {
    let base_url = {
        let store = state.store.lock().unwrap();
        crate::config::normalize_base_url(&store.upstream.base_url)
    };

    let http = state.http.clone();
    let mut responsive = Vec::new();
    for id in model_ids {
        let ok = probe_model(&http, &base_url, id, key, prompt, timeout).await;
        if ok {
            responsive.push(id.clone());
        }
        // Gentle pacing: 300ms between probes to avoid rate limits and flooding.
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    responsive
}

/// Send a minimal chat-completion request to one model.
/// Returns `true` if the response was 2xx.
async fn probe_model(
    http: &reqwest::Client,
    base_url: &str,
    model_id: &str,
    key: &str,
    prompt: &str,
    timeout: Duration,
) -> bool {
    let body = serde_json::json!({
        "model": model_id,
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": 16,
        "temperature": 0,
        "stream": false
    });
    let Ok(body_bytes) = serde_json::to_vec(&body) else {
        return false;
    };
    let result = tokio::time::timeout(
        timeout,
        http.post(format!("{base_url}/v1/chat/completions"))
            .bearer_auth(key)
            .header("content-type", "application/json")
            .body(body_bytes)
            .send(),
    )
    .await;

    match result {
        Ok(Ok(resp)) => {
            let ok = resp.status().is_success();
            if !ok {
                tracing::debug!("[ModelProber] {} → HTTP {}", model_id, resp.status());
            }
            ok
        }
        Ok(Err(e)) => {
            tracing::debug!("[ModelProber] {} → connection error: {e}", model_id);
            false
        }
        Err(_) => {
            tracing::debug!("[ModelProber] {} → timeout", model_id);
            false
        }
    }
}

/// Fetch model IDs directly without a SemanticRouter (fallback path).
async fn discover_models_direct(state: &AppState) -> Vec<String> {
    let (base_url, key) = {
        let store = state.store.lock().unwrap();
        (
            crate::config::normalize_base_url(&store.upstream.base_url),
            store
                .upstream
                .nim_keys
                .iter()
                .find(|k| k.enabled)
                .map(|k| k.key.clone())
                .unwrap_or_default(),
        )
    };
    if key.is_empty() {
        return Vec::new();
    }
    let resp = match state
        .http
        .get(format!("{base_url}/v1/models"))
        .bearer_auth(&key)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        _ => return Vec::new(),
    };
    let raw = match resp.bytes().await {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    let json: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    json["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Pick the first active API key from the pool.
fn pick_key(state: &AppState) -> String {
    // First try lane stats, then fallback to first enabled NIM key from config store.
    if let Some(key) = state
        .pool
        .read()
        .unwrap()
        .lane_stats()
        .into_iter()
        .next()
        .map(|s| s.key)
    {
        if !key.is_empty() {
            return key;
        }
    }
    let store = state.store.lock().unwrap();
    store
        .upstream
        .nim_keys
        .iter()
        .find(|k| k.enabled)
        .map(|k| k.key.clone())
        .unwrap_or_default()
}

/// Merge `responsive` model IDs into the stored route table and persist.
///
/// - Auto-probed entries for responsive models are upserted.
/// - Manually configured entries (description ≠ "auto-probed") are untouched.
/// - Auto-probed entries for models that no longer respond are removed.
async fn update_route_table(state: &AppState, responsive: &[String]) {
    let mut store_guard = state.store.lock().unwrap();
    let current_models = store_guard.router.models.clone();

    // Preserve all manually configured entries.
    let mut new_models: Vec<ModelEntry> = current_models
        .into_iter()
        .filter(|m| m.description != "auto-probed")
        .collect();

    // Upsert one entry per responsive model.
    for model_id in responsive {
        // Skip if there's already a manual entry with this model_id.
        if new_models.iter().any(|m| &m.model_id == model_id) {
            continue;
        }
        new_models.push(ModelEntry {
            route_key: model_id.clone(),
            model_id: model_id.clone(),
            description: "auto-probed".into(),
        });
    }

    // No change — avoid a needless disk write.
    if new_models == store_guard.router.models {
        return;
    }

    let mut candidate = store_guard.clone();
    candidate.router.models = new_models;

    match crate::settings::commit(state, &mut store_guard, candidate) {
        Ok(()) => {
            let new_router = crate::build_router(&store_guard, &state.http, &state.pool);
            *state.semantic_router.write().unwrap() = new_router;
            tracing::info!(
                "[ModelProber] route table updated: {} responsive models",
                responsive.len()
            );
        }
        Err(e) => {
            tracing::warn!("[ModelProber] route table update failed: {e}");
        }
    }
}
