//! FTS5-basierter Skill-Index.
//!
//! Quellen:
//! - `vendor/skilldb/` — 180.587 Skills aus SkillsMP + skills.sh + ClawHub
//! - `vendor/AIForge/server/src/aiforge/recommender/pipeline.py` — Recommend-Pipeline
//! - `vendor/AIForge/server/src/aiforge/core/models.py` — Skill-Datenbankschema
//!
//! ## Design
//!
//! SQLite mit FTS5-Virtual-Table (bundled — kein System-SQLite nötig).
//! Keine Embeddings, kein LLM — reiner Keyword-Match.
//!
//! **Warum rusqlite statt sqlx:**
//! FTS5-Abfragen dauern <1ms. Synchron ist einfacher, sicherer und
//! ohne async-Overhead für diesen Anwendungsfall vollkommen ausreichend.
//!
//! **Warum kein fastembed-rs:**
//! skilldb braucht kein semantisches Embedding — `installs DESC` ist
//! das Qualitätssignal, Keyword-FTS5 das Such-Signal.
//!
//! ## Schema
//!
//! ```sql
//! CREATE TABLE skills (
//!     id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT,
//!     github_url TEXT, sources TEXT, installs INTEGER, category TEXT, tags TEXT
//! );
//! CREATE VIRTUAL TABLE skills_fts USING fts5(name, description, content=skills);
//! ```
//!
//! ## Cache
//!
//! SHA-256(keywords.join(" ")) → `Vec<SkillTreffer>` mit kurzer In-Memory-TTL.
//! Identische Keyword-Kombinationen treffen die DB nur einmal.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, Result as SqlResult};
use sha2::{Digest, Sha256};

// ─── Öffentliche Typen ─────────────────────────────────────────────────────────

/// Ein Skill-Treffer aus dem Index.
#[derive(Debug, Clone)]
pub struct SkillTreffer {
    /// Eindeutige ID (z.B. `owner/repo/skill-path`).
    pub id: String,
    /// Anzeigename des Skills.
    pub name: String,
    /// Kurzbeschreibung (falls vorhanden).
    pub beschreibung: Option<String>,
    /// Install-Zähler — höher = populärer.
    pub installs: i64,
    /// Warum dieser Skill vorgeschlagen wird.
    pub grund: MatchGrund,
}

/// Begründung für den Skill-Treffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchGrund {
    /// Keyword-Match in Name oder Beschreibung.
    KeywordMatch,
    /// Nur nach Popularität (kein konkreter Keyword-Match).
    Popularitaet,
}

impl MatchGrund {
    pub fn als_str(self) -> &'static str {
        match self {
            MatchGrund::KeywordMatch => "keyword-match",
            MatchGrund::Popularitaet => "popularity",
        }
    }
}

// ─── SkillIndex ────────────────────────────────────────────────────────────────

/// In-Memory-Cache-Eintrag.
struct CacheEintrag {
    treffer: Vec<SkillTreffer>,
    erstellt_at: std::time::Instant,
}

/// FTS5-basierter Skill-Index.
///
/// Thread-safe via `Mutex<Connection>`.
pub struct SkillIndex {
    conn: Mutex<Connection>,
    cache: Mutex<HashMap<String, CacheEintrag>>,
    /// Max Cache-Einträge bevor der älteste verworfen wird.
    max_cache: usize,
    /// Cache-TTL in Sekunden.
    cache_ttl_sek: u64,
}

impl SkillIndex {
    /// Erstellt einen In-Memory-Index (für Tests).
    pub fn in_memory() -> SqlResult<Self> {
        let conn = Connection::open_in_memory()?;
        let idx = Self {
            conn: Mutex::new(conn),
            cache: Mutex::new(HashMap::new()),
            max_cache: 512,
            cache_ttl_sek: 60,
        };
        idx.schema_anlegen()?;
        Ok(idx)
    }

    /// Öffnet oder erstellt eine Datei-basierte SQLite-DB am `pfad`.
    ///
    /// Schema wird idempotent angelegt. Falls `pfad` nicht existiert,
    /// wird eine leere DB erstellt — kein Panic.
    pub fn oeffnen(pfad: &Path) -> SqlResult<Self> {
        let conn = Connection::open(pfad)?;
        let idx = Self {
            conn: Mutex::new(conn),
            cache: Mutex::new(HashMap::new()),
            max_cache: 512,
            cache_ttl_sek: 60,
        };
        idx.schema_anlegen()?;
        Ok(idx)
    }

    /// Legt das Schema an falls noch nicht vorhanden.
    fn schema_anlegen(&self) -> SqlResult<()> {
        let conn = self.conn.lock().expect("SkillIndex Mutex vergiftet");
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS skills (
                id          TEXT PRIMARY KEY,
                name        TEXT NOT NULL,
                description TEXT,
                github_url  TEXT,
                sources     TEXT NOT NULL DEFAULT '',
                installs    INTEGER NOT NULL DEFAULT 0,
                category    TEXT,
                tags        TEXT
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS skills_fts
                USING fts5(name, description, content=skills, content_rowid=rowid);
            ",
        )?;
        Ok(())
    }

    /// Fügt Skills in die Datenbank ein (idempotent via `INSERT OR REPLACE`).
    ///
    /// Läuft in einer einzigen Transaktion für maximale Performance.
    pub fn eintraege_einfuegen(&self, skills: &[SkillEintrag]) -> SqlResult<usize> {
        let mut conn = self.conn.lock().expect("SkillIndex Mutex vergiftet");
        let tx = conn.transaction()?;

        let mut eingefuegt = 0usize;
        for skill in skills {
            tx.execute(
                "INSERT OR REPLACE INTO skills
                    (id, name, description, github_url, sources, installs, category, tags)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    skill.id,
                    skill.name,
                    skill.beschreibung,
                    skill.github_url,
                    skill.sources,
                    skill.installs,
                    skill.category,
                    skill.tags,
                ],
            )?;
            eingefuegt += 1;
        }

        // FTS5-Index neu aufbauen nach Batch-Insert.
        tx.execute_batch("INSERT INTO skills_fts(skills_fts) VALUES('rebuild');")?;
        tx.commit()?;
        Ok(eingefuegt)
    }

    /// Sucht Skills per FTS5-Keyword-Match.
    ///
    /// Cache-Key: SHA-256(keywords.join(" ")).
    /// Ergebnis: maximal `max_ergebnisse` Einträge, sortiert nach `installs DESC`.
    ///
    /// Bei leeren Keywords oder DB-Fehler: leerer Vec (kein Panic).
    pub fn lookup(&self, keywords: &[&str], max_ergebnisse: usize) -> Vec<SkillTreffer> {
        if keywords.is_empty() || max_ergebnisse == 0 {
            return Vec::new();
        }

        // Cache prüfen.
        let cache_key = self.cache_schluessel(keywords);
        {
            let cache = self.cache.lock().expect("Cache-Mutex vergiftet");
            if let Some(eintrag) = cache.get(&cache_key) {
                if eintrag.erstellt_at.elapsed().as_secs() < self.cache_ttl_sek {
                    return eintrag.treffer.clone();
                }
            }
        }

        let treffer = self
            .fts5_abfrage(keywords, max_ergebnisse)
            .unwrap_or_default();

        // Cache befüllen (einfach LRU: bei Überschreitung alle alten entfernen).
        {
            let mut cache = self.cache.lock().expect("Cache-Mutex vergiftet");
            if cache.len() >= self.max_cache {
                // Einfache Strategie: alten Cache wegwerfen.
                cache.clear();
            }
            cache.insert(
                cache_key,
                CacheEintrag {
                    treffer: treffer.clone(),
                    erstellt_at: std::time::Instant::now(),
                },
            );
        }

        treffer
    }

    fn fts5_abfrage(
        &self,
        keywords: &[&str],
        max_ergebnisse: usize,
    ) -> SqlResult<Vec<SkillTreffer>> {
        let conn = self.conn.lock().expect("SkillIndex Mutex vergiftet");

        // FTS5-Query: alle Keywords per OR verknüpft.
        // Format: `"wort1" OR "wort2"` — Anführungszeichen schützen vor FTS5-Sondersyntax.
        let fts_query = keywords
            .iter()
            .map(|kw| format!("\"{}\"", kw.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" OR ");

        let mut stmt = conn.prepare(
            "SELECT s.id, s.name, s.description, s.installs
             FROM skills_fts f
             JOIN skills s ON f.rowid = s.rowid
             WHERE skills_fts MATCH ?1
             ORDER BY s.installs DESC
             LIMIT ?2",
        )?;

        let treffer = stmt
            .query_map(params![fts_query, max_ergebnisse as i64], |row| {
                Ok(SkillTreffer {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    beschreibung: row.get(2)?,
                    installs: row.get(3)?,
                    grund: MatchGrund::KeywordMatch,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(treffer)
    }

    fn cache_schluessel(&self, keywords: &[&str]) -> String {
        let joined = keywords.join(" ");
        let mut hasher = Sha256::new();
        hasher.update(joined.as_bytes());
        let result = hasher.finalize();
        hex::encode(&result[..8]) // 16 Hex-Zeichen reichen für Cache-Key
    }

    /// Gibt die Anzahl der indizierten Skills zurück.
    pub fn anzahl_skills(&self) -> SqlResult<i64> {
        let conn = self.conn.lock().expect("SkillIndex Mutex vergiftet");
        conn.query_row("SELECT COUNT(*) FROM skills", [], |row| row.get(0))
    }
}

/// Eingabe-Datenstruktur für `eintraege_einfuegen`.
#[derive(Debug, Clone)]
pub struct SkillEintrag {
    pub id: String,
    pub name: String,
    pub beschreibung: Option<String>,
    pub github_url: Option<String>,
    pub sources: String,
    pub installs: i64,
    pub category: Option<String>,
    pub tags: Option<String>,
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn test_index() -> SkillIndex {
        let idx = SkillIndex::in_memory().unwrap();
        idx.eintraege_einfuegen(&[
            SkillEintrag {
                id: "owner/repo/code-review".to_string(),
                name: "code-review".to_string(),
                beschreibung: Some("Review code changes, pull requests and diffs".to_string()),
                github_url: Some("https://github.com/owner/repo".to_string()),
                sources: "skillsmp".to_string(),
                installs: 9000,
                category: Some("code-review".to_string()),
                tags: None,
            },
            SkillEintrag {
                id: "owner/repo/test-runner".to_string(),
                name: "test-runner".to_string(),
                beschreibung: Some("Run tests, validate and benchmark code".to_string()),
                github_url: None,
                sources: "skillsh".to_string(),
                installs: 5000,
                category: Some("testing".to_string()),
                tags: None,
            },
            SkillEintrag {
                id: "owner/repo/security-audit".to_string(),
                name: "security-audit".to_string(),
                beschreibung: Some("Audit security vulnerabilities in code".to_string()),
                github_url: None,
                sources: "clawhub".to_string(),
                installs: 3000,
                category: Some("security".to_string()),
                tags: None,
            },
        ])
        .unwrap();
        idx
    }

    #[test]
    fn fts5_findet_korrekten_skill() {
        let idx = test_index();
        let treffer = idx.lookup(&["review"], 3);
        assert!(!treffer.is_empty());
        assert!(treffer.iter().any(|t| t.name.contains("code-review")));
    }

    #[test]
    fn sortierung_nach_installs() {
        let idx = test_index();
        let treffer = idx.lookup(&["code"], 3);
        // code-review hat 9000 installs, muss zuerst kommen
        assert!(!treffer.is_empty());
        assert_eq!(treffer[0].installs, 9000);
    }

    #[test]
    fn leere_keywords_geben_leeren_vec() {
        let idx = test_index();
        assert!(idx.lookup(&[], 3).is_empty());
    }

    #[test]
    fn kein_treffer_gibt_leeren_vec() {
        let idx = test_index();
        let treffer = idx.lookup(&["xyzzy_nonexistent_keyword_abc"], 3);
        assert!(treffer.is_empty());
    }

    #[test]
    fn cache_hit_bei_zweitem_aufruf() {
        let idx = test_index();
        let erste = idx.lookup(&["security"], 3);
        let zweite = idx.lookup(&["security"], 3);
        assert_eq!(erste.len(), zweite.len());
        if !erste.is_empty() {
            assert_eq!(erste[0].id, zweite[0].id);
        }
    }

    #[test]
    fn anzahl_skills_korrekt() {
        let idx = test_index();
        assert_eq!(idx.anzahl_skills().unwrap(), 3);
    }

    #[test]
    fn max_ergebnisse_limitiert_ausgabe() {
        let idx = test_index();
        // "code" trifft mindestens code-review und security-audit (beide haben "code" in description)
        let treffer = idx.lookup(&["code"], 1);
        assert!(treffer.len() <= 1);
    }
}
