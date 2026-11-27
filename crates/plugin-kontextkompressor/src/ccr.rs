//! CCR — Compress-Cache-Retrieve Speicher.
//!
//! Komprimierte Inhalte werden lokal gecacht. Im Prompt wird ein Marker
//! `<<ccr:HASH>>` eingefügt. Der Original-Inhalt kann per Hash abgerufen werden.
//!
//! Konzept aus `vendor/headroom/ccr/` — vollständige Neu-Implementierung in Rust.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Marker-Format das in komprimierte Prompts eingefügt wird.
pub const MARKER_PREFIX: &str = "<<ccr:";
pub const MARKER_SUFFIX: &str = ">>";

/// Standard-TTL für gecachte Inhalte.
pub const DEFAULT_TTL: Duration = Duration::from_secs(1800);

/// Erstellt einen CCR-Marker für einen gegebenen Hash.
pub fn marker(hash: &str) -> String {
    format!("{MARKER_PREFIX}{hash}{MARKER_SUFFIX}")
}

/// Einfacher Hash über den Inhalt (FNV-1a, ausreichend für Cache-Schlüssel).
pub fn inhalts_hash(text: &str) -> String {
    let mut hash: u64 = 14695981039346656037;
    for byte in text.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    format!("{hash:016x}")
}

// ── CCR-Eintrag ──────────────────────────────────────────────────────────────

struct CcrEintrag {
    original: String,
    #[allow(dead_code)]
    erstellt: Instant,
    letzter_zugriff: Instant,
}

// ── InMemoryCcrStore ──────────────────────────────────────────────────────────

/// In-Memory CCR-Speicher mit Sliding-Window TTL.
///
/// `get()` setzt den Ablauf-Zähler zurück (Sliding Window).
pub struct InMemoryCcrStore {
    eintraege: HashMap<String, CcrEintrag>,
    ttl: Duration,
    max_eintraege: usize,
}

impl InMemoryCcrStore {
    /// Erstellt einen neuen Speicher mit Standard-TTL und 1000 Einträgen Maximum.
    pub fn neu() -> Self {
        Self::mit_ttl(DEFAULT_TTL)
    }

    /// Erstellt einen neuen Speicher mit angepasster TTL.
    pub fn mit_ttl(ttl: Duration) -> Self {
        Self {
            eintraege: HashMap::new(),
            ttl,
            max_eintraege: 1000,
        }
    }

    /// Speichert einen Originalinhalt unter dem gegebenen Hash.
    ///
    /// Bei Kapazitätsüberschreitung werden älteste Einträge entfernt.
    pub fn put(&mut self, hash: String, original: String) {
        // Kapazitätscheck: älteste Einträge entfernen wenn voll.
        if self.eintraege.len() >= self.max_eintraege {
            self.evict_aelteste();
        }
        let jetzt = Instant::now();
        self.eintraege.insert(
            hash,
            CcrEintrag {
                original,
                erstellt: jetzt,
                letzter_zugriff: jetzt,
            },
        );
    }

    /// Ruft den Originalinhalt ab und setzt den Sliding-Window-Zähler zurück.
    ///
    /// Gibt `None` zurück wenn der Eintrag abgelaufen oder nicht vorhanden ist.
    pub fn get(&mut self, hash: &str) -> Option<&str> {
        // Lazy TTL-Prüfung beim Abruf.
        let abgelaufen = self
            .eintraege
            .get(hash)
            .is_some_and(|e| e.letzter_zugriff.elapsed() > self.ttl);
        if abgelaufen {
            self.eintraege.remove(hash);
            return None;
        }
        if let Some(eintrag) = self.eintraege.get_mut(hash) {
            eintrag.letzter_zugriff = Instant::now(); // Sliding Window zurücksetzen
            Some(&eintrag.original)
        } else {
            None
        }
    }

    /// Anzahl aktiver Einträge.
    pub fn len(&self) -> usize {
        self.eintraege.len()
    }

    /// `true` wenn keine Einträge vorhanden.
    pub fn is_empty(&self) -> bool {
        self.eintraege.is_empty()
    }

    fn evict_aelteste(&mut self) {
        if let Some(aeltester_key) = self
            .eintraege
            .iter()
            .min_by_key(|(_, e)| e.letzter_zugriff)
            .map(|(k, _)| k.clone())
        {
            self.eintraege.remove(&aeltester_key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_und_get_grundfunktion() {
        let mut store = InMemoryCcrStore::neu();
        let hash = inhalts_hash("test-inhalt");
        store.put(hash.clone(), "test-inhalt".to_owned());
        assert_eq!(store.get(&hash), Some("test-inhalt"));
    }

    #[test]
    fn unbekannter_hash_gibt_none() {
        let mut store = InMemoryCcrStore::neu();
        assert_eq!(store.get("unbekannt"), None);
    }

    #[test]
    fn abgelaufener_eintrag_gibt_none() {
        let mut store = InMemoryCcrStore::mit_ttl(Duration::from_nanos(1));
        let hash = inhalts_hash("kurz");
        store.put(hash.clone(), "kurz".to_owned());
        std::thread::sleep(Duration::from_millis(1));
        assert_eq!(store.get(&hash), None);
    }

    #[test]
    fn marker_format_korrekt() {
        assert_eq!(marker("abc123"), "<<ccr:abc123>>");
    }

    #[test]
    fn hash_deterministisch() {
        let h1 = inhalts_hash("gleicher text");
        let h2 = inhalts_hash("gleicher text");
        assert_eq!(h1, h2);
    }

    #[test]
    fn hash_unterschiedlich_fuer_verschiedene_inhalte() {
        let h1 = inhalts_hash("text a");
        let h2 = inhalts_hash("text b");
        assert_ne!(h1, h2);
    }

    #[test]
    fn kapazitaet_entfernt_aelteste() {
        let mut store = InMemoryCcrStore {
            eintraege: HashMap::new(),
            ttl: DEFAULT_TTL,
            max_eintraege: 2,
        };
        store.put("h1".to_owned(), "a".to_owned());
        std::thread::sleep(Duration::from_millis(1));
        store.put("h2".to_owned(), "b".to_owned());
        store.put("h3".to_owned(), "c".to_owned()); // Verdrängt h1
        assert_eq!(store.len(), 2);
    }
}
