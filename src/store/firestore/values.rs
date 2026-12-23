//! Plain JSON to and from Firestore's typed values.

use serde_json::{Map, Value, json};

/// The fields of a document. `object` is a JSON object.
pub fn fields_from_json(object: Value) -> Value {
    match object {
        Value::Object(fields) => fields.into_iter().map(|(name, value)| (name, from_json(value))).collect(),
        _ => unreachable!("a document is an object"),
    }
}

fn from_json(value: Value) -> Value {
    match value {
        Value::Null => json!({ "nullValue": null }),
        Value::Bool(value) => json!({ "booleanValue": value }),
        Value::Number(number) if number.is_f64() => json!({ "doubleValue": number }),
        Value::Number(number) => json!({ "integerValue": number.to_string() }),
        Value::String(text) => json!({ "stringValue": text }),
        Value::Array(items) => {
            json!({ "arrayValue": { "values": items.into_iter().map(from_json).collect::<Vec<_>>() } })
        }
        Value::Object(_) => json!({ "mapValue": { "fields": fields_from_json(value) } }),
    }
}

/// None for a kind of value `from_json` never makes.
pub fn fields_to_json(fields: &Value) -> Option<Map<String, Value>> {
    fields.as_object()?.iter().map(|(name, value)| Some((name.clone(), to_json(value)?))).collect()
}

/// Firestore leaves out `values` and `fields` when they are empty.
fn to_json(value: &Value) -> Option<Value> {
    let (kind, value) = value.as_object()?.iter().next()?;
    match kind.as_str() {
        "nullValue" => Some(Value::Null),
        "booleanValue" | "doubleValue" | "stringValue" => Some(value.clone()),
        "integerValue" => value.as_str()?.parse::<i64>().ok().map(Value::from),
        "arrayValue" => match value.get("values") {
            Some(items) => items.as_array()?.iter().map(to_json).collect::<Option<Vec<_>>>().map(Value::from),
            None => Some(json!([])),
        },
        "mapValue" => match value.get("fields") {
            Some(fields) => fields_to_json(fields).map(Value::from),
            None => Some(json!({})),
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_value_comes_back_as_it_was() {
        let object = json!({
            "null": null, "bool": true, "whole": 3, "half": 2.5, "text": "a",
            "list": [1, { "deep": "b" }, {}], "empty": [],
        });
        let fields = fields_from_json(object.clone());
        assert_eq!(fields["whole"], json!({ "integerValue": "3" }));
        assert_eq!(fields["half"], json!({ "doubleValue": 2.5 }));
        assert_eq!(fields_to_json(&fields).map(Value::from), Some(object));
    }

    #[test]
    fn empty_lists_and_maps_may_leave_out_their_contents() {
        let fields = json!({ "list": { "arrayValue": {} }, "map": { "mapValue": {} } });
        assert_eq!(fields_to_json(&fields).map(Value::from), Some(json!({ "list": [], "map": {} })));
        assert_eq!(fields_to_json(&json!({ "bytes": { "bytesValue": "" } })), None);
    }
}
