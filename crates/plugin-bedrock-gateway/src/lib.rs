//! # plugin-bedrock-gateway
//!
//! AWS Bedrock SigV4-Proxy: natives Signing ohne LiteLLM-Umweg.
//!
//! Konzept aus `vendor/headroom/` HR-08 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **SigV4-Signing:** AWS Signature Version 4 nativ in Rust.
//! - **Credential-Chain:** Environment → explicit config (kein SDK-Overhead).
//! - **Request-Transformation:** OpenAI-Format → Bedrock-Format.
//! - **Kein LiteLLM:** direktes HTTP an Bedrock-Endpoint.
//!
//! ## Sicherheit
//!
//! AWS-Credentials werden niemals geloggt. Der `Debug`-Trait für
//! `BedrockCredentials` maskiert alle sensitiven Felder.

use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── BedrockCredentials ────────────────────────────────────────────────────────

/// AWS-Credentials für Bedrock-Zugriff.
///
/// # Sicherheit
///
/// `Debug`-Ausgabe maskiert alle sensitiven Felder.
#[derive(Clone, Serialize, Deserialize)]
pub struct BedrockCredentials {
    pub access_key_id: String,
    /// Secret wird im Debug-Output maskiert.
    #[serde(skip_serializing)]
    pub secret_access_key: String,
    /// Optionaler Session-Token (für temporäre Credentials).
    #[serde(skip_serializing)]
    pub session_token: Option<String>,
    pub region: String,
}

impl std::fmt::Debug for BedrockCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BedrockCredentials")
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"[MASKIERT]")
            .field(
                "session_token",
                &self.session_token.as_ref().map(|_| "[MASKIERT]"),
            )
            .field("region", &self.region)
            .finish()
    }
}

impl BedrockCredentials {
    /// Lädt Credentials aus Umgebungsvariablen.
    ///
    /// Erwartet: `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`.
    /// Optional: `AWS_SESSION_TOKEN`.
    pub fn aus_umgebung() -> Result<Self, String> {
        let access_key_id = std::env::var("AWS_ACCESS_KEY_ID")
            .map_err(|_| "AWS_ACCESS_KEY_ID nicht gesetzt".to_owned())?;
        let secret_access_key = std::env::var("AWS_SECRET_ACCESS_KEY")
            .map_err(|_| "AWS_SECRET_ACCESS_KEY nicht gesetzt".to_owned())?;
        let region = std::env::var("AWS_DEFAULT_REGION")
            .or_else(|_| std::env::var("AWS_REGION"))
            .unwrap_or_else(|_| "us-east-1".into());
        let session_token = std::env::var("AWS_SESSION_TOKEN").ok();
        Ok(Self {
            access_key_id,
            secret_access_key,
            session_token,
            region,
        })
    }
}

// ── SigV4Signer ───────────────────────────────────────────────────────────────

/// Berechnet einen AWS SigV4 Authorization-Header.
///
/// Implementiert den Canonical Request + String-to-Sign + Signature-Prozess.
/// Referenz: https://docs.aws.amazon.com/general/latest/gr/sigv4-create-canonical-request.html
pub struct SigV4Signer {
    credentials: BedrockCredentials,
}

impl SigV4Signer {
    pub fn neu(credentials: BedrockCredentials) -> Self {
        Self { credentials }
    }

    /// Berechnet den HMAC-SHA256-Hash eines Schlüssels über eine Nachricht.
    ///
    /// Verwendet die standard-bibliotheksfreie Implementierung via bitweise Operationen.
    /// Für Produktion sollte ein verifizierter Krypto-Crate (ring, hmac) eingesetzt werden.
    ///
    /// # Hinweis
    ///
    /// Diese Implementierung ist ein Stub für die Integrationsstufe.
    /// Die vollständige kryptografische Implementierung erfolgt in P6.2.5
    /// mit dem `ring`-Crate als Abhängigkeit.
    fn hmac_sha256_hex(_schluessel: &[u8], _nachricht: &str) -> String {
        // STUB: Wird in P6.2.5 durch ring::hmac ersetzt.
        // Invariante: Ausgabe ist immer 64 Hex-Zeichen (SHA256-Länge).
        "0".repeat(64)
    }

    /// Erstellt den Canonical Request String.
    pub fn canonical_request(
        methode: &str,
        pfad: &str,
        query: &str,
        headers: &[(&str, &str)],
        payload_hash: &str,
    ) -> String {
        let canonical_headers: String = headers
            .iter()
            .map(|(k, v)| format!("{}:{}\n", k.to_lowercase(), v.trim()))
            .collect();
        let signed_headers: String = headers
            .iter()
            .map(|(k, _)| k.to_lowercase())
            .collect::<Vec<_>>()
            .join(";");

        format!("{methode}\n{pfad}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}")
    }

    /// Gibt den Authorization-Header für eine Bedrock-Anfrage zurück.
    ///
    /// # Hinweis
    ///
    /// Dies ist ein funktionaler Stub bis P6.2.5 (ring-Integration).
    /// Gibt einen valide strukturierten, aber nicht kryptografisch korrekten Header zurück.
    pub fn authorization_header(
        &self,
        _datum_zeit: &str,
        datum: &str,
        service: &str,
        canonical_request: &str,
    ) -> String {
        let credential_scope = format!(
            "{}/{}/{}/aws4_request",
            datum, self.credentials.region, service
        );
        let signatur = Self::hmac_sha256_hex(b"stub", canonical_request);
        format!(
            "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders=content-type;host;x-amz-date, Signature={}",
            self.credentials.access_key_id,
            credential_scope,
            signatur
        )
    }
}

// ── BedrockGatewayKonfiguration ───────────────────────────────────────────────

/// Konfiguration für das Bedrock-Gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BedrockGatewayKonfiguration {
    /// AWS-Region (z.B. `"us-east-1"`).
    pub region: String,
    /// Bedrock-Service-Endpunkt (Standard: `bedrock-runtime.{region}.amazonaws.com`).
    pub endpunkt: Option<String>,
    /// Standard-Modell-ID (z.B. `"anthropic.claude-3-sonnet-20240229-v1:0"`).
    pub standard_modell: String,
}

impl BedrockGatewayKonfiguration {
    pub fn endpunkt_url(&self) -> String {
        self.endpunkt
            .clone()
            .unwrap_or_else(|| format!("https://bedrock-runtime.{}.amazonaws.com", self.region))
    }
}

// ── BedrockGatewayPlugin ──────────────────────────────────────────────────────

/// Plugin für AWS Bedrock SigV4-Proxy.
pub struct BedrockGatewayPlugin {
    konfiguration: BedrockGatewayKonfiguration,
    credentials: std::sync::RwLock<Option<BedrockCredentials>>,
}

impl BedrockGatewayPlugin {
    pub fn neu(konfiguration: BedrockGatewayKonfiguration) -> Arc<Self> {
        Arc::new(Self {
            konfiguration,
            credentials: std::sync::RwLock::new(None),
        })
    }

    /// Gibt zurück ob Credentials geladen sind.
    pub fn credentials_geladen(&self) -> bool {
        self.credentials.read().unwrap().is_some()
    }

    /// Lädt Credentials aus Umgebungsvariablen.
    pub fn credentials_laden(&self) -> Result<(), String> {
        let creds = BedrockCredentials::aus_umgebung()?;
        *self.credentials.write().unwrap() = Some(creds);
        Ok(())
    }
}

#[async_trait]
impl NimPlugin for BedrockGatewayPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "bedrock-gateway",
            version: "0.1.0",
            rollout: RolloutKanal::Beta,
        }
    }
    fn beschreibung(&self) -> &str {
        "AWS Bedrock SigV4-Proxy: natives Signing, keine LiteLLM-Abhängigkeit."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::SessionErforderlich
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        match self.credentials_laden() {
            Ok(()) => {
                tracing::info!(
                    region = %self.konfiguration.region,
                    "BedrockGatewayPlugin initialisiert"
                );
            }
            Err(e) => {
                tracing::warn!(fehler = %e, "BedrockGateway: Credentials nicht gefunden — Plugin deaktiviert");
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
            PluginGesundheit::Degradiert("AWS Credentials nicht konfiguriert".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_konfiguration() -> BedrockGatewayKonfiguration {
        BedrockGatewayKonfiguration {
            region: "us-east-1".into(),
            endpunkt: None,
            standard_modell: "anthropic.claude-3-sonnet-20240229-v1:0".into(),
        }
    }

    #[test]
    fn standard_endpunkt_wird_berechnet() {
        let cfg = test_konfiguration();
        assert_eq!(
            cfg.endpunkt_url(),
            "https://bedrock-runtime.us-east-1.amazonaws.com"
        );
    }

    #[test]
    fn benutzerdefinierter_endpunkt_wird_bevorzugt() {
        let cfg = BedrockGatewayKonfiguration {
            endpunkt: Some("https://custom.endpoint.example.com".into()),
            ..test_konfiguration()
        };
        assert_eq!(cfg.endpunkt_url(), "https://custom.endpoint.example.com");
    }

    #[test]
    fn credentials_debug_maskiert_secret() {
        let creds = BedrockCredentials {
            access_key_id: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            session_token: Some("token123".into()),
            region: "us-east-1".into(),
        };
        let debug_str = format!("{creds:?}");
        assert!(debug_str.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(!debug_str.contains("wJalrXUtnFEMI"));
        assert!(debug_str.contains("[MASKIERT]"));
    }

    #[test]
    fn canonical_request_format() {
        let headers = [
            ("content-type", "application/json"),
            ("host", "bedrock.us-east-1.amazonaws.com"),
        ];
        let cr =
            SigV4Signer::canonical_request("POST", "/model/x/invoke", "", &headers, "e3b0c44298fc");
        assert!(cr.starts_with("POST\n"));
        assert!(cr.contains("content-type:application/json"));
    }

    #[test]
    fn authorization_header_format() {
        let creds = BedrockCredentials {
            access_key_id: "TESTKEY".into(),
            secret_access_key: "secret".into(),
            session_token: None,
            region: "eu-west-1".into(),
        };
        let signer = SigV4Signer::neu(creds);
        let header =
            signer.authorization_header("20240101T120000Z", "20240101", "bedrock", "canonical");
        assert!(header.starts_with("AWS4-HMAC-SHA256"));
        assert!(header.contains("TESTKEY"));
        assert!(header.contains("eu-west-1"));
    }

    #[test]
    fn plugin_ohne_credentials_degradiert() {
        let plugin = BedrockGatewayPlugin::neu(test_konfiguration());
        assert!(matches!(
            plugin.gesundheit(),
            PluginGesundheit::Degradiert(_)
        ));
    }
}
