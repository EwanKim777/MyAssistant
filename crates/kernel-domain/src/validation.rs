//! 纯文本、路径列表与元数据映射归一化模块。
//!
//! 对齐原 Python 阶段 02/03 的 `app/core/validation.py` 与 `_dedupe_strings` 规则，
//! 在数据进入领域实体前统一剔除首尾空白、拒绝仅含空白的无效字符串并执行确定性去重，
//! 防止空白字符绕过长度检查污染领域状态。

use std::collections::{BTreeMap, HashSet};

use crate::error::DomainError;

/// 规范化必填文本字段：裁剪首尾空白，若结果为空则拒绝。
///
/// 用于保证“仅包含空格/制表符/换行”的输入无法进入领域实体。
pub fn normalize_required_text(value: &str, field: &'static str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::BlankField { field });
    }
    Ok(trimmed.to_string())
}

/// 规范化可选文本字段：仅在 `Some(...)` 时执行裁剪与非空校验。
///
/// - 输入为 `None` 时原样返回 `Ok(None)`；
/// - 输入为 `Some(s)` 时裁剪空白，若结果为空串则返回 [`DomainError::BlankField`]，
///   阻止无意义的纯空白字符串（如 `Some("   ")`）混入审计原因等字段。
pub fn normalize_optional_text(
    value: Option<&str>,
    field: &'static str,
) -> Result<Option<String>, DomainError> {
    match value {
        None => Ok(None),
        Some(raw) => Ok(Some(normalize_required_text(raw, field)?)),
    }
}

/// 规范化字符串键值映射：裁剪键与值的首尾空白，并丢弃任一侧为空的条目。
///
/// 返回 `BTreeMap` 而非 `HashMap`，确保键值对按字典序稳定排列，
/// 使序列化输出与相等性比较在任意运行环境下保持 100% 确定性。
pub fn normalize_string_mapping(map: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut normalized = BTreeMap::new();
    for (raw_key, raw_val) in map {
        let key = raw_key.trim();
        let val = raw_val.trim();
        // 只有键和值在裁剪后均非空时才保留，对齐 Python 宽松丢空策略。
        if !key.is_empty() && !val.is_empty() {
            normalized.insert(key.to_string(), val.to_string());
        }
    }
    normalized
}

/// 对路径或标识列表执行裁剪、去空与保序去重。
///
/// 遍历输入序列，丢弃仅含空白的条目，并以首次出现的顺序保留唯一项，
/// 同时用于清洗结果路径列表（`extracted_paths`）和子任务依赖列表（`depends_on`）。
pub fn dedupe_paths<I, S>(paths: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for raw in paths {
        let trimmed = raw.as_ref().trim();
        // 先裁剪再判重，确保 "a.rs" 与 " a.rs " 被视为同一条目且只保留第一次出现。
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            result.push(trimmed.to_string());
        }
    }
    result
}
