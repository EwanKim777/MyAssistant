from __future__ import annotations

from datetime import datetime, timezone
from enum import Enum
from typing import TypeAlias
from uuid import uuid4

from pydantic import BaseModel, ConfigDict, Field, ValidationInfo, field_validator, model_validator

from app.core.validation import normalize_required_text, normalize_string_mapping


"""阶段02核心领域模型。

这里放的是不依赖具体执行引擎的纯领域对象：
1. 角色与系统端点类型
2. 旨意状态枚举
3. 旨意清洗结果
4. 旨意实体
5. 状态变更记录

这样做的目的是让权限矩阵、状态机、清洗器都围绕同一组类型协作，
避免在阶段02就出现重复建模或互相转换。
"""


def utc_now() -> datetime:
    """返回带 UTC 时区的当前时间。

    阶段02统一使用带时区时间，避免后续在状态追踪和持久化时出现本地时间歧义。
    """

    return datetime.now(timezone.utc)


def _dedupe_strings(values: list[str]) -> list[str]:
    """对字符串列表做裁剪与去重，并保持原始出现顺序。"""

    return list(dict.fromkeys(value.strip() for value in values if value.strip()))


class AgentRole(str, Enum):
    """系统中的智能体角色枚举。

    这里只放“真正的角色”，也就是可以构造成 AgentIdentity 的对象。
    像 arq 这类基础设施端点不再混入该枚举，避免语义污染。
    """

    EMPEROR = "emperor"
    CROWN_PRINCE = "crown_prince"
    CONSORT = "consort"
    CABINET = "cabinet"
    DEPARTMENT = "department"
    HERALD = "herald"


class SystemEndpoint(str, Enum):
    """系统基础设施端点枚举。

    这些对象可以出现在通信矩阵中，但它们不是 Agent，
    因此不应该被用于构造 AgentIdentity 或状态迁移 actor。
    """

    ARQ = "arq"


# CommunicationEndpoint 统一表达“权限矩阵里的通信端点”，
# 这样既能表示 Agent，也能表示像 arq 这样的系统端点。
CommunicationEndpoint: TypeAlias = AgentRole | SystemEndpoint


class DecreeStatus(str, Enum):
    """旨意在阶段02中的核心状态枚举。"""

    RECEIVED = "received"
    DRAFTING = "drafting"
    DRAFTED = "drafted"
    APPROVED = "approved"
    EXECUTING = "executing"
    REPORTING = "reporting"
    COMPLETED = "completed"
    FAILED = "failed"
    CANCELLED = "cancelled"

    @property
    def is_terminal(self) -> bool:
        """标记当前状态是否为终态。"""

        return self in {DecreeStatus.COMPLETED, DecreeStatus.CANCELLED}


class SanitizedDecree(BaseModel):
    """旨意清洗结果。

    该对象承接“原始用户消息”到“可进入领域流程的规范数据”的转换结果，
    后续太子或入口层只需要依赖这个结构即可，不必重新做字符串解析。
    """

    model_config = ConfigDict(extra="forbid")

    # 原始消息保留下来，便于审计、回显和后续问题排查。
    raw_message: str = Field(min_length=1)
    # title 用于短标题展示，note 用于更自然的任务描述。
    title: str = Field(min_length=1)
    note: str = Field(min_length=1)
    # cleaned_text 保存去掉噪音后的主体文本，供后续规则或 LLM 直接消费。
    cleaned_text: str = Field(min_length=1)
    # 路径和元数据在清洗阶段提取后结构化保存，避免后续再次正则解析。
    extracted_paths: list[str] = Field(default_factory=list)
    extracted_metadata: dict[str, str] = Field(default_factory=dict)

    @field_validator("raw_message", "title", "note", "cleaned_text", mode="before")
    @classmethod
    def normalize_required_fields(cls, value: object, info: ValidationInfo) -> object:
        """统一清理必填文本字段，避免空白字符串漏过领域校验。"""

        return normalize_required_text(value, info.field_name)

    @field_validator("extracted_metadata", mode="before")
    @classmethod
    def normalize_metadata(cls, value: object) -> object:
        """在模型落地前清理元数据字典中的空白键值。"""

        return normalize_string_mapping(value)

    @model_validator(mode="after")
    def validate_lists(self) -> "SanitizedDecree":
        """清洗并去重路径列表，保证模型落地后就是稳定格式。"""

        self.extracted_paths = _dedupe_strings(self.extracted_paths)
        return self


class Decree(BaseModel):
    """进入业务流程后的旨意实体。"""

    model_config = ConfigDict(extra="forbid")

    # decree_id 默认使用无横线 UUID，既足够唯一，也便于日志和文件名使用。
    decree_id: str = Field(default_factory=lambda: uuid4().hex)
    raw_message: str = Field(min_length=1)
    title: str = Field(min_length=1)
    note: str = Field(min_length=1)
    status: DecreeStatus = Field(default=DecreeStatus.RECEIVED)
    extracted_paths: list[str] = Field(default_factory=list)
    extracted_metadata: dict[str, str] = Field(default_factory=dict)
    created_at: datetime = Field(default_factory=utc_now)
    updated_at: datetime = Field(default_factory=utc_now)

    @field_validator("raw_message", "title", "note", mode="before")
    @classmethod
    def normalize_required_fields(cls, value: object, info: ValidationInfo) -> object:
        """统一清理旨意实体中的必填文本字段。"""

        return normalize_required_text(value, info.field_name)

    @field_validator("extracted_metadata", mode="before")
    @classmethod
    def normalize_metadata(cls, value: object) -> object:
        """允许直接构造 Decree 时也得到同样的元数据归一化行为。"""

        return normalize_string_mapping(value)

    @model_validator(mode="after")
    def validate_timestamps(self) -> "Decree":
        """校验时间顺序并规范化路径列表。"""

        self.extracted_paths = _dedupe_strings(self.extracted_paths)
        if self.updated_at < self.created_at:
            raise ValueError("updated_at cannot be earlier than created_at")
        return self

    @classmethod
    def from_sanitized(
        cls,
        sanitized: SanitizedDecree,
        status: DecreeStatus = DecreeStatus.RECEIVED,
    ) -> "Decree":
        """由清洗结果直接构造 Decree。

        这样入口层不需要关心字段逐个映射，能减少后续阶段的重复样板代码。
        """

        timestamp = utc_now()
        return cls(
            raw_message=sanitized.raw_message,
            title=sanitized.title,
            note=sanitized.note,
            status=status,
            extracted_paths=sanitized.extracted_paths,
            extracted_metadata=sanitized.extracted_metadata,
            created_at=timestamp,
            updated_at=timestamp,
        )


class StateChange(BaseModel):
    """一次合法状态迁移的记录。

    注意 actor 现在只允许 AgentRole，明确排除 arq 这类系统端点，
    从类型层面保证“状态迁移的责任主体必须是一个角色”。
    """

    model_config = ConfigDict(extra="forbid")

    decree_id: str = Field(min_length=1)
    from_status: DecreeStatus
    to_status: DecreeStatus
    actor: AgentRole
    reason: str | None = None
    changed_at: datetime = Field(default_factory=utc_now)

    @model_validator(mode="after")
    def validate_transition(self) -> "StateChange":
        """禁止记录无意义的原地状态变更。"""

        if self.from_status == self.to_status:
            raise ValueError("State changes must move to a different status")
        return self


__all__ = [
    "AgentRole",
    "CommunicationEndpoint",
    "Decree",
    "DecreeStatus",
    "SanitizedDecree",
    "StateChange",
    "SystemEndpoint",
    "utc_now",
]