from __future__ import annotations

import pytest
from pydantic import ValidationError

from app.core.models import AgentRole, Decree, DecreeStatus, SanitizedDecree, StateChange, SystemEndpoint


def test_sanitized_decree_deduplicates_paths() -> None:
    # 验证清洗结果模型会在落库前自动去重并清理空白路径。
    sanitized = SanitizedDecree(
        raw_message="请帮我处理登录模块",
        title="登录模块重构",
        note="重构现有登录模块",
        cleaned_text="登录模块重构",
        extracted_paths=["C:\\Users\\code\\main.py", "C:\\Users\\code\\main.py", "  "],
    )

    assert sanitized.extracted_paths == ["C:\\Users\\code\\main.py"]


def test_sanitized_decree_trims_required_fields_and_metadata() -> None:
    # 阶段02.5开始，领域模型会在 strip 后拒绝空白，并统一整理元数据键值。
    sanitized = SanitizedDecree(
        raw_message="  请帮我处理登录模块  ",
        title=" 登录模块重构 ",
        note=" 重构现有登录模块 ",
        cleaned_text=" 登录模块重构 ",
        extracted_metadata={" priority ": " urgent ", "owner": "   "},
    )

    assert sanitized.raw_message == "请帮我处理登录模块"
    assert sanitized.title == "登录模块重构"
    assert sanitized.note == "重构现有登录模块"
    assert sanitized.cleaned_text == "登录模块重构"
    assert sanitized.extracted_metadata == {"priority": "urgent"}


def test_sanitized_decree_rejects_blank_required_fields_after_strip() -> None:
    # 只含空白的字段不应该在 strip 后继续进入领域层。
    with pytest.raises(ValidationError):
        SanitizedDecree(
            raw_message="   ",
            title="登录模块重构",
            note="重构现有登录模块",
            cleaned_text="登录模块重构",
        )


def test_decree_from_sanitized_populates_domain_fields() -> None:
    # 验证 SanitizedDecree 到 Decree 的映射不会丢字段，并会附带时间戳与默认状态。
    sanitized = SanitizedDecree(
        raw_message="请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
        title="登录模块重构",
        note="重构现有登录模块",
        cleaned_text="登录模块重构",
        extracted_paths=["C:\\Users\\code\\main.py"],
        extracted_metadata={"priority": "urgent"},
    )

    decree = Decree.from_sanitized(sanitized)

    assert decree.status is DecreeStatus.RECEIVED
    assert decree.title == "登录模块重构"
    assert decree.note == "重构现有登录模块"
    assert decree.extracted_metadata == {"priority": "urgent"}
    assert decree.updated_at == decree.created_at
    assert decree.created_at.tzinfo is not None


def test_state_change_rejects_noop_transition() -> None:
    # 同一状态到同一状态的“迁移”没有业务意义，必须直接拒绝。
    with pytest.raises(ValidationError):
        StateChange(
            decree_id="decree-1",
            from_status=DecreeStatus.RECEIVED,
            to_status=DecreeStatus.RECEIVED,
            actor=AgentRole.EMPEROR,
        )


def test_state_change_rejects_system_endpoint_as_actor() -> None:
    # actor 现在只允许真正的 AgentRole，系统端点不能作为状态变更责任主体。
    with pytest.raises(ValidationError):
        StateChange(
            decree_id="decree-2",
            from_status=DecreeStatus.RECEIVED,
            to_status=DecreeStatus.DRAFTING,
            actor=SystemEndpoint.ARQ,
        )