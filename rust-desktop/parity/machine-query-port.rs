//! Rust implementation of the typed C# inventory query.
#![forbid(unsafe_code)]

use std::cmp::Ordering;

use icu_casemap::CaseMapper;
use icu_collator::{Collator, options::CollatorOptions};
use serde_json::Value;

const NULL_REFERENCE: &str = "System.NullReferenceException: Object reference not set.";
const NULL_SOURCE: &str = "System.ArgumentNullException: source";

fn text<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row.get(key).map_or(Some(""), Value::as_str)
}

fn integer(row: &Value, key: &str) -> i64 {
    row[key].as_i64().unwrap_or_default()
}

fn cpu(row: &Value) -> f64 {
    let value = &row["cpu"];
    value["$num"]
        .as_str()
        .and_then(|special| special.parse().ok())
        .or_else(|| value.as_f64())
        .unwrap_or_default()
}

fn memory_percent(row: &Value) -> f64 {
    let max = integer(row, "maxmem");
    if max > 0 {
        integer(row, "mem") as f64 / max as f64 * 100.0
    } else {
        0.0
    }
}

fn compare_double(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b)
        .unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

fn ordinal_key(text: &str) -> Vec<u16> {
    let mapper = CaseMapper::new();
    let upper = |c| match c {
        'ı' | 'ſ' => c,
        _ => mapper.simple_uppercase(c),
    };
    text.chars()
        .map(upper)
        .collect::<String>()
        .encode_utf16()
        .collect()
}

fn matches_search(row: &Value, query: &[u16], raw: &str) -> Result<bool, String> {
    let contains = |text: &str| {
        ordinal_key(text)
            .windows(query.len())
            .any(|part| part == query)
    };
    let field_matches = |key| {
        text(row, key)
            .map(contains)
            .ok_or_else(|| NULL_REFERENCE.to_owned())
    };

    let tags = row["tags"].as_str().unwrap_or_default().split(';');
    Ok(field_matches("name")?
        || integer(row, "vmid").to_string().contains(raw)
        || field_matches("NodeName")?
        || field_matches("ServerName")?
        || tags.map(str::trim).any(contains))
}

/// The generated bridge passes serialized MachineData objects. Return the original
/// objects in query order so C# deserializes them and recomputes the derived properties.
pub fn apply(
    source: Option<Vec<Value>>,
    search: Option<String>,
    type_index: i64,
    status_index: i64,
    sort_index: i64,
) -> Result<Vec<Value>, String> {
    let search = search.as_deref().ok_or(NULL_REFERENCE)?.trim();
    let source = source.ok_or(NULL_SOURCE)?;
    let query = ordinal_key(search);
    let mut rows = Vec::with_capacity(source.len());
    for row in source {
        if row.is_null() {
            return Err(NULL_REFERENCE.to_owned());
        }
        let is_lxc = text(&row, "Type") == Some("lxc");
        let kind_matches = !matches!(type_index, 1 | 2) || is_lxc == (type_index == 2);
        let status_matches = match status_index {
            1 => text(&row, "status") == Some("running"),
            2 => text(&row, "status") == Some("stopped"),
            _ => true,
        };
        if !kind_matches || !status_matches {
            continue;
        }
        if query.is_empty() || matches_search(&row, &query, search)? {
            rows.push(row);
        }
    }

    // The recorded Linux baseline runs with the root (C.UTF-8) culture.
    let collator = Collator::try_new(Default::default(), CollatorOptions::default())
        .map_err(|error| format!("Unable to load root collation: {error}"))?;
    let compare_text = |a: &Value, b: &Value, key| match (text(a, key), text(b, key)) {
        (Some(a), Some(b)) => collator.compare(a, b),
        (a, b) => a.is_some().cmp(&b.is_some()),
    };
    let by_name = |a: &Value, b: &Value| compare_text(a, b, "name");
    match sort_index {
        1 => rows.sort_by_key(|row| integer(row, "vmid")),
        2 => rows.sort_by(|a, b| compare_double(cpu(b), cpu(a)).then_with(|| by_name(a, b))),
        3 => rows.sort_by(|a, b| {
            compare_double(memory_percent(b), memory_percent(a)).then_with(|| by_name(a, b))
        }),
        4 => rows.sort_by(|a, b| compare_text(a, b, "status").then_with(|| by_name(a, b))),
        5 => rows.sort_by(|a, b| {
            integer(b, "uptime")
                .cmp(&integer(a, "uptime"))
                .then_with(|| by_name(a, b))
        }),
        _ => rows.sort_by_cached_key(|row| text(row, "name").map(ordinal_key)),
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn searches_trimmed_tags_and_keeps_equal_keys_in_source_order() -> Result<(), String> {
        let rows = vec![
            json!({"vmid": 2, "name": "Web", "tags": " ; Réseau ; ", "cpu": 0.5}),
            json!({"vmid": 1, "name": "Web", "tags": "réseau", "cpu": 0.5}),
        ];
        assert_eq!(
            apply(Some(rows.clone()), Some(" RÉSEAU ".into()), 0, 0, 2)?,
            rows
        );
        Ok(())
    }

    #[test]
    fn preserves_null_source_and_search_errors() {
        assert_eq!(
            apply(None, Some(String::new()), 0, 0, 0),
            Err(NULL_SOURCE.into())
        );
        assert_eq!(apply(None, None, 0, 0, 0), Err(NULL_REFERENCE.into()));
    }
}
