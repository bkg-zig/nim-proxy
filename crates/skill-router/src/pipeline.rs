//! Skill-Router-Pipeline — alle Stufen verdrahtet.
//!
//! Quellen:
//! - `vendor/AIForge/server/src/aiforge/recommender/pipeline.py` — Recommend-Pipeline
//! - `vendor/anywhere-agents/docs/skills/my-router.md` — Dispatch-Regeln
//! - `vendor/AgentRepoRouter/skills/agent-repo-router/SKILL.md` — Lookup-Reihenfolge
//! - `vendor/Workflow-skill-router/` — Task-Signal-Integration
//!
//! ## Pipeline-Schritte
//!
//! ```text
//! [1] CCR-Cache-Prüfung (SHA-256 des Prompts) → bei Treffer: direkt zurück
//! [2] GuardHook → bei Pattern-Match: Err(GuardBlockiert)
//! [3] ContentDetector → PromptTyp + Konfidenz
//! [4] KeywordDetector → Wichtigkeits-Signal (erste Zeile)
//! [5] TaskSignalAnalyse → AufgabenProfil + Aktionen
//! [6] Keyword-Extraktion aus Aktionen + Content-Typ
//! [7] SkillIndex::lookup → Vec<SkillTreffer> (max 3)
//! [8] PromptEnhancer::anreichern → verbesserter Prompt (nur wenn Hints vorhanden)
//! [9] Ergebnis bauen + in CCR cachen + Metriken
//! ```
//!
//! ## Dispatch-Regeln (AgentRepoRouter-Logik)
//!
//! - Keyword-Match → höchste Priorität
//! - Content-Type-Match → mittlere Priorität
//! - Action-Family-Match → niedrigste Priorität
//! - Kein Match → leere Hints (nie aufzwingen)
//! - Max 3 Kandidaten

use std::sync::Arc;

use metrics::counter;

use crate::{
    ccr::{ccr_schluessel, CcrStore, InMemoryCcrStore},
    content_detector::{erkennen as content_erkennen, ContentTyp},
    guard::guard_pruefen,
    keyword::{ImportanceKontext, KeywordDetector},
    prompt_enhancer::EnhancementEngine,
    skill_index::{SkillIndex, SkillTreffer},
    task_signal::{analysieren as signal_analysieren, ActionFamily, AufgabenProfil, SignalAnalyse},
};

// ─── Metriken ──────────────────────────────────────────────────────────────────

const METRIC_GUARD_BLOCKED: &str = "nimproxy_skillrouter_guard_blocked_total";
const METRIC_CONTENT_TYPE: &str = "nimproxy_skillrouter_content_type_total";
const METRIC_TASK_PROFILE: &str = "nimproxy_skillrouter_task_profile_total";
const METRIC_SKILL_HINTS: &str = "nimproxy_skillrouter_skill_hints_total";
const METRIC_CCR_HIT: &str = "nimproxy_skillrouter_ccr_hit_total";
const METRIC_REQUESTS: &str = "nimproxy_skillrouter_requests_total";

// ─── Öffentliche Typen ────────────────────────────────────────────────────────

/// Fehler aus der Pipeline.
#[derive(Debug)]
pub enum PipelineFehler {
    /// GuardHook hat den Request blockiert.
    GuardBlockiert {
        kategorie: &'static str,
        muster: &'static str,
    },
}

impl std::fmt::Display for PipelineFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GuardBlockiert { kategorie, muster } => {
                write!(f, "Guard blockiert [{kategorie}]: {muster}")
            }
        }
    }
}

/// Vollständiges Pipeline-Ergebnis.
#[derive(Debug, Clone)]
pub struct PipelineErgebnis {
    /// Skill-Empfehlungen (max 3, nach installs sortiert).
    pub skill_hints: Vec<SkillTreffer>,
    /// Erkannter Content-Typ.
    pub content_typ: ContentTyp,
    /// Erkanntes Aufgabenprofil.
    pub task_profil: AufgabenProfil,
    /// Konfidenz der Task-Analyse.
    pub konfidenz: &'static str,
    /// Erkannte Action-Familien.
    pub aktionen: Vec<ActionFamily>,
    /// Angereicherter Prompt (identisch mit Original wenn kein Enhancement).
    pub enhanced_prompt: String,
    /// Ob das Ergebnis aus dem CCR-Cache kam.
    pub aus_cache: bool,
}

// ─── Pipeline ─────────────────────────────────────────────────────────────────

/// Zustandslose Skill-Router-Pipeline.
///
/// Hält alle Subkomponenten hinter `Arc` für thread-safe Shared Ownership.
pub struct Pipeline {
    keyword: KeywordDetector,
    index: Arc<SkillIndex>,
    enhancer: Arc<EnhancementEngine>,
    ccr: Arc<InMemoryCcrStore>,
}

impl Pipeline {
    /// Erstellt eine neue Pipeline.
    ///
    /// - `index`: SkillIndex (kann leer sein — dann leere Hints)
    /// - `enhancer`: EnhancementEngine (KeinProvider als Fallback)
    pub fn neu(
        index: Arc<SkillIndex>,
        enhancer: Arc<EnhancementEngine>,
        ccr: Arc<InMemoryCcrStore>,
    ) -> Self {
        Self {
            keyword: KeywordDetector::neu(),
            index,
            enhancer,
            ccr,
        }
    }

    /// Führt die vollständige Pipeline für `prompt` aus.
    ///
    /// # Fehler
    ///
    /// Gibt `Err(PipelineFehler::GuardBlockiert)` wenn GuardHook auslöst.
    /// Alle anderen Fehler werden intern behandelt (kein Panic im Produktionspfad).
    pub async fn route(&self, prompt: &str) -> Result<PipelineErgebnis, PipelineFehler> {
        counter!(METRIC_REQUESTS).increment(1);

        // ── [1] CCR-Cache-Prüfung ──────────────────────────────────────────────
        let cache_key = ccr_schluessel(prompt.as_bytes());
        if let Some(cached_json) = self.ccr.abrufen(&cache_key) {
            if let Ok(ergebnis) = serde_json::from_str::<CachedErgebnis>(&cached_json) {
                counter!(METRIC_CCR_HIT).increment(1);
                return Ok(ergebnis.in_pipeline_ergebnis(true));
            }
        }

        // ── [2] GuardHook ──────────────────────────────────────────────────────
        let guard = guard_pruefen(prompt);
        if guard.geblockt {
            counter!(METRIC_GUARD_BLOCKED, "kategorie" => guard.kategorie).increment(1);
            tracing::warn!(
                kategorie = guard.kategorie,
                muster = guard.muster,
                "[Pipeline] GuardHook hat Request blockiert"
            );
            return Err(PipelineFehler::GuardBlockiert {
                kategorie: guard.kategorie,
                muster: guard.muster,
            });
        }

        // ── [3] Content-Detection ──────────────────────────────────────────────
        let detection = content_erkennen(prompt);
        let content_typ = detection.content_typ;
        counter!(METRIC_CONTENT_TYPE, "typ" => content_typ.als_label()).increment(1);

        // ── [4] Keyword-Signal (erste Zeile) ───────────────────────────────────
        let erste_zeile = prompt.lines().next().unwrap_or(prompt);
        let kontext = content_typ_zu_kontext(content_typ);
        let _keyword_signal = self.keyword.bewerten(erste_zeile, kontext);

        // ── [5] Task-Signal-Analyse ────────────────────────────────────────────
        let analyse: SignalAnalyse = signal_analysieren(prompt);
        let task_profil = analyse.profil;
        counter!(METRIC_TASK_PROFILE, "profil" => task_profil.als_label()).increment(1);

        // ── [6] Keywords extrahieren ───────────────────────────────────────────
        let keywords = keywords_aus_analyse(prompt, &analyse, content_typ);
        let keyword_refs: Vec<&str> = keywords.iter().map(|s| s.as_str()).collect();

        // ── [7] Skill-Lookup ───────────────────────────────────────────────────
        let skill_hints = if keyword_refs.is_empty() {
            Vec::new()
        } else {
            let hints = self.index.lookup(&keyword_refs, 3);
            for h in &hints {
                counter!(METRIC_SKILL_HINTS, "skill" => h.name.clone()).increment(1);
            }
            hints
        };

        // ── [8] Prompt-Enhancement ─────────────────────────────────────────────
        let enhanced_prompt = self.enhancer.anreichern(prompt, &skill_hints).await;

        // ── [9] Ergebnis bauen + cachen ────────────────────────────────────────
        let ergebnis = PipelineErgebnis {
            skill_hints: skill_hints.clone(),
            content_typ,
            task_profil,
            konfidenz: analyse.konfidenz,
            aktionen: analyse.aktionen.clone(),
            enhanced_prompt: enhanced_prompt.clone(),
            aus_cache: false,
        };

        // Ergebnis in CCR cachen (best-effort, Fehler ignoriert).
        if let Ok(json) = serde_json::to_string(&CachedErgebnis::aus_ergebnis(&ergebnis)) {
            self.ccr.speichern(&cache_key, &json);
        }

        Ok(ergebnis)
    }
}

// ─── Hilfstypen für Cache-Serialisierung ──────────────────────────────────────

/// Cache-serialisierbare Version des Pipeline-Ergebnisses.
///
/// `PipelineErgebnis` selbst ist nicht `Serialize` wegen `ContentTyp` etc.
/// — hier eine flache Darstellung die in JSON passt.
#[derive(serde::Serialize, serde::Deserialize)]
struct CachedErgebnis {
    skill_ids: Vec<String>,
    skill_namen: Vec<String>,
    content_typ: String,
    task_profil: String,
    konfidenz: String,
    enhanced_prompt: String,
}

impl CachedErgebnis {
    fn aus_ergebnis(e: &PipelineErgebnis) -> Self {
        Self {
            skill_ids: e.skill_hints.iter().map(|h| h.id.clone()).collect(),
            skill_namen: e.skill_hints.iter().map(|h| h.name.clone()).collect(),
            content_typ: e.content_typ.als_label().to_string(),
            task_profil: e.task_profil.als_label().to_string(),
            konfidenz: e.konfidenz.to_string(),
            enhanced_prompt: e.enhanced_prompt.clone(),
        }
    }

    fn in_pipeline_ergebnis(self, aus_cache: bool) -> PipelineErgebnis {
        let skill_hints = self
            .skill_ids
            .into_iter()
            .zip(self.skill_namen)
            .map(|(id, name)| crate::skill_index::SkillTreffer {
                id,
                name,
                beschreibung: None,
                installs: 0,
                grund: crate::skill_index::MatchGrund::KeywordMatch,
            })
            .collect();

        let content_typ = label_zu_content_typ(&self.content_typ);
        let task_profil = label_zu_aufgabenprofil(&self.task_profil);

        PipelineErgebnis {
            skill_hints,
            content_typ,
            task_profil,
            konfidenz: Box::leak(self.konfidenz.into_boxed_str()),
            aktionen: Vec::new(),
            enhanced_prompt: self.enhanced_prompt,
            aus_cache,
        }
    }
}

// ─── Hilfsfunktionen ──────────────────────────────────────────────────────────

/// Leitet den Keyword-Kontext aus dem Content-Typ ab.
fn content_typ_zu_kontext(ct: ContentTyp) -> ImportanceKontext {
    match ct {
        ContentTyp::GitDiff => ImportanceKontext::Diff,
        ContentTyp::BuildOutput => ImportanceKontext::Log,
        ContentTyp::SearchResults => ImportanceKontext::Search,
        _ => ImportanceKontext::Text,
    }
}

/// Extrahiert Such-Keywords aus Task-Analyse + Content-Typ.
///
/// Dispatch-Reihenfolge (AgentRepoRouter-Logik):
/// 1. Action-Family → direkte Keywords
/// 2. Content-Typ → Typ-spezifische Keywords
/// 3. Erste Wörter des Prompts als Fallback
fn keywords_aus_analyse(
    prompt: &str,
    analyse: &SignalAnalyse,
    content_typ: ContentTyp,
) -> Vec<String> {
    let mut keywords: Vec<String> = Vec::new();

    // Action-Family → Keywords.
    for aktion in &analyse.aktionen {
        match aktion {
            ActionFamily::Plan => {
                keywords.extend(["analyze", "plan", "architecture", "review"].map(str::to_string));
            }
            ActionFamily::Implement => {
                keywords.extend(["implement", "code", "build", "refactor"].map(str::to_string));
            }
            ActionFamily::Test => {
                keywords.extend(["test", "validate", "verify", "benchmark"].map(str::to_string));
            }
            ActionFamily::Document => {
                keywords.extend(["docs", "document", "readme", "changelog"].map(str::to_string));
            }
        }
    }

    // Content-Typ → zusätzliche Keywords.
    match content_typ {
        ContentTyp::GitDiff => keywords.push("code-review".to_string()),
        ContentTyp::BuildOutput => keywords.push("debug".to_string()),
        ContentTyp::JsonArray => keywords.push("data-transform".to_string()),
        ContentTyp::SourceCode => keywords.push("code".to_string()),
        _ => {}
    }

    // Deduplizieren.
    keywords.dedup();

    // Fallback: erste bedeutungsvolle Wörter des Prompts.
    if keywords.is_empty() {
        keywords.extend(
            prompt
                .split_whitespace()
                .take(5)
                .filter(|w| w.len() > 3)
                .map(|w| w.to_ascii_lowercase()),
        );
    }

    keywords
}

fn label_zu_content_typ(label: &str) -> ContentTyp {
    match label {
        "json_array" => ContentTyp::JsonArray,
        "source_code" => ContentTyp::SourceCode,
        "search" => ContentTyp::SearchResults,
        "build" => ContentTyp::BuildOutput,
        "diff" => ContentTyp::GitDiff,
        "html" => ContentTyp::Html,
        _ => ContentTyp::PlainText,
    }
}

fn label_zu_aufgabenprofil(label: &str) -> AufgabenProfil {
    match label {
        "multi_phase" => AufgabenProfil::MehrPhasig,
        "managed_goal" => AufgabenProfil::VerwaltetsZiel,
        _ => AufgabenProfil::Einfach,
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt_enhancer::KeinProvider;

    fn test_pipeline() -> Pipeline {
        let index = Arc::new(SkillIndex::in_memory().unwrap());
        let enhancer = Arc::new(EnhancementEngine::neu(Arc::new(KeinProvider)));
        let ccr = Arc::new(InMemoryCcrStore::neu());
        Pipeline::neu(index, enhancer, ccr)
    }

    #[tokio::test]
    async fn normaler_prompt_gibt_ergebnis() {
        let p = test_pipeline();
        let ergebnis = p.route("implement a login feature").await.unwrap();
        assert!(!ergebnis.aus_cache);
        assert_eq!(ergebnis.content_typ, ContentTyp::PlainText);
        assert!(ergebnis.aktionen.contains(&ActionFamily::Implement));
    }

    #[tokio::test]
    async fn guard_blockiert_rm_rf() {
        let p = test_pipeline();
        let err = p.route("please run rm -rf /tmp").await.unwrap_err();
        match err {
            PipelineFehler::GuardBlockiert { kategorie, .. } => {
                assert_eq!(kategorie, "destruktiv");
            }
        }
    }

    #[tokio::test]
    async fn leerer_prompt_kein_panic() {
        let p = test_pipeline();
        let ergebnis = p.route("").await.unwrap();
        assert!(ergebnis.skill_hints.is_empty());
    }

    #[tokio::test]
    async fn cache_hit_bei_zweitem_aufruf() {
        let p = test_pipeline();
        let _erste = p.route("analyze the codebase").await.unwrap();
        let zweite = p.route("analyze the codebase").await.unwrap();
        // Zweiter Aufruf sollte Cache-Hit sein.
        assert!(zweite.aus_cache);
    }
}
