from __future__ import annotations

import asyncio
from typing import Any

import pytest
from pydantic import ValidationError

from app.agents.base import AgentIdentity
from app.agents.crown_prince import (
    CROWN_PRINCE_SYSTEM_PROMPT,
    CrownPrinceAgent,
    CrownPrinceDecision,
    CrownPrinceIntent,
    CrownPrinceRequest,
)
from app.core.models import AgentRole, DecreeStatus, SanitizedDecree


class FakeCrownPrinceBackend:
    """用于单元测试的假后端。

    该对象不模拟真实大模型推理，只负责回放预设的结构化结果，
    从而把测试关注点限定在太子 Agent 的契约和编排逻辑上。
    """

    def __init__(self, result: Any):
        self._result = result
        self.calls: list[dict[str, str]] = []

    async def classify_and_sanitize(self, *, system_prompt: str, user_message: str) -> Any:
        # 记录调用参数，便于验证太子是否真的把系统提示词和原始消息传给后端。
        self.calls.append(
            {
                "system_prompt": system_prompt,
                "user_message": user_message,
            }
        )
        return self._result


def test_crown_prince_decision_requires_sanitized_decree_for_decree_intent() -> None:
    # 若模型判断为 decree，就必须同时给出旨意正文和结构化清洗结果。
    with pytest.raises(ValidationError):
        CrownPrinceDecision(
            intent=CrownPrinceIntent.DECREE,
            chat_reply="父皇所命，儿臣已领会。",
        )


def test_crown_prince_decision_rejects_sanitized_decree_for_chat_intent() -> None:
    # chat 意图不允许携带 decree 相关结构，避免把闲聊误送入旨意流程。
    with pytest.raises(ValidationError):
        CrownPrinceDecision(
            intent=CrownPrinceIntent.CHAT,
            chat_reply="父皇今日所问，儿臣愿陪父皇闲谈。",
            decree_text="不应出现的旨意正文",
            sanitized_decree=SanitizedDecree(
                raw_message="今天天气怎么样？",
                title="天气聊天",
                note="闲聊天气",
                cleaned_text="今天天气怎么样",
            ),
        )


def test_crown_prince_request_rejects_blank_message_after_strip() -> None:
    # 原始消息只含空白时，应在请求层就被拒绝。
    with pytest.raises(ValidationError):
        CrownPrinceRequest(raw_message="   ")


def test_crown_prince_decision_rejects_blank_chat_reply_after_strip() -> None:
    # 给皇帝展示的文本在 strip 后不能为空，避免空输出通过契约校验。
    with pytest.raises(ValidationError):
        CrownPrinceDecision(
            intent=CrownPrinceIntent.CHAT,
            chat_reply="   ",
        )


def test_crown_prince_agent_handles_decree_messages() -> None:
    # 验证太子会调用后端，并把 decree 结果解析成可继续进入领域流程且可直接展示的对象。
    backend = FakeCrownPrinceBackend(
        {
            "intent": "decree",
            "confidence": 0.96,
            "chat_reply": "父皇所命，儿臣已将要务整理如下。",
            "decree_text": "请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。",
            "sanitized_decree": {
                "raw_message": "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
                "title": "登录模块重构",
                "note": "重构现有登录模块",
                "cleaned_text": "登录模块重构",
                "extracted_paths": ["C:\\Users\\code\\main.py"],
                "extracted_metadata": {"priority": "urgent"},
            },
        }
    )
    agent = CrownPrinceAgent(llm_backend=backend)

    decision = asyncio.run(agent.handle("请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]"))

    assert decision.intent is CrownPrinceIntent.DECREE
    assert decision.sanitized_decree is not None
    assert decision.sanitized_decree.title == "登录模块重构"
    assert (
        decision.render_output()
        == "<chat>父皇所命，儿臣已将要务整理如下。</chat>\n"
        "<decree>请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。</decree>"
    )
    assert "意图分类" in backend.calls[0]["system_prompt"]
    decree = decision.to_decree()
    assert decree.status is DecreeStatus.RECEIVED
    assert decree.extracted_metadata == {"priority": "urgent"}


def test_crown_prince_agent_handles_chat_messages() -> None:
    # 闲聊消息只需要返回自然回话，不应生成任何旨意内容。
    backend = FakeCrownPrinceBackend(
        {
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )
    agent = CrownPrinceAgent(llm_backend=backend)

    decision = asyncio.run(agent.handle(CrownPrinceRequest(raw_message="今天你心情怎么样？")))

    assert decision.intent is CrownPrinceIntent.CHAT
    assert decision.sanitized_decree is None
    assert decision.render_output() == "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。"
    assert backend.calls[0]["user_message"] == "今天你心情怎么样？"


def test_crown_prince_system_prompt_keeps_historical_tone_but_preserves_structured_fields() -> None:
    # 系统提示词需要约束太子口吻，并明确对外输出格式与结构化字段边界。
    assert "儿臣" in CROWN_PRINCE_SYSTEM_PROMPT
    assert "父皇" in CROWN_PRINCE_SYSTEM_PROMPT
    assert "<chat>" in CROWN_PRINCE_SYSTEM_PROMPT
    assert "<decree>" in CROWN_PRINCE_SYSTEM_PROMPT
    assert "现代、直接、可执行" in CROWN_PRINCE_SYSTEM_PROMPT


def test_crown_prince_agent_rejects_non_crown_prince_identity() -> None:
    # CrownPrinceAgent 只能绑定太子身份，避免角色和提示词职责错配。
    backend = FakeCrownPrinceBackend(
        {
            "intent": "chat",
            "confidence": 0.5,
            "chat_reply": "父皇若有垂问，儿臣在此。",
            "sanitized_decree": None,
        }
    )

    with pytest.raises(ValueError):
        CrownPrinceAgent(
            llm_backend=backend,
            identity=AgentIdentity(
                role=AgentRole.CONSORT,
                name="Consort",
            ),
        )


def test_crown_prince_agent_rejects_invalid_payload_type() -> None:
    # 入口协议故意保持很窄，未知 payload 类型必须直接拒绝。
    backend = FakeCrownPrinceBackend(
        {
            "intent": "chat",
            "confidence": 0.5,
            "chat_reply": "父皇若有垂问，儿臣在此。",
            "sanitized_decree": None,
        }
    )
    agent = CrownPrinceAgent(llm_backend=backend)

    with pytest.raises(TypeError):
        asyncio.run(agent.handle({"raw_message": "不应该直接传 dict"}))