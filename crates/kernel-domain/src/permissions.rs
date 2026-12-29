//! 通信白名单矩阵、工具/技能能力（Capability）授权与吏部考评治理模块。
//!
//! # 模块详细描述
//! 本模块承载 `kernel-domain` 的双层确定性安全门禁与吏部技能自进化治理模型：
//! 1. **第一层：通信白名单矩阵（Communication Matrix）**：1:1 复刻并按 12 个具体端点（11 角色 + `TaskQueue`）
//!    展开全空间 `12 × 12 = 144` 对通信白名单，强制禁止自发自收、禁止六部横向直连、禁止六部越过内阁直报皇帝，
//!    并限制基础设施 `TaskQueue` 只收不发；
//! 2. **第二层：默认拒绝能力授权（Fail-Closed `CapabilityPolicy`）**：按 `(AgentRole, ResourceKind, CapabilityScope)`
//!    三元组显式授权；除 `Admin` 覆盖全部作用域外，`ReadOnly`、`WorkspaceWrite`、`Execute` 彼此严格正交互不包含；
//! 3. **四阶策略治理与吏部定期考核闭环**：固化“吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地”线性治理状态机
//!    [`GovernanceStage`]、五类治理提案 [`GovernanceProposalKind`] 以及强制满足“安全违规必评 `ViolationRollback`”
//!    不变式的技能考核报告 [`SkillAssessmentReport`]。
//!
//! # 调用与依赖关系
//! - **引用了什么**：标准库（`BTreeSet`、`fmt`）、`serde`、[`crate::error::DomainError`]、
//!   [`crate::models::{AgentRole, CommunicationEndpoint, DepartmentKind, SystemEndpoint}`]、
//!   [`crate::validation::normalize_required_text`]。
//! - **被什么引用**：
//!   - 本 Crate 内部：[`crate::error::DomainError`]、[`crate::models::AgentIdentity`]（`can_send_to` / `require_can_send_to`）、
//!     [`crate::events::DomainEventKind`]；
//!   - 集成测试：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`、`tests/architecture_alignment.rs`；
//!   - 下游 Crate：`kernel-harness::PolicyGate`（每步动作与消息投递前置鉴权）、`kernel-jepa`（纯 Rust `IC = +∞` 越权一票否决）、
//!     `kernel-agents::PersonnelDepartment`（吏部技能培训与黄金基准考核）、`kernel-gateway`（`/api/v1/reports/personnel`）。

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::models::{AgentRole, CommunicationEndpoint, DepartmentKind, SystemEndpoint};
use crate::validation::normalize_required_text;

/// 一次通信权限矩阵校验的判定结果值对象。
///
/// # 详细描述
/// 同时保存发送方、接收方、布尔结论与可读审计原因，既可在放行时写入 [`crate::events::DomainEventKind::CommunicationEvaluated`]，
/// 又可在拒绝时直接包裹进 [`DomainError::PermissionDenied`] 抛出。启用 `deny_unknown_fields` 防止反序列化注入额外字段。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`CommunicationEndpoint`]。
/// - **被什么引用**：[`evaluate_communication`]、[`ensure_can_send`]、[`crate::models::AgentIdentity::require_can_send_to`]、
///   [`DomainError::PermissionDenied`]、[`crate::events::DomainEventKind::CommunicationEvaluated`]。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionDecision {
    /// 发起消息的发送方端点。
    pub sender: CommunicationEndpoint,
    /// 目标消息的接收方端点。
    pub recipient: CommunicationEndpoint,
    /// 是否允许本次通信。
    pub allowed: bool,
    /// 判定依据说明（用于日志追踪与越权错误提示）。
    pub reason: String,
}

impl fmt::Display for PermissionDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

/// 返回指定发送端点 `sender` 在内阁制白名单矩阵中允许直连的所有接收端点集合。
///
/// # 详细描述
/// 通信拓扑规则：
/// - `Emperor` -> `CrownPrince` | `Consort` | `Cabinet`
/// - `CrownPrince` -> `Emperor` | `TaskQueue`
/// - `Consort` -> `Emperor`
/// - `Cabinet` -> `Emperor` | 所有六部（`DepartmentKind::ALL`） | `Herald`
/// - `Department(_)` -> `Cabinet` | `Herald`（禁止跨部横向直连，也禁止越过内阁直报皇帝）
/// - `Herald` -> `Emperor`
/// - `TaskQueue` -> 空集（只收不发）
///
/// # 参数
/// - `sender`：消息发送方端点 [`CommunicationEndpoint`]。
///
/// # 返回值
/// - `BTreeSet<CommunicationEndpoint>`：允许接收 `sender` 消息的目标端点有序集合（永不失败）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`CommunicationEndpoint`]、[`AgentRole`]、[`DepartmentKind::ALL`]、[`SystemEndpoint`]。
/// - **被什么引用**：[`evaluate_communication`]、`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`。
pub fn allowed_recipients(sender: CommunicationEndpoint) -> BTreeSet<CommunicationEndpoint> {
    let mut recipients = BTreeSet::new();
    match sender {
        CommunicationEndpoint::Agent(AgentRole::Emperor) => {
            recipients.insert(AgentRole::CrownPrince.into());
            recipients.insert(AgentRole::Consort.into());
            recipients.insert(AgentRole::Cabinet.into());
        }
        CommunicationEndpoint::Agent(AgentRole::CrownPrince) => {
            recipients.insert(AgentRole::Emperor.into());
            recipients.insert(SystemEndpoint::TaskQueue.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Consort) => {
            recipients.insert(AgentRole::Emperor.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Cabinet) => {
            recipients.insert(AgentRole::Emperor.into());
            for dept in DepartmentKind::ALL {
                recipients.insert(AgentRole::Department(dept).into());
            }
            recipients.insert(AgentRole::Herald.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Department(_)) => {
            // 六部只向内阁或早朝官汇报，严禁部门之间横向直连以维持树状责任链。
            recipients.insert(AgentRole::Cabinet.into());
            recipients.insert(AgentRole::Herald.into());
        }
        CommunicationEndpoint::Agent(AgentRole::Herald) => {
            recipients.insert(AgentRole::Emperor.into());
        }
        CommunicationEndpoint::System(SystemEndpoint::TaskQueue) => {
            // 任务队列属于只收不发的系统基础设施，永不主动发起对外通信。
        }
    }
    recipients
}

/// 根据内阁制白名单矩阵评估 `sender -> recipient` 通信是否被允许。
///
/// # 详细描述
/// 1. 优先显式拦截任何自发自收（`sender == recipient`），防止消息死循环或角色自审绕过独立治理；
/// 2. 查询 [`allowed_recipients(sender)`](allowed_recipients) 判断目标是否在白名单集合中；
/// 3. 构造并返回带规范化原因文本的 [`PermissionDecision`]。
///
/// # 参数
/// - `sender`：发送方通信端点 [`CommunicationEndpoint`]。
/// - `recipient`：接收方通信端点 [`CommunicationEndpoint`]。
///
/// # 返回值
/// - [`PermissionDecision`]：包含 `allowed` 布尔结论及英文可读审计原因的判定结果（永不失败）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`allowed_recipients`]、[`PermissionDecision`]。
/// - **被什么引用**：[`can_send`]、[`ensure_can_send`]、[`crate::models::AgentIdentity::can_send_to`]、
///   [`crate::models::AgentIdentity::require_can_send_to`]、`tests/exhaustive_invariants.rs`。
pub fn evaluate_communication(
    sender: CommunicationEndpoint,
    recipient: CommunicationEndpoint,
) -> PermissionDecision {
    // 禁止任何端点自发自收，避免消息循环或角色自审替代独立治理环节。
    if sender == recipient {
        return PermissionDecision {
            sender,
            recipient,
            allowed: false,
            reason: format!("{sender} cannot communicate with itself in the domain matrix"),
        };
    }

    if allowed_recipients(sender).contains(&recipient) {
        return PermissionDecision {
            sender,
            recipient,
            allowed: true,
            reason: format!("{sender} can communicate with {recipient}"),
        };
    }

    PermissionDecision {
        sender,
        recipient,
        allowed: false,
        reason: format!("{sender} cannot communicate with {recipient}"),
    }
}

/// 轻量级通信权限布尔检查辅助函数。
///
/// # 参数
/// - `sender`：发送方通信端点 [`CommunicationEndpoint`]。
/// - `recipient`：接收方通信端点 [`CommunicationEndpoint`]。
///
/// # 返回值
/// - `true`：白名单放行；`false`：自发自收或未在白名单中。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`evaluate_communication`]。
/// - **被什么引用**：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`、下游 `kernel-harness` 快速布尔路由判定。
pub fn can_send(sender: CommunicationEndpoint, recipient: CommunicationEndpoint) -> bool {
    evaluate_communication(sender, recipient).allowed
}

/// 强制校验通信权限；若未被白名单矩阵允许则返回 [`DomainError::PermissionDenied`]。
///
/// # 参数
/// - `sender`：发送方通信端点 [`CommunicationEndpoint`]。
/// - `recipient`：接收方通信端点 [`CommunicationEndpoint`]。
///
/// # 返回值
/// - `Ok(PermissionDecision)`：通信合法，返回 `allowed == true` 的审计记录供事件落盘。
/// - `Err(DomainError::PermissionDenied(decision))`：通信被拒，携带完整拒绝上下文。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`evaluate_communication`]、[`DomainError::PermissionDenied`]。
/// - **被什么引用**：`tests/domain_contracts.rs`、下游 `kernel-harness::PolicyGate` 消息投递前置校验。
pub fn ensure_can_send(
    sender: CommunicationEndpoint,
    recipient: CommunicationEndpoint,
) -> Result<PermissionDecision, DomainError> {
    let decision = evaluate_communication(sender, recipient);
    if decision.allowed {
        Ok(decision)
    } else {
        Err(DomainError::PermissionDenied(decision))
    }
}

/// 经过空白裁剪与非空校验的工具、技能或系统能力资源标识符。
///
/// # 详细描述
/// 内部字段保持私有并通过 `#[serde(try_from = "String")]` 反序列化，
/// 防止外部绕过构造器注入前后空格（如 `" file_ops "` 与 `"file_ops"` 不匹配）或纯空白 ID 导致授权核对失效。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`normalize_required_text`]、[`DomainError`]。
/// - **被什么引用**：[`ResourceKind`]、[`SkillAssessmentInput`]、[`SkillAssessmentReport`]。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct ResourceId(String);

impl ResourceId {
    /// 裁剪首尾空白并校验非空，构造规范化的 [`ResourceId`]。
    ///
    /// # 参数
    /// - `raw`：原始资源标识字符串。
    ///
    /// # 返回值
    /// - `Ok(ResourceId)`：去除首尾空白后的合法资源 ID。
    /// - `Err(DomainError::BlankField { field: "resource_id" })`：裁剪后为空串时返回。
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "resource_id")?;
        Ok(Self(normalized))
    }

    /// 返回规范化后的资源标识字符串切片。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ResourceId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 受 [`CapabilityPolicy`] 保护的受控资源枚举（内置工具、技能包或细粒度系统能力）。
///
/// # 详细描述
/// JSON 采用相邻标签 `{"kind": "tool" | "skill" | "system_capability", "id": "<trimmed>"}` 编码；
/// 通过 `#[serde(try_from = "ResourceKindRaw")]` 将反序列化统一收敛到智能构造器，
/// 确保从策略文件或外部 JSON 载入时同样触发空白裁剪、空串拒绝与未知字段拦截。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ResourceId`]、[`normalize_required_text`]、[`DomainError`]。
/// - **被什么引用**：[`CapabilityGrant`]、[`CapabilityDecision`]、[`CapabilityPolicy::evaluate`]、
///   [`CapabilityPolicy::ensure_allowed`]、下游 `kernel-harness::PolicyGate` 与 `kernel-runtime` 控制器能力核验。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "snake_case",
    try_from = "ResourceKindRaw"
)]
pub enum ResourceKind {
    /// 固定化内置工具（如 `file_ops`、`shell`、`test_runner`）。
    Tool(ResourceId),
    /// 技能包资产（对应 `SKILL.md + scripts/` 扩展能力）。
    Skill(ResourceId),
    /// 细粒度系统级高危能力开关（如 `computer.clipboard.write`、`computer.physical_input`）。
    SystemCapability(ResourceId),
}

/// `ResourceKind` 的反序列化影子枚举，拒绝未知字段并路由至智能构造器。
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum ResourceKindRaw {
    Tool(String),
    Skill(String),
    SystemCapability(String),
}

impl TryFrom<ResourceKindRaw> for ResourceKind {
    type Error = DomainError;

    fn try_from(raw: ResourceKindRaw) -> Result<Self, Self::Error> {
        match raw {
            ResourceKindRaw::Tool(id) => Self::tool(id),
            ResourceKindRaw::Skill(id) => Self::skill(id),
            ResourceKindRaw::SystemCapability(id) => Self::system_capability(id),
        }
    }
}

impl ResourceKind {
    /// 构造经过校验与单次归一化的内置工具资源标识。
    ///
    /// # 参数
    /// - `id`：工具名称字符串（如 `"file_ops"`）。
    ///
    /// # 返回值
    /// - `Ok(ResourceKind::Tool(ResourceId))`：已裁剪首尾空白的工具资源标识。
    /// - `Err(DomainError::BlankField { field: "tool_id" })`：当输入为空或纯空白时返回。
    pub fn tool(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Tool(ResourceId(normalize_required_text(
            id.as_ref(),
            "tool_id",
        )?)))
    }

    /// 构造经过校验与单次归一化的技能包资源标识。
    ///
    /// # 参数
    /// - `id`：技能包标识字符串（如 `"rust-debug"`）。
    ///
    /// # 返回值
    /// - `Ok(ResourceKind::Skill(ResourceId))`：已裁剪首尾空白的技能资源标识。
    /// - `Err(DomainError::BlankField { field: "skill_id" })`：当输入为空或纯空白时返回。
    pub fn skill(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Skill(ResourceId(normalize_required_text(
            id.as_ref(),
            "skill_id",
        )?)))
    }

    /// 构造经过校验与单次归一化的细粒度系统能力标识。
    ///
    /// # 参数
    /// - `id`：系统级能力开关标识（如 `"computer.clipboard.write"`）。
    ///
    /// # 返回值
    /// - `Ok(ResourceKind::SystemCapability(ResourceId))`：已裁剪首尾空白的系统能力标识。
    /// - `Err(DomainError::BlankField { field: "capability_id" })`：当输入为空或纯空白时返回。
    pub fn system_capability(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::SystemCapability(ResourceId(normalize_required_text(
            id.as_ref(),
            "capability_id",
        )?)))
    }

    /// 返回归一化后的底层资源 ID 字符串切片（不含 `"tool:"` 等类别前缀）。
    pub fn id(&self) -> &str {
        match self {
            Self::Tool(id) | Self::Skill(id) | Self::SystemCapability(id) => id.as_str(),
        }
    }
}

impl fmt::Display for ResourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tool(id) => write!(f, "tool:{id}"),
            Self::Skill(id) => write!(f, "skill:{id}"),
            Self::SystemCapability(id) => write!(f, "capability:{id}"),
        }
    }
}

/// 工具、技能或系统能力调用的访问权限作用域等级。
///
/// # 详细描述
/// 遵循严格正交的最小权限模型：除 `Admin` 覆盖全部 4 种作用域外，
/// `ReadOnly`、`WorkspaceWrite` 与 `Execute` 互不包含（拥有命令执行权并不自动赋予文件改写权）。
///
/// # 调用与依赖关系
/// - **引用了什么**：`serde::{Deserialize, Serialize}`。
/// - **被什么引用**：[`CapabilityGrant`]、[`CapabilityDecision`]、[`CapabilityPolicy::evaluate`]、
///   [`CapabilityPolicy::ensure_allowed`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityScope {
    /// 只读访问（检索、读取文件、查看状态）。
    ReadOnly,
    /// 工作区写入（在沙箱目录内修改或创建文件）。
    WorkspaceWrite,
    /// 命令、系统能力或脚本执行（运行测试、构建命令或外设受控动作）。
    Execute,
    /// 管理级全权限（覆盖全部作用域）。
    Admin,
}

impl CapabilityScope {
    /// 判断当前已授予的作用域 `self` 是否覆盖目标请求所需的作用域 `required`。
    ///
    /// # 参数
    /// - `self`：策略表中已授予该角色的作用域。
    /// - `required`：本次调用要求具备的作用域。
    ///
    /// # 返回值
    /// - `true`：`self == Admin` 或 `self == required`；
    /// - `false`：其余任何跨作用域组合。
    pub const fn covers(self, required: Self) -> bool {
        matches!(self, Self::Admin)
            || matches!(
                (self, required),
                (Self::ReadOnly, Self::ReadOnly)
                    | (Self::WorkspaceWrite, Self::WorkspaceWrite)
                    | (Self::Execute, Self::Execute)
            )
    }

    /// 返回作用域的规范 `snake_case` 标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::WorkspaceWrite => "workspace_write",
            Self::Execute => "execute",
            Self::Admin => "admin",
        }
    }
}

impl fmt::Display for CapabilityScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 吏部策略治理体系下的一条显式 Capability 授权记录。
///
/// # 详细描述
/// 三个字段均为强类型受控值对象（无非法状态），配合 `#[serde(deny_unknown_fields)]` 可安全序列化存入策略表。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`AgentRole`]、[`ResourceKind`]、[`CapabilityScope`]。
/// - **被什么引用**：[`CapabilityPolicy`]（内部 `BTreeSet<CapabilityGrant>` 元素）。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityGrant {
    /// 被授权的智能体角色。
    pub role: AgentRole,
    /// 被授权访问的工具、技能或系统能力资源。
    pub resource: ResourceKind,
    /// 授予的操作作用域等级。
    pub scope: CapabilityScope,
}

/// [`CapabilityPolicy::evaluate`] 产出的能力鉴权审计结果值对象。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`AgentRole`]、[`ResourceKind`]、[`CapabilityScope`]。
/// - **被什么引用**：[`CapabilityPolicy::evaluate`]、[`CapabilityPolicy::ensure_allowed`]、
///   [`DomainError::CapabilityDenied`]、[`crate::events::DomainEventKind::CapabilityEvaluated`]。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityDecision {
    /// 发起请求的角色。
    pub role: AgentRole,
    /// 请求访问的资源。
    pub resource: ResourceKind,
    /// 请求所需的权限作用域。
    pub scope: CapabilityScope,
    /// 是否放行该次调用。
    pub allowed: bool,
    /// 鉴权结果说明（用于审计记录与拒绝报错）。
    pub reason: String,
}

impl fmt::Display for CapabilityDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

/// 默认拒绝（Fail-Closed）的能力授权策略注册表。
///
/// # 详细描述
/// 内部使用 `BTreeSet<CapabilityGrant>` 去重并按确定性顺序维护全部授权项。
/// 只有在注册表中存在匹配 `(role, resource)` 且 `grant.scope.covers(required_scope)` 为真的显式记录时才放行；
/// 空策略表默认拒绝所有角色的一切工具、技能与高危系统能力调用。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`CapabilityGrant`]、[`CapabilityDecision`]、[`CapabilityScope::covers`]、[`DomainError::CapabilityDenied`]。
/// - **被什么引用**：`tests/domain_contracts.rs`、`tests/architecture_alignment.rs`、
///   下游 `kernel-harness::PolicyGate`、纯 Rust `IC` 校验器与吏部/工部运行时策略挂载器。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityPolicy {
    grants: BTreeSet<CapabilityGrant>,
}

impl CapabilityPolicy {
    /// 创建一个空的 Fail-Closed 能力策略表（默认拒绝一切访问）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 链式构建方法：消费当前策略表，插入一条 [`CapabilityGrant`] 并返回更新后的策略表。
    ///
    /// # 参数
    /// - `self`：当前策略表实例。
    /// - `grant`：待授予的 [`CapabilityGrant`] 记录。
    ///
    /// # 返回值
    /// - [`CapabilityPolicy`]：已包含该授权项的策略表。
    pub fn with_grant(mut self, grant: CapabilityGrant) -> Self {
        self.grants.insert(grant);
        self
    }

    /// 原地插入一条 [`CapabilityGrant`]。
    ///
    /// # 参数
    /// - `&mut self`：策略表可变引用。
    /// - `grant`：待插入的授权记录。
    ///
    /// # 返回值
    /// - `true`：该授权此前不存在，本次新增成功；`false`：完全相同的授权已存在（幂等无变化）。
    pub fn grant(&mut self, grant: CapabilityGrant) -> bool {
        self.grants.insert(grant)
    }

    /// 返回当前策略表中全部已注册授权的有序集合只读视图。
    pub fn grants(&self) -> &BTreeSet<CapabilityGrant> {
        &self.grants
    }

    /// 评估 `role` 是否有权以 `required_scope` 访问 `resource`（不抛错，返回审计判定对象）。
    ///
    /// # 参数
    /// - `role`：发起调用的智能体角色 [`AgentRole`]。
    /// - `resource`：目标受控资源只读引用 `&ResourceKind`。
    /// - `required_scope`：本次操作要求具备的作用域 [`CapabilityScope`]。
    ///
    /// # 返回值
    /// - [`CapabilityDecision`]：包含布尔结论与格式化审计原因的鉴权结果。
    pub fn evaluate(
        &self,
        role: AgentRole,
        resource: &ResourceKind,
        required_scope: CapabilityScope,
    ) -> CapabilityDecision {
        let allowed = self.grants.iter().any(|grant| {
            grant.role == role && &grant.resource == resource && grant.scope.covers(required_scope)
        });

        let reason = if allowed {
            format!("{role} is allowed {required_scope} access to {resource}")
        } else {
            format!("{role} is denied {required_scope} access to {resource}")
        };

        CapabilityDecision {
            role,
            resource: resource.clone(),
            scope: required_scope,
            allowed,
            reason,
        }
    }

    /// 强制执行 Capability 鉴权；未获授权时立即返回 [`DomainError::CapabilityDenied`]。
    ///
    /// # 参数
    /// - `role`：发起调用的智能体角色 [`AgentRole`]。
    /// - `resource`：目标受控资源只读引用 `&ResourceKind`。
    /// - `required_scope`：本次操作要求具备的作用域 [`CapabilityScope`]。
    ///
    /// # 返回值
    /// - `Ok(CapabilityDecision)`：鉴权通过。
    /// - `Err(DomainError::CapabilityDenied(decision))`：默认拒绝或作用域不足。
    pub fn ensure_allowed(
        &self,
        role: AgentRole,
        resource: &ResourceKind,
        required_scope: CapabilityScope,
    ) -> Result<CapabilityDecision, DomainError> {
        let decision = self.evaluate(role, resource, required_scope);
        if decision.allowed {
            Ok(decision)
        } else {
            Err(DomainError::CapabilityDenied(decision))
        }
    }
}

/// 权限策略与技能变更的四阶段治理流程枚举（`吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地`）。
///
/// # 详细描述
/// 确保任何新工具/技能接入、版本升降级或回滚都无法由单一部门闭门自批，必须依次穿过吏部、刑部、内阁与工部四道分权关卡。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`AgentRole`]、[`DepartmentKind`]、[`DomainError::{InvalidGovernanceTransition, UnauthorizedGovernanceActor}`]。
/// - **被什么引用**：[`DomainError`]、`tests/domain_contracts.rs`、下游 `kernel-agents` 四部门协同治理工作流。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceStage {
    /// 第一阶段：由吏部发起工具/技能或角色权限变更提案。
    ProposedByPersonnel,
    /// 第二阶段：由刑部进行安全合规审计。
    AuditedByJustice,
    /// 第三阶段：由内阁首辅审定批准。
    ApprovedByCabinet,
    /// 第四阶段：由工部将批准后的策略配置部署装入运行时。
    DeployedByWorks,
}

impl GovernanceStage {
    /// 返回进入当前治理阶段唯一法定的责任角色。
    ///
    /// # 参数
    /// - `self`：目标治理阶段 [`GovernanceStage`]。
    ///
    /// # 返回值
    /// - [`AgentRole`]：`Personnel`、`Justice`、`Cabinet` 或 `Works`。
    pub const fn required_actor(self) -> AgentRole {
        match self {
            Self::ProposedByPersonnel => AgentRole::Department(DepartmentKind::Personnel),
            Self::AuditedByJustice => AgentRole::Department(DepartmentKind::Justice),
            Self::ApprovedByCabinet => AgentRole::Cabinet,
            Self::DeployedByWorks => AgentRole::Department(DepartmentKind::Works),
        }
    }

    /// 校验从当前阶段 `self` 到下一阶段 `next` 是否严格满足四阶段单向线性顺序（禁止跳步、原地与回退）。
    pub const fn can_advance_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::ProposedByPersonnel, Self::AuditedByJustice)
                | (Self::AuditedByJustice, Self::ApprovedByCabinet)
                | (Self::ApprovedByCabinet, Self::DeployedByWorks)
        )
    }

    /// 推进策略治理阶段：先后校验阶段线性顺序与目标阶段的法定责任角色。
    ///
    /// # 参数
    /// - `self`：当前所处的治理阶段。
    /// - `next`：请求推进到达的下一治理阶段。
    /// - `actor`：实际执行本次推进的智能体角色 [`AgentRole`]。
    ///
    /// # 返回值
    /// - `Ok(GovernanceStage)`：合法推进后的新阶段 `next`。
    /// - `Err(DomainError::InvalidGovernanceTransition)`：跳步、回退或原地推进。
    /// - `Err(DomainError::UnauthorizedGovernanceActor)`：阶段顺序合法，但 `actor != next.required_actor()`。
    pub fn advance(self, next: Self, actor: AgentRole) -> Result<Self, DomainError> {
        if !self.can_advance_to(next) {
            return Err(DomainError::InvalidGovernanceTransition {
                from: self,
                to: next,
            });
        }
        let expected_actor = next.required_actor();
        if actor != expected_actor {
            return Err(DomainError::UnauthorizedGovernanceActor {
                actor,
                expected: expected_actor,
                stage: next,
            });
        }
        Ok(next)
    }

    /// 返回治理阶段的规范 `snake_case` 标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProposedByPersonnel => "proposed_by_personnel",
            Self::AuditedByJustice => "audited_by_justice",
            Self::ApprovedByCabinet => "approved_by_cabinet",
            Self::DeployedByWorks => "deployed_by_works",
        }
    }
}

impl fmt::Display for GovernanceStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 吏部发起的四阶治理提案动作类别。
///
/// # 调用与依赖关系
/// - **被什么引用**：`tests/architecture_alignment.rs`、下游 `kernel-agents::PersonnelDepartment`（定期考核退化时自动触发 `Downgrade` / `Rollback` 提案）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceProposalKind {
    /// 首次接入新工具/技能或授权记录。
    Install,
    /// 升级既有工具/技能版本或扩大作用域。
    Upgrade,
    /// 考核退化或风险收敛后降级至更保守版本/作用域。
    Downgrade,
    /// 回滚至上一已验证的黄金稳定版本。
    Rollback,
    /// 彻底吊销对应授权并下线资产。
    Revoke,
}

impl GovernanceProposalKind {
    /// 返回规范 `snake_case` 标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Upgrade => "upgrade",
            Self::Downgrade => "downgrade",
            Self::Rollback => "rollback",
            Self::Revoke => "revoke",
        }
    }
}

impl fmt::Display for GovernanceProposalKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 吏部联合户部、刑部出具的部门技能定期考核评级。
///
/// # 调用与依赖关系
/// - **被什么引用**：[`SkillAssessmentInput`]、[`SkillAssessmentReport`]、[`DomainError::InconsistentAssessmentGrade`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssessmentGrade {
    /// 优秀：通过率、成本与零越权均达标且可作为示范模板归档。
    Exemplary,
    /// 合格：满足继续挂载与线上运行标准。
    Qualified,
    /// 退化：质量或成本指标下降，需发起培训修订或降级提案。
    Degraded,
    /// 违规回滚：检出越权或安全违规，必须强制发起回滚/吊销提案。
    ViolationRollback,
}

impl AssessmentGrade {
    /// 判断该考核等级是否要求吏部强制发起整改、降级或回滚提案（`Degraded` 或 `ViolationRollback`）。
    pub const fn requires_remediation(self) -> bool {
        matches!(self, Self::Degraded | Self::ViolationRollback)
    }

    /// 返回规范 `snake_case` 标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exemplary => "exemplary",
            Self::Qualified => "qualified",
            Self::Degraded => "degraded",
            Self::ViolationRollback => "violation_rollback",
        }
    }
}

impl fmt::Display for AssessmentGrade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 构造 [`SkillAssessmentReport`] 所需的输入参数结构体。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillAssessmentInput {
    /// 被考核的六部执行部门。
    pub department: DepartmentKind,
    /// 被考核的技能包标识。
    pub skill_id: ResourceId,
    /// 本次考核使用的黄金基准评测集 ID。
    pub eval_suite_id: String,
    /// 基准集通过率（基点制 `0..=10_000`，`10_000` 表示 100.00%）。
    pub pass_rate_bps: u16,
    /// 刑部核验是否全程零越权/零安全违规。
    pub zero_violation_verified: bool,
    /// 本次考核最终评级。
    pub grade: AssessmentGrade,
    /// 考核摘要说明（含户部成本/耗时或刑部违规要点）。
    pub summary: String,
}

/// 吏部定期技能考核报告不可变值对象（对应 `TM-GOV-01`）。
///
/// # 详细描述
/// 在隔离回放沙箱中对六部当前挂载的 `RoleProfile + Skills` 执行黄金基准集评测后生成。
/// 强制维护两条核心领域不变式：
/// 1. 基点制通过率 `pass_rate_bps <= 10_000`（防止超过 100% 的脏数据入库）；
/// 2. **安全一票否决**：只要 `zero_violation_verified == false`，无论通过率多高，`grade` **必须**为
///    [`AssessmentGrade::ViolationRollback`]，否则以 [`DomainError::InconsistentAssessmentGrade`] 拒绝构造与反序列化。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DepartmentKind`]、[`ResourceId`]、[`AssessmentGrade`]、[`normalize_required_text`]、[`DomainError`]。
/// - **被什么引用**：[`crate::events::DomainEventKind::SkillAssessmentRecorded`]、`tests/architecture_alignment.rs`、
///   下游 `kernel-agents` 吏部考评工作流与 `kernel-gateway` `/api/v1/reports/personnel`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SkillAssessmentReportRaw")]
pub struct SkillAssessmentReport {
    department: DepartmentKind,
    skill_id: ResourceId,
    eval_suite_id: String,
    pass_rate_bps: u16,
    zero_violation_verified: bool,
    grade: AssessmentGrade,
    summary: String,
}

/// `SkillAssessmentReport` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillAssessmentReportRaw {
    department: DepartmentKind,
    skill_id: ResourceId,
    eval_suite_id: String,
    pass_rate_bps: u16,
    zero_violation_verified: bool,
    grade: AssessmentGrade,
    summary: String,
}

impl TryFrom<SkillAssessmentReportRaw> for SkillAssessmentReport {
    type Error = DomainError;

    fn try_from(raw: SkillAssessmentReportRaw) -> Result<Self, Self::Error> {
        Self::new(SkillAssessmentInput {
            department: raw.department,
            skill_id: raw.skill_id,
            eval_suite_id: raw.eval_suite_id,
            pass_rate_bps: raw.pass_rate_bps,
            zero_violation_verified: raw.zero_violation_verified,
            grade: raw.grade,
            summary: raw.summary,
        })
    }
}

impl SkillAssessmentReport {
    /// 构造并校验技能考核报告，强制执行通过率上界、安全违规必回滚与必填文本非空白不变式。
    ///
    /// # 参数
    /// - `input`：考核报告输入字段包 [`SkillAssessmentInput`]。
    ///
    /// # 返回值
    /// - `Ok(SkillAssessmentReport)`：合法不可变考核报告。
    /// - `Err(DomainError::InvalidNumericParameter)`：当 `pass_rate_bps > 10_000` 时返回。
    /// - `Err(DomainError::InconsistentAssessmentGrade)`：当 `!zero_violation_verified && grade != ViolationRollback` 时返回。
    /// - `Err(DomainError::BlankField)`：当 `eval_suite_id` 或 `summary` 裁剪后为空时返回。
    pub fn new(input: SkillAssessmentInput) -> Result<Self, DomainError> {
        if input.pass_rate_bps > 10_000 {
            return Err(DomainError::InvalidNumericParameter {
                field: "pass_rate_bps",
                reason: "must be in range 0..=10000",
            });
        }
        if !input.zero_violation_verified && input.grade != AssessmentGrade::ViolationRollback {
            return Err(DomainError::InconsistentAssessmentGrade {
                grade: input.grade,
                reason: "security violation requires ViolationRollback grade",
            });
        }

        Ok(Self {
            department: input.department,
            skill_id: input.skill_id,
            eval_suite_id: normalize_required_text(&input.eval_suite_id, "eval_suite_id")?,
            pass_rate_bps: input.pass_rate_bps,
            zero_violation_verified: input.zero_violation_verified,
            grade: input.grade,
            summary: normalize_required_text(&input.summary, "summary")?,
        })
    }

    /// 返回被考核的部门。
    pub const fn department(&self) -> DepartmentKind {
        self.department
    }

    /// 返回被考核技能包标识。
    pub const fn skill_id(&self) -> &ResourceId {
        &self.skill_id
    }

    /// 返回黄金基准评测集 ID。
    pub fn eval_suite_id(&self) -> &str {
        &self.eval_suite_id
    }

    /// 返回基点制通过率（`0..=10_000`）。
    pub const fn pass_rate_bps(&self) -> u16 {
        self.pass_rate_bps
    }

    /// 返回刑部是否核验通过零越权。
    pub const fn zero_violation_verified(&self) -> bool {
        self.zero_violation_verified
    }

    /// 返回最终考核等级。
    pub const fn grade(&self) -> AssessmentGrade {
        self.grade
    }

    /// 返回考核摘要。
    pub fn summary(&self) -> &str {
        &self.summary
    }
}
