from __future__ import annotations

import re
from enum import Enum
from pathlib import PurePosixPath, PureWindowsPath
from typing import Any, Protocol
from uuid import uuid4

from pydantic import BaseModel, ConfigDict, Field, ValidationInfo, field_validator, model_validator

from app.agents.consort import ConsortAgent, ConsortLLMBackend, ConsortResponse
from app.agents.crown_prince import CrownPrinceAgent, CrownPrinceDecision, CrownPrinceIntent, CrownPrinceLLMBackend
from app.core.models import AgentRole, Decree, utc_now
from app.core.permissions import ensure_can_send
from app.core.validation import normalize_required_text


WINDOWS_PATH_PATTERN = re.compile(r"[A-Za-z]:\\[^\s\]\)>]+")
POSIX_PATH_PATTERN = re.compile(r"(?:(?:\.{1,2}/)|/)[^\s\]\)>]+")
PRIORITY_PATTERN = re.compile(r"\[(urgent|high|medium|low)\]|\b(urgent|high|medium|low)\b", re.IGNORECASE)
OWNER_PATTERN = re.compile(r"\bowner\s*[:=]\s*([A-Za-z0-9_-]+)", re.IGNORECASE)
TASK_KEYWORDS = (
    "请",
    "帮我",
    "实现",
    "修改",
    "重构",
    "修复",
    "分析",
    "检查",
    "总结",
    "创建",
    "编写",
)


class IngressRoute(str, Enum):
    """阶段03入口层当前支持的路由结果。"""

    CROWN_PRINCE_CHAT = "crown_prince_chat"
    CROWN_PRINCE_DECREE = "crown_prince_decree"
    CONSORT_CHAT = "consort_chat"


class IngressRequest(BaseModel):
    """入口层请求模型。

    当前仍允许调用方显式传 sender/recipient，
    这样既能验证权限矩阵，也方便后续把该模型直接复用到消息总线或 WebSocket。
    """

    model_config = ConfigDict(extra="forbid")

    sender: AgentRole = Field(default=AgentRole.EMPEROR)
    recipient: AgentRole
    raw_message: str = Field(min_length=1)

    @field_validator("raw_message", mode="before")
    @classmethod
    def normalize_raw_message(cls, value: object, info: ValidationInfo) -> object:
        """统一拒绝空白消息。"""

        return normalize_required_text(value, info.field_name)


class QueuedDecree(BaseModel):
    """阶段03的最小入队记录。

    先用内存适配器保存入队快照，
    等阶段07接入真实 arq 时再替换成生产实现。
    """

    model_config = ConfigDict(extra="forbid")

    queue_id: str = Field(default_factory=lambda: uuid4().hex)
    decree: Decree
    queued_at: Any = Field(default_factory=utc_now)


class IngressResponse(BaseModel):
    """入口层响应模型。"""

    model_config = ConfigDict(extra="forbid")

    route: IngressRoute
    recipient: AgentRole
    rendered_output: str = Field(min_length=1)
    queued: bool = False
    decision_intent: CrownPrinceIntent | None = None
    decree: Decree | None = None
    queue_record: QueuedDecree | None = None

    @field_validator("rendered_output", mode="before")
    @classmethod
    def normalize_rendered_output(cls, value: object, info: ValidationInfo) -> object:
        """避免接口层返回空白正文。"""

        return normalize_required_text(value, info.field_name)

    @model_validator(mode="after")
    def validate_queue_fields(self) -> "IngressResponse":
        """保证 decree 路径与 chat 路径的响应结构一致且自洽。"""

        if self.queued:
            if self.decision_intent is not CrownPrinceIntent.DECREE:
                raise ValueError("Queued responses must come from a decree decision")
            if self.decree is None or self.queue_record is None:
                raise ValueError("Queued responses must include decree and queue_record")
            return self

        if self.queue_record is not None or self.decree is not None:
            raise ValueError("Non-queued responses cannot include decree payloads")
        return self


class DecreeQueueAdapter(Protocol):
    """旨意入队适配器协议。"""

    async def enqueue(self, decree: Decree) -> QueuedDecree:
        """把旨意放入队列，并返回可追踪的入队记录。"""


class InMemoryDecreeQueueAdapter:
    """阶段03使用的内存队列适配器。"""

    def __init__(self):
        self._items: list[QueuedDecree] = []

    @property
    def items(self) -> tuple[QueuedDecree, ...]:
        """暴露只读入队快照，便于测试与调试。"""

        return tuple(self._items)

    async def enqueue(self, decree: Decree) -> QueuedDecree:
        """记录一条内存中的入队快照。"""

        queued = QueuedDecree(decree=decree)
        self._items.append(queued)
        return queued


class UnsupportedRecipientError(ValueError):
    """入口层遇到当前阶段尚未实现的接收方时抛出。"""


class IngressService:
    """阶段03入口服务。

    它负责三件事：
    1. 按权限矩阵验证 sender -> recipient 是否允许。
    2. 把消息路由到太子或妃子。
    3. 当太子判断为 decree 时，把结果转换为 Decree 并入队。
    """

    def __init__(
        self,
        crown_prince: CrownPrinceAgent,
        consort: ConsortAgent,
        queue_adapter: DecreeQueueAdapter,
    ):
        self._crown_prince = crown_prince
        self._consort = consort
        self._queue_adapter = queue_adapter

    async def handle_message(self, request: IngressRequest) -> IngressResponse:
        """执行一次入口层路由。"""

        ensure_can_send(request.sender, request.recipient)

        if request.recipient is AgentRole.CROWN_PRINCE:
            return await self._handle_crown_prince(request.raw_message)

        if request.recipient is AgentRole.CONSORT:
            return await self._handle_consort(request.raw_message)

        raise UnsupportedRecipientError(
            f"Recipient {request.recipient.value} is not implemented in the phase-03 gateway",
        )

    async def _handle_crown_prince(self, raw_message: str) -> IngressResponse:
        """处理发往太子的入口消息。"""

        decision = await self._crown_prince.handle(raw_message)
        rendered_output = decision.render_output()

        if decision.intent is CrownPrinceIntent.CHAT:
            return IngressResponse(
                route=IngressRoute.CROWN_PRINCE_CHAT,
                recipient=AgentRole.CROWN_PRINCE,
                rendered_output=rendered_output,
                decision_intent=decision.intent,
            )

        decree = decision.to_decree()
        queue_record = await self._queue_adapter.enqueue(decree)
        return IngressResponse(
            route=IngressRoute.CROWN_PRINCE_DECREE,
            recipient=AgentRole.CROWN_PRINCE,
            rendered_output=rendered_output,
            queued=True,
            decision_intent=decision.intent,
            decree=decree,
            queue_record=queue_record,
        )

    async def _handle_consort(self, raw_message: str) -> IngressResponse:
        """处理发往妃子的入口消息。"""

        response = await self._consort.handle(raw_message)
        return IngressResponse(
            route=IngressRoute.CONSORT_CHAT,
            recipient=AgentRole.CONSORT,
            rendered_output=response.render_output(),
        )


class RuleBasedCrownPrinceBackend:
    """阶段03默认使用的本地规则后端。

    该实现不是为了替代真实大模型，
    而是为了让 FastAPI 入口在没有外部依赖时也能跑通最小演示链路。
    """

    async def classify_and_sanitize(self, *, system_prompt: str, user_message: str) -> Any:
        del system_prompt

        raw_message = user_message.strip()
        if _looks_like_decree(raw_message):
            cleaned_text = _clean_decree_text(raw_message)
            extracted_paths = _extract_paths(raw_message)
            extracted_metadata = _extract_metadata(raw_message)
            title = _derive_title(cleaned_text, extracted_paths)
            note = cleaned_text if len(cleaned_text) <= 48 else f"{cleaned_text[:45]}..."
            return {
                "intent": CrownPrinceIntent.DECREE.value,
                "confidence": 0.72,
                "chat_reply": "父皇所命，儿臣已理出要点，现将旨意附于下。",
                "decree_text": cleaned_text,
                "sanitized_decree": {
                    "raw_message": raw_message,
                    "title": title,
                    "note": note,
                    "cleaned_text": cleaned_text,
                    "extracted_paths": extracted_paths,
                    "extracted_metadata": extracted_metadata,
                },
            }

        return {
            "intent": CrownPrinceIntent.CHAT.value,
            "confidence": 0.68,
            "chat_reply": "父皇所问，儿臣在此听候。若父皇愿意，儿臣可继续陪父皇细说。",
            "sanitized_decree": None,
        }


class RuleBasedConsortBackend:
    """阶段03默认使用的本地妃子后端。"""

    async def generate_reply(self, *, system_prompt: str, user_message: str) -> Any:
        del system_prompt

        return {
            "reply": f"陛下方才所言，臣妾记下了。{user_message.strip()}若陛下愿意，臣妾愿继续陪陛下说说。",
        }


def build_default_ingress_service() -> IngressService:
    """构造阶段03默认入口服务。

    这样 create_app 在没有真实 LLM、Redis 或 arq 的情况下，
    也能直接得到一个可工作的最小入口链路。
    """

    crown_prince = CrownPrinceAgent(llm_backend=RuleBasedCrownPrinceBackend())
    consort = ConsortAgent(llm_backend=RuleBasedConsortBackend())
    queue_adapter = InMemoryDecreeQueueAdapter()
    return IngressService(
        crown_prince=crown_prince,
        consort=consort,
        queue_adapter=queue_adapter,
    )


def _looks_like_decree(raw_message: str) -> bool:
    """用最小启发式区分 decree 与 chat。"""

    if _extract_paths(raw_message):
        return True

    return any(keyword in raw_message for keyword in TASK_KEYWORDS)


def _extract_paths(raw_message: str) -> list[str]:
    """提取消息中的 Windows 或 POSIX 风格路径。"""

    candidates = WINDOWS_PATH_PATTERN.findall(raw_message) + POSIX_PATH_PATTERN.findall(raw_message)
    normalized_candidates: list[str] = []
    for candidate in candidates:
        normalized = candidate.rstrip("。，“”‘’.,;:!?)]}")
        if normalized not in normalized_candidates:
            normalized_candidates.append(normalized)
    return normalized_candidates


def _extract_metadata(raw_message: str) -> dict[str, str]:
    """提取最小元数据集合。"""

    metadata: dict[str, str] = {}

    priority_match = PRIORITY_PATTERN.search(raw_message)
    if priority_match is not None:
        priority = next(group for group in priority_match.groups() if group is not None)
        metadata["priority"] = priority.lower()

    owner_match = OWNER_PATTERN.search(raw_message)
    if owner_match is not None:
        metadata["owner"] = owner_match.group(1)

    return metadata


def _clean_decree_text(raw_message: str) -> str:
    """生成适合展示和入队的最小 decree_text。"""

    cleaned = PRIORITY_PATTERN.sub("", raw_message)
    cleaned = re.sub(r"\s+", " ", cleaned)
    return cleaned.strip()


def _derive_title(cleaned_text: str, extracted_paths: list[str]) -> str:
    """生成较短的任务标题。"""

    if extracted_paths:
        path_name = _extract_path_name(extracted_paths[0])
        if path_name:
            return f"处理 {path_name}"

    first_segment = re.split(r"[，。！？!?,\n]", cleaned_text, maxsplit=1)[0].strip()
    return first_segment[:24] or "新旨意"


def _extract_path_name(path_text: str) -> str:
    """从路径字符串中取出末级名称。

    这里分别尝试 Windows 与 POSIX 解析，避免当前运行平台影响标题生成效果。
    """

    windows_name = PureWindowsPath(path_text).name
    if windows_name and windows_name != path_text:
        return windows_name

    posix_name = PurePosixPath(path_text).name
    if posix_name and posix_name != path_text:
        return posix_name

    return path_text[:24]


__all__ = [
    "InMemoryDecreeQueueAdapter",
    "IngressRequest",
    "IngressResponse",
    "IngressRoute",
    "IngressService",
    "QueuedDecree",
    "UnsupportedRecipientError",
    "build_default_ingress_service",
]