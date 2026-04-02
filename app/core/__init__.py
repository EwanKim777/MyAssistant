"""阶段02核心领域模块导出。

该文件只做统一导出，方便外层模块从 app.core 直接拿到常用类型和函数，
避免在早期阶段形成过长的导入链。
"""

from app.core.models import AgentRole, CommunicationEndpoint, Decree, DecreeStatus, SanitizedDecree, StateChange, SystemEndpoint
from app.core.permissions import PermissionDecision, PermissionDeniedError
from app.core.state_machine import InvalidStateTransitionError, can_transition, transition_decree

__all__ = [
    "AgentRole",
    "CommunicationEndpoint",
    "Decree",
    "DecreeStatus",
    "InvalidStateTransitionError",
    "PermissionDecision",
    "PermissionDeniedError",
    "SanitizedDecree",
    "StateChange",
    "SystemEndpoint",
    "can_transition",
    "transition_decree",
]