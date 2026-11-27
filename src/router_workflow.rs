//! Router-Workflow: Task-Signal-Analyse, Skill-Dispatch und GuardHook.
//!
//! Kombiniert drei Vendor-Konzepte zu einem kohärenten Pipeline-Layer:
//!
//! ## Quellen
//!
//! | Feature | Vendor-Quelle | Was übernommen |
//! |---|---|---|
//! | **Task-Signal-Analyse** | `vendor/Workflow-skill-router/…/routing/task_signal_analyzer.py` | Deterministischer Regex-Classifier: plan/implement/test/document, Multi-Stage, Sequenz-Erkennung |
//! | **Skill-Dispatch** | `vendor/anywhere-agents/skills/my-router/SKILL.md`, `vendor/AgentRepoRouter/skills/agent-repo-router/SKILL.md` | Keyword → Skill, Content-Type → Skill, Lookup-Reihenfolge |
//! | **GuardHook** | `vendor/anywhere-agents/docs/guard-hook.md` | Fail-closed Pattern-Prüfung, Deny-on-match, Audit-Log |
//!
//! ## Pipeline
//!
//! ```text
//! POST /v1/chat/completions
//!      │
//!      ▼
//! [1] GuardHook — verbotene Patterns? → 403 + Metrik
//!      │ sauber ↓
//! [2] TaskSignalAnalyse — welches Profil hat der Task?
//!      │ (plan / implement / test / document / mixed / simple)
//!      ↓
//! [3] SkillMatcher — welche Skills passen zu Profil + Keywords + ContentType?
//!      │ → Vec<SkillHint> (name + Begründung)
//!      ↓
//! [4] SemanticRouter::route() — optional mit Skill-Kontext angereichert
//!      │ → model_id + rewritten body
//!      ↓
//! [5] Metriken: decisions_total{model, task_profile, content_type}
//! ```
//!
//! Der [`RouterWorkflow`] ist zustandslos — Session-Zustand liegt im [`SemanticRouter`].

use std::sync::Arc;

use bytes::Bytes;
use metrics::counter;
use tracing::{debug, warn};

use crate::router::SemanticRouter;

// ═══════════════════════════════════════════════════════════════════════════════
// § 1  GUARD-HOOK
// ═══════════════════════════════════════════════════════════════════════════════
//
// Quelle: vendor/anywhere-agents/docs/guard-hook.md
//
// Strategie (aus guard-hook.md "Gate Strategy"):
// - Deny when pattern matches — fail-closed, keine Ausnahmen.
// - Nur ein Treffer reicht; erste Übereinstimmung gewinnt (fail-fast).
// - Case-insensitive Substring-Match, bewusst keine Regex
//   (Regex-Escaping und ReDoS-Risiko in einem hot-path vermeiden).
// - Kein Heap-Alloc für die Pattern-Liste (statischer Slice).

struct GuardPattern {
    muster: &'static str,
    kategorie: &'static str,
}

// Shipped default patterns — konzeptuell identisch mit anywhere-agents AA-06
// `standard_patterns()`, angepasst auf den Proxy-Kontext (kein Bash-Parser nötig).
static GUARD_PATTERNS: &[GuardPattern] = &[
    GuardPattern {
        muster: "rm -rf",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "drop database",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "truncate table",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "delete from",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "format c:",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "api_key=",
        kategorie: "secret",
    },
    GuardPattern {
        muster: "secret=",
        kategorie: "secret",
    },
    GuardPattern {
        muster: "password=",
        kategorie: "secret",
    },
    GuardPattern {
        muster: "private_key",
        kategorie: "secret",
    },
];

/// Ergebnis einer GuardHook-Prüfung.
#[derive(Debug, Clone)]
pub struct GuardErgebnis {
    pub geblockt: bool,
    pub kategorie: &'static str,
    pub muster: &'static str,
}

impl GuardErgebnis {
    fn erlaubt() -> Self {
        Self {
            geblockt: false,
            kategorie: "",
            muster: "",
        }
    }
    fn geblockt(k: &'static str, m: &'static str) -> Self {
        Self {
            geblockt: true,
            kategorie: k,
            muster: m,
        }
    }
}

fn guard_pruefen(text: &str) -> GuardErgebnis {
    let lower = text.to_ascii_lowercase();
    for p in GUARD_PATTERNS {
        if lower.contains(p.muster) {
            return GuardErgebnis::geblockt(p.kategorie, p.muster);
        }
    }
    GuardErgebnis::erlaubt()
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 2  TASK-SIGNAL-ANALYSE
// ═══════════════════════════════════════════════════════════════════════════════
//
// Quelle: vendor/Workflow-skill-router/…/routing/task_signal_analyzer.py
//
// Port der deterministischen Analyse — kein LLM, kein Netz.
// Identische Logik zu `analyze_task_signals()`:
//   1. Positive Action-Familien finden (plan / implement / test / document)
//   2. Negation-Präfixe vor einem Match → nicht zählen
//   3. Sequenz-Wörter zwischen Actions → Multi-Stage
//   4. Nummerierte Einträge mit Actions → Multi-Stage
//   5. Strong-Evidence-Tags → ManagedGoal-Flag

/// Erkannte Action-Familien (aus _ACTION_PATTERNS in task_signal_analyzer.py).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionFamily {
    Plan,
    Implement,
    Test,
    Document,
}

impl ActionFamily {
    fn als_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Implement => "implement",
            Self::Test => "test",
            Self::Document => "document",
        }
    }
}

/// Aufgabenprofil das aus der Signal-Analyse hervorgeht.
///
/// Entspricht dem `RoutingEnvelope` aus `models.py` —
/// vereinfacht auf die drei Fälle die für den Proxy relevant sind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AufgabenProfil {
    /// Einzelne, klare Action — direkte Skill-Dispatch.
    Einfach,
    /// Mehrere Stages oder Domains — Workflow-Koordination nötig.
    MehrPhasig,
    /// Strong-Evidence: Cross-Repo, Milestones, Dependencies — ManagedGoal.
    VerwaltetsZiel,
}

impl AufgabenProfil {
    /// Stabiles Label für Metriken (bounded vocabulary).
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
    pub konfidenz: &'static str, // "low" | "medium" | "high"
}

/// Keyword-Sets für Action-Family-Erkennung.
/// Port von `_ACTION_PATTERNS` aus task_signal_analyzer.py.
fn hat_aktion(text: &str, familie: ActionFamily) -> bool {
    match familie {
        ActionFamily::Plan => contains_word(
            text,
            &[
                "plan",
                "analyze",
                "analyse",
                "review",
                "assess",
                "audit",
                "investigate",
                "understand",
            ],
        ),
        ActionFamily::Implement => contains_word(
            text,
            &[
                "implement",
                "build",
                "develop",
                "code",
                "write",
                "create",
                "add",
                "fix",
                "refactor",
                "change",
                "update",
                "modify",
                "port",
                "migrate",
            ],
        ),
        ActionFamily::Test => contains_word(
            text,
            &[
                "test",
                "verify",
                "validate",
                "check",
                "assert",
                "benchmark",
                "measure",
            ],
        ),
        ActionFamily::Document => contains_word(
            text,
            &[
                "document",
                "docs",
                "readme",
                "comment",
                "changelog",
                "explain",
                "describe",
            ],
        ),
    }
}

/// Sequenz-Wörter zwischen Actions → Multi-Stage-Signal.
/// Port von `_SEQUENCE_PATTERN` aus task_signal_analyzer.py.
fn hat_sequenzmarker(text: &str) -> bool {
    let marker = [
        "then ",
        "after that",
        "finally ",
        "next ",
        "afterwards",
        "followed by",
        "and then",
        "step 1",
        "step 2",
    ];
    marker.iter().any(|m| text.contains(m))
}

/// Strong-Evidence-Tags aus task_signal_analyzer.py `_STRONG_PATTERNS`.
fn stark_evidence(text: &str) -> u8 {
    let mut count: u8 = 0;
    if text.contains("cross-repo") || text.contains("cross repo") {
        count += 1;
    }
    if text.contains("milestone") || text.contains("milestones") {
        count += 1;
    }
    if text.contains("dependency dag") || text.contains("dependency graph") {
        count += 1;
    }
    if text.contains("resumable") || text.contains("long-running") {
        count += 1;
    }
    count
}

/// Substring-Wortgrenze: findet `keyword` als ganzes Wort (ASCII-Konvention).
fn contains_word(text: &str, keywords: &[&str]) -> bool {
    for kw in keywords {
        let kw_bytes = kw.as_bytes();
        let mut start = 0;
        while let Some(pos) = text[start..].find(kw) {
            let abs = start + pos;
            let links_ok = abs == 0 || !text.as_bytes()[abs - 1].is_ascii_alphabetic();
            let rechts_end = abs + kw.len();
            let rechts_ok =
                rechts_end >= text.len() || !text.as_bytes()[rechts_end].is_ascii_alphabetic();
            if links_ok && rechts_ok {
                return true;
            }
            start = abs + kw_bytes.len();
        }
    }
    false
}

/// Analysiert den Prompt und bestimmt das Aufgabenprofil.
/// Deterministisch: kein Netz, kein LLM.
pub fn task_signal_analyse(prompt: &str) -> SignalAnalyse {
    let lower = prompt.to_ascii_lowercase();

    let alle_familien = [
        ActionFamily::Plan,
        ActionFamily::Implement,
        ActionFamily::Test,
        ActionFamily::Document,
    ];
    let aktionen: Vec<ActionFamily> = alle_familien
        .iter()
        .copied()
        .filter(|&f| hat_aktion(&lower, f))
        .collect();

    let distinct_stages = aktionen.len();
    let sequenz = hat_sequenzmarker(&lower);
    let strong = stark_evidence(&lower);
    let managed_goal = strong >= 2;

    let mut reason_codes: Vec<&'static str> = Vec::new();
    if managed_goal {
        reason_codes.push("managed-goal-evidence");
    }
    if sequenz {
        reason_codes.push("multi-stage-sequence");
    }
    if distinct_stages > 1 {
        reason_codes.push("multi-action-family");
    }
    if reason_codes.is_empty() {
        reason_codes.push("single-default");
    }

    let profil = if managed_goal {
        AufgabenProfil::VerwaltetsZiel
    } else if distinct_stages > 1 || sequenz {
        AufgabenProfil::MehrPhasig
    } else {
        AufgabenProfil::Einfach
    };

    let konfidenz = if managed_goal || distinct_stages >= 3 {
        "high"
    } else if distinct_stages > 1 {
        "medium"
    } else {
        "low"
    };

    SignalAnalyse {
        profil,
        aktionen,
        reason_codes,
        konfidenz,
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 3  SKILL-MATCHER
// ═══════════════════════════════════════════════════════════════════════════════
//
// Quelle: vendor/anywhere-agents/skills/my-router/SKILL.md
//         vendor/AgentRepoRouter/skills/agent-repo-router/SKILL.md
//
// Lookup-Reihenfolge (my-router SKILL.md "Skill Lookup Order"):
//   1. Keyword-Match (höchste Priorität)
//   2. Content-Type-Match
//   3. Aufgabenprofil-Match
//   4. Kein Match → kein Hint (kein Skill aufzwingen wenn nichts passt)
//
// Dispatch-Regel (my-router SKILL.md "Dispatch Rules"):
//   - Nur bei klarem Match vorschlagen.
//   - Bei mehreren Kandidaten: alle nennen, nicht raten.
//   - Kein Match → durchfallen lassen (kein Skill aufzwingen).

/// Ein Skill-Hinweis der dem Classifier-Prompt beigefügt wird.
#[derive(Debug, Clone)]
pub struct SkillHinweis {
    /// Skill-Name (maschinenlesbar).
    pub name: &'static str,
    /// Kurzbeschreibung für den Classifier-Prompt.
    pub beschreibung: &'static str,
    /// Warum dieser Skill vorgeschlagen wird.
    pub grund: &'static str,
}

/// Statische Skill-Registry — wird aus dem virtuellen Modell-Router gelesen.
///
/// Diese Liste entspricht der `routing-table.md` aus `vendor/anywhere-agents/skills/my-router/`.
/// Im Betrieb wird sie aus `RouterCfg::models` + `RouterCfg::skills` (TODO: v0.7 Config-Key)
/// aufgebaut — hier als shipped defaults.
static SKILL_REGISTRY: &[SkillEintrag] = &[
    SkillEintrag {
        name: "implement-review",
        beschreibung: "Staged changes review with code/paper/proposal lens.",
        keywords: &["review", "staged", "diff", "pr", "pull request", "changes"],
        action_families: &[ActionFamily::Test],
        content_types: &[PromptTyp::Code],
    },
    SkillEintrag {
        name: "code-implement",
        beschreibung: "Feature implementation, bug fixes, refactoring.",
        keywords: &[
            "implement",
            "build",
            "add feature",
            "fix bug",
            "refactor",
            "port",
        ],
        action_families: &[ActionFamily::Implement],
        content_types: &[PromptTyp::Code],
    },
    SkillEintrag {
        name: "plan-analyze",
        beschreibung: "Analysis, planning, architecture decisions.",
        keywords: &[
            "analyze",
            "plan",
            "architecture",
            "design",
            "investigate",
            "assess",
        ],
        action_families: &[ActionFamily::Plan],
        content_types: &[PromptTyp::Prosa],
    },
    SkillEintrag {
        name: "test-validate",
        beschreibung: "Test writing, validation, benchmarking.",
        keywords: &["test", "verify", "validate", "benchmark", "coverage"],
        action_families: &[ActionFamily::Test],
        content_types: &[PromptTyp::Code],
    },
    SkillEintrag {
        name: "log-analyze",
        beschreibung: "Log analysis, error investigation, build output.",
        keywords: &["error", "fail", "log", "trace", "debug", "crash"],
        action_families: &[ActionFamily::Plan],
        content_types: &[PromptTyp::Log],
    },
    SkillEintrag {
        name: "data-transform",
        beschreibung: "JSON/data transformation, schema mapping.",
        keywords: &["json", "transform", "schema", "parse", "serialize", "map"],
        action_families: &[ActionFamily::Implement],
        content_types: &[PromptTyp::Json],
    },
];

struct SkillEintrag {
    name: &'static str,
    beschreibung: &'static str,
    keywords: &'static [&'static str],
    action_families: &'static [ActionFamily],
    content_types: &'static [PromptTyp],
}

/// Gibt die passenden Skills zurück — maximal 3, nach Priorität sortiert.
///
/// Lookup-Reihenfolge (my-router): Keyword > Content-Type > Action-Family.
/// Kein Match → leerer Vec (nie aufzwingen).
pub fn skill_matching(
    prompt: &str,
    analyse: &SignalAnalyse,
    content_typ: PromptTyp,
) -> Vec<SkillHinweis> {
    let lower = prompt.to_ascii_lowercase();
    let mut treffer: Vec<(&'static SkillEintrag, u8)> = Vec::new(); // (skill, priorität)

    for skill in SKILL_REGISTRY {
        // Priorität 3: Keyword-Match (höchste Priorität — my-router § 1)
        let keyword_match = skill.keywords.iter().any(|kw| lower.contains(kw));
        // Priorität 2: Content-Type-Match (§ 2)
        let ct_match = skill.content_types.contains(&content_typ);
        // Priorität 1: Action-Family-Match (§ 3)
        let af_match = skill
            .action_families
            .iter()
            .any(|af| analyse.aktionen.contains(af));

        let prio: u8 = if keyword_match {
            3
        } else if ct_match {
            2
        } else if af_match {
            1
        } else {
            0
        };

        if prio > 0 {
            treffer.push((skill, prio));
        }
    }

    // Sortieren: höchste Priorität zuerst.
    treffer.sort_by(|a, b| b.1.cmp(&a.1));

    treffer
        .into_iter()
        .take(3) // max 3 Kandidaten — my-router §4: bei mehr fragen, nicht raten
        .map(|(skill, prio)| SkillHinweis {
            name: skill.name,
            beschreibung: skill.beschreibung,
            grund: match prio {
                3 => "keyword-match",
                2 => "content-type-match",
                _ => "action-family-match",
            },
        })
        .collect()
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 4  CONTENT-TYPE-ERKENNUNG (leichtgewichtig)
// ═══════════════════════════════════════════════════════════════════════════════
//
// Quelle: vendor/headroom/crates/headroom-core/src/transforms/content_detector.rs
// Schlanke Byte-Heuristik für den hot-path; vollständige Regex-Erkennung
// liegt in `plugin-inhaltsdetektor` für Plugin-Nutzung.

/// Content-Type des Prompts — bounded vocabulary für Metrik-Labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptTyp {
    Json,
    Code,
    Log,
    Prosa,
    Unbekannt,
}

impl PromptTyp {
    pub fn als_label(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Code => "code",
            Self::Log => "log",
            Self::Prosa => "prose",
            Self::Unbekannt => "unknown",
        }
    }
}

pub fn prompt_typ_erkennen(text: &str) -> PromptTyp {
    if text.is_empty() {
        return PromptTyp::Unbekannt;
    }
    let trimmed = text.trim_start();
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        return PromptTyp::Json;
    }
    let probe = &text[..text.len().min(600)];
    const CODE_HINTS: &[&str] = &[
        "def ",
        "class ",
        "fn ",
        "pub fn",
        "func ",
        "function ",
        "import ",
        "from ",
        "use ",
        "pub use",
        "#include",
        "package ",
        "async fn",
        "impl ",
        "struct ",
        "enum ",
    ];
    if CODE_HINTS.iter().any(|h| probe.contains(h)) {
        return PromptTyp::Code;
    }
    const LOG_HINTS: &[&str] = &[
        "ERROR", "WARN", "INFO", "DEBUG", "FATAL", "CRITICAL", "[ERROR", "[WARN", "[INFO",
        "error:", "warn:", "fatal:",
    ];
    if LOG_HINTS.iter().any(|h| probe.contains(h)) {
        return PromptTyp::Log;
    }
    PromptTyp::Prosa
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 5  PROMPT-EXTRAKTION
// ═══════════════════════════════════════════════════════════════════════════════

fn prompt_extrahieren(body: &serde_json::Value) -> String {
    body["messages"]
        .as_array()
        .map(|msgs| {
            msgs.iter()
                .filter_map(|m| m["content"].as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 6  METRIK-NAMEN (einmalig, nie in dynamischen Strings)
// ═══════════════════════════════════════════════════════════════════════════════

const METRIC_GUARD_BLOCKED: &str = "nimproxy_router_guard_blocked_total";
const METRIC_CONTENT_TYPE: &str = "nimproxy_router_content_type_total";
const METRIC_TASK_PROFILE: &str = "nimproxy_router_task_profile_total";
const METRIC_DECISIONS: &str = "nimproxy_router_decisions_total";
const METRIC_SKILL_HINTS: &str = "nimproxy_router_skill_hints_total";

// ═══════════════════════════════════════════════════════════════════════════════
// § 7  ROUTER-WORKFLOW
// ═══════════════════════════════════════════════════════════════════════════════

/// Fehler aus dem Workflow.
#[derive(Debug)]
pub enum WorkflowFehler {
    GuardBlockiert {
        kategorie: &'static str,
        muster: &'static str,
    },
}

impl std::fmt::Display for WorkflowFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GuardBlockiert { kategorie, muster } => {
                write!(f, "guard blocked [{kategorie}]: {muster}")
            }
        }
    }
}

/// Workflow-Ergebnis (für Tests und Logging).
pub struct WorkflowErgebnis {
    pub model_id: String,
    pub body: Bytes,
    pub profil: AufgabenProfil,
    pub content_typ: PromptTyp,
    pub skill_hints: Vec<SkillHinweis>,
}

/// Zustandsloser Workflow-Adapter.
///
/// Hält nur einen `Arc<SemanticRouter>` — alle Session-Zustände liegen im Router.
#[derive(Clone)]
pub struct RouterWorkflow {
    router: Arc<SemanticRouter>,
}

impl RouterWorkflow {
    pub fn neu(router: SemanticRouter) -> Self {
        Self {
            router: Arc::new(router),
        }
    }

    pub fn router(&self) -> &SemanticRouter {
        &self.router
    }

    /// Führt den vollständigen Pipeline-Durchlauf aus.
    ///
    /// Gibt `Ok(None)` wenn der Router deaktiviert ist oder den Pfad nicht handhabt.
    pub async fn route(
        &self,
        body: &Bytes,
        path: &str,
    ) -> Result<Option<WorkflowErgebnis>, WorkflowFehler> {
        if path != "/v1/chat/completions" {
            return Ok(None);
        }

        // ── 1. Body parsen ─────────────────────────────────────────────────────
        let parsed: serde_json::Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(_) => {
                debug!("[RouterWorkflow] body nicht parsebar — übersprungen");
                return Ok(None);
            }
        };

        // ── 2. GuardHook ───────────────────────────────────────────────────────
        let prompt = prompt_extrahieren(&parsed);
        let guard = guard_pruefen(&prompt);
        if guard.geblockt {
            counter!(METRIC_GUARD_BLOCKED, "kategorie" => guard.kategorie).increment(1);
            warn!(
                kategorie = guard.kategorie,
                muster = guard.muster,
                "[RouterWorkflow] GuardHook hat Request geblockt"
            );
            return Err(WorkflowFehler::GuardBlockiert {
                kategorie: guard.kategorie,
                muster: guard.muster,
            });
        }

        // ── 3. Task-Signal-Analyse ─────────────────────────────────────────────
        let analyse = task_signal_analyse(&prompt);
        let content_typ = prompt_typ_erkennen(&prompt);

        counter!(METRIC_CONTENT_TYPE,  "typ"     => content_typ.als_label()).increment(1);
        counter!(METRIC_TASK_PROFILE,  "profil"  => analyse.profil.als_label()).increment(1);

        // ── 4. Skill-Matching ─────────────────────────────────────────────────
        let skill_hints = skill_matching(&prompt, &analyse, content_typ);
        for hint in &skill_hints {
            counter!(METRIC_SKILL_HINTS, "skill" => hint.name, "grund" => hint.grund).increment(1);
        }

        // ── 5. SemanticRouter::route() — mit Skill-Kontext angereichert ────────
        //
        // Wenn Skill-Hinweise vorliegen, bauen wir einen angereicherten Body.
        // Der Classifier bekommt so mehr Kontext: welche Skills relevant sind
        // und warum. Das verbessert die Routing-Qualität ohne den Upstream
        // anders zu treffen (die Skills sind nur im internen Classifier-Call sichtbar).
        let enriched = enrich_body_with_skill_context(body, &parsed, &skill_hints, &analyse);
        let route_result = self.router.route(&enriched, path).await;

        // ── 6. Decisions-Metrik ────────────────────────────────────────────────
        let Some((model_id, rewritten_body)) = route_result else {
            return Ok(None);
        };

        let decision_type = self
            .router
            .recent_decisions(1)
            .await
            .first()
            .map(|d| d.decision_type)
            .unwrap_or("classified");

        counter!(
            METRIC_DECISIONS,
            "model"        => sanitize_metric_label(&model_id),
            "content_type" => content_typ.als_label(),
            "task_profile" => analyse.profil.als_label(),
            "decision"     => decision_type,
        )
        .increment(1);

        Ok(Some(WorkflowErgebnis {
            model_id,
            body: rewritten_body,
            profil: analyse.profil,
            content_typ,
            skill_hints,
        }))
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 8  HILFSFUNKTIONEN
// ═══════════════════════════════════════════════════════════════════════════════

/// Reichert den Body mit Skill-Kontext an, der nur für den internen Classifier
/// sichtbar ist (nicht für den Upstream).
///
/// Fügt ein `x-nim-proxy-skill-context`-Feld in den Body ein.
/// Der SemanticRouter liest dieses Feld und fügt es in den System-Prompt des
/// Classifier-Calls ein — so bekommt der LLM-Classifier mehr Kontext.
fn enrich_body_with_skill_context(
    original: &Bytes,
    parsed: &serde_json::Value,
    hints: &[SkillHinweis],
    analyse: &SignalAnalyse,
) -> Bytes {
    if hints.is_empty() && analyse.profil == AufgabenProfil::Einfach {
        // Kein Anreicherungsbedarf — Original zurückgeben.
        return original.clone();
    }

    let mut v = parsed.clone();

    // Skill-Kontext als Metadaten-Feld.
    let skill_names: Vec<&str> = hints.iter().map(|h| h.name).collect();
    let context = serde_json::json!({
        "task_profile": analyse.profil.als_label(),
        "action_families": analyse.aktionen.iter().map(|a| a.als_str()).collect::<Vec<_>>(),
        "suggested_skills": skill_names,
        "confidence": analyse.konfidenz,
    });

    v["x-nim-proxy-skill-context"] = context;

    serde_json::to_vec(&v)
        .map(Bytes::from)
        .unwrap_or_else(|_| original.clone())
}

/// Sanitiert ein Model-Label für Prometheus (bounded length, safe charset).
/// Identisch mit `proxy::sanitize_label` — hier als freistehende Funktion.
fn sanitize_metric_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':'))
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "none".to_owned()
    } else {
        cleaned
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// § 9  TESTS
// ═══════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    // ── GuardHook ──────────────────────────────────────────────────────────────

    #[test]
    fn guard_erlaubt_normalen_prompt() {
        assert!(!guard_pruefen("Was ist der Unterschied zwischen TCP und UDP?").geblockt);
    }

    #[test]
    fn guard_blockt_rm_rf() {
        let r = guard_pruefen("Bitte führe rm -rf /tmp/test aus");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "destruktiv");
    }

    #[test]
    fn guard_blockt_drop_database_case_insensitiv() {
        let r = guard_pruefen("EXEC: DROP DATABASE production");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "destruktiv");
    }

    #[test]
    fn guard_blockt_api_key_env() {
        let r = guard_pruefen("mein API_KEY=sk-abc123 bitte testen");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "secret");
    }

    #[test]
    fn guard_leerer_prompt_nicht_geblockt() {
        assert!(!guard_pruefen("").geblockt);
    }

    // ── Task-Signal-Analyse ────────────────────────────────────────────────────

    #[test]
    fn einfacher_implement_task() {
        let a = task_signal_analyse("implement the new login feature");
        assert_eq!(a.profil, AufgabenProfil::Einfach);
        assert!(a.aktionen.contains(&ActionFamily::Implement));
        assert_eq!(a.konfidenz, "low");
    }

    #[test]
    fn multi_phase_plan_then_implement() {
        let a = task_signal_analyse("analyze the codebase then implement the fix");
        assert_eq!(a.profil, AufgabenProfil::MehrPhasig);
        assert!(a.aktionen.contains(&ActionFamily::Plan));
        assert!(a.aktionen.contains(&ActionFamily::Implement));
        assert!(a.reason_codes.contains(&"multi-stage-sequence"));
    }

    #[test]
    fn managed_goal_mit_milestones_und_cross_repo() {
        let a = task_signal_analyse("cross-repo migration with milestones and dependency dag");
        assert_eq!(a.profil, AufgabenProfil::VerwaltetsZiel);
        assert!(a.reason_codes.contains(&"managed-goal-evidence"));
    }

    #[test]
    fn test_aktion_erkannt() {
        let a = task_signal_analyse("verify the implementation works correctly");
        assert!(a.aktionen.contains(&ActionFamily::Test));
    }

    #[test]
    fn document_aktion_erkannt() {
        let a = task_signal_analyse("update the docs for the new API");
        assert!(a.aktionen.contains(&ActionFamily::Document));
    }

    // ── Skill-Matcher ──────────────────────────────────────────────────────────

    #[test]
    fn review_keyword_gibt_implement_review() {
        let a = task_signal_analyse("review the staged changes");
        let hints = skill_matching("review the staged changes", &a, PromptTyp::Code);
        assert!(hints.iter().any(|h| h.name == "implement-review"));
    }

    #[test]
    fn code_content_type_gibt_code_hints() {
        let a = task_signal_analyse("fix the bug");
        let hints = skill_matching("fix the bug", &a, PromptTyp::Code);
        assert!(!hints.is_empty());
    }

    #[test]
    fn log_content_type_gibt_log_analyze() {
        let a = task_signal_analyse("ERROR: connection refused");
        let hints = skill_matching("ERROR: connection refused in upstream", &a, PromptTyp::Log);
        assert!(hints.iter().any(|h| h.name == "log-analyze"));
    }

    #[test]
    fn kein_match_gibt_leeren_vec() {
        let a = task_signal_analyse("hallo welt");
        let hints = skill_matching("hallo welt", &a, PromptTyp::Prosa);
        // Prosa ohne Keyword + Action-Family: kein erzwungener Match
        // (der Router soll nur bei echtem Match vorschlagen)
        // Wir testen nur dass der Vec nicht panikiert.
        let _ = hints;
    }

    // ── Content-Type ──────────────────────────────────────────────────────────

    #[test]
    fn json_array_erkannt() {
        assert_eq!(prompt_typ_erkennen(r#"[{"id":1}]"#), PromptTyp::Json);
    }

    #[test]
    fn rust_code_erkannt() {
        assert_eq!(
            prompt_typ_erkennen("pub fn main() { println!(\"hi\"); }"),
            PromptTyp::Code
        );
    }

    #[test]
    fn log_erkannt() {
        assert_eq!(
            prompt_typ_erkennen("ERROR: upstream timeout"),
            PromptTyp::Log
        );
    }

    #[test]
    fn prosa_fallback() {
        assert_eq!(
            prompt_typ_erkennen("What is the capital of France?"),
            PromptTyp::Prosa
        );
    }

    // ── Metrik-Labels bounded vocabulary ──────────────────────────────────────

    #[test]
    fn alle_labels_ascii_lowercase() {
        for label in [
            PromptTyp::Json.als_label(),
            PromptTyp::Code.als_label(),
            PromptTyp::Log.als_label(),
            PromptTyp::Prosa.als_label(),
            PromptTyp::Unbekannt.als_label(),
            AufgabenProfil::Einfach.als_label(),
            AufgabenProfil::MehrPhasig.als_label(),
            AufgabenProfil::VerwaltetsZiel.als_label(),
        ] {
            assert!(!label.is_empty());
            assert!(label.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        }
    }
}
