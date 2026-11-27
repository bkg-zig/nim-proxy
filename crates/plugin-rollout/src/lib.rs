//! # plugin-rollout
//!
//! Deterministisches Feature-Flag-System mit Rollout-Kanal-Hierarchie.
//!
//! Konzept aus `vendor/headroom/crates/headroom-core/src/rollout.rs` —
//! vollständige Neu-Implementierung.
//!
//! Kanal-Hierarchie: Stable ≤ Beta ≤ Canary ≤ Dev
//! Ein Feature das für `Beta` verfügbar ist, ist auch in Canary und Dev aktiv.

use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── FeatureSpec ───────────────────────────────────────────────────────────────

/// Spezifikation eines einzelnen Feature-Flags.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureSpec {
    /// Eindeutiger Feature-Name.
    pub name: String,
    /// Frühester Kanal ab dem dieses Feature verfügbar ist.
    pub verfuegbar_ab: RolloutKanal,
    /// Kurze Beschreibung für Audit-Logs.
    pub beschreibung: String,
}

// ── RolloutSnapshot ───────────────────────────────────────────────────────────

/// Unveränderlicher Schnappschuss der Feature-Registry.
///
/// Deterministisch: SHA-256-Digest über alle Feature-Namen und Kanäle.
/// Gleiche Registry → gleicher Digest (Audit-Nachweis).
#[derive(Debug, Clone, Serialize)]
pub struct RolloutSnapshot {
    /// Geordnete Feature-Liste (alphabetisch nach Name).
    pub features: Vec<FeatureSpec>,
    /// SHA-256-Digest der Feature-Registry — deterministisch.
    pub digest: String,
    /// Aktiv gewerteter Rollout-Kanal dieses Deployments.
    pub aktiver_kanal: RolloutKanal,
}

impl RolloutSnapshot {
    /// Erstellt einen neuen Snapshot und berechnet den Digest.
    pub fn neu(mut features: Vec<FeatureSpec>, aktiver_kanal: RolloutKanal) -> Self {
        features.sort_by(|a, b| a.name.cmp(&b.name));
        let digest = digest_berechnen(&features, aktiver_kanal);
        Self {
            features,
            digest,
            aktiver_kanal,
        }
    }

    /// Gibt zurück ob ein Feature im aktuellen Kanal aktiv ist.
    ///
    /// Ein Feature ist aktiv wenn `feature.verfuegbar_ab ≤ aktiver_kanal`.
    pub fn ist_aktiv(&self, name: &str) -> bool {
        self.features
            .iter()
            .find(|f| f.name == name)
            .is_some_and(|f| f.verfuegbar_ab <= self.aktiver_kanal)
    }

    /// Alle aktiven Feature-Namen.
    pub fn aktive_features(&self) -> Vec<&str> {
        self.features
            .iter()
            .filter(|f| f.verfuegbar_ab <= self.aktiver_kanal)
            .map(|f| f.name.as_str())
            .collect()
    }
}

/// Berechnet einen SHA-256-Digest über alle Features und den Rollout-Kanal.
///
/// **Deterministisch** zwischen Prozess-Neustarts: gleiche Registry und
/// gleicher Kanal → gleicher Digest, unabhängig von `RandomState`-Seeding.
///
/// Format: `sha256:<hex>` — kompatibel mit headroom's `digest_value`.
fn digest_berechnen(features: &[FeatureSpec], kanal: RolloutKanal) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as FmtWrite;

    // Kanonische Eingabe: features alphabetisch sortiert (Aufruf-Invariante),
    // dann Kanal — getrennt durch `\0` um Kollisionen zu verhindern.
    let mut eingabe = String::new();
    for f in features {
        let _ = write!(eingabe, "{}\x00{:?}\x00", f.name, f.verfuegbar_ab);
    }
    let _ = write!(eingabe, "kanal={:?}", kanal);

    let hash = Sha256::digest(eingabe.as_bytes());
    let mut hex = String::with_capacity(hash.len() * 2);
    for byte in hash {
        let _ = write!(hex, "{byte:02x}");
    }
    format!("sha256:{hex}")
}

// ── RolloutVerwaltungPlugin ───────────────────────────────────────────────────

/// Plugin das Feature-Flags und Rollout-Kanäle verwaltet.
pub struct RolloutVerwaltungPlugin {
    snapshot: std::sync::RwLock<Arc<RolloutSnapshot>>,
}

impl RolloutVerwaltungPlugin {
    pub fn neu(features: Vec<FeatureSpec>, kanal: RolloutKanal) -> Arc<Self> {
        Arc::new(Self {
            snapshot: std::sync::RwLock::new(Arc::new(RolloutSnapshot::neu(features, kanal))),
        })
    }

    /// Aktueller Snapshot — lock-free für Lesezugriffe.
    pub fn snapshot(&self) -> Arc<RolloutSnapshot> {
        self.snapshot.read().unwrap().clone()
    }

    /// Gibt zurück ob ein Feature aktiv ist.
    pub fn ist_aktiv(&self, name: &str) -> bool {
        self.snapshot().ist_aktiv(name)
    }
}

#[async_trait]
impl NimPlugin for RolloutVerwaltungPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "rollout-verwaltung",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Deterministisches Feature-Flag-System mit Kanal-Hierarchie und SHA-256-Digest."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalLesend
    }
    async fn initialisieren(&self, ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!(kanal = %ctx.aktiver_kanal, "RolloutVerwaltung initialisiert");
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

    fn test_features() -> Vec<FeatureSpec> {
        vec![
            FeatureSpec {
                name: "stable-feat".into(),
                verfuegbar_ab: RolloutKanal::Stable,
                beschreibung: "Stable Feature".into(),
            },
            FeatureSpec {
                name: "beta-feat".into(),
                verfuegbar_ab: RolloutKanal::Beta,
                beschreibung: "Beta Feature".into(),
            },
            FeatureSpec {
                name: "canary-feat".into(),
                verfuegbar_ab: RolloutKanal::Canary,
                beschreibung: "Canary Feature".into(),
            },
        ]
    }

    #[test]
    fn stable_kanal_nur_stable_features() {
        let snap = RolloutSnapshot::neu(test_features(), RolloutKanal::Stable);
        assert!(snap.ist_aktiv("stable-feat"));
        assert!(!snap.ist_aktiv("beta-feat"));
        assert!(!snap.ist_aktiv("canary-feat"));
    }

    #[test]
    fn beta_kanal_stable_und_beta() {
        let snap = RolloutSnapshot::neu(test_features(), RolloutKanal::Beta);
        assert!(snap.ist_aktiv("stable-feat"));
        assert!(snap.ist_aktiv("beta-feat"));
        assert!(!snap.ist_aktiv("canary-feat"));
    }

    #[test]
    fn dev_kanal_alle_aktiv() {
        let snap = RolloutSnapshot::neu(test_features(), RolloutKanal::Dev);
        assert!(snap.ist_aktiv("stable-feat"));
        assert!(snap.ist_aktiv("beta-feat"));
        assert!(snap.ist_aktiv("canary-feat"));
    }

    #[test]
    fn digest_deterministisch() {
        let s1 = RolloutSnapshot::neu(test_features(), RolloutKanal::Beta);
        let s2 = RolloutSnapshot::neu(test_features(), RolloutKanal::Beta);
        assert_eq!(s1.digest, s2.digest);
    }

    #[test]
    fn digest_aendert_sich_bei_anderem_kanal() {
        let s1 = RolloutSnapshot::neu(test_features(), RolloutKanal::Stable);
        let s2 = RolloutSnapshot::neu(test_features(), RolloutKanal::Beta);
        assert_ne!(s1.digest, s2.digest);
    }

    #[test]
    fn features_alphabetisch_sortiert() {
        let snap = RolloutSnapshot::neu(test_features(), RolloutKanal::Dev);
        let namen: Vec<&str> = snap.features.iter().map(|f| f.name.as_str()).collect();
        let mut sortiert = namen.clone();
        sortiert.sort();
        assert_eq!(namen, sortiert);
    }
}
