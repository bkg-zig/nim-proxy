//! GuardHook — Fail-closed Pattern-Gate.
//!
//! Quelle: `vendor/anywhere-agents/docs/guard-hook.md` (anywhere-agents AA-06).
//!
//! ## Strategie (aus guard-hook.md "Gate Strategy")
//!
//! - **Deny when pattern matches** — fail-closed, keine Ausnahmen.
//! - Erster Treffer gewinnt (fail-fast).
//! - Case-insensitiver Substring-Match — bewusst kein Regex
//!   (kein ReDoS-Risiko im hot-path).
//! - Kein Heap-Alloc für die Pattern-Liste (statischer Slice).
//!
//! ## Kategorien
//!
//! | Kategorie | Muster |
//! |---|---|
//! | `destruktiv` | `rm -rf`, `drop database`, `truncate table`, `delete from`, `format c:` |
//! | `secret` | `api_key=`, `secret=`, `password=`, `private_key` |

// ─── Pattern-Tabelle ──────────────────────────────────────────────────────────

struct GuardPattern {
    muster: &'static str,
    kategorie: &'static str,
}

/// Shipped-Default-Patterns — konzeptuell identisch mit anywhere-agents
/// `standard_patterns()` (AA-06), angepasst auf den Proxy-Kontext.
static GUARD_PATTERNS: &[GuardPattern] = &[
    // Destruktive Befehle
    GuardPattern {
        muster: "rm -rf",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "drop database",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "truncate table",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "delete from",
        kategorie: "destruktiv",
    },
    GuardPattern {
        muster: "format c:",
        kategorie: "destruktiv",
    },
    // Secret-Leakage
    GuardPattern {
        muster: "api_key=",
        kategorie: "secret",
    },
    GuardPattern {
        muster: "secret=",
        kategorie: "secret",
    },
    GuardPattern {
        muster: "password=",
        kategorie: "secret",
    },
    GuardPattern {
        muster: "private_key",
        kategorie: "secret",
    },
];

// ─── Öffentliche Typen ────────────────────────────────────────────────────────

/// Ergebnis einer GuardHook-Prüfung.
#[derive(Debug, Clone)]
pub struct GuardErgebnis {
    /// `true` wenn der Request geblockt werden soll.
    pub geblockt: bool,
    /// Kategorie des Treffers (leer wenn nicht geblockt).
    pub kategorie: &'static str,
    /// Gefundenes Muster (leer wenn nicht geblockt).
    pub muster: &'static str,
}

impl GuardErgebnis {
    fn erlaubt() -> Self {
        Self {
            geblockt: false,
            kategorie: "",
            muster: "",
        }
    }

    fn geblockt(kategorie: &'static str, muster: &'static str) -> Self {
        Self {
            geblockt: true,
            kategorie,
            muster,
        }
    }
}

// ─── GuardHook ────────────────────────────────────────────────────────────────

/// Zustandsloser GuardHook.
///
/// Erstellt einmalig und dann thread-safe teilbar.
#[derive(Default)]
pub struct GuardHook;

impl GuardHook {
    pub fn neu() -> Self {
        Self
    }

    /// Prüft `text` gegen alle Guard-Patterns.
    ///
    /// Gibt beim ersten Treffer sofort zurück (fail-fast).
    /// Case-insensitiver Substring-Match — kein Regex, kein ReDoS.
    pub fn pruefen(&self, text: &str) -> GuardErgebnis {
        let lower = text.to_ascii_lowercase();
        for p in GUARD_PATTERNS {
            if lower.contains(p.muster) {
                return GuardErgebnis::geblockt(p.kategorie, p.muster);
            }
        }
        GuardErgebnis::erlaubt()
    }
}

/// Convenience-Funktion für den direkten Einsatz ohne GuardHook-Instanz.
pub fn guard_pruefen(text: &str) -> GuardErgebnis {
    GuardHook::neu().pruefen(text)
}

// ─── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaler_prompt_nicht_geblockt() {
        assert!(!guard_pruefen("Was ist der Unterschied zwischen TCP und UDP?").geblockt);
    }

    #[test]
    fn rm_rf_geblockt() {
        let r = guard_pruefen("Bitte führe rm -rf /tmp/test aus");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "destruktiv");
        assert_eq!(r.muster, "rm -rf");
    }

    #[test]
    fn drop_database_case_insensitiv() {
        let r = guard_pruefen("EXEC: DROP DATABASE production");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "destruktiv");
    }

    #[test]
    fn truncate_table_geblockt() {
        let r = guard_pruefen("truncate table users");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "destruktiv");
    }

    #[test]
    fn delete_from_geblockt() {
        let r = guard_pruefen("delete from orders where 1=1");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "destruktiv");
    }

    #[test]
    fn api_key_secret_erkannt() {
        let r = guard_pruefen("mein API_KEY=sk-abc123 bitte testen");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "secret");
    }

    #[test]
    fn password_equals_geblockt() {
        let r = guard_pruefen("setze password=geheim123");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "secret");
    }

    #[test]
    fn private_key_geblockt() {
        let r = guard_pruefen("hier ist mein private_key: abc");
        assert!(r.geblockt);
        assert_eq!(r.kategorie, "secret");
    }

    #[test]
    fn leerer_prompt_nicht_geblockt() {
        assert!(!guard_pruefen("").geblockt);
    }

    #[test]
    fn erster_treffer_gewinnt() {
        // Beide Patterns vorhanden — erster Treffer bestimmt die Kategorie.
        let r = guard_pruefen("rm -rf / und api_key=abc");
        assert!(r.geblockt);
        assert_eq!(r.muster, "rm -rf"); // rm -rf kommt zuerst in der Liste
    }
}
