//! Live-Zone-Dispatcher: erkennt welcher Teil des Prompts komprimiert werden darf.
//!
//! Invariante I2: `system` und historische Turns werden NIEMALS modifiziert.
//! Nur der letzte User-Message-Block und Tool-Result-Blöcke sind die „Live-Zone".

use serde_json::Value;

/// Ergebnis der Live-Zone-Erkennung.
#[derive(Debug, Clone)]
pub struct LiveZone {
    /// Index des ersten Live-Zone-Messages in `messages[]`.
    pub start_index: usize,
    /// Gesamtzahl der Messages.
    pub gesamt: usize,
}

impl LiveZone {
    /// `true` wenn die gegebene Message-Position in der Live-Zone liegt.
    pub fn ist_live(&self, index: usize) -> bool {
        index >= self.start_index
    }

    /// Anzahl eingefrorener (unveränderlicher) Messages.
    pub fn eingefroren(&self) -> usize {
        self.start_index
    }
}

/// Identifiziert die Live-Zone in einem Chat-Completions-Body.
///
/// Die Live-Zone beginnt bei der letzten User-Message. Alle Messages davor
/// (inklusive system, historische turns) sind eingefroren — Invariante I2+I3.
///
/// Gibt `None` zurück wenn kein gültiges `messages`-Array vorhanden ist oder
/// alle Messages eingefroren sind (kein Kompressionsgewinn möglich).
pub fn identifizieren(body: &Value) -> Option<LiveZone> {
    let messages = body.get("messages")?.as_array()?;
    let gesamt = messages.len();

    if gesamt == 0 {
        return None;
    }

    // Letzte User-Message oder Tool-Result-Message finden.
    let live_start = messages
        .iter()
        .enumerate()
        .rev()
        .find(|(_, msg)| {
            matches!(
                msg.get("role").and_then(|r| r.as_str()),
                Some("user") | Some("tool")
            )
        })
        .map(|(i, _)| i)?;

    // Wenn die Live-Zone das erste Message wäre, gibt es keinen Gewinn.
    if live_start == 0 {
        return None;
    }

    Some(LiveZone {
        start_index: live_start,
        gesamt,
    })
}

/// Schätzt die Token-Anzahl eines Texts via Wort-/Byte-Heuristik.
///
/// Grobe Näherung: 1 Token ≈ 4 Zeichen (englisch). Ausreichend für
/// die Token-Budget-Entscheidung (Invariante I5).
pub fn token_schaetzung(text: &str) -> usize {
    (text.len() / 4).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_zone_erkennt_letzte_user_message() {
        let body = json!({
            "messages": [
                {"role": "system", "content": "You are helpful."},
                {"role": "user", "content": "Erste Frage"},
                {"role": "assistant", "content": "Erste Antwort"},
                {"role": "user", "content": "Zweite Frage"}
            ]
        });
        let zone = identifizieren(&body).unwrap();
        assert_eq!(zone.start_index, 3);
        assert_eq!(zone.gesamt, 4);
        assert_eq!(zone.eingefroren(), 3);
        assert!(zone.ist_live(3));
        assert!(!zone.ist_live(0));
        assert!(!zone.ist_live(2));
    }

    #[test]
    fn live_zone_bei_nur_system_und_user_ist_none() {
        // Nur system + user am Anfang → start_index = 1, aber kein Einfrieren
        let body = json!({
            "messages": [
                {"role": "user", "content": "Erste Frage"}
            ]
        });
        // start_index würde 0 sein → None
        assert!(identifizieren(&body).is_none());
    }

    #[test]
    fn leere_messages_gibt_none() {
        let body = json!({"messages": []});
        assert!(identifizieren(&body).is_none());
    }

    #[test]
    fn i3_invariante_system_immer_eingefroren() {
        let body = json!({
            "messages": [
                {"role": "system", "content": "System-Prompt"},
                {"role": "user", "content": "Frage"}
            ]
        });
        let zone = identifizieren(&body).unwrap();
        // System ist immer eingefroren
        assert!(!zone.ist_live(0));
    }

    #[test]
    fn token_schaetzung_nicht_null() {
        assert!(token_schaetzung("") >= 1);
        assert!(token_schaetzung("hello world") > 0);
    }
}
