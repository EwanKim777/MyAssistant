//! 核心领域模型与值对象模块。
//!
//! # 模块详细描述
//! 本模块承接整个系统的纯领域实体与核心值对象，核心架构约束如下：
//! 1. **角色与基础设施编译期强隔离**：将 [`AgentRole`]（11 个真正可持有身份与充当状态迁移责任主体 `actor` 的智能体）
//!    与 [`SystemEndpoint`]（如持久化任务队列 `TaskQueue`）在类型系统层面彻底分离，仅在通信白名单判定时
//!    通过无标签联合枚举 [`CommunicationEndpoint`] 统一建模；
//! 2. **私有字段 + 智能构造函数 + 反序列化防绕过**：所有核心实体（[`AgentIdentity`]、[`SanitizedDecree`]、
//!    [`Decree`]、[`SubTask`]、[`CabinetDraft`]、[`StateChange`]、[`ImperialApprovalCommand`]）与动作枚举
//!    （[`ImperialApprovalAction`]）均隐藏内部字段或通过影子结构 `#[serde(try_from = "...Raw")]` +
//!    `#[serde(deny_unknown_fields)]` 路由至校验函数，根除外部 JSON 绕过空白裁剪、路径去重、时间单调性或 DAG 无环约束的可能；
//! 3. **状态变更受控封装**：`Decree::with_transitioned_status` 严格限制为 `pub(crate)`，
//!    强迫全系统一切状态跃迁必须穿过 [`crate::state_machine::transition_decree_at`] 并原子伴生 [`StateChange`] 与 [`crate::events::DomainEvent`]。
//!
//! # 调用与依赖关系
//! - **引用了什么**：标准库（`BTreeMap`、`HashMap`、`VecDeque`、`fmt`、`PathBuf`）、`chrono::{DateTime, Utc}`、
//!   `serde::{Deserialize, Serialize}`、`uuid::Uuid`，以及本 Crate 内部 [`crate::error::DomainError`]、
//!   [`crate::execution::{ModulationSpec, StructuralFingerprint}`]、[`crate::permissions::{PermissionDecision, evaluate_communication}`]、
//!   [`crate::validation::{dedupe_paths, normalize_optional_text, normalize_required_text, normalize_string_mapping}`]。
//! - **被什么引用**：
//!   - 本 Crate 内部：[`crate::error`]、[`crate::permissions`]、[`crate::state_machine`]、[`crate::events`]；
//!   - 集成测试：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`、`tests/architecture_alignment.rs`；
//!   - 下游 Crate：Layer 1–4 全部模块（`kernel-jepa`、`kernel-llm`、`kernel-runtime`、`kernel-harness`、`kernel-agents`、`kernel-gateway`）。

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

/// 返回带 UTC 时区的当前系统墙上时钟时间戳。
///
/// # 详细描述
/// 领域层统一使用 `DateTime<Utc>`（RFC 3339 / ISO 8601 `Z` 时区），消除跨时区机器持久化与日志比对歧义。
///
/// # 参数
/// - 无。
///
/// # 返回值
/// - `DateTime<Utc>`：当前 UTC 时间点（永不失败）。
///
/// # 调用与依赖关系
/// - **引用了什么**：`chrono::Utc::now`。
/// - **被什么引用**：[`Decree::from_sanitized`]、`TryFrom<DecreeRaw>`、`TryFrom<StateChangeRaw>`、
///   `TryFrom<ImperialApprovalCommandRaw>`、[`crate::state_machine::transition_decree`]、[`crate::events::DomainEvent::now`]。
pub fn utc_now() -> DateTime<Utc> {
    Utc::now()
}

/// 明代内阁制架构下的六部执行部门枚举。
///
/// # 详细描述
/// 在通信白名单矩阵与 9 态状态机中，六部共享“部门级”拓扑约束（仅向内阁与早朝官汇报，严禁跨部横向私联）；
/// 在 [`crate::permissions::CapabilityPolicy`] 工具/技能授权、内阁 [`SubTask`] 分派与吏部技能考评中则精确区分到具体部门。
///
/// # 调用与依赖关系
/// - **被什么引用**：[`AgentRole::Department`]、[`SubTask`]、[`crate::permissions::GovernanceStage::required_actor`]、
///   [`crate::permissions::SkillAssessmentReport`]、[`crate::state_machine::allowed_transition_actors`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepartmentKind {
    /// 工部：工程脚手架、基础设施搭建与运行时策略部署落地。
    Works,
    /// 兵部：核心业务逻辑研发、自动化桌面/浏览器控制与单元测试。
    Military,
    /// 礼部：技术文档、ADR 规范编写与长期知识归档。
    Rites,
    /// 户部：Token 成本计量、双计费账本统计与资源配额报表。
    Revenue,
    /// 刑部：安全合规审计、高危命令/外设护栏审查与独立完工核验。
    Justice,
    /// 吏部：工具/技能 `CapabilityPolicy` 治理、技能培训修订与黄金基准考核。
    Personnel,
}

impl DepartmentKind {
    /// 全部 6 个执行部门的穷举常量数组（供全空间穷举测试与权限/状态机规则展开使用）。
    pub const ALL: [Self; 6] = [
        Self::Works,
        Self::Military,
        Self::Rites,
        Self::Revenue,
        Self::Justice,
        Self::Personnel,
    ];

    /// 返回部门的规范 `snake_case` 标识字符串（如 `"works"`、`"military"`）。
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

/// 系统中真正的智能体角色枚举（唯一合法的身份持有者与状态迁移责任主体 `actor`）。
///
/// # 详细描述
/// 只有此枚举成员才可以构造成 [`AgentIdentity`]、记录进 [`StateChange::actor`] 或作为 [`crate::events::DomainEvent::actor`]；
/// 诸如 `TaskQueue` 等系统基础设施端点被严格隔离在 [`SystemEndpoint`] 中，从编译期防止基础设施冒充审批或执行责任人。
///
/// # 序列化契约（参见架构决策 `D-08`）
/// - 独立角色序列化为小写字符串：`"emperor"`、`"crown_prince"`、`"consort"`、`"cabinet"`、`"herald"`；
/// - 六部变体 `Department(kind)` 采用 Serde 默认外部标签对象格式：`{"department":"works"}`；
/// - [`AgentRole::as_str`] 与 `Display` 则输出紧凑单字符串格式 `"department:works"`（专供日志与 SQLite 文本索引列）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DepartmentKind`]。
/// - **被什么引用**：[`CommunicationEndpoint`]、[`AgentIdentity`]、[`StateChange`]、
///   [`crate::permissions`]、[`crate::state_machine`]、[`crate::events::DomainEvent`] 及下游全部业务 Crate。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    /// 皇帝（人类最高决策者）：发起旨意、执行批红（批准/驳回/亲裁）以及唯一拥有非终态取消权的角色。
    Emperor,
    /// 太子（前殿入口分拣）：负责意图初判、闲聊分流、提示词清洗与生成 [`SanitizedDecree`]。
    CrownPrince,
    /// 妃子（直连闲聊角色）：仅与皇帝对话，物理隔离一切文件/终端/桌面工具，不参与奏章流转。
    Consort,
    /// 内阁首辅（票拟与 Configurator 中枢）：负责分析旨意、内部自审、拆解无环 [`SubTask`] DAG 并下发 [`ModulationSpec`]。
    Cabinet,
    /// 六部执行部门（按 [`DepartmentKind`] 细分 6 个具体职能部门）。
    Department(DepartmentKind),
    /// 早朝官（0-LLM 确定性播报员）：汇聚领域事件流生成进度简报与结项奏报，完成 `Reporting -> Completed` 收口。
    Herald,
}

impl AgentRole {
    /// 涵盖 5 个独立角色与 6 个具体部门共 11 个具体角色的穷举常量数组。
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

    /// 若当前角色属于六部则返回对应的 `Some(DepartmentKind)`，否则返回 `None`。
    pub const fn department_kind(self) -> Option<DepartmentKind> {
        match self {
            Self::Department(kind) => Some(kind),
            _ => None,
        }
    }

    /// 返回粗粒度角色分类名（所有六部统一返回 `"department"`，兼容旧版 Python 阶段 02/03 分类口径）。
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

    /// 返回区分具体六部（形如 `"department:works"`）的紧凑规范字符串标识。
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
/// # 详细描述
/// 这些端点仅作为受控消息投递目标存在于通信矩阵中，不可构造 [`AgentIdentity`] 或充当状态迁移 `actor`。
///
/// # 序列化契约
/// - 统一序列化为 `"task_queue"`；反序列化同时兼容历史 Python 阶段 02 别名 `"arq"`。
///
/// # 调用与依赖关系
/// - **被什么引用**：[`CommunicationEndpoint::System`]、[`crate::permissions::allowed_recipients`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SystemEndpoint {
    /// 持久化异步任务队列（序列化为 `"task_queue"`，反序列化同时兼容历史 `"arq"` 别名）。
    #[serde(rename = "task_queue", alias = "arq")]
    TaskQueue,
}

impl SystemEndpoint {
    /// 全部系统基础设施端点的穷举常量数组。
    pub const ALL: [Self; 1] = [Self::TaskQueue];

    /// 返回基础设施端点的规范字符串标识（`"task_queue"`）。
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

/// 统一的通信端点枚举，涵盖全部 11 个 [`AgentRole`] 与 1 个 [`SystemEndpoint`]。
///
/// # 详细描述
/// 使用 `#[serde(untagged)]` 直接透传内层枚举的无交集 JSON 表示（角色字符串/`{"department":...}` vs `"task_queue"`/`"arq"`），
/// 使通信审计日志保持扁平简洁。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`AgentRole`]、[`SystemEndpoint`]。
/// - **被什么引用**：[`AgentIdentity::can_send_to`]、[`AgentIdentity::require_can_send_to`]、
///   [`crate::permissions::{PermissionDecision, allowed_recipients, evaluate_communication, can_send, ensure_can_send}`]、
///   `tests/exhaustive_invariants.rs`（`12 × 12 = 144` 全空间通信对穷举校验）。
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
    /// 构造并校验 [`AgentIdentity`]：自动裁剪 `name` 首尾空白并拒绝空名称。
    ///
    /// # 参数
    /// - `role`：智能体所属法定角色 [`AgentRole`]。
    /// - `name`：人类可读展示名称（裁剪后必须非空）。
    /// - `workspace`：可选的绑定沙箱工作区根目录 `Option<PathBuf>`（妃子与早朝官等无工具角色可传 `None`）。
    ///
    /// # 返回值
    /// - `Ok(AgentIdentity)`：合法的智能体身份实例。
    /// - `Err(DomainError::BlankField { field: "name" })`：当 `name` 为空或仅含空白字符时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]。
    /// - **被什么引用**：`TryFrom<AgentIdentityRaw>`、`tests/domain_contracts.rs`、下游 `kernel-agents` `RoleProfile` 初始化。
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

    /// 返回规范化后的智能体展示名称切片。
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 返回绑定的沙箱工作区路径只读引用（如有）。
    pub fn workspace(&self) -> Option<&PathBuf> {
        self.workspace.as_ref()
    }

    /// 判断当前智能体是否有权向指定接收端点 `recipient` 发送消息（布尔便捷接口）。
    ///
    /// # 参数
    /// - `recipient`：任意可转换为 [`CommunicationEndpoint`] 的目标（[`AgentRole`]、[`SystemEndpoint`] 或 [`CommunicationEndpoint`]）。
    ///
    /// # 返回值
    /// - `true`：白名单矩阵允许通信；`false`：自发自收或越权。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`evaluate_communication`]。
    /// - **被什么引用**：`tests/domain_contracts.rs`、下游 `kernel-agents` / `kernel-harness`。
    pub fn can_send_to(&self, recipient: impl Into<CommunicationEndpoint>) -> bool {
        evaluate_communication(self.role.into(), recipient.into()).allowed
    }

    /// 强制校验当前智能体向 `recipient` 发送消息的权限；越权时返回 [`DomainError::PermissionDenied`]。
    ///
    /// # 参数
    /// - `recipient`：任意可转换为 [`CommunicationEndpoint`] 的接收目标。
    ///
    /// # 返回值
    /// - `Ok(PermissionDecision)`：通信获准，返回审计记录。
    /// - `Err(DomainError::PermissionDenied(decision))`：通信被白名单矩阵拦截。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`evaluate_communication`]、[`DomainError::PermissionDenied`]。
    /// - **被什么引用**：`tests/domain_contracts.rs`、下游 `kernel-harness::PolicyGate`。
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
    /// 构造经过完整校验与幂等归一化的 [`SanitizedDecree`]。
    ///
    /// # 参数
    /// - `raw_message`：用户输入的原始消息文本（裁剪后非空）。
    /// - `title`：提炼出的短标题（裁剪后非空）。
    /// - `note`：整理后的自然语言任务说明（裁剪后非空）。
    /// - `cleaned_text`：剥离标签/噪音后的核心指令正文（裁剪后非空）。
    /// - `extracted_paths`：提取出的相关文件/目录路径序列（自动裁剪、去空并按首次出现保序去重）。
    /// - `extracted_metadata`：提取出的附加元数据键值字典（自动裁剪键值并丢弃任一侧为空的条目）。
    ///
    /// # 返回值
    /// - `Ok(SanitizedDecree)`：满足全部非空与归一化不变式的清洗结果对象。
    /// - `Err(DomainError::BlankField)`：`raw_message`、`title`、`note`、`cleaned_text` 中任一字段裁剪后为空时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]、[`dedupe_paths`]、[`normalize_string_mapping`]。
    /// - **被什么引用**：`TryFrom<SanitizedDecreeRaw>`、`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`、
    ///   下游 `kernel-agents::CrownPrinceAgent`（太子清洗输出）。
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
    /// # 详细描述
    /// 自动生成全新 32 位小写无横线 UUID v4 [`DecreeId`]，并将 `created_at` 与 `updated_at`
    /// 原子对齐至同一 UTC 时刻，天然满足 `updated_at >= created_at` 构造不变式。
    ///
    /// # 参数
    /// - `sanitized`：太子前殿已校验完毕的 [`SanitizedDecree`] 只读引用。
    /// - `status`：可选初始状态 `Option<DecreeStatus>`（传 `None` 时默认设为 [`DecreeStatus::Received`]）。
    ///
    /// # 返回值
    /// - [`Decree`]：可立即入队进入朝廷流转的新旨意实体（永不失败）。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`utc_now`]、[`DecreeId::new_v4`]。
    /// - **被什么引用**：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`、
    ///   下游 `kernel-gateway` / `kernel-harness` 接旨入队入口。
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

    /// 从显式字段包 [`DecreeParts`] 构造 [`Decree`]（用于存储层反持久化与 JSON 反序列化），强制校验全部领域不变式。
    ///
    /// # 参数
    /// - `parts`：包含完整字段与起止时间戳的 [`DecreeParts`]（按值消费）。
    ///
    /// # 返回值
    /// - `Ok(Decree)`：时间顺序合法且文本/路径/元数据均已归一化的旨意实体。
    /// - `Err(DomainError::InvalidTimestampOrder)`：当 `parts.updated_at < parts.created_at` 时返回。
    /// - `Err(DomainError::BlankField)`：当 `raw_message`、`title` 或 `note` 裁剪后为空串时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`DomainError::InvalidTimestampOrder`]、[`normalize_required_text`]、[`dedupe_paths`]、[`normalize_string_mapping`]。
    /// - **被什么引用**：`TryFrom<DecreeRaw>`、`tests/domain_contracts.rs`、下游 `kernel-runtime` SQLite / 检查点加载器。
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
    /// 构造并校验单条子任务节点（默认挂载最保守的 [`ModulationSpec::default`]）。
    ///
    /// # 详细描述
    /// 对 `subtask_id`、`title`、`description` 执行裁剪拒空；对 `depends_on` 与 `estimated_files`
    /// 均调用 [`dedupe_paths`] 执行裁剪、去空与保序去重（其中 `depends_on` 去重确保 DAG 无重边，保障拓扑排序入度精确）。
    ///
    /// # 参数
    /// - `subtask_id`：票拟内唯一的子任务标识字符串。
    /// - `title`：子任务简短标题。
    /// - `description`：交付给承接部门的详细执行说明。
    /// - `department`：承接该子任务的六部部门 [`DepartmentKind`]。
    /// - `depends_on`：前置依赖子任务 `subtask_id` 列表。
    /// - `estimated_files`：预估读取或修改的目标文件路径列表。
    ///
    /// # 返回值
    /// - `Ok(SubTask)`：合法的子任务节点。
    /// - `Err(DomainError::BlankField)`：`subtask_id`、`title`、`description` 任一为空白时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]、[`dedupe_paths`]、[`ModulationSpec::default`]。
    /// - **被什么引用**：`TryFrom<SubTaskRaw>`、`tests/domain_contracts.rs`、`tests/architecture_alignment.rs`、
    ///   下游 `kernel-agents::CabinetAgent`。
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
    /// 构造并校验内阁票拟方案 [`CabinetDraft`]（含无环子任务 DAG 拓扑验证）。
    ///
    /// # 参数
    /// - `input`：票拟输入字段包 [`CabinetDraftInput`]（按值消费）。
    ///
    /// # 返回值
    /// - `Ok(CabinetDraft)`：通过非空校验与子任务有向无环图（DAG）验证的不可变票拟方案。
    /// - `Err(DomainError::EmptyDraftSubtasks)`：当 `input.verdict == ReviewVerdict::Approved` 但 `subtasks` 为空时返回。
    /// - `Err(DomainError::DuplicateSubtaskId | SelfDependentSubtask | UnknownSubtaskDependency | CyclicSubtaskDependencies)`：
    ///   当 `subtasks` 违反 DAG 结构不变量时返回。
    /// - `Err(DomainError::BlankField)`：当 `title`、`analysis`、`risk_assessment`、`self_review_notes` 任一为空白时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：私有函数 `validate_subtask_dag`、[`normalize_required_text`]、[`dedupe_paths`]。
    /// - **被什么引用**：`TryFrom<CabinetDraftRaw>`、`tests/domain_contracts.rs`、
    ///   下游 `kernel-agents::CabinetAgent` 与 `kernel-harness` DAG 调度器。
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
    /// 构造并校验状态迁移记录 [`StateChange`]：禁止原地迁移，并对可选 `reason` 执行裁剪与拒空。
    ///
    /// # 参数
    /// - `decree_id`：所属旨意唯一标识 [`DecreeId`]。
    /// - `from_status`：迁移前的源状态 [`DecreeStatus`]。
    /// - `to_status`：迁移后的目标状态 [`DecreeStatus`]（必须与 `from_status` 不同）。
    /// - `actor`：触发迁移的法定智能体角色 [`AgentRole`]。
    /// - `reason`：可选说明文本 `Option<&str>`（`Some("   ")` 纯空白将被拒绝）。
    /// - `changed_at`：状态迁移发生的 UTC 时间戳 `DateTime<Utc>`。
    ///
    /// # 返回值
    /// - `Ok(StateChange)`：合法的不可变状态变更记录。
    /// - `Err(DomainError::NoopStateChange)`：当 `from_status == to_status` 时返回。
    /// - `Err(DomainError::BlankField { field: "reason" })`：当 `reason` 为纯空白串时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`DomainError::NoopStateChange`]、[`normalize_optional_text`]。
    /// - **被什么引用**：`TryFrom<StateChangeRaw>`、[`crate::state_machine::transition_decree_at`]、`tests/domain_contracts.rs`。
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
/// # 详细描述
/// 采用两遍线性扫描建图 + 非递归 Kahn 拓扑排序算法（零递归调用，彻底消除深层依赖链栈溢出风险）：
/// 1. **节点唯一性检查**：建立 `subtask_id -> 切片下标` 哈希表，拦截任何重复 `subtask_id`；
/// 2. **有向边合法性检查**：遍历每条子任务的 `depends_on`，优先拦截自环（`dep_id == task.subtask_id()`）与引用未知节点的悬空边；
/// 3. **Kahn 环路检测**：依托 [`SubTask::new`] 已通过 [`dedupe_paths`] 对 `depends_on` 去重的不变式，入度统计严格等于唯一前驱数；
///    从全部入度为 `0` 的起点逐层剥离出边，若最终出队计数 `visited < subtasks.len()`，残余非零入度子图必含至少一个有向环。
///
/// # 参数
/// - `subtasks`：待校验的子任务切片 `&[SubTask]`（空切片视作合法平凡 DAG，返回 `Ok(())`）。
///
/// # 返回值
/// - `Ok(())`：所有节点 ID 唯一、所有依赖引用有效且有向图严格无环。
/// - `Err(DomainError::DuplicateSubtaskId)`：存在重名 `subtask_id`。
/// - `Err(DomainError::SelfDependentSubtask)`：某节点声明依赖自身。
/// - `Err(DomainError::UnknownSubtaskDependency)`：某节点依赖了不在列表中的 `subtask_id`。
/// - `Err(DomainError::CyclicSubtaskDependencies)`：存在长度 `>= 2` 的有向依赖环。
///
/// # 复杂度
/// - 时间复杂度：`O(V + E)`；空间复杂度：`O(V + E)`（`V` 为子任务节点数，`E` 为有向依赖边总数）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`SubTask::subtask_id`]、[`SubTask::depends_on`]、[`DomainError`]。
/// - **被什么引用**：仅被 [`CabinetDraft::new`] 在构造与反序列化入口调用。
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
    /// 使用空结构体变体确保 Serde 内部标签模式下严格执行 `deny_unknown_fields`。
    Approve {},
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
            ImperialApprovalActionRaw::Approve {} => Ok(Self::approve()),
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
    /// 构造绑定可选桌面结构指纹的皇帝批红命令实体。
    ///
    /// # 参数
    /// - `decree_id`：被审批旨意的唯一标识 [`DecreeId`]。
    /// - `action`：皇帝作出的具体批红决策动作 [`ImperialApprovalAction`]。
    /// - `expected_fingerprint`：若该批红涉及挂起中的高危桌面操作，传入挂起时刻采集的 [`StructuralFingerprint`]；纯政务/终端票拟传 `None`。
    /// - `decided_at`：批红作出的 UTC 时间戳 `DateTime<Utc>`。
    ///
    /// # 返回值
    /// - [`ImperialApprovalCommand`]：不可变批红命令实体。
    ///
    /// # 调用与依赖关系
    /// - **被什么引用**：`TryFrom<ImperialApprovalCommandRaw>`、`tests/architecture_alignment.rs`、
    ///   [`crate::events::DomainEventKind::ImperialApprovalRecorded`]、下游 `kernel-gateway` `/api/v1/decrees/{id}/approval`。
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

    /// 校验恢复现场的桌面结构指纹 `current` 是否仍与本次批红绑定的期望指纹一致（`TM-CUA-08`）。
    ///
    /// # 参数
    /// - `&self`：当前批红命令实体。
    /// - `current`：恢复执行前实时采集到的现场桌面结构指纹 `Option<&StructuralFingerprint>`。
    ///
    /// # 返回值
    /// - `Ok(())`：当本批红未绑定桌面指纹（`expected_fingerprint == None`），或 `current` 存在且 9 个结构字段完全一致时返回。
    /// - `Err(DomainError::ApprovalTargetChanged)`：当绑定了期望指纹但现场缺失指纹（`current == None`），或任一结构字段发生漂移时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`StructuralFingerprint::verify_unchanged`]、[`StructuralFingerprint::root_id`]、[`DomainError::ApprovalTargetChanged`]。
    /// - **被什么引用**：`tests/architecture_alignment.rs`、下游 `kernel-harness` 批红恢复门禁。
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
