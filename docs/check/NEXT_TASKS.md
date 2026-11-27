# NEXT_TASKS — Stand: 2026-09-26_143807

Aktueller Milestone: **M2 — Workspace + plugin-core Grundgerüst**
Status: BLOCKED

## Blocker

`cargo check --workspace` schlägt fehl weil `crates/plugin-core/src/lib.rs`
drei Module deklariert die noch nicht als Dateien existieren.

## Tasks

- [ ] **Task M2.1:** `crates/plugin-core/src/fehler.rs` erstellen
  - `PluginFehler`-Enum via `thiserror`
  - Varianten: `Initialisierung(String)`, `Herunterfahren(String)`, `Timeout`, `RegistrierungFehlgeschlagen(String)`
  - Vollständige `///`-Dokumentation
  - `pub type Ergebnis<T> = Result<T, PluginFehler>` re-export

- [ ] **Task M2.2:** `crates/plugin-core/src/typen.rs` erstellen
  - `RolloutKanal`-Enum: `Stable`, `Beta`, `Canary`, `Dev`
  - `Autoritaet`-Enum: `LokalLesend`, `LokalSchreibend`, `SessionErforderlich`, `ExternBestaetigt`
  - `PluginGesundheit`-Enum: `Gesund`, `Degradiert(String)`, `Fehlerhaft(String)`
  - `PluginId`-Struct: `name: &'static str`, `version: &'static str`, `rollout: RolloutKanal`
  - `PluginKontext`-Struct: Zugang zu AppState-Parametern (ohne zyklische Abhängigkeit)
  - `NimPlugin`-Trait (`async_trait`): `id()`, `beschreibung()`, `autoritaet()`, `initialisieren()`, `herunterfahren()`, `gesundheit()`
  - Alle Typen: `Send + Sync`, vollständige Dokumentation

- [ ] **Task M2.3:** `crates/plugin-core/src/registry.rs` erstellen
  - `RegistrySnapshot`-Struct: `proxy_plugins`, `web_plugins`, `cli_plugins`, `alle`, `digest: String`
  - `PluginRegistry`-Struct: `arc_swap::ArcSwap<Arc<RegistrySnapshot>>` + `tokio::sync::Mutex<()>` für Lade-Sperre
  - `impl PluginRegistry`: `plugin_laden()`, `plugin_entladen()`, `snapshot_ersetzen()`, `snapshot()`
  - Catch-unwind-Wrapper für Plugin-Aufrufe

- [ ] **Task M2.4:** `cargo check --workspace` exit 0 verifizieren

- [ ] **Task M2.5:** `cargo test --workspace` exit 0 verifizieren
  - Unit-Test in plugin-core: Registry mit zwei Mock-Plugins, eines entladen, eines bleibt aktiv

## Nicht in diesem Milestone
- M3 (DB/Embedding-Entscheidungen) — TODO, erst nach M2
- M4 (skill-router) — TODO, erst nach M3
- M5 (mcp-gateway, wax-speicher etc.) — TODO, erst nach M3
- M6 (Plugin-Crates) — TODO, erst nach M2
- M7 (Systemintegration) — TODO, erst nach M4+M5
- M8 (QA + Vendor-Entfernung) — TODO, erst nach M7

## Definition of Done für M2

- `cargo check --workspace` exit 0 — keine Compile-Fehler
- `cargo test --workspace` exit 0 — alle Tests grün (inkl. neuer plugin-core Unit-Tests)
- `cargo clippy --workspace -- -D warnings` exit 0 — keine Warnungen
- Mindestens 1 Unit-Test in plugin-core der Registry-Laden/Entladen testet
- HTTP-Request-Nachweis: NICHT erforderlich für M2 (reine Bibliothek, kein HTTP)
  → Runtime-HTTP-Nachweis wird in M7 (Systemintegration) erbracht
