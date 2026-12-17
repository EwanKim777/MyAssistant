use std::collections::BTreeSet;

use chrono::{DateTime, Utc};

use crate::error::DomainError;
use crate::events::{DomainEvent, DomainEventKind};
use crate::models::{AgentRole, Decree, DecreeStatus, DepartmentKind, StateChange, utc_now};

/// Returns all structural target statuses reachable from `current` (ignoring actor rules
/// and the non-terminal Emperor cancellation rule, matching Python `ALLOWED_TRANSITIONS`).
pub fn allowed_status_targets(current: DecreeStatus) -> BTreeSet<DecreeStatus> {
    let mut targets = BTreeSet::new();
    match current {
        DecreeStatus::Received => {
            targets.insert(DecreeStatus::Drafting);
        }
        DecreeStatus::Drafting => {
            targets.insert(DecreeStatus::Drafted);
            targets.insert(DecreeStatus::Failed);
        }
        DecreeStatus::Drafted => {
            targets.insert(DecreeStatus::Approved);
            targets.insert(DecreeStatus::Drafting);
        }
        DecreeStatus::Approved => {
            targets.insert(DecreeStatus::Executing);
        }
        DecreeStatus::Executing => {
            targets.insert(DecreeStatus::Reporting);
            targets.insert(DecreeStatus::Failed);
            targets.insert(DecreeStatus::Drafted);
        }
        DecreeStatus::Reporting => {
            targets.insert(DecreeStatus::Completed);
        }
        DecreeStatus::Failed => {
            targets.insert(DecreeStatus::Drafting);
        }
        DecreeStatus::Completed | DecreeStatus::Cancelled => {}
    }
    targets
}

/// Returns the set of `AgentRole`s authorized to trigger `(current -> target)`.
///
/// Mirrors Python `TRANSITION_ACTORS` plus the rule that only `Emperor` may cancel
/// any non-terminal decree.
pub fn allowed_transition_actors(
    current: DecreeStatus,
    target: DecreeStatus,
) -> BTreeSet<AgentRole> {
    let mut actors = BTreeSet::new();
    if target == DecreeStatus::Cancelled {
        if !current.is_terminal() {
            actors.insert(AgentRole::Emperor);
        }
        return actors;
    }

    match (current, target) {
        (DecreeStatus::Received, DecreeStatus::Drafting)
        | (DecreeStatus::Drafting, DecreeStatus::Drafted)
        | (DecreeStatus::Drafting, DecreeStatus::Failed)
        | (DecreeStatus::Failed, DecreeStatus::Drafting) => {
            actors.insert(AgentRole::Cabinet);
        }
        (DecreeStatus::Drafted, DecreeStatus::Approved)
        | (DecreeStatus::Drafted, DecreeStatus::Drafting) => {
            actors.insert(AgentRole::Emperor);
        }
        (DecreeStatus::Approved, DecreeStatus::Executing)
        | (DecreeStatus::Executing, DecreeStatus::Reporting)
        | (DecreeStatus::Executing, DecreeStatus::Failed)
        | (DecreeStatus::Executing, DecreeStatus::Drafted) => {
            for dept in DepartmentKind::ALL {
                actors.insert(AgentRole::Department(dept));
            }
        }
        (DecreeStatus::Reporting, DecreeStatus::Completed) => {
            actors.insert(AgentRole::Herald);
        }
        _ => {}
    }

    actors
}

/// Returns the set of target statuses reachable from `current`.
///
/// When `actor` is `None`, returns `allowed_status_targets(current)` (structural edges).
/// When `actor` is `Some(role)`, filters edges to those authorized for `role` and adds
/// `Cancelled` when `role == Emperor` and `current` is non-terminal.
pub fn allowed_transitions(
    current: DecreeStatus,
    actor: Option<AgentRole>,
) -> BTreeSet<DecreeStatus> {
    let Some(actor) = actor else {
        return allowed_status_targets(current);
    };

    let mut transitions: BTreeSet<DecreeStatus> = allowed_status_targets(current)
        .into_iter()
        .filter(|&target| allowed_transition_actors(current, target).contains(&actor))
        .collect();

    if actor == AgentRole::Emperor && !current.is_terminal() {
        transitions.insert(DecreeStatus::Cancelled);
    }
    transitions
}

/// Checks whether `actor` is permitted to transition `current -> target`.
///
/// Returns `false` when `actor` is `None`, matching stage-03 `can_transition`.
pub fn can_transition(
    current: DecreeStatus,
    target: DecreeStatus,
    actor: Option<AgentRole>,
) -> bool {
    let Some(actor) = actor else {
        return false;
    };
    allowed_transition_actors(current, target).contains(&actor)
}

/// Validates a `(current -> target)` transition for `actor`, returning a specific `DomainError`.
pub fn ensure_transition(
    current: DecreeStatus,
    target: DecreeStatus,
    actor: AgentRole,
) -> Result<(), DomainError> {
    let allowed_actors = allowed_transition_actors(current, target);
    if allowed_actors.contains(&actor) {
        return Ok(());
    }

    if target == DecreeStatus::Cancelled && actor != AgentRole::Emperor {
        return Err(DomainError::OnlyEmperorCanCancel);
    }

    if current.is_terminal() {
        return Err(DomainError::TransitionFromTerminal { status: current });
    }

    if allowed_actors.is_empty() {
        return Err(DomainError::InvalidStatusTransition {
            from: current,
            to: target,
        });
    }

    Err(DomainError::UnauthorizedTransitionActor {
        actor,
        from: current,
        to: target,
    })
}

/// Transitions `decree` to `new_status` using the current UTC timestamp, producing
/// the updated `Decree`, `StateChange`, and immutable `DomainEvent`.
pub fn transition_decree(
    decree: &Decree,
    new_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<&str>,
) -> Result<(Decree, StateChange, DomainEvent), DomainError> {
    transition_decree_at(decree, new_status, actor, reason, utc_now())
}

/// Deterministic-timestamp variant of `transition_decree`.
pub fn transition_decree_at(
    decree: &Decree,
    new_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<&str>,
    changed_at: DateTime<Utc>,
) -> Result<(Decree, StateChange, DomainEvent), DomainError> {
    ensure_transition(decree.status(), new_status, actor)?;

    let updated_decree = decree.with_transitioned_status(new_status, changed_at)?;
    let state_change = StateChange::new(
        decree.decree_id().clone(),
        decree.status(),
        new_status,
        actor,
        reason,
        changed_at,
    )?;
    let event = DomainEvent::new(
        decree.decree_id().clone(),
        actor,
        changed_at,
        DomainEventKind::DecreeStatusChanged(state_change.clone()),
    );

    Ok((updated_decree, state_change, event))
}
