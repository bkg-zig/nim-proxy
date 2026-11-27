//! Inhaltstyp-Erkennung — delegiert an `plugin-inhaltsdetektor`.
//!
//! Dieser Modul war ursprünglich eine primitive Byte-Heuristik.
//! Seit der Integration von `plugin-inhaltsdetektor` (Port von
//! `vendor/headroom/crates/headroom-core/src/transforms/content_detector.rs`)
//! wird die vollständige regex-basierte Erkennung verwendet:
//! JSON-Array, GitDiff, HTML, Suchergebnisse, BuildAusgabe, Quellcode,
//! Prosatext — mit kalibrierten Konfidenz-Formeln aus dem Headroom-Projekt.
//!
//! Die `Inhaltstyp`-Enum behält 4 Varianten für die bestehenden
//! Kompressoren-Dispatcher. Feinere Typen (GitDiff, HTML, Suchergebnisse)
//! werden auf die nächste semantisch passende Variante abgebildet.

// Re-Export der vollständigen Erkennung für Code der mehr Detail braucht.
pub use plugin_inhaltsdetektor::{
    inhaltstyp_erkennen as vollstaendig_erkennen, ist_json_array_von_objekten,
    Inhaltstyp as DetailInhaltstyp,
};

/// Vereinfachter Inhaltstyp für den Kompressoren-Dispatcher.
///
/// Wird von `plugin.rs` und `kompressoren/` verwendet.
/// Detailreiche Unterscheidung (GitDiff vs. Log, HTML vs. Prosa) über
/// [`plugin_inhaltsdetektor::inhaltstyp_erkennen`] direkt abrufen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inhaltstyp {
    /// JSON-Array — SmartCrusher zuständig.
    Json,
    /// Quellcode (Python/JS/TS/Go/Rust/Java).
    Quellcode,
    /// Log/Build-Ausgabe, GitDiff, Suchergebnisse — LogCompressor.
    Log,
    /// Fließtext, HTML — Prosa-Kompressor oder kein Op.
    Prosa,
}

/// Erkennt den vereinfachten Inhaltstyp via `plugin-inhaltsdetektor`.
///
/// Mapping von `DetailInhaltstyp` → `Inhaltstyp`:
/// - `JsonArray` → `Json`
/// - `Quellcode` → `Quellcode`
/// - `GitDiff` / `BuildAusgabe` / `Suchergebnisse` → `Log`
/// - `Html` / `Prosatext` → `Prosa`
pub fn erkennen(text: &str) -> Inhaltstyp {
    match vollstaendig_erkennen(text).inhaltstyp {
        DetailInhaltstyp::JsonArray => Inhaltstyp::Json,
        DetailInhaltstyp::Quellcode => Inhaltstyp::Quellcode,
        DetailInhaltstyp::GitDiff
        | DetailInhaltstyp::BuildAusgabe
        | DetailInhaltstyp::Suchergebnisse => Inhaltstyp::Log,
        DetailInhaltstyp::Html | DetailInhaltstyp::Prosatext => Inhaltstyp::Prosa,
    }
}

/// Schwellwerte in Bytes: unter diesen Werten wird kein Kompressionsversuch unternommen.
#[derive(Debug, Clone)]
pub struct Schwellwerte {
    pub json_bytes: usize,
    pub code_bytes: usize,
    pub log_bytes: usize,
    pub text_bytes: usize,
}

impl Default for Schwellwerte {
    fn default() -> Self {
        Self {
            json_bytes: 1024,
            code_bytes: 2048,
            log_bytes: 500,
            text_bytes: 5120,
        }
    }
}

impl Schwellwerte {
    /// Gibt zurück ob ein Block dieser Länge überhaupt komprimiert werden soll.
    pub fn lohnt_sich(&self, typ: Inhaltstyp, laenge: usize) -> bool {
        let schwelle = match typ {
            Inhaltstyp::Json => self.json_bytes,
            Inhaltstyp::Quellcode => self.code_bytes,
            Inhaltstyp::Log => self.log_bytes,
            Inhaltstyp::Prosa => self.text_bytes,
        };
        laenge >= schwelle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_array_erkannt() {
        assert_eq!(erkennen(r#"[{"key": "value"}]"#), Inhaltstyp::Json);
        assert_eq!(erkennen(r#"[1, 2, 3]"#), Inhaltstyp::Json);
    }

    #[test]
    fn log_erkannt() {
        assert_eq!(
            erkennen("2024-01-15 ERROR: something failed"),
            Inhaltstyp::Log
        );
        assert_eq!(erkennen(" ERROR connection refused"), Inhaltstyp::Log);
    }

    #[test]
    fn git_diff_auf_log_gemappt() {
        let diff = "diff --git a/foo.py b/foo.py\n--- a/foo.py\n+++ b/foo.py\n\
                    @@ -1,3 +1,4 @@\n def hello():\n-    print('hi')\n+    print('hello')\n";
        assert_eq!(erkennen(diff), Inhaltstyp::Log);
    }

    #[test]
    fn quellcode_erkannt() {
        let code = "import os\nfrom typing import Any\ndef process(data):\n    return data\n\
                    class Service:\n    def __init__(self): pass\nif __name__ == '__main__': process({})";
        assert_eq!(erkennen(code), Inhaltstyp::Quellcode);
    }

    #[test]
    fn prosa_fallback() {
        assert_eq!(erkennen("Dies ist ein normaler Text."), Inhaltstyp::Prosa);
    }

    #[test]
    fn html_auf_prosa_gemappt() {
        let html = "<!DOCTYPE html>\n<html>\n<head><title>X</title></head>\n<body><div>hi</div></body>\n</html>";
        assert_eq!(erkennen(html), Inhaltstyp::Prosa);
    }

    #[test]
    fn schwellwert_json() {
        let s = Schwellwerte::default();
        assert!(!s.lohnt_sich(Inhaltstyp::Json, 500));
        assert!(s.lohnt_sich(Inhaltstyp::Json, 1024));
    }

    #[test]
    fn vollstaendige_erkennung_verfuegbar() {
        // Detailreiche Erkennung direkt nutzbar.
        let r = vollstaendig_erkennen(r#"[{"id": 1}]"#);
        assert_eq!(r.inhaltstyp, DetailInhaltstyp::JsonArray);
        assert_eq!(r.konfidenz, 1.0);
    }
}
