# MILESTONES — Stand: 2026-09-26_143807

Letzter Check: CHECK_2026-09-26_143807.md

| Milestone | Name | Status | Abhängigkeit | Nachweis |
|---|---|---|---|---|
| M1 | nim-proxy Core | UNVERIFIED | — | `cargo test --package nim-proxy`: 8 Tests grün; kein Runtime-HTTP-Test |
| M2 | Workspace + plugin-core Grundgerüst | BLOCKED | M1 | 3 Module-Dateien fehlen in plugin-core |
| M3 | Infrastruktur-Entscheidungen (DB, Embedding, Fehler) | TODO | M2 | — |
| M4 | skill-router Crate | TODO | M3 | — |
| M5 | mcp-gateway / nimproxy-plugin / wax-speicher / prompt-enhancer | TODO | M3 | — |
| M6 | Plugin-Crates (kontextkompressor, rollout, workflow-router, …) | TODO | M2 | — |
| M7 | Systemintegration (alle Crates in AppState) | TODO | M4, M5 | — |
| M8 | QA + Vendor-Entfernung | TODO | M7 | — |

## Nächster ausführbarer Milestone

**M2 — Workspace + plugin-core Grundgerüst**

## Blocker (M2)

`crates/plugin-core/src/lib.rs` deklariert drei Module die nicht existieren:
- `pub mod fehler;` → `crates/plugin-core/src/fehler.rs` fehlt
- `pub mod registry;` → `crates/plugin-core/src/registry.rs` fehlt
- `pub mod typen;` → `crates/plugin-core/src/typen.rs` fehlt

Folge: `cargo check --workspace` schlägt fehl. Alle workspace-weiten Checks blockiert.

## Hinweis zu M1

M1 (nim-proxy Core) ist als UNVERIFIED markiert, weil in diesem Check kein
laufender HTTP-Server geprüft wurde. `cargo test --package nim-proxy` (8 Tests) ist grün —
das ist ein notwendiger aber kein hinreichender Nachweis für DONE.
Wenn die Integration (M7) e2e-getestet wird, kann M1 auf DONE hochgestuft werden.
