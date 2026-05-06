from __future__ import annotations

from app.core.models import AgentRole, Decree, DecreeStatus, StateChange, utc_now


"""阶段02状态机规则。

该模块只关心“哪些状态可以转到哪些状态”以及“谁可以触发取消”，
不会在这里引入任何流程编排、队列调度或外部系统耦合。
"""


ALLOWED_TRANSITIONS: dict[DecreeStatus, frozenset[DecreeStatus]] = {
    DecreeStatus.RECEIVED: frozenset({DecreeStatus.DRAFTING}),
    DecreeStatus.DRAFTING: frozenset({DecreeStatus.DRAFTED, DecreeStatus.FAILED}),
    DecreeStatus.DRAFTED: frozenset({DecreeStatus.APPROVED, DecreeStatus.DRAFTING}),
    DecreeStatus.APPROVED: frozenset({DecreeStatus.EXECUTING}),
    DecreeStatus.EXECUTING: frozenset(
        {
            DecreeStatus.REPORTING,
            DecreeStatus.FAILED,
            DecreeStatus.DRAFTED,
        }
    ),
    DecreeStatus.REPORTING: frozenset({DecreeStatus.COMPLETED}),
    DecreeStatus.COMPLETED: frozenset(),
    DecreeStatus.FAILED: frozenset({DecreeStatus.DRAFTING}),
    DecreeStatus.CANCELLED: frozenset(),
}


TRANSITION_ACTORS: dict[tuple[DecreeStatus, DecreeStatus], frozenset[AgentRole]] = {
    (DecreeStatus.RECEIVED, DecreeStatus.DRAFTING): frozenset({AgentRole.CABINET}),
    (DecreeStatus.DRAFTING, DecreeStatus.DRAFTED): frozenset({AgentRole.CABINET}),
    (DecreeStatus.DRAFTING, DecreeStatus.FAILED): frozenset({AgentRole.CABINET}),
    (DecreeStatus.DRAFTED, DecreeStatus.APPROVED): frozenset({AgentRole.EMPEROR}),
    (DecreeStatus.DRAFTED, DecreeStatus.DRAFTING): frozenset({AgentRole.EMPEROR}),
    (DecreeStatus.APPROVED, DecreeStatus.EXECUTING): frozenset({AgentRole.DEPARTMENT}),
    (DecreeStatus.EXECUTING, DecreeStatus.REPORTING): frozenset({AgentRole.DEPARTMENT}),
    (DecreeStatus.EXECUTING, DecreeStatus.FAILED): frozenset({AgentRole.DEPARTMENT}),
    (DecreeStatus.EXECUTING, DecreeStatus.DRAFTED): frozenset({AgentRole.DEPARTMENT}),
    (DecreeStatus.REPORTING, DecreeStatus.COMPLETED): frozenset({AgentRole.HERALD}),
    (DecreeStatus.FAILED, DecreeStatus.DRAFTING): frozenset({AgentRole.CABINET}),
}


class InvalidStateTransitionError(ValueError):
    """非法状态迁移时抛出的统一异常。"""

    pass


def allowed_transitions(
    current_status: DecreeStatus,
    actor: AgentRole | None = None,
) -> frozenset[DecreeStatus]:
    """返回当前状态在指定 actor 下允许到达的状态集合。

    额外的业务规则是：只有皇帝可以发起取消，且只能取消未终结的流程。
    """

    if actor is None:
        return ALLOWED_TRANSITIONS[current_status]

    transitions = {
        target_status
        for target_status in ALLOWED_TRANSITIONS[current_status]
        if actor in allowed_transition_actors(current_status, target_status)
    }
    if actor is AgentRole.EMPEROR and not current_status.is_terminal:
        transitions.add(DecreeStatus.CANCELLED)
    return frozenset(transitions)


def allowed_transition_actors(
    current_status: DecreeStatus,
    new_status: DecreeStatus,
) -> frozenset[AgentRole]:
    """返回一条迁移允许由哪些角色触发。

    这样把“状态合法性”和“责任角色”都集中在同一处维护，
    后续阶段接入入口层、队列或编排时不会把角色判断散落在多个模块里。
    """

    if new_status is DecreeStatus.CANCELLED:
        if current_status.is_terminal:
            return frozenset()
        return frozenset({AgentRole.EMPEROR})

    return TRANSITION_ACTORS.get((current_status, new_status), frozenset())


def can_transition(
    current_status: DecreeStatus,
    new_status: DecreeStatus,
    actor: AgentRole | None = None,
) -> bool:
    """返回目标迁移是否被当前规则允许。"""

    if actor is None:
        return False

    return actor in allowed_transition_actors(current_status, new_status)


def ensure_transition(
    current_status: DecreeStatus,
    new_status: DecreeStatus,
    actor: AgentRole,
) -> None:
    """在迁移不合法时抛出明确异常。"""

    allowed_actors = allowed_transition_actors(current_status, new_status)
    if actor in allowed_actors:
        return

    if new_status is DecreeStatus.CANCELLED and actor is not AgentRole.EMPEROR:
        raise InvalidStateTransitionError("Only the emperor can cancel a decree")

    if current_status.is_terminal:
        raise InvalidStateTransitionError(
            f"Cannot transition from terminal status {current_status.value}",
        )

    if not allowed_actors:
        raise InvalidStateTransitionError(
            f"Cannot transition from {current_status.value} to {new_status.value}",
        )

    raise InvalidStateTransitionError(
        f"{actor.value} cannot transition from {current_status.value} to {new_status.value}",
    )


def transition_decree(
    decree: Decree,
    new_status: DecreeStatus,
    actor: AgentRole,
    reason: str | None = None,
) -> tuple[Decree, StateChange]:
    """执行一次状态迁移，并返回新的 Decree 与 StateChange 记录。"""

    ensure_transition(decree.status, new_status, actor)
    changed_at = utc_now()
    updated_decree = decree.model_copy(
        update={
            "status": new_status,
            "updated_at": changed_at,
        }
    )
    state_change = StateChange(
        decree_id=decree.decree_id,
        from_status=decree.status,
        to_status=new_status,
        actor=actor,
        reason=reason,
        changed_at=changed_at,
    )
    return updated_decree, state_change


__all__ = [
    "ALLOWED_TRANSITIONS",
    "InvalidStateTransitionError",
    "TRANSITION_ACTORS",
    "allowed_transitions",
    "allowed_transition_actors",
    "can_transition",
    "ensure_transition",
    "transition_decree",
]