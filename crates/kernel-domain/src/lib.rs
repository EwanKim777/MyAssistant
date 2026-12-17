//! Pure domain kernel for MyAssistant.
//!
//! Zero-IO, zero-async, deterministic source of truth for court roles,
//! decrees, communication & capability policies, immutable audit events,
//! and the role-aware 9-status decree state machine.

pub mod error;
pub mod events;
pub mod models;
pub mod permissions;
pub mod state_machine;
pub mod validation;

/// Canonical crate identifier preserved for workspace wiring checks.
pub const CRATE_NAME: &str = "kernel-domain";

pub use error::DomainError;
pub use events::{DomainEvent, DomainEventKind, EventId};
pub use models::{
    AgentIdentity, AgentRole, CabinetDraft, CabinetDraftInput, CommunicationEndpoint, Decree,
    DecreeId, DecreeParts, DecreeStatus, DepartmentKind, ReviewVerdict, SanitizedDecree,
    StateChange, SubTask, SystemEndpoint, utc_now,
};
pub use permissions::{
    CapabilityDecision, CapabilityGrant, CapabilityPolicy, CapabilityScope, GovernanceStage,
    PermissionDecision, ResourceId, ResourceKind, allowed_recipients, can_send, ensure_can_send,
    evaluate_communication,
};
pub use state_machine::{
    allowed_status_targets, allowed_transition_actors, allowed_transitions, can_transition,
    ensure_transition, transition_decree, transition_decree_at,
};
pub use validation::{
    dedupe_paths, normalize_optional_text, normalize_required_text, normalize_string_mapping,
};

#[cfg(test)]
mod tests {
    use super::CRATE_NAME;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, "kernel-domain");
    }
}
