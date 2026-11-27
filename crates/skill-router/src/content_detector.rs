//! Content-Type-Erkennung für Multi-Format-Verarbeitung.
//!
//! Portiert von `vendor/headroom/crates/headroom-core/src/transforms/content_detector.rs`.
//!
//! Erkennt den Typ von Tool-Output-Inhalt damit der Router ihn an den
//! richtigen Kompressor oder Handler weiterleiten kann.
//!
//! ## Erkannte Typen
//!
//! | Typ | Beispiel | Konfidenz-Schwelle |
//! |---|---|---|
//! | `JsonArray` | `[{"id":1}]` | keine (immer zurückgeben) |
//! | `GitDiff` | `diff --git a/foo b/foo` | ≥ 0.7 |
//! | `Html` | `<!DOCTYPE html>` | ≥ 0.7 |
//! | `SearchResults` | `src/main.rs:42:def ...` | ≥ 0.6 |
//! | `BuildOutput` | `ERROR: compilation failed` | ≥ 0.5 |
//! | `SourceCode` | `fn main() {}` | ≥ 0.5 |
//! | `PlainText` | alles andere | immer (Fallback) |
//!
//! ## Dispatch-Reihenfolge
//!
//! Identisch mit headroom (JSON zuerst, Fallback zuletzt).
//! Kein ML, kein Modell-Loading, kein I/O — reine Byte-Heuristik.
//!
//! ## Path-Shape-Guard
//!
//! `prefix_sieht_wie_pfad_aus` verhindert CMTrace-Log-Fehlklassifikation als
//! Search-Results (Regression aus headroom 2026-04-25).

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

// ─── Content-Typ ──────────────────────────────────────────────────────────────

/// Erkannte Content-Typen. String-Tags matchen headroom Python 1:1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentTyp {
    JsonArray,
    SourceCode,
    SearchResults,
    BuildOutput,
    GitDiff,
    Html,
    PlainText,
}

impl ContentTyp {
    /// Stabiles String-Label für Metriken.
    pub fn als_label(self) -> &'static str {
        match self {
            ContentTyp::JsonArray => "json_array",
            ContentTyp::SourceCode => "source_code",
            ContentTyp::SearchResults => "search",
            ContentTyp::BuildOutput => "build",
            ContentTyp::GitDiff => "diff",
            ContentTyp::Html => "html",
            ContentTyp::PlainText => "text",
        }
    }
}

/// Erkennungs-Ergebnis.
#[derive(Debug, Clone)]
pub struct DetectionErgebnis {
    pub content_typ: ContentTyp,
    pub konfidenz: f64,
    /// Typ-spezifische Metadaten (z.B. Sprache für SourceCode).
    pub metadaten: HashMap<&'static str, String>,
}

impl DetectionErgebnis {
    fn neu(
        content_typ: ContentTyp,
        konfidenz: f64,
        metadaten: HashMap<&'static str, String>,
    ) -> Self {
        Self {
            content_typ,
            konfidenz,
            metadaten,
        }
    }

    fn plain_text(konfidenz: f64) -> Self {
        Self::neu(ContentTyp::PlainText, konfidenz, HashMap::new())
    }
}

// ─── Regex-Patterns (einmalig kompiliert) ─────────────────────────────────────

static SEARCH_PATTERN: OnceLock<Regex> = OnceLock::new();
static DIFF_HEADER_PATTERN: OnceLock<Regex> = OnceLock::new();
static DIFF_CHANGE_PATTERN: OnceLock<Regex> = OnceLock::new();
static HTML_DOCTYPE: OnceLock<Regex> = OnceLock::new();
static HTML_TAG: OnceLock<Regex> = OnceLock::new();
static HTML_HEAD: OnceLock<Regex> = OnceLock::new();
static HTML_BODY: OnceLock<Regex> = OnceLock::new();
static HTML_STRUCTURAL: OnceLock<Regex> = OnceLock::new();
static LOG_PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
static CODE_PATTERNS: OnceLock<Vec<CodeMuster>> = OnceLock::new();

fn search_pattern() -> &'static Regex {
    SEARCH_PATTERN.get_or_init(|| Regex::new(r"^[^\s:]+:\d+:").unwrap())
}

fn diff_header_pattern() -> &'static Regex {
    DIFF_HEADER_PATTERN.get_or_init(|| {
        Regex::new(
            r"^(diff --git|diff --combined |diff --cc |--- a/|@@\s+-\d+,\d+\s+\+\d+,\d+\s+@@|@@@+\s+-\d+(?:,\d+)?\s+(?:-\d+(?:,\d+)?\s+)+\+\d+(?:,\d+)?\s+@@@+)",
        )
        .unwrap()
    })
}

fn diff_change_pattern() -> &'static Regex {
    DIFF_CHANGE_PATTERN.get_or_init(|| Regex::new(r"^[+-][^+-]").unwrap())
}

fn html_doctype() -> &'static Regex {
    HTML_DOCTYPE.get_or_init(|| Regex::new(r"(?i)^\s*<!doctype\s+html").unwrap())
}

fn html_tag() -> &'static Regex {
    HTML_TAG.get_or_init(|| Regex::new(r"(?i)<html[\s>]").unwrap())
}

fn html_head() -> &'static Regex {
    HTML_HEAD.get_or_init(|| Regex::new(r"(?i)<head[\s>]").unwrap())
}

fn html_body() -> &'static Regex {
    HTML_BODY.get_or_init(|| Regex::new(r"(?i)<body[\s>]").unwrap())
}

fn html_structural() -> &'static Regex {
    HTML_STRUCTURAL.get_or_init(|| {
        Regex::new(
            r"(?i)<(div|span|script|style|link|meta|nav|header|footer|aside|article|section|main)[\s>]",
        )
        .unwrap()
    })
}

fn log_patterns() -> &'static Vec<Regex> {
    LOG_PATTERNS.get_or_init(|| {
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
            Regex::new(r"^<!\[LOG\[").unwrap(), // CMTrace
        ]
    })
}

struct CodeMuster {
    sprache: &'static str,
    patterns: Vec<Regex>,
}

fn code_patterns() -> &'static Vec<CodeMuster> {
    CODE_PATTERNS.get_or_init(|| {
        vec![
            CodeMuster {
                sprache: "python",
                patterns: vec![
                    Regex::new(r"^\s*(def|class|import|from|async def)\s+\w+").unwrap(),
                    Regex::new(r"^\s*@\w+").unwrap(),
                    Regex::new(r#"^\s*""""#).unwrap(),
                    Regex::new(r"^\s*if __name__\s*==").unwrap(),
                ],
            },
            CodeMuster {
                sprache: "javascript",
                patterns: vec![
                    Regex::new(r"^\s*(function|const|let|var|class|import|export)\s+").unwrap(),
                    Regex::new(r"^\s*(async\s+function|=>\s*\{)").unwrap(),
                    Regex::new(r"^\s*module\.exports").unwrap(),
                ],
            },
            CodeMuster {
                sprache: "typescript",
                patterns: vec![
                    Regex::new(r"^\s*(interface|type|enum|namespace)\s+\w+").unwrap(),
                    Regex::new(r"^:\s*(string|number|boolean|any|void)\b").unwrap(),
                ],
            },
            CodeMuster {
                sprache: "go",
                patterns: vec![
                    Regex::new(r"^\s*(func|type|package|import)\s+").unwrap(),
                    Regex::new(r"^\s*func\s+\([^)]+\)\s+\w+").unwrap(),
                ],
            },
            CodeMuster {
                sprache: "rust",
                patterns: vec![
                    Regex::new(r"^\s*(fn|struct|enum|impl|mod|use|pub)\s+").unwrap(),
                    Regex::new(r"^\s*#\[").unwrap(),
                ],
            },
            CodeMuster {
                sprache: "java",
                patterns: vec![
                    Regex::new(r"^\s*(public|private|protected)\s+(class|interface|enum)").unwrap(),
                    Regex::new(r"^\s*@\w+").unwrap(),
                    Regex::new(r"^\s*package\s+[\w.]+;").unwrap(),
                ],
            },
        ]
    })
}

// ─── Öffentliche Funktion ─────────────────────────────────────────────────────

/// Erkennt den Content-Typ von `inhalt`.
///
/// Dispatch-Reihenfolge (identisch mit headroom Python):
/// 1. Leer/nur-Whitespace → PlainText, Konfidenz 0.0
/// 2. JSON Array (höchste Priorität)
/// 3. Git Diff (≥ 0.7 Konfidenz)
/// 4. HTML (≥ 0.7 Konfidenz)
/// 5. Search Results (≥ 0.6 Konfidenz)
/// 6. Build/Log Output (≥ 0.5 Konfidenz)
/// 7. Source Code (≥ 0.5 Konfidenz)
/// 8. Fallback PlainText, Konfidenz 0.5
pub fn erkennen(inhalt: &str) -> DetectionErgebnis {
    if inhalt.is_empty() || inhalt.trim().is_empty() {
        return DetectionErgebnis::plain_text(0.0);
    }
    if let Some(r) = json_erkennen(inhalt) {
        return r;
    }
    if let Some(r) = diff_erkennen(inhalt) {
        if r.konfidenz >= 0.7 {
            return r;
        }
    }
    if let Some(r) = html_erkennen(inhalt) {
        if r.konfidenz >= 0.7 {
            return r;
        }
    }
    if let Some(r) = search_erkennen(inhalt) {
        if r.konfidenz >= 0.6 {
            return r;
        }
    }
    if let Some(r) = log_erkennen(inhalt) {
        if r.konfidenz >= 0.5 {
            return r;
        }
    }
    if let Some(r) = code_erkennen(inhalt) {
        if r.konfidenz >= 0.5 {
            return r;
        }
    }
    DetectionErgebnis::plain_text(0.5)
}

// ─── Typ-spezifische Erkennungs-Helfer ────────────────────────────────────────

fn json_erkennen(inhalt: &str) -> Option<DetectionErgebnis> {
    let trimmed = inhalt.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let parsed: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let arr = parsed.as_array()?;
    let anzahl = arr.len();
    let ist_dict_array = !arr.is_empty() && arr.iter().all(|v| v.is_object());
    let konfidenz = if ist_dict_array { 1.0 } else { 0.8 };
    let mut meta = HashMap::new();
    meta.insert("anzahl", anzahl.to_string());
    meta.insert("ist_dict_array", ist_dict_array.to_string());
    Some(DetectionErgebnis::neu(
        ContentTyp::JsonArray,
        konfidenz,
        meta,
    ))
}

fn diff_erkennen(inhalt: &str) -> Option<DetectionErgebnis> {
    let mut header_treffer: u32 = 0;
    let mut change_treffer: u32 = 0;
    for zeile in inhalt.split('\n').take(500) {
        if diff_header_pattern().is_match(zeile) {
            header_treffer += 1;
        }
        if diff_change_pattern().is_match(zeile) {
            change_treffer += 1;
        }
    }
    if header_treffer == 0 {
        return None;
    }
    let konfidenz = (0.5 + (header_treffer as f64) * 0.2 + (change_treffer as f64) * 0.05).min(1.0);
    let mut meta = HashMap::new();
    meta.insert("header_treffer", header_treffer.to_string());
    meta.insert("change_zeilen", change_treffer.to_string());
    Some(DetectionErgebnis::neu(ContentTyp::GitDiff, konfidenz, meta))
}

fn html_erkennen(inhalt: &str) -> Option<DetectionErgebnis> {
    let probe: &str = if inhalt.len() > 3000 {
        let mut cut = 3000;
        while !inhalt.is_char_boundary(cut) {
            cut -= 1;
        }
        &inhalt[..cut]
    } else {
        inhalt
    };
    let hat_doctype = html_doctype().is_match(probe);
    let hat_html_tag = html_tag().is_match(probe);
    let hat_head = html_head().is_match(probe);
    let hat_body = html_body().is_match(probe);
    let structural = html_structural().find_iter(probe).count() as u32;

    if !hat_doctype && !hat_html_tag && structural < 3 {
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
    konfidenz += (structural as f64 * 0.03).min(0.3);
    konfidenz = konfidenz.min(1.0);
    if konfidenz < 0.5 {
        return None;
    }
    let mut meta = HashMap::new();
    meta.insert("hat_doctype", hat_doctype.to_string());
    meta.insert("structural_tags", structural.to_string());
    Some(DetectionErgebnis::neu(ContentTyp::Html, konfidenz, meta))
}

fn search_erkennen(inhalt: &str) -> Option<DetectionErgebnis> {
    let zeilen: Vec<&str> = inhalt.split('\n').take(100).collect();
    if zeilen.is_empty() {
        return None;
    }
    let mut treffer: u32 = 0;
    for z in &zeilen {
        if !z.trim().is_empty()
            && search_pattern().is_match(z)
            && prefix_sieht_wie_pfad_aus(z.split(':').next().unwrap_or(""))
        {
            treffer += 1;
        }
    }
    if treffer == 0 {
        return None;
    }
    let nicht_leer = zeilen.iter().filter(|z| !z.trim().is_empty()).count() as u32;
    if nicht_leer == 0 {
        return None;
    }
    let ratio = treffer as f64 / nicht_leer as f64;
    if ratio < 0.3 {
        return None;
    }
    let konfidenz = (0.4 + ratio * 0.6).min(1.0);
    let mut meta = HashMap::new();
    meta.insert("treffer_zeilen", treffer.to_string());
    meta.insert("gesamt_zeilen", nicht_leer.to_string());
    Some(DetectionErgebnis::neu(
        ContentTyp::SearchResults,
        konfidenz,
        meta,
    ))
}

fn log_erkennen(inhalt: &str) -> Option<DetectionErgebnis> {
    let zeilen: Vec<&str> = inhalt.split('\n').take(200).collect();
    if zeilen.is_empty() {
        return None;
    }
    let mut pattern_treffer: u32 = 0;
    let mut fehler_treffer: u32 = 0;
    for z in &zeilen {
        for (i, pat) in log_patterns().iter().enumerate() {
            if pat.is_match(z) {
                pattern_treffer += 1;
                if i < 2 {
                    fehler_treffer += 1;
                }
                break;
            }
        }
    }
    if pattern_treffer == 0 {
        return None;
    }
    let nicht_leer = zeilen.iter().filter(|z| !z.trim().is_empty()).count() as u32;
    if nicht_leer == 0 {
        return None;
    }
    let ratio = pattern_treffer as f64 / nicht_leer as f64;
    if ratio < 0.1 {
        return None;
    }
    let konfidenz = (0.3 + ratio * 0.5 + (fehler_treffer as f64) * 0.05).min(1.0);
    let mut meta = HashMap::new();
    meta.insert("pattern_treffer", pattern_treffer.to_string());
    meta.insert("fehler_treffer", fehler_treffer.to_string());
    Some(DetectionErgebnis::neu(
        ContentTyp::BuildOutput,
        konfidenz,
        meta,
    ))
}

fn code_erkennen(inhalt: &str) -> Option<DetectionErgebnis> {
    let zeilen: Vec<&str> = inhalt.split('\n').take(100).collect();
    if zeilen.is_empty() {
        return None;
    }
    // Erste-Auftreten-Reihenfolge (Python dict-Semantik: max() auf erstem Treffer).
    let mut sprach_scores: Vec<(&'static str, u32)> = Vec::new();

    for z in &zeilen {
        for cm in code_patterns() {
            for pat in &cm.patterns {
                if pat.is_match(z) {
                    if let Some(entry) = sprach_scores.iter_mut().find(|(n, _)| *n == cm.sprache) {
                        entry.1 += 1;
                    } else {
                        sprach_scores.push((cm.sprache, 1));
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
        .expect("sprach_scores nicht leer");
    if bester_score < 3 {
        return None;
    }
    let nicht_leer = zeilen.iter().filter(|z| !z.trim().is_empty()).count() as u32;
    let ratio = bester_score as f64 / nicht_leer.max(1) as f64;
    let konfidenz = (0.4 + ratio * 0.4 + (bester_score as f64) * 0.02).min(1.0);
    let mut meta = HashMap::new();
    meta.insert("sprache", beste_sprache.to_string());
    meta.insert("pattern_treffer", bester_score.to_string());
    Some(DetectionErgebnis::neu(
        ContentTyp::SourceCode,
        konfidenz,
        meta,
    ))
}

/// Prüft ob `prefix` wie ein Dateipfad aussieht.
///
/// Schließt Markup-Tags und `key=value`-Log-Präfixe aus,
/// lässt aber extensions-lose Pfade (`Makefile:12:`) durch.
fn prefix_sieht_wie_pfad_aus(prefix: &str) -> bool {
    !prefix.contains('<') && !prefix.contains('>') && !prefix.contains('=')
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leer_ist_plaintext_konfidenz_null() {
        let r = erkennen("");
        assert_eq!(r.content_typ, ContentTyp::PlainText);
        assert_eq!(r.konfidenz, 0.0);
    }

    #[test]
    fn json_array_of_dicts_konfidenz_eins() {
        let r = erkennen(r#"[{"id": 1}, {"id": 2}]"#);
        assert_eq!(r.content_typ, ContentTyp::JsonArray);
        assert_eq!(r.konfidenz, 1.0);
    }

    #[test]
    fn json_array_of_scalars_konfidenz_acht() {
        let r = erkennen(r#"[1, 2, 3]"#);
        assert_eq!(r.content_typ, ContentTyp::JsonArray);
        assert_eq!(r.konfidenz, 0.8);
    }

    #[test]
    fn json_object_faellt_durch_zu_text() {
        let r = erkennen(r#"{"id": 1}"#);
        assert_eq!(r.content_typ, ContentTyp::PlainText);
    }

    #[test]
    fn git_diff_erkannt() {
        let inhalt = "diff --git a/foo.py b/foo.py\n--- a/foo.py\n+++ b/foo.py\n@@ -1,3 +1,4 @@\n-old\n+new\n";
        let r = erkennen(inhalt);
        assert_eq!(r.content_typ, ContentTyp::GitDiff);
        assert!(r.konfidenz >= 0.7);
    }

    #[test]
    fn html_doctype_erkannt() {
        let inhalt =
            "<!DOCTYPE html>\n<html>\n<head><title>X</title></head>\n<body><div>hi</div></body>\n</html>";
        let r = erkennen(inhalt);
        assert_eq!(r.content_typ, ContentTyp::Html);
        assert!(r.konfidenz >= 0.7);
    }

    #[test]
    fn search_results_erkannt() {
        let inhalt =
            "src/main.py:42:def process():\nsrc/util.py:13:    return None\nlib/x.py:7:class X:";
        let r = erkennen(inhalt);
        assert_eq!(r.content_typ, ContentTyp::SearchResults);
        assert!(r.konfidenz >= 0.6);
    }

    #[test]
    fn build_output_erkannt() {
        let inhalt = "[INFO] Starte Build\n[ERROR] Kompilierung fehlgeschlagen\n[WARN] Deprecated API\nFAILED test_one\nPASSED test_two\n";
        let r = erkennen(inhalt);
        assert_eq!(r.content_typ, ContentTyp::BuildOutput);
        assert!(r.konfidenz >= 0.5);
    }

    #[test]
    fn rust_code_erkannt() {
        let inhalt = "use std::sync::Arc;\n\n#[derive(Debug)]\npub struct Foo {\n    bar: u32,\n}\n\npub fn baz() -> u32 {\n    42\n}\n\nimpl Foo {\n    pub fn neu() -> Self {\n        Self { bar: 0 }\n    }\n}\n";
        let r = erkennen(inhalt);
        assert_eq!(r.content_typ, ContentTyp::SourceCode);
        assert_eq!(r.metadaten.get("sprache").map(|s| s.as_str()), Some("rust"));
    }

    #[test]
    fn plaintext_fallback() {
        let r = erkennen("Nur ein normaler Text ohne Struktur.");
        assert_eq!(r.content_typ, ContentTyp::PlainText);
        assert_eq!(r.konfidenz, 0.5);
    }

    #[test]
    fn alle_labels_sind_stabil() {
        assert_eq!(ContentTyp::JsonArray.als_label(), "json_array");
        assert_eq!(ContentTyp::SourceCode.als_label(), "source_code");
        assert_eq!(ContentTyp::SearchResults.als_label(), "search");
        assert_eq!(ContentTyp::BuildOutput.als_label(), "build");
        assert_eq!(ContentTyp::GitDiff.als_label(), "diff");
        assert_eq!(ContentTyp::Html.als_label(), "html");
        assert_eq!(ContentTyp::PlainText.als_label(), "text");
    }

    #[test]
    fn path_shape_guard_schliessen_markup_aus() {
        assert!(prefix_sieht_wie_pfad_aus("src/main.rs"));
        assert!(prefix_sieht_wie_pfad_aus("Makefile"));
        assert!(!prefix_sieht_wie_pfad_aus("<current_datetime"));
        assert!(!prefix_sieht_wie_pfad_aus("key=value"));
    }
}
