from __future__ import annotations

from pathlib import Path
from typing import cast

import pytest

from app.agents.base import AgentIdentity, AgentPermissionError, BaseAgent
from app.core.models import AgentRole, SystemEndpoint


class DummyAgent(BaseAgent):
    # 用最小子类验证 BaseAgent 的公共能力，不引入任何额外业务逻辑。
    async def handle(self, payload: object) -> object:
        return payload


def test_agent_identity_rejects_non_agent_roles() -> None:
    # SystemEndpoint 不能伪装成 AgentRole 创建 AgentIdentity。
    with pytest.raises(ValueError):
        AgentIdentity(role=cast(AgentRole, SystemEndpoint.ARQ), name="queue")


def test_base_agent_enforces_permission_checks() -> None:
    # 验证 BaseAgent 会复用权限矩阵，并在越权时抛出统一异常。
    agent = DummyAgent(
        AgentIdentity(
            role=AgentRole.CONSORT,
            name="Consort",
            workspace=Path("data/workspaces/consort"),
        )
    )

    assert agent.can_send_to(AgentRole.EMPEROR)
    assert not agent.can_send_to(AgentRole.CABINET)
    assert agent.require_can_send_to(AgentRole.EMPEROR).allowed

    with pytest.raises(AgentPermissionError):
        agent.require_can_send_to(AgentRole.CABINET)