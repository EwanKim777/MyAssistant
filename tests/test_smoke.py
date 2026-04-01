from __future__ import annotations

from app.main import create_app


def test_create_app_still_builds() -> None:
    # 这个 smoke test 用来确保领域层重构没有反向破坏阶段01入口。
    app = create_app()

    assert app.title == "MyAssistant"