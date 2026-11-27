//! Fehlertypen für das nim-proxy Plugin-System.
//!
//! Bibliotheksfehler werden mit [`thiserror`] typisiert modelliert.
//! An App-Grenzen (z. B. Startup-Logik) kann `anyhow` für Kontext-Anreicherung
//! verwendet werden; innerhalb von Plugin-Crates gilt ausschließlich dieser Typ.

use thiserror::Error;

/// Fehler die im Plugin-System auftreten können.
///
/// Jede Variante benennt den Kontext, sodass Aufrufer und Logs ohne
/// weiteren Stack-Trace die Ursache eingrenzen können.
#[derive(Debug, Error)]
pub enum PluginFehler {
    /// Ein Plugin konnte beim Laden nicht initialisiert werden.
    ///
    /// Der Proxy startet dennoch — das fehlgeschlagene Plugin wird als
    /// `Fehlerhaft` markiert und nicht in die aktive Middleware-Kette
    /// aufgenommen.
    #[error("Plugin-Initialisierung fehlgeschlagen: {0}")]
    Initialisierung(String),

    /// Ein Plugin konnte beim Entladen nicht sauber heruntergefahren werden.
    ///
    /// Der Zustand des Plugins wird als `Fehlerhaft` markiert; der restliche
    /// System-Shutdown wird nicht blockiert.
    #[error("Plugin-Herunterfahren fehlgeschlagen: {0}")]
    Herunterfahren(String),

    /// Ein Plugin-Aufruf hat die erlaubte Ausführungszeit überschritten.
    ///
    /// Jeder Plugin-Aufruf im Proxy-Pfad ist auf 100 ms begrenzt.
    /// Bei Überschreitung wird `Passthrough` zurückgegeben und der Request
    /// ohne Plugin-Transformation weitergeleitet.
    #[error("Plugin-Aufruf hat das Zeitlimit überschritten")]
    Timeout,

    /// Ein Plugin konnte in der Registry nicht registriert werden.
    #[error("Plugin-Registrierung fehlgeschlagen: {0}")]
    RegistrierungFehlgeschlagen(String),

    /// Ein Plugin mit diesem Namen ist nicht in der Registry bekannt.
    #[error("Unbekanntes Plugin: {0}")]
    NichtGefunden(String),

    /// Interner Fehler: ein Plugin-Aufruf hat paniert.
    ///
    /// Der Panic wurde via `catch_unwind` abgefangen und isoliert.
    /// Das betroffene Plugin wird als `Fehlerhaft` markiert.
    #[error("Plugin-Panik abgefangen: {0}")]
    PanikAbgefangen(String),
}

/// Abkürzung für `Result<T, PluginFehler>` — konsistent in allen Plugin-Crates.
pub type Ergebnis<T> = Result<T, PluginFehler>;
