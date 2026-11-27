//! Keyword-basierter Zeilenimportanz-Detektor.
//!
//! Portiert von `vendor/headroom/crates/headroom-core/src/signals/keyword_detector.rs`.
//!
//! Verwendet einen einzelnen aho-corasick-Automaten pro Kategorie-Gruppe —
//! `O(n + m)` statt `O(n × len(patterns))` separate Regex-Suchen.
//!
//! ## Bug-Fixes gegenüber headroom Python (3e1)
//!
//! 1. `abort`, `timeout`, `denied`, `rejected` wurden im Python-Code als
//!    Error-Keywords gelistet, aber vom Regex nicht erfasst. Hier korrekt.
//! 2. `token` wurde als Security-Keyword geführt, was in LLM-Kontexten
//!    jede zweite Zeile als Security-Signal markierte. Hier entfernt.

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};

// ─── Öffentliche Typen ─────────────────────────────────────────────────────────

/// Kategorie eines erkannten Keyword-Signals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImportanceKategorie {
    Error,
    Warning,
    Security,
    Importance,
    Markdown,
}

/// Kontext der Zeile — beeinflusst welche Kategorien aktiv sind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportanceKontext {
    /// Git-Diff-Ausgabe.
    Diff,
    /// Log- oder Build-Ausgabe.
    Log,
    /// Freier Text.
    Text,
    /// Grep/Suchergebnis.
    Search,
}

/// Ergebnis einer Zeilen-Wichtigkeitsprüfung.
#[derive(Debug, Clone)]
pub struct ImportanceSignal {
    /// `Some(kategorie)` wenn ein Keyword gefunden wurde.
    pub kategorie: Option<ImportanceKategorie>,
    /// Priorität im Bereich 0.0–1.0. Compressors sortieren damit.
    pub prioritaet: f32,
    /// Konfidenz im Bereich 0.0–1.0.
    pub konfidenz: f32,
}

impl ImportanceSignal {
    /// Signal mit Treffer.
    pub fn treffer(kategorie: ImportanceKategorie, prioritaet: f32, konfidenz: f32) -> Self {
        Self {
            kategorie: Some(kategorie),
            prioritaet,
            konfidenz,
        }
    }

    /// Neutrales Signal — kein Treffer.
    pub fn neutral() -> Self {
        Self {
            kategorie: None,
            prioritaet: 0.0,
            konfidenz: 0.0,
        }
    }

    /// `true` wenn ein Keyword gefunden wurde.
    pub fn ist_treffer(&self) -> bool {
        self.kategorie.is_some()
    }
}

// ─── Keyword-Registrierung ─────────────────────────────────────────────────────

/// Statische Keyword-Sets für alle Kategorien.
pub struct KeywordRegistry {
    pub error: Vec<&'static str>,
    pub warning: Vec<&'static str>,
    pub importance: Vec<&'static str>,
    pub security: Vec<&'static str>,
    /// Zeilenpräfixe die in `Text`-Kontext als Markdown-Struktur gelten.
    pub markdown_praefix: Vec<&'static str>,
    /// Substring-Indikatoren für schnelle Triage (ohne Wort-Grenze).
    pub error_indikatoren: Vec<&'static str>,
}

impl KeywordRegistry {
    /// Das Standard-Headroom-Keyword-Set — inkl. Bug-Fixes aus 3e1.
    pub fn standard() -> Self {
        Self {
            error: vec![
                "error",
                "exception",
                "fail",
                "failed",
                "failure",
                "fatal",
                "critical",
                "crash",
                "panic",
                "abort",
                "timeout",
                "denied",
                "rejected",
            ],
            warning: vec!["warn", "warning"],
            importance: vec![
                "important",
                "note",
                "todo",
                "fixme",
                "hack",
                "xxx",
                "bug",
                "fix",
            ],
            // "token" ist entfernt — false-positives in LLM-Kontexten (Bug-Fix 3e1)
            security: vec!["security", "auth", "password", "secret"],
            markdown_praefix: vec!["# ", "## ", "### ", "#### ", "**", "> "],
            error_indikatoren: vec![
                "error",
                "fail",
                "exception",
                "traceback",
                "fatal",
                "panic",
                "crash",
            ],
        }
    }
}

// ─── Automaten-Baustein ────────────────────────────────────────────────────────

/// Ein Aho-Corasick-Automat mit paralleler Kategorie-Lookup-Tabelle.
struct KategorieAutomat {
    automat: AhoCorasick,
    kategorien: Vec<ImportanceKategorie>,
}

impl KategorieAutomat {
    fn bauen(eintraege: &[(ImportanceKategorie, &[&'static str])]) -> Self {
        let mut patterns: Vec<&str> = Vec::new();
        let mut kategorien: Vec<ImportanceKategorie> = Vec::new();
        for (kat, woerter) in eintraege {
            for w in *woerter {
                patterns.push(w);
                kategorien.push(*kat);
            }
        }
        let automat = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostLongest)
            .build(&patterns)
            .expect("Keyword-Automat muss mit statischen Patterns bauen");
        Self {
            automat,
            kategorien,
        }
    }

    /// Erste Kategorie deren Keyword als *ganzes Wort* in `zeile` auftaucht.
    fn erster_wort_treffer(&self, zeile: &str) -> Option<ImportanceKategorie> {
        let bytes = zeile.as_bytes();
        for m in self.automat.find_iter(zeile) {
            if ist_wortgrenze(bytes, m.start(), m.end()) {
                return Some(self.kategorien[m.pattern().as_usize()]);
            }
        }
        None
    }
}

// ─── KeywordDetector ──────────────────────────────────────────────────────────

// Konfidenz- und Prioritätskonstanten (identisch mit headroom Rust).
const KEYWORD_KONFIDENZ: f32 = 0.7;
const ERROR_PRIORITAET: f32 = 0.95;
const WARNING_PRIORITAET: f32 = 0.75;
const SECURITY_PRIORITAET: f32 = 0.85;
const IMPORTANCE_PRIORITAET: f32 = 0.60;
const MARKDOWN_PRIORITAET: f32 = 0.45;

/// Pattern-basierter Zeilenimportanz-Detektor.
///
/// Erstellt mit [`KeywordDetector::neu`] für das Standard-Keyword-Set,
/// oder [`KeywordDetector::mit_registry`] für ein angepasstes Set.
pub struct KeywordDetector {
    registry: KeywordRegistry,
    /// Error + Importance — aktiv in allen Kontexten.
    universal: KategorieAutomat,
    /// Warning — nur in Search/Log/Text, nicht in Diff.
    warning: KategorieAutomat,
    /// Security — nur in Diff.
    security: KategorieAutomat,
    /// Substring-Indikatoren ohne Wortgrenze (Triage-Pfad).
    indikatoren: AhoCorasick,
}

impl KeywordDetector {
    /// Erstellt den Detektor mit dem Standard-Headroom-Keyword-Set.
    pub fn neu() -> Self {
        Self::mit_registry(KeywordRegistry::standard())
    }

    /// Erstellt den Detektor mit einem benutzerdefinierten Registry.
    pub fn mit_registry(registry: KeywordRegistry) -> Self {
        let universal = KategorieAutomat::bauen(&[
            (ImportanceKategorie::Error, &registry.error),
            (ImportanceKategorie::Importance, &registry.importance),
        ]);
        let warning = KategorieAutomat::bauen(&[(ImportanceKategorie::Warning, &registry.warning)]);
        let security =
            KategorieAutomat::bauen(&[(ImportanceKategorie::Security, &registry.security)]);
        let indikatoren = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostLongest)
            .build(&registry.error_indikatoren)
            .expect("Indikator-Automat muss bauen");
        Self {
            registry,
            universal,
            warning,
            security,
            indikatoren,
        }
    }

    /// Schnelle Substring-Prüfung: "enthält diese Zeile irgendetwas Fehler-artiges?"
    ///
    /// Kein Wortgrenzen-Check (absichtlich lax — Legacy-Semantik aus headroom Python).
    pub fn enthaelt_fehler_indikator(&self, text: &str) -> bool {
        self.indikatoren.is_match(text)
    }

    /// Bewertet eine Zeile im gegebenen Kontext.
    pub fn bewerten(&self, zeile: &str, kontext: ImportanceKontext) -> ImportanceSignal {
        match self.treffer_im_kontext(zeile, kontext) {
            Some((kat, prio)) => ImportanceSignal::treffer(kat, prio, KEYWORD_KONFIDENZ),
            None => ImportanceSignal::neutral(),
        }
    }

    fn treffer_im_kontext(
        &self,
        zeile: &str,
        kontext: ImportanceKontext,
    ) -> Option<(ImportanceKategorie, f32)> {
        // Universelle Kategorie (Error + Importance) — immer aktiv.
        if let Some(kat) = self.universal.erster_wort_treffer(zeile) {
            return Some((kat, prioritaet_fuer(kat)));
        }
        match kontext {
            ImportanceKontext::Diff => {
                if let Some(kat) = self.security.erster_wort_treffer(zeile) {
                    return Some((kat, prioritaet_fuer(kat)));
                }
            }
            ImportanceKontext::Log | ImportanceKontext::Search | ImportanceKontext::Text => {
                if let Some(kat) = self.warning.erster_wort_treffer(zeile) {
                    return Some((kat, prioritaet_fuer(kat)));
                }
            }
        }
        // Markdown-Präfixe: nur in Text-Kontext.
        if kontext == ImportanceKontext::Text {
            if self
                .registry
                .markdown_praefix
                .iter()
                .any(|p| zeile.starts_with(p))
            {
                return Some((ImportanceKategorie::Markdown, MARKDOWN_PRIORITAET));
            }
        }
        None
    }
}

impl Default for KeywordDetector {
    fn default() -> Self {
        Self::neu()
    }
}

// ─── Wort-Grenze ──────────────────────────────────────────────────────────────

/// `true` wenn `[start..end)` in `bytes` durch Nicht-Wort-Zeichen
/// (oder String-Grenze) begrenzt ist. ASCII-Wort-Zeichen: `[A-Za-z0-9_]`.
fn ist_wortgrenze(bytes: &[u8], start: usize, end: usize) -> bool {
    let links_ok = start == 0 || !ist_wort_byte(bytes[start - 1]);
    let rechts_ok = end == bytes.len() || !ist_wort_byte(bytes[end]);
    links_ok && rechts_ok
}

#[inline]
fn ist_wort_byte(b: u8) -> bool {
    matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_')
}

const fn prioritaet_fuer(kat: ImportanceKategorie) -> f32 {
    match kat {
        ImportanceKategorie::Error => ERROR_PRIORITAET,
        ImportanceKategorie::Warning => WARNING_PRIORITAET,
        ImportanceKategorie::Security => SECURITY_PRIORITAET,
        ImportanceKategorie::Importance => IMPORTANCE_PRIORITAET,
        ImportanceKategorie::Markdown => MARKDOWN_PRIORITAET,
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn det() -> KeywordDetector {
        KeywordDetector::neu()
    }

    #[test]
    fn uppercase_error_in_search() {
        let s = det().bewerten("ERROR: connection refused", ImportanceKontext::Search);
        assert_eq!(s.kategorie, Some(ImportanceKategorie::Error));
        assert!(s.prioritaet > 0.9);
    }

    #[test]
    fn timeout_ist_error_bug_fix_3e1() {
        let s = det().bewerten(
            "FATAL: timeout connecting upstream",
            ImportanceKontext::Diff,
        );
        assert_eq!(s.kategorie, Some(ImportanceKategorie::Error));
    }

    #[test]
    fn rejected_ist_error_bug_fix_3e1() {
        let s = det().bewerten("auth request rejected", ImportanceKontext::Diff);
        assert_eq!(s.kategorie, Some(ImportanceKategorie::Error));
    }

    #[test]
    fn token_kein_security_bug_fix_3e1() {
        let s = det().bewerten(
            "input_tokens=512 output_tokens=256",
            ImportanceKontext::Diff,
        );
        assert!(!s.ist_treffer());
    }

    #[test]
    fn auth_ist_security_in_diff() {
        let s = det().bewerten("missing auth header", ImportanceKontext::Diff);
        assert_eq!(s.kategorie, Some(ImportanceKategorie::Security));
    }

    #[test]
    fn warning_in_search_aber_nicht_in_diff() {
        let in_search = det().bewerten("warning: deprecated API", ImportanceKontext::Search);
        assert_eq!(in_search.kategorie, Some(ImportanceKategorie::Warning));

        let in_diff = det().bewerten(
            "warning: deprecated API allein ohne Fehler",
            ImportanceKontext::Diff,
        );
        assert_ne!(in_diff.kategorie, Some(ImportanceKategorie::Warning));
    }

    #[test]
    fn markdown_praefixe_nur_in_text() {
        let in_text = det().bewerten("# Abschnitt", ImportanceKontext::Text);
        assert_eq!(in_text.kategorie, Some(ImportanceKategorie::Markdown));

        let in_diff = det().bewerten("# Abschnitt", ImportanceKontext::Diff);
        assert!(!in_diff.ist_treffer());
    }

    #[test]
    fn wortgrenze_schliesst_teilstrings_aus() {
        let s = det().bewerten("der panicker erschien spaet", ImportanceKontext::Search);
        assert!(!s.ist_treffer());
    }

    #[test]
    fn neutral_hat_nullkonfidenz() {
        let s = det().bewerten("der schnelle braune Fuchs", ImportanceKontext::Text);
        assert!(!s.ist_treffer());
        assert_eq!(s.konfidenz, 0.0);
    }

    #[test]
    fn fehler_indikator_ist_lax_substring() {
        // Der Detector arbeitet mit englischen Keywords (headroom-Parity).
        // "fail" matcht in "the request failed" (Substring ohne Wortgrenze).
        let d = det();
        assert!(d.enthaelt_fehler_indikator("the request failed with an error"));
        assert!(d.enthaelt_fehler_indikator("traceback follows"));
        assert!(!d.enthaelt_fehler_indikator("everything is fine and working"));
    }
}
