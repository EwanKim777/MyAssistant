//! 不可变领域审计事件模块（Event Sourcing 载体）。
//!
//! 每次旨意创建、状态迁移、通信/能力权限评估与内阁票拟落盘都会生成标准化的不可变
//! [`DomainEvent`] 信封，为后续 Phase 2 的检查点回放、刑部审计 Hook 与早朝官确定性播报
//! 提供无歧义的数据基座。

use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;
use crate::execution::{ExecutionCertainty, ExecutionLane};
use crate::models::{AgentRole, DecreeId, ImperialApprovalCommand, StateChange, utc_now};
use crate::permissions::{CapabilityDecision, PermissionDecision, SkillAssessmentReport};
use crate::validation::normalize_required_text;

/// 不可变领域审计事件的唯一标识符（默认生成 32 位小写无横线 UUID v4）。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct EventId(String);

impl EventId {
    /// 生成新的 32 位小写无横线 UUID v4 事件 ID。
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().simple().to_string())
    }

    /// 封装并校验非空事件 ID（裁剪首尾空白并拒绝纯空白字符串）。
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "event_id")?;
        Ok(Self(normalized))
    }

    /// 返回规范化后的事件 ID 字符串切片。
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

/// 权威执行控制器或编排门禁拦截动作提案的具体原因分类。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "reason_kind",
    rename_all = "snake_case",
    try_from = "AuthoritativeBlockReasonRaw"
)]
pub enum AuthoritativeBlockReason {
    /// 引用的观测 `state_id` 已过期、已淘汰或服务实例换代。
    StaleObservationState { state_id: String, detail: String },
    /// 派发前 `Live Preflight` 活预检未通过（几何变化、遮挡或焦点丢失）。
    LivePreflightFailed { state_id: String, detail: String },
    /// 动作请求的执行通道不在 `ModulationSpec.allowed_lanes` 允许掩码内。
    LaneNotPermitted { attempted_lane: ExecutionLane },
    /// 同一动作批次混用了视觉像素目标与语义 `@eN` 目标。
    MixedObservationLanes,
    /// 皇帝批红恢复时检测到桌面非像素结构指纹发生变更。
    ApprovalTargetChanged { field: String, detail: String },
    /// 存在结果未知（`unknown_no_replay`）操作，系统阻断自动重放。
    UncertainExecutionBlockedReplay { operation_ref: String },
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
    /// 裁剪并校验变体内的全部必填字符串字段，防止空白诊断记录入库。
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

/// 权威门禁拦截事件载荷（禁止携带 `ExecutionCertainty::Confirmed`）。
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
    /// 构造权威门禁拦截记录：拒绝 `Confirmed` 确定性并校验拦截原因文本非空。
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

    pub const fn lane(&self) -> ExecutionLane {
        self.lane
    }

    pub const fn certainty(&self) -> ExecutionCertainty {
        self.certainty
    }

    pub const fn reason(&self) -> &AuthoritativeBlockReason {
        &self.reason
    }
}

/// 执行对账事件载荷（记录三态确定性结论与简明对账摘要）。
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
    /// 构造并校验执行对账记录，要求 `summary` 裁剪后非空。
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

    pub const fn lane(&self) -> ExecutionLane {
        self.lane
    }

    pub const fn certainty(&self) -> ExecutionCertainty {
        self.certainty
    }

    pub fn summary(&self) -> &str {
        &self.summary
    }
}

/// 领域审计事件载荷枚举（采用内部 `"type"` 标签的 `snake_case` 序列化）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DomainEventKind {
    /// 旨意实体首次创建并进入生命周期。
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

/// 领域状态迁移与策略评估产出的不可变审计事件信封。
///
/// 外部字段全部私有且启用 `#[serde(deny_unknown_fields)]`，防止反序列化阶段注入未定义字段。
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
    /// 使用显式 UTC 时间戳构造不可变领域事件（便于确定性测试与事件回放）。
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

    /// 使用当前 UTC 时间戳构造不可变领域事件。
    pub fn now(decree_id: DecreeId, actor: AgentRole, kind: DomainEventKind) -> Self {
        Self::new(decree_id, actor, utc_now(), kind)
    }

    /// 返回事件唯一标识符。
    pub const fn event_id(&self) -> &EventId {
        &self.event_id
    }

    /// 返回事件关联的旨意 ID。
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

    /// 返回具体事件类型与载荷。
    pub const fn kind(&self) -> &DomainEventKind {
        &self.kind
    }
}
