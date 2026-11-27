//! CCR-Cache (Compress-Cache-Retrieve).
//!
//! Portiert von `vendor/headroom/crates/headroom-core/src/ccr/` (Rust).
//!
//! Kernidee: Wenn ein Transform Daten komprimiert, wird das Original hier
//! unter einem deterministischen Hash gecacht. Der Client kann das Original
//! später über den Hash abrufen — verlustfrei am Ende, obwohl der Draht
//! eine komprimierte Version trägt.
//!
//! ## Design-Entscheidungen vs. headroom
//!
//! | headroom | skill-router |
//! |---|---|
//! | BLAKE3 als Hash | SHA-256 (bereits im Workspace) |
//! | Redis + SQLite Backends | Nur In-Memory (Session-Scale reicht) |
//! | 24 Hex-Chars BLAKE3 | 24 Hex-Chars SHA-256 (Prefix) |
//!
//! ## Eigenschaften
//!
//! - **Sliding-Window-TTL:** jeder erfolgreiche `get`-Aufruf startet den Timer neu
//! - **Absolute Max-Lifetime:** 8× die Idle-TTL schützt vor ewigem Pinning
//! - **Lazy Eviction:** abgelaufene Einträge werden beim nächsten `get` entfernt
//! - **TOCTOU-Schutz:** `remove_if` hält den DashMap-Shard-Lock während Prüfung+Entfernung

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use sha2::{Digest, Sha256};

// ─── Konstanten ────────────────────────────────────────────────────────────────

/// Standard-Kapazität: 1000 Einträge (identisch mit headroom Python).
pub const STANDARD_KAPAZITAET: usize = 1000;

/// Standard Idle-TTL: 30 Minuten (identisch mit headroom).
pub const STANDARD_TTL: Duration = Duration::from_secs(1800);

/// Absoluter Lifetime-Multiplikator: 8× die Idle-TTL.
pub const MAX_LIFETIME_FAKTOR: u32 = 8;

/// Gibt die absolute Max-Lifetime für eine gegebene Idle-TTL zurück.
pub fn max_lifetime_fuer(idle_ttl: Duration) -> Duration {
    idle_ttl.saturating_mul(MAX_LIFETIME_FAKTOR)
}

// ─── Trait ─────────────────────────────────────────────────────────────────────

/// Pluggable CCR-Speicher-Backend.
///
/// `Send + Sync` damit der Store hinter einem `Arc` geteilt werden kann.
pub trait CcrStore: Send + Sync {
    /// Speichert `payload` unter `hash`. Idempotent: gleicher Hash → Payload überschrieben.
    fn speichern(&self, hash: &str, payload: &str);

    /// Gibt den gespeicherten Payload zurück, oder `None` wenn fehlt oder abgelaufen.
    fn abrufen(&self, hash: &str) -> Option<String>;

    /// Anzahl der aktiven Einträge (informativ).
    fn anzahl(&self) -> usize;

    /// `true` wenn keine Einträge vorhanden.
    fn ist_leer(&self) -> bool {
        self.anzahl() == 0
    }
}

// ─── In-Memory-Implementierung ─────────────────────────────────────────────────

#[derive(Clone)]
struct Eintrag {
    payload: String,
    eingefuegt: Instant,
    letzter_zugriff: Instant,
}

impl Eintrag {
    fn ist_abgelaufen(&self, ttl: Duration, max_lifetime: Duration) -> bool {
        self.letzter_zugriff.elapsed() > ttl || self.eingefuegt.elapsed() > max_lifetime
    }
}

/// In-Memory CCR-Store, backed by [`DashMap`] für sharded concurrent access.
///
/// Distinkte Keys contendieren nie auf dem Read-Pfad. Einziger
/// Serialisierungspunkt ist die FIFO-Queue für Kapazitäts-Eviction.
pub struct InMemoryCcrStore {
    map: DashMap<String, Eintrag>,
    reihenfolge: Mutex<VecDeque<String>>,
    ttl: Duration,
    max_lifetime: Duration,
    kapazitaet: usize,
}

impl InMemoryCcrStore {
    /// Standard: 1000 Einträge, 30 Minuten Idle-TTL.
    pub fn neu() -> Self {
        Self::mit_kapazitaet_und_ttl(STANDARD_KAPAZITAET, STANDARD_TTL)
    }

    /// `ttl` = Idle-Fenster; absolute Max-Lifetime = `MAX_LIFETIME_FAKTOR × ttl`.
    pub fn mit_kapazitaet_und_ttl(kapazitaet: usize, ttl: Duration) -> Self {
        Self::mit_kapazitaet_und_ttls(kapazitaet, ttl, max_lifetime_fuer(ttl))
    }

    /// Volle Kontrolle: Idle-Fenster und absolute Max-Lifetime separat festlegen.
    pub fn mit_kapazitaet_und_ttls(
        kapazitaet: usize,
        ttl: Duration,
        max_lifetime: Duration,
    ) -> Self {
        Self {
            map: DashMap::with_capacity(kapazitaet),
            reihenfolge: Mutex::new(VecDeque::with_capacity(kapazitaet)),
            ttl,
            max_lifetime,
            kapazitaet,
        }
    }

    fn evict_bis_unter_kapazitaet(&self) {
        let mut guard = self
            .reihenfolge
            .lock()
            .expect("CCR Reihenfolge-Mutex vergiftet");
        while self.map.len() >= self.kapazitaet {
            let Some(aeltester) = guard.pop_front() else {
                break;
            };
            self.map.remove(&aeltester);
        }
    }
}

impl Default for InMemoryCcrStore {
    fn default() -> Self {
        Self::neu()
    }
}

impl CcrStore for InMemoryCcrStore {
    fn speichern(&self, hash: &str, payload: &str) {
        // Schnellpfad: bereits vorhanden → Payload überschreiben, Queue unverändert.
        if let Some(mut existing) = self.map.get_mut(hash) {
            let now = Instant::now();
            existing.payload = payload.to_string();
            existing.eingefuegt = now;
            existing.letzter_zugriff = now;
            return;
        }
        if self.map.len() >= self.kapazitaet {
            self.evict_bis_unter_kapazitaet();
        }
        let now = Instant::now();
        let eintrag = Eintrag {
            payload: payload.to_string(),
            eingefuegt: now,
            letzter_zugriff: now,
        };
        let vorher = self.map.insert(hash.to_string(), eintrag);
        if vorher.is_none() {
            self.reihenfolge
                .lock()
                .expect("CCR Reihenfolge-Mutex vergiftet")
                .push_back(hash.to_string());
        }
    }

    fn abrufen(&self, hash: &str) -> Option<String> {
        if let Some(mut eintrag) = self.map.get_mut(hash) {
            if !eintrag.ist_abgelaufen(self.ttl, self.max_lifetime) {
                eintrag.letzter_zugriff = Instant::now();
                return Some(eintrag.payload.clone());
            }
        } else {
            return None;
        }
        // TOCTOU-sicher: `remove_if` hält den Shard-Lock über Prüfung + Entfernung.
        let entfernt = self
            .map
            .remove_if(hash, |_, e| e.ist_abgelaufen(self.ttl, self.max_lifetime))
            .is_some();
        if entfernt {
            None
        } else {
            self.map.get(hash).map(|e| e.payload.clone())
        }
    }

    fn anzahl(&self) -> usize {
        self.map.len()
    }
}

// ─── Hash-Hilfsfunktionen ───────────────────────────────────────────────────────

/// Berechnet den kanonischen CCR-Schlüssel für `payload`.
///
/// SHA-256 → erste 24 Hex-Zeichen (96 Bit, kollisionsresistent
/// für die bounded LRU-Population des Proxy).
pub fn ccr_schluessel(payload: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(payload);
    let result = hasher.finalize();
    hex::encode(&result[..12]) // 12 Bytes = 24 Hex-Zeichen
}

/// Standard-Marker `<<ccr:HASH>>` der in komprimierte Inhalte injiziert wird.
pub fn ccr_marker(hash: &str) -> String {
    format!("<<ccr:{hash}>>")
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speichern_und_abrufen_liefert_payload() {
        let store = InMemoryCcrStore::neu();
        store.speichern("abc123", r#"[{"id":1}]"#);
        assert_eq!(store.abrufen("abc123"), Some(r#"[{"id":1}]"#.to_string()));
    }

    #[test]
    fn fehlender_hash_liefert_none() {
        let store = InMemoryCcrStore::neu();
        assert_eq!(store.abrufen("niemals_gespeichert"), None);
    }

    #[test]
    fn speichern_ueberschreibt_gleichen_hash() {
        let store = InMemoryCcrStore::neu();
        store.speichern("h", "erster");
        store.speichern("h", "zweiter");
        assert_eq!(store.abrufen("h"), Some("zweiter".to_string()));
        assert_eq!(store.anzahl(), 1);
    }

    #[test]
    fn kapazitaet_evictiert_aeltesten() {
        let store = InMemoryCcrStore::mit_kapazitaet_und_ttl(2, STANDARD_TTL);
        store.speichern("a", "1");
        store.speichern("b", "2");
        store.speichern("c", "3");
        assert_eq!(store.anzahl(), 2);
        assert_eq!(store.abrufen("a"), None);
        assert_eq!(store.abrufen("b"), Some("2".to_string()));
        assert_eq!(store.abrufen("c"), Some("3".to_string()));
    }

    #[test]
    fn abgelaufene_eintraege_werden_bei_abruf_entfernt() {
        let store = InMemoryCcrStore::mit_kapazitaet_und_ttl(10, Duration::from_millis(1));
        store.speichern("a", "1");
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(store.abrufen("a"), None);
    }

    #[test]
    fn store_ist_send_und_sync() {
        fn pruefe_send_sync<T: Send + Sync>() {}
        pruefe_send_sync::<InMemoryCcrStore>();
    }

    #[test]
    fn ccr_schluessel_ist_24_hex_zeichen() {
        let k = ccr_schluessel(b"hallo welt");
        assert_eq!(k.len(), 24);
        assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn ccr_schluessel_ist_deterministisch() {
        assert_eq!(ccr_schluessel(b"gleich"), ccr_schluessel(b"gleich"));
    }

    #[test]
    fn ccr_schluessel_unterscheidet_payloads() {
        assert_ne!(ccr_schluessel(b"alpha"), ccr_schluessel(b"beta"));
    }

    #[test]
    fn marker_format_ist_festgelegt() {
        assert_eq!(ccr_marker("abc123"), "<<ccr:abc123>>");
    }
}
