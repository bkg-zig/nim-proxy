# START — nim-proxy Recode & Plugin-System

> Letzter Check: CHECK_2026-09-26_143807.md
> Stand: 2026-09-26

## Projekt

**Name:** nim-proxy + Recode & Plugin-System
**Zweck:** Rate-limit-aware OpenAI-kompatibler Proxy für NVIDIA NIM (Multi-Key, RPM-Pacing, Dashboard)
**Erweiterung:** Native Rust-Reimplementierung von 7 Vendor-Projekten als Hot-Plug-Plugin-System

## Scope

- nim-proxy Core (src/) — Proxy, Auth, Config, Dashboard, Metriken — bereits implementiert
- Recode: 7 Vendor-Projekte → 17 native Rust-Crates (kein Vendor-Code, nur Konzepte)
- Plugin-System: Hot-Plug-fähig, fail-isolated, Axum-Router + clap-CLI erweiterbar

## Aktueller Milestone

**M2 — Workspace + plugin-core Grundgerüst**

## Milestone-Status

BLOCKED

## Aktueller Blocker

`crates/plugin-core/src/lib.rs` deklariert 3 Module die nicht als Dateien existieren:
`fehler.rs`, `registry.rs`, `typen.rs`

→ `cargo check --workspace` schlägt fehl
→ Alle workspace-weiten Builds und Tests sind blockiert

## Aktuelle Tasks

→ siehe NEXT_TASKS.md (Tasks M2.1 – M2.5)

## Out-of-Scope

- Vendor-Code kopieren oder direkt einbinden (VERBOTEN)
- nim-proxy Core-Logik (src/proxy.rs, src/pool.rs, etc.) verändern (nur Erweiterungen)
- Externe Dienste/APIs ohne Operator-Konfiguration aufrufen
- Breaking Changes an bestehenden API-Verträgen ohne explizite Entscheidung

## Definition of Done (M2)

- `cargo check --workspace` exit 0
- `cargo test --workspace` exit 0 (inkl. plugin-core Registry-Tests)
- `cargo clippy --workspace -- -D warnings` exit 0
- Mindestens 1 Unit-Test in plugin-core

## Verweise

- Milestones:    docs/check/MILESTONES.md
- Next Tasks:    docs/check/NEXT_TASKS.md
- Tasks:         docs/TASKS.md
- Letzter Check: docs/check/CHECK_2026-09-26_143807.md
- Masterplan:    docs/recode/PLAN.md
- Fortschritt:   UPDATE.md
