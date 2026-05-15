from __future__ import annotations

import pytest

from app.core.models import AgentRole, Decree, DecreeStatus, SanitizedDecree
from app.core.state_machine import InvalidStateTransitionError, can_transition, transition_decree


def build_decree(status: DecreeStatus = DecreeStatus.RECEIVED) -> Decree:
    # 统一构造一个可复用的 Decree，减少各测试之间的样板差异。
    sanitized = SanitizedDecree(
        raw_message="请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
        title="登录模块重构",
        note="重构现有登录模块",
        cleaned_text="登录模块重构",
        extracted_paths=["C:\\Users\\code\\main.py"],
        extracted_metadata={"priority": "urgent"},
    )
    return Decree.from_sanitized(sanitized, status=status)


def test_happy_path_reaches_completed() -> None:
    # 覆盖 README 给出的标准主流程，确保阶段02状态机没有缺边。
    decree = build_decree()
    transitions = [
        (DecreeStatus.DRAFTING, AgentRole.CABINET),
        (DecreeStatus.DRAFTED, AgentRole.CABINET),
        (DecreeStatus.APPROVED, AgentRole.EMPEROR),
        (DecreeStatus.EXECUTING, AgentRole.DEPARTMENT),
        (DecreeStatus.REPORTING, AgentRole.DEPARTMENT),
        (DecreeStatus.COMPLETED, AgentRole.HERALD),
    ]

    for next_status, actor in transitions:
        decree, state_change = transition_decree(decree, next_status, actor)
        assert decree.status is next_status
        assert state_change.to_status is next_status
        assert state_change.actor is actor

    assert decree.status is DecreeStatus.COMPLETED


def test_reject_retry_and_cancel_paths_follow_rules() -> None:
    # 覆盖驳回、失败重试和皇帝取消三类“非主线但关键”的规则。
    assert can_transition(DecreeStatus.DRAFTED, DecreeStatus.DRAFTING, AgentRole.EMPEROR)
    assert can_transition(DecreeStatus.FAILED, DecreeStatus.DRAFTING, AgentRole.CABINET)
    assert can_transition(DecreeStatus.DRAFTING, DecreeStatus.CANCELLED, AgentRole.EMPEROR)
    assert can_transition(DecreeStatus.FAILED, DecreeStatus.CANCELLED, AgentRole.EMPEROR)
    assert not can_transition(DecreeStatus.DRAFTING, DecreeStatus.CANCELLED, AgentRole.CABINET)
    assert not can_transition(DecreeStatus.COMPLETED, DecreeStatus.CANCELLED, AgentRole.EMPEROR)


def test_transition_rejects_wrong_actor_even_when_status_pair_is_valid() -> None:
    # 同一状态对在不同责任角色下应当有不同结果，避免后续入口层误用状态机。
    decree = build_decree(status=DecreeStatus.DRAFTED)

    assert can_transition(DecreeStatus.DRAFTED, DecreeStatus.APPROVED, AgentRole.EMPEROR)
    assert not can_transition(DecreeStatus.DRAFTED, DecreeStatus.APPROVED, AgentRole.CABINET)

    with pytest.raises(InvalidStateTransitionError, match="cabinet cannot transition from drafted to approved"):
        transition_decree(decree, DecreeStatus.APPROVED, AgentRole.CABINET)


def test_invalid_transition_raises_error() -> None:
    # RECEIVED 直接跳到 APPROVED 不在合法迁移表中，必须抛异常。
    decree = build_decree(status=DecreeStatus.RECEIVED)

    with pytest.raises(InvalidStateTransitionError):
        transition_decree(decree, DecreeStatus.APPROVED, AgentRole.CABINET)