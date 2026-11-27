# TASKS — nim-proxy Recode & Plugin-System

> Stand: CHECK_2026-09-26_143807.md

---

## M1 — nim-proxy Core [UNVERIFIED]
> Implementiert, `cargo test --package nim-proxy` grün; kein Runtime-HTTP-Nachweis.

- [x] HTTP-Proxy /v1/* → NVIDIA NIM Upstream (src/proxy.rs)
- [x] Rate-Limit-Pool RPM-Pacing Multi-Key (src/pool.rs)
- [x] Dispatcher Token-Reservation Queue (src/dispatch.rs)
- [x] Adaptiver Concurrency-Governor (src/governor.rs)
- [x] Semantischer Router (src/router.rs)
- [x] Session-Auth HMAC-Cookies (src/auth.rs)
- [x] Client-Key-Gate /v1 (src/auth.rs)
- [x] StoredConfig config.json Single-Source-of-Truth (src/config.rs)
- [x] Metriken-Historie Rollup Persistenz (src/history.rs)
- [x] Usage-Tracking Tokens/Kosten (src/observation.rs)
- [x] Prometheus /metrics (src/lib.rs)
- [x] Dashboard-UI HTML/CSS/JS compile-time (src/web/)
- [x] Alle 40 HTTP-Routen registriert und contract-getestet (src/routes.rs)
- [x] OpenAPI-Spec generiert und verifiziert (openapi.json)
- [x] Security-Headers CSP/X-Frame/nosniff (src/lib.rs)
- [x] Graceful Shutdown SIGTERM/SIGINT (src/lib.rs)
- [x] `nim-proxy --health` Scratch-Probe (src/lib.rs)
- [x] Fuzz-Targets: config_roundtrip, sanitize_label, sse_scan (fuzz/)

## M2 — Workspace + plugin-core Grundgerüst [BLOCKED]
> Blocker: plugin-core deklariert 3 fehlende Module → cargo check --workspace fehlschlägt

- [x] Cargo.toml zu Workspace-Root konvertiert (resolver="2")
- [x] workspace.dependencies definiert (thiserror, anyhow, async-trait, arc-swap, tokio, serde, tracing)
- [x] crates/plugin-core/Cargo.toml erstellt
- [x] crates/plugin-core/src/lib.rs Skelett erstellt
- [ ] crates/plugin-core/src/fehler.rs — PluginFehler via thiserror
- [ ] crates/plugin-core/src/typen.rs — NimPlugin-Trait, PluginId, RolloutKanal, Autoritaet, PluginGesundheit, PluginKontext
- [ ] crates/plugin-core/src/registry.rs — PluginRegistry + RegistrySnapshot via arc_swap
- [ ] cargo check --workspace exit 0
- [ ] cargo test --workspace exit 0 (inkl. Registry Unit-Test)
- [ ] cargo clippy --workspace -- -D warnings exit 0

## M3 — Infrastruktur-Entscheidungen [TODO, blockiert durch M2]

- [ ] docs/recode/ERROR_HANDLING.md — thiserror/anyhow Strategie
- [ ] docs/recode/DB_STRATEGY.md — SQLite + Vektor: sqlite-vss vs. instant-distance vs. usearch
- [ ] docs/recode/EMBEDDING_STRATEGY.md — fastembed-rs vs. Ollama HTTP, Benchmark

## M4 — skill-router Crate [IMPLEMENTIERT ✅]

> Plan: `docs/plans/skill-router-plan.md`
> 64/64 Unit-Tests grün. `cargo fmt --check` sauber. Kein unsafe, kein .unwrap() im Produktionspfad.

- [x] crates/skill-router/Cargo.toml (rusqlite bundled+fts5, dashmap, aho-corasick, regex, sha2, hex, async-trait, reqwest)
- [x] crates/skill-router/src/lib.rs — Crate-Root, öffentliche API
- [x] crates/skill-router/src/ccr.rs — InMemoryCcrStore (headroom CCR, SHA-256, Sliding-Window-TTL, TOCTOU-safe)
- [x] crates/skill-router/src/keyword.rs — KeywordDetector (headroom, aho-corasick, Bug-Fix 3e1: token entfernt, timeout/abort hinzugefügt)
- [x] crates/skill-router/src/content_detector.rs — 7-Typ-Detector (headroom: JSON/Code/Diff/HTML/Search/Log/Text, CMTrace-Regression)
- [x] crates/skill-router/src/task_signal.rs — TaskSignalAnalyse (WSR, Negation, Numbered-Stages, Unicode, Regex)
- [x] crates/skill-router/src/guard.rs — GuardHook (anywhere-agents AA-06, fail-closed, kein ReDoS)
- [x] crates/skill-router/src/skill_index.rs — FTS5-SkillIndex (skilldb 180K Skills, SHA-256-Cache, installs-Rang)
- [x] crates/skill-router/src/prompt_enhancer.rs — Provider-Trait + OpenAI-kompatibler Provider (prompt-enhancer-cli)
- [x] crates/skill-router/src/pipeline.rs — Vollständige Pipeline (CCR→Guard→Content→Keyword→Signal→Lookup→Enhance, AIForge+AgentRepoRouter-Dispatch)
- [x] docs/plans/skill-router-plan.md — vollständiger Architekturplan

**Entscheidungen (M3 gelöst implizit):**
- DB-Strategie: rusqlite bundled + FTS5 (kein sqlx, kein Embedder, <1ms Lookup)
- Embedding-Strategie: NICHT nötig — installs-Signal + FTS5 reichen
- Error-Handling: keine Panics im Produktionspfad, Result<> durchgängig

## M5 — mcp-gateway / nimproxy-plugin / wax-speicher / prompt-enhancer [TODO, blockiert durch M3]

- [ ] crates/mcp-gateway/ — stdio JSON-RPC, Tool-Namespacing, Registry-Loader
- [ ] crates/nimproxy-plugin/ — CLI-Binary, Hook, Scanner, Repo-Router-Skill
- [ ] crates/wax-speicher/ — WAL, Hybridsuche BM25+HNSW+RRF, EAV-Triples
- [ ] crates/wax-mcp/ — MCP HTTP + stdio Server, Broker-Daemon
- [ ] crates/prompt-enhancer/ — Provider-Trait, 4 Provider, Enhancement-Engine, TUI

## M6 — Plugin-Crates [TODO, blockiert durch M2]

- [ ] crates/plugin-kontextkompressor/ — HR-01…13: Live-Zone, CCR, Content-Router
- [ ] crates/plugin-rollout/ — HR-05: Feature-Flags, SHA-256-Digest
- [ ] crates/plugin-bedrock-gateway/ — HR-08: AWS SigV4
- [ ] crates/plugin-vertex-gateway/ — HR-09: GCP ADC
- [ ] crates/plugin-workflow-router/ — WSR-02…10: Consent-Automat, Authority-Modi
- [ ] crates/plugin-workflow-memory/ — WSR-07,08: Adaptive Memory, CAS-Writes
- [ ] crates/plugin-pack-verwaltung/ — AA-01…10: Pack-System, Drift, Lock-File
- [ ] crates/plugin-guard-hook/ — AA-06: PreToolUse Guard
- [ ] crates/plugin-session-banner/ — AA-07: Session-Start Banner
- [ ] crates/plugin-quota-monitor/ — AA-09: TTL-Quota-Cache

## M7 — Systemintegration [TODO, blockiert durch M4+M5]

- [ ] skill-router in AppState mounten (/api/skill-router/*)
- [ ] plugin_registry: Arc<PluginRegistry> in AppState
- [ ] Plugin-Middleware-Kette in src/proxy.rs (vor/nach Upstream)
- [ ] StoredConfig um skill_router + plugin_config erweitern
- [ ] Auth-Guard für skill-router Operator-Endpoints
- [ ] mcp-gateway E2E-Test
- [ ] nimproxy-plugin E2E-Test
- [ ] wax-mcp E2E-Test

## M8 — QA + Vendor-Entfernung [TODO, blockiert durch M7]

- [ ] cargo fmt --all -- --check exit 0
- [ ] cargo check --workspace --all-targets exit 0
- [ ] cargo test --workspace exit 0
- [ ] cargo clippy --workspace --all-targets --all-features -- -D warnings exit 0
- [ ] cargo doc --workspace --no-deps — keine missing_docs Warnungen
- [ ] cargo deny check exit 0
- [ ] Security-Review (docs/recode/SECURITY_REVIEW.md)
- [ ] Performance-Messung Embedding-Latenz (docs/recode/PERFORMANCE.md)
- [ ] vendor/ vollständig entfernt
- [ ] vendor.zip entfernt
- [ ] Build ohne vendor/ erfolgreich
- [ ] CHANGELOG.md + docs/recode/MIGRATION.md
- [ ] docs/recode/FINAL_REVIEW.md

---

## Erkannte Lücken (kein Scope bestätigt)

- Dioxus Web-Admin-Console: 11 Routen aus AIForge — kein Milestone bis Strategie-Entscheidung (P2.3.1)
- Wax Linux CoreML-Ersatz: Embedder-Wahl für Linux ohne Apple Metal/CoreML unklar
- 8. Vendor-Projekt: ls vendor/ zeigt 7 Projekte — falls 8. existiert: analysieren
- Dockerfile-Anpassung für crates/: Dockerfile kopiert derzeit nur src/, kein crates/
