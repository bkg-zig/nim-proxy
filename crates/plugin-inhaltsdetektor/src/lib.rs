//! # plugin-inhaltsdetektor
//!
//! Regex-basierte Inhaltstyp-Erkennung für LLM-Tool-Outputs.
//!
//! Portiert aus `vendor/headroom/crates/headroom-core/src/transforms/content_detector.rs`
//! (Commit-Stand: 2026-05-xx) — kein Code kopiert, vollständige Neu-Implementierung
//! nach demselben Algorithmus und denselben Tests.
//!
//! ## Erkannte Typen (in Dispatch-Reihenfolge)
//!
//! 1. **JsonArray** — JSON-Array `[...]` → SmartCrusher
//! 2. **GitDiff** — `diff --git`, Hunk-Header `@@` → DiffCompressor
//! 3. **Html** — `<!DOCTYPE html>`, `<html>`, strukturelle Tags
//! 4. **SearchResults** — `datei:zeile:` grep/ripgrep-Ausgabe
//! 5. **BuildOutput** — ERROR/WARN/INFO/Timestamp-Präfixe, CMTrace
//! 6. **SourceCode** — Python/JS/TS/Go/Rust/Java-Schlüsselwörter
//! 7. **PlainText** — Fallback
//!
//! ## Invarianten (aus headroom-Spec)
//!
//! - Dispatch-Reihenfolge ist **deterministisch** und identisch mit
//!   dem Python-Original.
//! - Confidence-Formeln sind byte-exakt reproduziert.
//! - `prefix_looks_like_path()` schützt vor False-Positives bei
//!   CMTrace-Logs und XML-artigen Inhalten.

use std::sync::LazyLock;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

// ── Inhaltstyp ────────────────────────────────────────────────────────────────

/// Erkannte Inhaltstypen — String-Tags kompatibel mit headroom Python.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inhaltstyp {
    /// JSON-Array (von Objekten oder Skalaren).
    JsonArray,
    /// Quellcode (Python/JS/TS/Go/Rust/Java).
    Quellcode,
    /// grep/ripgrep-Ausgabe (`datei:zeile:inhalt`).
    Suchergebnisse,
    /// Compiler/Test/Lint-Ausgabe, Logs mit Level-Präfixen.
    BuildAusgabe,
    /// Unified-Diff (`diff --git`, Hunk-Header `@@`).
    GitDiff,
    /// HTML-Dokument (`<!DOCTYPE html>`, `<html>`, strukturelle Tags).
    Html,
    /// Fließtext, Fallback.
    Prosatext,
}

impl Inhaltstyp {
    /// Stabiler String-Tag — kompatibel mit headroom Python `ContentType.<NAME>.value`.
    pub fn als_str(self) -> &'static str {
        match self {
            Inhaltstyp::JsonArray => "json_array",
            Inhaltstyp::Quellcode => "source_code",
            Inhaltstyp::Suchergebnisse => "search",
            Inhaltstyp::BuildAusgabe => "build",
            Inhaltstyp::GitDiff => "diff",
            Inhaltstyp::Html => "html",
            Inhaltstyp::Prosatext => "text",
        }
    }
}

// ── Erkennungsergebnis ────────────────────────────────────────────────────────

/// Ergebnis der Inhaltserkennung.
#[derive(Debug, Clone)]
pub struct Erkennungsergebnis {
    /// Erkannter Typ.
    pub inhaltstyp: Inhaltstyp,
    /// Konfidenz (0.0–1.0). Identisch mit headroom-Python-Formeln.
    pub konfidenz: f64,
    /// Pro-Typ-Metadaten (z.B. `item_count`, `language`, `header_matches`).
    pub metadaten: Map<String, Value>,
}

impl Erkennungsergebnis {
    fn neu(inhaltstyp: Inhaltstyp, konfidenz: f64, metadaten: Map<String, Value>) -> Self {
        Self {
            inhaltstyp,
            konfidenz,
            metadaten,
        }
    }

    fn prosatext(konfidenz: f64) -> Self {
        Self::neu(Inhaltstyp::Prosatext, konfidenz, Map::new())
    }
}

// ── Regex-Muster (einmalig kompiliert) ────────────────────────────────────────

/// `datei:zeile:` (grep -n Stil) — erstes Spalte auf einer nicht-leeren Zeile.
static SUCHERGEBNIS_MUSTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^\s:]+:\d+:").unwrap());

/// Diff-Header: `diff --git`, Merge-Commit-Header, Hunk-Header `@@ ... @@`.
static DIFF_HEADER_MUSTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(diff --git|diff --combined |diff --cc |--- a/|@@\s+-\d+,\d+\s+\+\d+,\d+\s+@@|@@@+\s+-\d+(?:,\d+)?\s+(?:-\d+(?:,\d+)?\s+)+\+\d+(?:,\d+)?\s+@@@+)",
    ).unwrap()
});

/// Diff-Änderungszeilen: `+text` oder `-text` (nicht `+++`/`---`).
static DIFF_AENDERUNG_MUSTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[+-][^+-]").unwrap());

/// Log/Build-Muster (Reihenfolge zählt: Index 0–1 = Error-Familie für Extra-Konfidenz).
static LOG_MUSTER: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        Regex::new(r"(?i)\b(ERROR|FAIL|FAILED|FATAL|CRITICAL)\b").unwrap(),
        Regex::new(r"(?i)\b(WARN|WARNING)\b").unwrap(),
        Regex::new(r"(?i)\b(INFO|DEBUG|TRACE)\b").unwrap(),
        Regex::new(r"^\s*\d{4}-\d{2}-\d{2}").unwrap(),
        Regex::new(r"^\s*\[\d{2}:\d{2}:\d{2}\]").unwrap(),
        Regex::new(r"^={3,}|^-{3,}").unwrap(),
        Regex::new(r"^\s*PASSED|^\s*FAILED|^\s*SKIPPED").unwrap(),
        Regex::new(r"^npm ERR!|^yarn error|^cargo error").unwrap(),
        Regex::new(r"Traceback \(most recent call last\)").unwrap(),
        Regex::new(r"^\s*at\s+[\w.$]+\(").unwrap(),
        Regex::new(r"^<!\[LOG\[").unwrap(), // CMTrace-Format
    ]
});

static HTML_DOCTYPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*<!doctype\s+html").unwrap());
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<html[\s>]").unwrap());
static HTML_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<head[\s>]").unwrap());
static HTML_BODY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<body[\s>]").unwrap());
static HTML_STRUKTUR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)<(div|span|script|style|link|meta|nav|header|footer|aside|article|section|main)[\s>]",
    )
    .unwrap()
});

struct Sprachmuster {
    name: &'static str,
    muster: Vec<Regex>,
}

static CODE_MUSTER: LazyLock<Vec<Sprachmuster>> = LazyLock::new(|| {
    vec![
        Sprachmuster {
            name: "python",
            muster: vec![
                Regex::new(r"^\s*(def|class|import|from|async def)\s+\w+").unwrap(),
                Regex::new(r"^\s*@\w+").unwrap(),
                Regex::new(r#"^\s*""""#).unwrap(),
                Regex::new(r"^\s*if __name__\s*==").unwrap(),
            ],
        },
        Sprachmuster {
            name: "javascript",
            muster: vec![
                Regex::new(r"^\s*(function|const|let|var|class|import|export)\s+").unwrap(),
                Regex::new(r"^\s*(async\s+function|=>\s*\{)").unwrap(),
                Regex::new(r"^\s*module\.exports").unwrap(),
            ],
        },
        Sprachmuster {
            name: "typescript",
            muster: vec![
                Regex::new(r"^\s*(interface|type|enum|namespace)\s+\w+").unwrap(),
                Regex::new(r"^:\s*(string|number|boolean|any|void)\b").unwrap(),
            ],
        },
        Sprachmuster {
            name: "go",
            muster: vec![
                Regex::new(r"^\s*(func|type|package|import)\s+").unwrap(),
                Regex::new(r"^\s*func\s+\([^)]+\)\s+\w+").unwrap(),
            ],
        },
        Sprachmuster {
            name: "rust",
            muster: vec![
                Regex::new(r"^\s*(fn|struct|enum|impl|mod|use|pub)\s+").unwrap(),
                Regex::new(r"^\s*#\[").unwrap(),
            ],
        },
        Sprachmuster {
            name: "java",
            muster: vec![
                Regex::new(r"^\s*(public|private|protected)\s+(class|interface|enum)").unwrap(),
                Regex::new(r"^\s*@\w+").unwrap(),
                Regex::new(r"^\s*package\s+[\w.]+;").unwrap(),
            ],
        },
    ]
});

// ── Hilfsfunktionen ───────────────────────────────────────────────────────────

/// Schutzmuster: lehnt Prefixe mit `<`, `>` oder `=` ab.
///
/// Verhindert False-Positives bei CMTrace-Logs und XML-artigen Inhalten
/// beim `datei:zeile:`-Pattern. Port von Python `_prefix_looks_like_path`.
fn prefix_sieht_wie_pfad_aus(prefix: &str) -> bool {
    !prefix.contains('<') && !prefix.contains('>') && !prefix.contains('=')
}

// ── Erkennungslogik (privat) ──────────────────────────────────────────────────

fn versuche_json(inhalt: &str) -> Option<Erkennungsergebnis> {
    let bereinigt = inhalt.trim();
    if !bereinigt.starts_with('[') {
        return None;
    }
    let geparst: Value = serde_json::from_str(bereinigt).ok()?;
    let arr = geparst.as_array()?;
    let anzahl = arr.len();
    let ist_dict_array = !arr.is_empty() && arr.iter().all(|v| v.is_object());
    let konfidenz = if ist_dict_array { 1.0 } else { 0.8 };
    let mut meta = Map::new();
    meta.insert("item_count".into(), Value::Number(anzahl.into()));
    meta.insert("is_dict_array".into(), Value::Bool(ist_dict_array));
    Some(Erkennungsergebnis::neu(
        Inhaltstyp::JsonArray,
        konfidenz,
        meta,
    ))
}

fn versuche_diff(inhalt: &str) -> Option<Erkennungsergebnis> {
    let mut header_treffer: u32 = 0;
    let mut aenderungs_treffer: u32 = 0;
    for zeile in inhalt.split('\n').take(500) {
        if DIFF_HEADER_MUSTER.is_match(zeile) {
            header_treffer += 1;
        }
        if DIFF_AENDERUNG_MUSTER.is_match(zeile) {
            aenderungs_treffer += 1;
        }
    }
    if header_treffer == 0 {
        return None;
    }
    let konfidenz =
        (0.5 + (header_treffer as f64) * 0.2 + (aenderungs_treffer as f64) * 0.05).min(1.0);
    let mut meta = Map::new();
    meta.insert(
        "header_matches".into(),
        Value::Number(header_treffer.into()),
    );
    meta.insert(
        "change_lines".into(),
        Value::Number(aenderungs_treffer.into()),
    );
    Some(Erkennungsergebnis::neu(
        Inhaltstyp::GitDiff,
        konfidenz,
        meta,
    ))
}

fn versuche_html(inhalt: &str) -> Option<Erkennungsergebnis> {
    let probe = if inhalt.len() > 3000 {
        let mut cutoff = 3000;
        while !inhalt.is_char_boundary(cutoff) {
            cutoff -= 1;
        }
        &inhalt[..cutoff]
    } else {
        inhalt
    };

    let hat_doctype = HTML_DOCTYPE.is_match(probe);
    let hat_html_tag = HTML_TAG.is_match(probe);
    let hat_head = HTML_HEAD.is_match(probe);
    let hat_body = HTML_BODY.is_match(probe);
    let struktur_treffer = HTML_STRUKTUR.find_iter(probe).count() as u32;

    if !hat_doctype && !hat_html_tag && struktur_treffer < 3 {
        return None;
    }

    let mut konfidenz = 0.0_f64;
    if hat_doctype {
        konfidenz += 0.5;
    }
    if hat_html_tag {
        konfidenz += 0.3;
    }
    if hat_head {
        konfidenz += 0.1;
    }
    if hat_body {
        konfidenz += 0.1;
    }
    konfidenz += (struktur_treffer as f64 * 0.03).min(0.3);
    konfidenz = konfidenz.min(1.0);

    if konfidenz < 0.5 {
        return None;
    }
    let mut meta = Map::new();
    meta.insert("has_doctype".into(), Value::Bool(hat_doctype));
    meta.insert("has_html_tag".into(), Value::Bool(hat_html_tag));
    meta.insert(
        "structural_tags".into(),
        Value::Number(struktur_treffer.into()),
    );
    Some(Erkennungsergebnis::neu(Inhaltstyp::Html, konfidenz, meta))
}

fn versuche_suche(inhalt: &str) -> Option<Erkennungsergebnis> {
    let zeilen: Vec<&str> = inhalt.split('\n').take(100).collect();
    if zeilen.is_empty() {
        return None;
    }
    let mut treffer_zeilen: u32 = 0;
    for zeile in &zeilen {
        if !zeile.trim().is_empty()
            && SUCHERGEBNIS_MUSTER.is_match(zeile)
            && prefix_sieht_wie_pfad_aus(zeile.split(':').next().unwrap_or(""))
        {
            treffer_zeilen += 1;
        }
    }
    if treffer_zeilen == 0 {
        return None;
    }
    let nicht_leere = zeilen.iter().filter(|z| !z.trim().is_empty()).count() as u32;
    if nicht_leere == 0 {
        return None;
    }
    let ratio = treffer_zeilen as f64 / nicht_leere as f64;
    if ratio < 0.3 {
        return None;
    }
    let konfidenz = (0.4 + ratio * 0.6).min(1.0);
    let mut meta = Map::new();
    meta.insert(
        "matching_lines".into(),
        Value::Number(treffer_zeilen.into()),
    );
    meta.insert("total_lines".into(), Value::Number(nicht_leere.into()));
    Some(Erkennungsergebnis::neu(
        Inhaltstyp::Suchergebnisse,
        konfidenz,
        meta,
    ))
}

fn versuche_log(inhalt: &str) -> Option<Erkennungsergebnis> {
    let zeilen: Vec<&str> = inhalt.split('\n').take(200).collect();
    if zeilen.is_empty() {
        return None;
    }
    let mut muster_treffer: u32 = 0;
    let mut fehler_treffer: u32 = 0;
    for zeile in &zeilen {
        for (i, muster) in LOG_MUSTER.iter().enumerate() {
            if muster.is_match(zeile) {
                muster_treffer += 1;
                if i < 2 {
                    fehler_treffer += 1;
                }
                break;
            }
        }
    }
    if muster_treffer == 0 {
        return None;
    }
    let nicht_leere = zeilen.iter().filter(|z| !z.trim().is_empty()).count() as u32;
    if nicht_leere == 0 {
        return None;
    }
    let ratio = muster_treffer as f64 / nicht_leere as f64;
    if ratio < 0.1 {
        return None;
    }
    let konfidenz = (0.3 + ratio * 0.5 + (fehler_treffer as f64) * 0.05).min(1.0);
    let mut meta = Map::new();
    meta.insert(
        "pattern_matches".into(),
        Value::Number(muster_treffer.into()),
    );
    meta.insert("error_matches".into(), Value::Number(fehler_treffer.into()));
    meta.insert("total_lines".into(), Value::Number(nicht_leere.into()));
    Some(Erkennungsergebnis::neu(
        Inhaltstyp::BuildAusgabe,
        konfidenz,
        meta,
    ))
}

fn versuche_code(inhalt: &str) -> Option<Erkennungsergebnis> {
    let zeilen: Vec<&str> = inhalt.split('\n').take(100).collect();
    if zeilen.is_empty() {
        return None;
    }
    // Erste-Einfügung-Reihenfolge für Tie-Breaking (Python-semantisch).
    let mut sprach_scores: Vec<(&'static str, u32)> = Vec::new();
    for zeile in &zeilen {
        for sp in CODE_MUSTER.iter() {
            for muster in &sp.muster {
                if muster.is_match(zeile) {
                    if let Some(eintrag) = sprach_scores.iter_mut().find(|(n, _)| *n == sp.name) {
                        eintrag.1 += 1;
                    } else {
                        sprach_scores.push((sp.name, 1));
                    }
                    break;
                }
            }
        }
    }
    if sprach_scores.is_empty() {
        return None;
    }
    let max_score = sprach_scores.iter().map(|x| x.1).max().unwrap_or(0);
    let (beste_sprache, bester_score) = *sprach_scores
        .iter()
        .find(|x| x.1 == max_score)
        .expect("nicht leer");
    if bester_score < 3 {
        return None;
    }
    let nicht_leere = zeilen.iter().filter(|z| !z.trim().is_empty()).count() as u32;
    let ratio = bester_score as f64 / nicht_leere.max(1) as f64;
    let konfidenz = (0.4 + ratio * 0.4 + (bester_score as f64) * 0.02).min(1.0);
    let mut meta = Map::new();
    meta.insert("language".into(), Value::String(beste_sprache.to_owned()));
    meta.insert("pattern_matches".into(), Value::Number(bester_score.into()));
    Some(Erkennungsergebnis::neu(
        Inhaltstyp::Quellcode,
        konfidenz,
        meta,
    ))
}

// ── Öffentliche Erkennung ─────────────────────────────────────────────────────

/// Erkennt den Inhaltstyp von `text` für das Kompressor-Routing.
///
/// Dispatch-Reihenfolge (identisch mit headroom Python):
/// 1. Leer/Whitespace → `Prosatext` Konfidenz 0.0
/// 2. JSON-Array (höchste Priorität)
/// 3. GitDiff (≥ 0.7 Konfidenz)
/// 4. HTML (≥ 0.7 Konfidenz)
/// 5. Suchergebnisse (≥ 0.6 Konfidenz)
/// 6. BuildAusgabe (≥ 0.5 Konfidenz)
/// 7. Quellcode (≥ 0.5 Konfidenz)
/// 8. `Prosatext` Konfidenz 0.5
pub fn inhaltstyp_erkennen(text: &str) -> Erkennungsergebnis {
    if text.is_empty() || text.trim().is_empty() {
        return Erkennungsergebnis::prosatext(0.0);
    }
    if let Some(r) = versuche_json(text) {
        return r;
    }
    if let Some(r) = versuche_diff(text) {
        if r.konfidenz >= 0.7 {
            return r;
        }
    }
    if let Some(r) = versuche_html(text) {
        if r.konfidenz >= 0.7 {
            return r;
        }
    }
    if let Some(r) = versuche_suche(text) {
        if r.konfidenz >= 0.6 {
            return r;
        }
    }
    if let Some(r) = versuche_log(text) {
        if r.konfidenz >= 0.5 {
            return r;
        }
    }
    if let Some(r) = versuche_code(text) {
        if r.konfidenz >= 0.5 {
            return r;
        }
    }
    Erkennungsergebnis::prosatext(0.5)
}

/// Prüft ob `text` ein JSON-Array von Objekten ist.
pub fn ist_json_array_von_objekten(text: &str) -> bool {
    let r = inhaltstyp_erkennen(text);
    if r.inhaltstyp != Inhaltstyp::JsonArray {
        return false;
    }
    r.metadaten
        .get("is_dict_array")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

// ── NimPlugin ─────────────────────────────────────────────────────────────────

/// Plugin-Wrapper für den Inhaltsdetektor.
pub struct InhaltsdetektorPlugin;

impl InhaltsdetektorPlugin {
    pub fn neu() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self)
    }
}

#[async_trait]
impl NimPlugin for InhaltsdetektorPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "inhaltsdetektor",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Regex-basierte Inhaltstyp-Erkennung: JSON, GitDiff, HTML, Search, BuildOutput, SourceCode, PlainText."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalLesend
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("InhaltsdetektorPlugin initialisiert");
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

    #[test]
    fn leer_ergibt_prosatext_konfidenz_null() {
        let r = inhaltstyp_erkennen("");
        assert_eq!(r.inhaltstyp, Inhaltstyp::Prosatext);
        assert_eq!(r.konfidenz, 0.0);
    }

    #[test]
    fn nur_whitespace_ergibt_prosatext_null() {
        let r = inhaltstyp_erkennen("   \n\t  ");
        assert_eq!(r.inhaltstyp, Inhaltstyp::Prosatext);
        assert_eq!(r.konfidenz, 0.0);
    }

    #[test]
    fn json_array_von_objekten_hohe_konfidenz() {
        let r = inhaltstyp_erkennen(r#"[{"id": 1}, {"id": 2}]"#);
        assert_eq!(r.inhaltstyp, Inhaltstyp::JsonArray);
        assert_eq!(r.konfidenz, 1.0);
        assert_eq!(
            r.metadaten.get("is_dict_array").unwrap().as_bool(),
            Some(true)
        );
        assert_eq!(r.metadaten.get("item_count").unwrap().as_u64(), Some(2));
    }

    #[test]
    fn json_array_von_skalaren_niedrigere_konfidenz() {
        let r = inhaltstyp_erkennen(r#"[1, 2, 3]"#);
        assert_eq!(r.inhaltstyp, Inhaltstyp::JsonArray);
        assert_eq!(r.konfidenz, 0.8);
        assert_eq!(
            r.metadaten.get("is_dict_array").unwrap().as_bool(),
            Some(false)
        );
    }

    #[test]
    fn leeres_json_array_kein_dict_array() {
        let r = inhaltstyp_erkennen("[]");
        assert_eq!(r.inhaltstyp, Inhaltstyp::JsonArray);
        assert_eq!(r.konfidenz, 0.8);
    }

    #[test]
    fn json_objekt_faellt_auf_prosatext() {
        let r = inhaltstyp_erkennen(r#"{"id": 1}"#);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Prosatext);
    }

    #[test]
    fn git_diff_erkannt() {
        let inhalt = "diff --git a/foo.py b/foo.py\n--- a/foo.py\n+++ b/foo.py\n\
                      @@ -1,3 +1,4 @@\n def hello():\n-    print('hi')\n+    print('hello')\n";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::GitDiff);
        assert!(r.konfidenz >= 0.7);
    }

    #[test]
    fn html_doctype_erkannt() {
        let inhalt = "<!DOCTYPE html>\n<html>\n<head><title>X</title></head>\n\
                      <body><div>hi</div></body>\n</html>";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Html);
        assert!(r.konfidenz >= 0.7);
    }

    #[test]
    fn suchergebnisse_erkannt() {
        let inhalt =
            "src/main.py:42:def process():\nsrc/util.py:13:    return None\nlib/x.py:7:class X:";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Suchergebnisse);
        assert!(r.konfidenz >= 0.6);
    }

    #[test]
    fn build_ausgabe_erkannt() {
        let inhalt = "[INFO] Starting build\n[INFO] Compiling 42 sources\n\
                      [ERROR] Compilation failed\n[WARN] Deprecated API\nFAILED test_one\nPASSED test_two\n";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::BuildAusgabe);
        assert!(r.konfidenz >= 0.5);
    }

    #[test]
    fn python_code_erkannt() {
        let inhalt = "import os\nfrom typing import Any\n\ndef process(data):\n    return data\n\
                      class Service:\n    def __init__(self):\n        pass\n\n    @property\n\
                      def x(self): return 1\n\nif __name__ == '__main__':\n    process({})\n";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Quellcode);
        assert_eq!(
            r.metadaten.get("language").unwrap().as_str(),
            Some("python")
        );
    }

    #[test]
    fn rust_code_erkannt() {
        let inhalt = "use std::sync::Arc;\n\n#[derive(Debug)]\npub struct Foo { bar: u32 }\n\
                      pub fn baz() -> u32 { 42 }\nimpl Foo { pub fn new() -> Self { Self { bar: 0 } } }\n";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Quellcode);
        assert_eq!(r.metadaten.get("language").unwrap().as_str(), Some("rust"));
    }

    #[test]
    fn go_code_erkannt() {
        let inhalt = "package main\n\nimport \"fmt\"\n\nfunc main() { fmt.Println(\"hello\") }\n\
                      type Service struct{}\nfunc (s *Service) Do() {}\nfunc helper() {}\n";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Quellcode);
        assert_eq!(r.metadaten.get("language").unwrap().as_str(), Some("go"));
    }

    #[test]
    fn fallback_zu_prosatext() {
        let r = inhaltstyp_erkennen("Just some random text without any special structure.");
        assert_eq!(r.inhaltstyp, Inhaltstyp::Prosatext);
        assert_eq!(r.konfidenz, 0.5);
    }

    #[test]
    fn ist_json_array_von_objekten_positiv() {
        assert!(ist_json_array_von_objekten(r#"[{"a": 1}, {"a": 2}]"#));
    }

    #[test]
    fn ist_json_array_von_objekten_skalare_negativ() {
        assert!(!ist_json_array_von_objekten(r#"[1, 2, 3]"#));
    }

    #[test]
    fn cmtrace_nicht_als_suche_falsch_erkannt() {
        // CMTrace-Datensatz: `<![LOG[message]LOG]!><time="..." date="...">`
        // Früher wurde der `=`-Anker im Präfix nicht geprüft → False-Positive.
        let cmtrace = "<![LOG[Starting deployment]LOG]!><time=\"10:00:01.000-0\" date=\"01-15-2026\" component=\"App\">";
        // Kein `datei:zeile:` Pattern → kein Suche-Treffer.
        let r = inhaltstyp_erkennen(cmtrace);
        assert_ne!(r.inhaltstyp, Inhaltstyp::Suchergebnisse);
    }

    #[test]
    fn pfad_schutz_korrekt() {
        assert!(prefix_sieht_wie_pfad_aus("src/main.py"));
        assert!(prefix_sieht_wie_pfad_aus("Makefile"));
        assert!(!prefix_sieht_wie_pfad_aus("<current_datetime"));
        assert!(!prefix_sieht_wie_pfad_aus("key=value"));
    }

    #[test]
    fn string_tags_kompatibel_mit_headroom_python() {
        assert_eq!(Inhaltstyp::JsonArray.als_str(), "json_array");
        assert_eq!(Inhaltstyp::Quellcode.als_str(), "source_code");
        assert_eq!(Inhaltstyp::Suchergebnisse.als_str(), "search");
        assert_eq!(Inhaltstyp::BuildAusgabe.als_str(), "build");
        assert_eq!(Inhaltstyp::GitDiff.als_str(), "diff");
        assert_eq!(Inhaltstyp::Html.als_str(), "html");
        assert_eq!(Inhaltstyp::Prosatext.als_str(), "text");
    }

    #[test]
    fn diff_minimale_konfidenz_reicht() {
        // Ein einzelner Header ohne Änderungszeilen: 0.5 + 0.2 = 0.7 → ≥ 0.7
        let r = inhaltstyp_erkennen("diff --git a/x b/x\n");
        assert_eq!(r.inhaltstyp, Inhaltstyp::GitDiff);
    }

    #[test]
    fn html_unter_schwelle_faellt_durch() {
        // Nur ein strukturelles Tag → nicht genug.
        let r = inhaltstyp_erkennen("<div>hello</div>");
        assert_ne!(r.inhaltstyp, Inhaltstyp::Html);
    }

    #[test]
    fn erweiterungslose_pfade_als_suche_erkannt() {
        let inhalt = "Makefile:12:\tpytest -q\nDockerfile:3:RUN apt-get update\nJenkinsfile:88:    sh 'make test'";
        let r = inhaltstyp_erkennen(inhalt);
        assert_eq!(r.inhaltstyp, Inhaltstyp::Suchergebnisse);
    }
}
