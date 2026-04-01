from __future__ import annotations

from dataclasses import dataclass

from app.core.models import AgentRole, CommunicationEndpoint, SystemEndpoint


"""阶段02权限矩阵。

这里的核心设计点是：
1. 发送方和接收方统一建模为 CommunicationEndpoint
2. 真正的角色使用 AgentRole
3. 基础设施端点使用 SystemEndpoint

这样既能保留 README 中“太子 -> arq”的规则，
也不会把 arq 误当成一个真正的 Agent 角色。
"""


COMMUNICATION_MATRIX: dict[CommunicationEndpoint, frozenset[CommunicationEndpoint]] = {
    AgentRole.EMPEROR: frozenset(
        {
            AgentRole.CROWN_PRINCE,
            AgentRole.CONSORT,
            AgentRole.CABINET,
        }
    ),
    AgentRole.CROWN_PRINCE: frozenset(
        {
            AgentRole.EMPEROR,
            AgentRole.CONSORT,
            SystemEndpoint.ARQ,
        }
    ),
    AgentRole.CONSORT: frozenset({AgentRole.EMPEROR}),
    AgentRole.CABINET: frozenset(
        {
            AgentRole.EMPEROR,
            AgentRole.DEPARTMENT,
            AgentRole.HERALD,
        }
    ),
    AgentRole.DEPARTMENT: frozenset(
        {
            AgentRole.CABINET,
            AgentRole.HERALD,
        }
    ),
    AgentRole.HERALD: frozenset({AgentRole.EMPEROR}),
    # arq 作为系统端点只接收，不主动向外通信，因此发送权限为空集。
    SystemEndpoint.ARQ: frozenset(),
}


@dataclass(frozen=True, slots=True)
class PermissionDecision:
    """一次通信权限判定结果。"""

    sender: CommunicationEndpoint
    recipient: CommunicationEndpoint
    allowed: bool
    reason: str


class PermissionDeniedError(PermissionError):
    """权限校验失败时抛出的统一异常。"""

    def __init__(self, decision: PermissionDecision):
        self.decision = decision
        super().__init__(decision.reason)


def allowed_recipients(sender: CommunicationEndpoint) -> frozenset[CommunicationEndpoint]:
    """返回指定发送端点可通信的所有接收端点。"""

    return COMMUNICATION_MATRIX[sender]


def evaluate_communication(
    sender: CommunicationEndpoint,
    recipient: CommunicationEndpoint,
) -> PermissionDecision:
    """根据白名单矩阵判断一条通信是否允许。"""

    if sender == recipient:
        return PermissionDecision(
            sender=sender,
            recipient=recipient,
            allowed=False,
            reason=f"{sender.value} cannot communicate with itself in the stage-02 matrix",
        )

    recipients = allowed_recipients(sender)
    if recipient in recipients:
        return PermissionDecision(
            sender=sender,
            recipient=recipient,
            allowed=True,
            reason=f"{sender.value} can communicate with {recipient.value}",
        )

    return PermissionDecision(
        sender=sender,
        recipient=recipient,
        allowed=False,
        reason=f"{sender.value} cannot communicate with {recipient.value}",
    )


def can_send(sender: CommunicationEndpoint, recipient: CommunicationEndpoint) -> bool:
    """返回布尔值形式的权限判定，适合轻量检查场景。"""

    return evaluate_communication(sender, recipient).allowed


def ensure_can_send(sender: CommunicationEndpoint, recipient: CommunicationEndpoint) -> PermissionDecision:
    """在不允许通信时直接抛异常，适合命令式调用链使用。"""

    decision = evaluate_communication(sender, recipient)
    if not decision.allowed:
        raise PermissionDeniedError(decision)
    return decision


__all__ = [
    "COMMUNICATION_MATRIX",
    "PermissionDecision",
    "PermissionDeniedError",
    "allowed_recipients",
    "can_send",
    "ensure_can_send",
    "evaluate_communication",
]