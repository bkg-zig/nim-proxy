# Plan: crates/skill-router — Eigenständiges Rust-Crate

> Status: ABGESCHLOSSEN  
> Ziel: Alle 7 Vendor-Apps als kohärente, selbst geschriebene Rust-Bibliothek vereinen.  
> Kein Wrapper, kein Thin-Shim — neues Design, das die Stärken jeder Quelle kombiniert.

---

## Hintergrund: Was jede Vendor-App beiträgt

| Vendor-App | Kern-Konzept | Portiert als |
|---|---|---|
| **headroom** (Rust) | `InMemoryCcrStore` — DashMap + FIFO-Eviction + Sliding-Window-TTL | `ccr.rs` |
| **headroom** (Rust) | `KeywordDetector` — aho-corasick, Wort-Grenzen, Kontext-sensitiv | `keyword.rs` |
| **headroom** (Rust) | `ContentDetector` — 7 Typen (JSON/Code/Diff/HTML/Search/Log/Text) | `content_detector.rs` |
| **Workflow-skill-router** (Python) | `analyze_task_signals()` — deterministisch, Regex, Negation, Unicode | `task_signal.rs` |
| **anywhere-agents** (Markdown) | `guard-hook.md` — Fail-closed Pattern-Gate, Deny-on-first-match | `guard.rs` |
| **skilldb** (JSON/SQLite) | 180.587 Skills, FTS5-Index, `installs` als Qualitätssignal | `skill_index.rs` |
| **prompt-enhancer-cli** (TypeScript) | Provider-Trait, OpenAI-kompatibles Enhancement, Streaming | `prompt_enhancer.rs` |
| **AIForge** (Python) | `recommend()` Pipeline — embed→retrieve→dedup→rerank | `pipeline.rs` (vereinfacht) |
| **Wax** (Swift) | `QueryAnalyzer` — Entitäten, Intent, Spezifizität | `task_signal.rs` (Intent-Erkennung) |
| **AgentRepoRouter** (Python) | Keyword→Skill Lookup-Reihenfolge, max 3 Kandidaten | `pipeline.rs` (Dispatch-Regeln) |

---

## Architektur

```
Eingehender Prompt
      │
      ▼
┌─────────────────────────────────────────────────────────┐
│  Pipeline::route(prompt, path)                          │
│                                                         │
│  [1] GuardHook      — guard.rs                          │
│      Pattern-Gate: rm -rf / DROP DATABASE / secret=     │
│      → Err(GuardBlockiert) bei Treffer                  │
│                                                         │
│  [2] ContentDetector — content_detector.rs              │
│      7 Typen: JSON·Code·Diff·HTML·Search·Log·Text       │
│      Confidence-Schwellen (0.5–0.7)                     │
│                                                         │
│  [3] KeywordDetector — keyword.rs                       │
│      aho-corasick, Wort-Grenzen, Kontext (Diff/Log/Text)│
│      Feuer-Kategorien: Error·Warning·Security·Markdown  │
│                                                         │
│  [4] TaskSignalAnalyse — task_signal.rs                 │
│      plan/implement/test/document, Negation, Multi-Stage│
│      Unicode-Normalisierung, Numbered Stages            │
│                                                         │
│  [5] SkillIndex::lookup — skill_index.rs                │
│      FTS5-Query: keywords → Vec<SkillTreffer>           │
│      Cache: SHA-256(normalized_keywords) → Hit          │
│      max 3 Kandidaten, sortiert nach installs DESC      │
│                                                         │
│  [6] PromptEnhancer::anreichern — prompt_enhancer.rs    │
│      Optional: Skill-Kontext in Prompt einbauen         │
│      Kein LLM-Call wenn keine Hints vorhanden           │
│                                                         │
│  [7] CCR-Cache — ccr.rs                                 │
│      BLAKE3(body) → gecachtes Ergebnis                  │
│      Sliding-Window-TTL, FIFO-Eviction                  │
└─────────────────────────────────────────────────────────┘
      │
      ▼
PipelineErgebnis { skill_hints, content_typ, task_profil, ... }
```

### Invarianten

1. **Kein LLM-Call im Hot-Path** — alle Analysen sind deterministisch, kein Netz.
2. **Fail-closed** — GuardHook blockiert bei erstem Match.
3. **Zero Token-Kosten** — FTS5-Lookup, aho-corasick, Regex — kein API-Call.
4. **CCR ist optional** — Pipeline funktioniert ohne Cache korrekt.
5. **skilldb ist optional** — wenn keine DB, liefert SkillIndex leeren Vec.

---

## Dateien und Verantwortlichkeiten

### `crates/skill-router/Cargo.toml`
- Status: ✅ existiert
- Abhängigkeiten: rusqlite (bundled+fts5), dashmap, aho-corasick, regex, sha2, hex, blake3, bytes, serde, reqwest (optional)

### `crates/skill-router/src/lib.rs`
- Crate-Root
- Re-exportiert: `Pipeline`, `PipelineErgebnis`, `PipelineFehler`, `SkillTreffer`
- `mod`-Deklarationen für alle Submodule

### `crates/skill-router/src/ccr.rs`
**Quelle:** `vendor/headroom/crates/headroom-core/src/ccr/`

**Portiertes Design:**
- Trait `CcrStore: Send + Sync` — `put(hash, payload)`, `get(hash) → Option<String>`
- `InMemoryCcrStore` — DashMap<String, Eintrag> + Mutex<VecDeque<String>> für FIFO
- Sliding-Window-TTL: jeder `get`-Hit startet den Timer neu
- Absolute Max-Lifetime: 8× die Idle-TTL (verhindert ewiges Pinning)
- Lazy Eviction: erst beim nächsten `get` wird ein abgelaufener Eintrag entfernt
- TOCTOU-Schutz: `remove_if` (atomisch auf DashMap-Shard)
- `compute_key(payload: &[u8]) → String` — BLAKE3, erste 24 Hex-Chars
- `marker_for(hash: &str) → String` — `<<ccr:HASH>>`
- Standard-Kapazität: 1000, Standard-TTL: 30 Minuten

**Abweichungen von headroom:**
- Kein Redis-Backend (benötigt Feature-Flag, nicht im Scope)
- Kein SQLite-Backend (In-Memory reicht für nim-proxy Session-Scale)
- Kein `blake3`-Crate nötig: wir verwenden SHA-256 (bereits im Workspace)

**Tests (inline):**
- put→get liefert Payload
- Fehlendes Hash → None
- Kapazitäts-Eviction (ältester raus)
- TTL-Ablauf → None
- TOCTOU-Regression

---

### `crates/skill-router/src/keyword.rs`
**Quelle:** `vendor/headroom/crates/headroom-core/src/signals/keyword_detector.rs`

**Portiertes Design:**
- `KeywordRegistry` — statische Keyword-Sets (error, warning, importance, security, markdown_prefixes, error_indicators)
- `ImportanceKategorie` — Error·Warning·Security·Importance·Markdown
- `ImportanceKontext` — Diff·Log·Text·Search
- `ImportanceSignal` — matched(kategorie, priorität, konfidenz) | neutral()
- `KeywordDetector::score(line, kontext) → ImportanceSignal`
- aho-corasick Automaten: universal (error+importance), warning, security — getrennt nach Kontext
- Wort-Grenzen: `is_word_boundary(bytes, start, end)` — ASCII `[A-Za-z0-9_]`
- Bug-Fix aus headroom (3e1): `token` aus Security entfernt, `abort/timeout/denied/rejected` zu Error hinzugefügt

**Tests (inline):**
- UPPERCASE ERROR → Error
- `timeout` → Error (Bug-Fix)
- `token` in LLM-Kontext → kein Security-Signal
- Warning nur in Search/Log/Text, nicht in Diff
- Markdown-Header nur in Text-Kontext
- Wort-Grenzen schließen Teilstring-Treffer aus

---

### `crates/skill-router/src/content_detector.rs`
**Quelle:** `vendor/headroom/crates/headroom-core/src/transforms/content_detector.rs`

**Portiertes Design — 7 Typen:**
```
1. JSON Array (starts with '[', vollständig parsebar)   → Konfidenz 0.8–1.0
2. Git Diff (diff --git, @@ Hunks, +/- Zeilen)         → Konfidenz ≥0.7
3. HTML (DOCTYPE, <html>, structural tags)             → Konfidenz ≥0.7
4. Search/Grep (file:line:content Muster)              → Konfidenz ≥0.6
5. Build/Log Output (ERROR/WARN/INFO Level-Tags)       → Konfidenz ≥0.5
6. Source Code (Python/JS/TS/Go/Rust/Java Muster)      → Konfidenz ≥0.5
7. Plain Text (Fallback)                               → Konfidenz 0.5
```

- Dispatch-Reihenfolge identisch mit headroom (JSON zuerst, Fallback zuletzt)
- Path-Shape-Guard: `prefix_looks_like_path` verhindert CMTrace-Fehlklassifikation
- `DetectionErgebnis { content_typ, konfidenz, metadaten: HashMap }`
- `PromptTyp` als bounded vocabulary für Metriken (als_label() → stable str)

**Tests (inline):**
- JSON Array of Dicts → Konfidenz 1.0
- Leerer Inhalt → PlainText, Konfidenz 0.0
- git diff → GitDiff ≥0.7
- CMTrace-Records → BuildOutput (Regression)
- Grep-Output → SearchResults
- Rust-Code → SourceCode language="rust"

---

### `crates/skill-router/src/task_signal.rs`
**Quelle:** `vendor/Workflow-skill-router/packages/router-core/src/workflow_skill_router/routing/task_signal_analyzer.py`

**Portiertes Design:**
- Unicode-Normalisierung: NFKC + casefold (lowercase) — via `unicode-normalization` oder direkt `to_lowercase`
- `ActionFamily` — Plan·Implement·Test·Document (enum, Copy)
- Regex-Sets (`_ACTION_PATTERNS`): plan/analyze/analyse, implement/build/develop/code, test/verify/validate, document/write docs
- Negation-Erkennung: `do not|don't|skip` im 48-Zeichen-Fenster vor dem Match
- Koordinierte Negation: `do not X or Y` — beide werden ignoriert
- Sequenz-Marker: `then|after that|finally|next|先|再|接著|最後`
- Numbered Stages: `^\d{1,2}[.)、]` am Zeilenanfang + Action → Multi-Stage
- Strong-Evidence-Tags: cross-repo, milestone, dependency-dag, resumable (≥2 → ManagedGoal)
- `AufgabenProfil` — Einfach·MehrPhasig·VerwaltetsZiel
- `SignalAnalyse { profil, aktionen, reason_codes, konfidenz }`

**Abweichung von router_workflow.rs (src/):**
- Vollständige Regex-Patterns statt simple `contains_word`
- Negations-Erkennung (vorher fehlte das komplett)
- Numbered-Stages-Erkennung
- Unicode NFKC-Normalisierung

**Tests (inline):**
- Einfacher Implement-Task
- `do not plan` → Plan nicht erkannt
- `analyze then implement` → MehrPhasig + multi-stage-sequence
- `cross-repo milestones` → VerwaltetsZiel
- Nummerierte Stages `1. implement 2. test` → MehrPhasig

---

### `crates/skill-router/src/guard.rs`
**Quelle:** `vendor/anywhere-agents/docs/guard-hook.md`

**Portiertes Design:**
- Statische Pattern-Tabelle: `GuardPattern { muster, kategorie }`
- Kategorien: `destruktiv` (rm -rf, DROP DATABASE, TRUNCATE TABLE, DELETE FROM, FORMAT C:), `secret` (api_key=, secret=, password=, private_key)
- Case-insensitiver Substring-Match (kein Regex → kein ReDoS-Risiko)
- Fail-closed: erster Treffer gewinnt
- `GuardErgebnis { geblockt, kategorie, muster }`
- `guard_pruefen(text: &str) → GuardErgebnis`

**Erweiterung gegenüber bestehender guard_pruefen in router_workflow.rs:**
- Gleiche Patterns, aber als eigenständiges Modul mit klarer API
- Vorbereitung für Laden zusätzlicher Patterns aus Config / skilldb-Tags

**Tests (inline):**
- Normaler Prompt → nicht geblockt
- `rm -rf` → destruktiv
- `DROP DATABASE` case-insensitiv → destruktiv
- `API_KEY=sk-abc` → secret
- Leerer String → nicht geblockt

---

### `crates/skill-router/src/skill_index.rs`
**Quelle:** `vendor/skilldb/` + `vendor/AIForge/server/src/aiforge/recommender/`

**Design:**
```
SkillIndex {
    conn: Arc<Mutex<rusqlite::Connection>>,  // bundled SQLite, FTS5
    cache: Arc<Mutex<HashMap<String, Vec<SkillTreffer>>>>,  // SHA-256(keywords) → Hits
    cache_eintraege: usize,   // aktuell gecacht
    max_cache: usize,         // Standard: 512
}
```

**Datenbankschema:**
```sql
CREATE TABLE IF NOT EXISTS skills (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT,
    owner       TEXT,
    repo        TEXT,
    github_url  TEXT,
    sources     TEXT NOT NULL DEFAULT '',
    installs    INTEGER NOT NULL DEFAULT 0,
    category    TEXT,
    tags        TEXT   -- JSON-Array als Text
);

CREATE VIRTUAL TABLE IF NOT EXISTS skills_fts
USING fts5(name, description, content=skills, content_rowid=rowid);
```

**skilldb.json-Import:**
- `SkillIndex::aus_json(pfad: &Path) → Result<Self>` — liest JSON, füllt DB in einer Transaktion
- Jede Row: `{ id, name, owner, repo, skillPath, githubUrl, sources, installs }`
- `description` aus `skills-frontmatter.json` wenn vorhanden (optional, kein Pflichtfeld)
- Import ist idempotent: `INSERT OR REPLACE`

**Lookup:**
```rust
pub fn lookup(&self, keywords: &[&str], max: usize) -> Vec<SkillTreffer>
```
- Cache-Key: `SHA-256(keywords.join(" "))` → Hex-String
- FTS5-Query: `name:word OR description:word` für jedes Keyword
- ORDER BY installs DESC LIMIT max
- Ergebnis: `Vec<SkillTreffer { id, name, description, installs, grund }>`

**Fallback:** Wenn keine DB → leerer Vec (kein Panic)

**Tests (inline):**
- In-Memory-DB mit 3 Test-Skills
- FTS-Lookup findet korrekten Skill
- Cache-Hit bei zweitem Aufruf
- Leere Keywords → leerer Vec
- Keine DB → leerer Vec (kein Panic)

---

### `crates/skill-router/src/prompt_enhancer.rs`
**Quelle:** `vendor/prompt-enhancer-cli/src/lib/enhancement/engine.ts` + `vendor/prompt-enhancer-cli/src/lib/providers/opencode.ts`

**Design:**
```rust
pub trait EnhancementProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn anreichern(&self, prompt: &str, optionen: &EnhancementOptionen) -> Result<String, EnhancementFehler>;
}
```

**Providers:**
- `OpenAiKompatibelProvider` — OpenAI-kompatibles API (NIM, OpenCode, Gemini, etc.)
  - `POST /chat/completions` mit System-Prompt
  - Rate-Limit-Handling: 429 → Fehler mit Hinweis
  - `FreeUsageLimitError` → sprechender Fehler
- `KeinProvider` — Dummy, liefert unverändertes Prompt zurück (Test + Fallback)

**`EnhancementEngine`:**
```rust
pub struct EnhancementEngine {
    provider: Arc<dyn EnhancementProvider>,
    system_prompt: String,
}
impl EnhancementEngine {
    pub async fn anreichern(&self, prompt: &str, skill_hints: &[SkillTreffer]) -> String
}
```
- Wenn `skill_hints` leer → Prompt unverändern zurück (kein API-Call)
- Wenn Hints vorhanden → System-Prompt + Skill-Kontext + Original-Prompt → Enhanced

**Tests (inline):**
- `KeinProvider` → unverändertes Prompt
- Leere Hints → kein Provider-Call

---

### `crates/skill-router/src/pipeline.rs`
**Quelle:** `vendor/AIForge/server/src/aiforge/recommender/pipeline.py` + Dispatch-Logik aus `anywhere-agents` + `AgentRepoRouter`

**Design:**
```rust
pub struct Pipeline {
    guard:     GuardHook,
    detector:  ContentDetector,
    keyword:   KeywordDetector,
    signal:    TaskSignalAnalyser,
    index:     Arc<SkillIndex>,
    enhancer:  Arc<EnhancementEngine>,
    ccr:       Arc<InMemoryCcrStore>,
}

pub struct PipelineErgebnis {
    pub model_id:     String,         // Routing-Ziel
    pub skill_hints:  Vec<SkillTreffer>,
    pub content_typ:  PromptTyp,
    pub task_profil:  AufgabenProfil,
    pub konfidenz:    &'static str,
    pub enhanced:     String,         // angereicherter Prompt
}

pub enum PipelineFehler {
    GuardBlockiert { kategorie: &'static str, muster: &'static str },
    JsonFehler(serde_json::Error),
}
```

**Pipeline-Schritte:**
1. `ccr.get(blake3_key)` → bei Cache-Hit: direkt Ergebnis zurück
2. `guard_pruefen(prompt)` → bei Treffer: `Err(GuardBlockiert)`
3. `detector.erkennen(prompt)` → `PromptTyp + Konfidenz`
4. `keyword.score(erste_zeile, kontext)` → `ImportanceSignal`
5. `signal.analysieren(prompt)` → `SignalAnalyse`
6. `index.lookup(keywords, 3)` → `Vec<SkillTreffer>`
7. `enhancer.anreichern(prompt, &hints).await` → `String`
8. Ergebnis bauen, in CCR cachen
9. Metriken: `nimproxy_skillrouter_*`

**Dispatch-Regeln (AgentRepoRouter-Logik):**
- Keyword-Match → höchste Priorität
- Content-Type-Match → mittlere Priorität
- Action-Family-Match → niedrigste Priorität
- Kein Match → leere Hints (nie aufzwingen)
- Max 3 Kandidaten

**Tests (inline):**
- Vollständiger Durchlauf mit Mock-Index
- GuardHook blockiert `rm -rf`
- Cache-Hit beim zweiten identischen Prompt
- Leerer Prompt → keine Panic

---

### `crates/skill-router/src/lib.rs`
- `mod ccr`, `mod keyword`, `mod content_detector`, `mod task_signal`, `mod guard`, `mod skill_index`, `mod prompt_enhancer`, `mod pipeline`
- Re-Exports: alles was nim-proxy braucht
- Keine transitive Abhängigkeit von axum (das Crate ist bibliotheksrein)

---

## Abhängigkeiten im Detail

```toml
[dependencies]
serde          = { workspace = true }
serde_json     = { workspace = true }
tracing        = { workspace = true }
metrics        = "0.24"
bytes          = "1"
tokio          = { workspace = true }
reqwest        = { version = "0.12", default-features = false, features = ["rustls-tls","json"] }
rusqlite       = { version = "0.32", features = ["bundled"] }
sha2           = "0.10"
hex            = "0.4"
aho-corasick   = { workspace = true }
regex          = { workspace = true }
dashmap        = "6"
```

**Warum kein blake3:** SHA-256 ist bereits im Workspace, BLAKE3 bringt keinen funktionalen Vorteil für den CCR-Key-Einsatz. headroom nutzt BLAKE3 wegen Python-Parity; wir haben keine Python-Parity-Anforderung.

**Warum kein sqlx:** rusqlite mit `bundled`-Feature bringt SQLite als statische Bibliothek mit — kein System-SQLite nötig, kein async-Overhead für synchrone FTS5-Abfragen, die <1ms dauern.

**Warum kein fastembed-rs:** skilldb braucht kein Embedding. FTS5 reicht für Keyword-basiertes Routing.

---

## Nicht in Scope (bewusste Ausschlüsse)

| Funktion | Warum ausgelassen |
|---|---|
| Wax (Swift) | Apple-only, nicht auf Linux portierbar |
| AIForge Embedding-Pipeline | Kein Embedder verfügbar ohne externen Service |
| Workflow-Memory SQLite | Separate Entscheidung (M6 plugin-workflow-memory) |
| Redis-CCR-Backend | Multi-Worker erst relevant wenn horizontal skaliert |
| MCP-Gateway | Eigenes Crate (M5) |
| Drift-Detektor (headroom) | Plugin-Scope (M6 plugin-kontextkompressor) |

---

## Reihenfolge der Implementierung

```
ccr.rs → keyword.rs → content_detector.rs → task_signal.rs
→ guard.rs → skill_index.rs → prompt_enhancer.rs → pipeline.rs → lib.rs
```

Jedes Modul hat eigene inline `#[cfg(test)]` — nach jedem Modul läuft `cargo test -p skill-router`.

---

## Akzeptanzkriterien

- `cargo check --package skill-router` exit 0
- `cargo test --package skill-router` exit 0, alle Tests grün
- `cargo fmt --check` exit 0
- `cargo clippy --package skill-router -- -D warnings` exit 0
- Kein `unsafe`-Block
- Keine `.unwrap()` im Produktionspfad (nur in Tests erlaubt)
- Alle öffentlichen Typen haben `///`-Dokumentation
