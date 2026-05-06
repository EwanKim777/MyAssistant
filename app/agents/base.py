from __future__ import annotations

from abc import ABC, abstractmethod
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from app.core.models import AgentRole, CommunicationEndpoint
from app.core.permissions import PermissionDecision, evaluate_communication


@dataclass(frozen=True, slots=True)
class AgentIdentity:
	"""Agent 的最小身份对象。

	阶段02只保留角色、名称和工作区标识三个最小字段，
	避免在还没有进入阶段03之前就把执行器、模型、工具挂载等细节塞进来。
	"""

	role: AgentRole
	name: str
	workspace: Path | None = None

	def __post_init__(self) -> None:
		# dataclass 不会自动校验枚举类型，因此这里显式拒绝 SystemEndpoint。
		if not isinstance(self.role, AgentRole):
			raise ValueError("Agent identity role must be an AgentRole")

		normalized_name = self.name.strip()
		if not normalized_name:
			raise ValueError("Agent name cannot be empty")

		# frozen dataclass 允许通过 object.__setattr__ 做一次性归一化。
		object.__setattr__(self, "name", normalized_name)


class AgentError(RuntimeError):
    """阶段02中所有 Agent 级异常的共同基类。"""


class AgentPermissionError(AgentError):
    """Agent 在尝试越权通信时抛出的异常。"""

    def __init__(self, decision: PermissionDecision):
        self.decision = decision
        super().__init__(decision.reason)


class BaseAgent(ABC):
    """阶段02最小 Agent 抽象基类。

    这里刻意不引入任何 LLM、工具、消息总线或状态持久化接口，
    只保留身份和权限校验这两个真正属于阶段02的核心能力。
    """

    def __init__(self, identity: AgentIdentity):
        self._identity = identity

    @property
    def identity(self) -> AgentIdentity:
        """返回当前 Agent 的身份信息。"""

        return self._identity

    @property
    def role(self) -> AgentRole:
        """返回当前 Agent 的角色枚举。"""

        return self.identity.role

    @property
    def name(self) -> str:
        """返回当前 Agent 的展示名称。"""

        return self.identity.name

    @property
    def workspace(self) -> Path | None:
        """返回当前 Agent 关联的工作区路径。"""

        return self.identity.workspace

    def can_send_to(self, recipient: CommunicationEndpoint) -> bool:
        """判断当前 Agent 是否可以向指定端点发送消息。"""

        return evaluate_communication(self.role, recipient).allowed

    def require_can_send_to(self, recipient: CommunicationEndpoint) -> PermissionDecision:
        """强制校验通信权限，不允许时抛出 AgentPermissionError。"""

        decision = evaluate_communication(self.role, recipient)
        if not decision.allowed:
            raise AgentPermissionError(decision)
        return decision

    @abstractmethod
    async def handle(self, payload: Any) -> Any:
        """子类需要实现的最小处理入口。"""

        raise NotImplementedError


__all__ = [
    "AgentError",
    "AgentIdentity",
    "AgentPermissionError",
    "BaseAgent",
]
