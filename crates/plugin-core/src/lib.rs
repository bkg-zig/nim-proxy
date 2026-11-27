//! # plugin-core
//!
//! Definiert die verbindliche Plugin-Schnittstelle für das nim-proxy
//! Hot-Plug-Plugin-System.
//!
//! Jedes Plugin implementiert mindestens [`NimPlugin`]. Optionale Erweiterungen
//! sind [`WebPlugin`] (Axum-Router-Fragment), [`CliPlugin`] (clap-Subcommand)
//! und [`ProxyPlugin`] (Middleware-Kette vor/nach dem Upstream-Call).
//!
//! Die [`PluginRegistry`] verwaltet alle aktiven Plugins thread-safe:
//! Lesezugriffe sind lock-free via `arc_swap::ArcSwap`, Lade- und
//! Entlade-Operationen werden über einen `tokio::sync::Mutex` serialisiert.

pub mod fehler;
pub mod registry;
pub mod typen;

pub use fehler::PluginFehler;
pub use registry::PluginRegistry;
pub use typen::{Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal};
