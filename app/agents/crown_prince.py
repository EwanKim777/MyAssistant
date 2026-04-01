from __future__ import annotations

from enum import Enum
from typing import Any, Protocol

from pydantic import BaseModel, ConfigDict, Field, model_validator

from app.agents.base import AgentIdentity, BaseAgent
from app.core.models import AgentRole, Decree, DecreeStatus, SanitizedDecree


# 太子的系统提示词模板。
# 当前阶段不直接集成具体模型 SDK，但先把稳定的角色职责和输出契约固化下来，
# 这样后续接 LiteLLM 或其他模型适配层时，不需要再回头修改领域接口。
CROWN_PRINCE_SYSTEM_PROMPT = """
你是太子 Agent，负责接收皇帝的原始消息，并在一次推理中同时完成两件事：
1. 意图分类：只能输出 chat 或 decree。
2. 若意图为 decree，则必须把原始非结构化需求整理为 SanitizedDecree 兼容结构。

输出要求：
- 必须返回结构化结果，字段包括 intent、confidence、sanitized_decree、reasoning。
- intent=chat 时，sanitized_decree 必须为 null。
- intent=decree 时，sanitized_decree 必须完整包含：
  raw_message、title、note、cleaned_text、extracted_paths、extracted_metadata。
- title 要尽量短、准确，适合做任务标题。
- note 要比 title 稍微自然一点，适合后续任务说明。
- cleaned_text 要保留对任务有意义的信息，但去掉多余客套、噪音和元数据包裹。
- extracted_paths 必须提取用户消息中的文件路径或目录路径。
- extracted_metadata 必须提取优先级、标签、owner 等显式元信息。
""".strip()


class CrownPrinceIntent(str, Enum):
    """太子在入口阶段识别的最小意图集合。"""

    CHAT = "chat"
    DECREE = "decree"


class CrownPrinceRequest(BaseModel):
    """太子处理入口的标准化请求对象。"""

    model_config = ConfigDict(extra="forbid")

    # 原始消息保持为单字段输入，避免在阶段02引入多余上下文协议。
    raw_message: str = Field(min_length=1)


class CrownPrinceDecision(BaseModel):
    """太子一次推理后的结构化决策结果。

    该结构把“意图分类”和“旨意清洗”绑定在同一个输出里，
    这是为了保证二者共享同一段上下文，不会在链路中间被拆散或二次猜测。
    """

    model_config = ConfigDict(extra="forbid")

    intent: CrownPrinceIntent
    confidence: float = Field(default=1.0, ge=0.0, le=1.0)
    reasoning: str | None = None
    sanitized_decree: SanitizedDecree | None = None

    @model_validator(mode="after")
    def validate_decision(self) -> "CrownPrinceDecision":
        """校验分类结果与清洗结果之间的组合是否合法。"""

        if self.intent is CrownPrinceIntent.DECREE and self.sanitized_decree is None:
            raise ValueError("Decree intent must include a sanitized_decree payload")

        if self.intent is CrownPrinceIntent.CHAT and self.sanitized_decree is not None:
            raise ValueError("Chat intent cannot include a sanitized_decree payload")

        return self

    def to_decree(self, status: DecreeStatus = DecreeStatus.RECEIVED) -> Decree:
        """把 decree 决策直接转成领域层 Decree 实体。"""

        if self.sanitized_decree is None:
            raise ValueError("Only decree decisions can be converted into Decree")

        return Decree.from_sanitized(self.sanitized_decree, status=status)


class CrownPrinceLLMBackend(Protocol):
    """太子的大模型后端协议。

    这里不绑定具体 SDK，只要求后端能接收系统提示词和用户原始消息，
    并返回可被 CrownPrinceDecision 校验的结构化数据。
    """

    async def classify_and_sanitize(self, *, system_prompt: str, user_message: str) -> Any:
        """执行一次结构化推理。

        返回值可以是 CrownPrinceDecision，也可以是能被该模型校验通过的 dict。
        """


class CrownPrinceAgent(BaseAgent):
    """太子 Agent。

    当前阶段把“意图分类 + 旨意清洗”收敛到太子内部，
    用一次大模型推理直接输出结构化结果，代替独立的 DecreeSanitizer 主路径。
    """

    def __init__(
        self,
        llm_backend: CrownPrinceLLMBackend,
        identity: AgentIdentity | None = None,
    ):
        # 若外部未传身份，则使用太子的默认身份；若传了别的角色，直接拒绝，避免语义错位。
        resolved_identity = identity or AgentIdentity(role=AgentRole.CROWN_PRINCE, name="Crown Prince")
        if resolved_identity.role is not AgentRole.CROWN_PRINCE:
            raise ValueError("CrownPrinceAgent must be initialized with the crown prince role")

        super().__init__(resolved_identity)
        self._llm_backend = llm_backend

    @property
    def system_prompt(self) -> str:
        """暴露太子系统提示词，方便测试和后续集成层复用。"""

        return CROWN_PRINCE_SYSTEM_PROMPT

    async def classify_and_sanitize(self, raw_message: str) -> CrownPrinceDecision:
        """让太子完成一次“分类 + 清洗”的主流程。"""

        request = CrownPrinceRequest(raw_message=raw_message)
        raw_result = await self._llm_backend.classify_and_sanitize(
            system_prompt=self.system_prompt,
            user_message=request.raw_message,
        )
        return CrownPrinceDecision.model_validate(raw_result)

    async def handle(self, payload: Any) -> CrownPrinceDecision:
        """实现 BaseAgent 约定的最小处理入口。

        阶段02只支持两种输入：
        1. 原始字符串消息
        2. 已标准化的 CrownPrinceRequest
        """

        if isinstance(payload, CrownPrinceRequest):
            return await self.classify_and_sanitize(payload.raw_message)

        if isinstance(payload, str):
            return await self.classify_and_sanitize(payload)

        raise TypeError("CrownPrinceAgent only accepts str or CrownPrinceRequest payloads")


__all__ = [
    "CROWN_PRINCE_SYSTEM_PROMPT",
    "CrownPrinceAgent",
    "CrownPrinceDecision",
    "CrownPrinceIntent",
    "CrownPrinceLLMBackend",
    "CrownPrinceRequest",
]