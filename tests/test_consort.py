from __future__ import annotations

import asyncio
from typing import Any

import pytest

from app.agents.base import AgentIdentity
from app.agents.consort import CONSORT_SYSTEM_PROMPT, ConsortAgent
from app.core.models import AgentRole


class FakeConsortBackend:
    """用于单元测试的妃子假后端。"""

    def __init__(self, result: Any):
        self._result = result
        self.calls: list[dict[str, str]] = []

    async def generate_reply(self, *, system_prompt: str, user_message: str) -> Any:
        self.calls.append(
            {
                "system_prompt": system_prompt,
                "user_message": user_message,
            }
        )
        return self._result


def test_consort_agent_handles_chat_messages() -> None:
    # 妃子只负责返回自然闲聊回复，不应引入任何结构化旨意逻辑。
    backend = FakeConsortBackend(
        {
            "reply": "陛下若愿意，臣妾愿继续陪陛下说说。",
        }
    )
    agent = ConsortAgent(llm_backend=backend)

    response = asyncio.run(agent.handle("陪朕说说话"))

    assert response.reply == "陛下若愿意，臣妾愿继续陪陛下说说。"
    assert response.render_output() == "陛下若愿意，臣妾愿继续陪陛下说说。"
    assert backend.calls[0]["user_message"] == "陪朕说说话"
    assert "直连闲聊" in CONSORT_SYSTEM_PROMPT


def test_consort_agent_rejects_non_consort_identity() -> None:
    # 妃子 Agent 只能使用妃子角色身份，避免路由与人格职责错配。
    backend = FakeConsortBackend("陛下若愿意，臣妾愿继续陪陛下说说。")

    with pytest.raises(ValueError):
        ConsortAgent(
            llm_backend=backend,
            identity=AgentIdentity(role=AgentRole.CABINET, name="Cabinet"),
        )


def test_consort_agent_rejects_invalid_payload_type() -> None:
    # 入口协议保持很窄，未知 payload 类型必须直接拒绝。
    backend = FakeConsortBackend("陛下若愿意，臣妾愿继续陪陛下说说。")
    agent = ConsortAgent(llm_backend=backend)

    with pytest.raises(TypeError):
        asyncio.run(agent.handle({"raw_message": "不应该直接传 dict"}))