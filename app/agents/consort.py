from __future__ import annotations

from typing import Any, Protocol

from pydantic import BaseModel, ConfigDict, Field, ValidationInfo, field_validator

from app.agents.base import AgentIdentity, BaseAgent
from app.core.models import AgentRole
from app.core.validation import normalize_required_text


CONSORT_SYSTEM_PROMPT = """
你是妃子 Agent，职责是与皇帝做轻松、自然、得体的直连闲聊。

要求：
1. 只做陪伴式对话，不接旨、不分派任务、不生成结构化旨意。
2. 语气温和、自然、不过分谄媚，也不要使用现代网络口头禅。
3. 输出只包含一个 reply 字段，不要附带解释、标签或 Markdown。
4. reply 必须是可以直接展示给皇帝的一段完整回话。
""".strip()


class ConsortRequest(BaseModel):
    """妃子直连闲聊请求。"""

    model_config = ConfigDict(extra="forbid")

    raw_message: str = Field(min_length=1)

    @field_validator("raw_message", mode="before")
    @classmethod
    def normalize_raw_message(cls, value: object, info: ValidationInfo) -> object:
        """拒绝只包含空白的闲聊输入。"""

        return normalize_required_text(value, info.field_name)


class ConsortResponse(BaseModel):
    """妃子回话结果。"""

    model_config = ConfigDict(extra="forbid")

    reply: str = Field(min_length=1)

    @field_validator("reply", mode="before")
    @classmethod
    def normalize_reply(cls, value: object, info: ValidationInfo) -> object:
        """保证回话内容在 strip 后仍然有效。"""

        return normalize_required_text(value, info.field_name)

    def render_output(self) -> str:
        """渲染给皇帝看的最终文本。"""

        return self.reply


class ConsortLLMBackend(Protocol):
    """妃子的对话后端协议。

    阶段03仍不绑定具体 SDK，只约束输入输出契约，
    后续接入 LiteLLM 或其他模型时可直接替换实现。
    """

    async def generate_reply(self, *, system_prompt: str, user_message: str) -> Any:
        """根据系统提示词与用户输入生成妃子回话。"""


class ConsortAgent(BaseAgent):
    """妃子 Agent。

    当前只提供“皇帝直连闲聊”最小能力，
    不承担任何任务清洗、分派或系统消息职责。
    """

    def __init__(
        self,
        llm_backend: ConsortLLMBackend,
        identity: AgentIdentity | None = None,
    ):
        resolved_identity = identity or AgentIdentity(role=AgentRole.CONSORT, name="Consort")
        if resolved_identity.role is not AgentRole.CONSORT:
            raise ValueError("ConsortAgent must be initialized with the consort role")

        super().__init__(resolved_identity)
        self._llm_backend = llm_backend

    @property
    def system_prompt(self) -> str:
        """暴露妃子的系统提示词，方便测试和集成层复用。"""

        return CONSORT_SYSTEM_PROMPT

    async def chat(self, raw_message: str) -> ConsortResponse:
        """执行一次妃子闲聊。"""

        request = ConsortRequest(raw_message=raw_message)
        raw_result = await self._llm_backend.generate_reply(
            system_prompt=self.system_prompt,
            user_message=request.raw_message,
        )
        if isinstance(raw_result, str):
            return ConsortResponse(reply=raw_result)
        return ConsortResponse.model_validate(raw_result)

    async def handle(self, payload: Any) -> ConsortResponse:
        """实现 BaseAgent 约定的最小处理入口。"""

        if isinstance(payload, ConsortRequest):
            return await self.chat(payload.raw_message)

        if isinstance(payload, str):
            return await self.chat(payload)

        raise TypeError("ConsortAgent only accepts str or ConsortRequest payloads")


__all__ = [
    "CONSORT_SYSTEM_PROMPT",
    "ConsortAgent",
    "ConsortLLMBackend",
    "ConsortRequest",
    "ConsortResponse",
]