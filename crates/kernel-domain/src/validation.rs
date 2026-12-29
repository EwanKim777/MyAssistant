//! 纯文本、路径列表与元数据映射归一化模块。
//!
//! # 模块详细描述
//! 本模块对齐并硬化原 Python 阶段 02/03（`app/core/validation.py` 与 `_dedupe_strings`）的输入清洗规则，
//! 在任何原始字符串进入领域实体或反序列化影子结构之前，统一执行：
//! 1. 首尾 Unicode 空白裁剪（`str::trim`）；
//! 2. 纯空白字符串拒空（防止 `"   "`、"`\t\n`" 绕过非空长度校验污染领域状态）；
//! 3. 路径/依赖 ID 列表的**保序去重**（首次出现位置保留，后续重复项剔除）；
//! 4. 字符串键值字典的**双端裁剪、空项丢弃与字典序确定性存储**（`BTreeMap`）。
//!
//! # 幂等性与复杂度性质
//! - 本模块所有函数均满足**严格数学幂等性**：对任意合法输出再次调用同一归一化函数，结果逐字节恒等
//!   （由 `tests/exhaustive_invariants.rs::normalization_is_idempotent_and_json_roundtrips_preserve_invariants` 验证）。
//! - 全模块纯内存同步计算，零全局状态、零锁、零 IO。
//!
//! # 调用与依赖关系
//! - **引用了什么**：仅依赖标准库集合（`BTreeMap`、`HashSet`）与本 Crate 错误类型 [`crate::error::DomainError`]。
//! - **被什么引用**：
//!   - 本 Crate 内部：[`crate::models`]、[`crate::permissions`]、[`crate::events`]、[`crate::execution`] 四大模块的所有智能构造函数；
//!   - 下游 Crate（经 [`crate`] 根重导出）：`kernel-agents`（太子前殿清洗器）、`kernel-harness`（`Scratchpad` 槽位清洗）、`kernel-gateway`（请求预校验）。

use std::collections::{BTreeMap, HashSet};

use crate::error::DomainError;

/// 规范化必填文本字段：裁剪首尾空白，若裁剪后为空字符串则拒绝。
///
/// # 详细描述
/// 调用 `str::trim` 剥离首尾所有 Unicode 空白字符（空格、`\t`、`\r`、`\n` 等），
/// 确保仅包含空白字符的无效输入无法伪装成有效业务文本进入领域实体。
///
/// # 参数
/// - `value`：待校验与裁剪的原始字符串切片。
/// - `field`：触发校验的静态字段名标识（如 `"raw_message"`、`"tool_id"`），仅在校验失败时写入错误载荷以便精准定位违规字段。
///
/// # 返回值
/// - `Ok(String)`：已去除首尾空白且长度严格大于 `0` 的新分配规范化字符串。
/// - `Err(DomainError::BlankField { field })`：当 `value` 为空串或仅含空白字符时返回。
///
/// # 调用与依赖关系
/// - **引用了什么**：`str::trim`、[`DomainError::BlankField`]。
/// - **被什么引用**：
///   - 本模块：[`normalize_optional_text`]；
///   - [`crate::models`]：[`crate::models::DecreeId::new`]、[`crate::models::AgentIdentity::new`]、
///     [`crate::models::SanitizedDecree::new`]、[`crate::models::Decree::from_parts`]、
///     [`crate::models::SubTask::new`]、[`crate::models::CabinetDraft::new`]、
///     [`crate::models::ImperialApprovalAction::reject`]、[`crate::models::ImperialApprovalAction::direct_override`]；
///   - [`crate::permissions`]：[`crate::permissions::ResourceId::new`]、
///     [`crate::permissions::ResourceKind::tool`]、[`crate::permissions::ResourceKind::skill`]、
///     [`crate::permissions::ResourceKind::system_capability`]、[`crate::permissions::SkillAssessmentReport::new`]；
///   - [`crate::events`]：[`crate::events::EventId::new`]、[`crate::events::AuthoritativeBlockReason::validate`]、
///     [`crate::events::ExecutionReconciliation::new`]；
///   - [`crate::execution`]：[`crate::execution::StructuralFingerprint::new`]。
pub fn normalize_required_text(value: &str, field: &'static str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::BlankField { field });
    }
    Ok(trimmed.to_string())
}

/// 规范化可选文本字段：缺省时保留 `None`，存在时执行首尾裁剪并拒绝纯空白字符串。
///
/// # 详细描述
/// 用于审计原因（`reason`）、当前聚焦窗口标识（`focused_window`）等“允许不填，但一旦填写绝不允许是空白占位符”的可选字段。
/// 区分“未提供（`None`）”与“提供了无效纯空白（`Some("   ")` -> 报错）”，避免空洞字符串污染审计库。
///
/// # 参数
/// - `value`：可选的原始字符串切片 `Option<&str>`。
/// - `field`：所属字段静态名称，透传给 [`normalize_required_text`] 用于构造错误上下文。
///
/// # 返回值
/// - `Ok(None)`：当 `value` 为 `None` 时返回。
/// - `Ok(Some(String))`：当 `value` 为 `Some(raw)` 且裁剪后非空时，返回裁剪后的规范字符串。
/// - `Err(DomainError::BlankField { field })`：当 `value` 为 `Some("")` 或 `Some("   ")` 等纯空白串时返回。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`normalize_required_text`]、[`DomainError::BlankField`]。
/// - **被什么引用**：
///   - [`crate::models::StateChange::new`]（校验可选的状态迁移原因 `reason`）；
///   - [`crate::models::ImperialApprovalAction::cancel`]（校验皇帝撤旨可选原因 `reason`）；
///   - [`crate::execution::StructuralFingerprint::new`]（校验可选聚焦窗口 ID `focused_window`）。
pub fn normalize_optional_text(
    value: Option<&str>,
    field: &'static str,
) -> Result<Option<String>, DomainError> {
    match value {
        None => Ok(None),
        Some(raw) => Ok(Some(normalize_required_text(raw, field)?)),
    }
}

/// 规范化字符串键值映射：裁剪键与值的首尾空白，丢弃任一侧为空的条目，并以字典序稳定输出。
///
/// # 详细描述
/// 遍历输入映射中的全部 `(raw_key, raw_val)`：
/// 1. 分别对键和值执行 `trim()`；
/// 2. 对齐原 Python 阶段 02 宽松清洗策略：若裁剪后键为空**或**值为空，静默丢弃该无效条目（不抛错）；
/// 3. 若两个不同原始键在裁剪后收敛为同一规范键（例如 `"tag"` 与 `" tag "`），按 `BTreeMap` 迭代顺序后者覆盖前者；
/// 4. 输出使用 [`BTreeMap`] 而非 `HashMap`，确保 JSON 序列化字节序与结构相等性比较在跨平台/跨进程下 100% 确定。
///
/// # 参数
/// - `map`：原始字符串键值映射 `BTreeMap<String, String>`（按值消费所有权）。
///
/// # 返回值
/// - `BTreeMap<String, String>`：所有键与值均已去除首尾空白且严格非空的有序字典（永不失败）。
///
/// # 复杂度
/// - 时间复杂度：`O(N log N)`（`N` 为输入键值对数量）。
///
/// # 调用与依赖关系
/// - **引用了什么**：`std::collections::BTreeMap`、`str::trim`。
/// - **被什么引用**：
///   - [`crate::models::SanitizedDecree::new`]（清洗 `extracted_metadata`）；
///   - [`crate::models::Decree::from_parts`]（反持久化/JSON 反序列化时兜底归一化 `extracted_metadata`）；
///   - 集成测试 `tests/exhaustive_invariants.rs`（验证二次归一化幂等性）。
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

/// 对路径或标识列表执行首尾裁剪、空项过滤与**首次出现保序去重**。
///
/// # 详细描述
/// 线性扫描输入序列中的每个元素：
/// 1. 先执行 `trim()` 再做判重，确保 `"a.rs"` 与 `" a.rs "` 被识别为同一条目；
/// 2. 裁剪后为空串的元素（如 `""`、`"   "`）直接丢弃；
/// 3. 通过 `HashSet` 记录已见条目，仅在首次出现时推入结果 `Vec`，严格保持原始相对顺序。
///
/// > **关键不变量提示**：[`crate::models::SubTask::new`] 依赖本函数对 `depends_on` 列表去重，
/// > 从而保证无平行重复有向边——这是 `CabinetDraft` 中 Kahn 拓扑排序环检测入度计数准确的必要前提。
///
/// # 参数
/// - `paths`：任意元素实现 `AsRef<str>` 的可迭代序列（如 `Vec<String>`、`[&str; N]`、`&[String]`）。
///
/// # 返回值
/// - `Vec<String>`：裁剪后非空、无重复且保持首次出现顺序的字符串向量（永不失败）。
///
/// # 复杂度
/// - 时间复杂度：均摊 `O(N * L)`（`N` 为条目数，`L` 为平均字符串字节长度）；空间复杂度 `O(N * L)`。
///
/// # 调用与依赖关系
/// - **引用了什么**：`std::collections::HashSet`、`str::trim`。
/// - **被什么引用**：
///   - [`crate::models::SanitizedDecree::new`]（`extracted_paths`）；
///   - [`crate::models::Decree::from_parts`]（`extracted_paths`）；
///   - [`crate::models::SubTask::new`]（`depends_on` 与 `estimated_files`）；
///   - [`crate::models::CabinetDraft::new`]（`estimated_files`）；
///   - 集成测试 `tests/exhaustive_invariants.rs`。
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
