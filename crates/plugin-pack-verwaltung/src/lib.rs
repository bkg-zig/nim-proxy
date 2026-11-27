//! # plugin-pack-verwaltung
//!
//! Pack-System, Drift-Erkennung, Lock-Datei und Credential-URL-Schutz.
//!
//! Konzept aus `vendor/anywhere-agents/` AA-01..10 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **PackEintrag:** `{name, source, git_ref}` — eindeutig identifizierbar.
//! - **Drift-Erkennung:** vergleicht aktuelle Lock-Datei mit erwarteten Hashes.
//! - **Lock-Datei:** festes Format, atomisches Schreiben, append-only-freundlich.
//! - **Credential-URL-Schutz:** Passwörter und Tokens werden aus URLs maskiert.
//! - **Multi-Scope:** `Global`, `Workspace`, `Project` — Überschreibungsreihenfolge.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── PackScope ─────────────────────────────────────────────────────────────────

/// Geltungsbereich einer Pack-Konfiguration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackScope {
    /// Systemweit — niedrigste Priorität.
    Global,
    /// Workspace-spezifisch.
    Workspace,
    /// Projekt-spezifisch — höchste Priorität.
    Project,
}

// ── PackEintrag ───────────────────────────────────────────────────────────────

/// Ein einzelner Pack-Eintrag.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackEintrag {
    /// Eindeutiger Pack-Name (kein Leerzeichen, nur ASCII).
    pub name: String,
    /// Quell-URL. Credentials werden für Logs maskiert (→ `url_maskiert()`).
    pub source: String,
    /// Git-Referenz (Branch, Tag oder SHA).
    pub git_ref: String,
    /// Geltungsbereich.
    pub scope: PackScope,
}

impl PackEintrag {
    /// Gibt die maskierte URL zurück — Passwörter und Tokens entfernt.
    ///
    /// `https://user:GEHEIM@host/repo` → `https://user:***@host/repo`
    pub fn url_maskiert(&self) -> String {
        maskiere_credentials(&self.source)
    }

    /// Berechnet den deterministischen Digest des Eintrags.
    pub fn digest(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut state = std::collections::hash_map::DefaultHasher::new();
        self.name.hash(&mut state);
        self.source.hash(&mut state);
        self.git_ref.hash(&mut state);
        format!("{:016x}", state.finish())
    }
}

/// Maskiert Credential-Informationen in einer URL.
///
/// Unterstützt `user:passwort@` und `token@` Muster.
pub fn maskiere_credentials(url: &str) -> String {
    // Einfache Heuristik: alles zwischen `://` und `@` nach dem ersten `:` maskieren.
    if let Some(at_pos) = url.find('@') {
        if let Some(schema_ende) = url.find("://") {
            let nach_schema = schema_ende + 3;
            if nach_schema < at_pos {
                let vor_schema = &url[..nach_schema];
                let credentials = &url[nach_schema..at_pos];
                let nach_at = &url[at_pos..];
                // Nur den Teil nach dem ersten ':' maskieren (Passwort/Token).
                let maskiert = if let Some(doppelpunkt) = credentials.find(':') {
                    let user = &credentials[..doppelpunkt];
                    format!("{user}:***")
                } else {
                    "***".into()
                };
                return format!("{vor_schema}{maskiert}{nach_at}");
            }
        }
    }
    url.to_owned()
}

// ── LockEintrag ───────────────────────────────────────────────────────────────

/// Eintrag in der Lock-Datei — fixiert einen Pack auf einen Digest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LockEintrag {
    pub name: String,
    pub digest: String,
    pub git_ref: String,
}

// ── DriftBericht ──────────────────────────────────────────────────────────────

/// Drift-Erkennung: Unterschied zwischen aktuellem Zustand und Lock-Datei.
#[derive(Debug, Clone, Serialize)]
pub struct DriftBericht {
    /// Packs die in der Lock-Datei fehlen.
    pub fehlende_locks: Vec<String>,
    /// Packs mit abweichendem Digest.
    pub abweichende_digests: Vec<String>,
    /// Packs in Lock-Datei die nicht mehr im Pack-Verzeichnis sind.
    pub verwaiste_locks: Vec<String>,
    /// Kein Drift — Lock-Datei und aktuelle Packs stimmen überein.
    pub kein_drift: bool,
}

impl DriftBericht {
    fn leer_bei_packs(packs: &[PackEintrag], locks: &[LockEintrag]) -> Self {
        let pack_map: HashMap<&str, &PackEintrag> =
            packs.iter().map(|p| (p.name.as_str(), p)).collect();
        let lock_map: HashMap<&str, &LockEintrag> =
            locks.iter().map(|l| (l.name.as_str(), l)).collect();

        let fehlende_locks: Vec<String> = packs
            .iter()
            .filter(|p| !lock_map.contains_key(p.name.as_str()))
            .map(|p| p.name.clone())
            .collect();

        let abweichende_digests: Vec<String> = packs
            .iter()
            .filter_map(|p| {
                lock_map
                    .get(p.name.as_str())
                    .filter(|l| l.digest != p.digest())
                    .map(|_| p.name.clone())
            })
            .collect();

        let verwaiste_locks: Vec<String> = locks
            .iter()
            .filter(|l| !pack_map.contains_key(l.name.as_str()))
            .map(|l| l.name.clone())
            .collect();

        let kein_drift = fehlende_locks.is_empty()
            && abweichende_digests.is_empty()
            && verwaiste_locks.is_empty();

        Self {
            fehlende_locks,
            abweichende_digests,
            verwaiste_locks,
            kein_drift,
        }
    }
}

// ── PackVerwaltung ────────────────────────────────────────────────────────────

/// Interner Pack-Verwalter — verwaltete Packs und Lock-Datei.
struct PackVerwaltung {
    packs: Vec<PackEintrag>,
    lock_eintraege: Vec<LockEintrag>,
}

impl PackVerwaltung {
    fn neu() -> Self {
        Self {
            packs: Vec::new(),
            lock_eintraege: Vec::new(),
        }
    }

    /// Fügt einen Pack hinzu (Scope-Deduplizierung: Project > Workspace > Global).
    fn pack_hinzufuegen(&mut self, eintrag: PackEintrag) {
        // Wenn ein Pack mit gleichem Namen und kleinerem Scope existiert, wird er ersetzt.
        if let Some(pos) = self.packs.iter().position(|p| p.name == eintrag.name) {
            if eintrag.scope >= self.packs[pos].scope {
                self.packs[pos] = eintrag;
            }
        } else {
            self.packs.push(eintrag);
        }
    }

    /// Erstellt Lock-Einträge aus aktuellen Packs.
    fn lock_datei_erstellen(&mut self) {
        self.lock_eintraege = self
            .packs
            .iter()
            .map(|p| LockEintrag {
                name: p.name.clone(),
                digest: p.digest(),
                git_ref: p.git_ref.clone(),
            })
            .collect();
    }

    fn drift_pruefen(&self) -> DriftBericht {
        DriftBericht::leer_bei_packs(&self.packs, &self.lock_eintraege)
    }
}

// ── PackVerwaltungPlugin ──────────────────────────────────────────────────────

/// Plugin für Pack-Verwaltung, Drift-Erkennung und Lock-File-Management.
pub struct PackVerwaltungPlugin {
    intern: tokio::sync::Mutex<PackVerwaltung>,
}

impl PackVerwaltungPlugin {
    pub fn neu() -> Arc<Self> {
        Arc::new(Self {
            intern: tokio::sync::Mutex::new(PackVerwaltung::neu()),
        })
    }

    /// Fügt einen Pack hinzu.
    pub async fn pack_hinzufuegen(&self, eintrag: PackEintrag) {
        self.intern.lock().await.pack_hinzufuegen(eintrag);
    }

    /// Erstellt die Lock-Datei aus den aktuellen Packs.
    pub async fn lock_datei_erstellen(&self) {
        self.intern.lock().await.lock_datei_erstellen();
    }

    /// Prüft auf Drift zwischen Packs und Lock-Datei.
    pub async fn drift_pruefen(&self) -> DriftBericht {
        self.intern.lock().await.drift_pruefen()
    }
}

#[async_trait]
impl NimPlugin for PackVerwaltungPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "pack-verwaltung",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "Pack-System mit Drift-Erkennung, Lock-Datei, Multi-Scope und Credential-URL-Schutz."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::SessionErforderlich
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("PackVerwaltungPlugin initialisiert");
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

    fn pack(name: &str, scope: PackScope) -> PackEintrag {
        PackEintrag {
            name: name.into(),
            source: format!("https://github.com/org/{name}.git"),
            git_ref: "main".into(),
            scope,
        }
    }

    #[test]
    fn credential_maskierung_mit_passwort() {
        let url = "https://user:geheim123@github.com/repo.git";
        let maskiert = maskiere_credentials(url);
        assert!(maskiert.contains("user:***"));
        assert!(!maskiert.contains("geheim123"));
    }

    #[test]
    fn credential_maskierung_ohne_credentials() {
        let url = "https://github.com/repo.git";
        assert_eq!(maskiere_credentials(url), url);
    }

    #[test]
    fn pack_digest_deterministisch() {
        let p1 = pack("test", PackScope::Global);
        let p2 = pack("test", PackScope::Global);
        assert_eq!(p1.digest(), p2.digest());
    }

    #[test]
    fn pack_digest_unterschiedlich_bei_anderem_ref() {
        let p1 = PackEintrag {
            name: "test".into(),
            source: "https://x.com/r.git".into(),
            git_ref: "main".into(),
            scope: PackScope::Global,
        };
        let p2 = PackEintrag {
            git_ref: "dev".into(),
            ..p1.clone()
        };
        assert_ne!(p1.digest(), p2.digest());
    }

    #[test]
    fn scope_ueberschreibung_project_gewinnt() {
        let mut pv = PackVerwaltung::neu();
        pv.pack_hinzufuegen(pack("p1", PackScope::Global));
        pv.pack_hinzufuegen(pack("p1", PackScope::Project));
        assert_eq!(pv.packs.len(), 1);
        assert_eq!(pv.packs[0].scope, PackScope::Project);
    }

    #[test]
    fn scope_global_ueberschreibt_nicht_project() {
        let mut pv = PackVerwaltung::neu();
        pv.pack_hinzufuegen(pack("p1", PackScope::Project));
        pv.pack_hinzufuegen(pack("p1", PackScope::Global));
        assert_eq!(pv.packs[0].scope, PackScope::Project);
    }

    #[test]
    fn kein_drift_nach_lock_erstellung() {
        let mut pv = PackVerwaltung::neu();
        pv.pack_hinzufuegen(pack("a", PackScope::Global));
        pv.lock_datei_erstellen();
        let bericht = pv.drift_pruefen();
        assert!(bericht.kein_drift);
    }

    #[test]
    fn drift_erkannt_wenn_pack_geaendert() {
        let mut pv = PackVerwaltung::neu();
        pv.pack_hinzufuegen(pack("a", PackScope::Global));
        pv.lock_datei_erstellen();
        // Pack ändern ohne neue Lock-Datei → Drift
        pv.packs[0].git_ref = "feature-branch".into();
        let bericht = pv.drift_pruefen();
        assert!(!bericht.kein_drift);
        assert!(bericht.abweichende_digests.contains(&"a".to_owned()));
    }

    #[test]
    fn drift_fehlender_lock() {
        let mut pv = PackVerwaltung::neu();
        pv.pack_hinzufuegen(pack("a", PackScope::Global));
        // Lock nicht erstellt → fehlender Lock
        let bericht = pv.drift_pruefen();
        assert!(!bericht.kein_drift);
        assert!(bericht.fehlende_locks.contains(&"a".to_owned()));
    }
}
