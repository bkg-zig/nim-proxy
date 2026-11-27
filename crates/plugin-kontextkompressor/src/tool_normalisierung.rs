//! Tool-Definition-Normalisierung: deterministischer Cache-Key.
//!
//! Alpha-Sort `tools[]` nach Name + rekursives JSON-Schema-Key-Sorting.
//! Invariante I7: Tool-Descriptions werden nicht verändert, nur sortiert.

use serde_json::Value;

/// Normalisiert `tools[]` in einem Chat-Completions-Body für deterministischen Cache-Key.
///
/// Gibt den unveränderten Body zurück wenn keine `tools`-Liste vorhanden ist.
pub fn normalisieren(mut body: Value) -> Value {
    let Some(tools) = body.get_mut("tools").and_then(|t| t.as_array_mut()) else {
        return body;
    };

    // Alpha-Sort nach `function.name`.
    tools.sort_by(|a, b| {
        let name_a = a
            .get("function")
            .and_then(|f| f.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        let name_b = b
            .get("function")
            .and_then(|f| f.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        name_a.cmp(name_b)
    });

    // Rekursives Key-Sorting der JSON-Schema-Objekte.
    for tool in tools.iter_mut() {
        if let Some(schema) = tool
            .get_mut("function")
            .and_then(|f| f.get_mut("parameters"))
        {
            *schema = json_keys_sortieren(schema.clone());
        }
    }

    body
}

/// Sortiert alle Schlüssel eines JSON-Objekts rekursiv alphabetisch.
///
/// Invariante I4: Deterministisch — gleiche Eingabe → gleiche Ausgabe.
fn json_keys_sortieren(wert: Value) -> Value {
    match wert {
        Value::Object(map) => {
            let mut sortiert: serde_json::Map<String, Value> = serde_json::Map::new();
            let mut schlussel: Vec<String> = map.keys().cloned().collect();
            schlussel.sort();
            for k in schlussel {
                let v = map[&k].clone();
                sortiert.insert(k, json_keys_sortieren(v));
            }
            Value::Object(sortiert)
        }
        Value::Array(arr) => Value::Array(arr.into_iter().map(json_keys_sortieren).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tools_werden_nach_name_sortiert() {
        let body = json!({
            "tools": [
                {"type": "function", "function": {"name": "zebra", "parameters": {}}},
                {"type": "function", "function": {"name": "alpha", "parameters": {}}},
            ]
        });
        let result = normalisieren(body);
        let tools = result["tools"].as_array().unwrap();
        assert_eq!(tools[0]["function"]["name"], "alpha");
        assert_eq!(tools[1]["function"]["name"], "zebra");
    }

    #[test]
    fn json_schema_keys_sortiert() {
        let schema = json!({"z_field": 1, "a_field": 2, "m_field": 3});
        let sortiert = json_keys_sortieren(schema);
        let keys: Vec<&str> = sortiert
            .as_object()
            .unwrap()
            .keys()
            .map(|s| s.as_str())
            .collect();
        assert_eq!(keys, vec!["a_field", "m_field", "z_field"]);
    }

    #[test]
    fn kein_tools_feld_unveraendert() {
        let body = json!({"model": "test", "messages": []});
        let result = normalisieren(body.clone());
        assert_eq!(result, body);
    }

    #[test]
    fn i4_determinismus_gleiche_eingabe_gleiche_ausgabe() {
        let body = json!({
            "tools": [
                {"type": "function", "function": {"name": "b_tool", "parameters": {"z": 1, "a": 2}}},
                {"type": "function", "function": {"name": "a_tool", "parameters": {}}},
            ]
        });
        let r1 = normalisieren(body.clone());
        let r2 = normalisieren(body);
        assert_eq!(r1, r2);
    }
}
