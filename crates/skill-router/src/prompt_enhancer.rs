//! Prompt-Enhancement-Engine.
//!
//! Portiert von `vendor/prompt-enhancer-cli/src/lib/enhancement/engine.ts`
//! und `vendor/prompt-enhancer-cli/src/lib/providers/opencode.ts`.
//!
//! ## Design
//!
//! - `EnhancementProvider`-Trait — austauschbare Provider-Implementierungen
//! - `OpenAiKompatibelProvider` — funktioniert mit NIM, OpenCode, Gemini etc.
//! - `KeinProvider` — Dummy-Provider für Tests und Fallback
//! - `EnhancementEngine` — orchestriert den Enhancement-Prozess
//!
//! ## Token-Kosten
//!
//! Wenn `skill_hints` leer ist UND kein Kontext vorhanden, wird der
//! Original-Prompt unverändert zurückgegeben — **kein API-Call**.
//!
//! ## System-Prompt
//!
//! Aus prompt-enhancer-cli SYSTEM_PROMPT übernommen, auf Skill-Kontext erweitert.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::skill_index::SkillTreffer;

// ─── Fehler ───────────────────────────────────────────────────────────────────

/// Fehler beim Prompt-Enhancement.
#[derive(Debug)]
pub enum EnhancementFehler {
    /// HTTP-Anfrage fehlgeschlagen.
    HttpFehler(String),
    /// Antwort nicht parsebar.
    ParseFehler(String),
    /// Provider-seitige Fehlermeldung.
    ProviderFehler(String),
    /// Rate-Limit erreicht.
    RateLimit,
    /// Freikontingent erschöpft.
    FreikontingentErschoepft,
}

impl std::fmt::Display for EnhancementFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HttpFehler(e) => write!(f, "HTTP-Fehler: {e}"),
            Self::ParseFehler(e) => write!(f, "Parse-Fehler: {e}"),
            Self::ProviderFehler(e) => write!(f, "Provider-Fehler: {e}"),
            Self::RateLimit => write!(
                f,
                "Rate-Limit erreicht — kurz warten oder anderen Provider verwenden"
            ),
            Self::FreikontingentErschoepft => write!(
                f,
                "Freikontingent erschöpft — auf bezahltes Modell wechseln"
            ),
        }
    }
}

// ─── Enhancement-Optionen ─────────────────────────────────────────────────────

/// Konfiguration für einen Enhancement-Aufruf.
#[derive(Debug, Clone)]
pub struct EnhancementOptionen {
    /// Modell-ID (z.B. `nvidia/llama-3.1-nemotron-ultra-253b-v1`).
    pub modell: Option<String>,
    /// Temperatur (0.0–2.0, Standard: 0.7).
    pub temperatur: f32,
    /// Max Tokens für die Antwort.
    pub max_tokens: u32,
    /// Optionaler System-Prompt (überschreibt den Standard).
    pub system_prompt: Option<String>,
}

impl Default for EnhancementOptionen {
    fn default() -> Self {
        Self {
            modell: None,
            temperatur: 0.7,
            max_tokens: 1000,
            system_prompt: None,
        }
    }
}

// ─── Provider-Trait ───────────────────────────────────────────────────────────

/// Austauschbarer Enhancement-Provider.
#[async_trait::async_trait]
pub trait EnhancementProvider: Send + Sync {
    fn name(&self) -> &str;

    /// Reichert `prompt` an und gibt den verbesserten Prompt zurück.
    async fn anreichern(
        &self,
        prompt: &str,
        optionen: &EnhancementOptionen,
    ) -> Result<String, EnhancementFehler>;
}

// ─── KeinProvider (Dummy/Fallback) ────────────────────────────────────────────

/// Dummy-Provider der den Prompt unverändert zurückgibt.
///
/// Verwendung: Tests, Fallback wenn kein API-Key konfiguriert.
pub struct KeinProvider;

#[async_trait::async_trait]
impl EnhancementProvider for KeinProvider {
    fn name(&self) -> &str {
        "kein-provider"
    }

    async fn anreichern(
        &self,
        prompt: &str,
        _optionen: &EnhancementOptionen,
    ) -> Result<String, EnhancementFehler> {
        Ok(prompt.to_string())
    }
}

// ─── OpenAI-kompatibler Provider ─────────────────────────────────────────────

/// Portiert von `vendor/prompt-enhancer-cli/src/lib/providers/opencode.ts`.
///
/// Funktioniert mit jedem OpenAI-kompatiblen Endpunkt:
/// NIM (`https://integrate.api.nvidia.com/v1`),
/// OpenCode (`https://opencode.ai/zen/v1`),
/// Gemini, Kilo usw.
pub struct OpenAiKompatibelProvider {
    client: reqwest::Client,
    basis_url: String,
    api_key: Option<String>,
    standard_modell: String,
    provider_name: String,
}

/// OpenAI-Chat-Completions-Request (minimal).
#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
    max_tokens: u32,
    stream: bool,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Deserialize)]
struct ChatChoiceMessage {
    content: String,
}

#[derive(Deserialize)]
struct ApiError {
    error: Option<ApiErrorDetail>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct ApiErrorDetail {
    #[serde(rename = "type")]
    fehler_typ: Option<String>,
    message: Option<String>,
}

/// Standard System-Prompt aus prompt-enhancer-cli — auf Deutsch erweitert.
const SYSTEM_PROMPT: &str =
    "Du bist ein Experte für die Verbesserung von Benutzer-Prompts für LLMs. \
Analysiere den gegebenen Prompt und gib eine verbesserte Version zurück, die klarer, \
spezifischer und wahrscheinlicher bessere Ergebnisse erzeugt. \
Gib NUR den verbesserten Prompt zurück, keine Erklärungen.";

impl OpenAiKompatibelProvider {
    /// Erstellt einen neuen Provider.
    ///
    /// - `basis_url`: z.B. `https://integrate.api.nvidia.com/v1`
    /// - `api_key`: Bearer-Token (optional für lokale Endpunkte)
    /// - `standard_modell`: Modell-ID wenn keine Option spezifiziert
    pub fn neu(
        name: impl Into<String>,
        basis_url: impl Into<String>,
        api_key: Option<String>,
        standard_modell: impl Into<String>,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            basis_url: basis_url.into(),
            api_key,
            standard_modell: standard_modell.into(),
            provider_name: name.into(),
        }
    }

    fn header_bauen(&self) -> reqwest::header::HeaderMap {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::CONTENT_TYPE,
            "application/json".parse().unwrap(),
        );
        if let Some(key) = &self.api_key {
            let bearer = format!("Bearer {key}");
            headers.insert(
                reqwest::header::AUTHORIZATION,
                bearer.parse().expect("API-Key ist valider Header-Wert"),
            );
        }
        headers
    }
}

#[async_trait::async_trait]
impl EnhancementProvider for OpenAiKompatibelProvider {
    fn name(&self) -> &str {
        &self.provider_name
    }

    async fn anreichern(
        &self,
        prompt: &str,
        optionen: &EnhancementOptionen,
    ) -> Result<String, EnhancementFehler> {
        let system = optionen
            .system_prompt
            .as_deref()
            .unwrap_or(SYSTEM_PROMPT)
            .to_string();
        let modell = optionen
            .modell
            .clone()
            .unwrap_or_else(|| self.standard_modell.clone());

        let anfrage = ChatRequest {
            model: modell,
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system,
                },
                ChatMessage {
                    role: "user",
                    content: format!("Ursprünglicher Prompt:\n{prompt}"),
                },
            ],
            temperature: optionen.temperatur,
            max_tokens: optionen.max_tokens,
            stream: false,
        };

        let url = format!("{}/chat/completions", self.basis_url);
        let resp = self
            .client
            .post(&url)
            .headers(self.header_bauen())
            .json(&anfrage)
            .send()
            .await
            .map_err(|e| EnhancementFehler::HttpFehler(e.to_string()))?;

        let status = resp.status();

        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(EnhancementFehler::RateLimit);
        }

        if !status.is_success() {
            // Versuche den Fehler-Body zu lesen.
            let body = resp.text().await.unwrap_or_default();
            if let Ok(api_err) = serde_json::from_str::<ApiError>(&body) {
                if api_err.error.as_ref().and_then(|e| e.fehler_typ.as_deref())
                    == Some("FreeUsageLimitError")
                {
                    return Err(EnhancementFehler::FreikontingentErschoepft);
                }
                let msg = api_err
                    .error
                    .and_then(|e| e.message)
                    .or(api_err.message)
                    .unwrap_or_else(|| format!("HTTP {status}"));
                return Err(EnhancementFehler::ProviderFehler(msg));
            }
            return Err(EnhancementFehler::ProviderFehler(format!(
                "HTTP {status}: {body}"
            )));
        }

        let antwort: ChatResponse = resp
            .json()
            .await
            .map_err(|e| EnhancementFehler::ParseFehler(e.to_string()))?;

        antwort
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| EnhancementFehler::ParseFehler("Leere Antwort vom Provider".into()))
    }
}

// ─── EnhancementEngine ────────────────────────────────────────────────────────

/// Orchestriert den Enhancement-Prozess.
///
/// Wenn keine Skill-Hints vorhanden sind, wird der Prompt unverändert
/// zurückgegeben — kein API-Call, keine Kosten.
pub struct EnhancementEngine {
    provider: Arc<dyn EnhancementProvider>,
    optionen: EnhancementOptionen,
}

impl EnhancementEngine {
    pub fn neu(provider: Arc<dyn EnhancementProvider>) -> Self {
        Self {
            provider,
            optionen: EnhancementOptionen::default(),
        }
    }

    pub fn mit_optionen(
        provider: Arc<dyn EnhancementProvider>,
        optionen: EnhancementOptionen,
    ) -> Self {
        Self { provider, optionen }
    }

    /// Reichert `prompt` mit Skill-Kontext an.
    ///
    /// **Kein API-Call** wenn `skill_hints` leer — Prompt unverändert zurück.
    pub async fn anreichern(&self, prompt: &str, skill_hints: &[SkillTreffer]) -> String {
        if skill_hints.is_empty() {
            return prompt.to_string();
        }

        // System-Prompt mit Skill-Kontext anreichern.
        let skill_kontext: String = skill_hints
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let beschr = s.beschreibung.as_deref().unwrap_or("Keine Beschreibung");
                format!("{}. {} — {}", i + 1, s.name, beschr)
            })
            .collect::<Vec<_>>()
            .join("\n");

        let erweiterter_system_prompt = format!(
            "{}\n\nRelevante Skills für diesen Task:\n{skill_kontext}",
            self.optionen
                .system_prompt
                .as_deref()
                .unwrap_or(SYSTEM_PROMPT)
        );

        let optionen = EnhancementOptionen {
            system_prompt: Some(erweiterter_system_prompt),
            ..self.optionen.clone()
        };

        match self.provider.anreichern(prompt, &optionen).await {
            Ok(enhanced) => enhanced,
            Err(e) => {
                tracing::warn!(
                    fehler = %e,
                    provider = self.provider.name(),
                    "Prompt-Enhancement fehlgeschlagen — Original-Prompt wird verwendet"
                );
                prompt.to_string()
            }
        }
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn kein_provider_gibt_original_zurueck() {
        let engine = EnhancementEngine::neu(Arc::new(KeinProvider));
        let hints = vec![SkillTreffer {
            id: "test/skill".to_string(),
            name: "test-skill".to_string(),
            beschreibung: Some("Test skill".to_string()),
            installs: 100,
            grund: crate::skill_index::MatchGrund::KeywordMatch,
        }];
        let result = engine.anreichern("mein prompt", &hints).await;
        assert_eq!(result, "mein prompt");
    }

    #[tokio::test]
    async fn leere_hints_kein_api_call() {
        let engine = EnhancementEngine::neu(Arc::new(KeinProvider));
        let result = engine.anreichern("mein prompt", &[]).await;
        // KeinProvider gibt unverändert zurück, keine Hints = früher Return
        assert_eq!(result, "mein prompt");
    }
}
