use chrono::{DateTime, Utc};
use thiserror::Error;

use crate::models::{AgentRole, DecreeStatus};
use crate::permissions::{CapabilityDecision, GovernanceStage, PermissionDecision};

/// Typed domain errors for `kernel-domain`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    /// A required text field was empty or whitespace-only after trimming.
    #[error("{field} cannot be blank")]
    BlankField { field: &'static str },

    /// An entity had `updated_at` earlier than `created_at`.
    #[error("updated_at ({updated_at}) cannot be earlier than created_at ({created_at})")]
    InvalidTimestampOrder {
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    },

    /// A `StateChange` attempted to transition from a status to itself.
    #[error("state changes must move to a different status (stayed on {status})")]
    NoopStateChange { status: DecreeStatus },

    /// Communication between two endpoints is prohibited by the matrix.
    #[error("{0}")]
    PermissionDenied(PermissionDecision),

    /// A non-emperor actor attempted to cancel a decree.
    #[error("only the emperor can cancel a decree")]
    OnlyEmperorCanCancel,

    /// Any transition out of a terminal status is forbidden.
    #[error("cannot transition from terminal status {status}")]
    TransitionFromTerminal { status: DecreeStatus },

    /// No transition edge exists between `from` and `to`.
    #[error("cannot transition from {from} to {to}")]
    InvalidStatusTransition {
        from: DecreeStatus,
        to: DecreeStatus,
    },

    /// The `(from, to)` edge exists, but `actor` is not authorized to trigger it.
    #[error("{actor} cannot transition from {from} to {to}")]
    UnauthorizedTransitionActor {
        actor: AgentRole,
        from: DecreeStatus,
        to: DecreeStatus,
    },

    /// An approved cabinet draft must declare at least one subtask.
    #[error("approved cabinet draft must contain at least one subtask")]
    EmptyDraftSubtasks,

    /// Governance policy change attempted an out-of-order stage transition.
    #[error("invalid governance transition from {from} to {to}")]
    InvalidGovernanceTransition {
        from: GovernanceStage,
        to: GovernanceStage,
    },

    /// A tool or skill invocation is not authorized for the actor.
    #[error("{0}")]
    CapabilityDenied(CapabilityDecision),
}
