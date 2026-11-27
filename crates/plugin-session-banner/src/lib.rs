//! # plugin-session-banner
//!
//! Session-Start-Reporting: Versionen, Quotas, aktive Skills, Hook-Status.
//!
//! Konzept aus `vendor/anywhere-agents/` AA-07 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **BannerEintrag:** strukturierte Zeile im Session-Start-Report.
//! - **BannerSektiion:** gruppiert Einträge (z.B. `System`, `Plugins`, `Quotas`).
//! - **Renderer:** erzeugt maschinenlesbare (JSON) oder menschenlesbare (Text) Ausgabe.
//! - **Kein Blocking:** alle Daten werden vor der Banner-Ausgabe gesammelt.

use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── BannerEintrag ─────────────────────────────────────────────────────────────

/// Ein einzelner Eintrag im Session-Banner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BannerEintrag {
    /// Schlüssel (z.B. `"version"`, `"aktive_plugins"`).
    pub schluessel: String,
    /// Anzuzeigender Wert.
    pub wert: String,
    /// Optionale Einheit (z.B. `"MB"`, `"%"`).
    pub einheit: Option<String>,
}

// ── BannerSektion ─────────────────────────────────────────────────────────────

/// Eine Gruppe von Banner-Einträgen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BannerSektion {
    /// Sektionsname (z.B. `"System"`, `"Plugins"`, `"Quotas"`).
    pub name: String,
    /// Einträge in dieser Sektion.
    pub eintraege: Vec<BannerEintrag>,
}

impl BannerSektion {
    pub fn neu(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            eintraege: Vec::new(),
        }
    }

    /// Fügt einen Eintrag zur Sektion hinzu.
    pub fn eintrag(mut self, schluessel: impl Into<String>, wert: impl Into<String>) -> Self {
        self.eintraege.push(BannerEintrag {
            schluessel: schluessel.into(),
            wert: wert.into(),
            einheit: None,
        });
        self
    }

    /// Fügt einen Eintrag mit Einheit hinzu.
    pub fn eintrag_mit_einheit(
        mut self,
        schluessel: impl Into<String>,
        wert: impl Into<String>,
        einheit: impl Into<String>,
    ) -> Self {
        self.eintraege.push(BannerEintrag {
            schluessel: schluessel.into(),
            wert: wert.into(),
            einheit: Some(einheit.into()),
        });
        self
    }
}

// ── SessionBanner ─────────────────────────────────────────────────────────────

/// Vollständiger Session-Start-Banner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionBanner {
    /// Alle Sektionen, geordnet nach Einfügereihenfolge.
    pub sektionen: Vec<BannerSektion>,
    /// Zeitstempel der Banner-Erstellung (Unix-Sekunden).
    pub erstellt_at: u64,
}

impl SessionBanner {
    pub fn neu() -> Self {
        let erstellt_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Self {
            sektionen: Vec::new(),
            erstellt_at,
        }
    }

    pub fn sektion_hinzufuegen(mut self, sektion: BannerSektion) -> Self {
        self.sektionen.push(sektion);
        self
    }

    /// Rendert den Banner als menschenlesbaren Text.
    pub fn als_text(&self) -> String {
        let mut ausgabe = String::new();
        ausgabe.push_str("┌─ Session-Start ───────────────────────\n");
        for sektion in &self.sektionen {
            ausgabe.push_str(&format!("│ [{}]\n", sektion.name));
            for eintrag in &sektion.eintraege {
                let einheit = eintrag.einheit.as_deref().unwrap_or("");
                ausgabe.push_str(&format!(
                    "│   {:20} {}{}\n",
                    format!("{}:", eintrag.schluessel),
                    eintrag.wert,
                    if einheit.is_empty() {
                        String::new()
                    } else {
                        format!(" {einheit}")
                    }
                ));
            }
        }
        ausgabe.push_str("└───────────────────────────────────────\n");
        ausgabe
    }

    /// Rendert den Banner als JSON-String.
    pub fn als_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }
}

impl Default for SessionBanner {
    fn default() -> Self {
        Self::neu()
    }
}

// ── SessionBannerPlugin ───────────────────────────────────────────────────────

/// Plugin das beim Session-Start einen strukturierten Banner ausgibt.
pub struct SessionBannerPlugin {
    /// Zusätzliche Sektionen die beim nächsten Banner-Aufruf hinzugefügt werden.
    extra_sektionen: tokio::sync::Mutex<Vec<BannerSektion>>,
}

impl SessionBannerPlugin {
    pub fn neu() -> Arc<Self> {
        Arc::new(Self {
            extra_sektionen: tokio::sync::Mutex::new(Vec::new()),
        })
    }

    /// Registriert eine zusätzliche Sektion (z.B. von anderen Plugins).
    pub async fn sektion_registrieren(&self, sektion: BannerSektion) {
        self.extra_sektionen.lock().await.push(sektion);
    }

    /// Erstellt den vollständigen Session-Banner.
    pub async fn banner_erstellen(&self, ctx: &PluginKontext) -> SessionBanner {
        let system_sektion = BannerSektion::neu("System")
            .eintrag("nim-proxy", env!("CARGO_PKG_VERSION"))
            .eintrag("rollout-kanal", format!("{:?}", ctx.aktiver_kanal));

        let mut banner = SessionBanner::neu().sektion_hinzufuegen(system_sektion);

        for sektion in self.extra_sektionen.lock().await.iter() {
            banner = banner.sektion_hinzufuegen(sektion.clone());
        }

        banner
    }
}

#[async_trait]
impl NimPlugin for SessionBannerPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "session-banner",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Session-Start-Reporting: Versionen, Quotas, aktive Plugins und Hook-Status."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalLesend
    }
    async fn initialisieren(&self, ctx: &PluginKontext) -> Ergebnis<()> {
        let banner = self.banner_erstellen(ctx).await;
        tracing::info!(banner_json = %banner.als_json(), "SessionBannerPlugin: Session gestartet");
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
    fn banner_erstellt_text_ausgabe() {
        let banner = SessionBanner::neu().sektion_hinzufuegen(
            BannerSektion::neu("Test")
                .eintrag("version", "1.2.3")
                .eintrag_mit_einheit("speicher", "256", "MB"),
        );
        let text = banner.als_text();
        assert!(text.contains("[Test]"));
        assert!(text.contains("version:"));
        assert!(text.contains("1.2.3"));
        assert!(text.contains("256"));
        assert!(text.contains("MB"));
    }

    #[test]
    fn banner_json_valide() {
        let banner =
            SessionBanner::neu().sektion_hinzufuegen(BannerSektion::neu("X").eintrag("k", "v"));
        let json = banner.als_json();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed.is_object());
    }

    #[test]
    fn sektion_eintrag_builder() {
        let sektion = BannerSektion::neu("Plugins")
            .eintrag("aktiv", "3")
            .eintrag("fehler", "0");
        assert_eq!(sektion.eintraege.len(), 2);
        assert_eq!(sektion.eintraege[0].schluessel, "aktiv");
    }

    #[test]
    fn mehrere_sektionen() {
        let banner = SessionBanner::neu()
            .sektion_hinzufuegen(BannerSektion::neu("A"))
            .sektion_hinzufuegen(BannerSektion::neu("B"));
        assert_eq!(banner.sektionen.len(), 2);
    }
}
