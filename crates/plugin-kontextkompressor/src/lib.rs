//! # plugin-kontextkompressor
//!
//! Komprimiert den Kontext von LLM-Anfragen bevor sie den Upstream erreichen.
//! Inspiriert von Konzepten aus `vendor/headroom/` — kein Code übernommen.
//!
//! ## Kern-Invarianten
//!
//! - **I1 Byte-faithful:** Unveränderte Blöcke werden byte-gleich weitergeleitet.
//! - **I2 Cache-Hot-Zone unberührt:** `system`, `tools[]`, historische Turns niemals modifizieren.
//! - **I3 Append-only:** Einmal gesendete Messages bleiben eingefroren.
//! - **I4 Determinismus:** Gleiche Eingabe → gleiche Ausgabe.
//! - **I5 Token-aware:** Kompression nur wenn `tokens(output) < tokens(input)`.
//! - **I6 Positions-erhaltend:** Keine Umsortierung von Content-Blöcken.
//! - **I7 Tool-Definitionen normalisiert, nicht komprimiert.**

pub mod ccr;
pub mod content_router;
pub mod kompressoren;
pub mod live_zone;
pub mod plugin;
pub mod tool_normalisierung;

pub use plugin::KontextkompressorPlugin;
