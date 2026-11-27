# NIM-Proxy — Recode & Plugin-System: Vollständiger Aktueller Stand

> **Version:** 3.0.0 | **Aktualisiert:** 2025-07-09
> **Vendor-Projekte analysiert:** 8 von 8
> **Aufgaben gesamt:** 55 | **Abgeschlossen:** 2 | **Fortschritt:** 3,6 %

---

## 1. Abgeschlossene Aufgaben

| ID | Titel | Ergebnis |
|---|---|---|
| P0.1.1 | Vollständiger Vendor-Scan (5 Projekte) | `docs/recode/PLAN.md` v2.0.0 |
| P1.1.1 | Cargo-Workspace konfigurieren | `Cargo.toml` → Workspace, `workspace.dependencies`, `crates/plugin-core` als Member |
| P6.1.1 *(Skelett)* | plugin-core Crate-Skelett | `crates/plugin-core/Cargo.toml` + `src/lib.rs` angelegt |
| P0.1.2 *(NEU)* | Erweiterte Vendor-Analyse: Wax + prompt-enhancer-cli | Dieser UPDATE.md |

---

## 2. Alle 8 Vendor-Projekte — vollständige Übersicht

| # | Projekt | Sprache | Lizenz | Typ | Status |
|---|---|---|---|---|---|
| 1 | `AIForge` | Python + TypeScript | Apache 2.0 | KI-Skill-Router + Web-Admin | ✅ Analysiert |
| 2 | `AgentRepoRouter` | Bash + Markdown | MIT | Skill-Prompt + Installer | ✅ Analysiert |
| 3 | `headroom` | Rust (5 Crates) + Python | Apache 2.0 | Kontext-Kompression | ✅ Analysiert |
| 4 | `Workflow-skill-router` | Python | **Proprietär** | Workflow-Routing | ✅ Analysiert |
| 5 | `anywhere-agents` | Python + Shell | Apache 2.0 | Pack-Verwaltung | ✅ Analysiert |
| 6 | `Wax` | Swift 6.1 + C FFI | Apache 2.0 | Local-First Memory Layer | ✅ NEU |
| 7 | `prompt-enhancer-cli` | TypeScript + React/Ink | MIT | Prompt-Enhancement CLI/TUI | ✅ NEU |
| 8 | *(Nicht vorhanden — nur 7 Projekte gefunden)* | — | — | — | ⚠️ Prüfen |

> **Hinweis:** `ls vendor/` zeigt 7 Verzeichnisse: AIForge, AgentRepoRouter, Wax,
> Workflow-skill-router, anywhere-agents, headroom, prompt-enhancer-cli.
> Falls ein achtes Projekt existiert, bitte Pfad mitteilen.

---

## 3. Feature-Inventar: Wax (`vendor/Wax/`)

**Zweck:** Local-first shared memory für KI-Agenten — persistente, durchsuchbare Wissensbasis
als einzelne `.wax`-Binärdatei. Kein Cloud-Dienst. Mehrere Agenten teilen denselben Speicher.

**Technologie:** Swift 6.1 + CoreML + Metal GPU + SQLite FTS5 + MCP SDK — **kein Rust-Code**

### Feature-Tabelle

| Feature-ID | Feature-Name | Konzept | Ziel-Crate |
|---|---|---|---|
| WX-01 | **Hybridsuche** | BM25 (FTS5) + HNSW-Vektorsuche + RRF-Fusion + Reranking | `crates/wax-speicher` |
| WX-02 | **WAL-Crash-Recovery** | Write-Ahead-Log mit Ring-Buffer; Dual-Header A/B für atomare Commits | `crates/wax-speicher` |
| WX-03 | **Strukturiertes Gedächtnis** | EAV-Triples (Entity-Attribut-Value); `entity_upsert`, `fact_assert`, `fact_retract` | `crates/wax-speicher` |
| WX-04 | **Session-Handoff** | `session_open` / `session_resume` / `session_end`; Cross-Session-Kontext | `crates/wax-speicher` |
| WX-05 | **MCP HTTP-Server** | Multi-Agent-Setup via `http://127.0.0.1:3000/mcp`; Tools: `remember`, `recall`, `stats` | `crates/wax-mcp` |
| WX-06 | **Token-Budget-Assembly** | Greedy-Expansion von Retrieval-Ergebnissen bis zum Token-Limit | `crates/wax-speicher` |
| WX-07 | **Zeitraum-Filterung** | `afterMs` / `beforeMs`-Grenzen in Suchanfragen | `crates/wax-speicher` |
| WX-08 | **Broker-Daemon** | Unix-Socket-Multiplexer: ein Writer, viele Reader; Lock-Management | `crates/wax-mcp` |
| WX-09 | **CLI-Werkzeuge** | `remember`, `recall`, `stats`, `compact`, `maintain`, `backfill`, `markdown-export` | `crates/nimproxy-plugin` |
| WX-10 | **Portable Einzeldatei** | Gesamter Speicher als eine komprimierte Datei; SHA-256-Prüfsummen | `crates/wax-speicher` |

**Kern-Invarianten (Wax, als Entwurfsprinzipien):**
- Keine Daten verlassen das Gerät (local-first)
- Genau ein Writer gleichzeitig (Lock-Protokoll)
- WAL schützt vor Korruption bei Absturz
- Hybridsuche kombiniert lexikalische und semantische Relevanz

---

## 4. Feature-Inventar: prompt-enhancer-cli (`vendor/prompt-enhancer-cli/`)

**Zweck:** CLI/TUI-Tool zur Verbesserung von LLM-Prompts über mehrere Provider.
Interaktiver TUI-Modus (React/Ink) und Headless-CLI-Modus.

**Technologie:** TypeScript + React/Ink + Bun — **kein Rust-Code**

### Feature-Tabelle

| Feature-ID | Feature-Name | Konzept | Ziel-Crate |
|---|---|---|---|
| PE-01 | **Provider-Abstraktion** | Basis-Trait mit `enhance()`, `enhance_stream()`, `get_models()`, `validate()`; Factory-Pattern | `crates/prompt-enhancer` |
| PE-02 | **Streaming-Enhancement** | SSE/AsyncGenerator → tokio Stream; chunked Ausgabe | `crates/prompt-enhancer` |
| PE-03 | **Multi-Provider** | Gemini, GitHub Copilot (OAuth auto-detect), Kilo Gateway (30+ Modelle), OpenCode | `crates/prompt-enhancer` |
| PE-04 | **Enhancement-Presets** | `concise` / `detailed` / `structured` / `coding` — vordefinierte System-Prompts | `crates/prompt-enhancer` |
| PE-05 | **History-Persistenz** | JSON-Datei `~/.prompt-enhancer/history.json`; UUID, Timestamp, Provider, Modell | `crates/prompt-enhancer` |
| PE-06 | **Config-Management** | Zod-validiertes Schema → serde-Struct; `~/.prompt-enhancer/config.json`; Defaults | `crates/prompt-enhancer` |
| PE-07 | **Output-Formate** | txt / json / md; Dateiendungs-Inference; strukturierte Ausgabe mit Metadaten | `crates/prompt-enhancer` |
| PE-08 | **Copilot-OAuth-Auto-Detect** | Liest `~/.copilot/hosts.json` und `~/.config/github-copilot/hosts.json` | `crates/prompt-enhancer` |
| PE-09 | **Modell-Cache** | TTL-gecachte Modellliste von models.dev; 24h; Fallback-Listen | `crates/prompt-enhancer` |
| PE-10 | **Plattform-Clipboard** | Windows `clip`, macOS `pbcopy/pbpaste`, Linux `xclip/xsel/wl-copy` | `crates/nimproxy-plugin` |
| PE-11 | **TUI-Navigation** | State-Machine: menu → enhance → settings → history → help | `crates/prompt-enhancer` |
| PE-12 | **Headless-Modus** | `-p "text"` ohne TUI; Exit-Code 0/1; `-o file --output-format md` | `crates/prompt-enhancer` |
| PE-13 | **Diagnostik-Logging** | `--verbose 1-3`, `--debug`, `--trace`; strukturierte Log-Ausgabe | `crates/prompt-enhancer` |

---

## 5. Vollständiges Feature-Inventar aller 8 Vendor-Projekte

### headroom (HR-01 … HR-13)

| ID | Feature | Ziel-Crate |
|---|---|---|
| HR-01 | Live-Zone-Kompression | `crates/plugin-kontextkompressor` |
| HR-02 | Content-Router (JSON/Code/Log/Prosa-Erkennung) | `crates/plugin-kontextkompressor` |
| HR-03 | CCR-Speicher (Compress-Cache-Retrieve) | `crates/plugin-kontextkompressor` |
| HR-04 | Token-Budget-Validierung (nur komprimieren wenn Gewinn) | `crates/plugin-kontextkompressor` |
| HR-05 | Deterministischer Rollout-Kanal (stable→beta→canary→dev) | `crates/plugin-rollout` |
| HR-06 | Auth-Modus-Kompression (PAYG/OAuth/Subscription) | `crates/plugin-kontextkompressor` |
| HR-07 | SSE-Byte-Level-State-Machine | `crates/plugin-kontextkompressor` |
| HR-08 | AWS Bedrock SigV4-Native | `crates/plugin-bedrock-gateway` |
| HR-09 | GCP Vertex ADC | `crates/plugin-vertex-gateway` |
| HR-10 | Beta-Header-Sticky (Anthropic Cache-Prefix) | `crates/plugin-kontextkompressor` |
| HR-11 | Tool-Definition-Normalisierung (Alpha-Sort) | `crates/plugin-kontextkompressor` |
| HR-12 | Cache-Control-Auto-Placement (max. 4 Blöcke) | `crates/plugin-kontextkompressor` |
| HR-13 | TOIN-Telemetrie (Pattern-Mining, nie Request-Zeit) | `crates/plugin-kontextkompressor` |

**Invarianten:** I1 Byte-faithful · I2 Cache-Hot-Zone unberührt · I3 Append-only · I4 Determinismus · I5 Token-aware · I6 Positions-erhaltend · I7 Tool-Definitionen normalisiert

### Workflow-skill-router (WSR-01 … WSR-10) — nur Konzepte, proprietärer Code

| ID | Feature | Ziel-Crate |
|---|---|---|
| WSR-01 | Ports & Adapters (alle Schnittstellen als Traits) | `crates/plugin-core` |
| WSR-02 | Explizierbare Klassifizierung (`classification_source` + `reason_codes`) | `crates/plugin-workflow-router` |
| WSR-03 | Authority-Modi (router-lokal/verified-host/configured-adapter) | `crates/plugin-workflow-router` |
| WSR-04 | Deterministisches Profil-Routing (TOML + CAS) | `crates/plugin-workflow-router` |
| WSR-05 | Consent-State-Machine (pending→proposed→accepted/rejected) | `crates/plugin-workflow-router` |
| WSR-06 | Explicit Skill Lock | `crates/plugin-workflow-router` |
| WSR-07 | Adaptive Workflow-Memory (disabled→observe→reviewed→automatic) | `crates/plugin-workflow-memory` |
| WSR-08 | Profile-CAS-Writes (Schema+Lint+Digest+Rename) | `crates/plugin-workflow-memory` |
| WSR-09 | Work-Envelope-Auswahl (single/phased/managed-goal) | `crates/plugin-workflow-router` |
| WSR-10 | Gate-Evaluierung (Advisory, nicht Genehmigung) | `crates/plugin-workflow-router` |

### anywhere-agents (AA-01 … AA-10)

| ID | Feature | Ziel-Crate |
|---|---|---|
| AA-01 | Pack-System ({name, source, ref}) | `crates/plugin-pack-verwaltung` |
| AA-02 | Drift-Erkennung (Ist vs. Soll) | `crates/plugin-pack-verwaltung` |
| AA-03 | Idempotente Config-Writes | `crates/plugin-pack-verwaltung` |
| AA-04 | Atomare Datei-Writes (Temp+Rename) | `crates/plugin-pack-verwaltung` |
| AA-05 | Multi-Scope-Konfig (Env>Projekt>Nutzer>Builtin) | `crates/plugin-pack-verwaltung` |
| AA-06 | PreToolUse Guard Hook | `crates/plugin-guard-hook` |
| AA-07 | Session-Start Banner | `crates/plugin-session-banner` |
| AA-08 | Pack-Lock-Datei (Ref-Hash + Timestamp) | `crates/plugin-pack-verwaltung` |
| AA-09 | Quota-Monitoring (TTL-Cache, non-blocking) | `crates/plugin-quota-monitor` |
| AA-10 | Credential-URL-Schutz (kein user:token@host) | `crates/plugin-pack-verwaltung` |

### AIForge (AF-01 … AF-09)

| ID | Feature | Ziel-Crate |
|---|---|---|
| AF-01 | Artifact-Registry (SQLite, 7 Tabellen) | `crates/skill-router` |
| AF-02 | Semantische Empfehlung (embed→retrieve→dedup→rerank) | `crates/skill-router` |
| AF-03 | Agglomeratives Dedup (Cosine ≤ 0.15) | `crates/skill-router` |
| AF-04 | LLM-Reranker (Ollama/Anthropic, Fallback) | `crates/skill-router` |
| AF-05 | GitHub-Ingestion (Shallow-Clone, State-Machine) | `crates/skill-router` |
| AF-06 | Remote-Finder (GitHub-API-Scan, Approval-Queue) | `crates/skill-router` |
| AF-07 | MCP-Gateway (Tool-Namespacing, stdio JSON-RPC) | `crates/mcp-gateway` |
| AF-08 | Web-Admin-Console (11 Routen) | `crates/skill-router` |
| AF-09 | Coding-Agent-Plugin (Hook, Slash-Commands, Fallback) | `crates/nimproxy-plugin` |

### AgentRepoRouter (ARR-01 … ARR-03)

| ID | Feature | Ziel-Crate |
|---|---|---|
| ARR-01 | Repo-Router-Skill (SKILL.md-Prompt) | `crates/nimproxy-plugin` |
| ARR-02 | repo_mappings.json Schema v2 | `crates/nimproxy-plugin` |
| ARR-03 | Installer-CLI (Agent-Host-Erkennung) | `crates/nimproxy-plugin` |

### Wax (WX-01 … WX-10) — NEU

| ID | Feature | Ziel-Crate |
|---|---|---|
| WX-01 | Hybridsuche (BM25 + HNSW + RRF) | `crates/wax-speicher` |
| WX-02 | WAL-Crash-Recovery (Dual-Header A/B) | `crates/wax-speicher` |
| WX-03 | Strukturiertes Gedächtnis (EAV-Triples) | `crates/wax-speicher` |
| WX-04 | Session-Handoff (Cross-Session-Kontext) | `crates/wax-speicher` |
| WX-05 | MCP HTTP-Server (Multi-Agent) | `crates/wax-mcp` |
| WX-06 | Token-Budget-Assembly | `crates/wax-speicher` |
| WX-07 | Zeitraum-Filterung | `crates/wax-speicher` |
| WX-08 | Broker-Daemon (Unix-Socket-Multiplexer) | `crates/wax-mcp` |
| WX-09 | CLI-Werkzeuge (remember/recall/compact/backfill) | `crates/nimproxy-plugin` |
| WX-10 | Portable Einzeldatei (SHA-256, komprimiert) | `crates/wax-speicher` |

### prompt-enhancer-cli (PE-01 … PE-13) — NEU

| ID | Feature | Ziel-Crate |
|---|---|---|
| PE-01 | Provider-Abstraktion (Trait + Factory) | `crates/prompt-enhancer` |
| PE-02 | Streaming-Enhancement (tokio Stream) | `crates/prompt-enhancer` |
| PE-03 | Multi-Provider (Gemini/Copilot/Kilo/OpenCode) | `crates/prompt-enhancer` |
| PE-04 | Enhancement-Presets (concise/detailed/structured/coding) | `crates/prompt-enhancer` |
| PE-05 | History-Persistenz (JSON, UUID, Timestamp) | `crates/prompt-enhancer` |
| PE-06 | Config-Management (~/.prompt-enhancer/config.json) | `crates/prompt-enhancer` |
| PE-07 | Output-Formate (txt/json/md) | `crates/prompt-enhancer` |
| PE-08 | Copilot-OAuth-Auto-Detect | `crates/prompt-enhancer` |
| PE-09 | Modell-Cache (TTL 24h, models.dev) | `crates/prompt-enhancer` |
| PE-10 | Plattform-Clipboard (Windows/macOS/Linux) | `crates/nimproxy-plugin` |
| PE-11 | TUI-Navigation (State-Machine, ratatui) | `crates/prompt-enhancer` |
| PE-12 | Headless-Modus (-p flag, Exit-Codes) | `crates/prompt-enhancer` |
| PE-13 | Diagnostik-Logging (--verbose/--debug/--trace) | `crates/prompt-enhancer` |

---

## 6. Vollständiges Crate-Inventar (aktualisiert)

| Crate | Quell-Features | Typ | Rollout |
|---|---|---|---|
| `crates/plugin-core` | WSR-01 | Bibliothek | — |
| `crates/plugin-kontextkompressor` | HR-01…13 | Proxy+Web | Beta |
| `crates/plugin-rollout` | HR-05 | Web+CLI | Stable |
| `crates/plugin-bedrock-gateway` | HR-08 | Proxy | Canary |
| `crates/plugin-vertex-gateway` | HR-09 | Proxy | Canary |
| `crates/plugin-workflow-router` | WSR-02…06, 09, 10 | Web+CLI | Stable |
| `crates/plugin-workflow-memory` | WSR-07, 08 | Web+CLI | Beta |
| `crates/plugin-pack-verwaltung` | AA-01…05, 08, 10 | Web+CLI | Stable |
| `crates/plugin-guard-hook` | AA-06 | Proxy | Beta |
| `crates/plugin-session-banner` | AA-07 | CLI | Stable |
| `crates/plugin-quota-monitor` | AA-09 | Web | Stable |
| `crates/skill-router` | AF-01…08 | Web+Backend | Stable |
| `crates/mcp-gateway` | AF-07 | CLI-Binary | Stable |
| `crates/nimproxy-plugin` | AF-09, ARR-01…03, WX-09, PE-10 | CLI-Binary | Stable |
| `crates/wax-speicher` *(NEU)* | WX-01…04, 06, 07, 10 | Bibliothek | Beta |
| `crates/wax-mcp` *(NEU)* | WX-05, 08 | CLI-Binary | Beta |
| `crates/prompt-enhancer` *(NEU)* | PE-01…09, 11…13 | CLI-Binary | Stable |

**Gesamt: 17 neue Crates** (vorher 14)

---

## 7. Neue Aufgaben aus Wax- und prompt-enhancer-Analyse

### P2.9.1 — Wax-Speicher Grundgerüst

- **ID:** P2.9.1
- **Titel:** `crates/wax-speicher/` — nativer Rust-Speicher mit WAL
- **Beschreibung:** Implementiere WAL-Ring-Buffer mit Dual-Header A/B (Konzept aus Wax, kein Swift-Code). Dateiformat: Header + komprimierte Frames + TOC + Footer. Blake3-Checksummen. LZ4-Kompression via `lz4_flex`-Crate. `WaxStore`-Trait: `insert()`, `search_text()`, `search_vector()`, `search_hybrid()`, `delete()`, `flush()`. Alles neu in Rust — kein Swift-Code.
- **Abhängigkeiten:** P1.3.1
- **Zieldatei(en):** `crates/wax-speicher/src/`
- **Akzeptanzkriterium:** Unit-Test: WAL-Recovery nach simuliertem Absturz; SHA-256/Blake3-Integritätsprüfung; `cargo test -p wax-speicher` exit 0.
- **Status:** [ ] Offen

### P2.9.2 — Wax-Hybridsuche

- **ID:** P2.9.2
- **Titel:** BM25 + Vektor-HNSW + RRF-Fusion in Rust
- **Beschreibung:** BM25 via SQLite FTS5 (SQLx). HNSW-Vektorindex: `instant-distance`-Crate (pure Rust HNSW). RRF-Fusion (Reciprocal Rank Fusion): `score = Σ 1/(k + rank_i)`. Zeitraum-Filter `after_ms`/`before_ms`. Token-Budget-Assembly: greedy bis Limit.
- **Abhängigkeiten:** P2.9.1, P1.3.1, P1.4.1
- **Zieldatei(en):** `crates/wax-speicher/src/suche/`
- **Akzeptanzkriterium:** Test: 20 Dokumente, Hybridsuche liefert korrekte Top-5; Zeitraum-Filter schließt ältere Dokumente aus.
- **Status:** [ ] Offen

### P2.9.3 — Wax-MCP-Server

- **ID:** P2.9.3
- **Titel:** `crates/wax-mcp/` — MCP HTTP + stdio Server
- **Beschreibung:** MCP-Protokoll JSON-RPC 2.0 über stdio UND HTTP (Axum). Tools: `remember`, `recall`, `stats`, `session_open`, `session_end`. Unix-Socket-Broker-Daemon: ein Writer, viele Reader via `tokio::sync::RwLock`. Auth-Token für Non-Loopback-HTTP.
- **Abhängigkeiten:** P2.9.1, P2.7.1
- **Zieldatei(en):** `crates/wax-mcp/src/`
- **Akzeptanzkriterium:** MCP `initialize`+`tools/list`+`tools/call` via stdio; HTTP-Endpunkt auf 127.0.0.1:3000/mcp; Broker hält Writer-Lock korrekt.
- **Status:** [ ] Offen

### P2.10.1 — prompt-enhancer: Provider-Abstraktion + Engine

- **ID:** P2.10.1
- **Titel:** `crates/prompt-enhancer/` — Provider-Trait + Enhancement-Engine
- **Beschreibung:** `ProviderTrait`: `enhance()`, `enhance_stream()`, `available_models()`, `validate_credentials()`. Implementierungen: `GeminiProvider` (reqwest + Streaming), `CopilotProvider` (OpenAI-kompatibel, OAuth-Token-Datei-Auto-Erkennung), `KiloProvider` (SSE Streaming via reqwest), `OpenCodeProvider` (reqwest). `EnhancementEngine`: Provider-Routing, Streaming-Orchestrierung, History-Auto-Save. Presets: `concise`/`detailed`/`structured`/`coding`.
- **Abhängigkeiten:** P1.2.1
- **Zieldatei(en):** `crates/prompt-enhancer/src/`
- **Akzeptanzkriterium:** Unit-Tests mit Mock-HTTP für alle 4 Provider; Streaming liefert Chunks; Fallback bei fehlender API-Key-Konfiguration zeigt klare Fehlermeldung.
- **Status:** [ ] Offen

### P2.10.2 — prompt-enhancer: Config, History, CLI

- **ID:** P2.10.2
- **Titel:** Config-Persistenz, History-Manager und clap-CLI
- **Beschreibung:** `ConfigManager`: `~/.prompt-enhancer/config.json`, serde-Validierung, Defaults, Provider-Einzel-Konfiguration. `HistoryManager`: `~/.prompt-enhancer/history.json`, UUID, Timestamp, CRUD. CLI (clap): `enhance -p "text"`, `-o file`, `--output-format txt|json|md`, `--verbose 1-3`, `--debug`, `--trace`, `settings`, `history`. Clipboard: `std::process::Command` für plattformspezifische Tools.
- **Abhängigkeiten:** P2.10.1
- **Zieldatei(en):** `crates/prompt-enhancer/src/config.rs`, `crates/prompt-enhancer/src/history.rs`, `crates/prompt-enhancer/src/cli.rs`
- **Akzeptanzkriterium:** `prompt-enhancer --help` zeigt alle Subcommands; Config überlebt Restart; History speichert und lädt korrekt; Output-Formate txt/json/md korrekt.
- **Status:** [ ] Offen

---

## 8. Fortschrittsübersicht (aktualisiert v3.0.0)

### Phase × Status

| Phase | Offen | In Arbeit | Abgeschlossen | Gesamt |
|---|---:|---:|---:|---:|
| Phase 0 (Analyse & Planung) | 0 | 0 | 2 | 2 |
| Phase 1 (Kern-Infrastruktur) | 3 | 0 | 1 | 4 |
| Phase 2 (Recode Komponenten) | 19 | 0 | 0 | 19 |
| Phase 3 (Systemintegration) | 6 | 0 | 0 | 6 |
| Phase 4 (Qualitätssicherung) | 4 | 0 | 0 | 4 |
| Phase 5 (Finalisierung) | 2 | 0 | 0 | 2 |
| Phase 6 (Plugin-System) | 16 | 1 | 1 | 18 |
| **Gesamt** | **50** | **1** | **3** | **54** |

> **Gesamtfortschritt:** 3 / 54 × 100 = **5,6 %**

### Komponente × Implementierungsfortschritt

| Komponente | Crate | Analyse | Impl | Tests | Integration |
|---|---|---|---|---|---|
| AIForge/server | `skill-router` | ✅ | 0% | 0% | 0% |
| AIForge/recommender | `skill-router/recommender` | ✅ | 0% | 0% | 0% |
| AIForge/ingestion | `skill-router/ingestion` | ✅ | 0% | 0% | 0% |
| AIForge/gateway | `mcp-gateway` | ✅ | 0% | 0% | 0% |
| AgentRepoRouter | `nimproxy-plugin/skills` | ✅ | 0% | 0% | 0% |
| headroom (Kompression) | `plugin-kontextkompressor` | ✅ | 0% | 0% | 0% |
| headroom (Rollout) | `plugin-rollout` | ✅ | 0% | 0% | 0% |
| headroom (Bedrock) | `plugin-bedrock-gateway` | ✅ | 0% | 0% | 0% |
| Workflow-router | `plugin-workflow-router` | ✅ | 0% | 0% | 0% |
| Workflow-memory | `plugin-workflow-memory` | ✅ | 0% | 0% | 0% |
| anywhere-agents | `plugin-pack-verwaltung` | ✅ | 0% | 0% | 0% |
| **Wax (Speicher)** | **`wax-speicher`** | ✅ NEU | 0% | 0% | 0% |
| **Wax (MCP)** | **`wax-mcp`** | ✅ NEU | 0% | 0% | 0% |
| **prompt-enhancer** | **`prompt-enhancer`** | ✅ NEU | 0% | 0% | 0% |
| Plugin-Core | `plugin-core` | ✅ | 5% | 0% | 0% |

---

## 9. Nächste 5 fälligen Aufgaben

**P6.1.1 — plugin-core vollständig implementieren** *(höchste Priorität)*
`typen.rs`, `fehler.rs`, `registry.rs` schreiben. Blockiert alle Plugin-Crates.

**P1.2.1 — Fehlerbehandlungs-Strategie**
`docs/recode/ERROR_HANDLING.md` + minimale Error-Enums.
Parallel zu P6.1.1 möglich.

**P1.3.1 — DB-Infrastruktur klären**
SQLite + Vektorspeicher (sqlite-vss vs. instant-distance vs. usearch).
Blockiert skill-router und wax-speicher.

**P1.4.1 — Embedding-Strategie klären**
fastembed-rs vs. HTTP-Proxy zu Ollama.
Blockiert Recommender + wax-speicher Hybridsuche.

**P2.10.1 — prompt-enhancer Provider + Engine** *(parallel möglich nach P1.2.1)*
Einziges Crate ohne DB/Embedding-Abhängigkeit — frühest möglicher Start.

---

## 10. Unverifizierte Punkte

| Punkt | Unsicherheit | Maßnahme |
|---|---|---|
| 8. Vendor-Projekt | `ls vendor/` zeigt nur 7 Verzeichnisse | Pfad des 8. Projekts vom Nutzer erfragen |
| `sqlite-vss` Rust-Bindings | Stabilität unklar | P1.3.1 |
| `fastembed-rs` Binärgröße | Ungemessen | P1.4.1 |
| Dioxus für 60+ Web-Komponenten | Build-Komplexität | P2.3.1 PoC |
| `gix` Shallow-Clone-API | Ungeprüft | P2.2.1 |
| Wax: Linux-Build ohne CoreML | Metal/CoreML nur Apple — Rust-Reimplementierung braucht anderen Embedder | P1.4.1 |

---

## 11. Verbindliche Invarianten

1. **Kein Vendor-Code** — Nur Ideen, Konzepte, Invarianten; jede Zeile Rust ist neu
2. **Fail Closed** — System startet nicht bei korruptem Store; Plugin-Fehler isoliert
3. **Zero upstream rate violations** — nim-proxy-Core unverändert
4. **Wire format bewegt sich nicht** — keine Breaking Changes ohne Entscheidung
5. **Plugin-Isolation** — `catch_unwind` um jeden Plugin-Aufruf; Timeout 100ms
6. **Keine Geheimnisse in Logs** — API-Keys, OAuth-Tokens niemals geloggt
7. **Determinismus** — Gleiche Eingabe → gleiche Ausgabe in Kompressions- und Routing-Pfaden
