//! A JSON Schema (draft 2020-12) checker for the subset vex's schemas use:
//! `type`, `const`, `enum`, `properties`, `required`,
//! `additionalProperties`, `dependentRequired`, `items`, `minItems`,
//! `minimum`, `maximum`, `oneOf`, `anyOf` and local `$ref` (`#/$defs/...`). Any other keyword is refused, so a
//! schema cannot quietly rely on something this does not check.

use serde_json::Value;

const KNOWN: &[&str] = &[
    "$schema",
    "$id",
    "$defs",
    "$ref",
    "title",
    "description",
    "default",
    "type",
    "const",
    "enum",
    "properties",
    "required",
    "additionalProperties",
    "dependentRequired",
    "items",
    "minItems",
    "minimum",
    "maximum",
    "oneOf",
    "anyOf",
];

/// Every way `doc` breaks `schema`, as `path: problem` lines; empty when it
/// is valid.
pub fn validate(schema: &Value, doc: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    check(schema, schema, doc, "$", &mut errors);
    errors
}

fn resolve<'a>(root: &'a Value, reference: &str) -> &'a Value {
    let pointer = reference
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("only local $ref is supported: {reference}"));
    root.pointer(pointer)
        .unwrap_or_else(|| panic!("unresolved $ref {reference}"))
}

fn type_matches(name: &str, v: &Value) -> bool {
    match name {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "number" => v.is_number(),
        "integer" => v.is_i64() || v.is_u64(),
        other => panic!("unknown type {other}"),
    }
}

fn check(root: &Value, schema: &Value, v: &Value, at: &str, errors: &mut Vec<String>) {
    let Some(s) = schema.as_object() else {
        if schema == &Value::Bool(false) {
            errors.push(format!("{at}: not allowed"));
        }
        return;
    };
    for key in s.keys() {
        assert!(
            KNOWN.contains(&key.as_str()),
            "unsupported keyword {key} at {at}"
        );
    }
    if let Some(r) = s.get("$ref").and_then(Value::as_str) {
        check(root, resolve(root, r), v, at, errors);
    }
    if let Some(t) = s.get("type") {
        let names: Vec<&str> = match t {
            Value::String(n) => vec![n.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => panic!("bad type at {at}"),
        };
        if !names.iter().any(|n| type_matches(n, v)) {
            errors.push(format!("{at}: expected {names:?}, got {v}"));
            return;
        }
    }
    if let Some(c) = s.get("const")
        && c != v
    {
        errors.push(format!("{at}: expected {c}, got {v}"));
    }
    if let Some(e) = s.get("enum").and_then(Value::as_array)
        && !e.contains(v)
    {
        errors.push(format!("{at}: {v} not in {e:?}"));
    }
    if let Some(n) = v.as_f64() {
        if let Some(min) = s.get("minimum").and_then(Value::as_f64)
            && n < min
        {
            errors.push(format!("{at}: {n} < {min}"));
        }
        if let Some(max) = s.get("maximum").and_then(Value::as_f64)
            && n > max
        {
            errors.push(format!("{at}: {n} > {max}"));
        }
    }
    if let Some(obj) = v.as_object() {
        let props = s.get("properties").and_then(Value::as_object);
        if let Some(req) = s.get("required").and_then(Value::as_array) {
            for k in req.iter().filter_map(Value::as_str) {
                if !obj.contains_key(k) {
                    errors.push(format!("{at}: missing {k}"));
                }
            }
        }
        if let Some(deps) = s.get("dependentRequired").and_then(Value::as_object) {
            for (k, needs) in deps {
                if !obj.contains_key(k) {
                    continue;
                }
                for n in needs
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    if !obj.contains_key(n) {
                        errors.push(format!("{at}: {k} requires {n}"));
                    }
                }
            }
        }
        for (k, child) in obj {
            let path = format!("{at}.{k}");
            match props.and_then(|p| p.get(k)) {
                Some(sub) => check(root, sub, child, &path, errors),
                None => {
                    if let Some(extra) = s.get("additionalProperties") {
                        if extra == &Value::Bool(false) {
                            errors.push(format!("{at}: unexpected key {k}"));
                        } else {
                            check(root, extra, child, &path, errors);
                        }
                    }
                }
            }
        }
    }
    if let (Some(min), Some(arr)) = (s.get("minItems").and_then(Value::as_u64), v.as_array())
        && (arr.len() as u64) < min
    {
        errors.push(format!("{at}: {} items, fewer than {min}", arr.len()));
    }
    if let (Some(items), Some(arr)) = (s.get("items"), v.as_array()) {
        for (i, child) in arr.iter().enumerate() {
            check(root, items, child, &format!("{at}[{i}]"), errors);
        }
    }
    let passing = |subs: &Vec<Value>| {
        subs.iter()
            .filter(|sub| {
                let mut e = Vec::new();
                check(root, sub, v, at, &mut e);
                e.is_empty()
            })
            .count()
    };
    if let Some(subs) = s.get("oneOf").and_then(Value::as_array) {
        let n = passing(subs);
        if n != 1 {
            errors.push(format!("{at}: matches {n} of oneOf, not exactly 1"));
        }
    }
    if let Some(subs) = s.get("anyOf").and_then(Value::as_array)
        && passing(subs) == 0
    {
        errors.push(format!("{at}: matches none of anyOf"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_catches_what_it_claims_to() {
        let schema = json!({
            "oneOf": [{"$ref": "#/$defs/a"}, {"type": "string"}],
            "$defs": {"a": {
                "type": "object",
                "required": ["n"],
                "additionalProperties": false,
                "properties": {
                    "n": {"type": "integer", "minimum": 0},
                    "k": {"enum": ["x", "y"]},
                    "l": {"type": "array", "items": {"type": ["number", "null"]}}
                }
            }}
        });
        assert!(validate(&schema, &json!({"n": 1, "k": "x", "l": [1.5, null]})).is_empty());
        assert!(validate(&schema, &json!("s")).is_empty());
        assert!(!validate(&schema, &json!({"n": -1})).is_empty());
        assert!(!validate(&schema, &json!({"n": 1, "z": 0})).is_empty());
        assert!(!validate(&schema, &json!({"k": "x"})).is_empty());
        assert!(!validate(&schema, &json!({"n": 1, "k": "q"})).is_empty());
        assert!(!validate(&schema, &json!({"n": 1.5})).is_empty());
        assert!(!validate(&schema, &json!({"n": 1, "l": ["s"]})).is_empty());
        assert!(!validate(&schema, &json!(3)).is_empty());
    }

    #[test]
    fn dependent_required_and_min_items() {
        let schema = json!({
            "type": "object",
            "dependentRequired": {"path": ["committed"]},
            "properties": {"list": {"type": "array", "minItems": 1}}
        });
        assert!(validate(&schema, &json!({"path": "a", "committed": true})).is_empty());
        assert!(validate(&schema, &json!({"command": "x"})).is_empty());
        assert!(!validate(&schema, &json!({"path": "a"})).is_empty());
        assert!(!validate(&schema, &json!({"list": []})).is_empty());
        assert!(validate(&schema, &json!({"list": [1]})).is_empty());
    }
}
