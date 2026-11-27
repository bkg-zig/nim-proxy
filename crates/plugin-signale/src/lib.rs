//! # plugin-signale
//!
//! Zeilenbasierte Wichtigkeitserkennung für LLM-Compressoren.
//!
//! Portiert aus `vendor/headroom/crates/headroom-core/src/signals/`
//! (keyword_detector.rs, line_importance.rs, tiered.rs) —
//! kein Code kopiert, vollständige Neu-Implementierung nach demselben
//! Algorithmus und denselben Tests.
//!
//! ## Kernkonzepte
//!
//! - **`ZeilenBedeutungsDetektor`** — Trait für Zeilenklassifizierer.
//! - **`SchluesselbegriffDetektor`** — Aho-Corasick-basierter Tier-3-Detektor.
//! - **`BedeutungsSignal`** — Ausgabe mit Kategorie, Priorität, Konfidenz.
//! - **Wortgrenzenprüfung** — kein Substring-Match bei `panic` → `panicker`.
//!
//! ## Korrekturen vs. Python-Original (aus headroom-Kommentar)
//!
//! 1. Python's `ERROR_KEYWORDS` listete `{abort, timeout, denied, rejected}`,
//!    aber der Regex fehlte diese vier. **Hier korrigiert.**
//! 2. Python's `SECURITY_KEYWORDS` enthielt `token` → False-Positives auf
//!    LLM-Token-Metriken. **Hier entfernt.**

use std::sync::Arc;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── Grundtypen ────────────────────────────────────────────────────────────────

/// Kontext einer Zeile — bestimmt welche Muster feuern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZeilenKontext {
    /// Fließtext (Markdown-Struktur zählt).
    Text,
    /// grep/ripgrep-Ausgabe (Fehler/Warn-Keywords gewinnen).
    Suche,
    /// git diff (Fehler + Sicherheits-Keywords).
    Diff,
    /// Log-Ausgabe (Fehler/Warn-Keywords + Level-Präfixe).
    Log,
}

/// Warum eine Zeile ihre Priorität bekam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BedeutungsKategorie {
    Fehler,
    Warnung,
    Wichtig,
    Sicherheit,
    /// Markdown-Struktur (nur in `ZeilenKontext::Text`).
    Markdown,
}

/// Ausgabe eines einzelnen Detektors für eine einzelne Zeile.
///
/// `prioritaet` → Kompressoren sortieren danach.
/// `konfidenz` → Tiered-Kombinator entscheidet ob er aufhört zu fragen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BedeutungsSignal {
    /// Erkannte Kategorie, oder `None` wenn keine Übereinstimmung.
    pub kategorie: Option<BedeutungsKategorie>,
    /// 0.0 = zuerst fallen lassen, 1.0 = auf jeden Fall behalten.
    pub prioritaet: f32,
    /// 0.0 = keine Information, 1.0 = Detektor ist sicher.
    pub konfidenz: f32,
}

impl BedeutungsSignal {
    /// Keine Meinung zu dieser Zeile.
    pub const fn neutral() -> Self {
        Self {
            kategorie: None,
            prioritaet: 0.0,
            konfidenz: 0.0,
        }
    }

    /// Erkannte Übereinstimmung mit expliziter Kategorie.
    pub const fn erkannt(kategorie: BedeutungsKategorie, prioritaet: f32, konfidenz: f32) -> Self {
        Self {
            kategorie: Some(kategorie),
            prioritaet,
            konfidenz,
        }
    }

    /// Gibt `true` zurück wenn der Detektor etwas erkannt hat.
    pub fn ist_treffer(&self) -> bool {
        self.kategorie.is_some()
    }
}

// ── Trait ─────────────────────────────────────────────────────────────────────

/// Einzelzeilen-Wichtigkeitsklassifizierer.
///
/// Implementierungen müssen `Send + Sync` sein — Kompressoren teilen
/// Detektor-Instanzen über tokio-Worker-Threads.
pub trait ZeilenBedeutungsDetektor: Send + Sync {
    /// Bewertet eine einzelne Zeile im gegebenen Kontext.
    fn bewerten(&self, zeile: &str, kontext: ZeilenKontext) -> BedeutungsSignal;
}

// ── Schlüsselbegriff-Registry ─────────────────────────────────────────────────

/// Statische Schlüsselbegriff-Daten für jede Kategorie.
///
/// Superset von Python's pre-3e.1 `error_detection.py`
/// minus das entfernte `token`-Sicherheits-Keyword
/// plus die vier Fehler-Keywords die der Python-Regex fehlte.
#[derive(Debug, Clone)]
pub struct SchluesselbegriffRegistry {
    pub fehler: Vec<&'static str>,
    pub warnung: Vec<&'static str>,
    pub wichtig: Vec<&'static str>,
    pub sicherheit: Vec<&'static str>,
    /// Zeilenpräfixe die als Wichtigkeits-Signale zählen (z.B. `# `, `> `).
    /// Nur Präfix-Match, kein Ganzzeilenvergleich.
    pub markdown_praefixe: Vec<&'static str>,
    /// Substring-Indikatoren für schnellen Triage-Check (kein Wortgrenzen-Test).
    pub fehler_indikatoren: Vec<&'static str>,
}

impl SchluesselbegriffRegistry {
    /// Standard-Headroom-Keyword-Set.
    pub fn standard() -> Self {
        Self {
            fehler: vec![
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
            warnung: vec!["warn", "warning"],
            wichtig: vec![
                "important",
                "note",
                "todo",
                "fixme",
                "hack",
                "xxx",
                "bug",
                "fix",
            ],
            // `token` absichtlich nicht enthalten (False-Positive-Korrektur).
            sicherheit: vec!["security", "auth", "password", "secret"],
            markdown_praefixe: vec!["# ", "## ", "### ", "#### ", "**", "> "],
            fehler_indikatoren: vec![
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

// ── Kategorie-Automat ─────────────────────────────────────────────────────────

struct KategorieAutomat {
    automat: AhoCorasick,
    kategorien: Vec<BedeutungsKategorie>,
}

impl KategorieAutomat {
    fn erstellen(eintraege: &[(BedeutungsKategorie, &[&'static str])]) -> Self {
        let mut muster = Vec::new();
        let mut kategorien = Vec::new();
        for (kat, woerter) in eintraege {
            for w in *woerter {
                muster.push(*w);
                kategorien.push(*kat);
            }
        }
        let automat = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostLongest)
            .build(&muster)
            .expect("Schlüsselbegriff-Automat muss aus statischem Input bauen");
        Self {
            automat,
            kategorien,
        }
    }

    /// Höchstprioritäre Kategorie deren Keyword als ganzes Wort in `zeile` erscheint.
    fn erste_wort_treffer(&self, zeile: &str) -> Option<BedeutungsKategorie> {
        let bytes = zeile.as_bytes();
        for m in self.automat.find_iter(zeile) {
            if ist_wortgrenze(bytes, m.start(), m.end()) {
                return Some(self.kategorien[m.pattern().as_usize()]);
            }
        }
        None
    }
}

// ── SchluesselbegriffDetektor ─────────────────────────────────────────────────

/// Aho-Corasick-basierter [`ZeilenBedeutungsDetektor`].
///
/// - Einzelner DFA-Scan findet alle Keywords in O(n + m).
/// - Wortgrenzenprüfung als Post-Filter.
/// - `enthaelt_fehler_indikator()` für schnellen Substring-Triage.
pub struct SchluesselbegriffDetektor {
    registry: SchluesselbegriffRegistry,
    /// Feuert in allen Kontexten (Fehler/Wichtig).
    universal: KategorieAutomat,
    /// Warnung feuert in Suche/Log/Text, nicht in Diff.
    warnung: KategorieAutomat,
    /// Sicherheit feuert nur in Diff.
    sicherheit: KategorieAutomat,
    /// Substring-Indikatoren ohne Wortgrenze (für Triage).
    indikatoren: AhoCorasick,
}

impl SchluesselbegriffDetektor {
    pub fn neu() -> Self {
        Self::mit_registry(SchluesselbegriffRegistry::standard())
    }

    pub fn mit_registry(registry: SchluesselbegriffRegistry) -> Self {
        let universal = KategorieAutomat::erstellen(&[
            (BedeutungsKategorie::Fehler, &registry.fehler),
            (BedeutungsKategorie::Wichtig, &registry.wichtig),
        ]);
        let warnung =
            KategorieAutomat::erstellen(&[(BedeutungsKategorie::Warnung, &registry.warnung)]);
        let sicherheit =
            KategorieAutomat::erstellen(&[(BedeutungsKategorie::Sicherheit, &registry.sicherheit)]);
        let indikatoren = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostLongest)
            .build(&registry.fehler_indikatoren)
            .expect("Indikator-Automat muss bauen");
        Self {
            registry,
            universal,
            warnung,
            sicherheit,
            indikatoren,
        }
    }

    /// Schneller Substring-Check: enthält dieser Text fehlerartige Indikatoren?
    ///
    /// Kein Wortgrenzen-Test — bewahrt Python-Semantik für Triage.
    pub fn enthaelt_fehler_indikator(&self, text: &str) -> bool {
        self.indikatoren.is_match(text)
    }

    /// Zugriff auf die Registry (z.B. für Python-Bridge-Reflexion).
    pub fn registry(&self) -> &SchluesselbegriffRegistry {
        &self.registry
    }

    fn treffer_im_kontext(
        &self,
        zeile: &str,
        kontext: ZeilenKontext,
    ) -> Option<(BedeutungsKategorie, f32)> {
        if let Some(kat) = self.universal.erste_wort_treffer(zeile) {
            return Some((kat, prioritaet_fuer(kat)));
        }
        match kontext {
            ZeilenKontext::Diff => {
                if let Some(kat) = self.sicherheit.erste_wort_treffer(zeile) {
                    return Some((kat, prioritaet_fuer(kat)));
                }
            }
            ZeilenKontext::Text | ZeilenKontext::Suche | ZeilenKontext::Log => {
                if let Some(kat) = self.warnung.erste_wort_treffer(zeile) {
                    return Some((kat, prioritaet_fuer(kat)));
                }
            }
        }
        // Markdown-Präfixe nur in Text-Kontext.
        if matches!(kontext, ZeilenKontext::Text)
            && self
                .registry
                .markdown_praefixe
                .iter()
                .any(|p| zeile.starts_with(p))
        {
            return Some((BedeutungsKategorie::Markdown, MARKDOWN_PRIORITAET));
        }
        None
    }
}

impl Default for SchluesselbegriffDetektor {
    fn default() -> Self {
        Self::neu()
    }
}

impl ZeilenBedeutungsDetektor for SchluesselbegriffDetektor {
    fn bewerten(&self, zeile: &str, kontext: ZeilenKontext) -> BedeutungsSignal {
        match self.treffer_im_kontext(zeile, kontext) {
            Some((kategorie, prioritaet)) => {
                BedeutungsSignal::erkannt(kategorie, prioritaet, KEYWORD_KONFIDENZ)
            }
            None => BedeutungsSignal::neutral(),
        }
    }
}

// ── Konstanten ────────────────────────────────────────────────────────────────

/// Konfidenz des Keyword-Tiers — unter dem Eskalations-Schwellwert
/// damit ein zukünftiger ML-Tier überschreiben kann.
const KEYWORD_KONFIDENZ: f32 = 0.7;

const FEHLER_PRIORITAET: f32 = 0.95;
const WARN_PRIORITAET: f32 = 0.75;
const SICHERHEIT_PRIORITAET: f32 = 0.85;
const WICHTIG_PRIORITAET: f32 = 0.6;
const MARKDOWN_PRIORITAET: f32 = 0.45;

const fn prioritaet_fuer(kategorie: BedeutungsKategorie) -> f32 {
    match kategorie {
        BedeutungsKategorie::Fehler => FEHLER_PRIORITAET,
        BedeutungsKategorie::Warnung => WARN_PRIORITAET,
        BedeutungsKategorie::Sicherheit => SICHERHEIT_PRIORITAET,
        BedeutungsKategorie::Wichtig => WICHTIG_PRIORITAET,
        BedeutungsKategorie::Markdown => MARKDOWN_PRIORITAET,
    }
}

/// ASCII-Wortgrenze: `[A-Za-z0-9_]`.
fn ist_wortgrenze(bytes: &[u8], start: usize, end: usize) -> bool {
    let links_ok = start == 0 || !ist_wort_byte(bytes[start - 1]);
    let rechts_ok = end == bytes.len() || !ist_wort_byte(bytes[end]);
    links_ok && rechts_ok
}

#[inline]
fn ist_wort_byte(b: u8) -> bool {
    matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_')
}

// ── NimPlugin ─────────────────────────────────────────────────────────────────

/// Plugin-Wrapper für den Schlüsselbegriff-Detektor.
pub struct SignalePlugin {
    detektor: SchluesselbegriffDetektor,
}

impl SignalePlugin {
    pub fn neu() -> Arc<Self> {
        Arc::new(Self {
            detektor: SchluesselbegriffDetektor::neu(),
        })
    }

    /// Bewertet eine Zeile im gegebenen Kontext.
    pub fn bewerten(&self, zeile: &str, kontext: ZeilenKontext) -> BedeutungsSignal {
        self.detektor.bewerten(zeile, kontext)
    }

    /// Schneller Triage-Check ohne Wortgrenzen.
    pub fn enthaelt_fehler_indikator(&self, text: &str) -> bool {
        self.detektor.enthaelt_fehler_indikator(text)
    }
}

#[async_trait]
impl NimPlugin for SignalePlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "signale",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Aho-Corasick-basierte Zeilenklassifizierung: Fehler/Warnung/Sicherheit/Wichtig/Markdown."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalLesend
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("SignalePlugin initialisiert");
        Ok(())
    }
    async fn herunterfahren(&self) -> Ergebnis<()> {
        Ok(())
    }
    fn gesundheit(&self) -> PluginGesundheit {
        PluginGesundheit::Gesund
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn bewerte(zeile: &str, kontext: ZeilenKontext) -> BedeutungsSignal {
        SchluesselbegriffDetektor::neu().bewerten(zeile, kontext)
    }

    #[test]
    fn fehler_grossbuchstaben_in_suche() {
        let s = bewerte("ERROR: connection refused", ZeilenKontext::Suche);
        assert_eq!(s.kategorie, Some(BedeutungsKategorie::Fehler));
        assert!(s.prioritaet > 0.9);
    }

    #[test]
    fn timeout_als_fehler_in_diff() {
        // Korrektur: Python's ERROR_PATTERN fehlte "timeout".
        let s = bewerte("FATAL: timeout connecting upstream", ZeilenKontext::Diff);
        assert_eq!(s.kategorie, Some(BedeutungsKategorie::Fehler));
    }

    #[test]
    fn rejected_als_fehler() {
        // Korrektur: Python-Paritätslücke.
        let s = bewerte("auth request rejected", ZeilenKontext::Diff);
        assert_eq!(s.kategorie, Some(BedeutungsKategorie::Fehler));
    }

    #[test]
    fn token_kein_sicherheits_signal_mehr() {
        // Korrektur: `token` aus Security-Set entfernt (False-Positive-Korrektur).
        let s = bewerte("input_tokens=512 output_tokens=256", ZeilenKontext::Diff);
        assert!(!s.ist_treffer());
    }

    #[test]
    fn auth_noch_sicherheit_in_diff() {
        let s = bewerte("missing auth header", ZeilenKontext::Diff);
        assert_eq!(s.kategorie, Some(BedeutungsKategorie::Sicherheit));
    }

    #[test]
    fn warnung_in_suche_aber_nicht_diff() {
        let in_suche = bewerte("warning: deprecated API", ZeilenKontext::Suche);
        assert_eq!(in_suche.kategorie, Some(BedeutungsKategorie::Warnung));

        // Python's PRIORITY_PATTERNS_DIFF schloss WARNING_PATTERN aus.
        let in_diff = bewerte(
            "warning: deprecated API alone with no errors",
            ZeilenKontext::Diff,
        );
        assert_ne!(in_diff.kategorie, Some(BedeutungsKategorie::Warnung));
    }

    #[test]
    fn markdown_header_nur_in_text() {
        let nur_praefix = bewerte("# Section", ZeilenKontext::Text);
        assert_eq!(nur_praefix.kategorie, Some(BedeutungsKategorie::Markdown));
        let in_diff = bewerte("# Section", ZeilenKontext::Diff);
        assert!(!in_diff.ist_treffer());
    }

    #[test]
    fn wortgrenze_schliesst_substring_aus() {
        // "panicker" darf nicht als "panic" erkannt werden.
        let s = bewerte("the panicker showed up late", ZeilenKontext::Suche);
        assert!(!s.ist_treffer());
    }

    #[test]
    fn neutral_ergibt_konfidenz_null() {
        let s = bewerte("the quick brown fox", ZeilenKontext::Text);
        assert!(!s.ist_treffer());
        assert_eq!(s.konfidenz, 0.0);
    }

    #[test]
    fn fehler_indikator_laxer_substring() {
        // Bewahrt Python `content_has_error_indicators`-Semantik.
        let det = SchluesselbegriffDetektor::neu();
        assert!(det.enthaelt_fehler_indikator("the request errored out"));
        assert!(det.enthaelt_fehler_indikator("traceback follows"));
        assert!(!det.enthaelt_fehler_indikator("everything is fine"));
    }

    #[test]
    fn registry_hat_token_nicht_und_timeout_schon() {
        let reg = SchluesselbegriffRegistry::standard();
        assert!(!reg.sicherheit.contains(&"token"));
        assert!(reg.sicherheit.contains(&"auth"));
        assert!(reg.fehler.contains(&"timeout"));
        assert!(reg.fehler.contains(&"abort"));
    }

    #[test]
    fn prioritaeten_korrekte_reihenfolge() {
        // Prioritäten sind Compile-Zeit-Konstanten — zur Laufzeit über Variablen prüfen.
        let fehler = FEHLER_PRIORITAET;
        let sicherheit = SICHERHEIT_PRIORITAET;
        let warn = WARN_PRIORITAET;
        let wichtig = WICHTIG_PRIORITAET;
        let markdown = MARKDOWN_PRIORITAET;
        assert!(fehler > sicherheit);
        assert!(sicherheit > warn);
        assert!(warn > wichtig);
        assert!(wichtig > markdown);
    }

    #[test]
    fn case_insensitive_erkennung() {
        let s = bewerte("WARN: something might go wrong", ZeilenKontext::Log);
        assert_eq!(s.kategorie, Some(BedeutungsKategorie::Warnung));
        let s2 = bewerte("Warn: something might go wrong", ZeilenKontext::Log);
        assert_eq!(s2.kategorie, Some(BedeutungsKategorie::Warnung));
    }
}
