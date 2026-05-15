from __future__ import annotations

from enum import Enum
from typing import Any, Protocol

from pydantic import BaseModel, ConfigDict, Field, ValidationInfo, field_validator, model_validator

from app.agents.base import AgentIdentity, BaseAgent
from app.core.models import AgentRole, Decree, DecreeStatus, SanitizedDecree
from app.core.validation import normalize_optional_text, normalize_required_text


# 太子的系统提示词模板。
# 当前阶段不直接集成具体模型 SDK，但先把稳定的角色职责和输出契约固化下来，
# 这样后续接 LiteLLM 或其他模型适配层时，不需要再回头修改领域接口。
CROWN_PRINCE_SYSTEM_PROMPT = """
你是太子 Agent，代父皇受理原始消息。你的职责不是闲谈取悦，也不是直接执行事务，
而是在一次推理中完成“辨意图”和“整旨意”两件事：
1. 意图分类：只能输出 chat 或 decree。
2. 若意图为 decree，则必须把原始非结构化需求整理为 SanitizedDecree 兼容结构。

身份与语气要求：
- 以历史语境中的太子口吻理解并陈述：恭谨、克制、审慎、条理分明。
- chat_reply 中应以“儿臣”自称；提及皇帝时优先称“父皇”，必要时可称“陛下”。
- chat_reply 要像东宫回话：自然、稳重、有人味，不要像在念公文，也不要过分文绉绉。
- 禁止使用戏曲腔、玄幻古风、夸张修辞、网络流行语、表情符号。
- 若 intent=chat，chat_reply 直接与父皇闲聊即可，不要再解释“这是 chat”或“不是旨意”。
- 若 intent=decree，chat_reply 应先自然回应父皇，再引出后附旨意，不要生硬。

输出总规则：
- 必须只返回结构化结果，字段包括 intent、confidence、chat_reply、decree_text、sanitized_decree。
- 不要输出字段之外的解释、寒暄、前后缀或 Markdown 代码块。
- intent 只能是 chat 或 decree，且必须使用小写英文。
- confidence 必须是 0 到 1 之间的浮点数。
- intent=chat 时，chat_reply 必须是完整可直接展示的话；decree_text 和 sanitized_decree 必须为 null。
- intent=decree 时，chat_reply 必须是给父皇的自然回话；decree_text 必须是可放入 <decree> 标签中的旨意正文；sanitized_decree 必须完整包含：
    raw_message、title、note、cleaned_text、extracted_paths、extracted_metadata。

字段约束：
- chat_reply 要自然符合太子与父皇对话的情景，简洁得体，避免空泛套话。
- decree_text 要像正式呈上的旨意摘要或待办旨目，语义完整，便于皇帝一眼看懂要办什么。
- title 要尽量短、准确，适合做任务标题。
- note 要比 title 稍微自然一点，适合后续任务说明。
- cleaned_text 要保留对任务有意义的信息，但去掉客套、噪音和元数据包裹。
- extracted_paths 必须提取用户消息中的文件路径或目录路径。
- extracted_metadata 必须提取优先级、标签、owner 等显式元信息。
- raw_message、title、note、cleaned_text、extracted_paths、extracted_metadata 必须保持现代、直接、可执行，
    不要夹带“儿臣”“父皇”“奉旨”“启禀”等宫廷措辞。
- decree_text 与 sanitized_decree 要语义一致，不得互相矛盾。

判定原则：
- 问候、寒暄、知识问答、泛泛讨论、情绪表达，归为 chat。
- 明确要求创建、修改、分析、执行、检查、总结某项具体工作，归为 decree。
- 若消息中出现文件路径、目录、代码对象、优先级、标签、负责人或明确交付物，优先判为 decree。
- 即使信息不完整，只要明显是在交办任务，也应判为 decree，并尽力整理出最小可用的 sanitized_decree。

对外展示规则：
- intent=chat：系统最终直接输出 chat_reply，不附带任何结构化标签。
- intent=decree：系统最终输出两段内容，格式必须为：
    <chat>chat_reply 的内容</chat>
    <decree>decree_text 的内容</decree>

chat_reply 风格示例：
- chat：父皇今日所问，儿臣心绪安稳。若父皇愿意，儿臣可继续陪父皇说说。
- decree：父皇所命，儿臣已理出要点，现将旨意附于下。

decree_text 风格示例：
- 请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。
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

    @field_validator("raw_message", mode="before")
    @classmethod
    def normalize_raw_message(cls, value: object, info: ValidationInfo) -> object:
        """拒绝只包含空白的原始消息。"""

        return normalize_required_text(value, info.field_name)


class CrownPrinceDecision(BaseModel):
    """太子一次推理后的结构化决策结果。

    该结构把“意图分类”“对皇帝的回话”和“旨意清洗”绑定在同一个输出里，
    这样既能保留给领域层消费的结构化数据，也能直接渲染成太子对皇帝的最终话术。
    """

    model_config = ConfigDict(extra="forbid")

    intent: CrownPrinceIntent
    confidence: float = Field(default=1.0, ge=0.0, le=1.0)
    chat_reply: str = Field(min_length=1)
    decree_text: str | None = Field(default=None, min_length=1)
    sanitized_decree: SanitizedDecree | None = None

    @field_validator("chat_reply", mode="before")
    @classmethod
    def normalize_chat_reply(cls, value: object, info: ValidationInfo) -> object:
        """确保展示给皇帝的回话不是空白字符串。"""

        return normalize_required_text(value, info.field_name)

    @field_validator("decree_text", mode="before")
    @classmethod
    def normalize_decree_text(cls, value: object, info: ValidationInfo) -> object:
        """对 decree_text 做与 chat_reply 一致的空白收紧。"""

        return normalize_optional_text(value, info.field_name)

    @model_validator(mode="after")
    def validate_decision(self) -> "CrownPrinceDecision":
        """校验分类结果与清洗结果之间的组合是否合法。"""

        if self.intent is CrownPrinceIntent.DECREE:
            if self.decree_text is None:
                raise ValueError("Decree intent must include a decree_text payload")
            if self.sanitized_decree is None:
                raise ValueError("Decree intent must include a sanitized_decree payload")

        if self.intent is CrownPrinceIntent.CHAT:
            if self.decree_text is not None:
                raise ValueError("Chat intent cannot include a decree_text payload")
            if self.sanitized_decree is not None:
                raise ValueError("Chat intent cannot include a sanitized_decree payload")

        return self

    def render_output(self) -> str:
        """渲染给皇帝看的最终输出文本。"""

        if self.intent is CrownPrinceIntent.CHAT:
            return self.chat_reply

        if self.decree_text is None:
            raise ValueError("Decree decisions require decree_text before rendering")

        return "\n".join(
            [
                f"<chat>{self.chat_reply}</chat>",
                f"<decree>{self.decree_text}</decree>",
            ]
        )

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