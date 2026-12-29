//! 领域层强类型错误模块。
//!
//! # 模块详细描述
//! 本模块统一建模 `kernel-domain` 中全部 23 类可枚举的领域不变式违规与业务门禁拒绝语义。
//! 设计要点：
//! 1. **值语义可比对**：完整实现 `Clone + PartialEq + Eq`，无需借助脆弱的字符串子串匹配即可在单元测试、
//!    穷举不变量验证和编排层分支判断中进行精确模式匹配；
//! 2. **细粒度审计语义隔离**：严格区分“构造期时间倒置（[`DomainError::InvalidTimestampOrder`]） vs
//!    迁移期时间倒流（[`DomainError::TimestampRegression`]）”、“状态图无边（[`DomainError::InvalidStatusTransition`]） vs
//!    有边但角色越权（[`DomainError::UnauthorizedTransitionActor`]）”以及
//!    “通信白名单越权（[`DomainError::PermissionDenied`]） vs 四阶能力治理越权（[`DomainError::UnauthorizedGovernanceActor`]） vs
//!    工具/技能调用未授权（[`DomainError::CapabilityDenied`]）”，确保刑部审计与早朝官播报零语义混淆；
//! 3. **Serde 反序列化错误穿透**：在所有 `#[serde(try_from = "...Raw")]` 的 `TryFrom::Error` 中充当标准错误载体，
//!    保证非法 JSON 在反序列化入口即以精确的业务错误原因被拦截。
//!
//! # 调用与依赖关系
//! - **引用了什么**：
//!   - 外部库：`chrono::{DateTime, Utc}`（承载冲突时间戳上下文）、`thiserror::Error`（派生 `std::error::Error` 与 `Display`）；
//!   - 本 Crate 内部：[`crate::execution::ExecutionCertainty`]、[`crate::models::{AgentRole, DecreeStatus}`]、
//!     [`crate::permissions::{AssessmentGrade, CapabilityDecision, GovernanceStage, PermissionDecision}`]。
//! - **被什么引用**：
//!   - 本 Crate 内部：[`crate::validation`]、[`crate::models`]、[`crate::permissions`]、
//!     [`crate::state_machine`]、[`crate::events`]、[`crate::execution`] 全部校验函数的 `Result<_, DomainError>` 错误类型；
//!   - 下游 Crate：`kernel-harness`（`PolicyGate` 判定违规是退回 `SlowLLM` 重试、触发硬熔断还是作废旧批红）、
//!     `kernel-runtime`（控制器与检查点反持久化校验）、`kernel-gateway`（将领域错误映射为规范 HTTP 400/403/409 响应）。

use chrono::{DateTime, Utc};
use thiserror::Error;

use crate::execution::ExecutionCertainty;
use crate::models::{AgentRole, DecreeStatus};
use crate::permissions::{
    AssessmentGrade, CapabilityDecision, GovernanceStage, PermissionDecision,
};

/// `kernel-domain` 统一强类型领域错误枚举（共 23 个业务变体）。
///
/// # 详细描述
/// 汇总文本校验、时间戳单调性、9 态奏章状态机、子任务 DAG 拓扑、通信矩阵、
/// Fail-Closed 能力治理、Configurator 调制数值参数、桌面几何与批红结构指纹等全部领域拒绝原因。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DateTime<Utc>`]、[`AgentRole`]、[`DecreeStatus`]、[`PermissionDecision`]、
///   [`CapabilityDecision`]、[`GovernanceStage`]、[`AssessmentGrade`]、[`ExecutionCertainty`]。
/// - **被什么引用**：全 Crate 所有返回 `Result<T, DomainError>` 的智能构造函数、状态迁移函数及 `TryFrom` 反序列化实现，
///   并经 [`crate::DomainError`] 重导出供 Layer 1–4 所有下游模块匹配处理。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    /// 必填文本（或存在时的可选文本）在裁剪首尾空白后为空字符串。
    #[error("{field} cannot be blank")]
    BlankField {
        /// 触发校验失败的字段名称。
        field: &'static str,
    },

    /// 构造期实体时间戳顺序非法：`updated_at` 早于 `created_at`。
    ///
    /// 与 [`DomainError::TimestampRegression`] 区分：前者用于实体初始构造或反序列化校验，
    /// 后者用于状态机迁移时防止 `updated_at` 相对上一次更新回退。
    #[error("updated_at ({updated_at}) cannot be earlier than created_at ({created_at})")]
    InvalidTimestampOrder {
        /// 实体的创建时间。
        created_at: DateTime<Utc>,
        /// 被拒绝的更新时间。
        updated_at: DateTime<Utc>,
    },

    /// 状态迁移尝试将 `updated_at` 向过去回退（早于当前已记录的 `updated_at`）。
    ///
    /// 该约束保证事件溯源与检查点回放时的时间单调递增性（允许相等，严禁倒流）。
    #[error(
        "transition timestamp ({attempted_at}) cannot be earlier than previous updated_at ({previous_updated_at})"
    )]
    TimestampRegression {
        /// 旨意迁移前已记录的最近更新时间。
        previous_updated_at: DateTime<Utc>,
        /// 本次迁移尝试写入的时间戳。
        attempted_at: DateTime<Utc>,
    },

    /// `StateChange` 尝试记录从某个状态迁移到其自身的无意义操作（原地迁移）。
    #[error("state changes must move to a different status (stayed on {status})")]
    NoopStateChange {
        /// 原地停滞的目标状态。
        status: DecreeStatus,
    },

    /// 两个通信端点之间的消息往来被内阁制通信白名单矩阵拒绝。
    #[error("{0}")]
    PermissionDenied(PermissionDecision),

    /// 非皇帝（`AgentRole::Emperor`）角色尝试将旨意取消至 `Cancelled`。
    #[error("only the emperor can cancel a decree")]
    OnlyEmperorCanCancel,

    /// 尝试从终态（`Completed` 或 `Cancelled`）继续向外迁移。
    #[error("cannot transition from terminal status {status}")]
    TransitionFromTerminal {
        /// 当前所处的终态。
        status: DecreeStatus,
    },

    /// 源状态与目标状态之间在结构上不存在合法迁移边。
    ///
    /// 与 [`DomainError::UnauthorizedTransitionActor`] 区分：此处表示迁移边本身不存在，
    /// 任何角色均不可执行该跳转。
    #[error("cannot transition from {from} to {to}")]
    InvalidStatusTransition {
        /// 当前状态。
        from: DecreeStatus,
        /// 试图跳转的目标状态。
        to: DecreeStatus,
    },

    /// `(from, to)` 迁移边在结构上合法，但当前操作者 `actor` 无权触发该迁移。
    #[error("{actor} cannot transition from {from} to {to}")]
    UnauthorizedTransitionActor {
        /// 尝试执行迁移的智能体角色。
        actor: AgentRole,
        /// 当前状态。
        from: DecreeStatus,
        /// 合法但无权触发的目标状态。
        to: DecreeStatus,
    },

    /// 审定结论为 `Approved` 的内阁票拟必须至少包含一条子任务。
    #[error("approved cabinet draft must contain at least one subtask")]
    EmptyDraftSubtasks,

    /// 内阁票拟的子任务列表中存在重复的 `subtask_id`。
    #[error("duplicate subtask_id '{subtask_id}' in cabinet draft")]
    DuplicateSubtaskId {
        /// 重复出现的子任务标识。
        subtask_id: String,
    },

    /// 某条子任务在 `depends_on` 中声明了对其自身的依赖（自环）。
    #[error("subtask '{subtask_id}' cannot depend on itself")]
    SelfDependentSubtask {
        /// 存在自依赖的子任务标识。
        subtask_id: String,
    },

    /// 某条子任务依赖了一个在当前票拟子任务集合中不存在的 `subtask_id`（悬空依赖）。
    #[error("subtask '{subtask_id}' depends on unknown subtask '{missing_dependency}'")]
    UnknownSubtaskDependency {
        /// 声明依赖的下游子任务标识。
        subtask_id: String,
        /// 未在子任务列表中找到的上游依赖标识。
        missing_dependency: String,
    },

    /// 内阁票拟的子任务依赖图存在环路，无法构成有效 DAG。
    #[error("cabinet draft subtasks contain a dependency cycle")]
    CyclicSubtaskDependencies,

    /// 策略治理流程尝试了违反固定先后顺序的阶段跃迁。
    #[error("invalid governance transition from {from} to {to}")]
    InvalidGovernanceTransition {
        /// 当前所处的治理阶段。
        from: GovernanceStage,
        /// 试图跃迁到的非法下一阶段。
        to: GovernanceStage,
    },

    /// 治理阶段顺序合法，但操作者并非该阶段唯一指定的责任角色。
    ///
    /// 该变体独立于通信矩阵的 [`DomainError::PermissionDenied`]，
    /// 避免后续刑部审计将“治理流程越权”误统计为“角色间通信越权”。
    #[error(
        "{actor} is not authorized to advance governance stage to {stage} (expected {expected})"
    )]
    UnauthorizedGovernanceActor {
        /// 实际发起推进的角色。
        actor: AgentRole,
        /// 目标阶段法定唯一责任角色。
        expected: AgentRole,
        /// 尝试推进到达的目标治理阶段。
        stage: GovernanceStage,
    },

    /// 智能体调用工具或技能时未获得所需作用域的 Capability 授权（Fail-Closed）。
    #[error("{0}")]
    CapabilityDenied(CapabilityDecision),

    /// 数值参数不符合领域约束（如权重出现 `NaN`/`Inf`/负数，或基点超过 `10_000`）。
    #[error("invalid numeric parameter '{field}': {reason}")]
    InvalidNumericParameter {
        /// 触发校验失败的参数名称。
        field: &'static str,
        /// 具体的数值约束违规说明。
        reason: &'static str,
    },

    /// Configurator 动态调制规约未允许任何执行通道（空掩码会导致任务无法派发）。
    #[error("modulation spec must allow at least one execution lane")]
    EmptyAllowedLanes,

    /// 屏幕或窗口几何矩形非法（宽高必须严格大于 0）。
    #[error(
        "invalid geometry for '{field}': width ({width}) and height ({height}) must be positive"
    )]
    InvalidGeometry {
        /// 触发校验失败的几何字段名称。
        field: &'static str,
        /// 非法宽度值。
        width: u32,
        /// 非法高度值。
        height: u32,
    },

    /// 皇帝批红恢复时桌面非像素结构指纹发生变更，原批红自动作废并需重新观测审批。
    #[error(
        "imperial approval invalidated because desktop target changed on '{field}' (expected {expected}, got {actual})"
    )]
    ApprovalTargetChanged {
        /// 首个发生漂移的结构指纹字段名称。
        field: &'static str,
        /// 批红挂起时记录的期望值字符串。
        expected: String,
        /// 恢复现场实时采集到的当前值字符串。
        actual: String,
    },

    /// 吏部技能考核报告中的评级与合规核验结论自相矛盾。
    #[error("inconsistent assessment grade '{grade}': {reason}")]
    InconsistentAssessmentGrade {
        /// 被提交的考核等级。
        grade: AssessmentGrade,
        /// 矛盾原因说明。
        reason: &'static str,
    },

    /// 权威门禁拒绝事件不允许携带 `Confirmed`（已确认生效）的结果确定性。
    #[error("authoritative gate rejection cannot have certainty '{certainty}'")]
    InvalidGateRejectionCertainty {
        /// 非法传入的结果确定性枚举值。
        certainty: ExecutionCertainty,
    },
}
