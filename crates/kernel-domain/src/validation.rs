use std::collections::{BTreeMap, HashSet};

use crate::error::DomainError;

/// Trims a required text value and rejects empty or whitespace-only inputs.
pub fn normalize_required_text(value: &str, field: &'static str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::BlankField { field });
    }
    Ok(trimmed.to_string())
}

/// Trims an optional text value; rejects `Some(...)` if it becomes blank after trimming.
pub fn normalize_optional_text(
    value: Option<&str>,
    field: &'static str,
) -> Result<Option<String>, DomainError> {
    match value {
        None => Ok(None),
        Some(raw) => Ok(Some(normalize_required_text(raw, field)?)),
    }
}

/// Trims keys and values in a string mapping and drops entries where either side is blank.
pub fn normalize_string_mapping(map: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut normalized = BTreeMap::new();
    for (raw_key, raw_val) in map {
        let key = raw_key.trim();
        let val = raw_val.trim();
        if !key.is_empty() && !val.is_empty() {
            normalized.insert(key.to_string(), val.to_string());
        }
    }
    normalized
}

/// Trims paths, drops blank entries, and deduplicates while preserving first-seen order.
pub fn dedupe_paths<I, S>(paths: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for raw in paths {
        let trimmed = raw.as_ref().trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            result.push(trimmed.to_string());
        }
    }
    result
}
