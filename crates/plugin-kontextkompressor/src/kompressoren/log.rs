//! Log-Kompressor: behält kritische Zeilen, entfernt triviale Redundanz.
//!
//! Seit der Integration von `plugin-signale` (Port von
//! `vendor/headroom/crates/headroom-core/src/signals/keyword_detector.rs`)
//! wird die Zeilenbewertung durch den Aho-Corasick-basierten
//! `SchluesselbegriffDetektor` vorgenommen statt primitiver `contains`-Checks.
//!
//! Korrekturen vs. Python-Original (übernommen aus headroom):
//! - `timeout`, `abort`, `denied`, `rejected` gelten jetzt als Fehler.
//! - `token` löst kein Security-Signal mehr aus (False-Positive-Korrektur).
//!
//! Invariante I6: Keine Zeilenumordnung — kritische Zeilen immer erhalten.

use crate::content_router::Schwellwerte;
use plugin_signale::{
    BedeutungsKategorie, BedeutungsSignal, SchluesselbegriffDetektor, ZeilenBedeutungsDetektor,
    ZeilenKontext,
};

// Einmaliger Detektor je Prozess — `OnceLock` so dass kein Mutex im Hot Path.
fn detektor() -> &'static SchluesselbegriffDetektor {
    static INST: std::sync::OnceLock<SchluesselbegriffDetektor> = std::sync::OnceLock::new();
    INST.get_or_init(SchluesselbegriffDetektor::neu)
}

/// Wichtigkeitsstufen für Log-Zeilen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wichtigkeit {
    /// Immer behalten: FATAL, ERROR, Stack-Traces, Sicherheits-Events.
    Kritisch,
    /// Bedingt behalten: WARN, wichtige Status-Meldungen.
    Mittel,
    /// Entfernen: DEBUG, INFO, triviale Heartbeats.
    Trivial,
}

/// Bewertet die Wichtigkeit einer Log-Zeile via `plugin-signale`.
///
/// Mapping von `BedeutungsKategorie` → `Wichtigkeit`:
/// - `Fehler` / `Sicherheit` → `Kritisch`
/// - `Warnung` / `Wichtig` → `Mittel`
/// - kein Signal → `Trivial` (sofern kein Stack-Trace-Präfix)
pub fn zeilen_wichtigkeit(zeile: &str) -> Wichtigkeit {
    // Stack-Trace-Präfixe als syntaktische Kritisch-Markers — unabhängig
    // vom Keyword-Detektor (diese enthalten oft keine Keywords).
    if zeile.starts_with("at ") || zeile.starts_with("Caused by:") || zeile.starts_with("\tat ") {
        return Wichtigkeit::Kritisch;
    }

    let signal: BedeutungsSignal = detektor().bewerten(zeile, ZeilenKontext::Log);
    match signal.kategorie {
        Some(BedeutungsKategorie::Fehler) | Some(BedeutungsKategorie::Sicherheit) => {
            Wichtigkeit::Kritisch
        }
        Some(BedeutungsKategorie::Warnung) | Some(BedeutungsKategorie::Wichtig) => {
            Wichtigkeit::Mittel
        }
        Some(BedeutungsKategorie::Markdown) | None => Wichtigkeit::Trivial,
    }
}

/// Komprimiert einen Log-Text: behält kritische und mittlere Zeilen.
///
/// Gibt `None` zurück wenn kein Kompressionsgewinn erzielt wird oder
/// der Text unter dem Schwellwert liegt.
pub fn komprimieren(text: &str, schwellwerte: &Schwellwerte) -> Option<String> {
    use crate::content_router::Inhaltstyp;
    if !schwellwerte.lohnt_sich(Inhaltstyp::Log, text.len()) {
        return None;
    }

    let zeilen: Vec<&str> = text.lines().collect();
    let mut behalten: Vec<&str> = Vec::new();
    let mut triviale_in_folge: usize = 0;

    for zeile in &zeilen {
        match zeilen_wichtigkeit(zeile) {
            Wichtigkeit::Kritisch => {
                behalten.push(zeile);
                triviale_in_folge = 0;
            }
            Wichtigkeit::Mittel => {
                behalten.push(zeile);
                triviale_in_folge = 0;
            }
            Wichtigkeit::Trivial => {
                triviale_in_folge += 1;
                // Maximal 3 triviale Zeilen am Stück behalten (Kontext-Fenster).
                if triviale_in_folge <= 3 {
                    behalten.push(zeile);
                }
            }
        }
    }

    let result = behalten.join("\n");
    // Invariante I5: nur zurückgeben wenn tatsächlich kürzer.
    if result.len() < text.len() {
        Some(result)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fatal_zeile_immer_kritisch() {
        assert_eq!(
            zeilen_wichtigkeit("FATAL: out of memory"),
            Wichtigkeit::Kritisch
        );
        assert_eq!(
            zeilen_wichtigkeit("ERROR connection refused"),
            Wichtigkeit::Kritisch
        );
        assert_eq!(
            zeilen_wichtigkeit("at com.example.Main.run(Main.java:42)"),
            Wichtigkeit::Kritisch
        );
    }

    #[test]
    fn timeout_jetzt_auch_kritisch() {
        // headroom-Korrektur: Python's ERROR_PATTERN fehlte "timeout".
        assert_eq!(
            zeilen_wichtigkeit("timeout waiting for upstream"),
            Wichtigkeit::Kritisch
        );
    }

    #[test]
    fn rejected_jetzt_kritisch() {
        // headroom-Korrektur: Paritätslücke gegenüber Python.
        assert_eq!(
            zeilen_wichtigkeit("auth request rejected"),
            Wichtigkeit::Kritisch
        );
    }

    #[test]
    fn warn_ist_mittel() {
        assert_eq!(
            zeilen_wichtigkeit("WARN: disk nearly full"),
            Wichtigkeit::Mittel
        );
    }

    #[test]
    fn debug_ist_trivial() {
        assert_eq!(
            zeilen_wichtigkeit("DEBUG: processing request"),
            Wichtigkeit::Trivial
        );
        assert_eq!(
            zeilen_wichtigkeit("2024-01-01 INFO: heartbeat"),
            Wichtigkeit::Trivial
        );
    }

    #[test]
    fn caused_by_ist_kritisch() {
        assert_eq!(
            zeilen_wichtigkeit("Caused by: java.lang.NullPointerException"),
            Wichtigkeit::Kritisch
        );
    }

    #[test]
    fn sicherheit_ist_kritisch() {
        assert_eq!(
            zeilen_wichtigkeit("auth token validation failed"),
            Wichtigkeit::Kritisch
        );
    }

    #[test]
    fn token_allein_kein_sicherheitssignal() {
        // headroom-Korrektur: `token` aus Security-Set entfernt.
        // "tokens" allein (ohne error/warn/auth) → trivial.
        assert_eq!(
            zeilen_wichtigkeit("input_tokens=512 output_tokens=256"),
            Wichtigkeit::Trivial
        );
    }

    #[test]
    fn kritische_zeile_immer_im_output() {
        let log = "DEBUG line\nDEBUG line\nDEBUG line\nDEBUG line\nDEBUG line\n\
                   FATAL: crash\nDEBUG line\nDEBUG line";
        // Über Schwellwert bringen.
        let langer_log = log.repeat(10);
        let result = komprimieren(&langer_log, &Schwellwerte::default());
        if let Some(r) = result {
            assert!(
                r.contains("FATAL: crash"),
                "FATAL muss immer behalten werden"
            );
        }
    }
}
