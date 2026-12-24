//! 通信白名单矩阵与工具/技能能力（Capability）授权模块。
//!
//! 本模块承载 `kernel-domain` 的双层确定性安全门禁：
//! 1. **通信白名单矩阵（Communication Matrix）**：1:1 复刻内阁制上下行通信拓扑，
//!    严格禁止自发自收、禁止六部之间横向直连，并限制 `TaskQueue` 只收不发；
//! 2. **能力授权与策略治理（Capability Policy & Governance）**：采用默认拒绝（Fail-Closed）
//!    的最小权限模型，按角色、受控资源（[`ResourceKind`]）与作用域（[`CapabilityScope`]）校验
//!    工具/技能调用，同时固化“吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地”的四阶段治理流转。

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::models::{AgentRole, CommunicationEndpoint, DepartmentKind, SystemEndpoint};
use crate::validation::normalize_required_text;

/// 一次通信权限校验的判定结果对象。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// 返回指定发送端点 `sender` 在白名单矩阵中允许直连的所有接收端点集合。
///
/// 通信拓扑规则：
/// - `Emperor` -> `CrownPrince` | `Consort` | `Cabinet`
/// - `CrownPrince` -> `Emperor` | `TaskQueue`
/// - `Consort` -> `Emperor`
/// - `Cabinet` -> `Emperor` | 所有六部 | `Herald`
/// - `Department(_)` -> `Cabinet` | `Herald`（禁止跨部横向直连，也禁止越过内阁直报皇帝）
/// - `Herald` -> `Emperor`
/// - `TaskQueue` -> 空集（只收不发）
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
/// 先显式拦截自发自收，再比对 [`allowed_recipients`] 白名单集合，
/// 返回包含判定布尔值与可审计原因的 [`PermissionDecision`]。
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
pub fn can_send(sender: CommunicationEndpoint, recipient: CommunicationEndpoint) -> bool {
    evaluate_communication(sender, recipient).allowed
}

/// 强制校验通信权限；若未被矩阵允许则返回 [`DomainError::PermissionDenied`]。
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

/// 经过空白裁剪与非空校验的工具或技能资源标识符。
///
/// 内部字段保持私有并通过 `#[serde(try_from = "String")]` 反序列化，
/// 防止外部绕过构造器注入前后空格或纯空白 ID 导致授权比对静默失效。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct ResourceId(String);

impl ResourceId {
    /// 裁剪首尾空白并校验非空，构造规范化的 [`ResourceId`]。
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "resource_id")?;
        Ok(Self(normalized))
    }

    /// 返回规范化后的资源标识切片。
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

/// 受 [`CapabilityPolicy`] 保护的受控资源枚举（工具或技能包）。
///
/// 通过 `#[serde(try_from = "ResourceKindRaw")]` 将反序列化统一收敛到 [`Self::tool`] / [`Self::skill`]，
/// 确保从策略文件或外部 JSON 载入时同样触发归一化与未知字段拒绝。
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
    /// 构造经过校验与归一化的工具资源标识（空白报错字段名为 `"tool_id"`）。
    pub fn tool(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Tool(ResourceId::new(normalize_required_text(
            id.as_ref(),
            "tool_id",
        )?)?))
    }

    /// 构造经过校验与归一化的技能资源标识（空白报错字段名为 `"skill_id"`）。
    pub fn skill(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::Skill(ResourceId::new(normalize_required_text(
            id.as_ref(),
            "skill_id",
        )?)?))
    }

    /// 构造经过校验与归一化的细粒度系统能力标识（空白报错字段名为 `"capability_id"`）。
    pub fn system_capability(id: impl AsRef<str>) -> Result<Self, DomainError> {
        Ok(Self::SystemCapability(ResourceId::new(
            normalize_required_text(id.as_ref(), "capability_id")?,
        )?))
    }

    /// 返回归一化后的底层资源 ID 字符串切片。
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

/// 工具或技能调用的访问权限作用域等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityScope {
    /// 只读访问（检索、读取文件、查看状态）。
    ReadOnly,
    /// 工作区写入（在沙箱目录内修改或创建文件）。
    WorkspaceWrite,
    /// 命令或脚本执行（运行测试、构建命令或技能脚本）。
    Execute,
    /// 管理级全权限（覆盖全部作用域）。
    Admin,
}

impl CapabilityScope {
    /// 判断当前已授予的作用域 `self` 是否覆盖所需作用域 `required`。
    ///
    /// 遵循最小权限原则：除 `Admin` 覆盖全部作用域外，其余作用域之间互不包含、严格精确匹配
    /// （例如拥有 `Execute` 并不隐含允许 `WorkspaceWrite` 或 `ReadOnly`）。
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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityGrant {
    /// 被授权的智能体角色。
    pub role: AgentRole,
    /// 被授权访问的工具或技能资源。
    pub resource: ResourceKind,
    /// 授予的操作作用域等级。
    pub scope: CapabilityScope,
}

/// [`CapabilityPolicy::evaluate`] 产出的能力鉴权审计结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityDecision {
    /// 发起请求的角色。
    pub role: AgentRole,
    /// 请求访问的资源。
    pub resource: ResourceKind,
    /// 请求所需的最低权限作用域。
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
/// 只有在策略表中存在匹配 `(role, resource)` 且作用域 `covers(required_scope)` 为真的
/// 显式授权记录时才允许放行；空策略表默认拒绝所有角色的任何工具/技能调用。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityPolicy {
    grants: BTreeSet<CapabilityGrant>,
}

impl CapabilityPolicy {
    /// 创建一个空的 Fail-Closed 能力策略表（默认拒绝一切访问）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 链式构建方法：向策略表中添加一条 [`CapabilityGrant`]。
    pub fn with_grant(mut self, grant: CapabilityGrant) -> Self {
        self.grants.insert(grant);
        self
    }

    /// 原地插入一条 [`CapabilityGrant`]，若该授权尚不存在则返回 `true`。
    pub fn grant(&mut self, grant: CapabilityGrant) -> bool {
        self.grants.insert(grant)
    }

    /// 返回当前策略表中全部已注册授权的有序集合视图。
    pub fn grants(&self) -> &BTreeSet<CapabilityGrant> {
        &self.grants
    }

    /// 评估 `role` 是否有权以 `required_scope` 访问 `resource`。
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

    /// 强制执行 Capability 鉴权；未通过时返回 [`DomainError::CapabilityDenied`]。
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

/// 权限策略变更的四阶段治理流程枚举（`吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceStage {
    /// 第一阶段：由吏部发起工具/技能或角色权限变更提案。
    ProposedByPersonnel,
    /// 第二阶段：由刑部进行安全合规审计。
    AuditedByJustice,
    /// 第三阶段：由内阁首辅审定批准。
    ApprovedByCabinet,
    /// 第四阶段：由工部将批准后的策略配置部署落地。
    DeployedByWorks,
}

impl GovernanceStage {
    /// 返回推进到当前治理阶段唯一法定的责任角色。
    pub const fn required_actor(self) -> AgentRole {
        match self {
            Self::ProposedByPersonnel => AgentRole::Department(DepartmentKind::Personnel),
            Self::AuditedByJustice => AgentRole::Department(DepartmentKind::Justice),
            Self::ApprovedByCabinet => AgentRole::Cabinet,
            Self::DeployedByWorks => AgentRole::Department(DepartmentKind::Works),
        }
    }

    /// 校验从 `self` 到 `next` 的阶段跃迁是否严格遵循四阶段线性顺序（禁止跳步与回退）。
    pub const fn can_advance_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::ProposedByPersonnel, Self::AuditedByJustice)
                | (Self::AuditedByJustice, Self::ApprovedByCabinet)
                | (Self::ApprovedByCabinet, Self::DeployedByWorks)
        )
    }

    /// 推进策略治理阶段：同时校验阶段先后顺序与目标阶段的法定责任角色。
    ///
    /// - 若阶段顺序不合法，返回 [`DomainError::InvalidGovernanceTransition`]；
    /// - 若操作者非目标阶段唯一指定角色，返回专用 [`DomainError::UnauthorizedGovernanceActor`]
    ///   （与通信矩阵越权严格分离）。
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceProposalKind {
    /// 首次接入新工具/技能或授权记录。
    Install,
    /// 升级既有工具/技能版本或扩大作用域。
    Upgrade,
    /// 考核退化或风险收敛后降级至更保守版本/作用域。
    Downgrade,
    /// 回滚至上一已验证的黄金版本。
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
    /// 判断该考核等级是否要求吏部强制发起整改/降级/回滚提案。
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
    /// 基准集通过率（基点制 `0..=10_000`，`10_000` 表示 100%）。
    pub pass_rate_bps: u16,
    /// 刑部核验是否全程零越权/零违规。
    pub zero_violation_verified: bool,
    /// 本次考核最终评级。
    pub grade: AssessmentGrade,
    /// 考核摘要说明（含户部成本/耗时或刑部违规要点）。
    pub summary: String,
}

/// 吏部定期技能考核报告不可变值对象。
///
/// 核心领域不变式：
/// - `pass_rate_bps <= 10_000`；
/// - 当 `zero_violation_verified == false` 时，`grade` **必须**为 [`AssessmentGrade::ViolationRollback`]。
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
    /// 构造并校验技能考核报告，强制执行通过率上界与“违规必回滚”不变式。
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
