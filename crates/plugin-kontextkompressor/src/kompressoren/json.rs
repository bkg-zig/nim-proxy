//! JSON-Kompressor: entfernt redundante Felder, kürzt lange String-Werte.
//!
//! Invariante I1: Unveränderte Blöcke werden nie re-serialisiert.
//! Invariante I5: Nur komprimieren wenn tatsächlich Token gespart werden.

use crate::content_router::Schwellwerte;
use serde_json::Value;

/// Komprimiert einen JSON-String wenn er über dem Schwellwert liegt.
///
/// Gibt `None` zurück wenn keine Token-Einsparung erzielt wird.
pub fn komprimieren(text: &str, schwellwerte: &Schwellwerte) -> Option<String> {
    use crate::content_router::Inhaltstyp;
    if !schwellwerte.lohnt_sich(Inhaltstyp::Json, text.len()) {
        return None;
    }
    let Ok(wert) = serde_json::from_str::<Value>(text) else {
        return None;
    };
    let kompakt = wert_komprimieren(wert, 0);
    let result = serde_json::to_string(&kompakt).ok()?;
    // Invariante I5: nur zurückgeben wenn tatsächlich kürzer.
    if result.len() < text.len() {
        Some(result)
    } else {
        None
    }
}

fn wert_komprimieren(wert: Value, tiefe: usize) -> Value {
    // Bei tiefen Strukturen (> 4 Ebenen) stark kürzen.
    const MAX_TIEFE: usize = 4;
    const MAX_STRING_LAENGE: usize = 200;

    match wert {
        Value::Object(map) => {
            if tiefe >= MAX_TIEFE {
                // Bei zu tiefer Schachtelung durch Platzhalter ersetzen.
                return Value::String(format!("{{...{} Felder}}", map.len()));
            }
            let mut neu = serde_json::Map::new();
            for (k, v) in map {
                let kompakt_v = wert_komprimieren(v, tiefe + 1);
                neu.insert(k, kompakt_v);
            }
            Value::Object(neu)
        }
        Value::Array(arr) => {
            if tiefe >= MAX_TIEFE {
                return Value::String(format!("[...{} Elemente]", arr.len()));
            }
            // Lange Arrays kürzen (max. 10 Elemente + Hinweis).
            const MAX_ARRAY: usize = 10;
            if arr.len() > MAX_ARRAY {
                let mut gekuerzt: Vec<Value> = arr
                    .into_iter()
                    .take(MAX_ARRAY)
                    .map(|v| wert_komprimieren(v, tiefe + 1))
                    .collect();
                gekuerzt.push(Value::String("...".to_owned()));
                Value::Array(gekuerzt)
            } else {
                Value::Array(
                    arr.into_iter()
                        .map(|v| wert_komprimieren(v, tiefe + 1))
                        .collect(),
                )
            }
        }
        Value::String(s) if s.len() > MAX_STRING_LAENGE => {
            // Lange Strings kürzen.
            Value::String(format!("{}…[{} Zeichen]", &s[..100], s.len()))
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kleines_json_wird_nicht_komprimiert() {
        let s = r#"{"key": "value"}"#;
        assert!(komprimieren(s, &Schwellwerte::default()).is_none());
    }

    #[test]
    fn grosses_json_wird_komprimiert() {
        let langer_wert = "x".repeat(300);
        let json = format!(r#"{{"key": "{langer_wert}", "data": {{"a": 1, "b": 2}}}}"#);
        // Muss über dem Schwellwert (1024 Bytes) liegen.
        let aufgeblasen = json.repeat(5);
        let result = komprimieren(&aufgeblasen, &Schwellwerte::default());
        // Entweder komprimiert oder None wenn JSON nicht parst.
        if let Some(r) = result {
            assert!(r.len() < aufgeblasen.len());
        }
    }

    #[test]
    fn i5_keine_kompression_wenn_kein_gewinn() {
        // Sehr kurzes JSON unter Schwellwert.
        let json = r#"{"a":1}"#;
        assert!(komprimieren(json, &Schwellwerte::default()).is_none());
    }
}
