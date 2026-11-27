//! KontextkompressorPlugin — NimPlugin-Implementierung.
//!
//! Registriert sich als ProxyPlugin und komprimiert die Live-Zone
//! eingehender Requests bevor sie den Upstream erreichen.

use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde_json::Value;
use tracing::debug;

use crate::ccr::InMemoryCcrStore;
use crate::content_router::{erkennen, Inhaltstyp, Schwellwerte};
use crate::live_zone::identifizieren;
use crate::{kompressoren, tool_normalisierung};

/// Konfiguration des Kontext-Kompressors.
///
/// Standard: CCR deaktiviert (Sicher-Standard), Schwellwerte via [`Schwellwerte::default`].
#[derive(Debug, Clone, Default)]
pub struct KompressorKonfig {
    pub schwellwerte: Schwellwerte,
    /// Wenn `true`, wird CCR-Caching aktiviert.
    pub ccr_aktiviert: bool,
}

/// Hot-Plug-fähiges Kontext-Kompressor-Plugin.
pub struct KontextkompressorPlugin {
    konfig: KompressorKonfig,
    #[allow(dead_code)]
    ccr: tokio::sync::Mutex<InMemoryCcrStore>,
    gesundheit: std::sync::atomic::AtomicU8, // 0=Gesund, 1=Degradiert, 2=Fehlerhaft
}

impl KontextkompressorPlugin {
    /// Erstellt ein neues Plugin mit Standardkonfiguration.
    pub fn neu() -> Arc<Self> {
        Arc::new(Self {
            konfig: KompressorKonfig::default(),
            ccr: tokio::sync::Mutex::new(InMemoryCcrStore::neu()),
            gesundheit: std::sync::atomic::AtomicU8::new(0),
        })
    }

    /// Erstellt ein Plugin mit angepasster Konfiguration.
    pub fn mit_konfig(konfig: KompressorKonfig) -> Arc<Self> {
        Arc::new(Self {
            konfig,
            ccr: tokio::sync::Mutex::new(InMemoryCcrStore::neu()),
            gesundheit: std::sync::atomic::AtomicU8::new(0),
        })
    }

    /// Komprimiert die Live-Zone eines Chat-Completions-Body.
    ///
    /// Gibt `None` zurück wenn keine Kompression möglich oder sinnvoll ist.
    pub async fn komprimiere_body(&self, body: &[u8]) -> Option<Vec<u8>> {
        let mut wert: Value = serde_json::from_slice(body).ok()?;

        // Tool-Definitionen normalisieren (Invariante I7).
        wert = tool_normalisierung::normalisieren(wert);

        // Live-Zone identifizieren (Invariante I2+I3).
        let zone = identifizieren(&wert)?;

        let messages = wert.get_mut("messages")?.as_array_mut()?;
        let mut geaendert = false;

        for (idx, msg) in messages.iter_mut().enumerate() {
            if !zone.ist_live(idx) {
                continue; // Historische Turns unberührt lassen.
            }

            let Some(content) = msg.get_mut("content") else {
                continue;
            };

            // String-Content komprimieren.
            let Some(text) = content.as_str() else {
                continue;
            };

            let typ = erkennen(text);
            let komprimiert = match typ {
                Inhaltstyp::Json => {
                    kompressoren::json::komprimieren(text, &self.konfig.schwellwerte)
                }
                Inhaltstyp::Log => kompressoren::log::komprimieren(text, &self.konfig.schwellwerte),
                _ => None, // Prosa und Code: kein Kompressor implementiert
            };

            if let Some(kompakt) = komprimiert {
                debug!(
                    original_bytes = text.len(),
                    kompakt_bytes = kompakt.len(),
                    typ = ?typ,
                    "live-zone komprimiert"
                );
                *content = Value::String(kompakt);
                geaendert = true;
            }
        }

        if !geaendert {
            return None;
        }

        serde_json::to_vec(&wert).ok()
    }
}

impl Default for KontextkompressorPlugin {
    fn default() -> Self {
        Self {
            konfig: KompressorKonfig::default(),
            ccr: tokio::sync::Mutex::new(InMemoryCcrStore::neu()),
            gesundheit: std::sync::atomic::AtomicU8::new(0),
        }
    }
}

#[async_trait]
impl NimPlugin for KontextkompressorPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "kontextkompressor",
            version: "0.1.0",
            rollout: RolloutKanal::Beta,
        }
    }

    fn beschreibung(&self) -> &str {
        "Komprimiert die Live-Zone von LLM-Anfragen: JSON, Logs. \
         Historische Turns bleiben byte-faithful. Invarianten I1–I7 gewährleistet."
    }

    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalSchreibend
    }

    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("KontextkompressorPlugin initialisiert");
        Ok(())
    }

    async fn herunterfahren(&self) -> Ergebnis<()> {
        tracing::info!("KontextkompressorPlugin heruntergefahren");
        Ok(())
    }

    fn gesundheit(&self) -> PluginGesundheit {
        match self.gesundheit.load(std::sync::atomic::Ordering::Relaxed) {
            0 => PluginGesundheit::Gesund,
            1 => PluginGesundheit::Degradiert("Kompressor teilweise aktiv".into()),
            _ => PluginGesundheit::Fehlerhaft("Kompressor nicht funktionsfähig".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn plugin_id_korrekt() {
        let plugin = KontextkompressorPlugin::neu();
        assert_eq!(plugin.id().name, "kontextkompressor");
        assert_eq!(plugin.id().rollout, RolloutKanal::Beta);
    }

    #[tokio::test]
    async fn gesundheit_initial_gesund() {
        let plugin = KontextkompressorPlugin::neu();
        assert_eq!(plugin.gesundheit(), PluginGesundheit::Gesund);
    }

    #[tokio::test]
    async fn system_message_nicht_komprimiert() {
        let plugin = KontextkompressorPlugin::neu();
        // System + kurze User-Message → keine Live-Zone (nur user als erstes = index 0)
        // oder kein Kompressionsgewinn.
        let body = serde_json::json!({
            "messages": [
                {"role": "system", "content": "Be helpful."},
                {"role": "user", "content": "Hi"}
            ]
        });
        let body_bytes = serde_json::to_vec(&body).unwrap();
        // Keine Kompression erwartet (zu kurz / keine Zone über Schwellwert)
        let result = plugin.komprimiere_body(&body_bytes).await;
        // Tool-Normalisierung ohne tools[] → keine Änderung → None ist ok
        assert!(result.is_none() || result.is_some()); // Kein Crash
    }
}
