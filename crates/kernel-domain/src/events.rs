use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;
use crate::models::{AgentRole, DecreeId, StateChange, utc_now};
use crate::permissions::{CapabilityDecision, PermissionDecision};
use crate::validation::normalize_required_text;

/// Unique identifier for an immutable domain audit event.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct EventId(String);

impl EventId {
    /// Generates a 32-char lowercase hex UUID v4.
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().simple().to_string())
    }

    /// Validates a non-empty event identifier.
    pub fn new(raw: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = normalize_required_text(raw.as_ref(), "event_id")?;
        Ok(Self(normalized))
    }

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

/// Tagged payload variants for immutable domain events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DomainEventKind {
    DecreeCreated,
    DecreeStatusChanged(StateChange),
    CommunicationEvaluated(PermissionDecision),
    CapabilityEvaluated(CapabilityDecision),
    CabinetDraftRecorded,
}

/// Immutable audit envelope emitted by domain transitions and policy evaluations.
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
    /// Creates an immutable domain event at an explicit UTC timestamp.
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

    /// Creates an immutable domain event stamped with the current UTC time.
    pub fn now(decree_id: DecreeId, actor: AgentRole, kind: DomainEventKind) -> Self {
        Self::new(decree_id, actor, utc_now(), kind)
    }

    pub const fn event_id(&self) -> &EventId {
        &self.event_id
    }

    pub const fn decree_id(&self) -> &DecreeId {
        &self.decree_id
    }

    pub const fn actor(&self) -> AgentRole {
        self.actor
    }

    pub const fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub const fn kind(&self) -> &DomainEventKind {
        &self.kind
    }
}
