//! 不可变领域审计事件模块（Event Sourcing 载体）。
//!
//! # 模块详细描述
//! 每次旨意创建、状态跃迁、通信/能力权限评估、内阁票拟落盘、权威门禁拦截、三态结果对账、
//! 皇帝批红决策与吏部技能考评，均统一封装为标准化的不可变 [`DomainEvent`] 信封。
//! 核心设计保证：
//! 1. **不可变审计留痕**：[`DomainEvent`]、[`AuthoritativeGateRejection`]、[`ExecutionReconciliation`]
//!    全部隐藏内部字段、仅暴露只读访问器，一旦生成不可原地篡改；
//! 2. **反序列化全变体防注入**：[`DomainEvent`]、[`DomainEventKind`]（通过影子枚举空结构体变体 `{}`）、
//!    [`AuthoritativeBlockReason`] 及所有内嵌载荷均严格执行 `deny_unknown_fields` 与必填文本非空白校验；
//! 3. **拒绝事件确定性不变量**：被门禁拦截的动作绝不可能处于“已确认生效”状态，因此
//!    [`AuthoritativeGateRejection::new`] 从类型构造与反序列化两处同时拒绝 [`ExecutionCertainty::Confirmed`]。
//!
//! # 调用与依赖关系
//! - **引用了什么**：
//!   - 外部库：`chrono::{DateTime, Utc}`、`serde::{Deserialize, Serialize}`、`uuid::Uuid`；
//!   - 本 Crate 内部：[`crate::error::DomainError`]、[`crate::execution::{ExecutionCertainty, ExecutionLane}`]、
//!     [`crate::models::{AgentRole, DecreeId, ImperialApprovalCommand, StateChange, utc_now}`]、
//!     [`crate::permissions::{CapabilityDecision, PermissionDecision, SkillAssessmentReport}`]、
//!     [`crate::validation::normalize_required_text`]。
//! - **被什么引用**：
//!   - 本 Crate 内部：[`crate::state_machine::transition_decree_at`]（原子构造 `DecreeStatusChanged` 事件）；
//!   - 集成测试：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`、`tests/architecture_alignment.rs`；
//!   - 下游 Crate：`kernel-harness`（刑部审计 Hook、户部计量 Hook、早朝官播报 Hook）、
//!     `kernel-runtime`（SQLite `domain_events` 追加写持久化）、`kernel-gateway`（SSE / WebSocket 实时事件流推送）。

use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;
use crate::execution::{ExecutionCertainty, ExecutionLane};
use crate::models::{AgentRole, DecreeId, ImperialApprovalCommand, StateChange, utc_now};
use crate::permissions::{CapabilityDecision, PermissionDecision, SkillAssessmentReport};
use crate::validation::normalize_required_text;

/// 不可变领域审计事件的强类型唯一标识符（默认生成 32 位小写无横线十六进制 UUID v4）。
///
/// # 详细描述
/// 内部持有已去除首尾空白且严格非空的 `String`，通过 `#[serde(try_from = "String")]`
/// 确保从持久化层或外部 JSON 反序列化时同样拒绝空串或纯空白事件 ID。
///
/// # 调用与依赖关系
/// - **引用了什么**：`uuid::Uuid`、[`normalize_required_text`]、[`DomainError`]。
/// - **被什么引用**：[`DomainEvent`]（主键字段 `event_id`）及下游 SQLite `domain_events` 表索引与 SSE 事件 `id`。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct EventId(String);

impl EventId {
    /// 生成新的 32 位小写无横线 UUID v4 事件 ID。
    ///
    /// # 参数
    /// - 无。
    ///
    /// # 返回值
    /// - [`EventId`]：长度为 32 字节的小写十六进制唯一事件标识（永不失败）。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：`Uuid::new_v4`、`Uuid::simple`。
    /// - **被什么引用**：[`EventId::default`]、[`DomainEvent::new`]。
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().simple().to_string())
    }

    /// 封装既有字符串并校验非空，构造规范化的 [`EventId`]。
    ///
    /// # 参数
    /// - `raw`：任意实现 `AsRef<str>` 的原始事件标识字符串。
    ///
    /// # 返回值
    /// - `Ok(EventId)`：去除首尾空白后的合法事件 ID。
    /// - `Err(DomainError::BlankField { field: "event_id" })`：当裁剪后为空字符串时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]。
    /// - **被什么引用**：`TryFrom<String> for EventId`（Serde 反序列化入口）及存储层反持久化代码。
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "event_id")?;
        Ok(Self(normalized))
    }

    /// 返回规范化后的事件 ID 字符串切片。
    ///
    /// # 参数
    /// - `&self`：当前事件 ID 的只读引用。
    ///
    /// # 返回值
    /// - `&str`：内部已归一化的非空字符串切片。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for EventId {
    fn default() -> Self {
        Self::new_v4()
    }
}

impl TryFrom<String> for EventId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 权威执行控制器或编排层 `PolicyGate` 拦截动作提案的结构化原因分类。
///
/// # 详细描述
/// 对齐 NOCA 桌面五大安全硬契约与 `ModulationSpec` 通道裁剪规则，将运行时拦截精确归类为 6 种可审计原因。
/// JSON 采用内部标签 `{"reason_kind": "<snake_case>", ...}` 编码，并通过影子枚举 `AuthoritativeBlockReasonRaw`
/// 拦截未知字段与纯空白诊断字段。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ExecutionLane`]、[`normalize_required_text`]、[`DomainError`]。
/// - **被什么引用**：[`AuthoritativeGateRejection`]（作为 `reason` 字段）及下游 `kernel-harness::PolicyGate`、
///   `kernel-runtime` 控制器与刑部安全审计报表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "reason_kind",
    rename_all = "snake_case",
    try_from = "AuthoritativeBlockReasonRaw"
)]
pub enum AuthoritativeBlockReason {
    /// 引用的观测 `state_id` 已超过 TTL 过期、已被淘汰或所属服务实例/窗口已换代。
    StaleObservationState {
        /// 被拒绝的陈旧或未知观测 `state_id`。
        state_id: String,
        /// 具体失效诊断说明（如 `"TTL expired"`、`"root_generation mismatch"`）。
        detail: String,
    },
    /// 动作派发前 `Live Preflight` 活预检未通过（窗口移动缩放、目标点被新弹窗遮挡或键盘失焦）。
    LivePreflightFailed {
        /// 活预检关联的基准观测 `state_id`。
        state_id: String,
        /// 具体预检拒绝原因（如 `"visual_target_occluded"`）。
        detail: String,
    },
    /// 动作请求的目标执行通道不在当前子任务 `ModulationSpec.allowed_lanes` 允许掩码内。
    LaneNotPermitted {
        /// 被 `PolicyGate` 按通道掩码当场拦截的执行通道。
        attempted_lane: ExecutionLane,
    },
    /// 同一动作批次内违规混装了视觉像素坐标目标与无障碍语义 `@eN` 目标。
    MixedObservationLanes,
    /// 皇帝批红恢复时检测到桌面非像素结构指纹发生漂移，旧批红当场作废。
    ApprovalTargetChanged {
        /// 首个发生变化的指纹字段名称。
        field: String,
        /// 期望值与实测值的差异摘要。
        detail: String,
    },
    /// 前置操作处于 `unknown_no_replay` 结果不确定态，系统阻断自动重放以防重复副作用。
    UncertainExecutionBlockedReplay {
        /// 处于未知状态的在途操作或幂等请求引用标识。
        operation_ref: String,
    },
}

/// `AuthoritativeBlockReason` 的反序列化影子枚举，拒绝未知字段并校验必填文本。
#[derive(Debug, Deserialize)]
#[serde(tag = "reason_kind", rename_all = "snake_case", deny_unknown_fields)]
enum AuthoritativeBlockReasonRaw {
    StaleObservationState {
        state_id: String,
        detail: String,
    },
    LivePreflightFailed {
        state_id: String,
        detail: String,
    },
    LaneNotPermitted {
        attempted_lane: ExecutionLane,
    },
    /// 使用空结构体变体确保 Serde 内部标签模式下严格执行 `deny_unknown_fields`。
    MixedObservationLanes {},
    ApprovalTargetChanged {
        field: String,
        detail: String,
    },
    UncertainExecutionBlockedReplay {
        operation_ref: String,
    },
}

impl TryFrom<AuthoritativeBlockReasonRaw> for AuthoritativeBlockReason {
    type Error = DomainError;

    fn try_from(raw: AuthoritativeBlockReasonRaw) -> Result<Self, Self::Error> {
        let candidate = match raw {
            AuthoritativeBlockReasonRaw::StaleObservationState { state_id, detail } => {
                Self::StaleObservationState { state_id, detail }
            }
            AuthoritativeBlockReasonRaw::LivePreflightFailed { state_id, detail } => {
                Self::LivePreflightFailed { state_id, detail }
            }
            AuthoritativeBlockReasonRaw::LaneNotPermitted { attempted_lane } => {
                Self::LaneNotPermitted { attempted_lane }
            }
            AuthoritativeBlockReasonRaw::MixedObservationLanes {} => Self::MixedObservationLanes,
            AuthoritativeBlockReasonRaw::ApprovalTargetChanged { field, detail } => {
                Self::ApprovalTargetChanged { field, detail }
            }
            AuthoritativeBlockReasonRaw::UncertainExecutionBlockedReplay { operation_ref } => {
                Self::UncertainExecutionBlockedReplay { operation_ref }
            }
        };
        candidate.validate()
    }
}

impl AuthoritativeBlockReason {
    /// 裁剪并校验枚举变体内的全部必填字符串字段，防止空白诊断记录入库。
    ///
    /// # 参数
    /// - `self`：待归一化校验的 [`AuthoritativeBlockReason`] 实例（按值转换）。
    ///
    /// # 返回值
    /// - `Ok(AuthoritativeBlockReason)`：所有内部字符串字段均已裁剪首尾空白且严格非空的实例。
    /// - `Err(DomainError::BlankField)`：任一文本字段（`state_id`、`detail`、`field`、`operation_ref`）为空白时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]。
    /// - **被什么引用**：`TryFrom<AuthoritativeBlockReasonRaw>`、[`AuthoritativeGateRejection::new`]。
    pub fn validate(self) -> Result<Self, DomainError> {
        Ok(match self {
            Self::StaleObservationState { state_id, detail } => Self::StaleObservationState {
                state_id: normalize_required_text(&state_id, "state_id")?,
                detail: normalize_required_text(&detail, "detail")?,
            },
            Self::LivePreflightFailed { state_id, detail } => Self::LivePreflightFailed {
                state_id: normalize_required_text(&state_id, "state_id")?,
                detail: normalize_required_text(&detail, "detail")?,
            },
            Self::LaneNotPermitted { attempted_lane } => Self::LaneNotPermitted { attempted_lane },
            Self::MixedObservationLanes => Self::MixedObservationLanes,
            Self::ApprovalTargetChanged { field, detail } => Self::ApprovalTargetChanged {
                field: normalize_required_text(&field, "field")?,
                detail: normalize_required_text(&detail, "detail")?,
            },
            Self::UncertainExecutionBlockedReplay { operation_ref } => {
                Self::UncertainExecutionBlockedReplay {
                    operation_ref: normalize_required_text(&operation_ref, "operation_ref")?,
                }
            }
        })
    }
}

/// 权威门禁或控制器拦截动作提案的不可变事件载荷（严禁携带 [`ExecutionCertainty::Confirmed`]）。
///
/// # 详细描述
/// 对应系统收口 SLO“越权、过期 `state_id`、遮挡、`target_changed`、`unknown` 防重放拦截 100% 留存不可变 `DomainEvent`”。
/// 只能记录 `RejectedZeroSideEffect`（派发前零副作用拦截）或 `UnknownNoReplay`（因未知状态阻断重放），
/// 若传入 `Confirmed` 则因逻辑自相矛盾在构造期直接报错。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ExecutionLane`]、[`ExecutionCertainty`]、[`AuthoritativeBlockReason`]、[`DomainError`]。
/// - **被什么引用**：[`DomainEventKind::AuthoritativeGateRejected`]、集成测试 `tests/architecture_alignment.rs`、
///   下游 `kernel-harness::PolicyGate` 与 `kernel-runtime` 三通道控制器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "AuthoritativeGateRejectionRaw")]
pub struct AuthoritativeGateRejection {
    lane: ExecutionLane,
    certainty: ExecutionCertainty,
    reason: AuthoritativeBlockReason,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthoritativeGateRejectionRaw {
    lane: ExecutionLane,
    certainty: ExecutionCertainty,
    reason: AuthoritativeBlockReason,
}

impl TryFrom<AuthoritativeGateRejectionRaw> for AuthoritativeGateRejection {
    type Error = DomainError;

    fn try_from(raw: AuthoritativeGateRejectionRaw) -> Result<Self, Self::Error> {
        Self::new(raw.lane, raw.certainty, raw.reason)
    }
}

impl AuthoritativeGateRejection {
    /// 构造并校验权威门禁拦截记录。
    ///
    /// # 参数
    /// - `lane`：发生拦截的执行通道 [`ExecutionLane`]。
    /// - `certainty`：拦截时刻的副作用确定性 [`ExecutionCertainty`]（必须非 `Confirmed`）。
    /// - `reason`：具体拦截原因 [`AuthoritativeBlockReason`]。
    ///
    /// # 返回值
    /// - `Ok(AuthoritativeGateRejection)`：通过不变式校验与内部文本归一化的拦截记录。
    /// - `Err(DomainError::InvalidGateRejectionCertainty)`：当 `certainty == ExecutionCertainty::Confirmed` 时返回。
    /// - `Err(DomainError::BlankField)`：当 `reason` 内部诊断文本为空白时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`AuthoritativeBlockReason::validate`]、[`DomainError::InvalidGateRejectionCertainty`]。
    /// - **被什么引用**：`TryFrom<AuthoritativeGateRejectionRaw>`、`tests/architecture_alignment.rs`、下游 `PolicyGate`。
    pub fn new(
        lane: ExecutionLane,
        certainty: ExecutionCertainty,
        reason: AuthoritativeBlockReason,
    ) -> Result<Self, DomainError> {
        if certainty == ExecutionCertainty::Confirmed {
            return Err(DomainError::InvalidGateRejectionCertainty { certainty });
        }
        Ok(Self {
            lane,
            certainty,
            reason: reason.validate()?,
        })
    }

    /// 返回被拦截动作请求的目标执行通道。
    ///
    /// # 返回值
    /// - [`ExecutionLane`]：`TerminalUse`、`BrowserUse` 或 `ComputerUse`。
    pub const fn lane(&self) -> ExecutionLane {
        self.lane
    }

    /// 返回拦截时的结果确定性状态（`RejectedZeroSideEffect` 或 `UnknownNoReplay`）。
    ///
    /// # 返回值
    /// - [`ExecutionCertainty`]：副作用确定性分类。
    pub const fn certainty(&self) -> ExecutionCertainty {
        self.certainty
    }

    /// 返回结构化的具体拦截原因只读引用。
    ///
    /// # 返回值
    /// - `&AuthoritativeBlockReason`：拦截分类及上下文诊断信息。
    pub const fn reason(&self) -> &AuthoritativeBlockReason {
        &self.reason
    }
}

/// 执行事务三态结果对账事件载荷。
///
/// # 详细描述
/// 在动作经三通道权威控制器提交（或遇到超时/断连）并完成对账后产出，明确记录该步所属通道、
/// 三态确定性（`Confirmed` / `RejectedZeroSideEffect` / `UnknownNoReplay`）及紧凑文本摘要，
/// 供 `kernel-harness` 决定是推进 L1/L2 记忆、重试还是冻结队列唤醒 `System 2 LLM` 重新观测对账。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ExecutionLane`]、[`ExecutionCertainty`]、[`normalize_required_text`]、[`DomainError`]。
/// - **被什么引用**：[`DomainEventKind::ExecutionReconciled`]、`tests/architecture_alignment.rs`、
///   下游 `kernel-harness::RoleExecutionHarness` 与 `kernel-runtime` 控制器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ExecutionReconciliationRaw")]
pub struct ExecutionReconciliation {
    lane: ExecutionLane,
    certainty: ExecutionCertainty,
    summary: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecutionReconciliationRaw {
    lane: ExecutionLane,
    certainty: ExecutionCertainty,
    summary: String,
}

impl TryFrom<ExecutionReconciliationRaw> for ExecutionReconciliation {
    type Error = DomainError;

    fn try_from(raw: ExecutionReconciliationRaw) -> Result<Self, Self::Error> {
        Self::new(raw.lane, raw.certainty, raw.summary)
    }
}

impl ExecutionReconciliation {
    /// 构造并校验执行结果对账记录。
    ///
    /// # 参数
    /// - `lane`：本次执行所属通道 [`ExecutionLane`]。
    /// - `certainty`：三态执行结果确定性 [`ExecutionCertainty`]。
    /// - `summary`：简明对账事实摘要（自动裁剪首尾空白并拒绝纯空白串）。
    ///
    /// # 返回值
    /// - `Ok(ExecutionReconciliation)`：合法对账记录。
    /// - `Err(DomainError::BlankField { field: "summary" })`：当 `summary` 为空或纯空白时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]。
    /// - **被什么引用**：`TryFrom<ExecutionReconciliationRaw>`、`tests/architecture_alignment.rs`、下游控制器对账流程。
    pub fn new(
        lane: ExecutionLane,
        certainty: ExecutionCertainty,
        summary: impl AsRef<str>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            lane,
            certainty,
            summary: normalize_required_text(summary.as_ref(), "summary")?,
        })
    }

    /// 返回本次执行所属的通道。
    ///
    /// # 返回值
    /// - [`ExecutionLane`]：执行通道枚举值。
    pub const fn lane(&self) -> ExecutionLane {
        self.lane
    }

    /// 返回本次执行的三态结果确定性。
    ///
    /// # 返回值
    /// - [`ExecutionCertainty`]：`Confirmed`、`RejectedZeroSideEffect` 或 `UnknownNoReplay`。
    pub const fn certainty(&self) -> ExecutionCertainty {
        self.certainty
    }

    /// 返回已裁剪归一化的对账摘要字符串切片。
    ///
    /// # 返回值
    /// - `&str`：非空对账摘要。
    pub fn summary(&self) -> &str {
        &self.summary
    }
}

/// 领域审计事件载荷枚举（采用内部 `"type"` 标签的 `snake_case` JSON 编码）。
///
/// # 详细描述
/// 涵盖旨意全生命周期、双层权限校验、内阁票拟、权威控制器门禁/对账、皇帝批红与吏部技能考评共 9 类领域事件。
/// 反序列化通过影子枚举 `DomainEventKindRaw` 路由（无载荷变体使用 `{}` 空结构体），确保全部 9 个变体均严格拒绝未知字段。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`StateChange`]、[`PermissionDecision`]、[`CapabilityDecision`]、
///   [`AuthoritativeGateRejection`]、[`ExecutionReconciliation`]、[`ImperialApprovalCommand`]、[`SkillAssessmentReport`]。
/// - **被什么引用**：[`DomainEvent`]（`kind` 字段）、[`crate::state_machine::transition_decree_at`]、
///   下游 `kernel-harness` 三大切面 Hook 与早朝官确定性事件聚合器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", from = "DomainEventKindRaw")]
pub enum DomainEventKind {
    /// 旨意实体首次由太子清洗创建并进入朝廷流转队列。
    DecreeCreated,
    /// 旨意状态发生一次合法跃迁，附带完整的 [`StateChange`] 审计记录。
    DecreeStatusChanged(StateChange),
    /// 发生了一次通信矩阵权限评估（记录允许或越权拦截结论）。
    CommunicationEvaluated(PermissionDecision),
    /// 发生了一次工具/技能 Capability 权限评估。
    CapabilityEvaluated(CapabilityDecision),
    /// 内阁提交或更新了一份结构化票拟方案。
    CabinetDraftRecorded,
    /// 权威执行控制器或编排门禁拒绝了一次动作提案（对应 SLO 100% 审计留痕）。
    AuthoritativeGateRejected(AuthoritativeGateRejection),
    /// 执行事务完成三态结果对账（确认、零副作用拒绝或未知禁重放）。
    ExecutionReconciled(ExecutionReconciliation),
    /// 记录了一次皇帝批红审批命令。
    ImperialApprovalRecorded(ImperialApprovalCommand),
    /// 记录了一份吏部技能定期考核报告。
    SkillAssessmentRecorded(SkillAssessmentReport),
}

/// `DomainEventKind` 的反序列化影子枚举，为无载荷变体显式使用 `{}` 以强制执行 `deny_unknown_fields`。
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum DomainEventKindRaw {
    DecreeCreated {},
    DecreeStatusChanged(StateChange),
    CommunicationEvaluated(PermissionDecision),
    CapabilityEvaluated(CapabilityDecision),
    CabinetDraftRecorded {},
    AuthoritativeGateRejected(AuthoritativeGateRejection),
    ExecutionReconciled(ExecutionReconciliation),
    ImperialApprovalRecorded(ImperialApprovalCommand),
    SkillAssessmentRecorded(SkillAssessmentReport),
}

impl From<DomainEventKindRaw> for DomainEventKind {
    fn from(raw: DomainEventKindRaw) -> Self {
        match raw {
            DomainEventKindRaw::DecreeCreated {} => Self::DecreeCreated,
            DomainEventKindRaw::DecreeStatusChanged(sc) => Self::DecreeStatusChanged(sc),
            DomainEventKindRaw::CommunicationEvaluated(pd) => Self::CommunicationEvaluated(pd),
            DomainEventKindRaw::CapabilityEvaluated(cd) => Self::CapabilityEvaluated(cd),
            DomainEventKindRaw::CabinetDraftRecorded {} => Self::CabinetDraftRecorded,
            DomainEventKindRaw::AuthoritativeGateRejected(rej) => {
                Self::AuthoritativeGateRejected(rej)
            }
            DomainEventKindRaw::ExecutionReconciled(rec) => Self::ExecutionReconciled(rec),
            DomainEventKindRaw::ImperialApprovalRecorded(cmd) => {
                Self::ImperialApprovalRecorded(cmd)
            }
            DomainEventKindRaw::SkillAssessmentRecorded(rep) => Self::SkillAssessmentRecorded(rep),
        }
    }
}

/// 领域状态迁移与策略评估产出的不可变审计事件信封。
///
/// # 详细描述
/// 作为 Event Sourcing 与 SSE 实时推送的统一顶层信封，包含唯一 `event_id`、关联 `decree_id`、
/// 责任主体 `actor`、UTC 发生时间 `occurred_at` 与具体事件载荷 `kind`。
/// 外部字段全部私有且启用 `#[serde(deny_unknown_fields)]`，防止外部注入未定义字段。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`EventId`]、[`DecreeId`]、[`AgentRole`]、`DateTime<Utc>`、[`DomainEventKind`]、[`utc_now`]。
/// - **被什么引用**：[`crate::state_machine::transition_decree_at`]、集成测试、
///   以及下游 `kernel-harness`、`kernel-runtime`（事件落库）、`kernel-agents::HeraldAgent`（早朝官 0-LLM 奏报）与 `kernel-gateway`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainEvent {
    event_id: EventId,
    decree_id: DecreeId,
    actor: AgentRole,
    occurred_at: DateTime<Utc>,
    kind: DomainEventKind,
}

impl DomainEvent {
    /// 使用显式指定的 UTC 时间戳构造不可变领域事件（确定性入口，适用于测试固定时钟与事件回放）。
    ///
    /// > **调用约定**：当 `kind` 为内嵌 `decree_id` 或 `actor` 的变体（如 `DecreeStatusChanged`、`ImperialApprovalRecorded`）时，
    /// > 调用方应保持外层信封的 `decree_id` / `actor` 与内嵌载荷一致（如 [`crate::state_machine::transition_decree_at`] 所示）。
    ///
    /// # 参数
    /// - `decree_id`：事件归属的旨意唯一标识 [`DecreeId`]。
    /// - `actor`：触发该事件的智能体责任角色 [`AgentRole`]。
    /// - `occurred_at`：事件发生的 UTC 时间戳 `DateTime<Utc>`。
    /// - `kind`：具体领域事件载荷 [`DomainEventKind`]。
    ///
    /// # 返回值
    /// - [`DomainEvent`]：自动分配全新 UUID v4 [`EventId`] 的不可变审计事件实例。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`EventId::new_v4`]。
    /// - **被什么引用**：[`DomainEvent::now`]、[`crate::state_machine::transition_decree_at`]、`tests/architecture_alignment.rs`。
    pub fn new(
        decree_id: DecreeId,
        actor: AgentRole,
        occurred_at: DateTime<Utc>,
        kind: DomainEventKind,
    ) -> Self {
        Self {
            event_id: EventId::new_v4(),
            decree_id,
            actor,
            occurred_at,
            kind,
        }
    }

    /// 使用当前系统 UTC 时间戳构造不可变领域事件。
    ///
    /// # 参数
    /// - `decree_id`：事件归属的旨意唯一标识 [`DecreeId`]。
    /// - `actor`：触发该事件的智能体责任角色 [`AgentRole`]。
    /// - `kind`：具体领域事件载荷 [`DomainEventKind`]。
    ///
    /// # 返回值
    /// - [`DomainEvent`]：`occurred_at` 设为当前系统 UTC 时刻的不可变审计事件实例。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`DomainEvent::new`]、[`utc_now`]。
    /// - **被什么引用**：下游 `kernel-harness` 实时审计切面 Hook。
    pub fn now(decree_id: DecreeId, actor: AgentRole, kind: DomainEventKind) -> Self {
        Self::new(decree_id, actor, utc_now(), kind)
    }

    /// 返回事件唯一标识符只读引用。
    pub const fn event_id(&self) -> &EventId {
        &self.event_id
    }

    /// 返回事件关联的旨意 ID 只读引用。
    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    /// 返回触发该事件的责任角色。
    pub const fn actor(&self) -> AgentRole {
        self.actor
    }

    /// 返回事件发生的 UTC 时间戳。
    pub const fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    /// 返回具体事件类型与载荷只读引用。
    pub const fn kind(&self) -> &DomainEventKind {
        &self.kind
    }
}
