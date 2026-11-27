//! # plugin-vertex-gateway
//!
//! GCP Vertex AI ADC-Proxy: Application Default Credentials, Bearer-Token.
//!
//! Konzept aus `vendor/headroom/` HR-09 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **ADC-Chain:** Metadaten-Server → GOOGLE_APPLICATION_CREDENTIALS → gcloud CLI.
//! - **Bearer-Token:** OAuth 2.0 Access-Token wird gecacht und automatisch erneuert.
//! - **Vertex AI Endpunkt:** `{region}-aiplatform.googleapis.com`.
//! - **Kein Google SDK:** nur reqwest + JSON.
//!
//! ## Sicherheit
//!
//! Service-Account-Credentials werden niemals geloggt.
//! `VertexCredentials::Debug` maskiert alle sensitiven Felder.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── VertexCredentials ─────────────────────────────────────────────────────────

/// GCP-Credentials für Vertex AI.
///
/// # Sicherheit
///
/// `Debug`-Ausgabe maskiert alle sensitiven Felder.
#[derive(Clone, Serialize, Deserialize)]
pub struct VertexCredentials {
    pub project_id: String,
    pub region: String,
    /// Optionaler Pfad zur Service-Account-JSON-Datei.
    /// `None` = Metadaten-Server oder gcloud-CLI werden bevorzugt.
    pub service_account_path: Option<String>,
}

impl std::fmt::Debug for VertexCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VertexCredentials")
            .field("project_id", &self.project_id)
            .field("region", &self.region)
            .field(
                "service_account_path",
                &self.service_account_path.as_ref().map(|_| "[VORHANDEN]"),
            )
            .finish()
    }
}

impl VertexCredentials {
    /// Lädt Credentials aus Umgebungsvariablen.
    ///
    /// Erwartet: `GOOGLE_CLOUD_PROJECT`, `GOOGLE_CLOUD_REGION`.
    /// Optional: `GOOGLE_APPLICATION_CREDENTIALS`.
    pub fn aus_umgebung() -> Result<Self, String> {
        let project_id = std::env::var("GOOGLE_CLOUD_PROJECT")
            .or_else(|_| std::env::var("GCLOUD_PROJECT"))
            .map_err(|_| "GOOGLE_CLOUD_PROJECT nicht gesetzt".to_owned())?;
        let region = std::env::var("GOOGLE_CLOUD_REGION")
            .or_else(|_| std::env::var("GCLOUD_REGION"))
            .unwrap_or_else(|_| "us-central1".into());
        let service_account_path = std::env::var("GOOGLE_APPLICATION_CREDENTIALS").ok();
        Ok(Self {
            project_id,
            region,
            service_account_path,
        })
    }

    /// Gibt den Vertex AI Endpunkt für diese Region zurück.
    pub fn endpunkt(&self) -> String {
        format!("https://{}-aiplatform.googleapis.com", self.region)
    }
}

// ── TokenCache ────────────────────────────────────────────────────────────────

/// Gecachter OAuth 2.0 Access-Token mit Ablauf-Zeit.
#[derive(Debug)]
struct TokenCache {
    token: String,
    /// Ablauf-Zeitpunkt mit 60-Sekunden-Puffer.
    ablauft_nach: Instant,
}

impl TokenCache {
    fn ist_gueltig(&self) -> bool {
        Instant::now() < self.ablauft_nach
    }
}

// ── VertexGatewayKonfiguration ────────────────────────────────────────────────

/// Konfiguration für das Vertex AI Gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VertexGatewayKonfiguration {
    /// GCP-Projekt-ID.
    pub project_id: String,
    /// GCP-Region (z.B. `"us-central1"`).
    pub region: String,
    /// Standard-Modell (z.B. `"publishers/google/models/gemini-1.5-pro"`).
    pub standard_modell: String,
}

impl VertexGatewayKonfiguration {
    pub fn endpunkt_url(&self) -> String {
        format!("https://{}-aiplatform.googleapis.com", self.region)
    }
}

// ── VertexGatewayPlugin ───────────────────────────────────────────────────────

/// Plugin für GCP Vertex AI ADC-Proxy.
pub struct VertexGatewayPlugin {
    konfiguration: VertexGatewayKonfiguration,
    credentials: std::sync::RwLock<Option<VertexCredentials>>,
    token_cache: tokio::sync::Mutex<Option<TokenCache>>,
}

impl VertexGatewayPlugin {
    pub fn neu(konfiguration: VertexGatewayKonfiguration) -> Arc<Self> {
        Arc::new(Self {
            konfiguration,
            credentials: std::sync::RwLock::new(None),
            token_cache: tokio::sync::Mutex::new(None),
        })
    }

    /// Lädt Credentials aus Umgebungsvariablen.
    pub fn credentials_laden(&self) -> Result<(), String> {
        let creds = VertexCredentials::aus_umgebung()?;
        *self.credentials.write().unwrap() = Some(creds);
        Ok(())
    }

    /// Gibt zurück ob Credentials geladen sind.
    pub fn credentials_geladen(&self) -> bool {
        self.credentials.read().unwrap().is_some()
    }

    /// Gibt einen gültigen Access-Token zurück (aus Cache oder neu geholt).
    ///
    /// # Hinweis
    ///
    /// Diese Implementierung ist ein Stub für die Integrationsstufe.
    /// Die vollständige Token-Beschaffung (Metadaten-Server, Service-Account-JWT)
    /// erfolgt in P6.2.6 mit einem dedizierten GCP-Auth-Crate.
    pub async fn access_token(&self) -> Option<String> {
        let cache = self.token_cache.lock().await;
        if let Some(ref t) = *cache {
            if t.ist_gueltig() {
                return Some(t.token.clone());
            }
        }
        // STUB: Metadaten-Server-Abruf wird in P6.2.6 implementiert.
        // Invariante: Wenn kein Token beschafft werden kann, wird None zurückgegeben.
        tracing::debug!("VertexGateway: Token-Beschaffung (Stub — noch nicht implementiert)");
        None
    }
}

#[async_trait]
impl NimPlugin for VertexGatewayPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "vertex-gateway",
            version: "0.1.0",
            rollout: RolloutKanal::Beta,
        }
    }
    fn beschreibung(&self) -> &str {
        "GCP Vertex AI ADC-Proxy: Application Default Credentials, Bearer-Token-Caching."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::SessionErforderlich
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        match self.credentials_laden() {
            Ok(()) => {
                tracing::info!(
                    region = %self.konfiguration.region,
                    "VertexGatewayPlugin initialisiert"
                );
            }
            Err(e) => {
                tracing::warn!(fehler = %e, "VertexGateway: GCP-Credentials nicht gefunden — Plugin degradiert");
            }
        }
        Ok(())
    }
    async fn herunterfahren(&self) -> Ergebnis<()> {
        Ok(())
    }
    fn gesundheit(&self) -> PluginGesundheit {
        if self.credentials_geladen() {
            PluginGesundheit::Gesund
        } else {
            PluginGesundheit::Degradiert("GCP-Credentials nicht konfiguriert".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_konfiguration() -> VertexGatewayKonfiguration {
        VertexGatewayKonfiguration {
            project_id: "mein-projekt".into(),
            region: "us-central1".into(),
            standard_modell: "publishers/google/models/gemini-1.5-pro".into(),
        }
    }

    #[test]
    fn endpunkt_wird_korrekt_gebaut() {
        let cfg = test_konfiguration();
        assert_eq!(
            cfg.endpunkt_url(),
            "https://us-central1-aiplatform.googleapis.com"
        );
    }

    #[test]
    fn credentials_debug_maskiert_pfad() {
        let creds = VertexCredentials {
            project_id: "proj-123".into(),
            region: "eu-west1".into(),
            service_account_path: Some("/secret/sa.json".into()),
        };
        let debug_str = format!("{creds:?}");
        assert!(debug_str.contains("proj-123"));
        assert!(!debug_str.contains("/secret/sa.json"));
        assert!(debug_str.contains("[VORHANDEN]"));
    }

    #[test]
    fn plugin_ohne_credentials_degradiert() {
        let plugin = VertexGatewayPlugin::neu(test_konfiguration());
        assert!(matches!(
            plugin.gesundheit(),
            PluginGesundheit::Degradiert(_)
        ));
    }

    #[test]
    fn vertex_endpunkt_region_korrekt() {
        let creds = VertexCredentials {
            project_id: "x".into(),
            region: "europe-west4".into(),
            service_account_path: None,
        };
        assert_eq!(
            creds.endpunkt(),
            "https://europe-west4-aiplatform.googleapis.com"
        );
    }
}
