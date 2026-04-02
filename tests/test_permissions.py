from __future__ import annotations

from app.core.models import AgentRole, SystemEndpoint
from app.core.permissions import allowed_recipients, can_send, evaluate_communication


def test_allowed_recipients_match_stage02_matrix() -> None:
    # 验证阶段02的白名单矩阵与 README 定义一致。
    assert allowed_recipients(AgentRole.EMPEROR) == frozenset(
        {
            AgentRole.CROWN_PRINCE,
            AgentRole.CONSORT,
            AgentRole.CABINET,
        }
    )
    assert allowed_recipients(AgentRole.CROWN_PRINCE) == frozenset(
        {
            AgentRole.EMPEROR,
            SystemEndpoint.ARQ,
        }
    )


def test_permission_denials_match_stage02_examples() -> None:
    # 这里覆盖 README 里最关键的允许/拒绝样例，保证矩阵没有被改坏。
    assert can_send(AgentRole.EMPEROR, AgentRole.CONSORT)
    assert can_send(AgentRole.EMPEROR, AgentRole.CABINET)
    assert can_send(AgentRole.CROWN_PRINCE, SystemEndpoint.ARQ)
    assert not can_send(AgentRole.CROWN_PRINCE, AgentRole.CONSORT)
    assert not can_send(AgentRole.DEPARTMENT, AgentRole.EMPEROR)
    assert not can_send(AgentRole.CONSORT, AgentRole.CABINET)

    denied = evaluate_communication(AgentRole.CROWN_PRINCE, AgentRole.CONSORT)
    assert not denied.allowed
    assert "cannot communicate" in denied.reason


def test_self_communication_is_rejected() -> None:
    # 自发自收不是合法通信场景，应该统一拒绝。
    decision = evaluate_communication(AgentRole.CABINET, AgentRole.CABINET)

    assert not decision.allowed
    assert "cannot communicate with itself" in decision.reason