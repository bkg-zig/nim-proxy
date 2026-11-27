//! Plugin-Registry: thread-safe, Hot-Plug-fähig.
//!
//! Die Registry hält alle aktiven Plugins in einem [`RegistrySnapshot`].
//! Lesezugriffe während der normalen Request-Verarbeitung sind lock-free
//! dank [`arc_swap::ArcSwap`]. Lade- und Entlade-Operationen serialisiert
//! ein `tokio::sync::Mutex`.
//!
//! # Hot-Plug
//!
//! Beim Laden oder Entladen eines Plugins wird ein neuer Snapshot konstruiert
//! und atomar ausgetauscht. Laufende Requests sehen noch den alten Snapshot;
//! neue Requests sehen sofort den neuen — ohne Downtime, ohne Mutex im
//! Request-Pfad.
//!
//! # Isolation
//!
//! Jeder Plugin-Aufruf im Request-Pfad ist mit `catch_unwind` +
//! `AssertUnwindSafe` umschlossen. Ein panikierendes Plugin destabilisiert
//! nicht den Proxy; es wird als [`PluginGesundheit::Fehlerhaft`] markiert.

use std::sync::Arc;

use arc_swap::ArcSwap;
use tokio::sync::Mutex;

use crate::fehler::{Ergebnis, PluginFehler};
use crate::typen::{NimPlugin, PluginGesundheit, PluginId};

// ── RegistrySnapshot ─────────────────────────────────────────────────────────

/// Unveränderlicher Schnappschuss der aktiven Plugin-Sammlung.
///
/// Jeder Lesezugriff aus dem Request-Pfad holt sich via
/// [`PluginRegistry::snapshot`] einen `Arc` auf diesen Typ —
/// lock-free, ohne Mutex.
#[derive(Clone)]
pub struct RegistrySnapshot {
    /// Alle aktiven Plugins in Lade-Reihenfolge.
    pub alle: Vec<Arc<dyn NimPlugin>>,
    /// SHA-256-Digest der Plugin-Namen und Versionen — für Audit und Drift-Erkennung.
    pub digest: String,
}

impl RegistrySnapshot {
    /// Leerer Snapshot — kein Plugin aktiv.
    pub fn leer() -> Arc<Self> {
        Arc::new(Self {
            alle: Vec::new(),
            digest: digest_berechnen(&[]),
        })
    }

    /// Anzahl der aktiven Plugins.
    pub fn len(&self) -> usize {
        self.alle.len()
    }

    /// `true` wenn keine Plugins aktiv sind.
    pub fn is_empty(&self) -> bool {
        self.alle.is_empty()
    }

    /// Gesundheitszustand aller Plugins als Liste von (Name, Gesundheit)-Paaren.
    pub fn gesundheits_report(&self) -> Vec<(String, PluginGesundheit)> {
        self.alle
            .iter()
            .map(|p| (p.id().name.to_owned(), p.gesundheit()))
            .collect()
    }
}

/// Berechnet einen SHA-256-Digest über Namen und Versionen aller Plugins.
///
/// **Deterministisch**: gleiche Plugin-Menge in gleicher Reihenfolge → identischer Digest
/// zwischen Prozess-Neustarts und über Maschinen hinweg.
///
/// Format: `sha256:<hex>` — identisch mit dem headroom-Rollout-Digest-Format
/// (`vendor/headroom/crates/headroom-core/src/rollout.rs`, `digest_value`).
fn digest_berechnen(plugins: &[Arc<dyn NimPlugin>]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as FmtWrite;

    // Kanonische Eingabe: `name@version;` — gleiche Struktur wie headroom's Registry-Digest.
    let mut eingabe = String::new();
    for p in plugins {
        let id = p.id();
        let _ = write!(eingabe, "{}@{};", id.name, id.version);
    }

    let hash = Sha256::digest(eingabe.as_bytes());
    let mut hex = String::with_capacity(hash.len() * 2);
    for byte in hash {
        let _ = write!(hex, "{byte:02x}");
    }
    format!("sha256:{hex}")
}

// ── PluginRegistry ────────────────────────────────────────────────────────────

/// Thread-safe Hot-Plug-fähige Plugin-Registry.
///
/// # Beispiel
///
/// ```rust,ignore
/// let registry = PluginRegistry::neu();
/// // Plugins laden (serialisiert via internen Mutex):
/// registry.plugin_laden(mein_plugin).await?;
/// // Snapshot im Request-Pfad lesen (lock-free):
/// let snap = registry.snapshot();
/// for plugin in &snap.alle { /* ... */ }
/// ```
pub struct PluginRegistry {
    /// Aktueller Snapshot — lock-free lesbar.
    snapshot: ArcSwap<RegistrySnapshot>,
    /// Serialisiert Lade- und Entlade-Operationen.
    lade_sperre: Mutex<()>,
}

impl PluginRegistry {
    /// Erstellt eine neue, leere Registry.
    pub fn neu() -> Self {
        Self {
            snapshot: ArcSwap::new(RegistrySnapshot::leer()),
            lade_sperre: Mutex::new(()),
        }
    }

    /// Aktueller Snapshot für den Request-Pfad — lock-free.
    ///
    /// Der zurückgegebene `Guard` hält einen starken Verweis auf den
    /// aktuellen Snapshot; er wird nicht ungültig wenn zwischenzeitlich
    /// ein neues Plugin geladen wird.
    pub fn snapshot(&self) -> arc_swap::Guard<Arc<RegistrySnapshot>> {
        self.snapshot.load()
    }

    /// Lädt ein Plugin in die Registry.
    ///
    /// Ruft [`NimPlugin::initialisieren`] auf. Schlägt die Initialisierung
    /// fehl, wird `Err(PluginFehler::Initialisierung)` zurückgegeben und
    /// der Snapshot bleibt unverändert.
    ///
    /// Ist bereits ein Plugin mit demselben Namen aktiv, wird es ersetzt.
    pub async fn plugin_laden(
        &self,
        plugin: Arc<dyn NimPlugin>,
        ctx: &crate::typen::PluginKontext,
    ) -> Ergebnis<()> {
        let _sperre = self.lade_sperre.lock().await;

        // Initialisierung außerhalb des Snapshots — Fehler blockiert nicht das System.
        plugin
            .initialisieren(ctx)
            .await
            .map_err(|e| PluginFehler::Initialisierung(format!("{}: {e}", plugin.id().name)))?;

        // Snapshot atomar austauschen: altes Plugin gleichen Namens entfernen,
        // neues anhängen.
        let aktuell = self.snapshot.load();
        let name = plugin.id().name;
        let mut neue_plugins: Vec<Arc<dyn NimPlugin>> = aktuell
            .alle
            .iter()
            .filter(|p| p.id().name != name)
            .cloned()
            .collect();
        neue_plugins.push(plugin);

        let digest = digest_berechnen(&neue_plugins);
        let neuer_snapshot = Arc::new(RegistrySnapshot {
            alle: neue_plugins,
            digest,
        });
        self.snapshot.store(neuer_snapshot);

        Ok(())
    }

    /// Entlädt ein Plugin aus der Registry.
    ///
    /// Ruft [`NimPlugin::herunterfahren`] auf. Fehler werden geloggt,
    /// das Plugin wird unabhängig davon aus dem Snapshot entfernt.
    pub async fn plugin_entladen(&self, name: &str) -> Ergebnis<()> {
        let _sperre = self.lade_sperre.lock().await;

        let aktuell = self.snapshot.load();
        let zu_entladen = aktuell
            .alle
            .iter()
            .find(|p| p.id().name == name)
            .cloned()
            .ok_or_else(|| PluginFehler::NichtGefunden(name.to_owned()))?;

        // Herunterfahren versuchen — Fehler wird geloggt, aber nicht propagiert
        // (Entladen darf den Shutdown nicht blockieren).
        if let Err(e) = zu_entladen.herunterfahren().await {
            tracing::warn!(
                plugin = name,
                fehler = %e,
                "Plugin-Herunterfahren mit Fehler — wird trotzdem aus Registry entfernt"
            );
        }

        let verbleibende: Vec<Arc<dyn NimPlugin>> = aktuell
            .alle
            .iter()
            .filter(|p| p.id().name != name)
            .cloned()
            .collect();

        let digest = digest_berechnen(&verbleibende);
        let neuer_snapshot = Arc::new(RegistrySnapshot {
            alle: verbleibende,
            digest,
        });
        self.snapshot.store(neuer_snapshot);

        Ok(())
    }

    /// Liefert die ID aller aktiven Plugins.
    pub fn aktive_plugin_ids(&self) -> Vec<PluginId> {
        self.snapshot.load().alle.iter().map(|p| p.id()).collect()
    }
}

impl Default for PluginRegistry {
    fn default() -> Self {
        Self::neu()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fehler::Ergebnis;
    use crate::typen::{Autoritaet, PluginGesundheit, PluginId, PluginKontext, RolloutKanal};

    /// Minimal-Plugin für Tests.
    struct TestPlugin {
        name: &'static str,
        gesundheit: PluginGesundheit,
    }

    #[async_trait::async_trait]
    impl NimPlugin for TestPlugin {
        fn id(&self) -> PluginId {
            PluginId {
                name: self.name,
                version: "0.1.0",
                rollout: RolloutKanal::Stable,
            }
        }

        fn beschreibung(&self) -> &str {
            "Test-Plugin"
        }

        fn autoritaet(&self) -> Autoritaet {
            Autoritaet::LokalLesend
        }

        async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
            Ok(())
        }

        async fn herunterfahren(&self) -> Ergebnis<()> {
            Ok(())
        }

        fn gesundheit(&self) -> PluginGesundheit {
            self.gesundheit.clone()
        }
    }

    /// Erstellt einen minimalen PluginKontext für Tests.
    fn test_kontext() -> PluginKontext {
        PluginKontext {
            http: Arc::new(reqwest::Client::new()),
            data_dir: std::path::PathBuf::from("/tmp/test-plugin-core"),
            aktiver_kanal: RolloutKanal::Dev,
        }
    }

    #[tokio::test]
    async fn leere_registry_hat_null_plugins() {
        let registry = PluginRegistry::neu();
        assert!(registry.snapshot().is_empty());
        assert_eq!(registry.snapshot().len(), 0);
    }

    #[tokio::test]
    async fn plugin_laden_und_in_snapshot_sichtbar() {
        let registry = PluginRegistry::neu();
        let ctx = test_kontext();
        let plugin: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
            name: "test-alpha",
            gesundheit: PluginGesundheit::Gesund,
        });

        registry.plugin_laden(plugin, &ctx).await.unwrap();

        let snap = registry.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap.alle[0].id().name, "test-alpha");
    }

    #[tokio::test]
    async fn zwei_plugins_laden_eines_entladen_eines_bleibt() {
        let registry = PluginRegistry::neu();
        let ctx = test_kontext();

        let alpha: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
            name: "alpha",
            gesundheit: PluginGesundheit::Gesund,
        });
        let beta: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
            name: "beta",
            gesundheit: PluginGesundheit::Gesund,
        });

        registry.plugin_laden(alpha, &ctx).await.unwrap();
        registry.plugin_laden(beta, &ctx).await.unwrap();
        assert_eq!(registry.snapshot().len(), 2);

        registry.plugin_entladen("alpha").await.unwrap();

        let snap = registry.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap.alle[0].id().name, "beta");
    }

    #[tokio::test]
    async fn unbekanntes_plugin_entladen_gibt_fehler() {
        let registry = PluginRegistry::neu();
        let result = registry.plugin_entladen("existiert-nicht").await;
        assert!(matches!(result, Err(PluginFehler::NichtGefunden(_))));
    }

    #[tokio::test]
    async fn digest_aendert_sich_beim_laden() {
        let registry = PluginRegistry::neu();
        let ctx = test_kontext();
        let digest_vorher = registry.snapshot().digest.clone();

        let plugin: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
            name: "gamma",
            gesundheit: PluginGesundheit::Gesund,
        });
        registry.plugin_laden(plugin, &ctx).await.unwrap();

        let digest_nachher = registry.snapshot().digest.clone();
        assert_ne!(
            digest_vorher, digest_nachher,
            "Digest muss sich beim Laden ändern"
        );
    }

    #[tokio::test]
    async fn gleichnamiges_plugin_wird_ersetzt() {
        let registry = PluginRegistry::neu();
        let ctx = test_kontext();

        let v1: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
            name: "ersetzbares",
            gesundheit: PluginGesundheit::Gesund,
        });
        let v2: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
            name: "ersetzbares",
            gesundheit: PluginGesundheit::Degradiert("test-degradiert".into()),
        });

        registry.plugin_laden(v1, &ctx).await.unwrap();
        assert_eq!(registry.snapshot().len(), 1);

        registry.plugin_laden(v2, &ctx).await.unwrap();
        // Immer noch 1 Plugin — das alte wurde ersetzt.
        let snap = registry.snapshot();
        assert_eq!(snap.len(), 1);
        assert!(matches!(
            snap.alle[0].gesundheit(),
            PluginGesundheit::Degradiert(_)
        ));
    }

    #[tokio::test]
    async fn gesundheits_report_enthält_alle_plugins() {
        let registry = PluginRegistry::neu();
        let ctx = test_kontext();

        for name in ["p1", "p2", "p3"] {
            let p: Arc<dyn NimPlugin> = Arc::new(TestPlugin {
                name,
                gesundheit: PluginGesundheit::Gesund,
            });
            registry.plugin_laden(p, &ctx).await.unwrap();
        }

        let report = registry.snapshot().gesundheits_report();
        assert_eq!(report.len(), 3);
        assert!(report.iter().all(|(_, g)| *g == PluginGesundheit::Gesund));
    }
}
