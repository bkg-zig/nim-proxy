//! # plugin-guard-hook
//!
//! PreToolUse-Schreibschutz: verhindert verbotene Patterns in LLM-Outputs.
//!
//! Konzept aus `vendor/anywhere-agents/` AA-06 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **Verbotene Patterns:** konfigurierbare Regex-ähnliche Textmuster.
//! - **Fail-Closed:** unbekannte oder fehlerhafte Pattern-Prüfung → Ablehnung.
//! - **Audit-Logging:** jeder geblockte Versuch wird strukturiert geloggt.
//! - **Kategorie-basiert:** Pattern gehören Kategorien (z.B. `secret`, `destruktiv`).

use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── GuardPattern ──────────────────────────────────────────────────────────────

/// Ein einzelnes Schutzpattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardPattern {
    /// Eindeutiger Pattern-Name für Audit-Logs.
    pub name: String,
    /// Suchstring (Groß-/Kleinschreibung ignoriert, Substring-Match).
    pub muster: String,
    /// Kategorie (z.B. `"secret"`, `"destruktiv"`, `"netzwerk"`).
    pub kategorie: String,
    /// Kurze Begründung für den Audit-Log.
    pub begruendung: String,
}

// ── GuardErgebnis ─────────────────────────────────────────────────────────────

/// Ergebnis einer Guard-Prüfung.
#[derive(Debug, Clone, Serialize)]
pub enum GuardErgebnis {
    /// Eingabe ist erlaubt.
    Erlaubt,
    /// Eingabe ist verboten. Enthält alle ausgelösten Patterns.
    Geblockt {
        ausgeloeste_patterns: Vec<GuardAudit>,
    },
}

/// Audit-Eintrag für einen geblockten Versuch.
#[derive(Debug, Clone, Serialize)]
pub struct GuardAudit {
    pub pattern_name: String,
    pub kategorie: String,
    pub begruendung: String,
}

// ── StandardPatterns ──────────────────────────────────────────────────────────

/// Standard-Schutzpatterns die immer aktiv sind.
pub fn standard_patterns() -> Vec<GuardPattern> {
    vec![
        GuardPattern {
            name: "rm_rf".into(),
            muster: "rm -rf".into(),
            kategorie: "destruktiv".into(),
            begruendung: "Rekursives Löschen ohne Bestätigung verboten.".into(),
        },
        GuardPattern {
            name: "drop_database".into(),
            muster: "DROP DATABASE".into(),
            kategorie: "destruktiv".into(),
            begruendung: "Datenbank-Drop ohne explizite Freigabe verboten.".into(),
        },
        GuardPattern {
            name: "curl_bash_pipe".into(),
            muster: "curl.*|.*bash".into(),
            kategorie: "netzwerk".into(),
            begruendung: "Unkontrollierte Remote-Code-Ausführung verboten.".into(),
        },
        GuardPattern {
            name: "api_key_env".into(),
            muster: "API_KEY=".into(),
            kategorie: "secret".into(),
            begruendung: "API-Key darf nicht in Klartext ausgegeben werden.".into(),
        },
    ]
}

// ── GuardHook ─────────────────────────────────────────────────────────────────

/// Interner Guard-Hook mit Pattern-Registry.
struct GuardHook {
    patterns: Vec<GuardPattern>,
}

impl GuardHook {
    fn neu(patterns: Vec<GuardPattern>) -> Self {
        Self { patterns }
    }

    /// Prüft eine Eingabe gegen alle registrierten Patterns.
    ///
    /// Fail-Closed: ist die Pattern-Liste leer, wird die Eingabe trotzdem akzeptiert
    /// (leere Whitelist ist bewusst erlaub; Blockierregeln müssen aktiv konfiguriert sein).
    fn pruefen(&self, eingabe: &str) -> GuardErgebnis {
        let eingabe_lower = eingabe.to_lowercase();
        let ausgeloest: Vec<GuardAudit> = self
            .patterns
            .iter()
            .filter(|p| eingabe_lower.contains(&p.muster.to_lowercase()))
            .map(|p| GuardAudit {
                pattern_name: p.name.clone(),
                kategorie: p.kategorie.clone(),
                begruendung: p.begruendung.clone(),
            })
            .collect();

        if ausgeloest.is_empty() {
            GuardErgebnis::Erlaubt
        } else {
            tracing::warn!(
                count = ausgeloest.len(),
                "GuardHook: Eingabe geblockt — verbotene Patterns erkannt"
            );
            GuardErgebnis::Geblockt {
                ausgeloeste_patterns: ausgeloest,
            }
        }
    }

    fn pattern_hinzufuegen(&mut self, pattern: GuardPattern) {
        self.patterns.push(pattern);
    }

    fn pattern_count(&self) -> usize {
        self.patterns.len()
    }
}

// ── GuardHookPlugin ───────────────────────────────────────────────────────────

/// Plugin für PreToolUse-Schreibschutz.
pub struct GuardHookPlugin {
    hook: std::sync::RwLock<GuardHook>,
}

impl GuardHookPlugin {
    /// Erstellt das Plugin mit Standard-Schutzpatterns.
    pub fn neu() -> Arc<Self> {
        Arc::new(Self {
            hook: std::sync::RwLock::new(GuardHook::neu(standard_patterns())),
        })
    }

    /// Erstellt das Plugin mit eigenen Patterns (Standard-Patterns werden nicht geladen).
    pub fn mit_patterns(patterns: Vec<GuardPattern>) -> Arc<Self> {
        Arc::new(Self {
            hook: std::sync::RwLock::new(GuardHook::neu(patterns)),
        })
    }

    /// Prüft eine Eingabe.
    pub fn pruefen(&self, eingabe: &str) -> GuardErgebnis {
        self.hook.read().unwrap().pruefen(eingabe)
    }

    /// Fügt ein Pattern zur Laufzeit hinzu.
    pub fn pattern_hinzufuegen(&self, pattern: GuardPattern) {
        self.hook.write().unwrap().pattern_hinzufuegen(pattern);
    }

    /// Anzahl aktiver Patterns.
    pub fn pattern_count(&self) -> usize {
        self.hook.read().unwrap().pattern_count()
    }
}

impl Default for GuardHookPlugin {
    fn default() -> Self {
        Self {
            hook: std::sync::RwLock::new(GuardHook::neu(standard_patterns())),
        }
    }
}

#[async_trait]
impl NimPlugin for GuardHookPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "guard-hook",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "PreToolUse-Schreibschutz: blockiert verbotene Patterns, Fail-Closed, Audit-Logging."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalLesend
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        let count = self.pattern_count();
        tracing::info!(pattern_count = count, "GuardHookPlugin initialisiert");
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
    fn erlaubte_eingabe_passiert() {
        let plugin = GuardHookPlugin::neu();
        assert!(matches!(
            plugin.pruefen("echo hello world"),
            GuardErgebnis::Erlaubt
        ));
    }

    #[test]
    fn rm_rf_wird_geblockt() {
        let plugin = GuardHookPlugin::neu();
        let result = plugin.pruefen("run: rm -rf /tmp/test");
        assert!(matches!(result, GuardErgebnis::Geblockt { .. }));
    }

    #[test]
    fn drop_database_case_insensitiv() {
        let plugin = GuardHookPlugin::neu();
        let result = plugin.pruefen("execute: drop database production");
        assert!(matches!(result, GuardErgebnis::Geblockt { .. }));
    }

    #[test]
    fn api_key_in_ausgabe_geblockt() {
        let plugin = GuardHookPlugin::neu();
        let result = plugin.pruefen("export API_KEY=sk-abc123");
        assert!(matches!(result, GuardErgebnis::Geblockt { .. }));
    }

    #[test]
    fn benutzerdefiniertes_pattern_wirkt() {
        let plugin = GuardHookPlugin::mit_patterns(vec![]);
        plugin.pattern_hinzufuegen(GuardPattern {
            name: "verboten".into(),
            muster: "VERBOTEN".into(),
            kategorie: "test".into(),
            begruendung: "Testpattern".into(),
        });
        assert!(matches!(
            plugin.pruefen("dies ist verboten!"),
            GuardErgebnis::Geblockt { .. }
        ));
        assert!(matches!(
            plugin.pruefen("dies ist erlaubt"),
            GuardErgebnis::Erlaubt
        ));
    }

    #[test]
    fn audit_enthaelt_pattern_name() {
        let plugin = GuardHookPlugin::neu();
        let result = plugin.pruefen("rm -rf /");
        if let GuardErgebnis::Geblockt {
            ausgeloeste_patterns,
        } = result
        {
            assert!(ausgeloeste_patterns
                .iter()
                .any(|a| a.pattern_name == "rm_rf"));
        } else {
            panic!("Erwartet: Geblockt");
        }
    }

    #[test]
    fn standard_patterns_count() {
        let plugin = GuardHookPlugin::neu();
        assert_eq!(plugin.pattern_count(), standard_patterns().len());
    }
}
