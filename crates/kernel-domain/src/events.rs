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
use crate::models::{AgentRole, DecreeId, StateChange, utc_now};
use crate::permissions::{CapabilityDecision, PermissionDecision};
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
