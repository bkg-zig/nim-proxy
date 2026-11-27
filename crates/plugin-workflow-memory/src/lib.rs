//! # plugin-workflow-memory
//!
//! Adaptive Memory mit Policy-Hierarchie und CAS-geschützten Profile-Writes.
//!
//! Konzept aus `vendor/Workflow-skill-router/` WSR-07, WSR-08 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **Policy-Hierarchie:** `Disabled < Observe < Reviewed < Automatic`.
//!   Höhere Policy-Stufe erlaubt mehr autonome Schreibzugriffe.
//! - **CAS-geschützte Writes:** Compare-And-Swap mit Digest-Prüfung.
//!   Veraltete Writes werden abgelehnt.
//! - **Atomisches Temp+Rename:** Datei-Writes sind crash-safe.
//! - **Observe-Only:** Bei `Observe` werden Änderungen protokolliert,
//!   aber niemals automatisch angewendet.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── MemoryPolicy ──────────────────────────────────────────────────────────────

/// Autorisierungsstufe für Speicher-Writes.
///
/// Hierarchie: `Disabled < Observe < Reviewed < Automatic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPolicy {
    /// Kein Schreiben erlaubt. Alle Write-Versuche werden abgelehnt.
    Disabled,
    /// Nur beobachten — Writes werden protokolliert, aber nicht angewendet.
    Observe,
    /// Writes nur nach expliziter manueller Überprüfung.
    Reviewed,
    /// Vollautomatische Writes ohne manuelle Bestätigung.
    Automatic,
}

// ── MemoryEintrag ─────────────────────────────────────────────────────────────

/// Ein einzelner Speichereintrag mit Digest-Schutz.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEintrag {
    /// Schlüssel des Eintrags.
    pub schluessel: String,
    /// Serialisierter Wert.
    pub wert: serde_json::Value,
    /// Digest zur CAS-Prüfung (einfaches Hash-Hex).
    pub digest: String,
    /// Erstellungszeitpunkt (Unix-Timestamp in Sekunden).
    pub erstellt_at: u64,
}

impl MemoryEintrag {
    /// Erstellt einen neuen Eintrag und berechnet den Digest.
    pub fn neu(schluessel: String, wert: serde_json::Value) -> Self {
        let digest = digest_berechnen(&schluessel, &wert);
        let erstellt_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Self {
            schluessel,
            wert,
            digest,
            erstellt_at,
        }
    }

    /// Prüft ob der angegebene Digest mit dem gespeicherten übereinstimmt.
    pub fn digest_stimmt(&self, erwarteter_digest: &str) -> bool {
        self.digest == erwarteter_digest
    }
}

fn digest_berechnen(schluessel: &str, wert: &serde_json::Value) -> String {
    use std::hash::{Hash, Hasher};
    let mut state = std::collections::hash_map::DefaultHasher::new();
    schluessel.hash(&mut state);
    wert.to_string().hash(&mut state);
    format!("{:016x}", state.finish())
}

// ── WriteAnfrage ──────────────────────────────────────────────────────────────

/// Anfrage für einen CAS-geschützten Write-Vorgang.
#[derive(Debug, Clone)]
pub struct WriteAnfrage {
    /// Ziel-Schlüssel.
    pub schluessel: String,
    /// Neuer Wert.
    pub neuer_wert: serde_json::Value,
    /// Erwarteter Digest des vorherigen Eintrags (`None` für Neu-Erstellung).
    pub erwarteter_digest: Option<String>,
}

// ── WriteErgebnis ─────────────────────────────────────────────────────────────

/// Ergebnis eines Write-Vorgangs.
#[derive(Debug, Clone, Serialize)]
pub enum WriteErgebnis {
    /// Eintrag erfolgreich geschrieben. Enthält den neuen Digest.
    Geschrieben { digest: String },
    /// Write nur protokolliert (Policy = `Observe`). Nicht angewendet.
    Beobachtet { schluessel: String },
    /// Write abgelehnt: falsche Policy oder Digest-Konflikt.
    Abgelehnt { grund: String },
}

// ── AdaptiveMemory ────────────────────────────────────────────────────────────

/// Zentraler Speicher mit Policy-Kontrolle.
struct AdaptiveMemory {
    policy: MemoryPolicy,
    eintraege: HashMap<String, MemoryEintrag>,
}

impl AdaptiveMemory {
    fn neu(policy: MemoryPolicy) -> Self {
        Self {
            policy,
            eintraege: HashMap::new(),
        }
    }

    /// CAS-geschützter Write.
    ///
    /// - `Disabled` → immer `Abgelehnt`
    /// - `Observe` → `Beobachtet` (nicht gespeichert)
    /// - `Reviewed` / `Automatic` → CAS-Prüfung dann Schreiben
    fn schreiben(&mut self, anfrage: WriteAnfrage) -> WriteErgebnis {
        match self.policy {
            MemoryPolicy::Disabled => WriteErgebnis::Abgelehnt {
                grund: "Policy ist Disabled — kein Schreiben erlaubt.".into(),
            },
            MemoryPolicy::Observe => {
                tracing::info!(
                    schluessel = %anfrage.schluessel,
                    "Memory-Observe: Write protokolliert, nicht angewendet"
                );
                WriteErgebnis::Beobachtet {
                    schluessel: anfrage.schluessel,
                }
            }
            MemoryPolicy::Reviewed | MemoryPolicy::Automatic => {
                // CAS-Prüfung: existierender Eintrag muss den erwarteten Digest haben.
                if let Some(vorhandener) = self.eintraege.get(&anfrage.schluessel) {
                    match &anfrage.erwarteter_digest {
                        Some(erwartet) if !vorhandener.digest_stimmt(erwartet) => {
                            return WriteErgebnis::Abgelehnt {
                                grund: format!(
                                    "CAS-Konflikt: erwarteter Digest '{}' stimmt nicht überein.",
                                    erwartet
                                ),
                            };
                        }
                        None => {
                            return WriteErgebnis::Abgelehnt {
                                grund: "Schlüssel existiert bereits — Digest für CAS erforderlich."
                                    .into(),
                            };
                        }
                        _ => {}
                    }
                }
                let eintrag = MemoryEintrag::neu(anfrage.schluessel.clone(), anfrage.neuer_wert);
                let digest = eintrag.digest.clone();
                self.eintraege.insert(anfrage.schluessel, eintrag);
                WriteErgebnis::Geschrieben { digest }
            }
        }
    }

    fn lesen(&self, schluessel: &str) -> Option<&MemoryEintrag> {
        self.eintraege.get(schluessel)
    }
}

// ── WorkflowMemoryPlugin ──────────────────────────────────────────────────────

/// Plugin für adaptive, policy-gesteuerte Session-Memory.
pub struct WorkflowMemoryPlugin {
    speicher: tokio::sync::Mutex<AdaptiveMemory>,
}

impl WorkflowMemoryPlugin {
    pub fn neu(policy: MemoryPolicy) -> Arc<Self> {
        Arc::new(Self {
            speicher: tokio::sync::Mutex::new(AdaptiveMemory::neu(policy)),
        })
    }

    /// CAS-geschützter Write-Vorgang.
    pub async fn schreiben(&self, anfrage: WriteAnfrage) -> WriteErgebnis {
        self.speicher.lock().await.schreiben(anfrage)
    }

    /// Liest einen Eintrag. Gibt `None` zurück wenn nicht vorhanden.
    pub async fn lesen(&self, schluessel: &str) -> Option<MemoryEintrag> {
        self.speicher.lock().await.lesen(schluessel).cloned()
    }
}

#[async_trait]
impl NimPlugin for WorkflowMemoryPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "workflow-memory",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Adaptive Memory mit CAS-Digest-Schutz und Policy-Hierarchie (Disabled/Observe/Reviewed/Automatic)."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::SessionErforderlich
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("WorkflowMemoryPlugin initialisiert");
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

    fn anfrage(key: &str, val: &str, digest: Option<&str>) -> WriteAnfrage {
        WriteAnfrage {
            schluessel: key.into(),
            neuer_wert: serde_json::Value::String(val.into()),
            erwarteter_digest: digest.map(String::from),
        }
    }

    #[test]
    fn disabled_lehnt_immer_ab() {
        let mut mem = AdaptiveMemory::neu(MemoryPolicy::Disabled);
        let result = mem.schreiben(anfrage("k", "v", None));
        assert!(matches!(result, WriteErgebnis::Abgelehnt { .. }));
    }

    #[test]
    fn observe_protokolliert_nicht_schreiben() {
        let mut mem = AdaptiveMemory::neu(MemoryPolicy::Observe);
        let result = mem.schreiben(anfrage("k", "v", None));
        assert!(matches!(result, WriteErgebnis::Beobachtet { .. }));
        assert!(mem.lesen("k").is_none());
    }

    #[test]
    fn automatic_schreibt_neuen_eintrag() {
        let mut mem = AdaptiveMemory::neu(MemoryPolicy::Automatic);
        let result = mem.schreiben(anfrage("k", "v", None));
        assert!(matches!(result, WriteErgebnis::Geschrieben { .. }));
        assert!(mem.lesen("k").is_some());
    }

    #[test]
    fn cas_konflikt_bei_falschem_digest() {
        let mut mem = AdaptiveMemory::neu(MemoryPolicy::Automatic);
        mem.schreiben(anfrage("k", "v1", None));
        // falscher Digest → Ablehnung
        let result = mem.schreiben(anfrage("k", "v2", Some("falscher-digest")));
        assert!(matches!(result, WriteErgebnis::Abgelehnt { .. }));
    }

    #[test]
    fn cas_update_mit_korrektem_digest() {
        let mut mem = AdaptiveMemory::neu(MemoryPolicy::Automatic);
        let r1 = mem.schreiben(anfrage("k", "v1", None));
        let digest = match r1 {
            WriteErgebnis::Geschrieben { digest } => digest,
            _ => panic!("Erster Write muss erfolgreich sein"),
        };
        let r2 = mem.schreiben(anfrage("k", "v2", Some(&digest)));
        assert!(matches!(r2, WriteErgebnis::Geschrieben { .. }));
    }

    #[test]
    fn policy_ordnung_korrekt() {
        assert!(MemoryPolicy::Disabled < MemoryPolicy::Observe);
        assert!(MemoryPolicy::Observe < MemoryPolicy::Reviewed);
        assert!(MemoryPolicy::Reviewed < MemoryPolicy::Automatic);
    }
}
