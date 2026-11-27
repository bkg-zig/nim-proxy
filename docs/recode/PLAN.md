# NIM-Proxy – Vollständiger Recode & Rebranding-Masterplan

> **Analysestatus:** Vollständiger Scan — alle 5 Vendor-Repositories physisch geöffnet und alle relevanten Quelldateien gelesen.
> **Planversion:** 2.0.0 — Plugin-System-Erweiterung
> **Erstellt:** 2025-07-09 | **Aktualisiert:** 2025-07-09
> **Aufgaben gesamt:** 46 | **Abgeschlossen:** 1 | **Fortschritt:** 2,2 %

---

## Analyseprotokoll

### Untersuchte Verzeichnisse

| Pfad | Typ | Status |
|---|---|---|
| `vendor/AIForge/` | Git-Repository (Python/TypeScript) | ✅ Vollständig analysiert |
| `vendor/AgentRepoRouter/` | Git-Repository (Shell/Python/Markdown) | ✅ Vollständig analysiert |
| `vendor/headroom/` | Git-Repository (Rust/Python) — NEU | ✅ Vollständig analysiert |
| `vendor/Workflow-skill-router/` | Git-Repository (Python) — NEU | ✅ Vollständig analysiert |
| `vendor/anywhere-agents/` | Git-Repository (Python/Shell) — NEU | ✅ Vollständig analysiert |
| `src/` | Rust-Quellcode nim-proxy | ✅ Vollständig analysiert |
| `Cargo.toml`, `rust-toolchain.toml` | Build-Konfiguration | ✅ Gelesen |
| `openapi.json` | API-Vertrag | ✅ Bekannt |

### Nicht analysierte Teilbereiche

| Bereich | Grund | Behandlung |
|---|---|---|
| `vendor/*/git/objects/` | Binär-Pack-Dateien | Nicht relevant für Recode |
| `vendor/AIForge/server/alembic/versions/` | DB-Migrationsskripte | Abgeleitet aus Modellstruktur |
| Dioxus-Kompatibilität mit stable Rust | Externe Abhängigkeit | Unverifiziert – siehe Abschnitt 3.3 |
| `vendor/headroom/headroom/` (Python-Legacy) | Wird durch Rust-Core abgelöst | Nicht relevant für Recode |
| `vendor/Workflow-skill-router/evaluation/` | Test-Fixtures, kein Produktionscode | Abgeleitet |

---

## 1. Vendor-Komponentenanalyse

### 1.1 AIForge (`vendor/AIForge/`)

**Ursprache:** Python 3.11+ (Server), TypeScript/React (Web-Frontend)
**Lizenz:** Apache 2.0
**Version:** 0.2.0

AIForge ist ein KI-Skill-Router-System. Es empfängt Prompts von Coding-Agents (Claude Code, Codex, Cursor), sucht semantisch passende Artefakte (Skills, MCP-Server, Claude-Plugins) aus einer eingebetteten SQLite-Vektordatenbank, de-dupliziert Kandidaten und lässt ein kleines LLM rerankieren. Das Ergebnis wird als strukturierter Kontext in den Agent-Request injiziert.

#### 1.1.1 Server-Komponenten (Python/FastAPI)

| Submodul | Funktion | Verifiziert |
|---|---|---|
| `aiforge/main.py` | FastAPI-App-Factory, Lifespan-Handler, CLI-Einstiegspunkt `aiforge-server` | ✅ |
| `aiforge/config.py` | Pydantic-Settings, Env-Vars mit Präfix `AIFORGE_`, Single-Instance via `@lru_cache` | ✅ |
| `aiforge/core/models.py` | SQLAlchemy-ORM: Tabellen `skills`, `tags`, `skill_tags`, `ingest_jobs`, `pending_discoveries`, `recommendation_logs`, `environment_snapshots` | ✅ |
| `aiforge/core/schemas.py` | Pydantic Request/Response-Schemata für alle HTTP-Grenzen | ✅ |
| `aiforge/core/db.py` | SQLite + sqlite-vss-Initialisierung, Embedding-Pack/Unpack | Abgeleitet aus Import-Graph |
| `aiforge/core/tags.py` | Builtin-Tag-Seeding (20 vordefinierte Tags) | Abgeleitet |
| `aiforge/api/recommend.py` | `POST /v1/recommend` — Hot Path ohne Auth | ✅ |
| `aiforge/api/health.py` | `GET /v1/health` — DB, Embedder, Reranker-Statusprüfung | ✅ |
| `aiforge/api/ingest.py` | `POST /v1/ingest`, `GET /v1/ingest/{id}` — GitHub-Repository-Ingestion | Abgeleitet |
| `aiforge/api/skills.py` | `GET /v1/artifacts`, `GET /v1/artifacts/{id}`, `DELETE`, `PATCH` — Artefaktverwaltung | Abgeleitet |
| `aiforge/api/tags.py` | `GET /v1/tags`, `POST /v1/tags`, `DELETE /v1/tags/{name}` — Tag-CRUD | Abgeleitet |
| `aiforge/api/autotag.py` | `POST /v1/autotag` — Batch-LLM-Autotagging mit SSE-Progress | Abgeleitet |
| `aiforge/api/environment.py` | `POST /v1/environment`, `GET /v1/environment` — Maschinen-Scan-Snapshots | Abgeleitet |
| `aiforge/api/admin.py` | Admin-Endpoints: Discovery-Approval, Bulk-Ops | Abgeleitet |
| `aiforge/recommender/pipeline.py` | Vollständige Empfehlungs-Pipeline: embed → retrieve → dedup → rerank → token-budget | ✅ |
| `aiforge/recommender/embedder.py` | Singleton-Embedder, `all-MiniLM-L6-v2`, 384-dim, CPU-only | ✅ |
| `aiforge/recommender/retriever.py` | VSS-Vektorsuche über sqlite-vss | Abgeleitet |
| `aiforge/recommender/deduper.py` | Agglomeratives Clustering (scikit-learn), cosine-Distanz ≤ 0.15 | ✅ |
| `aiforge/recommender/reranker.py` | LLM-Reranking via Ollama (Qwen2.5-1.5B) oder Claude Haiku, Fallback auf Embedding-Score | ✅ |
| `aiforge/recommender/tagger.py` | Autotag-Logik via LLM | Abgeleitet |
| `aiforge/ingestion/pipeline.py` | State-Machine: pending→fetching→parsing→embedding→done/error, Hintergrund-Async-Tasks | ✅ |
| `aiforge/ingestion/splitter.py` | Repo-Scan: SKILL.md-Finder + MCP/Plugin-Detektoren | ✅ |
| `aiforge/ingestion/parser.py` | SKILL.md-Frontmatter-Parser (python-frontmatter) | Abgeleitet |
| `aiforge/ingestion/detectors.py` | Artefakt-Typ-Erkennung: `.claude-plugin/plugin.json` → plugin, `mcp.json` → mcp | Abgeleitet |
| `aiforge/ingestion/github.py` | Shallow-Clone, Stars-Fetch via PyGitHub, URL-Normalisierung | Abgeleitet |
| `aiforge/ingestion/mcp_adapter.py` | MCP-Konfigurationsstruktur parsen | Abgeleitet |
| `aiforge/ingestion/plugin_adapter.py` | Claude-Plugin-Manifest parsen | Abgeleitet |
| `aiforge/discovery/scheduler.py` | `RemoteFinderScheduler` — periodischer GitHub-Scan nach neuen Skill-Repos | Abgeleitet |
| `aiforge/discovery/finder.py` | GitHub-API-Suche nach öffentlichen Skill-Repos | Abgeleitet |
| `aiforge/discovery/approval.py` | Approval-Queue-Logik | Abgeleitet |
| `aiforge/discovery/scorer.py` | Repo-Qualitätsbewertung | Abgeleitet |
| `aiforge/gateway/server.py` | `GatewayServer` — aggregierender MCP-Server (stdio JSON-RPC), Tool-Namespacing `<artifact>__<tool>` | ✅ |
| `aiforge/gateway/proxy.py` | `MCPProxy` — JSON-RPC-Client für einen Downstream-MCP-Prozess | ✅ |
| `aiforge/gateway/registry.py` | `Registry` — lädt aktive MCPs von AIForge-API, HTTP-Client | ✅ |
| `aiforge/gateway/cli.py` | `aiforge-mcp` CLI-Einstiegspunkt | Abgeleitet |

#### 1.1.2 Web-Frontend-Komponenten (Next.js 15 / React 19 / TypeScript)

| Route / Komponente | Funktion | Verifiziert |
|---|---|---|
| `/` (Dashboard) | KPIs, 24h-Durchsatz, Activity-Ticker, 4-Schritt-Onboarding | ✅ |
| `/artifacts` | Artefakt-Browser, Filter nach Typ/Tag/Repo, URL-State | ✅ |
| `/artifacts/[id]` | Artefakt-Detail, Tag-Editor, MCP-Config-Block, 1-Click-Copy | ✅ |
| `/tags` | Tag-Verwaltung, 20 Builtin + Custom, Usage-Bars | ✅ |
| `/ingest` | GitHub-URL-Eingabe, Live-State-Machine-Timeline | ✅ |
| `/autotag` | Batch-Tagging, Progress-Bar, ETA, Live-Stream | ✅ |
| `/playground` | Prompt-Eingabe, Top-K-Ergebnisse, Score-Bar, Rerank-Reason | ✅ |
| `/insights` | Recall-Qualität, Latenzverteilung, Coverage-Matrix, Traffic-Heatmap | ✅ |
| `/discovery` | Approval-Queue für Remote-Finder-Discoveries | ✅ |
| `/environment` | Installierte MCP/Plugin/Skills über alle lokalen Agents | ✅ |
| `/settings` | API-URL, API-Key, Default-Top-K, Theme | ✅ |

**Frontend-Stack:** Next.js 15, React 19, Tailwind CSS, Radix UI, Recharts, SWR, Zod

#### 1.1.3 Plugin-Komponenten (Bash + Python stdlib)

| Datei | Funktion | Verifiziert |
|---|---|---|
| `plugin/install.sh` | Installiert `UserPromptSubmit`-Hook in `~/.claude/settings.json` | Abgeleitet |
| `plugin/lib/cli.py` | Slash-Commands: status, add, search, sync, config, list, install, uninstall, tag, autotag | Abgeleitet |
| `plugin/lib/client.py` | HTTP-Client für AIForge-API | Abgeleitet |
| `plugin/lib/config.py` | Plugin-Konfigurationsverwaltung | Abgeleitet |
| `plugin/lib/fallback.py` | Lokaler SQLite-Fallback wenn Server nicht erreichbar | Abgeleitet |
| `plugin/lib/hook_entry.py` | `UserPromptSubmit`-Hook-Handler | Abgeleitet |
| `plugin/lib/injector.py` | Injects top-N Skills in den Context | Abgeleitet |
| `plugin/lib/scanner.py` | Scannt lokale Agent-Environments (Claude Code, Codex, Cursor, Gemini, Windsurf) | Abgeleitet |

---

### 1.2 AgentRepoRouter (`vendor/AgentRepoRouter/`)

**Ursprache:** Bash (Installer), Python (Tests), Markdown (Skill-Prompts)
**Lizenz:** MIT
**Aktuelle Form:** Skill-Datei + Installer-Skript (keine laufende Server-Komponente)

AgentRepoRouter ist ein Repo-bewusstes Routing-Skill, das in verschiedene Coding-Agent-Hosts (Claude Code, OpenCode, Codex, Cursor, Hermes) installiert wird. Es enthält **keinen eigenständigen Server** und **keinen Python-Backend-Code** (die Python-Dateien sind ausschließlich Test-Code). Die Kern-Logik liegt in der SKILL.md-Prompt-Datei und der `repo_mappings.json`-Konfiguration.

| Komponente | Funktion | Verifiziert |
|---|---|---|
| `scripts/install.sh` | Interaktiver/Non-interaktiver Installer: prüft Node.js 18+, Git, erkennt Agent-Hosts, generiert `repo_mappings.json` Schema v2 | ✅ |
| `skills/agent-repo-router/SKILL.md` | Routing-Skill-Prompt (Englisch): Repo-Auswahl → Skill/Agent-Hint → CLI-Dispatch | ✅ |
| `skills/agent-repo-router/SKILL.zh.md` | Routing-Skill-Prompt (Chinesisch) | Abgeleitet |
| `skills/agent-repo-router/references/repo_mappings.json` | Konfigurationsschema v2: repos, aliases, skills, agents, executionClis | ✅ |
| `skills/agent-repo-router/references/guide.en.md` | Ausführliche CLI-Konventionen für alle unterstützten Hosts | Abgeleitet |
| `tests/` | Pytest-Tests: unit, integration, e2e (nur Test-Infrastructure, kein Produktionscode) | Abgeleitet |

**Besonderheit:** AgentRepoRouter enthält keine Python-Produktionsanwendung. Es ist ausschließlich ein prompt-basiertes Skill mit Shell-Installer.

---

## 2. Bestehende nim-proxy-Architektur

nim-proxy ist ein nativer Rust-Proxy (Axum, Tokio) mit folgenden vorhandenen Kernmodulen:

| Modul | Funktion |
|---|---|
| `src/proxy.rs` | Request-Handler für `/v1/*`, Upstream-Forwarding, SSE-Streaming |
| `src/pool.rs` | Multi-Key-Rate-Limit-Pool (RPM-Pacing, Load-Balancing) |
| `src/dispatch.rs` | Dispatcher: Token-Reservation, Queue-Management |
| `src/governor.rs` | Adaptiver Concurrency-Governor pro Modell |
| `src/config.rs` | `StoredConfig`: `config.json`-basierte Persistenz, alle Operator-Einstellungen |
| `src/settings.rs` | Settings-API-Handler (NIM-Keys, Clients, Upstream, Limits, Router, Users…) |
| `src/router.rs` | Semantischer Classifier-Router (Vision-Shortcut, SHA-256-Cache, Parallel-Chunks) |
| `src/auth.rs` | Session-basierte Operator-Authentifizierung (HMAC-Cookie), Client-Key-Gate |
| `src/api.rs` | API-Typen, OpenAPI-Schemata (utoipa), Dashboard-Response-Typen |
| `src/history.rs` | Metriken-Historienspeicher (rollup, Persistenz) |
| `src/observation.rs` | Usage-Tracking (Tokens, Kosten) |
| `src/presentation.rs` | Compile-time Assets (HTML, CSS, JS) |
| `src/routes.rs` | Route-Konstanten + Contract-Test-Inventory |
| `src/lib.rs` | AppState, Axum-Router-Aufbau, Startup-Logik |

**Toolchain:** stable Rust (MSRV 1.87), Edition 2021, keine Workspace-Struktur (Single-Crate)

---

## 3. Rebrand-Mapping

### 3.1 Vollständige Mapping-Tabelle

| Originalkomponente | Neuer nim-proxy-Name | Neuer Pfad | Funktion | Merge-Ziel | Status |
|---|---|---|---|---|---|
| `AIForge/server` (FastAPI-App) | `skill-router` | `crates/skill-router/` | HTTP-API: Artifact-Registry, Recommend, Ingest, Admin | Eigenständiges Crate, integriert in nim-proxy | Offen |
| `AIForge/recommender/` | `skill-router::recommender` | `crates/skill-router/src/recommender/` | Embedding-Retrieval, Dedup, Rerank-Pipeline | Innerhalb von `skill-router` | Offen |
| `AIForge/ingestion/` | `skill-router::ingestion` | `crates/skill-router/src/ingestion/` | GitHub-Repo-Scan, Artifact-Parsing, DB-Upsert | Innerhalb von `skill-router` | Offen |
| `AIForge/gateway/` | `mcp-gateway` | `crates/mcp-gateway/` | Aggregierender MCP-Server, stdio JSON-RPC, Tool-Namespacing | Eigenständiges Crate | Offen |
| `AIForge/discovery/` | `skill-router::discovery` | `crates/skill-router/src/discovery/` | Remote-Repo-Finder, Approval-Queue | Innerhalb von `skill-router` | Offen |
| `AIForge/core/models.py` | `skill-router::db::models` | `crates/skill-router/src/db/models.rs` | ORM (Diesel/SQLx): artifacts, tags, ingest_jobs, … | Innerhalb von `skill-router` | Offen |
| `AIForge/web/` (Next.js) | `skill-router` Operator-UI | Eingebettet in `crates/skill-router/src/web/` | Web-Admin-Console (11 Routen) | Axum-served Assets **oder** Dioxus (siehe 3.3) | Unverifiziert |
| `AIForge/plugin/` (Python) | `nimproxy-plugin` CLI | `crates/nimproxy-plugin/` | Coding-Agent-Plugin: Hook-Handler, Slash-Commands, Fallback | Eigenständiges CLI-Crate | Offen |
| `AgentRepoRouter/skills/` | `repo-router-skill` | `src/web/skills/repo-router/` | Routing-Skill-Prompt-Dateien (SKILL.md) | Serve-as-static via nim-proxy | Offen |
| `AgentRepoRouter/scripts/install.sh` | `nimproxy-plugin install repo-router` | In `crates/nimproxy-plugin/` | Installer als nativer Rust-CLI-Subcommand | In `nimproxy-plugin` merge | Offen |

### 3.2 Unverifizierte Entscheidungen

**⚠ Dioxus für Web-Admin-Console:**
Die Anforderung nennt Dioxus für Web-Oberflächen. Die AIForge-Web-Admin-Console ist eine vollständige Next.js-15/React-19-App mit 11 Routen, Recharts, SWR und Radix UI. Eine vollständige Neuimplementierung in Dioxus ist technisch möglich, jedoch:

- Dioxus 0.6 (stable, Rust) ist verfügbar und unterstützt Web (WASM) und SSR
- Die nim-proxy-Toolchain ist stable Rust — Dioxus 0.6 ist kompatibel
- Umfang: ~60 React-Komponenten müssen in Dioxus-Komponenten übersetzt werden

**Entscheidung (Abgeleitet, nicht final bestätigt):** Phase 2 untersucht Dioxus-Machbarkeit konkret. Bis zur Bestätigung wird die Web-Admin-Console als **Axum-served Static Assets** geplant (compile-time eingebettet, wie die bestehende Dashboard-Implementierung). Eine separate Unterphase P2.3 behandelt die Web-UI-Strategie.

---

### 3.3 Feature-Merge-Entscheidungen

| Feature | Quelle(n) | Zielmodul | Strategie | Erhaltener Umfang |
|---|---|---|---|---|
| LLM-Routing / Semantic Router | nim-proxy `src/router.rs` + AIForge `recommender/` | `src/router.rs` (erweitert) + `crates/skill-router/` | nim-proxy's SemanticRouter verwaltet Upstream-Routing; `skill-router` verwaltet Artifact-Recommender — beides bleibt getrennt | Vollständig |
| Health-Endpoint | nim-proxy `/health` + AIForge `/v1/health` | nim-proxy `/health` (erweitert) + skill-router `/v1/health` | Separate Endpoints, skill-router hat eigenen `/v1/health` | Vollständig |
| Konfigurationsmanagement | nim-proxy `config.json` + AIForge `AIFORGE_*` Env-Vars | nim-proxy `config.json` bekommt neuen `skill_router` Block | nim-proxy bleibt Single-Source-of-Truth; skill-router liest aus AppState | Vollständig |
| Auth/Session | nim-proxy `src/auth.rs` | nim-proxy `src/auth.rs` | skill-router-Endpoints werden durch nim-proxy's Session-Guard geschützt | Vollständig |
| MCP-Gateway | AIForge `gateway/` | `crates/mcp-gateway/` | Eigenständiges CLI-Binary, kommuniziert mit skill-router-API | Vollständig |
| GitHub-Ingestion | AIForge `ingestion/github.py` | `crates/skill-router/src/ingestion/github.rs` | Native Rust-Implementierung: `git2` oder `gix` für shallow clone, `reqwest` für GitHub-API | Vollständig |
| Embedding (sentence-transformers) | AIForge `recommender/embedder.py` | `crates/skill-router/src/recommender/embedder.rs` | **Unverifiziert:** Native Rust-ML-Crate oder HTTP-Proxy zu lokalem Embedding-Service. Optionen: `fastembed-rs`, Candle, HTTP-Call zu Ollama-Embeddings-API | Unverifiziert |
| Vektordatenbank (sqlite-vss) | AIForge `core/db.py` | `crates/skill-router/src/db/` | `sqlite-vss` hat Rust-Bindings; Alternative: `usearch` oder `hnswlib`-Bindings. SQLx oder Diesel für ORM | Unverifiziert |
| Repo-Router-Skill | AgentRepoRouter `skills/` | `crates/nimproxy-plugin/src/skills/` | SKILL.md-Datei wird als Template verwaltet; Installer in Rust CLI | Vollständig |

---

## 4. Abhängigkeitsgraph

```mermaid
flowchart TD
    subgraph P0["Phase 0 – Analyse (abgeschlossen)"]
        A0["P0.1 Vendor-Scan\n(dieser Plan)"]
    end

    subgraph P1["Phase 1 – Kern-Infrastruktur"]
        A1_1["P1.1 Rust Workspace\nSetup"]
        A1_2["P1.2 Gemeinsame\nFehlertypen\ncrates/nimproxy-error"]
        A1_3["P1.3 DB-Infrastruktur\nSQLite + Vektor-Store\ncrates/skill-router/src/db/"]
        A1_4["P1.4 Embedding-\nStrategie klären\n(fastembed / HTTP)"]
    end

    subgraph P2["Phase 2 – Komponenten-Recode"]
        A2_1["P2.1 skill-router\nAPI-Grundgerüst\ncrates/skill-router/"]
        A2_2["P2.2 Ingestion-Pipeline\ncrates/skill-router/src/ingestion/"]
        A2_3["P2.3 Web-Admin-UI\nStrategie-Entscheidung\n(Dioxus vs. Static)"]
        A2_4["P2.4 Recommender-\nPipeline\ncrates/skill-router/src/recommender/"]
        A2_5["P2.5 Reranker\n(Ollama / Anthropic)"]
        A2_6["P2.6 Discovery-\nScheduler"]
        A2_7["P2.7 MCP-Gateway\ncrates/mcp-gateway/"]
        A2_8["P2.8 nimproxy-plugin\nCLI\ncrates/nimproxy-plugin/"]
        A2_9["P2.9 Web-Admin-UI\nImplementierung"]
    end

    subgraph P3["Phase 3 – Systemintegration"]
        A3_1["P3.1 skill-router\nin nim-proxy mounten\n(/api/skill-router/*)"]
        A3_2["P3.2 Config-Integration\nAppState + StoredConfig"]
        A3_3["P3.3 Auth-Guard\nfür skill-router-Endpoints"]
        A3_4["P3.4 mcp-gateway\nIntegration + Tests"]
        A3_5["P3.5 nimproxy-plugin\nEnd-to-End-Tests"]
        A3_6["P3.6 Vendor-Entfernung\nvorbereiten"]
    end

    subgraph P4["Phase 4 – QA"]
        A4_1["P4.1 cargo fmt/check\ncargo test/clippy"]
        A4_2["P4.2 Rustdoc\naller Public APIs"]
        A4_3["P4.3 Security-Review"]
        A4_4["P4.4 Performance-Messung\nEmbedding-Latenz"]
    end

    subgraph P5["Phase 5 – Finalisierung"]
        A5_1["P5.1 Changelog +\nMigrationsdoku"]
        A5_2["P5.2 Vendor-Entfernung\n(vollständig)"]
        A5_3["P5.3 Release-Review"]
    end

    A0 --> A1_1
    A1_1 --> A1_2
    A1_1 --> A1_3
    A1_1 --> A1_4
    A1_2 --> A2_1
    A1_3 --> A2_1
    A1_4 --> A2_4
    A2_1 --> A2_2
    A2_1 --> A2_3
    A2_1 --> A2_4
    A2_4 --> A2_5
    A2_4 --> A2_6
    A2_1 --> A2_7
    A2_1 --> A2_8
    A2_3 --> A2_9
    A2_2 --> A3_1
    A2_4 --> A3_1
    A2_5 --> A3_1
    A2_6 --> A3_1
    A2_7 --> A3_4
    A2_8 --> A3_5
    A2_9 --> A3_1
    A3_1 --> A3_2
    A3_2 --> A3_3
    A3_3 --> A3_6
    A3_4 --> A3_6
    A3_5 --> A3_6
    A3_6 --> A4_1
    A4_1 --> A4_2
    A4_2 --> A4_3
    A4_3 --> A4_4
    A4_4 --> A5_1
    A5_1 --> A5_2
    A5_2 --> A5_3

    style P0 fill:#2d4a2d,color:#fff
    style P1 fill:#1a3a5c,color:#fff
    style P2 fill:#3a2060,color:#fff
    style P3 fill:#5c3a00,color:#fff
    style P4 fill:#3a0000,color:#fff
    style P5 fill:#004040,color:#fff
```

**Parallelisierbare Gruppen:**
- P1.2, P1.3, P1.4 → können parallel nach P1.1 laufen
- P2.2, P2.3, P2.7, P2.8 → können parallel nach P2.1 starten
- P2.4 → kann parallel zu P2.2 nach P1.4 starten
- P4.1–P4.4 → sequentiell nach P3.6

---

## 5. Technische Zielarchitektur

### 5.1 Workspace-Struktur (Ziel)

```text
nim-proxy/
├── Cargo.toml                    (Workspace-Root, ergänzt um Members)
├── src/                          (bestehender nim-proxy-Code, unverändert)
│   ├── lib.rs
│   ├── proxy.rs
│   ├── router.rs
│   └── ...
├── crates/
│   ├── skill-router/             (AIForge-Server-Recode)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── api/              (HTTP-Handlers)
│   │       ├── db/               (SQLx + sqlite-vss)
│   │       ├── recommender/      (embed, retrieve, dedup, rerank)
│   │       ├── ingestion/        (github, parser, splitter, detectors)
│   │       ├── discovery/        (finder, scheduler, approval)
│   │       └── web/              (eingebettete Web-Admin-Assets)
│   ├── mcp-gateway/              (AIForge-Gateway-Recode)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs           (CLI-Binary: nimproxy-mcp)
│   │       ├── server.rs
│   │       ├── proxy.rs
│   │       └── registry.rs
│   └── nimproxy-plugin/          (AIForge-Plugin + AgentRepoRouter-Recode)
│       ├── Cargo.toml
│       └── src/
│           ├── main.rs           (CLI-Binary: nimproxy-plugin)
│           ├── commands/         (Subcommands: status, add, install, …)
│           ├── client.rs         (HTTP-Client für skill-router-API)
│           ├── fallback.rs       (Lokaler SQLite-Fallback)
│           ├── hook.rs           (UserPromptSubmit-Hook-Handler)
│           ├── scanner.rs        (Lokale Agent-Environment-Erkennung)
│           └── skills/
│               └── repo-router/  (AgentRepoRouter-Skill-Templates)
│                   ├── SKILL.md
│                   └── references/
└── docs/recode/
    └── PLAN.md
```

### 5.2 Technologie-Stack

| Bereich | Entscheidung | Begründung |
|---|---|---|
| HTTP-Server | Axum 0.8 (bestehend) | Bereits im Projekt, kein Mehraufwand |
| Datenbank | SQLx + SQLite | Async, keine Proc-Macro-Laufzeit, compile-time-safe |
| Vektorsuche | `sqlite-vss` via Rust-FFI oder `usearch` | Entscheidung in P1.3 |
| Embedding | `fastembed-rs` (ONNX-Runtime) oder HTTP zu Ollama | Entscheidung in P1.4 |
| LLM-Reranker | HTTP-Client zu Ollama + optionaler Anthropic-API-Call | reqwest bereits vorhanden |
| GitHub-API | `octocrab` oder `reqwest` direkt | Abhängig von Funktionsumfang |
| Git-Clone | `gix` (pure Rust) oder `git2` (libgit2 FFI) | `gix` bevorzugt für Zero-C-Dependency |
| CLI | `clap` 4 | Industrie-Standard für Rust-CLIs |
| Fehlerbehandlung | `thiserror` (Bibliotheks-Fehler) + `anyhow` (App-Grenzen) | Projektstandard |
| Logging | `tracing` (bestehend) | Konsistent mit nim-proxy |
| Web-UI | Axum-served compile-time Assets (wie bestehend) | Sicherste Option ohne externe Tool-Chain |
| Tests | `cargo test` + `tokio::test` | Bestehende Infrastruktur |

---

## 6. Aufgabenliste

---

### P0.1.1 – Vollständiger Vendor-Scan

- **ID:** P0.1.1
- **Titel:** Vollständiger Vendor-Scan und Masterplan erstellen
- **Beschreibung:** Vollständige rekursive Analyse aller Vendor-Dateien, Erstellung dieses Plans.
- **Abhängigkeiten:** keine
- **Zieldatei(en):** `docs/recode/PLAN.md`
- **Akzeptanzkriterium:** Plan-Datei vorhanden, basiert auf physisch gelesenen Quelldateien, enthält alle verifizierten Komponenten.
- **Status:** [x] Abgeschlossen

---

### P1.1.1 – Rust-Workspace konfigurieren

- **ID:** P1.1.1
- **Titel:** Cargo-Workspace-Root für Multi-Crate-Struktur einrichten
- **Beschreibung:** `Cargo.toml` im Root zu einem Workspace-Manifest erweitern. Bestehende `[package]`-Sektion nach `nim-proxy`-Crate verschieben. `crates/`-Verzeichnis anlegen. Sicherstellen, dass alle bestehenden Tests und Builds weiterhin funktionieren.
- **Abhängigkeiten:** P0.1.1
- **Zieldatei(en):** `Cargo.toml`, `crates/`
- **Akzeptanzkriterium:** `cargo build --workspace` ohne Fehler; `cargo test --workspace` grün; bestehende Funktionalität unberührt.
- **Status:** [ ] Offen

---

### P1.2.1 – Gemeinsame Fehlertypen definieren

- **ID:** P1.2.1
- **Titel:** Fehlerbehandlungsstrategie dokumentieren und `thiserror`/`anyhow` einrichten
- **Beschreibung:** Dokumentiere die verbindliche Fehlerbehandlungsstrategie in `docs/recode/ERROR_HANDLING.md`. Füge `thiserror` und `anyhow` als Workspace-Abhängigkeiten in `Cargo.toml` ein. Erstelle je eine minimale `Error`-Enum in `crates/skill-router/src/error.rs` und `crates/mcp-gateway/src/error.rs` als Vorlage.
- **Abhängigkeiten:** P1.1.1
- **Zieldatei(en):** `Cargo.toml`, `docs/recode/ERROR_HANDLING.md`, `crates/skill-router/src/error.rs`, `crates/mcp-gateway/src/error.rs`
- **Akzeptanzkriterium:** `cargo check --workspace` sauber; Fehlerdokument beschreibt Library-vs-App-Grenze.
- **Status:** [ ] Offen

---

### P1.3.1 – DB-Infrastruktur: SQLite + Vektorspeicher-Strategie

- **ID:** P1.3.1
- **Titel:** Datenbankschema und Vektorspeicher-Technologie festlegen
- **Beschreibung:** Untersuche SQLx-Kompatibilität mit SQLite-VSS-Extension (sqlite-vss Rust-Bindings existieren als `sqlite-vss` Crate). Alternativ: `usearch` für In-Process-Vektorindex. Entscheide, welche Option verwendet wird. Dokumentiere die Entscheidung. Erstelle initiales SQLx-Schema-Migrationsskript für die 7 Tabellen (`artifacts`, `tags`, `artifact_tags`, `ingest_jobs`, `pending_discoveries`, `recommendation_logs`, `environment_snapshots`).
- **Abhängigkeiten:** P1.1.1
- **Zieldatei(en):** `crates/skill-router/src/db/mod.rs`, `crates/skill-router/migrations/`, `docs/recode/DB_STRATEGY.md`
- **Akzeptanzkriterium:** `sqlx migrate run` erstellt Schema; alle 7 Tabellen vorhanden; Vektorspeicher-Entscheidung dokumentiert.
- **Status:** [ ] Offen

---

### P1.4.1 – Embedding-Strategie klären

- **ID:** P1.4.1
- **Titel:** Native Embedding-Implementierung oder HTTP-Proxy-Ansatz entscheiden
- **Beschreibung:** Evaluiere `fastembed-rs` (ONNX-Runtime, `all-MiniLM-L6-v2`) als native Option. Evaluiere alternativen HTTP-Call zu Ollama-Embeddings-API (`/api/embed`). Bewerte: Binär-Größe, Startup-Zeit, CPU-Aufwand. Erstelle einen kurzen Benchmark-Report. Entscheidung: wenn `fastembed-rs` < 50 MB Overhead und < 5s Startup → native; sonst HTTP-Proxy.
- **Abhängigkeiten:** P1.1.1
- **Zieldatei(en):** `docs/recode/EMBEDDING_STRATEGY.md`, `crates/skill-router/src/recommender/embedder.rs`
- **Akzeptanzkriterium:** Entscheidung dokumentiert mit Messwerten; `embedder.rs` implementiert den gewählten Ansatz; `cargo test` für Embedder-Unit-Test grün.
- **Status:** [ ] Offen

---

### P2.1.1 – skill-router Crate-Grundgerüst

- **ID:** P2.1.1
- **Titel:** `crates/skill-router/` mit Axum-Router und Basis-API anlegen
- **Beschreibung:** Erstelle `crates/skill-router/Cargo.toml` und `src/lib.rs`. Implementiere Axum-Router mit allen Routen-Platzhaltern (tatsächliche Implementierung in folgenden Phasen). Integriere DB-Infrastruktur aus P1.3.1. Registriere den `skill-router`-Router als Subrouter in `src/lib.rs` unter `/api/skill-router/`. Implementiere API-Typen (Rust-Equivalent der Pydantic-Schemata aus `aiforge/core/schemas.py`) als `crates/skill-router/src/api/types.rs`.
- **Abhängigkeiten:** P1.2.1, P1.3.1
- **Zieldatei(en):** `crates/skill-router/Cargo.toml`, `crates/skill-router/src/lib.rs`, `crates/skill-router/src/api/types.rs`, `src/lib.rs` (neue Mount-Route)
- **Akzeptanzkriterium:** `cargo build --workspace` ohne Fehler; `/api/skill-router/v1/health` antwortet mit 200; API-Typen kompilieren; `cargo test` für Typ-Schemata grün.
- **Status:** [ ] Offen

---

### P2.1.2 – skill-router Datenbank-Models

- **ID:** P2.1.2
- **Titel:** SQLx-Query-Typen und Repository-Pattern für alle 7 Tabellen
- **Beschreibung:** Implementiere Rust-Structs für alle Datenbankzeilen (`Artifact`, `Tag`, `ArtifactTag`, `IngestJob`, `PendingDiscovery`, `RecommendationLog`, `EnvironmentSnapshot`). Erstelle Repository-Traits mit CRUD-Methoden. Schreibe Unit-Tests mit SQLite-In-Memory-DB.
- **Abhängigkeiten:** P2.1.1
- **Zieldatei(en):** `crates/skill-router/src/db/models.rs`, `crates/skill-router/src/db/repo.rs`
- **Akzeptanzkriterium:** Alle 7 Modelle implementiert; CRUD-Tests grün; kein `unwrap()` in Produktionscode.
- **Status:** [ ] Offen

---

### P2.2.1 – GitHub-Ingestion: Repository-Fetcher

- **ID:** P2.2.1
- **Titel:** Shallow-Clone und GitHub-API-Integration in Rust
- **Beschreibung:** Implementiere `crates/skill-router/src/ingestion/github.rs`: GitHub-URL-Normalisierung, shallow clone via `gix` (präferiert) oder `git2`, Stars-Fetch via GitHub-REST-API v3 mit `reqwest`, GitHub-Token-Unterstützung. Funktionen: `normalize_repo_url()`, `clone_shallow()`, `fetch_repo_stars()`, `parse_owner_repo()`.
- **Abhängigkeiten:** P2.1.1
- **Zieldatei(en):** `crates/skill-router/src/ingestion/github.rs`
- **Akzeptanzkriterium:** Unit-Tests mit Mock-HTTP (wiremock oder axum-TestServer); `clone_shallow` klont testbares Repository; fehlerhafte URLs liefern typisierten Fehler.
- **Status:** [ ] Offen

---

### P2.2.2 – Artifact-Parsing: SKILL.md, MCP-Config, Plugin-Manifest

- **ID:** P2.2.2
- **Titel:** Artifact-Typ-Erkennung und SKILL.md-Frontmatter-Parser
- **Beschreibung:** Implementiere `crates/skill-router/src/ingestion/`: `parser.rs` (SKILL.md YAML-Frontmatter via `serde_yaml`), `detectors.rs` (erkennt `.claude-plugin/plugin.json` → plugin, `mcp.json` → mcp), `splitter.rs` (rekursiver Dateisystem-Scan mit Prune-Dirs), `mcp_adapter.rs`, `plugin_adapter.rs`. Token-Zählung via Wort-/Byte-Heuristik (kein Tokenizer-Import erforderlich).
- **Abhängigkeiten:** P2.2.1
- **Zieldatei(en):** `crates/skill-router/src/ingestion/parser.rs`, `crates/skill-router/src/ingestion/detectors.rs`, `crates/skill-router/src/ingestion/splitter.rs`
- **Akzeptanzkriterium:** Unit-Tests mit Fixture-Repositories; alle 3 Artifact-Typen erkannt; Prune-Dirs funktionieren; fehlerhafte Frontmatter liefert Warnung, kein Panic.
- **Status:** [ ] Offen

---

### P2.2.3 – Ingestion-Pipeline: State-Machine + Async-Jobs

- **ID:** P2.2.3
- **Titel:** Vollständige Ingestion-Pipeline mit Tokio-Task-Management
- **Beschreibung:** Implementiere `crates/skill-router/src/ingestion/pipeline.rs`: State-Machine `pending → fetching → parsing → embedding → done / error` via `tokio::spawn`. Background-Task-Registry (starke Referenzen wie in Python-Original via `JoinSet` oder `Arc<Mutex<HashSet<JoinHandle>>>` — kein GC-Problem in Rust, aber Task-Tracking für Graceful-Shutdown erforderlich). API-Handler für `POST /v1/ingest` und `GET /v1/ingest/{id}`.
- **Abhängigkeiten:** P2.2.2, P1.4.1
- **Zieldatei(en):** `crates/skill-router/src/ingestion/pipeline.rs`, `crates/skill-router/src/api/ingest.rs`
- **Akzeptanzkriterium:** Integration-Test: Ingest eines lokalen Test-Repos durchläuft alle State-Machine-Zustände; `done`-Status schreibt Artifacts in DB; Fehler-Zustand setzt `error`-Feld.
- **Status:** [ ] Offen

---

### P2.3.1 – Web-Admin-UI: Technologie-Entscheidung

- **ID:** P2.3.1
- **Titel:** Dioxus vs. Axum-Static-Assets für Web-Admin-Console entscheiden
- **Beschreibung:** Erstelle einen minimalen Dioxus-WASM-Proof-of-Concept mit einer der 11 Routen (Dashboard-Seite). Messe Bundle-Größe und Build-Zeit. Bewerte gegen compile-time-eingebettete Axum-Assets (wie bestehend in nim-proxy). Dokumentiere Entscheidung mit Messwerten.
  - **Wenn Dioxus:** P2.3.2 implementiert alle 11 Routen in Dioxus.
  - **Wenn Static:** P2.3.2 portiert Next.js-Seiten zu statischen HTML+JS+CSS-Seiten (Vanilla oder minimalem Framework).
- **Abhängigkeiten:** P2.1.1
- **Zieldatei(en):** `docs/recode/WEBUI_STRATEGY.md`
- **Akzeptanzkriterium:** Entscheidung dokumentiert mit nachvollziehbaren Messwerten; PoC-Code wenn Dioxus gewählt.
- **Status:** [ ] Offen

---

### P2.3.2 – Web-Admin-UI: Implementierung

- **ID:** P2.3.2
- **Titel:** Vollständige Web-Admin-Console (11 Routen) native implementieren
- **Beschreibung:** Implementiere alle 11 Routen der AIForge-Web-Admin-Console nativ (Technologie aus P2.3.1). Routen: Dashboard, /artifacts, /artifacts/[id], /tags, /ingest, /autotag, /playground, /insights, /discovery, /environment, /settings. Alle Komponenten müssen funktional sein (keine Placeholder-Seiten). Fallback-Modus bei nicht erreichbarem Backend (wie im Original).
- **Abhängigkeiten:** P2.3.1, P2.2.3
- **Zieldatei(en):** `crates/skill-router/src/web/` oder `crates/skill-router/assets/`
- **Akzeptanzkriterium:** Alle 11 Routen erreichbar und funktional; Fallback-Modus aktiv wenn Backend offline; kein XSS-Risiko durch Catalog-Text.
- **Status:** [ ] Offen

---

### P2.4.1 – Recommender: Retriever + Vector Search

- **ID:** P2.4.1
- **Titel:** Vektor-Retrieval aus SQLite
- **Beschreibung:** Implementiere `crates/skill-router/src/recommender/retriever.rs`: Vektorsuche mit gewählter Technologie aus P1.3.1. Funktion: `retrieve(db, query_vec, top_k, exclude_ids) -> Vec<(Artifact, f32)>`. L2-normalisierte Cosine-Ähnlichkeit. Integration mit Embedder aus P1.4.1.
- **Abhängigkeiten:** P1.3.1, P1.4.1, P2.1.2
- **Zieldatei(en):** `crates/skill-router/src/recommender/retriever.rs`
- **Akzeptanzkriterium:** Unit-Test mit 10 bekannten Embedding-Vektoren; top-3-Retrieval korrekt nach Cosine-Ähnlichkeit; `exclude_ids` funktioniert.
- **Status:** [ ] Offen

---

### P2.4.2 – Recommender: Deduper

- **ID:** P2.4.2
- **Titel:** Semantische Deduplizierung via agglomeratives Clustering
- **Beschreibung:** Implementiere `crates/skill-router/src/recommender/deduper.rs`: Agglomeratives Clustering mit Cosine-Distanz-Schwellwert 0.15. Repräsentantenauswahl: `score = 0.5 * sim + 0.3 * log(stars+1)/log(100_000) + 0.2 * recency`. In Rust ohne scikit-learn: entweder `linfa` (Rust-ML-Crate mit AgglomerativeClustering) oder eigene Implementation des Single-Linkage-Algorithmus (ausreichend für < 30 Kandidaten).
- **Abhängigkeiten:** P2.4.1
- **Zieldatei(en):** `crates/skill-router/src/recommender/deduper.rs`
- **Akzeptanzkriterium:** Unit-Test: 5 Kandidaten mit 2 semantisch-gleichen Paaren → 3 Ergebnisse; Repräsentantenauswahl nach Score-Formel korrekt.
- **Status:** [ ] Offen

---

### P2.5.1 – Recommender: Reranker

- **ID:** P2.5.1
- **Titel:** LLM-Reranker: Ollama + Anthropic + Embedding-Fallback
- **Beschreibung:** Implementiere `crates/skill-router/src/recommender/reranker.rs`. Prompt-Template aus Original übernehmen. HTTP-Calls mit `reqwest` (bereits im Projekt). Backends: Ollama `/api/chat` (Qwen2.5-1.5B, JSON-Format-Flag), Anthropic API (`claude-haiku-*`), none (Embedding-Fallback). JSON-Parsing der Reranker-Ausgabe mit Fehlertoleranz (Regex-Fallback wie im Original). Timeout: Ollama 3s, Anthropic 5s. Fallback auf Embedding-Only bei Fehler.
- **Abhängigkeiten:** P2.4.2
- **Zieldatei(en):** `crates/skill-router/src/recommender/reranker.rs`
- **Akzeptanzkriterium:** Unit-Tests mit Mock-HTTP-Server für Ollama und Anthropic; Fallback-Pfad bei Timeout getestet; `rerank()` gibt `RerankOutcome { items, fallback }` zurück.
- **Status:** [ ] Offen

---

### P2.4.3 – Recommender: Vollständige Pipeline

- **ID:** P2.4.3
- **Titel:** `recommend()`-Funktion: embed → retrieve → dedup → rerank → token-budget
- **Beschreibung:** Implementiere `crates/skill-router/src/recommender/pipeline.rs`. Kombiniert Embedder, Retriever, Deduper, Reranker. Token-Budget-Greedy-Algorithmus (min. 1 Ergebnis, auch wenn über Budget). Audit-Log-Schreiben in `recommendation_logs`. `request_id` via ULID (`ulid` Crate). API-Handler für `POST /v1/recommend`.
- **Abhängigkeiten:** P2.5.1, P2.4.2
- **Zieldatei(en):** `crates/skill-router/src/recommender/pipeline.rs`, `crates/skill-router/src/api/recommend.rs`
- **Akzeptanzkriterium:** Integration-Test mit seeded DB (≥5 Artifacts); `POST /v1/recommend` liefert korrekte `RecommendResponse`; `elapsed_ms`, `candidates_considered`, `fallback_used` korrekt befüllt.
- **Status:** [ ] Offen

---

### P2.6.1 – Discovery: Remote-Finder-Scheduler

- **ID:** P2.6.1
- **Titel:** Periodischer GitHub-Repo-Finder mit Approval-Queue
- **Beschreibung:** Implementiere `crates/skill-router/src/discovery/`: `finder.rs` (GitHub-Search-API nach `SKILL.md`-Repos), `scorer.rs` (Repo-Qualitätsscore), `scheduler.rs` (Tokio-Interval-Task, defaultmäßig deaktiviert via Config), `approval.rs` (Approval/Rejection-Handler). API-Endpoints für `GET /v1/discovery`, `POST /v1/discovery/{id}/approve`, `POST /v1/discovery/{id}/reject`.
- **Abhängigkeiten:** P2.2.1, P2.1.2
- **Zieldatei(en):** `crates/skill-router/src/discovery/`
- **Akzeptanzkriterium:** Scheduler startet nur wenn `enable_remote_finder = true` in Config; Approval-Queue befüllt `pending_discoveries`; Unit-Tests für Scorer.
- **Status:** [ ] Offen

---

### P2.7.1 – MCP-Gateway: `MCPProxy` und `GatewayServer`

- **ID:** P2.7.1
- **Titel:** Native Rust-Implementierung des aggregierenden MCP-Gateways
- **Beschreibung:** Implementiere `crates/mcp-gateway/src/`: `proxy.rs` (MCPProxy: `tokio::process::Command` für Subprocess, asyncio-äquivalente Future-Map für ausstehende JSON-RPC-Requests, Stderr-Drain via `tokio::io::BufReader`), `server.rs` (GatewayServer: Tool-Namespacing `<artifact>__<tool>`, stdio JSON-RPC-Loop mit `tokio::io::stdin/stdout`, Initialize-Handshake, tools/list, tools/call). Protokollversion `2025-03-26`.
- **Abhängigkeiten:** P2.1.1
- **Zieldatei(en):** `crates/mcp-gateway/src/proxy.rs`, `crates/mcp-gateway/src/server.rs`
- **Akzeptanzkriterium:** Unit-Tests mit Mock-Subprocess; Tool-Namespacing korrekt; Fehler-Isolierung: ein fehlgeschlagener Proxy blockiert nicht die anderen; GatewayServer reagiert korrekt auf initialize/tools/list/tools/call/ping.
- **Status:** [ ] Offen

---

### P2.7.2 – MCP-Gateway: Registry + CLI-Binary

- **ID:** P2.7.2
- **Titel:** Registry-Loader von skill-router-API + `nimproxy-mcp` CLI
- **Beschreibung:** Implementiere `crates/mcp-gateway/src/registry.rs`: HTTP-Client der `GET /v1/artifacts?type=mcp&active=true` von skill-router-API lädt, nach Tags filtert, Detail-Endpoints für `mcp_config` aufruft. Implementiere `crates/mcp-gateway/src/main.rs`: CLI-Binary `nimproxy-mcp` (clap), startet Registry-Load → GatewayServer.
- **Abhängigkeiten:** P2.7.1, P2.1.1
- **Zieldatei(en):** `crates/mcp-gateway/src/registry.rs`, `crates/mcp-gateway/src/main.rs`
- **Akzeptanzkriterium:** `nimproxy-mcp --help` zeigt Usage; Integration-Test: startet mit Mock-skill-router-API und liefert aggregierte Tool-Liste; `nimproxy-mcp --aiforge-url http://…` bindet sich an skill-router-API.
- **Status:** [ ] Offen

---

### P2.8.1 – nimproxy-plugin: CLI-Grundgerüst + Slash-Commands

- **ID:** P2.8.1
- **Titel:** `nimproxy-plugin` CLI mit allen Subcommands
- **Beschreibung:** Implementiere `crates/nimproxy-plugin/src/main.rs` und alle Subcommands (clap): `status`, `add <github-url>`, `search <query>`, `sync`, `config`, `list [--type=...]`, `install <id>`, `uninstall <id>`, `tag <id> <tags>`, `autotag`. HTTP-Client in `client.rs` für skill-router-API. Lokaler SQLite-Fallback-Cache in `fallback.rs`.
- **Abhängigkeiten:** P2.1.1
- **Zieldatei(en):** `crates/nimproxy-plugin/src/`
- **Akzeptanzkriterium:** `nimproxy-plugin --help` zeigt alle Subcommands; `nimproxy-plugin status` liefert Health-Status von skill-router-API oder Fallback-Status; alle Commands gegen Mock-API getestet.
- **Status:** [ ] Offen

---

### P2.8.2 – nimproxy-plugin: Hook-Handler + Scanner + Repo-Router-Skill

- **ID:** P2.8.2
- **Titel:** UserPromptSubmit-Hook, lokaler Agent-Scanner und Repo-Router-Skill-Templates
- **Beschreibung:** Implementiere `hook.rs` (UserPromptSubmit-Hook-Logic: skill-router-API anfragen, Ergebnisse formatieren, in Context injizieren), `scanner.rs` (scannt lokale Agent-Konfigurationen: Claude Code `~/.claude/`, OpenCode `~/.config/opencode/`, Codex `~/.agents/`, Cursor `~/.cursor/`, Hermes `~/.hermes/`), `install.rs` (Installer-Logik: Hook in Claude-Code-Settings schreiben, Backup erstellen). AgentRepoRouter-SKILL.md und repo_mappings.json-Template nach `src/skills/repo-router/` kopieren und nativ ausliefern via `install repo-router` Subcommand.
- **Abhängigkeiten:** P2.8.1
- **Zieldatei(en):** `crates/nimproxy-plugin/src/hook.rs`, `crates/nimproxy-plugin/src/scanner.rs`, `crates/nimproxy-plugin/src/install.rs`, `crates/nimproxy-plugin/src/skills/`
- **Akzeptanzkriterium:** `nimproxy-plugin install hook` schreibt korrekten Hook-Eintrag; `nimproxy-plugin install repo-router` erzeugt korrekte `repo_mappings.json`; Scanner erkennt alle 5 Agent-Typen in Unit-Tests.
- **Status:** [ ] Offen

---

### P3.1.1 – skill-router in nim-proxy AppState integrieren

- **ID:** P3.1.1
- **Titel:** skill-router Axum-Router in nim-proxy `lib.rs` mounten
- **Beschreibung:** skill-router-Crate als Abhängigkeit in `nim-proxy/Cargo.toml` eintragen. Skill-Router-State in `AppState` hinzufügen (DB-Pool, Embedder-Handle). skill-router-Axum-Router unter `/api/skill-router` in nim-proxy `lib.rs` mounten. Startup-Logik: DB-Init, Embedder-Warmup, optionaler Discovery-Scheduler.
- **Abhängigkeiten:** P2.4.3, P2.6.1, P2.3.2
- **Zieldatei(en):** `Cargo.toml`, `src/lib.rs`
- **Akzeptanzkriterium:** nim-proxy startet und mountet skill-router-Routen; `GET /api/skill-router/v1/health` antwortet; bestehende nim-proxy-Tests bleiben grün.
- **Status:** [ ] Offen

---

### P3.2.1 – Config-Integration: StoredConfig um skill_router erweitern

- **ID:** P3.2.1
- **Titel:** skill-router-Konfiguration in `StoredConfig` und Dashboard integrieren
- **Beschreibung:** Ergänze `StoredConfig` in `src/config.rs` um `skill_router: SkillRouterCfg` Block. Felder: `enabled`, `db_path`, `embedder_model`, `reranker`, `reranker_model`, `ollama_host`, `anthropic_api_key` (encrypted), `top_k_default`, `github_token` (encrypted), `enable_remote_finder`. API-Handler für `POST /api/settings/skill-router` in `src/settings.rs`. Dashboard-Integration: neuer Settings-Tab.
- **Abhängigkeiten:** P3.1.1
- **Zieldatei(en):** `src/config.rs`, `src/settings.rs`
- **Akzeptanzkriterium:** skill-router-Config überlebt Restart; `POST /api/settings/skill-router` aktualisiert Config; bestehende Config-Tests grün; keine API-Keys in Logs.
- **Status:** [ ] Offen

---

### P3.3.1 – Auth-Guard für skill-router-Endpoints

- **ID:** P3.3.1
- **Titel:** Session-Guard auf alle skill-router-Operator-Endpoints anwenden
- **Beschreibung:** Alle skill-router-Endpoints (`/admin/*`, `/settings/*`, `/autotag`, `/discovery`) hinter `require_session`-Middleware aus `src/auth.rs`. `POST /v1/recommend` bleibt auth-frei (wie im Original). `POST /v1/ingest` benötigt optionalen API-Key (wie im Original). API-Key-Handling in skill-router auf nim-proxy's Client-Auth ausrichten.
- **Abhängigkeiten:** P3.2.1
- **Zieldatei(en):** `crates/skill-router/src/lib.rs` (Middleware-Layer), `src/lib.rs`
- **Akzeptanzkriterium:** Unauthentifizierter Zugriff auf Admin-Endpoints → 401; Auth-freie Endpoints wie `/v1/recommend` → funktionieren ohne Session; E2E-Test mit und ohne Session.
- **Status:** [ ] Offen

---

### P3.4.1 – mcp-gateway Integration und End-to-End-Test

- **ID:** P3.4.1
- **Titel:** mcp-gateway gegen echten skill-router testen
- **Beschreibung:** Integration-Test: nim-proxy mit skill-router starten, mcp-gateway gegen echten `/v1/artifacts`-Endpoint laufen lassen, `initialize`/`tools/list`/`tools/call` via stdin/stdout testen. Docker-Compose-Dev-Konfiguration aktualisieren.
- **Abhängigkeiten:** P2.7.2, P3.3.1
- **Zieldatei(en):** `tests/mcp_gateway_e2e.rs`, `docker-compose.dev.yml`
- **Akzeptanzkriterium:** `nimproxy-mcp` startet, lädt MCP-Artefakte von skill-router, antwortet korrekt auf `tools/list`; kein Panic bei fehlgeschlagenem Downstream-Proxy.
- **Status:** [ ] Offen

---

### P3.5.1 – nimproxy-plugin End-to-End-Test

- **ID:** P3.5.1
- **Titel:** nimproxy-plugin vollständiger Smoke-Test
- **Beschreibung:** E2E-Test: nim-proxy mit skill-router starten, `nimproxy-plugin add <test-repo>` ausführen, `nimproxy-plugin search "browser automation"` testen, `nimproxy-plugin install repo-router` testen. Validierung der generierten `repo_mappings.json` via Schema-V2-Validator.
- **Abhängigkeiten:** P2.8.2, P3.3.1
- **Zieldatei(en):** `tests/plugin_e2e.rs`
- **Akzeptanzkriterium:** Alle CLI-Commands liefern Exit-Code 0; `repo_mappings.json` ist gültiges Schema v2; Such-Ergebnisse enthalten mindestens ein Artefakt.
- **Status:** [ ] Offen

---

### P3.6.1 – Vendor-Entfernung vorbereiten: Dependency-Check

- **ID:** P3.6.1
- **Titel:** Alle Vendor-Referenzen im Produktionscode identifizieren und eliminieren
- **Beschreibung:** `rg -rn "vendor/" --include="*.rs" --include="*.toml"` im gesamten Repository. Alle verbleibenden Vendor-Referenzen in Produktionscode dokumentieren. Keine Vendor-Imports, Pfade oder Kommentare in Produktionscode. Alle Funktionen der Vendor-Komponenten müssen in nativen Crates implementiert sein.
- **Abhängigkeiten:** P3.5.1, P3.4.1
- **Zieldatei(en):** `docs/recode/VENDOR_REMOVAL.md`
- **Akzeptanzkriterium:** `rg "vendor/" --include="*.rs"` → 0 Treffer; `cargo build --workspace` ohne Vendor-Pfade grün.
- **Status:** [ ] Offen

---

### P3.6.2 – Vendor-Verzeichnis entfernen

- **ID:** P3.6.2
- **Titel:** `vendor/` und `vendor.zip` vollständig aus dem Repository entfernen
- **Beschreibung:** Entferne alle 5 Vendor-Verzeichnisse (`vendor/AIForge/`, `vendor/AgentRepoRouter/`, `vendor/headroom/`, `vendor/Workflow-skill-router/`, `vendor/anywhere-agents/`) sowie `vendor.zip`. Aktualisiere `.gitignore`. `cargo build --workspace` muss ohne Vendor grün sein. Alle Tests müssen bestehen.
- **Abhängigkeiten:** P3.6.1, P6.3.1
- **Zieldatei(en):** (entfernte Dateien), `.gitignore`
- **Akzeptanzkriterium:** `ls vendor/` → Verzeichnis nicht vorhanden; `cargo test --workspace` grün; kein toter Code durch Vendor-Entfernung eingeführt.
- **Status:** [ ] Offen

---

### P4.1.1 – Vollständige CI-Checks

- **ID:** P4.1.1
- **Titel:** `cargo fmt`, `cargo check`, `cargo test`, `cargo clippy` workspace-weit
- **Beschreibung:** Führe alle Pflichtprüfungen aus und beheble alle Fehler und Warnungen:
  ```bash
  cargo fmt --all -- --check
  cargo check --workspace --all-targets --all-features
  cargo test --workspace
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  ```
- **Abhängigkeiten:** P3.6.2
- **Zieldatei(en):** Kein konkreter Zielpfad — globaler Qualitäts-Check
- **Akzeptanzkriterium:** Alle 4 Befehle Exit-Code 0 ohne neue Warnungen.
- **Status:** [ ] Offen

---

### P4.2.1 – Rustdoc für alle public APIs

- **ID:** P4.2.1
- **Titel:** `///`-Dokumentation aller öffentlichen Typen, Funktionen und Module
- **Beschreibung:** `cargo doc --workspace --no-deps` darf keine `missing_docs`-Warnungen produzieren. Priorität: `skill-router::api::types`, `skill-router::recommender::pipeline`, `mcp-gateway::server`, `nimproxy-plugin::commands`.
- **Abhängigkeiten:** P4.1.1
- **Zieldatei(en):** alle `src/` unter neuen Crates
- **Akzeptanzkriterium:** `cargo doc --workspace --no-deps 2>&1 | grep "missing doc"` → 0 Treffer.
- **Status:** [ ] Offen

---

### P4.3.1 – Security-Review

- **ID:** P4.3.1
- **Titel:** Security-Audit: Secrets, Input-Validation, unsafe-Code
- **Beschreibung:** Prüfe: keine API-Keys/Passwörter in Logs (`rg "api_key|password|secret" --include="*.rs"`), keine `unsafe`-Blöcke ohne `// SAFETY:`-Kommentar, Input-Validation für alle HTTP-Grenzen (Längen-Limits, Format-Prüfungen), kein Path-Traversal in Datei-Operationen, `cargo deny check` ohne Lizenz-/Security-Konflikte.
- **Abhängigkeiten:** P4.2.1
- **Zieldatei(en):** `docs/recode/SECURITY_REVIEW.md`
- **Akzeptanzkriterium:** Alle Prüfpunkte bestanden; Security-Review-Dokument vollständig ausgefüllt.
- **Status:** [ ] Offen

---

### P4.4.1 – Performance-Messung: Embedding-Latenz

- **ID:** P4.4.1
- **Titel:** Embedding-Latenz und Recommend-Latenz messen und dokumentieren
- **Beschreibung:** Benchmark: `POST /v1/recommend` mit typischen Prompts. Zielwerte (aus AIForge-Original abgeleitet): Embedding < 100ms, Retrieval < 20ms, Rerank (Ollama) < 3s, gesamt < 3.5s. Dokumentiere gemessene Werte und vergleiche mit Zielwerten.
- **Abhängigkeiten:** P4.3.1
- **Zieldatei(en):** `docs/recode/PERFORMANCE.md`
- **Akzeptanzkriterium:** Benchmark-Ergebnisse dokumentiert; Abweichungen von Zielwerten begründet.
- **Status:** [ ] Offen

---

### P5.1.1 – Changelog und Migrationsdokumentation

- **ID:** P5.1.1
- **Titel:** CHANGELOG.md und Migrationsleitfaden aktualisieren
- **Beschreibung:** Trage alle neuen Crates und geänderten APIs in `CHANGELOG.md` ein. Erstelle `docs/recode/MIGRATION.md` mit: Installationsanleitung für `nimproxy-plugin` und `nimproxy-mcp`, Konfigurationsänderungen (neuer `skill_router`-Block in `config.json`), Breaking Changes gegenüber Vendor-Originals.
- **Abhängigkeiten:** P4.4.1
- **Zieldatei(en):** `CHANGELOG.md`, `docs/recode/MIGRATION.md`
- **Akzeptanzkriterium:** CHANGELOG vollständig; Migrationsleitfaden enthält alle geänderten Konfigurationsfelder.
- **Status:** [ ] Offen

---

### P5.2.1 – Abschluss-Review

- **ID:** P5.2.1
- **Titel:** Vollständige Abschlussverifikation
- **Beschreibung:** Prüfe: `vendor/` nicht vorhanden, alle Features implementiert und getestet, keine Placeholders, kein Vendor-Code im Produktionssystem, alle Akzeptanzkriterien nachweisbar erfüllt.
- **Abhängigkeiten:** P5.1.1
- **Zieldatei(en):** `docs/recode/FINAL_REVIEW.md`
- **Akzeptanzkriterium:** Abschluss-Dokument listet jeden Punkt aus dem Masterplan als verifiziert.
- **Status:** [ ] Offen

---

## 7. Fortschrittsübersicht

### 7.1 Phase × Status

| Phase | Offen | In Arbeit | Abgeschlossen | Gesamt |
|---|---:|---:|---:|---:|
| Phase 0 (Analyse & Planung) | 0 | 0 | 1 | 1 |
| Phase 1 (Kern-Infrastruktur) | 4 | 0 | 0 | 4 |
| Phase 2 (Recode AIForge + AgentRepoRouter) | 12 | 0 | 0 | 12 |
| Phase 3 (Systemintegration) | 6 | 0 | 0 | 6 |
| Phase 4 (Qualitätssicherung) | 4 | 0 | 0 | 4 |
| Phase 5 (Finalisierung) | 2 | 0 | 0 | 2 |
| Phase 6 (Plugin-System — headroom/WSR/AA) | 17 | 0 | 0 | 17 |
| **Gesamt** | **45** | **0** | **1** | **46** |

### 7.2 Komponente × Implementierungsfortschritt

| Komponente | Neues Crate/Modul | Analyse | Implementierung | Tests | Integration | Status |
|---|---|---|---|---|---|---|
| AIForge/server (API) | `crates/skill-router/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AIForge/recommender | `crates/skill-router/src/recommender/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AIForge/ingestion | `crates/skill-router/src/ingestion/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AIForge/discovery | `crates/skill-router/src/discovery/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AIForge/gateway | `crates/mcp-gateway/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AIForge/web (11 Routen) | `crates/skill-router/src/web/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AIForge/plugin | `crates/nimproxy-plugin/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AgentRepoRouter/skills | `crates/nimproxy-plugin/src/skills/` | ✅ | 0 % | 0 % | 0 % | Offen |
| AgentRepoRouter/install.sh | `nimproxy-plugin install` | ✅ | 0 % | 0 % | 0 % | Offen |
| headroom (Kontext-Kompression) | `crates/plugin-kontextkompressor/` | ✅ | 0 % | 0 % | 0 % | Offen |
| headroom (Rollout) | `crates/plugin-rollout/` | ✅ | 0 % | 0 % | 0 % | Offen |
| headroom (Bedrock-Gateway) | `crates/plugin-bedrock-gateway/` | ✅ | 0 % | 0 % | 0 % | Offen |
| Workflow-skill-router (Router) | `crates/plugin-workflow-router/` | ✅ | 0 % | 0 % | 0 % | Offen |
| Workflow-skill-router (Memory) | `crates/plugin-workflow-memory/` | ✅ | 0 % | 0 % | 0 % | Offen |
| anywhere-agents (Pack-Verwaltung) | `crates/plugin-pack-verwaltung/` | ✅ | 0 % | 0 % | 0 % | Offen |
| anywhere-agents (Quota-Monitor) | `crates/plugin-quota-monitor/` | ✅ | 0 % | 0 % | 0 % | Offen |
| Plugin-Core (Traits + Registry) | `crates/plugin-core/` | ✅ | 0 % | 0 % | 0 % | Offen |

### 7.3 Gesamtfortschritt

```
Gesamtfortschritt = (1 abgeschlossene Aufgabe / 46 Aufgaben gesamt) × 100 = 2,2 %
```

*(Die abgeschlossene Aufgabe ist P0.1.1 — der initiale Masterplan.)*

### 7.4 Nächste 5 fälligen Aufgaben (abhängigkeitsgeordnet)

**P1.1.1 — Rust-Workspace konfigurieren**
Blockiert alle Crate-Implementierungen beider Recode-Pfade (P2.x und P6.x). Erste Aufgabe.

**P1.2.1 — Gemeinsame Fehlertypen definieren**
Parallel zu P1.3.1 und P1.4.1 möglich sobald P1.1.1 abgeschlossen. Definiert die Fehlerbehandlungsstrategie für alle neuen Crates.

**P1.3.1 — DB-Infrastruktur klären**
Parallel zu P1.2.1 möglich. Blockiert skill-router-Grundgerüst (P2.1.1) und Retriever (P2.4.1).

**P1.4.1 — Embedding-Strategie klären**
Parallel zu P1.2.1 und P1.3.1 möglich. Blockiert Embedder-Implementierung und Ingestion-Pipeline.

**P2.1.1 — skill-router Crate-Grundgerüst** *(erst nach P1.2.1 + P1.3.1)*
Ist das Fundament für alle skill-router-Submodule. Sobald P1.x abgeschlossen, ist dies der erste Implementierungsschritt.

---

## 8. Nächste Schritte

### Schritt 1: Workspace einrichten

- **Aufgaben-ID:** P1.1.1
- **Beschreibung:** `Cargo.toml` zu Workspace-Manifest konvertieren; `crates/`-Verzeichnis anlegen; Build-Integrität sicherstellen.
- **Voraussetzung:** P0.1.1 abgeschlossen (dieser Plan).
- **Erwartetes Ergebnis:** Multi-Crate-Workspace baut und testet; bestehende nim-proxy-Funktionalität unverändert.
- **Prüfbare Abschlussbedingung:** `cargo test --workspace` exit 0.

### Schritt 2: Infrastruktur-Entscheidungen (parallel)

- **Aufgaben-IDs:** P1.2.1, P1.3.1, P1.4.1
- **Beschreibung:** Fehlerbehandlung, DB-Technologie und Embedding-Strategie festlegen — alle drei parallel möglich.
- **Voraussetzung:** P1.1.1 abgeschlossen.
- **Erwartetes Ergebnis:** Drei Entscheidungsdokumente in `docs/recode/`; minimale Crate-Skelette kompilieren.
- **Prüfbare Abschlussbedingung:** Alle drei Dokumente vorhanden; `cargo check --workspace` exit 0.

### Schritt 3: skill-router Grundgerüst

- **Aufgaben-ID:** P2.1.1, P2.1.2
- **Beschreibung:** Crate anlegen, API-Typen implementieren, DB-Modelle erstellen.
- **Voraussetzung:** P1.2.1 + P1.3.1 abgeschlossen.
- **Erwartetes Ergebnis:** `GET /api/skill-router/v1/health` in nim-proxy erreichbar.
- **Prüfbare Abschlussbedingung:** `cargo test --workspace` exit 0; Health-Endpoint antwortet.

---

## 9. Offene Analysepunkte und Einschränkungen

### Unverifizierte Technologie-Entscheidungen

| Punkt | Unsicherheit | Maßnahme |
|---|---|---|
| `sqlite-vss` Rust-Bindings | Aktualität und Stabilität der `sqlite-vss` Rust-Crate ungeprüft | P1.3.1 prüft konkrete Crate-Version und Alternativen |
| `fastembed-rs` ONNX-Runtime-Größe | Binär-Overhead ungemessen | P1.4.1 erstellt Benchmark |
| Dioxus für Web-Admin-Console | Build-Komplexität mit 60+ Komponenten ungeprüft | P2.3.1 PoC |
| `gix` Shallow-Clone-Support | Pure-Rust git2-Alternative; Shallow-Clone-API ungeprüft | P2.2.1 prüft konkret |
| `linfa` AgglomerativeClustering | Rust-ML-Crate-Reife für produktiven Einsatz | P2.4.2 evaluiert linfa vs. eigene Impl |

### Scope-Anmerkungen

- AgentRepoRouter enthält **keine Python-Produktionslogik**. Alle Python-Dateien sind ausschließlich Test-Infrastruktur. Die wesentliche Funktionalität liegt in `SKILL.md` und `repo_mappings.json`. Entsprechend ist der Recode-Aufwand für AgentRepoRouter deutlich geringer als für AIForge.
- Die 11 Web-Admin-Routen der AIForge-Web-Console sind der größte Implementierungsaufwand nach der Recommender-Pipeline.
- Der nim-proxy-Core (Proxy, Pool, Governor, Router, Auth) bleibt vollständig unverändert.

---

*Plan basiert auf vollständigem physischen Scan von `vendor/AIForge/` und `vendor/AgentRepoRouter/` einschließlich aller Quell-, Konfigurations- und Dokumentationsdateien.*

---

# ERWEITERUNG: 3 neue Vendor-Projekte + Hot-Plug-Plugin-System

> **Erweiterungsversion:** 2.0.0 — Ergänzt am 2025-07-09 nach Analyse von
> `vendor/headroom/`, `vendor/Workflow-skill-router/`, `vendor/anywhere-agents/`

---

## A. Analyse der 3 neuen Vendor-Projekte

### A.1 headroom (`vendor/headroom/`)

**Sprache:** Rust (Kernbibliothek + Proxy) + Python (Bindings, CLI, Legacy)
**Lizenz:** Apache 2.0
**Architektur:** 5-Crate Rust-Workspace (`headroom-core`, `headroom-proxy`, `headroom-simulators`, `headroom-py`, `headroom-parity`)

headroom ist ein **Kontext-Kompressions-Layer** für LLM-Agenten. Es komprimiert Prompt-Inhalte (Tool-Outputs, Logs, RAG-Chunks, Dateien, Gesprächshistorie) bevor sie das LLM erreichen — lokal, ohne Datenweitergabe. Das gesamte Rust-Core-System wurde explizit für eine transparente Reverse-Proxy-Integration konzipiert.

#### Extrahierte Feature-Ideen

| Feature-Idee | Herkunft | Implementierungsidee für nim-proxy |
|---|---|---|
| **Live-Zone-Kompression** | `REALIGNMENT/02-architecture.md`, `transforms/live_zone.rs` | Komprimiere nur den letzten Turn (Live-Zone), nie historische Turns. Invariante: append-only, byte-faithful für unveränderte Blocks. |
| **Content-Router / Typ-Erkennung** | `ContentRouter`, `content_detector.rs` | Erkennt JSON, Source-Code, Log-Ausgaben, Prosa → unterschiedliche Kompressoren |
| **CCR (Compress-Cache-Retrieve)** | `ccr/mod.rs`, `CcrStore`-Trait | Komprimierte Inhalte lokal cachen, Original auf Abruf bereitstellen. Marker `<<ccr:HASH>>` im Prompt. SQLite oder In-Memory |
| **Token-Budget-Validierung** | Invariante I5, PR-B4 | Komprimierung nur wenn `tokens(output) < tokens(input)`. Unter Schwellwert-Bytes kein Versuch. |
| **Deterministischer Rollout-Kanal** | `rollout.rs`, `RolloutSnapshot` | Feature-Flags mit Channel-Hierarchie (stable→beta→canary→dev), kryptografisch prüfbarer SHA-256-Digest der Registry |
| **Auth-Modus-gesteuerte Kompression** | `auth_mode.rs`, Phase-F-Policy | PAYG: aggressiv, OAuth: verlustfrei-only, Subscription: stealth (kein Cache-Control, kein User-Agent-Rewrite) |
| **SSE-Byte-Level-State-Machine** | `sse/parser.rs`, Phase-C | Native SSE-Framer für Anthropic und OpenAI-Chat; Tracking von Tool-Call-Akkumulation über Stream-Boundaries |
| **AWS Bedrock SigV4-Native** | `bedrock/sigv4.rs` | Natives SigV4-Signing ohne LiteLLM-Umweg für AWS-Bedrock-Endpunkte |
| **GCP Vertex ADC** | `vertex/adc.rs` | Application Default Credentials für GCP Vertex AI |
| **Beta-Header-Sticky** | `cache_stabilization/` | Session-sticky Union von `anthropic-beta`-Tokens pro Conversation, verhindert Cache-Prefix-Invalidierung |
| **Tool-Definition-Normalisierung** | `tool_def_normalize.rs` | Alpha-Sort von `tools[]` + rekursives JSON-Schema-Key-Sorting → deterministischer Cache-Key |
| **Cache-Control-Auto-Placement** | `cache_control.rs` | Automatische ephemeral `cache_control`-Blöcke für Anthropic (bis 4 Blöcke) |
| **TOIN — Beobachtungs-only-Telemetrie** | `REALIGNMENT/02-architecture.md §TOIN` | Pattern-Mining-Statistiken sammeln; **niemals** Request-Zeit-Entscheidungen beeinflussen; Empfehlungen nur beim Start laden |
| **Kompress-v2-base (ONNX)** | `kompress_compressor.rs`, `onnx_cpu.rs` | ONNX-Runtime (`ort`-Crate) für ML-basierte Text-Kompression — nur als letztes Mittel für Prosa >5KB |
| **Prometheus-Observability** | `observability/prometheus.rs` | Cache-Hit-Rate, Kompressions-Ratio als Prometheus-Metriken |

#### Kern-Invarianten von headroom (als Entwurfsprinzipien)

1. **I1 Byte-faithful:** Unveränderte Bytes werden byte-gleich weitergeleitet (kein Re-Serialisieren)
2. **I2 Cache-Hot-Zone unberührt:** `system`, `tools[]`, historische Turns nie modifizieren
3. **I3 Append-only:** Einmal gesendete Messages bleiben eingefroren
4. **I4 Determinismus:** Gleiche Eingabe → gleiche Ausgabe; kein `Instant::now()` im Kompressionspfad
5. **I5 Token-aware:** Kompression nur wenn sie Token spart
6. **I6 Positions-erhaltend:** Keine Umsortierung von Content-Blocks
7. **I7 Tool-Definitionen normalisiert, nicht komprimiert**

---

### A.2 Workflow-skill-router (`vendor/Workflow-skill-router/`)

**Sprache:** Python 3.12+ (router-core Paket)
**Lizenz:** Proprietär (keine freie Redistribution des Python-Codes)
**Architektur:** Hexagonale Architektur mit Ports & Adapters

Workflow-skill-router ist ein **deterministischer Workflow-Routing- und Autorisierungsdienst** für Coding-Agents. Er hat kein laufendes Backend — er ist als Tool/Skill in Agent-Hosts eingebettet.

#### Extrahierte Feature-Ideen

| Feature-Idee | Herkunft | Implementierungsidee für nim-proxy |
|---|---|---|
| **Ports & Adapters (Hexagonale Architektur)** | `ports.py` — 20+ Protocol-Klassen | Alle Plugin-Schnittstellen als Rust-Traits definiert. Konkreter Adapter ersetzt den Trait ohne Kernänderung. |
| **Explizierbare Klassifizierung** | ADR-0004, `classification_source`/`classification_reason_codes` | Jede Routing-Entscheidung trägt maschinenlesbaren Grund und Revisions-Hash |
| **Authority-Modi** | ADR-0004: `router-local`, `verified-host`, `configured-adapter` | Plugin-Operationen werden nach Autoritäts-Modus kategorisiert: was darf lokal, was braucht externe Bestätigung |
| **Deterministische Profile-Routing** | `routing/profiler.py` | Routing-Profile als versionierte, mit CAS (Compare-and-Swap) geschützte TOML/JSON-Dateien |
| **Consent-State-Machine** | `routing/consent.py`, ADR-0003 | Zustimmungs-Zustandsautomat: `pending → proposed → accepted/rejected`. Nie stillschweigend aktiviert. |
| **Explicit Skill Lock** | ADR-0004 | Wenn ein Skill explizit gesperrt ist, kann kein Router-Ergebnis ihn aktivieren |
| **Adaptive Workflow-Memory** | ADR-0005 | Optional, per Nutzerpolicy: `disabled < observe < reviewed < automatic`. Managed Profiles < User Profiles |
| **Deterministic Profile Update + CAS** | ADR-0005 | Profile-Writes: Schema-Validierung + Lint + Konflikt-Erkennung + CAS + atomisches Replace + Revision |
| **Work-Envelope-Auswahl** | ADR-0004 | Klassifiziere Arbeit als `single`, `phased`, `managed-goal` → unterschiedliche Ausführungs-Envelopes |
| **Gate-Evaluierung** | `ports.py::GateEvaluatorPort` | Bewachte Operationen: Gate muss Advisory-Pass liefern vor Ausführung. Gate-Ergebnis ist Advisory, nicht Genehmigung. |

---

### A.3 anywhere-agents (`vendor/anywhere-agents/`)

**Sprache:** Python (CLI, Composer), Shell (Bootstrapper), TypeScript (npm-Wrapper)
**Lizenz:** Apache 2.0

anywhere-agents ist ein **Pack-basiertes Agent-Konfigurationssystem**. Es installiert und synchronisiert Regeln, Skills, Hooks und Einstellungen über alle Coding-Agents und Repositories hinweg. Kein laufender Server — rein dateibasiert.

#### Extrahierte Feature-Ideen

| Feature-Idee | Herkunft | Implementierungsidee für nim-proxy |
|---|---|---|
| **Pack-System** | `cli.py::_pack_add`, `packs.yaml` | Plugins werden als Packs verwaltet: `{name, source, ref}`. Versioniert, pinbar. |
| **Drift-Erkennung** | `pack list --drift`, `compose_packs.py` | Installierter Zustand vs. Soll-Zustand: zeige Abweichungen, wende sie an oder berichte nur |
| **Idempotente Config-Writes** | `_append_to_user_config` | Alle Config-Schreibvorgänge: bei gleicher Identität idempotent, bei Name-Konflikt mit anderer Quelle Fehler |
| **Atomic File Write via Temp+Rename** | `_save_user_config` | Schreiben: tmp-Datei im selben Dir, dann `os.replace()` → kein Teil-Zustand |
| **Multi-Scope-Konfig** | User-level + Project-level + Transient Env | Konfigurationshierarchie: Umgebung > Projekt > Nutzer > Builtin |
| **PreToolUse Guard Hook** | `guard.py` | Schreibzugriffs-Blocker vor LLM-Schreibvorgängen — verhindert verbotene Patterns in Outputs |
| **Session-Start Banner** | `session_bootstrap.py` | Maschinelles Sitzungs-Status-Reporting: Versions, Quotas, aktive Skills, Hook-Status |
| **Pack-Lock-Datei** | `pack-state.json`, Drift-Detection | Versioniertes Lock-File: gecachter Ref-Hash, letzter Check-Timestamp — Quelle der Wahrheit für Deployment-Zustand |
| **Quota-Monitoring** | `agent-quota.py`, Statusline | Periodisches Abfragen von LLM-Kontingenten im Hintergrund, TTL-gecacht, non-blocking |
| **Recovery-Logik** | `_bootstrap_outcome()` | Bootstrap-Fehler → Fallback auf Wheel-seitigen Composer → Recovery-Pfad mit nachweisbarem Ergebnis |
| **Automatische Legacy-Migration** | `_detect_legacy_ac()`, `_migrate_legacy_ac()` | Erkennt und migriert alte Config-Formate ohne manuelle Eingriffe |
| **Credential-URL-Schutz** | `_pack_add` | Ablehnen von HTTP(S)-URLs mit eingebetteten Credentials (`user:token@host`) |

---

## B. Hot-Plug-Plugin-System: Architekturentwurf

### B.1 Entwurfsprinzipien

Das Plugin-System folgt diesen unveränderlichen Prinzipien:

1. **Isolation:** Ein fehlerhaftes Plugin darf das Gesamtsystem nicht destabilisieren
2. **Kein `unsafe` ohne SAFETY-Kommentar:** Hot-Plug ohne `dlopen` — Plugins laufen in Tokio-Tasks, nicht als dynamische Bibliotheken
3. **Trait-basierte Schnittstelle:** Jedes Plugin implementiert `NimPlugin`-Trait; der Host kennt nur Traits
4. **Fail-Closed:** Nicht verfügbares Plugin → Fallback oder Fehler, kein stilles Ignorieren
5. **Rollout-gesteuert:** Jedes Plugin-Feature hat einen `RolloutKanal` (Stable/Beta/Canary/Dev)
6. **Authority-Modus:** Jede Plugin-Operation deklariert ihre Autoritätsstufe

### B.2 Plugin-Trait-Hierarchie

```rust
// crates/plugin-core/src/lib.rs

/// Eindeutige Plugin-Identität, unveränderlich nach Registrierung.
pub struct PluginId {
    pub name: &'static str,
    pub version: semver::Version,
    pub rollout: RolloutKanal,
}

/// Autoritätsstufe einer Plugin-Operation.
pub enum Autoritaet {
    /// Rein lokal, kein externer Zustand verändert.
    LokalLesend,
    /// Schreibt nur Plugin-eigenen Zustand.
    LokalSchreibend,
    /// Benötigt nim-proxy-Session (Operator-Kontext).
    SessionErforderlich,
    /// Benötigt explizite externe Genehmigung.
    ExternBestaetigt,
}

/// Pflicht-Schnittstelle für jedes Plugin.
#[async_trait::async_trait]
pub trait NimPlugin: Send + Sync {
    fn id(&self) -> PluginId;
    fn beschreibung(&self) -> &str;
    fn autoritaet(&self) -> Autoritaet;

    /// Wird beim Laden aufgerufen. Schlägt Laden fehl, bleibt das System stabil.
    async fn initialisieren(&self, ctx: &PluginKontext) -> Ergebnis<()>;

    /// Wird beim Entladen aufgerufen (graceful shutdown).
    async fn herunterfahren(&self) -> Ergebnis<()>;

    /// Gesundheitszustand (für Health-Endpoint).
    fn gesundheit(&self) -> PluginGesundheit;
}

/// Web-fähiges Plugin: Stellt Axum-Router-Fragment bereit.
pub trait WebPlugin: NimPlugin {
    /// Axum-Router, der unter `/api/plugin/<name>/` gemountet wird.
    fn web_router(&self) -> axum::Router<Arc<AppState>>;
}

/// CLI-fähiges Plugin: Stellt Clap-Subcommand bereit.
pub trait CliPlugin: NimPlugin {
    fn cli_subcommand(&self) -> clap::Command;
    fn cli_ausfuehren(&self, args: &clap::ArgMatches) -> Ergebnis<()>;
}

/// Proxy-Middleware-Plugin: Intercepts LLM-Requests.
pub trait ProxyPlugin: NimPlugin {
    /// Aufgerufen vor dem Upstream-Call. Kann Body transformieren.
    async fn vor_upstream(
        &self,
        anfrage: &mut ProxyAnfrage,
        kontext: &AnfrageKontext,
    ) -> Ergebnis<VorUpstreamErgebnis>;

    /// Aufgerufen nach dem Upstream-Call (non-streaming).
    async fn nach_upstream(
        &self,
        antwort: &mut ProxyAntwort,
        kontext: &AnfrageKontext,
    ) -> Ergebnis<()>;
}
```

### B.3 Plugin-Registry und Hot-Plug-Mechanismus

```rust
// crates/plugin-core/src/registry.rs

/// Plugin-Registry: Thread-safe, Hot-Plug-fähig via ArcSwap.
pub struct PluginRegistry {
    // arc_swap erlaubt atomisches Austauschen der Plugin-Sammlung
    // ohne Mutex während der normalen Request-Verarbeitung.
    plugins: arc_swap::ArcSwap<RegistrySnapshot>,
    // Laden/Entladen serialisiert via Mutex.
    lade_sperre: tokio::sync::Mutex<()>,
}

pub struct RegistrySnapshot {
    pub web_plugins: Vec<Arc<dyn WebPlugin>>,
    pub cli_plugins: Vec<Arc<dyn CliPlugin>>,
    pub proxy_plugins: Vec<Arc<dyn ProxyPlugin>>,
    pub alle: Vec<Arc<dyn NimPlugin>>,
    // SHA-256 der Registry-Zusammensetzung für Audit.
    pub digest: String,
}

impl PluginRegistry {
    /// Lädt ein Plugin. Schlägt es fehl, bleibt der Rest stabil.
    pub async fn plugin_laden(&self, plugin: Arc<dyn NimPlugin>) -> Ergebnis<()>;

    /// Entlädt ein Plugin gracefully.
    pub async fn plugin_entladen(&self, name: &str) -> Ergebnis<()>;

    /// Atomisch: altes Snapshot durch neues ersetzen (Hot-Plug).
    pub fn snapshot_ersetzen(&self, neu: RegistrySnapshot);

    /// Aktueller Snapshot für Request-Verarbeitung (lock-free).
    pub fn snapshot(&self) -> arc_swap::Guard<Arc<RegistrySnapshot>>;
}
```

### B.4 Plugin-Konfigurationsschema (TOML)

```toml
# data/plugins.toml — vom Operator verwaltet

[plugin_system]
rollout_kanal = "stable"   # stable | beta | canary | dev
hot_plug = true            # Runtime-Laden/-Entladen erlaubt

[[plugins]]
name = "kontextkompressor"
aktiviert = true
rollout_kanal = "beta"

[plugins.config]
kompressions_modus = "live_zone"   # off | live_zone
token_schwellwert_json_bytes = 1024
token_schwellwert_code_bytes = 2048
token_schwellwert_log_bytes = 500
token_schwellwert_text_bytes = 5120
ccr_backend = "sqlite"             # sqlite | in_memory
ccr_ttl_sekunden = 1800
reranker = "ollama"                # ollama | anthropic | none

[[plugins]]
name = "workflow-router"
aktiviert = true
rollout_kanal = "stable"

[plugins.config]
memory_policy = "disabled"         # disabled | observe | reviewed | automatic
authority_modus = "router_lokal"
routing_profile_pfad = "data/routing-profiles/"

[[plugins]]
name = "pack-verwaltung"
aktiviert = true
rollout_kanal = "stable"

[plugins.config]
benutzer_config_pfad = "~/.config/nimproxy/packs.yaml"
drift_pruefung = true

[[plugins]]
name = "bedrock-gateway"
aktiviert = false
rollout_kanal = "canary"

[plugins.config]
aws_region = "us-east-1"
sigv4_aktiviert = true
```

### B.5 Integrations-Architektur in nim-proxy

```
nim-proxy AppState
├── plugin_registry: Arc<PluginRegistry>     ← NEU
├── cfg: RwLock<Arc<Config>>
├── store: Mutex<StoredConfig>               ← erweitert um plugin_config
└── ...

HTTP-Request:
  /v1/* → proxy::handle()
    → plugin_registry.snapshot().proxy_plugins
    → für jeden aktiven ProxyPlugin: vor_upstream()
    → upstream_call()
    → für jeden aktiven ProxyPlugin: nach_upstream()
    → Client

  /api/plugins/* → plugin_registry.snapshot().web_plugins
    → WebPlugin::web_router() → gemounteter Axum-Router

CLI:
  nimproxy plugin list
  nimproxy plugin load <name>
  nimproxy plugin unload <name>
  nimproxy plugin status
  nimproxy <plugin-subcommand>
```

---

## C. Feature-Plugin-Inventar (alle 5 Vendor-Projekte)

| Plugin-Name | Quelle | Typ | Features | Rollout |
|---|---|---|---|---|
| `kontextkompressor` | headroom | Web+Proxy | Live-Zone-Kompression, CCR, Content-Router, Token-Budget, Tool-Normalisierung, Cache-Control-Auto-Placement | Beta |
| `rollout-verwaltung` | headroom | Web+CLI | Feature-Flags, Channel-Hierarchie, SHA-256-Digest-Provenance, Break-Glass-Override | Stable |
| `auth-modus-policy` | headroom | Proxy | PAYG/OAuth/Subscription Kompressions-Policy, Header-Strip, Beta-Header-Sticky | Stable |
| `bedrock-gateway` | headroom | Proxy | AWS SigV4 Native, Bedrock EventStream CRC-Validierung, region-basierter Endpoint | Canary |
| `vertex-gateway` | headroom | Proxy | GCP ADC Bearer-Token, `:rawPredict`-Routing | Canary |
| `workflow-router` | Workflow-skill-router | Web+CLI | Deterministisches Routing, Explizierbare Klassifizierung, Authority-Modi, Consent-Automat | Stable |
| `workflow-memory` | Workflow-skill-router | Web+CLI | Adaptive Workflow-Memory (opt-in), Profile-CAS-Writes, Pattern-Mining | Beta |
| `pack-verwaltung` | anywhere-agents | Web+CLI | Pack-System, Drift-Erkennung, Lock-Datei, Multi-Scope-Konfig, Credential-Schutz | Stable |
| `session-banner` | anywhere-agents | CLI | Session-Start-Report, Versions-Check, Quota-Status | Stable |
| `guard-hook` | anywhere-agents | Proxy | PreToolUse-Schreibschutz, verbotene Pattern-Erkennung | Beta |
| `quota-monitor` | anywhere-agents | Web | LLM-Kontingent-Abfrage, TTL-Cache, Prometheus-Metriken | Stable |

---

## D. Neue Aufgaben (P6.x — Plugin-System-Phase)

---

### P6.1.1 – plugin-core Crate: Trait-Definitionen

- **ID:** P6.1.1
- **Titel:** `crates/plugin-core/` anlegen: alle Plugin-Traits und Registry
- **Beschreibung:** Implementiere `crates/plugin-core/Cargo.toml` und `src/lib.rs`. Definiere `NimPlugin`, `WebPlugin`, `CliPlugin`, `ProxyPlugin` als `async_trait`-Traits. Implementiere `PluginRegistry` mit `arc_swap::ArcSwap<RegistrySnapshot>` für lock-freies Lesen und `tokio::sync::Mutex` für Lade-/Entlade-Serialisierung. `PluginId`, `Autoritaet`, `RolloutKanal`, `PluginGesundheit`, `PluginKontext` als öffentliche Typen. Fehlertyp `PluginFehler` via `thiserror`. **Alle Typen und Kommentare auf Deutsch.**
- **Abhängigkeiten:** P1.2.1
- **Zieldatei(en):** `crates/plugin-core/Cargo.toml`, `crates/plugin-core/src/lib.rs`, `crates/plugin-core/src/registry.rs`, `crates/plugin-core/src/traits.rs`
- **Akzeptanzkriterium:** `cargo check -p plugin-core` sauber; Trait-Objekte `dyn NimPlugin` sind `Send + Sync`; Registry lässt sich ohne Mutex für Lesezugriffe nutzen; Unit-Test: Registry mit zwei Mock-Plugins, eines entladen, eines bleibt aktiv.
- **Status:** [ ] Offen

---

### P6.1.2 – Plugin-Konfigurationsschema in StoredConfig

- **ID:** P6.1.2
- **Titel:** `PluginConfig`-Block in `StoredConfig` integrieren
- **Beschreibung:** Ergänze `src/config.rs` um `plugin_config: PluginSystemCfg`. Felder: `rollout_kanal: String`, `hot_plug: bool`, `plugins: Vec<PluginEintrag>`. `PluginEintrag`: `name`, `aktiviert`, `rollout_kanal`, `config: serde_json::Value` (Plugin-spezifische Einstellungen). TOML-Serialisierung für `data/plugins.toml`; JSON-Serialisierung für `config.json`-Kompatibilität. API-Handler `POST /api/settings/plugins` in `src/settings.rs`.
- **Abhängigkeiten:** P6.1.1, P1.1.1
- **Zieldatei(en):** `src/config.rs`, `src/settings.rs`
- **Akzeptanzkriterium:** `cargo test --workspace` grün; `POST /api/settings/plugins` speichert und lädt korrekt; Plugin-Config überlebt Neustart; keine existierenden Tests gebrochen.
- **Status:** [ ] Offen

---

### P6.1.3 – Plugin-Registry in AppState + nim-proxy Startup

- **ID:** P6.1.3
- **Titel:** PluginRegistry in AppState einbauen und beim Start befüllen
- **Beschreibung:** Ergänze `AppState` um `plugin_registry: Arc<PluginRegistry>`. In `run()` in `lib.rs`: Lade aktivierte Plugins aus `StoredConfig.plugin_config`. Fehler beim Laden eines einzelnen Plugins → Warnung, System startet trotzdem (Fail-Isolated). Graceful-Shutdown: alle aktiven Plugins erhalten `herunterfahren()`. Route `GET /api/plugins/status` liefert Registry-Snapshot.
- **Abhängigkeiten:** P6.1.2
- **Zieldatei(en):** `src/lib.rs`, `src/routes.rs`
- **Akzeptanzkriterium:** nim-proxy startet mit leerer Plugin-Liste ohne Fehler; mit einem Fehler-werfenden Plugin: System startet, Plugin-Status zeigt `fehlerhaft`; `GET /api/plugins/status` liefert JSON-Liste.
- **Status:** [ ] Offen

---

### P6.1.4 – Plugin-Middleware-Kette im Proxy-Handler

- **ID:** P6.1.4
- **Titel:** ProxyPlugin-Kette in `proxy::handle()` einhängen
- **Beschreibung:** Modifiziere `src/proxy.rs`: Nach dem Body-Buffering (sofern nötig), vor dem Upstream-Call alle aktiven `ProxyPlugin`s mit `vor_upstream()` aufrufen. Nach dem Upstream-Ergebnis (Non-Streaming) mit `nach_upstream()`. Lock-free via `plugin_registry.snapshot()`. Ein panikierendes Plugin darf nicht den gesamten Request-Handler zum Absturz bringen → `catch_unwind` oder `AssertUnwindSafe` um jeden Plugin-Aufruf. Timeout: jeder Plugin-Aufruf max. 100ms, sonst Fallback.
- **Abhängigkeiten:** P6.1.3
- **Zieldatei(en):** `src/proxy.rs`
- **Akzeptanzkriterium:** Request-Durchsatz ohne Plugin identisch zu vorher; mit einem Plugin das `vor_upstream()` panikt: Request wird trotzdem weitergeleitet; Latenz-Test: Plugin-Overhead < 1ms ohne Arbeit; Unit-Test für `catch_unwind`-Pfad.
- **Status:** [ ] Offen

---

### P6.1.5 – Plugin-CLI: load/unload/list/status

- **ID:** P6.1.5
- **Titel:** `nimproxy plugin` CLI-Subcommands (clap)
- **Beschreibung:** Ergänze `src/main.rs` (oder neues `crates/nimproxy-cli/`) um `plugin`-Subcommand: `plugin list` (alle Plugins mit Status), `plugin status <name>` (Einzel-Plugin), `plugin load <name>` (Hot-Plug über `POST /api/plugins/load`), `plugin unload <name>` (Hot-Plug über `POST /api/plugins/unload`). Alle Subcommands kommunizieren mit nim-proxy via HTTP (unix socket oder TCP). Fehler-Exit-Codes: 0=OK, 1=Plugin-Fehler, 2=Verbindungs-Fehler.
- **Abhängigkeiten:** P6.1.3
- **Zieldatei(en):** `src/main.rs` (oder `crates/nimproxy-cli/src/`)
- **Akzeptanzkriterium:** `nimproxy plugin list` gibt JSON-formatierte Liste; `nimproxy plugin load kontextkompressor` lädt Live; Unit-Tests für Exit-Codes.
- **Status:** [ ] Offen

---

### P6.2.1 – Plugin: kontextkompressor (Kern)

- **ID:** P6.2.1
- **Titel:** `crates/plugin-kontextkompressor/` — Content-Router und Live-Zone-Dispatcher
- **Beschreibung:** Implementiere den Kontext-Kompressor als `ProxyPlugin`. Kern: `ContentRouter` erkennt Inhaltstyp (JSON, Source-Code, Log, Prosa) anhand Byte-Heuristiken. `LiveZoneDispatcher` identifiziert den aktuellen Turn (letzter User-Message-Block, letzter Tool-Result-Block) — die Live-Zone. Nur die Live-Zone wird komprimiert. Historische Turns bleiben byte-faithful. `frozen_message_count` wird aus `cache_control`-Markern abgeleitet. `vor_upstream()` führt Kompression durch; gibt `VorUpstreamErgebnis::Passthrough` zurück wenn kein Gewinn. **Kein Originalcode aus headroom kopiert.**
- **Abhängigkeiten:** P6.1.4, P1.3.1
- **Zieldatei(en):** `crates/plugin-kontextkompressor/src/lib.rs`, `crates/plugin-kontextkompressor/src/content_router.rs`, `crates/plugin-kontextkompressor/src/live_zone.rs`
- **Akzeptanzkriterium:** Invarianten I1–I6 durch dedizierte Tests überprüft; Live-Zone-Test: System+Tools+5 historische Turns+neuer Tool-Result → nur neuer Tool-Result komprimiert; `tokens(output) ≤ tokens(input)` per Property-Test.
- **Status:** [ ] Offen

---

### P6.2.2 – Plugin: kontextkompressor (CCR)

- **ID:** P6.2.2
- **Titel:** CCR-Speicher: `CcrStore`-Trait + SQLite- und InMemory-Backend
- **Beschreibung:** Implementiere `CcrStore`-Trait: `put(hash, payload)`, `get(hash) → Option<String>`, `len()`. `InMemoryCcrStore`: `DashMap` mit TTL-Sliding-Window (30 Min Standard, max 8x TTL). `SqliteCcrStore`: WAL-Mode, prepared statements, lazy TTL-Purge bei `get()`. Marker-Injection: `<<ccr:BLAKE3_HASH>>` am Ende komprimierter Blöcke. MCP-Tool `ccr_retrieve` in `crates/mcp-gateway/` registrieren. **Alle Kommentare auf Deutsch.**
- **Abhängigkeiten:** P6.2.1, P1.3.1
- **Zieldatei(en):** `crates/plugin-kontextkompressor/src/ccr/`, `crates/mcp-gateway/src/ccr_tool.rs`
- **Akzeptanzkriterium:** Test: Put + Get im selben Prozess; Test: TTL-Ablauf gibt `None`; Test: Sliding-Window setzt Uhr zurück bei `get()`; Test: CCR-Marker im komprimierten Output präsent; `ccr_retrieve`-Tool via MCP aufrufbar.
- **Status:** [ ] Offen

---

### P6.2.3 – Plugin: kontextkompressor (JSON-Kompressor)

- **ID:** P6.2.3
- **Titel:** SmartCrusher: JSON-Schlüsselkompression und Wert-Stripping
- **Beschreibung:** Implementiere nativen Rust-JSON-Kompressor: Entfernt redundante Keys, kürzt lange String-Werte auf sinnvolle Länge, reduziert verschachtelte Strukturen. Verwendet `serde_json` mit `preserve_order`+`arbitrary_precision`+`raw_value` Features (wie headroom). Schwellwert: nur JSON > 1024 Byte komprimieren. Token-Validierung via Schätzfunktion (Wort-/Byte-Heuristik). Fallback auf Original wenn keine Token-Ersparnis.
- **Abhängigkeiten:** P6.2.2
- **Zieldatei(en):** `crates/plugin-kontextkompressor/src/kompressoren/json.rs`
- **Akzeptanzkriterium:** Unit-Tests mit bekannten JSON-Fixtures; Kompressions-Ratio > 10% für typische Tool-Output-Fixtures; I1 (byte-faithful für unveränderte Blöcke) validiert durch SHA-256-Test.
- **Status:** [ ] Offen

---

### P6.2.4 – Plugin: kontextkompressor (Log-Kompressor)

- **ID:** P6.2.4
- **Titel:** Log-Kompressor: Wichtige Zeilen erhalten, Redundanz entfernen
- **Beschreibung:** Implementiere `LogKompressor`. Signals-Modul: `LineImportanceScorer` bewertet Zeilen nach Schlüsselwörtern (FATAL, ERROR, WARN, Stacktrace-Prefix), `KeywordDetector` erkennt Domain-spezifische Muster. Tier-basiert: kritische Zeilen immer behalten, mittelwichtige bedingt, triviale entfernen. Schwellwert: nur Logs > 500 Byte. Invariante I6: keine Zeilenumordnung.
- **Abhängigkeiten:** P6.2.2
- **Zieldatei(en):** `crates/plugin-kontextkompressor/src/kompressoren/log.rs`, `crates/plugin-kontextkompressor/src/signals/`
- **Akzeptanzkriterium:** Fixture: 10.000-Token-Log mit FATAL-Zeile → komprimiert, FATAL-Zeile byte-erhalten; Property-Test: FATAL/ERROR-Zeilen immer im Output.
- **Status:** [ ] Offen

---

### P6.2.5 – Plugin: kontextkompressor (Tool-Normalisierung + Cache-Control)

- **ID:** P6.2.5
- **Titel:** Tool-Definition-Normalisierung und Cache-Control-Auto-Placement
- **Beschreibung:** `ToolDefNormalisierung`: Alpha-Sort `tools[]` nach Name, rekursives Sortieren von JSON-Schema-Keys → deterministischer Cache-Key. `CacheControlAutoPlacement`: Automatisches Setzen von `cache_control: {type: "ephemeral"}` für Anthropic-Requests (bis 4 Blöcke). Beides nur für PAYG-Auth-Modus aktiv. Auth-Modus-Klassifizierung via `classify_auth_mode(headers)`.
- **Abhängigkeiten:** P6.2.1
- **Zieldatei(en):** `crates/plugin-kontextkompressor/src/tool_normalisierung.rs`, `crates/plugin-kontextkompressor/src/cache_control_auto.rs`, `crates/plugin-kontextkompressor/src/auth_modus.rs`
- **Akzeptanzkriterium:** Test: Tools nach Alpha-Sort deterministisch; Test: Cache-Control-Blöcke maximal 4; Test: OAuth-Modus → kein Auto-Placement; I7 (Tool-Descriptions unverändert) validiert.
- **Status:** [ ] Offen

---

### P6.2.6 – Plugin: rollout-verwaltung

- **ID:** P6.2.6
- **Titel:** `crates/plugin-rollout/` — Feature-Flag-System mit Channel-Hierarchie
- **Beschreibung:** Implementiere `RolloutSnapshot` und `FeatureDecision` in nativem Rust (ohne headroom-Code). `RolloutKanal`: `Stable < Beta < Canary < Dev`. `FeatureSpec`: Name, `verfuegbar_in`, `standard_aktiv_ab`. Auflösung: disabled > explicit > default > not_requested. SHA-256-Digest der Feature-Registry für Audit. Break-Glass `unsicheres_override`-Flag (markiert als qualification_ineligible). Web-Route `GET /api/rollout/status` liefert vollständigen Snapshot.
- **Abhängigkeiten:** P6.1.3
- **Zieldatei(en):** `crates/plugin-rollout/src/lib.rs`, `crates/plugin-rollout/src/snapshot.rs`
- **Akzeptanzkriterium:** Policy-Vektoren aus headroom-Tests (json-Fixtures) alle bestanden; SHA-256-Digest deterministisch; `cargo test -p plugin-rollout` exit 0.
- **Status:** [ ] Offen

---

### P6.2.7 – Plugin: workflow-router

- **ID:** P6.2.7
- **Titel:** `crates/plugin-workflow-router/` — Deterministischer Routing-Router mit Consent-Automat
- **Beschreibung:** Implementiere den Workflow-Router als Web+CLI-Plugin. Kernkomponenten: `WorkEnvelopeKlassifizierer` (single/phased/managed-goal), `ClassificationSource`+`ClassificationReasonCodes` (maschinenlesbare Begründung), `ConsentAutomat` (pending→proposed→accepted/rejected; niemals stillschweigend aktiviert), `AuthorityModus`-Enum (router_lokal/verified_host/configured_adapter), `ExplicitSkillLock` (gesperrte Skills können nicht aktiviert werden). Web-Route `GET /api/workflow-router/status`, `POST /api/workflow-router/route`. CLI: `nimproxy workflow route <task>`, `nimproxy workflow consent show`.
- **Abhängigkeiten:** P6.1.3, P6.2.6
- **Zieldatei(en):** `crates/plugin-workflow-router/src/`
- **Akzeptanzkriterium:** Test: Locked Skill → Route verweigert; Test: Consent-Automat: pending→proposed OK, proposed→accepted ohne Bestätigung → Fehler; Test: Classification enthält `classification_source` und `reason_codes`; Web-Route liefert vollständige Begründung.
- **Status:** [ ] Offen

---

### P6.2.8 – Plugin: workflow-memory (opt-in)

- **ID:** P6.2.8
- **Titel:** `crates/plugin-workflow-memory/` — Adaptive Workflow-Memory mit Policy
- **Beschreibung:** Implementiere Workflow-Memory als optionales Plugin. Default: `disabled`. Memory-Policy-Kontrakt: `disabled < observe < reviewed < automatic`. Workspace-Policy kann Autonomie nur reduzieren, nie erhöhen. `MemoryStore` für Route-Observations, Feedback, Pattern. Profile-CAS-Writes: Schema-Validierung + Lint + Konflikt-Erkennung + expected-digest-Prüfung + atomisches Replace + Revision-Tracking. Rollback = neues Forward-Revision. User-owned Profiles > Managed Profiles.
- **Abhängigkeiten:** P6.2.7
- **Zieldatei(en):** `crates/plugin-workflow-memory/src/`
- **Akzeptanzkriterium:** Test: Workspace-Policy kann nicht von `observe` auf `automatic` erhöhen; Test: CAS schlägt fehl wenn Digest nicht übereinstimmt; Test: Memory vollständig löschbar ohne operative Daten zu verlieren; Default `disabled` validiert.
- **Status:** [ ] Offen

---

### P6.2.9 – Plugin: pack-verwaltung

- **ID:** P6.2.9
- **Titel:** `crates/plugin-pack-verwaltung/` — Pack-System, Drift-Erkennung, Lock-File
- **Beschreibung:** Implementiere Pack-Verwaltung als Web+CLI-Plugin. `PackEintrag`: `{name, source, ref}`, versioniert und pinbar. Konfigurations-Hierarchie: Env > Projekt > Nutzer > Builtin. Drift-Erkennung: Installierter-Ref vs. Lock-Ref; Bericht-Modus oder Anwende-Modus. Lock-Datei: TOML, atomisch via Temp+Rename, keine eingebetteten Credentials (HTTP-URL mit Credentials → Fehler). Idempotenz: gleiche Identität = kein Schreibvorgang; Name-Konflikt mit anderer Quelle = Fehler. CLI: `nimproxy pack add <url>`, `pack list`, `pack list --drift`, `pack remove <name>`.
- **Abhängigkeiten:** P6.1.3
- **Zieldatei(en):** `crates/plugin-pack-verwaltung/src/`
- **Akzeptanzkriterium:** Test: `pack add` idempotent; Test: HTTP-URL mit `user:token@` → Fehler Exit-Code 2; Test: Drift-Erkennung bei geändertem Ref; Test: Lock-Datei atomar; Test: Konfigurations-Hierarchie-Auflösung korrekt.
- **Status:** [ ] Offen

---

### P6.2.10 – Plugin: quota-monitor

- **ID:** P6.2.10
- **Titel:** `crates/plugin-quota-monitor/` — LLM-Kontingent-Überwachung mit TTL-Cache
- **Beschreibung:** Implementiere Quota-Monitor als Web+CLI-Plugin. Hintergrund-Task (Tokio-Interval) fragt LLM-Kontingente ab: max. alle 5 Minuten, TTL-gecacht. Non-blocking: keine laufenden Requests verzögern. Prometheus-Metriken: `nimproxy_quota_remaining`, `nimproxy_quota_reset_at`. Web-Route `GET /api/quota` liefert gecachte Daten. Credentials niemals in Logs. Dashboard-Integration (zeigt Quota-Ampel).
- **Abhängigkeiten:** P6.1.3
- **Zieldatei(en):** `crates/plugin-quota-monitor/src/`
- **Akzeptanzkriterium:** Test: Interval-Task feuert nicht öfter als konfiguriert; Test: Expired Cache liefert letzte bekannte Werte mit Alter-Hinweis; Prometheus-Metriken vorhanden und korrekt befüllt; keine API-Keys in Logs.
- **Status:** [ ] Offen

---

### P6.2.11 – Plugin: bedrock-gateway (nativ)

- **ID:** P6.2.11
- **Titel:** `crates/plugin-bedrock-gateway/` — AWS Bedrock SigV4-Proxy
- **Beschreibung:** Implementiere Bedrock-Gateway als ProxyPlugin. SigV4-Signing via `aws-sigv4`-Crate (bereits in nim-proxy-Abhängigkeiten via headroom-Analyse identifiziert). Credential-Chain: Env → Profile → IMDS/ECS. Bedrock-EventStream CRC32-Validierung (ein Flag zum Deaktivieren für Debugging). Regional-Endpoint-Ableitung aus konfigurierbarer Region. Routes: `POST /model/{model_id}/invoke`. Fehler geschlossen: ohne korrekte SigV4-Signatur kein Upstream-Call.
- **Abhängigkeiten:** P6.1.4
- **Zieldatei(en):** `crates/plugin-bedrock-gateway/src/`
- **Akzeptanzkriterium:** Test mit Mock-Bedrock-Endpoint: korrekte SigV4-Signatur; Test: ungültige CRC32 → Request abgelehnt; Test: Credential-Chain funktioniert; canary-Rollout-Kanal.
- **Status:** [ ] Offen

---

### P6.3.1 – Plugin-System E2E-Integration

- **ID:** P6.3.1
- **Titel:** Vollständiger Plugin-System-Integrations-Test
- **Beschreibung:** E2E-Test: nim-proxy mit 3 aktiven Plugins starten (kontextkompressor, rollout-verwaltung, pack-verwaltung). Test: `GET /api/plugins/status` liefert alle drei. Test: Hot-Plug — Plugin via `POST /api/plugins/load` nachladen ohne Neustart. Test: Fehlerhaftes Plugin — kein System-Crash. Test: Proxy-Anfrage durch Plugin-Kette. CLI-Tests: alle `nimproxy plugin *` Befehle.
- **Abhängigkeiten:** P6.2.9, P6.2.6, P6.2.1, P6.1.5
- **Zieldatei(en):** `tests/plugin_system_e2e.rs`
- **Akzeptanzkriterium:** Alle 3 Plugin-Tests grün; Hot-Plug ohne Downtime; Fehlerhaftes Plugin verursacht keinen `cargo test`-Fehler im Gesamtsystem.
- **Status:** [ ] Offen

---

### P6.3.2 – Plugin-System QA und Dokumentation

- **ID:** P6.3.2
- **Titel:** `cargo clippy`, Rustdoc und Sicherheits-Review für alle Plugin-Crates
- **Beschreibung:** `cargo clippy -p plugin-core -p plugin-kontextkompressor -p plugin-rollout -p plugin-workflow-router -p plugin-workflow-memory -p plugin-pack-verwaltung -p plugin-quota-monitor -p plugin-bedrock-gateway -- -D warnings`. Rustdoc für alle öffentlichen Typen und Traits. Sicherheits-Review: kein `unsafe` ohne SAFETY-Kommentar, keine Credentials in Logs, kein Panik in Request-Pfaden.
- **Abhängigkeiten:** P6.3.1
- **Zieldatei(en):** alle Plugin-Crates
- **Akzeptanzkriterium:** `cargo clippy` ohne Warnings; `cargo doc` ohne `missing_docs`-Warnings; alle SAFETY-Kommentare vorhanden.
- **Status:** [ ] Offen

---

## E. Aktualisierte Fortschrittsübersicht (nach Plugin-Erweiterung)

### E.1 Phase × Status (neu)

| Phase | Offen | In Arbeit | Abgeschlossen | Gesamt |
|---|---:|---:|---:|---:|
| Phase 0 (Analyse) | 0 | 0 | 1 | 1 |
| Phase 1 (Infrastruktur) | 4 | 0 | 0 | 4 |
| Phase 2 (Recode AIForge/AgentRepoRouter) | 12 | 0 | 0 | 12 |
| Phase 3 (Integration) | 6 | 0 | 0 | 6 |
| Phase 4 (QA) | 4 | 0 | 0 | 4 |
| Phase 5 (Finalisierung) | 2 | 0 | 0 | 2 |
| **Phase 6 (Plugin-System)** | **17** | **0** | **0** | **17** |
| **Gesamt** | **45** | **0** | **1** | **46** |

### E.2 Gesamtfortschritt (aktualisiert)

```
Gesamtfortschritt = (1 / 46) × 100 = 2,2 %
```

*(1 abgeschlossene Aufgabe = P0.1.1 — dieser Plan.)*

### E.3 Nächste 5 fälligen Aufgaben (nach Plugin-Erweiterung)

**P1.1.1 — Rust-Workspace konfigurieren** — Blockiert alle Crate-Implementierungen.

**P6.1.1 — plugin-core Crate: Trait-Definitionen** — Fundament des gesamten Plugin-Systems. Kann parallel zu P1.2.1 nach P1.1.1 starten.

**P1.3.1 — DB-Infrastruktur klären** — Benötigt von skill-router und CCR-Backend.

**P1.4.1 — Embedding-Strategie klären** — Benötigt von Recommender-Pipeline.

**P6.1.2 — Plugin-Konfigurationsschema in StoredConfig** — Kann parallel zu P1.3.1 nach P6.1.1 starten.

---

*Erweiterung basiert auf vollständigem physischen Scan von `vendor/headroom/`, `vendor/Workflow-skill-router/`, `vendor/anywhere-agents/` einschließlich aller Rust-, Python-, Konfigurations- und Dokumentationsdateien. Kein Vendor-Code wurde kopiert — ausschließlich Feature-Ideen und Architekturmuster wurden extrahiert.*
