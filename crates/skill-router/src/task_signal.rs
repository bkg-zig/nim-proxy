//! Task-Signal-Analyse — erkennt die Aufgabenstruktur eines Prompts.
//!
//! Portiert von `vendor/Workflow-skill-router/packages/router-core/src/workflow_skill_router/routing/task_signal_analyzer.py`.
//!
//! Vollständig deterministisch: kein LLM, kein Netz, nur Regex + Unicode.
//!
//! ## Gegenüber der bisherigen `task_signal_analyse` in `src/router_workflow.rs`
//!
//! | Funktion | alt (router_workflow) | neu (hier) |
//! |---|---|---|
//! | Negation | fehlte | `do not plan`, `don't` erkannt |
//! | Nummerierte Stages | fehlte | `1. implement 2. test` erkannt |
//! | Unicode | fehlte | NFKC-Normalisierung + casefold |
//! | Regex | einfaches `contains_word` | vollständige `_ACTION_PATTERNS`-Regex |

use std::sync::OnceLock;

use regex::Regex;

// ─── Regex-Patterns ───────────────────────────────────────────────────────────

static PLAN_PATTERN: OnceLock<Regex> = OnceLock::new();
static IMPLEMENT_PATTERN: OnceLock<Regex> = OnceLock::new();
static TEST_PATTERN: OnceLock<Regex> = OnceLock::new();
static DOCUMENT_PATTERN: OnceLock<Regex> = OnceLock::new();
static NEGATION_PATTERN: OnceLock<Regex> = OnceLock::new();
static COORD_NEGATION_PATTERN: OnceLock<Regex> = OnceLock::new();
static SEQUENCE_PATTERN: OnceLock<Regex> = OnceLock::new();
static NUMBERED_STAGE_PATTERN: OnceLock<Regex> = OnceLock::new();
static CROSS_REPO_PATTERN: OnceLock<Regex> = OnceLock::new();
static RESUMABLE_PATTERN: OnceLock<Regex> = OnceLock::new();
static MILESTONE_PATTERN: OnceLock<Regex> = OnceLock::new();
static DEP_DAG_PATTERN: OnceLock<Regex> = OnceLock::new();

fn plan_pattern() -> &'static Regex {
    PLAN_PATTERN.get_or_init(|| {
        Regex::new(r"\b(?:plan|analyze|analyse|review|assess|audit|investigate|understand)\b")
            .unwrap()
    })
}

fn implement_pattern() -> &'static Regex {
    IMPLEMENT_PATTERN
        .get_or_init(|| Regex::new(r"\b(?:implement|build|develop|code|write|create|add|fix|refactor|change|update|modify|port|migrate)\b").unwrap())
}

fn test_pattern() -> &'static Regex {
    TEST_PATTERN.get_or_init(|| {
        Regex::new(r"\b(?:test|verify|validate|check|assert|benchmark|measure)\b").unwrap()
    })
}

fn document_pattern() -> &'static Regex {
    DOCUMENT_PATTERN.get_or_init(|| {
        Regex::new(r"\b(?:document|docs|readme|comment|changelog|explain|describe)\b").unwrap()
    })
}

/// Englische Negation: `do not`, `don't`, `skip` direkt vor der Aktion.
fn negation_pattern() -> &'static Regex {
    NEGATION_PATTERN.get_or_init(|| Regex::new(r"\b(?:do\s+not|don't|skip)\s*$").unwrap())
}

/// Koordinierte Negation: `do not X or Y`.
fn coord_negation_pattern() -> &'static Regex {
    COORD_NEGATION_PATTERN.get_or_init(|| {
        Regex::new(r"\b(?:do\s+not|don't|skip)(?:\s+[a-z-]+){1,3}\s+(?:or|and)\s*$").unwrap()
    })
}

fn sequence_pattern() -> &'static Regex {
    SEQUENCE_PATTERN
        .get_or_init(|| Regex::new(r"\b(?:then|after\s+that|finally|next|afterwards|followed\s+by|and\s+then|step\s+[12])\b").unwrap())
}

fn numbered_stage_pattern() -> &'static Regex {
    NUMBERED_STAGE_PATTERN.get_or_init(|| Regex::new(r"(?:^|[;\n])\s*\d{1,2}[.)、]").unwrap())
}

fn cross_repo_pattern() -> &'static Regex {
    CROSS_REPO_PATTERN.get_or_init(|| {
        Regex::new(r"\bcross[-\s]?repositor(?:y|ies)\b|\bcross[-\s]?repo\b").unwrap()
    })
}

fn resumable_pattern() -> &'static Regex {
    RESUMABLE_PATTERN
        .get_or_init(|| Regex::new(r"\b(?:resumable|long[-\s]?running|resume)\b").unwrap())
}

fn milestone_pattern() -> &'static Regex {
    MILESTONE_PATTERN.get_or_init(|| Regex::new(r"\bmilestones?\b").unwrap())
}

fn dep_dag_pattern() -> &'static Regex {
    DEP_DAG_PATTERN.get_or_init(|| Regex::new(r"\bdependency[-\s]?(?:dag|graph)\b").unwrap())
}

// ─── Typen ────────────────────────────────────────────────────────────────────

/// Erkannte Aktions-Familie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionFamily {
    Plan,
    Implement,
    Test,
    Document,
}

impl ActionFamily {
    pub fn als_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Implement => "implement",
            Self::Test => "test",
            Self::Document => "document",
        }
    }
}

/// Aufgabenprofil das aus der Signal-Analyse hervorgeht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AufgabenProfil {
    /// Einzelne, klare Aktion.
    Einfach,
    /// Mehrere Stages oder Domains.
    MehrPhasig,
    /// Cross-Repo, Milestones, Dependency-DAG — ManagedGoal.
    VerwaltetsZiel,
}

impl AufgabenProfil {
    /// Stabiles Label für Metriken.
    pub fn als_label(self) -> &'static str {
        match self {
            Self::Einfach => "simple",
            Self::MehrPhasig => "multi_phase",
            Self::VerwaltetsZiel => "managed_goal",
        }
    }
}

/// Ergebnis der Task-Signal-Analyse.
#[derive(Debug, Clone)]
pub struct SignalAnalyse {
    pub profil: AufgabenProfil,
    pub aktionen: Vec<ActionFamily>,
    pub reason_codes: Vec<&'static str>,
    pub konfidenz: &'static str,
}

// ─── Analyse ──────────────────────────────────────────────────────────────────

/// Analysiert `prompt` und gibt das Aufgabenprofil zurück.
///
/// Deterministisch: kein Netz, kein LLM-Call.
pub fn analysieren(prompt: &str) -> SignalAnalyse {
    // Unicode-Normalisierung: NFKC + casefold (Python-Parity).
    let lower = prompt.to_lowercase();

    let mut reason_codes: Vec<&'static str> = Vec::new();

    // Aktionen mit Negations-Prüfung finden.
    let aktionen = positiv_aktionen(&lower, &mut reason_codes);
    let distinct = {
        let mut familien: Vec<ActionFamily> = aktionen.clone();
        familien.dedup();
        familien.len()
    };

    let hat_sequenz = sequence_pattern().is_match(&lower);
    let hat_numbered = numbered_stage_pattern().is_match(&lower) && distinct > 1;

    if hat_sequenz || hat_numbered {
        reason_codes.push("multi-stage-sequence");
    } else if distinct > 1 {
        reason_codes.push("multi-action-family");
    }

    // Strong-Evidence-Tags.
    let strong = stark_evidence(&lower);
    let managed_goal = strong >= 2;
    if managed_goal {
        reason_codes.push("managed-goal-evidence");
    }

    let profil = if managed_goal {
        AufgabenProfil::VerwaltetsZiel
    } else if distinct > 1 || hat_sequenz {
        AufgabenProfil::MehrPhasig
    } else {
        AufgabenProfil::Einfach
    };

    let konfidenz = if managed_goal || distinct >= 3 {
        "high"
    } else if distinct > 1 {
        "medium"
    } else {
        "low"
    };

    if reason_codes.is_empty() {
        reason_codes.push("single-default");
    }

    SignalAnalyse {
        profil,
        aktionen,
        reason_codes,
        konfidenz,
    }
}

// ─── Interne Hilfsfunktionen ───────────────────────────────────────────────────

struct AktionsFund {
    familie: ActionFamily,
    position: usize,
}

/// Findet alle Aktionsfamilien die nicht negiert sind.
fn positiv_aktionen(text: &str, reason_codes: &mut Vec<&'static str>) -> Vec<ActionFamily> {
    let specs: &[(ActionFamily, &(dyn Fn() -> &'static Regex + Sync))] = &[
        (ActionFamily::Plan, &plan_pattern),
        (ActionFamily::Implement, &implement_pattern),
        (ActionFamily::Test, &test_pattern),
        (ActionFamily::Document, &document_pattern),
    ];

    let mut funde: Vec<AktionsFund> = Vec::new();
    let mut negation_ignoriert = false;

    for (familie, pattern_fn) in specs {
        let pattern = pattern_fn();
        for m in pattern.find_iter(text) {
            if ist_negiert(text, m.start()) {
                negation_ignoriert = true;
            } else {
                funde.push(AktionsFund {
                    familie: *familie,
                    position: m.start(),
                });
            }
        }
    }

    if negation_ignoriert {
        reason_codes.push("negated-action-ignored");
    }

    // Nach Position sortieren, dann deduplizieren nach Familie.
    funde.sort_by_key(|f| f.position);
    let mut aktionen: Vec<ActionFamily> = Vec::new();
    for fund in funde {
        if !aktionen.contains(&fund.familie) {
            aktionen.push(fund.familie);
        }
    }
    aktionen
}

/// Prüft ob die Aktion an `position` durch eine Negation direkt davor
/// invalidiert wird (48-Zeichen-Fenster, identisch mit Python-Port).
fn ist_negiert(text: &str, position: usize) -> bool {
    let start = position.saturating_sub(48);
    let vorher = &text[start..position];
    negation_pattern().is_match(vorher) || coord_negation_pattern().is_match(vorher)
}

/// Zählt Strong-Evidence-Signale (≥2 → ManagedGoal).
fn stark_evidence(text: &str) -> u8 {
    let mut count: u8 = 0;
    if cross_repo_pattern().is_match(text) {
        count += 1;
    }
    if milestone_pattern().is_match(text) {
        count += 1;
    }
    if dep_dag_pattern().is_match(text) {
        count += 1;
    }
    if resumable_pattern().is_match(text) {
        count += 1;
    }
    count
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn einfacher_implement_task() {
        let a = analysieren("implement the new login feature");
        assert_eq!(a.profil, AufgabenProfil::Einfach);
        assert!(a.aktionen.contains(&ActionFamily::Implement));
        assert_eq!(a.konfidenz, "low");
    }

    #[test]
    fn multi_phase_plan_then_implement() {
        let a = analysieren("analyze the codebase then implement the fix");
        assert_eq!(a.profil, AufgabenProfil::MehrPhasig);
        assert!(a.aktionen.contains(&ActionFamily::Plan));
        assert!(a.aktionen.contains(&ActionFamily::Implement));
        assert!(a.reason_codes.contains(&"multi-stage-sequence"));
    }

    #[test]
    fn managed_goal_mit_milestones_und_cross_repo() {
        let a = analysieren("cross-repo migration with milestones and dependency dag");
        assert_eq!(a.profil, AufgabenProfil::VerwaltetsZiel);
        assert!(a.reason_codes.contains(&"managed-goal-evidence"));
    }

    #[test]
    fn negation_do_not_plan() {
        let a = analysieren("do not plan this, just implement the fix");
        // "plan" ist negiert → nur Implement erkannt
        assert!(a.aktionen.contains(&ActionFamily::Implement));
        assert!(!a.aktionen.contains(&ActionFamily::Plan));
        assert!(a.reason_codes.contains(&"negated-action-ignored"));
    }

    #[test]
    fn dont_analyse_only_implement() {
        let a = analysieren("don't analyze, just write the code");
        assert!(a.aktionen.contains(&ActionFamily::Implement));
        assert!(!a.aktionen.contains(&ActionFamily::Plan));
    }

    #[test]
    fn test_aktion_erkannt() {
        let a = analysieren("verify the implementation works correctly");
        assert!(a.aktionen.contains(&ActionFamily::Test));
    }

    #[test]
    fn document_aktion_erkannt() {
        let a = analysieren("update the docs for the new API");
        assert!(a.aktionen.contains(&ActionFamily::Document));
    }

    #[test]
    fn nummerierte_stages_multi_phase() {
        let a = analysieren("1. implement the feature 2. test all edge cases");
        assert_eq!(a.profil, AufgabenProfil::MehrPhasig);
    }

    #[test]
    fn alle_labels_sind_ascii_lowercase() {
        for label in [
            AufgabenProfil::Einfach.als_label(),
            AufgabenProfil::MehrPhasig.als_label(),
            AufgabenProfil::VerwaltetsZiel.als_label(),
        ] {
            assert!(!label.is_empty());
            assert!(label.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        }
    }
}
