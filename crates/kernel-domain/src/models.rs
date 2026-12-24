//! 核心领域模型与值对象模块。
//!
//! 本模块承接整个系统的纯领域数据结构，核心设计原则如下：
//! 1. **角色与基础设施强隔离**：将 `AgentRole`（真正可持有身份与触发状态迁移的智能体）
//!    与 `SystemEndpoint`（如任务队列 `TaskQueue`）在类型系统层面彻底分离，仅在通信矩阵中
//!    通过 `CommunicationEndpoint` 联合枚举统一表示。
//! 2. **私有字段 + 智能构造 + 反序列化防绕过**：所有核心实体（`AgentIdentity`、`SanitizedDecree`、
//!    `Decree`、`SubTask`、`CabinetDraft`、`StateChange`）均隐藏内部字段并强制经由构造函数校验，
//!    同时通过 `#[serde(try_from = "...Raw")]` 与 `#[serde(deny_unknown_fields)]` 防止外部
//!    JSON 反序列化绕过空白裁剪、路径去重、时间单调性或 DAG 合法性约束。
//! 3. **状态变更受控封装**：`Decree::with_transitioned_status` 仅对 crate 内（`pub(crate)`）可见，
//!    强迫所有状态跃迁必须经由 `state_machine` 校验并伴随生成 `StateChange` 与 `DomainEvent`。

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;
use crate::execution::{ModulationSpec, StructuralFingerprint};
use crate::permissions::{PermissionDecision, evaluate_communication};
use crate::validation::{
    dedupe_paths, normalize_optional_text, normalize_required_text, normalize_string_mapping,
};

/// 返回带 UTC 时区的当前时间戳。
///
/// 领域层统一使用 `DateTime<Utc>`，避免多模块持久化与日志追踪时出现本地时区歧义。
pub fn utc_now() -> DateTime<Utc> {
    Utc::now()
}

/// 明代内阁制架构下的六部执行部门枚举。
///
/// 在通信权限矩阵和状态机流转中，六部共享同一套“部门”级规则（且彼此禁止横向直连）；
/// 在 `CapabilityPolicy` 工具/技能授权与内阁子任务派发中，则精确区分到具体部门。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepartmentKind {
    /// 工部：工程脚手架、基础设施搭建与配置落地。
    Works,
    /// 兵部：核心业务逻辑研发、代码修改与单元测试。
    Military,
    /// 礼部：文档规范、ADR 编写与知识归档。
    Rites,
    /// 户部：Token 成本计量、配额统计与资源预算报表。
    Revenue,
    /// 刑部：安全审计、高危命令护栏检查与合规校验。
    Justice,
    /// 吏部：工具/技能 Capability 权限策略治理与角色能力管理。
    Personnel,
}

impl DepartmentKind {
    /// 全部六个执行部门的穷举列表（用于全空间测试与权限矩阵展开）。
    pub const ALL: [Self; 6] = [
        Self::Works,
        Self::Military,
        Self::Rites,
        Self::Revenue,
        Self::Justice,
        Self::Personnel,
    ];

    /// 返回部门的规范 `snake_case` 标识字符串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::Military => "military",
            Self::Rites => "rites",
            Self::Revenue => "revenue",
            Self::Justice => "justice",
            Self::Personnel => "personnel",
        }
    }
}

impl fmt::Display for DepartmentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 系统中真正的智能体角色枚举。
///
/// 只有此枚举成员才可以构造成 `AgentIdentity` 并作为 `StateChange` 的责任主体（`actor`）；
/// 像 `TaskQueue` 这类基础设施端点被有意排除在本枚举之外，防止语义污染。
///
/// > **序列化格式备忘（参见决策 `D-08`）**：
/// > `Department(kind)` 采用 Serde 默认外部标签格式，JSON 序列化为 `{"department":"works"}`，
/// > 而 [`AgentRole::as_str`] 与 `Display` 输出为 `"department:works"`，后续跨边界对接需注意区分。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    /// 皇帝（人类决策者）：发起旨意、执行批红（批准/驳回）以及唯一拥有非终态取消权的角色。
    Emperor,
    /// 太子（前殿入口分拣）：负责意图初判、闲聊分流、提示词清洗与生成 `SanitizedDecree`。
    CrownPrince,
    /// 妃子（直连闲聊角色）：仅与皇帝对话，无文件/工具权限，不参与奏章流转。
    Consort,
    /// 内阁首辅（票拟中枢）：负责分析旨意、拆解子任务 DAG、内部自审与汇总重拟。
    Cabinet,
    /// 六部执行部门（按 [`DepartmentKind`] 细分具体职责）。
    Department(DepartmentKind),
    /// 早朝官（确定性播报员）：0 LLM 调用，负责汇聚运行事件生成最终奏报并完成收口。
    Herald,
}

impl AgentRole {
    /// 涵盖全部独立角色与六个具体部门的 11 个具体角色穷举列表。
    pub const ALL: [Self; 11] = [
        Self::Emperor,
        Self::CrownPrince,
        Self::Consort,
        Self::Cabinet,
        Self::Department(DepartmentKind::Works),
        Self::Department(DepartmentKind::Military),
        Self::Department(DepartmentKind::Rites),
        Self::Department(DepartmentKind::Revenue),
        Self::Department(DepartmentKind::Justice),
        Self::Department(DepartmentKind::Personnel),
        Self::Herald,
    ];

    /// 判断当前角色是否属于六部执行部门之一。
    pub const fn is_department(self) -> bool {
        matches!(self, Self::Department(_))
    }

    /// 若当前角色属于六部则返回对应的 [`DepartmentKind`]，否则返回 `None`。
    pub const fn department_kind(self) -> Option<DepartmentKind> {
        match self {
            Self::Department(kind) => Some(kind),
            _ => None,
        }
    }

    /// 返回粗粒度角色分类名（所有六部统一返回 `"department"`，兼容旧版阶段 02/03 分类口径）。
    pub const fn category_str(self) -> &'static str {
        match self {
            Self::Emperor => "emperor",
            Self::CrownPrince => "crown_prince",
            Self::Consort => "consort",
            Self::Cabinet => "cabinet",
            Self::Department(_) => "department",
            Self::Herald => "herald",
        }
    }

    /// 返回区分具体六部（形如 `"department:works"`）的规范字符串标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Emperor => "emperor",
            Self::CrownPrince => "crown_prince",
            Self::Consort => "consort",
            Self::Cabinet => "cabinet",
            Self::Department(DepartmentKind::Works) => "department:works",
            Self::Department(DepartmentKind::Military) => "department:military",
            Self::Department(DepartmentKind::Rites) => "department:rites",
            Self::Department(DepartmentKind::Revenue) => "department:revenue",
            Self::Department(DepartmentKind::Justice) => "department:justice",
            Self::Department(DepartmentKind::Personnel) => "department:personnel",
            Self::Herald => "herald",
        }
    }
}

impl fmt::Display for AgentRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 通信矩阵中允许出现的非智能体系统基础设施端点。
///
/// 这些端点只作为通信目标或基础设施节点存在，不可充当状态迁移 `actor`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SystemEndpoint {
    /// 持久化异步任务队列（序列化为 `"task_queue"`，反序列化同时兼容历史 `"arq"` 别名）。
    #[serde(rename = "task_queue", alias = "arq")]
    TaskQueue,
}

impl SystemEndpoint {
    /// 全部系统基础设施端点的穷举列表。
    pub const ALL: [Self; 1] = [Self::TaskQueue];

    /// 返回基础设施端点的规范字符串标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TaskQueue => "task_queue",
        }
    }
}

impl fmt::Display for SystemEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 统一的通信端点枚举，涵盖所有 [`AgentRole`] 与 [`SystemEndpoint`]。
///
/// 使用 `#[serde(untagged)]` 直接匹配内层枚举的序列化表示，保持 JSON 契约简洁兼容。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CommunicationEndpoint {
    /// 智能体角色端点。
    Agent(AgentRole),
    /// 系统基础设施端点。
    System(SystemEndpoint),
}

impl CommunicationEndpoint {
    /// 全部 12 个通信端点（11 个具体角色 + 1 个任务队列）的穷举列表。
    pub const ALL: [Self; 12] = [
        Self::Agent(AgentRole::Emperor),
        Self::Agent(AgentRole::CrownPrince),
        Self::Agent(AgentRole::Consort),
        Self::Agent(AgentRole::Cabinet),
        Self::Agent(AgentRole::Department(DepartmentKind::Works)),
        Self::Agent(AgentRole::Department(DepartmentKind::Military)),
        Self::Agent(AgentRole::Department(DepartmentKind::Rites)),
        Self::Agent(AgentRole::Department(DepartmentKind::Revenue)),
        Self::Agent(AgentRole::Department(DepartmentKind::Justice)),
        Self::Agent(AgentRole::Department(DepartmentKind::Personnel)),
        Self::Agent(AgentRole::Herald),
        Self::System(SystemEndpoint::TaskQueue),
    ];

    /// 返回通信端点的规范字符串标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agent(role) => role.as_str(),
            Self::System(endpoint) => endpoint.as_str(),
        }
    }
}

impl From<AgentRole> for CommunicationEndpoint {
    fn from(role: AgentRole) -> Self {
        Self::Agent(role)
    }
}

impl From<SystemEndpoint> for CommunicationEndpoint {
    fn from(endpoint: SystemEndpoint) -> Self {
        Self::System(endpoint)
    }
}

impl fmt::Display for CommunicationEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 强类型非空旨意唯一标识符（默认生成 32 位小写无横线十六进制 UUID v4）。
///
/// 通过私有内部字段与 `#[serde(try_from = "String")]` 保证任何构造或反序列化途径
/// 都无法产生空字符串或纯空白 ID。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct DecreeId(String);

impl DecreeId {
    /// 生成新的 32 位小写无横线 UUID v4，格式与 Python `uuid4().hex` 完全一致，
    /// 便于日志索引、数据库主键及安全文件名拼接。
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().simple().to_string())
    }

    /// 封装已有标识字符串，执行首尾裁剪并拒绝空白输入。
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "decree_id")?;
        Ok(Self(normalized))
    }

    /// 返回规范化后的内部标识切片。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for DecreeId {
    fn default() -> Self {
        Self::new_v4()
    }
}

impl TryFrom<String> for DecreeId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl fmt::Display for DecreeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 智能体最小身份值对象。
///
/// 仅包含角色、展示名称与可选工作区路径三个纯领域属性；
/// `role` 字段类型限定为 [`AgentRole`]，从编译期彻底阻止基础设施端点冒充智能体身份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "AgentIdentityRaw")]
pub struct AgentIdentity {
    role: AgentRole,
    name: String,
    workspace: Option<PathBuf>,
}

/// `AgentIdentity` 的反序列化影子结构，用于拦截未知字段并路由至智能构造函数。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentIdentityRaw {
    role: AgentRole,
    name: String,
    #[serde(default)]
    workspace: Option<PathBuf>,
}

impl TryFrom<AgentIdentityRaw> for AgentIdentity {
    type Error = DomainError;

    fn try_from(raw: AgentIdentityRaw) -> Result<Self, Self::Error> {
        Self::new(raw.role, raw.name, raw.workspace)
    }
}

impl AgentIdentity {
    /// 构造并校验 `AgentIdentity`：自动裁剪 `name` 首尾空白并拒绝空白名称。
    pub fn new(
        role: AgentRole,
        name: impl AsRef<str>,
        workspace: Option<PathBuf>,
    ) -> Result<Self, DomainError> {
        let name = normalize_required_text(name.as_ref(), "name")?;
        Ok(Self {
            role,
            name,
            workspace,
        })
    }

    /// 返回智能体所属角色。
    pub const fn role(&self) -> AgentRole {
        self.role
    }

    /// 返回规范化后的智能体展示名称。
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 返回绑定的沙箱工作区路径（如有）。
    pub fn workspace(&self) -> Option<&PathBuf> {
        self.workspace.as_ref()
    }

    /// 判断当前智能体是否有权向指定接收端点发送消息。
    pub fn can_send_to(&self, recipient: impl Into<CommunicationEndpoint>) -> bool {
        evaluate_communication(self.role.into(), recipient.into()).allowed
    }

    /// 强制校验通信权限；若不被允许则返回 [`DomainError::PermissionDenied`]。
    pub fn require_can_send_to(
        &self,
        recipient: impl Into<CommunicationEndpoint>,
    ) -> Result<PermissionDecision, DomainError> {
        let decision = evaluate_communication(self.role.into(), recipient.into());
        if decision.allowed {
            Ok(decision)
        } else {
            Err(DomainError::PermissionDenied(decision))
        }
    }
}

/// 奏章在生命周期中的 9 个核心状态枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecreeStatus {
    /// 已接旨入队：太子完成清洗并送入任务队列，等待内阁接手。
    Received,
    /// 票拟中：内阁正在分析旨意、拆解子任务并自审方案。
    Drafting,
    /// 待批红：内阁已提交票拟，系统在此节点挂起等待皇帝审批（HITL）。
    Drafted,
    /// 已准奏：皇帝批红通过，待六部领旨执行。
    Approved,
    /// 执行中：六部正在各自沙箱中并发或按 DAG 依赖推进子任务。
    Executing,
    /// 呈报中：六部执行完毕，汇总成果移交早朝官生成奏报。
    Reporting,
    /// 已办结（终态）：早朝官完成播报，旨意闭环。
    Completed,
    /// 已失败（可由内阁重新起草恢复）：票拟或执行环节出现阻断性错误。
    Failed,
    /// 已撤销（终态）：仅皇帝可在非终态下主动撤销旨意。
    Cancelled,
}

impl DecreeStatus {
    /// 全部 9 个状态的穷举数组，供状态机全空间验证使用。
    pub const ALL: [Self; 9] = [
        Self::Received,
        Self::Drafting,
        Self::Drafted,
        Self::Approved,
        Self::Executing,
        Self::Reporting,
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
    ];

    /// 判断当前状态是否为不可再迁移的终态（`completed` 或 `cancelled`）。
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// 返回状态的规范 `snake_case` 字符串标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Drafting => "drafting",
            Self::Drafted => "drafted",
            Self::Approved => "approved",
            Self::Executing => "executing",
            Self::Reporting => "reporting",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for DecreeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 太子前殿清洗后产出的结构化旨意结果。
///
/// 承接“原始用户消息”到“可进入领域流程的规范化数据”的转换，
/// 提前完成文本裁剪、路径保序去重与元数据清理，后续内阁无需重复正则解析。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SanitizedDecreeRaw")]
pub struct SanitizedDecree {
    raw_message: String,
    title: String,
    note: String,
    cleaned_text: String,
    extracted_paths: Vec<String>,
    extracted_metadata: BTreeMap<String, String>,
}

/// `SanitizedDecree` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SanitizedDecreeRaw {
    raw_message: String,
    title: String,
    note: String,
    cleaned_text: String,
    #[serde(default)]
    extracted_paths: Vec<String>,
    #[serde(default)]
    extracted_metadata: BTreeMap<String, String>,
}

impl TryFrom<SanitizedDecreeRaw> for SanitizedDecree {
    type Error = DomainError;

    fn try_from(raw: SanitizedDecreeRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.raw_message,
            raw.title,
            raw.note,
            raw.cleaned_text,
            raw.extracted_paths,
            raw.extracted_metadata,
        )
    }
}

impl SanitizedDecree {
    /// 构造经过完整校验与归一化的 [`SanitizedDecree`]。
    ///
    /// - 必填文本（`raw_message`、`title`、`note`、`cleaned_text`）自动裁剪并拒绝纯空白；
    /// - `extracted_paths` 执行裁剪、去空与保序去重；
    /// - `extracted_metadata` 裁剪键值并丢弃空条目。
    pub fn new(
        raw_message: impl AsRef<str>,
        title: impl AsRef<str>,
        note: impl AsRef<str>,
        cleaned_text: impl AsRef<str>,
        extracted_paths: impl IntoIterator<Item = impl AsRef<str>>,
        extracted_metadata: BTreeMap<String, String>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            raw_message: normalize_required_text(raw_message.as_ref(), "raw_message")?,
            title: normalize_required_text(title.as_ref(), "title")?,
            note: normalize_required_text(note.as_ref(), "note")?,
            cleaned_text: normalize_required_text(cleaned_text.as_ref(), "cleaned_text")?,
            extracted_paths: dedupe_paths(extracted_paths),
            extracted_metadata: normalize_string_mapping(extracted_metadata),
        })
    }

    /// 返回原始用户消息（保留用于审计与问题回溯）。
    pub fn raw_message(&self) -> &str {
        &self.raw_message
    }

    /// 返回旨意短标题。
    pub fn title(&self) -> &str {
        &self.title
    }

    /// 返回整理后的自然语言任务说明。
    pub fn note(&self) -> &str {
        &self.note
    }

    /// 返回去除标记噪音后的主体文本。
    pub fn cleaned_text(&self) -> &str {
        &self.cleaned_text
    }

    /// 返回已去重且保持首次出现顺序的目标路径列表。
    pub fn extracted_paths(&self) -> &[String] {
        &self.extracted_paths
    }

    /// 返回已完成空白清理的有序元数据映射。
    pub fn extracted_metadata(&self) -> &BTreeMap<String, String> {
        &self.extracted_metadata
    }
}

/// 显式构造或反持久化 [`Decree`] 时使用的输入参数包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecreeParts {
    /// 旨意唯一标识。
    pub decree_id: DecreeId,
    /// 原始用户消息。
    pub raw_message: String,
    /// 旨意标题。
    pub title: String,
    /// 旨意内容说明。
    pub note: String,
    /// 当前所处状态。
    pub status: DecreeStatus,
    /// 关联文件路径列表。
    pub extracted_paths: Vec<String>,
    /// 关联元数据字典。
    pub extracted_metadata: BTreeMap<String, String>,
    /// 创建时间（UTC）。
    pub created_at: DateTime<Utc>,
    /// 最近更新时间（UTC，必须不早于 `created_at`）。
    pub updated_at: DateTime<Utc>,
}

/// 进入朝廷流转生命周期的核心旨意实体。
///
/// 除只读访问器外，唯一能修改 `status` 与 `updated_at` 的途径是仅 crate 内可见的
/// `with_transitioned_status`，从而把状态合法性与时间戳单调性完全收敛到 `state_machine`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "DecreeRaw")]
pub struct Decree {
    decree_id: DecreeId,
    raw_message: String,
    title: String,
    note: String,
    status: DecreeStatus,
    extracted_paths: Vec<String>,
    extracted_metadata: BTreeMap<String, String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

/// `Decree` 的反序列化影子结构，兼容省略可选默认值并禁止未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DecreeRaw {
    #[serde(default)]
    decree_id: Option<DecreeId>,
    raw_message: String,
    title: String,
    note: String,
    #[serde(default)]
    status: Option<DecreeStatus>,
    #[serde(default)]
    extracted_paths: Vec<String>,
    #[serde(default)]
    extracted_metadata: BTreeMap<String, String>,
    #[serde(default)]
    created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    updated_at: Option<DateTime<Utc>>,
}

impl TryFrom<DecreeRaw> for Decree {
    type Error = DomainError;

    fn try_from(raw: DecreeRaw) -> Result<Self, Self::Error> {
        let now = utc_now();
        let created_at = raw.created_at.unwrap_or(now);
        // 若反序列化输入省略了 updated_at，则默认与 created_at 对齐以维持构造不变式。
        let updated_at = raw.updated_at.unwrap_or(created_at);
        Self::from_parts(DecreeParts {
            decree_id: raw.decree_id.unwrap_or_default(),
            raw_message: raw.raw_message,
            title: raw.title,
            note: raw.note,
            status: raw.status.unwrap_or(DecreeStatus::Received),
            extracted_paths: raw.extracted_paths,
            extracted_metadata: raw.extracted_metadata,
            created_at,
            updated_at,
        })
    }
}

impl Decree {
    /// 直接从已通过校验的 [`SanitizedDecree`] 构造新旨意实体。
    ///
    /// 自动生成 32 位 UUID v4 并将 `created_at` 与 `updated_at` 对齐为同一 UTC 时间点；
    /// `status` 传 `None` 时默认进入 [`DecreeStatus::Received`]。
    pub fn from_sanitized(sanitized: &SanitizedDecree, status: Option<DecreeStatus>) -> Self {
        let timestamp = utc_now();
        Self {
            decree_id: DecreeId::new_v4(),
            raw_message: sanitized.raw_message.clone(),
            title: sanitized.title.clone(),
            note: sanitized.note.clone(),
            status: status.unwrap_or(DecreeStatus::Received),
            extracted_paths: sanitized.extracted_paths.clone(),
            extracted_metadata: sanitized.extracted_metadata.clone(),
            created_at: timestamp,
            updated_at: timestamp,
        }
    }

    /// 从显式字段包 [`DecreeParts`] 构造 [`Decree`]，并强制校验全部领域不变式。
    pub fn from_parts(parts: DecreeParts) -> Result<Self, DomainError> {
        if parts.updated_at < parts.created_at {
            return Err(DomainError::InvalidTimestampOrder {
                created_at: parts.created_at,
                updated_at: parts.updated_at,
            });
        }

        Ok(Self {
            decree_id: parts.decree_id,
            raw_message: normalize_required_text(&parts.raw_message, "raw_message")?,
            title: normalize_required_text(&parts.title, "title")?,
            note: normalize_required_text(&parts.note, "note")?,
            status: parts.status,
            extracted_paths: dedupe_paths(parts.extracted_paths),
            extracted_metadata: normalize_string_mapping(parts.extracted_metadata),
            created_at: parts.created_at,
            updated_at: parts.updated_at,
        })
    }

    /// 返回旨意唯一标识。
    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    /// 返回原始用户消息。
    pub fn raw_message(&self) -> &str {
        &self.raw_message
    }

    /// 返回旨意标题。
    pub fn title(&self) -> &str {
        &self.title
    }

    /// 返回旨意任务说明。
    pub fn note(&self) -> &str {
        &self.note
    }

    /// 返回当前旨意状态。
    pub const fn status(&self) -> DecreeStatus {
        self.status
    }

    /// 返回提取并去重后的路径列表。
    pub fn extracted_paths(&self) -> &[String] {
        &self.extracted_paths
    }

    /// 返回规范化后的元数据键值字典。
    pub fn extracted_metadata(&self) -> &BTreeMap<String, String> {
        &self.extracted_metadata
    }

    /// 返回旨意创建时间戳（UTC）。
    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// 返回旨意最近更新时间戳（UTC）。
    pub const fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    /// 仅供 `state_machine::transition_decree_at` 调用的受控状态更新方法。
    ///
    /// 限制为 `pub(crate)` 以防外部模块绕过状态机直接篡改 `status`；
    /// 同时强制校验 `changed_at >= self.updated_at`（借助构造期 `updated_at >= created_at`
    /// 归纳保证永不早于创建时间），杜绝状态迁移时间倒流。
    pub(crate) fn with_transitioned_status(
        &self,
        new_status: DecreeStatus,
        changed_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if changed_at < self.updated_at {
            return Err(DomainError::TimestampRegression {
                previous_updated_at: self.updated_at,
                attempted_at: changed_at,
            });
        }
        let mut next = self.clone();
        next.status = new_status;
        next.updated_at = changed_at;
        Ok(next)
    }
}

/// 内阁票拟阶段的内部自审结论枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    /// 自审通过：方案完整，可呈交皇帝批红。
    Approved,
    /// 需内部修订：内阁仍需进一步补充拆解或风控说明。
    NeedsRevision,
    /// 无法承接/驳回：旨意存在明显冲突或不可执行条件。
    Rejected,
}

/// 内阁拆解并派发给具体某个执行部门的子任务节点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SubTaskRaw")]
pub struct SubTask {
    subtask_id: String,
    title: String,
    description: String,
    department: DepartmentKind,
    depends_on: Vec<String>,
    estimated_files: Vec<String>,
    modulation: ModulationSpec,
}

/// `SubTask` 的反序列化影子结构，拒绝未知字段；缺省 `modulation` 自动回落保守默认策略。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubTaskRaw {
    subtask_id: String,
    title: String,
    description: String,
    department: DepartmentKind,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default)]
    estimated_files: Vec<String>,
    #[serde(default)]
    modulation: ModulationSpec,
}

impl TryFrom<SubTaskRaw> for SubTask {
    type Error = DomainError;

    fn try_from(raw: SubTaskRaw) -> Result<Self, Self::Error> {
        let task = Self::new(
            raw.subtask_id,
            raw.title,
            raw.description,
            raw.department,
            raw.depends_on,
            raw.estimated_files,
        )?;
        Ok(task.with_modulation(raw.modulation))
    }
}

impl SubTask {
    /// 构造并校验单条子任务（默认挂载最保守的 [`ModulationSpec::default`]）。
    ///
    /// 对 `depends_on` 与 `estimated_files` 均执行裁剪、去空和保序去重，
    /// 其中 `depends_on` 去重同时保证后续 `validate_subtask_dag` 的入度计数精确无重边。
    pub fn new(
        subtask_id: impl AsRef<str>,
        title: impl AsRef<str>,
        description: impl AsRef<str>,
        department: DepartmentKind,
        depends_on: impl IntoIterator<Item = impl AsRef<str>>,
        estimated_files: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            subtask_id: normalize_required_text(subtask_id.as_ref(), "subtask_id")?,
            title: normalize_required_text(title.as_ref(), "title")?,
            description: normalize_required_text(description.as_ref(), "description")?,
            department,
            depends_on: dedupe_paths(depends_on),
            estimated_files: dedupe_paths(estimated_files),
            modulation: ModulationSpec::default(),
        })
    }

    /// 为子任务挂载 Configurator 下发的符号层 [`ModulationSpec`] 动态调制规约。
    pub fn with_modulation(mut self, modulation: ModulationSpec) -> Self {
        self.modulation = modulation;
        self
    }

    /// 返回子任务唯一 ID。
    pub fn subtask_id(&self) -> &str {
        &self.subtask_id
    }

    /// 返回子任务标题。
    pub fn title(&self) -> &str {
        &self.title
    }

    /// 返回子任务详细执行说明。
    pub fn description(&self) -> &str {
        &self.description
    }

    /// 返回承接该子任务的六部执行部门。
    pub const fn department(&self) -> DepartmentKind {
        self.department
    }

    /// 返回前置依赖的 `subtask_id` 列表。
    pub fn depends_on(&self) -> &[String] {
        &self.depends_on
    }

    /// 返回预估涉及修改的文件路径列表。
    pub fn estimated_files(&self) -> &[String] {
        &self.estimated_files
    }

    /// 返回挂载在该子任务上的 Configurator 动态调制规约。
    pub const fn modulation(&self) -> &ModulationSpec {
        &self.modulation
    }
}

/// 构造 [`CabinetDraft`] 所需的输入参数结构体。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CabinetDraftInput {
    /// 关联的旨意 ID。
    pub decree_id: DecreeId,
    /// 票拟方案标题。
    pub title: String,
    /// 内阁分析与总体思路。
    pub analysis: String,
    /// 拆解后的六部子任务集合（构造时会校验 DAG 合法性）。
    pub subtasks: Vec<SubTask>,
    /// 风险评估说明。
    pub risk_assessment: String,
    /// 内阁内部自审意见。
    pub self_review_notes: String,
    /// 本次自审结论。
    pub verdict: ReviewVerdict,
    /// 全局预估受影响的文件路径列表。
    pub estimated_files: Vec<String>,
    /// 内部自审修订轮次计数。
    pub revision_count: u32,
}

/// 内阁提交给皇帝进行“批红”审批的结构化票拟方案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "CabinetDraftRaw")]
pub struct CabinetDraft {
    decree_id: DecreeId,
    title: String,
    analysis: String,
    subtasks: Vec<SubTask>,
    risk_assessment: String,
    self_review_notes: String,
    verdict: ReviewVerdict,
    estimated_files: Vec<String>,
    revision_count: u32,
}

/// `CabinetDraft` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CabinetDraftRaw {
    decree_id: DecreeId,
    title: String,
    analysis: String,
    #[serde(default)]
    subtasks: Vec<SubTask>,
    risk_assessment: String,
    self_review_notes: String,
    verdict: ReviewVerdict,
    #[serde(default)]
    estimated_files: Vec<String>,
    #[serde(default)]
    revision_count: u32,
}

impl TryFrom<CabinetDraftRaw> for CabinetDraft {
    type Error = DomainError;

    fn try_from(raw: CabinetDraftRaw) -> Result<Self, Self::Error> {
        Self::new(CabinetDraftInput {
            decree_id: raw.decree_id,
            title: raw.title,
            analysis: raw.analysis,
            subtasks: raw.subtasks,
            risk_assessment: raw.risk_assessment,
            self_review_notes: raw.self_review_notes,
            verdict: raw.verdict,
            estimated_files: raw.estimated_files,
            revision_count: raw.revision_count,
        })
    }
}

impl CabinetDraft {
    /// 构造并校验 [`CabinetDraft`]。
    ///
    /// - 当 `verdict == ReviewVerdict::Approved` 时，要求 `subtasks` 至少包含一条子任务；
    /// - 无论何种结论，均调用 `validate_subtask_dag` 拦截重复 ID、自依赖、未知依赖与依赖环。
    pub fn new(input: CabinetDraftInput) -> Result<Self, DomainError> {
        if input.verdict == ReviewVerdict::Approved && input.subtasks.is_empty() {
            return Err(DomainError::EmptyDraftSubtasks);
        }

        validate_subtask_dag(&input.subtasks)?;

        Ok(Self {
            decree_id: input.decree_id,
            title: normalize_required_text(&input.title, "title")?,
            analysis: normalize_required_text(&input.analysis, "analysis")?,
            subtasks: input.subtasks,
            risk_assessment: normalize_required_text(&input.risk_assessment, "risk_assessment")?,
            self_review_notes: normalize_required_text(
                &input.self_review_notes,
                "self_review_notes",
            )?,
            verdict: input.verdict,
            estimated_files: dedupe_paths(input.estimated_files),
            revision_count: input.revision_count,
        })
    }

    /// 返回关联的旨意 ID。
    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    /// 返回票拟标题。
    pub fn title(&self) -> &str {
        &self.title
    }

    /// 返回内阁方案分析正文。
    pub fn analysis(&self) -> &str {
        &self.analysis
    }

    /// 返回已通过 DAG 校验的子任务切片。
    pub fn subtasks(&self) -> &[SubTask] {
        &self.subtasks
    }

    /// 返回风险评估说明。
    pub fn risk_assessment(&self) -> &str {
        &self.risk_assessment
    }

    /// 返回内阁自审记录。
    pub fn self_review_notes(&self) -> &str {
        &self.self_review_notes
    }

    /// 返回票拟自审结论。
    pub const fn verdict(&self) -> ReviewVerdict {
        self.verdict
    }

    /// 返回去重后的预估涉及文件列表。
    pub fn estimated_files(&self) -> &[String] {
        &self.estimated_files
    }

    /// 返回内部修订次数。
    pub const fn revision_count(&self) -> u32 {
        self.revision_count
    }
}

/// 一次合法旨意状态迁移的不可变审计记录。
///
/// `actor` 字段类型锁定为 [`AgentRole`]，从编译器与反序列化两方面
/// 彻底杜绝 `TaskQueue` 等基础设施端点冒充状态迁移责任主体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StateChangeRaw")]
pub struct StateChange {
    decree_id: DecreeId,
    from_status: DecreeStatus,
    to_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<String>,
    changed_at: DateTime<Utc>,
}

/// `StateChange` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateChangeRaw {
    decree_id: DecreeId,
    from_status: DecreeStatus,
    to_status: DecreeStatus,
    actor: AgentRole,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    changed_at: Option<DateTime<Utc>>,
}

impl TryFrom<StateChangeRaw> for StateChange {
    type Error = DomainError;

    fn try_from(raw: StateChangeRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.decree_id,
            raw.from_status,
            raw.to_status,
            raw.actor,
            raw.reason.as_deref(),
            raw.changed_at.unwrap_or_else(utc_now),
        )
    }
}

impl StateChange {
    /// 构造并校验 [`StateChange`]：禁止原地状态变更，并对存在的 `reason` 执行裁剪与拒空。
    pub fn new(
        decree_id: DecreeId,
        from_status: DecreeStatus,
        to_status: DecreeStatus,
        actor: AgentRole,
        reason: Option<&str>,
        changed_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if from_status == to_status {
            return Err(DomainError::NoopStateChange {
                status: from_status,
            });
        }

        let reason = normalize_optional_text(reason, "reason")?;
        Ok(Self {
            decree_id,
            from_status,
            to_status,
            actor,
            reason,
            changed_at,
        })
    }

    /// 返回所属旨意 ID。
    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    /// 返回迁移前的源状态。
    pub const fn from_status(&self) -> DecreeStatus {
        self.from_status
    }

    /// 返回迁移后的目标状态。
    pub const fn to_status(&self) -> DecreeStatus {
        self.to_status
    }

    /// 返回触发本次迁移的责任角色。
    pub const fn actor(&self) -> AgentRole {
        self.actor
    }

    /// 返回迁移附带的说明文本（如有）。
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// 返回本次状态迁移发生的 UTC 时间戳。
    pub const fn changed_at(&self) -> DateTime<Utc> {
        self.changed_at
    }
}

/// 校验内阁票拟中的子任务列表是否构成严格合法的有向无环图（DAG）。
///
/// 采用两遍扫描建图 + 非递归 Kahn 拓扑排序算法（时间复杂度 O(V + E)，无递归栈溢出风险）：
/// 1. 索引唯一性检查：拒绝任何重复的 `subtask_id`；
/// 2. 依赖边合法性检查：拒绝自依赖（自环）与引用不存在节点的悬空依赖；
/// 3. 环路检测：依托 `SubTask::new` 已对 `depends_on` 去重的前提确保入度统计准确，
///    若 Kahn 算法最终访问节点数少于总节点数，则判定存在依赖环。
fn validate_subtask_dag(subtasks: &[SubTask]) -> Result<(), DomainError> {
    // 第一遍扫描：建立 `subtask_id -> 切片下标` 映射，并拦截重复 ID。
    let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(subtasks.len());
    for (idx, task) in subtasks.iter().enumerate() {
        if index_by_id.insert(task.subtask_id(), idx).is_some() {
            return Err(DomainError::DuplicateSubtaskId {
                subtask_id: task.subtask_id().to_string(),
            });
        }
    }

    // 第二遍扫描：构建反向邻接表（上游依赖 -> 下游任务）并统计每个节点的入度。
    let mut in_degree = vec![0usize; subtasks.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); subtasks.len()];

    for (idx, task) in subtasks.iter().enumerate() {
        for dep_id in task.depends_on() {
            if dep_id == task.subtask_id() {
                return Err(DomainError::SelfDependentSubtask {
                    subtask_id: task.subtask_id().to_string(),
                });
            }
            let Some(&dep_idx) = index_by_id.get(dep_id.as_str()) else {
                return Err(DomainError::UnknownSubtaskDependency {
                    subtask_id: task.subtask_id().to_string(),
                    missing_dependency: dep_id.clone(),
                });
            };
            dependents[dep_idx].push(idx);
            in_degree[idx] += 1;
        }
    }

    // Kahn 拓扑排序：从所有入度为 0 的无前置依赖任务出发逐层消去出边。
    let mut queue: VecDeque<usize> = in_degree
        .iter()
        .enumerate()
        .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
        .collect();

    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        for &next in &dependents[node] {
            in_degree[next] -= 1;
            if in_degree[next] == 0 {
                queue.push_back(next);
            }
        }
    }

    // 若存在未被消去入度的节点，说明残余子图中必然包含有向环。
    if visited != subtasks.len() {
        return Err(DomainError::CyclicSubtaskDependencies);
    }

    Ok(())
}

/// 皇帝批红决策动作枚举（对应 `/api/v1/decrees/{id}/approval`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "decision",
    rename_all = "snake_case",
    try_from = "ImperialApprovalActionRaw"
)]
pub enum ImperialApprovalAction {
    /// 批红通过：放行进入六部执行阶段。
    Approve,
    /// 驳回重拟：退回内阁并附带必填修改意见。
    Reject {
        /// 驳回原因或修改要求（裁剪后非空）。
        feedback: String,
    },
    /// 皇帝亲裁：直接下达权威指示覆写或引导后续执行。
    DirectOverride {
        /// 亲裁指示正文（裁剪后非空）。
        instruction: String,
    },
    /// 取消旨意：将未终态旨意终止至 `Cancelled`。
    Cancel {
        /// 可选取消说明（存在时裁剪后非空）。
        reason: Option<String>,
    },
}

/// `ImperialApprovalAction` 的反序列化影子枚举，拒绝未知字段并路由至智能构造器。
#[derive(Debug, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case", deny_unknown_fields)]
enum ImperialApprovalActionRaw {
    Approve,
    Reject {
        feedback: String,
    },
    DirectOverride {
        instruction: String,
    },
    Cancel {
        #[serde(default)]
        reason: Option<String>,
    },
}

impl TryFrom<ImperialApprovalActionRaw> for ImperialApprovalAction {
    type Error = DomainError;

    fn try_from(raw: ImperialApprovalActionRaw) -> Result<Self, Self::Error> {
        match raw {
            ImperialApprovalActionRaw::Approve => Ok(Self::approve()),
            ImperialApprovalActionRaw::Reject { feedback } => Self::reject(feedback),
            ImperialApprovalActionRaw::DirectOverride { instruction } => {
                Self::direct_override(instruction)
            }
            ImperialApprovalActionRaw::Cancel { reason } => Self::cancel(reason.as_deref()),
        }
    }
}

impl ImperialApprovalAction {
    /// 构造“批红通过”动作。
    pub const fn approve() -> Self {
        Self::Approve
    }

    /// 构造“驳回重拟”动作，校验 `feedback` 裁剪后非空。
    pub fn reject(feedback: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Reject {
            feedback: normalize_required_text(feedback.as_ref(), "feedback")?,
        })
    }

    /// 构造“皇帝亲裁”动作，校验 `instruction` 裁剪后非空。
    pub fn direct_override(instruction: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::DirectOverride {
            instruction: normalize_required_text(instruction.as_ref(), "instruction")?,
        })
    }

    /// 构造“取消旨意”动作，若提供 `reason` 则校验裁剪后非空。
    pub fn cancel(reason: Option<&str>) -> Result<Self, DomainError> {
        Ok(Self::Cancel {
            reason: normalize_optional_text(reason, "reason")?,
        })
    }
}

/// 绑定可选桌面结构指纹的皇帝批红命令实体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ImperialApprovalCommandRaw")]
pub struct ImperialApprovalCommand {
    decree_id: DecreeId,
    action: ImperialApprovalAction,
    expected_fingerprint: Option<StructuralFingerprint>,
    decided_at: DateTime<Utc>,
}

/// `ImperialApprovalCommand` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImperialApprovalCommandRaw {
    decree_id: DecreeId,
    action: ImperialApprovalAction,
    #[serde(default)]
    expected_fingerprint: Option<StructuralFingerprint>,
    #[serde(default)]
    decided_at: Option<DateTime<Utc>>,
}

impl TryFrom<ImperialApprovalCommandRaw> for ImperialApprovalCommand {
    type Error = DomainError;

    fn try_from(raw: ImperialApprovalCommandRaw) -> Result<Self, Self::Error> {
        Ok(Self::new(
            raw.decree_id,
            raw.action,
            raw.expected_fingerprint,
            raw.decided_at.unwrap_or_else(utc_now),
        ))
    }
}

impl ImperialApprovalCommand {
    /// 构造皇帝批红命令实体。
    pub const fn new(
        decree_id: DecreeId,
        action: ImperialApprovalAction,
        expected_fingerprint: Option<StructuralFingerprint>,
        decided_at: DateTime<Utc>,
    ) -> Self {
        Self {
            decree_id,
            action,
            expected_fingerprint,
            decided_at,
        }
    }

    /// 校验恢复现场的桌面结构指纹是否仍与本次批红绑定的指纹一致。
    ///
    /// 若批红绑定了 `expected_fingerprint`，而恢复现场缺失当前指纹或任意字段发生漂移，
    /// 立即返回 [`DomainError::ApprovalTargetChanged`] 作废本次批红。
    pub fn verify_fingerprint(
        &self,
        current: Option<&StructuralFingerprint>,
    ) -> Result<(), DomainError> {
        let Some(expected) = self.expected_fingerprint.as_ref() else {
            return Ok(());
        };
        let Some(actual) = current else {
            return Err(DomainError::ApprovalTargetChanged {
                field: "expected_fingerprint",
                expected: expected.root_id().to_string(),
                actual: "<missing>".to_string(),
            });
        };
        expected.verify_unchanged(actual)
    }

    /// 返回关联的旨意 ID。
    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    /// 返回皇帝批红动作。
    pub const fn action(&self) -> &ImperialApprovalAction {
        &self.action
    }

    /// 返回绑定的桌面非像素结构指纹（如有）。
    pub const fn expected_fingerprint(&self) -> Option<&StructuralFingerprint> {
        self.expected_fingerprint.as_ref()
    }

    /// 返回批红决策发生的 UTC 时间戳。
    pub const fn decided_at(&self) -> DateTime<Utc> {
        self.decided_at
    }
}
