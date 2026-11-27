//! # plugin-workflow-router
//!
//! Deterministischer Workflow-Router mit erklärbarer Klassifizierung.
//! Konzept aus `vendor/Workflow-skill-router/` ADR-0004 — kein Code übernommen.
//!
//! ## Kernkonzepte
//!
//! - **Explizierbare Klassifizierung:** jede Routing-Entscheidung trägt
//!   `classification_source` und maschinenlesbare `reason_codes`.
//! - **Authority-Modi:** `RouterLokal`, `VerifiedHost`, `ConfiguredAdapter`.
//! - **Consent-State-Machine:** `Pending → Proposed → Accepted / Rejected`.
//!   Niemals stillschweigend aktiviert.
//! - **Explicit Skill Lock:** gesperrter Skill kann nicht aktiviert werden.
//! - **Work-Envelope:** klassifiziert Arbeit als `Single`, `Phased`, `ManagedGoal`.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── Authority-Modus ───────────────────────────────────────────────────────────

/// Autoritätsstufe einer Routing-Entscheidung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityModus {
    /// Rein lokal — kein externer Zustand involviert.
    RouterLokal,
    /// Durch Host-Verifikation bestätigt.
    VerifiedHost,
    /// Durch konfigurierten Adapter bestätigt.
    ConfiguredAdapter,
}

// ── Work-Envelope ─────────────────────────────────────────────────────────────

/// Klassifiziert die Art der Arbeit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkEnvelope {
    /// Einzelne atomare Aufgabe.
    Single,
    /// Mehrphasige Aufgabe mit definierten Zwischenschritten.
    Phased,
    /// Zielgesteuertes Management über mehrere Sessions.
    ManagedGoal,
}

// ── Consent-State-Machine ─────────────────────────────────────────────────────

/// Zustände der Consent-State-Machine.
///
/// Übergänge: `Pending → Proposed → Accepted / Rejected`.
/// Nie stillschweigend aktiviert — jeder Übergang ist explizit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentZustand {
    Pending,
    Proposed,
    Accepted,
    Rejected,
}

impl ConsentZustand {
    /// Versucht einen Zustandsübergang. Gibt `Err` zurück bei ungültigem Übergang.
    pub fn uebergang(self, ziel: ConsentZustand) -> Result<ConsentZustand, String> {
        match (self, ziel) {
            (Self::Pending, Self::Proposed) => Ok(Self::Proposed),
            (Self::Proposed, Self::Accepted) => Ok(Self::Accepted),
            (Self::Proposed, Self::Rejected) => Ok(Self::Rejected),
            _ => Err(format!(
                "Ungültiger Consent-Übergang: {:?} → {:?}",
                self, ziel
            )),
        }
    }
}

// ── RoutingEntscheidung ───────────────────────────────────────────────────────

/// Ergebnis einer Routing-Entscheidung — maschinenlesbar und explizierbar.
#[derive(Debug, Clone, Serialize)]
pub struct RoutingEntscheidung {
    /// Ziel-Skill oder Route.
    pub ziel: String,
    /// Woher die Klassifizierung stammt.
    pub classification_source: &'static str,
    /// Maschinenlesbare Begründungscodes.
    pub reason_codes: Vec<String>,
    /// Angewandter Authority-Modus.
    pub authority_modus: AuthorityModus,
    /// Work-Envelope-Klassifizierung.
    pub work_envelope: WorkEnvelope,
    /// Revisions-Hash des verwendeten Routing-Profils.
    pub profil_revision: String,
}

// ── WorkflowRouterPlugin ──────────────────────────────────────────────────────

/// Deterministisches Workflow-Routing-Plugin.
pub struct WorkflowRouterPlugin {
    /// Explizit gesperrte Skills (können nicht aktiviert werden).
    gesperrte_skills: std::sync::RwLock<HashSet<String>>,
    consent_zustand: tokio::sync::Mutex<ConsentZustand>,
}

impl WorkflowRouterPlugin {
    pub fn neu() -> Arc<Self> {
        Arc::new(Self {
            gesperrte_skills: std::sync::RwLock::new(HashSet::new()),
            consent_zustand: tokio::sync::Mutex::new(ConsentZustand::Pending),
        })
    }

    /// Sperrt einen Skill explizit — kann durch keine Routing-Entscheidung überschrieben werden.
    pub fn skill_sperren(&self, name: String) {
        self.gesperrte_skills.write().unwrap().insert(name);
    }

    /// Gibt zurück ob ein Skill gesperrt ist.
    pub fn ist_gesperrt(&self, name: &str) -> bool {
        self.gesperrte_skills.read().unwrap().contains(name)
    }

    /// Versucht einen Consent-Übergang.
    pub async fn consent_uebergang(&self, ziel: ConsentZustand) -> Result<ConsentZustand, String> {
        let mut guard = self.consent_zustand.lock().await;
        let neu = guard.uebergang(ziel)?;
        *guard = neu;
        Ok(neu)
    }

    /// Aktueller Consent-Zustand.
    pub async fn consent_zustand(&self) -> ConsentZustand {
        *self.consent_zustand.lock().await
    }

    /// Klassifiziert eine Aufgabe und gibt eine erklärbare Entscheidung zurück.
    ///
    /// Gibt `Err` zurück wenn der Ziel-Skill gesperrt ist.
    pub fn klassifizieren(
        &self,
        aufgabe: &str,
        ziel_skill: &str,
    ) -> Result<RoutingEntscheidung, String> {
        // Explicit Skill Lock: gesperrte Skills werden nie aktiviert.
        if self.ist_gesperrt(ziel_skill) {
            return Err(format!(
                "Skill '{ziel_skill}' ist explizit gesperrt und kann nicht aktiviert werden."
            ));
        }

        // Work-Envelope-Klassifizierung (einfache Heuristik).
        let envelope = if aufgabe.contains("plan") || aufgabe.contains("phase") {
            WorkEnvelope::Phased
        } else if aufgabe.contains("goal") || aufgabe.contains("ziel") {
            WorkEnvelope::ManagedGoal
        } else {
            WorkEnvelope::Single
        };

        Ok(RoutingEntscheidung {
            ziel: ziel_skill.to_owned(),
            classification_source: "router_lokal",
            reason_codes: vec!["keyword_match".to_owned()],
            authority_modus: AuthorityModus::RouterLokal,
            work_envelope: envelope,
            profil_revision: "default-v1".to_owned(),
        })
    }
}

#[async_trait]
impl NimPlugin for WorkflowRouterPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "workflow-router",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Deterministisches Workflow-Routing mit erklärbarer Klassifizierung und Consent-Automat."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::SessionErforderlich
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("WorkflowRouterPlugin initialisiert");
        Ok(())
    }
    async fn herunterfahren(&self) -> Ergebnis<()> {
        Ok(())
    }
    fn gesundheit(&self) -> PluginGesundheit {
        PluginGesundheit::Gesund
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gesperrter_skill_wird_abgelehnt() {
        let plugin = WorkflowRouterPlugin::neu();
        plugin.skill_sperren("gefaehrlicher-skill".to_owned());
        assert!(plugin
            .klassifizieren("aufgabe", "gefaehrlicher-skill")
            .is_err());
    }

    #[test]
    fn nicht_gesperrter_skill_wird_gerouted() {
        let plugin = WorkflowRouterPlugin::neu();
        let result = plugin.klassifizieren("aufgabe", "normaler-skill");
        assert!(result.is_ok());
        assert_eq!(result.unwrap().ziel, "normaler-skill");
    }

    #[test]
    fn consent_uebergang_pending_zu_proposed() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let plugin = WorkflowRouterPlugin::neu();
        rt.block_on(async {
            let result = plugin.consent_uebergang(ConsentZustand::Proposed).await;
            assert!(result.is_ok());
            assert_eq!(plugin.consent_zustand().await, ConsentZustand::Proposed);
        });
    }

    #[test]
    fn consent_uebergang_direkt_accepted_fehlschlaegt() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let plugin = WorkflowRouterPlugin::neu();
        rt.block_on(async {
            // Pending → Accepted direkt ist ungültig.
            let result = plugin.consent_uebergang(ConsentZustand::Accepted).await;
            assert!(result.is_err());
        });
    }

    #[test]
    fn work_envelope_erkennung() {
        let plugin = WorkflowRouterPlugin::neu();
        let entscheidung = plugin.klassifizieren("multi-phase plan", "skill").unwrap();
        assert_eq!(entscheidung.work_envelope, WorkEnvelope::Phased);

        let entscheidung2 = plugin.klassifizieren("single task", "skill").unwrap();
        assert_eq!(entscheidung2.work_envelope, WorkEnvelope::Single);
    }

    #[test]
    fn reason_codes_vorhanden() {
        let plugin = WorkflowRouterPlugin::neu();
        let e = plugin.klassifizieren("task", "skill").unwrap();
        assert!(!e.reason_codes.is_empty());
        assert_eq!(e.classification_source, "router_lokal");
    }
}
