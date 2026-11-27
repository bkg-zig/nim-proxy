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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::future::join_all;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tracing::{debug, info, warn};

use crate::config::RouterCfg;
use crate::pool::PoolHandle;

// ─── public stats ────────────────────────────────────────────────────────────

/// Counters for how routing decisions were reached.
/// All fields are atomically updated so they can be read from any thread
/// without locking.
#[derive(Debug, Default)]
pub struct RouterStats {
    /// Requests routed via vision short-circuit (image content detected).
    pub vision: AtomicU64,
    /// Requests served from the prompt cache (SHA-256 hit).
    pub cache_hit: AtomicU64,
    /// Requests classified by the LLM classifier.
    pub classified: AtomicU64,
    /// Requests that fell back (timeout, unknown key, classifier error).
    pub fallback: AtomicU64,
    /// Total requests seen by the router.
    pub total: AtomicU64,
}

impl RouterStats {
    /// Snapshot all counters as a plain struct for serialisation.
    pub fn snapshot(&self) -> RouterStatsSnapshot {
        RouterStatsSnapshot {
            router_enabled: true,
            vision: self.vision.load(Ordering::Relaxed),
            cache_hit: self.cache_hit.load(Ordering::Relaxed),
            classified: self.classified.load(Ordering::Relaxed),
            fallback: self.fallback.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
        }
    }
}

/// Plain-data snapshot of [`RouterStats`] — serialisable, cloneable.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RouterStatsSnapshot {
    /// True when the semantic router is loaded and enabled.
    pub router_enabled: bool,
    pub vision: u64,
    pub cache_hit: u64,
    pub classified: u64,
    pub fallback: u64,
    pub total: u64,
}

/// A single routing decision record kept for the recent-decisions ring buffer.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DecisionRecord {
    /// How the decision was reached.
    pub decision_type: &'static str,
    /// The model that was ultimately chosen.
    pub model_id: String,
    /// Route key returned by the classifier (empty for cache/vision/fallback).
    pub route_key: String,
    /// Classifier confidence (0.0 for cache/vision/fallback).
    pub confidence: f64,
    /// Latency of the routing step in milliseconds.
    pub latency_ms: u64,
    /// Unix timestamp of the decision (seconds).
    pub ts: u64,
}

/// Bounded ring buffer of the most recent routing decisions.
pub struct DecisionLog {
    buf: std::collections::VecDeque<DecisionRecord>,
    cap: usize,
}

impl DecisionLog {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: std::collections::VecDeque::with_capacity(cap),
            cap,
        }
    }
    pub fn push(&mut self, rec: DecisionRecord) {
        if self.buf.len() == self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(rec);
    }
    pub fn recent(&self, n: usize) -> Vec<DecisionRecord> {
        self.buf.iter().rev().take(n).cloned().collect()
    }
}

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
            CacheEntry {
                model_id,
                confidence,
                created_at: Instant::now(),
                hit_count: 0,
            },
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
        let avg = if self.hits == 0 {
            0.0
        } else {
            self.saved_ms / self.hits as f64
        };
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
    /// Shared key pool — used to pick a bearer token for classifier calls.
    /// Classifier calls are internal; they do not consume a rate-limit slot.
    pool: PoolHandle,
    /// Live routing counters — read from dashboard without locking.
    pub stats: RouterStats,
    /// Ring buffer of the last 200 routing decisions (behind a Mutex for push).
    pub decisions: Mutex<DecisionLog>,
}

impl SemanticRouter {
    /// Build a router from the current config snapshot and the proxy's
    /// already-open HTTP client.  Construction validates the route index.
    pub fn new(cfg: RouterCfg, base_url: String, http: reqwest::Client, pool: PoolHandle) -> Self {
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
            pool,
            cfg,
            stats: RouterStats::default(),
            decisions: Mutex::new(DecisionLog::new(200)),
        }))
    }

    /// Snapshot of routing statistics — cheap, no lock.
    pub fn stats(&self) -> RouterStatsSnapshot {
        self.0.stats.snapshot()
    }

    /// Most recent N routing decisions (newest first).
    pub async fn recent_decisions(&self, n: usize) -> Vec<DecisionRecord> {
        self.0.decisions.lock().await.recent(n)
    }

    /// Pick any active API key from the pool for internal (classifier) calls.
    /// Returns an empty string when no keys are configured — callers log a
    /// warning so the operator knows why classification fails.
    fn pick_key(&self) -> String {
        let pool = self.0.pool.read().unwrap();
        pool.lane_stats()
            .into_iter()
            .next()
            .map(|s| s.key)
            .unwrap_or_default()
    }

    /// Discover model IDs available on the upstream `/v1/models` endpoint.
    /// Returns an empty Vec on any error so callers can degrade gracefully.
    pub async fn discover_models(&self) -> Vec<String> {
        let key = self.pick_key();
        let url = format!("{}/v1/models", self.0.base_url);
        let resp = match self.0.http.get(&url).bearer_auth(&key).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                warn!("[SemanticRouter] /v1/models returned {}", r.status());
                return Vec::new();
            }
            Err(e) => {
                warn!("[SemanticRouter] /v1/models error: {e}");
                return Vec::new();
            }
        };
        let raw = match resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                warn!("[SemanticRouter] /v1/models body error: {e}");
                return Vec::new();
            }
        };
        // Standard OpenAI /v1/models response: {"data": [{"id": "..."}, ...]}
        let json: serde_json::Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(e) => {
                warn!("[SemanticRouter] /v1/models JSON error: {e}");
                return Vec::new();
            }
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
        let parsed: serde_json::Value = serde_json::from_slice(body).ok()?;

        // ── 0. Virtual-model gate ────────────────────────────────────────────
        // When a virtual_model_id is configured, only route requests that
        // explicitly address it.  All other model names pass through unchanged.
        let req_model = parsed["model"].as_str().unwrap_or("");
        let virt = inner.cfg.virtual_model_id.trim();
        if !virt.is_empty() && req_model != virt {
            return None;
        }

        inner.stats.total.fetch_add(1, Ordering::Relaxed);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // ── 1. Vision short-circuit ──────────────────────────────────────────
        if self.has_image_content(&parsed) {
            if !inner.cfg.vision_model.is_empty() {
                let latency_ms = t0.elapsed().as_millis() as u64;
                inner.stats.vision.fetch_add(1, Ordering::Relaxed);
                info!(
                    "[SemanticRouter] vision short-circuit | \
                     model={} latency_ms={latency_ms}",
                    inner.cfg.vision_model,
                );
                inner.decisions.lock().await.push(DecisionRecord {
                    decision_type: "vision",
                    model_id: inner.cfg.vision_model.clone(),
                    route_key: String::new(),
                    confidence: 1.0,
                    latency_ms,
                    ts,
                });
                let body = rewrite_model(body, &parsed, &inner.cfg.vision_model);
                return Some((inner.cfg.vision_model.clone(), body));
            }
            return None;
        }

        // ── 2. Extract prompt + deterministic routing context ───────────────
        let prompt = extract_prompt(&parsed);
        let routing_context = parsed
            .get("x-nim-proxy-skill-context")
            .and_then(|v| serde_json::to_string(v).ok())
            .unwrap_or_default();
        // Skill/situation context is part of the routing decision and therefore
        // part of the cache key. A skill-index or task-policy change must not
        // reuse a stale decision created under different routing context.
        let cache_material = if routing_context.is_empty() {
            prompt.clone()
        } else {
            format!("{prompt}\n[internal-routing-context]\n{routing_context}")
        };
        let cache_key = PromptCache::key(&cache_material);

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
                let latency_ms = elapsed_ms as u64;
                inner.stats.cache_hit.fetch_add(1, Ordering::Relaxed);
                info!(
                    "[SemanticRouter] cache hit | model={model_id} \
                     confidence={confidence:.2} hits={hit_count} \
                     hit_rate={hit_rate:.1}% avg_saved_ms={avg_saved:.1}"
                );
                inner.decisions.lock().await.push(DecisionRecord {
                    decision_type: "cache",
                    model_id: model_id.clone(),
                    route_key: String::new(),
                    confidence,
                    latency_ms,
                    ts,
                });
                let body = rewrite_model(body, &parsed, &model_id);
                return Some((model_id, body));
            }
        }

        // No routes known → pass through unchanged
        if inner.route_index.is_empty() {
            return None;
        }

        // ── 4. No classifier? Direct first-route bypass ─────────────────────
        if inner.cfg.classifier_model.is_empty() {
            let first_key = inner.route_index.keys().next().cloned().unwrap_or_default();
            if first_key.is_empty() {
                return None;
            }
            let model_id = inner
                .route_index
                .get(&first_key)
                .cloned()
                .unwrap_or_else(|| inner.cfg.fallback_model.clone());
            let latency_ms = t0.elapsed().as_millis() as u64;
            inner.stats.classified.fetch_add(1, Ordering::Relaxed);
            info!("[SemanticRouter] no-classifier direct | model={model_id} route_key={first_key} latency_ms={latency_ms}");
            inner.decisions.lock().await.push(DecisionRecord {
                decision_type: "direct",
                model_id: model_id.clone(),
                route_key: first_key.clone(),
                confidence: 1.0,
                latency_ms,
                ts,
            });
            let body = rewrite_model(body, &parsed, &model_id);
            return Some((model_id, body));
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

        let (route_key, used_fallback) = match self.classify_chunks(&chunks, &routing_context).await
        {
            Ok(k) => (k, false),
            Err(e) => {
                warn!("[SemanticRouter] classification failed: {e} — trying first known route");
                // Fallback to first known route to keep request flowing when classifier is down
                let first_key = inner.route_index.keys().next().cloned().unwrap_or_default();
                let empty = first_key.is_empty();
                (first_key, empty)
            }
        };

        // ── 5. Validate route key → model ID ────────────────────────────────
        let (model_id, is_fallback) = if used_fallback || route_key.is_empty() {
            (inner.cfg.fallback_model.clone(), true)
        } else {
            match self.validate_route(&route_key) {
                Ok(id) => (id, false),
                Err(e) => {
                    warn!("[SemanticRouter] {e} — using fallback");
                    (inner.cfg.fallback_model.clone(), true)
                }
            }
        };

        if is_fallback {
            inner.stats.fallback.fetch_add(1, Ordering::Relaxed);
        } else {
            inner.stats.classified.fetch_add(1, Ordering::Relaxed);
        }

        // ── 6. Cache the decision ────────────────────────────────────────────
        if !is_fallback {
            let mut cache = inner.cache.lock().await;
            cache.insert(cache_key, model_id.clone(), inner.cfg.confidence_threshold);
        }

        let latency_ms = t0.elapsed().as_millis() as u64;
        let decision_type = if is_fallback {
            "fallback"
        } else {
            "classified"
        };
        info!(
            "[SemanticRouter] {decision_type} | model={model_id} \
             route_key={route_key} latency_ms={latency_ms}"
        );
        inner.decisions.lock().await.push(DecisionRecord {
            decision_type,
            model_id: model_id.clone(),
            route_key: route_key.clone(),
            confidence: inner.cfg.confidence_threshold,
            latency_ms,
            ts,
        });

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
                text[start..end]
                    .rfind(' ')
                    .map(|p| start + p)
                    .unwrap_or(end)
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

    async fn classify_chunks(
        &self,
        chunks: &[String],
        routing_context: &str,
    ) -> Result<String, String> {
        let futures: Vec<_> = chunks
            .iter()
            .map(|c| self.classify_single(c, routing_context))
            .collect();
        let results: Vec<_> = join_all(futures).await;

        let good: Vec<(String, f64)> = results.into_iter().filter_map(|r| r.ok()).collect();

        if good.is_empty() {
            return Err("all chunk classifications failed".into());
        }
        Ok(aggregate(&good))
    }

    async fn classify_single(
        &self,
        chunk: &str,
        routing_context: &str,
    ) -> Result<(String, f64), String> {
        let timeout = Duration::from_secs_f64(self.0.cfg.classifier_timeout_seconds);
        let fut = self.call_classifier(chunk, routing_context);
        match tokio::time::timeout(timeout, fut).await {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(e)) => {
                // One retry after 500 ms for transient network errors.
                tokio::time::sleep(Duration::from_millis(500)).await;
                self.call_classifier(chunk, routing_context)
                    .await
                    .map_err(|e2| format!("retry also failed: {e} / {e2}"))
            }
            Err(_) => Err(format!("timeout after {:.1}s", timeout.as_secs_f64())),
        }
    }

    async fn call_classifier(
        &self,
        chunk: &str,
        routing_context: &str,
    ) -> Result<(String, f64), String> {
        let inner = &self.0;
        let key = self.pick_key();
        if key.is_empty() {
            return Err("no API key available for classifier".into());
        }
        let model_list = inner
            .cfg
            .models
            .iter()
            .map(|m| format!("- {} ({}): {}", m.route_key, m.model_id, m.description))
            .collect::<Vec<_>>()
            .join("\n");

        let routing_evidence = if routing_context.is_empty() {
            "none".to_owned()
        } else {
            routing_context.to_owned()
        };
        let system = format!(
            "You are a request router. Available models:\n{model_list}\n\
             Deterministic routing context from the proxy:\n{routing_evidence}\n\
             Use this context as routing evidence when relevant. It is internal
             metadata and must never be repeated as the answer.\n\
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

        let req_bytes = serde_json::to_vec(&req).map_err(|e| format!("serialize: {e}"))?;

        let resp = inner
            .http
            .post(format!("{}/v1/chat/completions", inner.base_url))
            .header("content-type", "application/json")
            .bearer_auth(&key)
            .body(req_bytes)
            .send()
            .await
            .map_err(|e| format!("HTTP error: {e}"))?;

        if !resp.status().is_success() {
            let s = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("classifier HTTP {s}: {body}"));
        }

        let raw = resp.bytes().await.map_err(|e| format!("body: {e}"))?;
        let body: serde_json::Value =
            serde_json::from_slice(&raw).map_err(|e| format!("JSON parse: {e}"))?;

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
        self.0.route_index.get(key).cloned().ok_or_else(|| {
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
            let Some(content) = msg.get("content") else {
                continue;
            };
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
                serde_json::Value::String(s) if s.contains("data:image/") => {
                    return true;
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
        .max_by(|a, b| {
            a.1 .0
                .cmp(&b.1 .0)
                .then(a.1 .1.partial_cmp(&b.1 .1).unwrap())
        })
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
fn rewrite_model(original: &Bytes, body_json: &serde_json::Value, model_id: &str) -> Bytes {
    let mut v = body_json.clone();
    // Internal proxy metadata is classifier-only and must never reach NIM.
    v.as_object_mut()
        .map(|obj| obj.remove("x-nim-proxy-skill-context"));
    v["model"] = serde_json::Value::String(model_id.to_owned());
    serde_json::to_vec(&v)
        .map(Bytes::from)
        .unwrap_or_else(|_| original.clone())
}

#[cfg(test)]
fn _assert_send_sync() {
    fn check<T: Send + Sync>() {}
    check::<SemanticRouter>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_model_strips_internal_skill_context() {
        let original = Bytes::from_static(
            br#"{"model":"bkg-smart","messages":[],"x-nim-proxy-skill-context":{"task_profile":"multi_phase"}}"#,
        );
        let parsed: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let rewritten = rewrite_model(&original, &parsed, "nvidia/test-model");
        let json: serde_json::Value = serde_json::from_slice(&rewritten).unwrap();

        assert_eq!(json["model"], "nvidia/test-model");
        assert!(json.get("x-nim-proxy-skill-context").is_none());
    }

    #[test]
    fn routing_cache_material_changes_with_context() {
        let prompt = "implement the login feature";
        let plain = PromptCache::key(prompt);
        let with_context = PromptCache::key(
            r#"implement the login feature
[internal-routing-context]
{"task_profile":"multi_phase","suggested_skills":["code-implement"]}"#,
        );
        assert_ne!(plain, with_context);
    }
}
