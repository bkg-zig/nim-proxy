//! Semantic classifier router.
//!
//! When enabled, every `/v1/chat/completions` request is inspected before it
//! enters the rate-limit queue:
//!
//! 1. **Vision short-circuit** — requests that carry image content are
//!    rewritten to `vision_model` immediately, skipping the classifier.
//! 2. **Cache hit** — the SHA-256 hash of the normalised prompt is looked up
//!    in an in-process TTL cache; a hit rewrites the model field and returns.
//! 3. **Parallel chunk classification** — the prompt is split into
//!    `chunk_size_chars`-sized pieces and all chunks are classified
//!    concurrently via `futures_util::future::join_all`. Results are
//!    aggregated by majority vote.
//! 4. **Validate & rewrite** — the winning route key is validated against the
//!    `route_index` (built once at construction from `RouterCfg::models`).
//!    An unknown key falls back to `fallback_model`.
//!
//! A disabled router is a zero-cost no-op: [`SemanticRouter::route`] returns
//! `None` immediately without touching the request body.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::future::join_all;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tracing::{debug, info, warn};

use crate::config::RouterCfg;

// ─── cache ────────────────────────────────────────────────────────────────────

struct CacheEntry {
    model_id: String,
    confidence: f64,
    created_at: Instant,
    /// Incremented on every hit for observability.
    hit_count: u64,
}

/// SHA-256-keyed TTL cache for routing decisions.
/// Protected by a `tokio::sync::Mutex` so it is safe across `.await` points.
struct PromptCache {
    store: HashMap<String, CacheEntry>,
    ttl: Duration,
    /// Cumulative ms saved by cache hits this session (for log output).
    saved_ms: f64,
    queries: u64,
    hits: u64,
}

impl PromptCache {
    fn new(ttl_seconds: u64) -> Self {
        Self {
            store: HashMap::new(),
            ttl: Duration::from_secs(ttl_seconds),
            saved_ms: 0.0,
            queries: 0,
            hits: 0,
        }
    }

    /// SHA-256 over the lowercase, whitespace-collapsed prompt.
    fn key(prompt: &str) -> String {
        let normalised = prompt
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let mut h = Sha256::new();
        h.update(normalised.as_bytes());
        format!("{:x}", h.finalize())
    }

    fn get(&mut self, key: &str) -> Option<&mut CacheEntry> {
        self.queries += 1;
        // Lazy expiry: remove stale entry, count nothing.
        if self
            .store
            .get(key)
            .is_some_and(|e| e.created_at.elapsed() > self.ttl)
        {
            self.store.remove(key);
            return None;
        }
        if let Some(e) = self.store.get_mut(key) {
            e.hit_count += 1;
            self.hits += 1;
            Some(e)
        } else {
            None
        }
    }

    fn insert(&mut self, key: String, model_id: String, confidence: f64) {
        self.store.insert(
            key,
            CacheEntry { model_id, confidence, created_at: Instant::now(), hit_count: 0 },
        );
    }

    fn record_saved(&mut self, ms: f64) {
        self.saved_ms += ms;
    }

    /// Returns `(hit_rate_pct, avg_saved_ms)`.
    fn stats(&self) -> (f64, f64) {
        let rate = if self.queries == 0 {
            0.0
        } else {
            self.hits as f64 / self.queries as f64 * 100.0
        };
        let avg = if self.hits == 0 { 0.0 } else { self.saved_ms / self.hits as f64 };
        (rate, avg)
    }
}

// ─── classifier response (JSON from the LLM) ──────────────────────────────────

#[derive(serde::Deserialize)]
struct ClassifierResponse {
    route_key: String,
    confidence: f64,
}

// ─── router ───────────────────────────────────────────────────────────────────

/// Semantic router handle, cheaply cloneable via inner `Arc`.
#[derive(Clone)]
pub struct SemanticRouter(Arc<Inner>);

struct Inner {
    cfg: RouterCfg,
    /// Immutable index built once from `cfg.models`: route_key → model_id.
    route_index: HashMap<String, String>,
    cache: Mutex<PromptCache>,
    http: reqwest::Client,
    /// Base URL for the classifier call (same upstream as the proxy itself).
    base_url: String,
}

impl SemanticRouter {
    /// Build a router from the current config snapshot and the proxy's
    /// already-open HTTP client.  Construction validates the route index.
    pub fn new(cfg: RouterCfg, base_url: String, http: reqwest::Client) -> Self {
        let mut route_index = HashMap::new();
        for m in &cfg.models {
            route_index.insert(m.route_key.clone(), m.model_id.clone());
        }
        let ttl = cfg.cache_ttl_seconds;
        SemanticRouter(Arc::new(Inner {
            route_index,
            cache: Mutex::new(PromptCache::new(ttl)),
            http,
            base_url,
            cfg,
        }))
    }

    /// Inspect `body` and return the model ID to use for this request, or
    /// `None` when the router is disabled or the path is not chat/completions.
    ///
    /// The returned `Bytes` is the (possibly rewritten) request body.
    pub async fn route(&self, body: &Bytes, path: &str) -> Option<(String, Bytes)> {
        let inner = &self.0;
        if !inner.cfg.enabled || path != "/v1/chat/completions" {
            return None;
        }

        let t0 = Instant::now();
        let mut parsed: serde_json::Value = serde_json::from_slice(body).ok()?;

        // ── 1. Vision short-circuit ──────────────────────────────────────────
        if self.has_image_content(&parsed) {
            if !inner.cfg.vision_model.is_empty() {
                let saved_ms = t0.elapsed().as_secs_f64() * 1000.0;
                info!(
                    "[SemanticRouter] vision short-circuit | \
                     model={} saved_ms={:.1}",
                    inner.cfg.vision_model, saved_ms,
                );
                let body = rewrite_model(body, &parsed, &inner.cfg.vision_model);
                return Some((inner.cfg.vision_model.clone(), body));
            }
            return None;
        }

        // ── 2. Extract prompt text ───────────────────────────────────────────
        let prompt = extract_prompt(&parsed);
        let cache_key = PromptCache::key(&prompt);

        // ── 3. Cache lookup ──────────────────────────────────────────────────
        {
            let mut cache = inner.cache.lock().await;
            if let Some(entry) = cache.get(&cache_key) {
                let model_id = entry.model_id.clone();
                let confidence = entry.confidence;
                let hit_count = entry.hit_count;
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                cache.record_saved(elapsed_ms);
                let (hit_rate, avg_saved) = cache.stats();
                info!(
                    "[SemanticRouter] cache hit | model={model_id} \
                     confidence={confidence:.2} hits={hit_count} \
                     hit_rate={hit_rate:.1}% avg_saved_ms={avg_saved:.1}"
                );
                let body = rewrite_model(body, &parsed, &model_id);
                return Some((model_id, body));
            }
        }

        // ── 4. Parallel chunk classification ────────────────────────────────
        let chunks = self.split_chunks(&prompt);
        if inner.cfg.verbose_logging {
            debug!(
                "[SemanticRouter] classifying | chunks={} chunk_size={}",
                chunks.len(),
                inner.cfg.chunk_size_chars
            );
        }

        let route_key = match self.classify_chunks(&chunks).await {
            Ok(k) => k,
            Err(e) => {
                warn!("[SemanticRouter] classification failed: {e} — using fallback");
                inner.cfg.fallback_model.clone()
            }
        };

        // ── 5. Validate route key → model ID ────────────────────────────────
        let model_id = self
            .validate_route(&route_key)
            .unwrap_or_else(|e| {
                warn!("[SemanticRouter] {e} — using fallback");
                inner.cfg.fallback_model.clone()
            });

        // ── 6. Cache the decision ────────────────────────────────────────────
        {
            let mut cache = inner.cache.lock().await;
            cache.insert(cache_key, model_id.clone(), inner.cfg.confidence_threshold);
        }

        let latency_ms = t0.elapsed().as_millis();
        info!(
            "[SemanticRouter] route | model={model_id} \
             route_key={route_key} latency_ms={latency_ms} cache=MISS"
        );

        let body = rewrite_model(body, &parsed, &model_id);
        Some((model_id, body))
    }

    // ── helpers ───────────────────────────────────────────────────────────────

    fn split_chunks(&self, text: &str) -> Vec<String> {
        let size = self.0.cfg.chunk_size_chars;
        if text.len() <= size {
            return vec![text.to_owned()];
        }
        let mut chunks = Vec::new();
        let mut start = 0;
        while start < text.len() {
            let end = (start + size).min(text.len());
            // Prefer to cut at a whitespace boundary to avoid mid-token splits.
            let end = if end < text.len() {
                text[start..end].rfind(' ').map(|p| start + p).unwrap_or(end)
            } else {
                end
            };
            let chunk = text[start..end].trim();
            if !chunk.is_empty() {
                chunks.push(chunk.to_owned());
            }
            start = end + 1;
        }
        chunks
    }

    async fn classify_chunks(&self, chunks: &[String]) -> Result<String, String> {
        let futures: Vec<_> = chunks.iter().map(|c| self.classify_single(c)).collect();
        let results: Vec<_> = join_all(futures).await;

        let good: Vec<(String, f64)> = results
            .into_iter()
            .filter_map(|r| r.ok())
            .collect();

        if good.is_empty() {
            return Err("all chunk classifications failed".into());
        }
        Ok(aggregate(&good))
    }

    async fn classify_single(&self, chunk: &str) -> Result<(String, f64), String> {
        let timeout = Duration::from_secs_f64(self.0.cfg.classifier_timeout_seconds);
        let fut = self.call_classifier(chunk);
        match tokio::time::timeout(timeout, fut).await {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(e)) => {
                // One retry after 500 ms for transient network errors.
                tokio::time::sleep(Duration::from_millis(500)).await;
                self.call_classifier(chunk)
                    .await
                    .map_err(|e2| format!("retry also failed: {e} / {e2}"))
            }
            Err(_) => Err(format!("timeout after {:.1}s", timeout.as_secs_f64())),
        }
    }

    async fn call_classifier(&self, chunk: &str) -> Result<(String, f64), String> {
        let inner = &self.0;
        let model_list = inner
            .cfg
            .models
            .iter()
            .map(|m| format!("- {} ({}): {}", m.route_key, m.model_id, m.description))
            .collect::<Vec<_>>()
            .join("\n");

        let system = format!(
            "You are a request router. Available models:\n{model_list}\n\
             Minimum confidence: {:.2}\n\
             Respond ONLY with JSON: {{\"route_key\":\"<key>\",\"confidence\":<0-1>}}",
            inner.cfg.confidence_threshold,
        );

        let req = serde_json::json!({
            "model": inner.cfg.classifier_model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user",   "content": chunk}
            ],
            "max_tokens": 64,
            "temperature": 0.0
        });

        let resp = inner
            .http
            .post(format!("{}/v1/chat/completions", inner.base_url))
            .json(&req)
            .send()
            .await
            .map_err(|e| format!("HTTP error: {e}"))?;

        if !resp.status().is_success() {
            let s = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("classifier HTTP {s}: {body}"));
        }

        let body: serde_json::Value =
            resp.json().await.map_err(|e| format!("JSON parse: {e}"))?;

        let content = body["choices"][0]["message"]["content"]
            .as_str()
            .ok_or("unexpected classifier response format")?;

        if inner.cfg.verbose_logging {
            debug!("[SemanticRouter] classifier raw: {content}");
        }

        // Strip optional markdown fences before parsing.
        let json_str = strip_markdown_fence(content);
        let parsed: ClassifierResponse =
            serde_json::from_str(json_str).map_err(|e| format!("JSON: {e}: {json_str}"))?;

        Ok((parsed.route_key, parsed.confidence))
    }

    fn validate_route(&self, key: &str) -> Result<String, String> {
        self.0
            .route_index
            .get(key)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "RouteConfigurationError: key '{key}' not in route index \
                     (known: {})",
                    self.0
                        .route_index
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }

    fn has_image_content(&self, body: &serde_json::Value) -> bool {
        let Some(msgs) = body["messages"].as_array() else {
            return false;
        };
        for msg in msgs {
            let Some(content) = msg.get("content") else { continue };
            match content {
                // Array of content parts — check each one.
                serde_json::Value::Array(parts) => {
                    for part in parts {
                        if part["type"].as_str() == Some("image_url") {
                            return true;
                        }
                        // base64 data URI or image/* MIME
                        if let Some(url) = part["image_url"]["url"].as_str() {
                            if is_image_url(url) {
                                return true;
                            }
                        }
                    }
                }
                // Plain string that embeds a base64 image data URI.
                serde_json::Value::String(s) => {
                    if s.contains("data:image/") {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }
}

// ─── free helpers ─────────────────────────────────────────────────────────────

fn extract_prompt(body: &serde_json::Value) -> String {
    body["messages"]
        .as_array()
        .map(|msgs| {
            msgs.iter()
                .filter_map(|m| m["content"].as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

/// Majority-vote aggregation: picks the route_key with the most votes;
/// ties broken by highest cumulative confidence.
fn aggregate(results: &[(String, f64)]) -> String {
    let mut votes: HashMap<&str, (usize, f64)> = HashMap::new();
    for (key, conf) in results {
        let e = votes.entry(key.as_str()).or_default();
        e.0 += 1;
        e.1 += conf;
    }
    votes
        .into_iter()
        .max_by(|a, b| a.1.0.cmp(&b.1.0).then(a.1.1.partial_cmp(&b.1.1).unwrap()))
        .map(|(k, _)| k.to_owned())
        .unwrap_or_default()
}

fn is_image_url(url: &str) -> bool {
    url.starts_with("data:image/")
        || ["jpg", "jpeg", "png", "gif", "webp"]
            .iter()
            .any(|ext| url.to_lowercase().ends_with(ext))
}

fn strip_markdown_fence(s: &str) -> &str {
    let s = s.trim();
    if s.starts_with("```") {
        // Drop the opening fence line and the closing ```
        let inner = s.trim_start_matches('`').trim_start_matches("json").trim();
        inner.trim_end_matches('`').trim_end_matches("json").trim()
    } else {
        s
    }
}

/// Rewrite the `model` field in `body_json` and re-serialise; falls back to
/// the original bytes on any error so the request is never dropped silently.
fn rewrite_model(
    original: &Bytes,
    body_json: &serde_json::Value,
    model_id: &str,
) -> Bytes {
    let mut v = body_json.clone();
    v["model"] = serde_json::Value::String(model_id.to_owned());
    serde_json::to_vec(&v)
        .map(Bytes::from)
        .unwrap_or_else(|_| original.clone())
}
