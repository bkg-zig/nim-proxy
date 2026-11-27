//! Kern-Typen des nim-proxy Plugin-Systems.
//!
//! Diese Typen bilden das gemeinsame Vokabular aller Plugin-Crates:
//! - [`RolloutKanal`] steuert welche Features für welche Deployments aktiv sind.
//! - [`Autoritaet`] deklariert welche Berechtigungsstufe eine Plugin-Operation benötigt.
//! - [`PluginGesundheit`] beschreibt den Laufzeitzustand eines Plugins.
//! - [`PluginId`] identifiziert ein Plugin eindeutig und unveränderlich.
//! - [`PluginKontext`] liefert Plugins beim Laden die notwendigen Laufzeit-Ressourcen.
//! - [`NimPlugin`] ist die Pflicht-Schnittstelle die jedes Plugin implementieren muss.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::fehler::Ergebnis;

// ── Rollout-Kanal ────────────────────────────────────────────────────────────

/// Kanal-Hierarchie für deterministisches Feature-Rollout.
///
/// Die Hierarchie ist geordnet: `Stable < Beta < Canary < Dev`.
/// Ein Plugin das für `Beta` verfügbar ist, wird auch in `Canary`- und
/// `Dev`-Deployments geladen. In `Stable`-Deployments bleibt es inaktiv.
///
/// Konzept abgeleitet aus `vendor/headroom/` (kein Code übernommen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RolloutKanal {
    /// Produktionsreif — standardmäßig aktiv in allen Deployments.
    Stable,
    /// Funktional vollständig — aktiv in Beta-, Canary- und Dev-Deployments.
    Beta,
    /// Experimentell — aktiv in Canary- und Dev-Deployments.
    Canary,
    /// Entwicklungsstand — aktiv nur in Dev-Deployments.
    Dev,
}

impl std::fmt::Display for RolloutKanal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stable => write!(f, "stable"),
            Self::Beta => write!(f, "beta"),
            Self::Canary => write!(f, "canary"),
            Self::Dev => write!(f, "dev"),
        }
    }
}

// ── Autoritaet ───────────────────────────────────────────────────────────────

/// Autoritätsstufe einer Plugin-Operation.
///
/// Jede Plugin-Operation deklariert ihre Autoritätsstufe. Der Host nutzt
/// diese Information um zu entscheiden, ob eine Operation ohne weitere
/// Bestätigung durchgeführt werden darf.
///
/// Konzept abgeleitet aus `vendor/Workflow-skill-router/` ADR-0004 (kein Code übernommen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Autoritaet {
    /// Rein lokal lesend — kein externer Zustand wird verändert.
    LokalLesend,
    /// Schreibt ausschließlich den eigenen Plugin-Zustand.
    LokalSchreibend,
    /// Benötigt eine aktive nim-proxy Operator-Session.
    SessionErforderlich,
    /// Benötigt eine externe, explizite Genehmigung.
    ExternBestaetigt,
}

// ── PluginGesundheit ─────────────────────────────────────────────────────────

/// Laufzeitzustand eines Plugins.
///
/// Wird von [`NimPlugin::gesundheit`] zurückgegeben und in
/// `GET /api/plugins/status` aggregiert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PluginGesundheit {
    /// Plugin funktioniert normal.
    Gesund,
    /// Plugin funktioniert eingeschränkt — Ursache in der Nachricht.
    Degradiert(String),
    /// Plugin ist nicht funktionsfähig — Ursache in der Nachricht.
    Fehlerhaft(String),
}

// ── PluginId ─────────────────────────────────────────────────────────────────

/// Eindeutige, unveränderliche Identität eines Plugins.
///
/// Wird einmal beim Registrieren gesetzt und danach nicht mehr verändert.
/// `name` ist der primäre Schlüssel in der [`crate::registry::PluginRegistry`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginId {
    /// Maschinenlesbarer Bezeichner — ASCII lowercase, Bindestriche erlaubt.
    /// Beispiele: `"kontextkompressor"`, `"workflow-router"`, `"pack-verwaltung"`.
    pub name: &'static str,
    /// Semantische Version des Plugins (SemVer-Format, z. B. `"0.1.0"`).
    pub version: &'static str,
    /// Rollout-Kanal — bestimmt in welchen Deployments das Plugin aktiv ist.
    pub rollout: RolloutKanal,
}

// ── PluginKontext ─────────────────────────────────────────────────────────────

/// Laufzeit-Ressourcen die einem Plugin beim Laden übergeben werden.
///
/// Der Kontext wird vom Host konstruiert und enthält alles was ein Plugin
/// zum Initialisieren benötigt. Er enthält bewusst keine direkten Verweise
/// auf `AppState` um zyklische Abhängigkeiten zu vermeiden — nur die
/// notwendigen Teilmengen werden als Arc-Handles herausgereicht.
#[derive(Debug, Clone)]
pub struct PluginKontext {
    /// HTTP-Client für ausgehende Anfragen (reqwest, bereits konfiguriert).
    pub http: Arc<reqwest::Client>,
    /// Daten-Verzeichnis des Proxys (für plugin-eigene SQLite-DBs o. ä.).
    pub data_dir: std::path::PathBuf,
    /// Deployment-weit aktiver Rollout-Kanal.
    pub aktiver_kanal: RolloutKanal,
}

// ── NimPlugin-Trait ──────────────────────────────────────────────────────────

/// Pflicht-Schnittstelle für jedes nim-proxy Plugin.
///
/// Ein Plugin das diesen Trait implementiert kann in die
/// [`crate::registry::PluginRegistry`] geladen werden. Schlägt
/// [`NimPlugin::initialisieren`] fehl, startet das System dennoch —
/// das Plugin wird als [`PluginGesundheit::Fehlerhaft`] markiert.
///
/// # Sicherheit
///
/// Alle Implementierungen müssen `Send + Sync` sein, da sie in einem
/// `Arc` gehalten und aus mehreren Tokio-Tasks heraus aufgerufen werden.
#[async_trait]
pub trait NimPlugin: Send + Sync {
    /// Eindeutige Identität dieses Plugins.
    fn id(&self) -> PluginId;

    /// Menschenlesbare Kurzbeschreibung (1–2 Sätze).
    fn beschreibung(&self) -> &str;

    /// Autoritätsstufe der primären Operation dieses Plugins.
    fn autoritaet(&self) -> Autoritaet;

    /// Wird unmittelbar nach dem Laden aufgerufen.
    ///
    /// Fehler verhindern das Laden des Plugins, destabilisieren aber
    /// nicht das Gesamtsystem.
    async fn initialisieren(&self, ctx: &PluginKontext) -> Ergebnis<()>;

    /// Wird beim Entladen oder beim Systemshutdown aufgerufen.
    ///
    /// Gibt laufende Ressourcen frei. Fehler werden geloggt, blockieren
    /// aber den Shutdown-Prozess nicht.
    async fn herunterfahren(&self) -> Ergebnis<()>;

    /// Aktueller Gesundheitszustand — wird für `GET /api/plugins/status` abgefragt.
    fn gesundheit(&self) -> PluginGesundheit;
}
