from __future__ import annotations

import asyncio
import json
from types import SimpleNamespace
from typing import Any

import pytest
from fastapi import HTTPException

from app.agents.consort import ConsortAgent
from app.agents.crown_prince import CrownPrinceAgent
from app.gateway.handlers import InMemoryDecreeQueueAdapter, IngressRequest, IngressService
from app.gateway.routes import ingress_message
from app.main import create_app


class FakeCrownPrinceBackend:
    """测试用太子假后端。"""

    def __init__(self, result: Any):
        self._result = result

    async def classify_and_sanitize(self, *, system_prompt: str, user_message: str) -> Any:
        del system_prompt, user_message
        return self._result


class FakeConsortBackend:
    """测试用妃子假后端。"""

    def __init__(self, result: Any):
        self._result = result

    async def generate_reply(self, *, system_prompt: str, user_message: str) -> Any:
        del system_prompt, user_message
        return self._result


def build_test_context(*, crown_result: Any, consort_result: Any = None) -> tuple[object, object, InMemoryDecreeQueueAdapter]:
    # 用假的太子/妃子后端覆盖 app.state 中的默认服务，保证入口测试只关注路由契约。
    queue_adapter = InMemoryDecreeQueueAdapter()
    app = create_app()
    app.state.ingress_service = IngressService(
        crown_prince=CrownPrinceAgent(llm_backend=FakeCrownPrinceBackend(crown_result)),
        consort=ConsortAgent(llm_backend=FakeConsortBackend(consort_result or {"reply": "陛下若愿意，臣妾愿继续陪陛下说说。"})),
        queue_adapter=queue_adapter,
    )
    request = SimpleNamespace(app=app)
    return app, request, queue_adapter


class ASGIResponse:
    """最小 ASGI 响应对象，供入口层 HTTP 集成测试断言使用。"""

    def __init__(self, *, status_code: int, headers: dict[str, str], body: bytes):
        self.status_code = status_code
        self.headers = headers
        self.body = body

    def json(self) -> Any:
        return json.loads(self.body.decode("utf-8"))


async def post_json(app: Any, path: str, payload: dict[str, Any]) -> ASGIResponse:
    """使用原生 ASGI 协议对 FastAPI 路由发起一次 POST JSON 请求。"""

    request_body = json.dumps(payload).encode("utf-8")
    response_status = 500
    response_headers: dict[str, str] = {}
    response_body_parts: list[bytes] = []

    scope = {
        "type": "http",
        "asgi": {"version": "3.0"},
        "http_version": "1.1",
        "method": "POST",
        "scheme": "http",
        "path": path,
        "raw_path": path.encode("ascii"),
        "query_string": b"",
        "headers": [
            (b"host", b"testserver"),
            (b"content-type", b"application/json"),
            (b"content-length", str(len(request_body)).encode("ascii")),
        ],
        "client": ("127.0.0.1", 123),
        "server": ("testserver", 80),
    }

    receive_queue = [
        {
            "type": "http.request",
            "body": request_body,
            "more_body": False,
        }
    ]

    async def receive() -> dict[str, Any]:
        if receive_queue:
            return receive_queue.pop(0)
        return {"type": "http.disconnect"}

    async def send(message: dict[str, Any]) -> None:
        nonlocal response_status
        if message["type"] == "http.response.start":
            response_status = message["status"]
            response_headers.update(
                {
                    key.decode("latin-1"): value.decode("latin-1")
                    for key, value in message.get("headers", [])
                }
            )
            return

        if message["type"] == "http.response.body":
            response_body_parts.append(message.get("body", b""))

    await app(scope, receive, send)
    return ASGIResponse(
        status_code=response_status,
        headers=response_headers,
        body=b"".join(response_body_parts),
    )


def build_test_http_context(*, crown_result: Any, consort_result: Any = None) -> tuple[object, InMemoryDecreeQueueAdapter]:
    # 使用原生 ASGI 请求访问 FastAPI 路由，补足阶段03的接口级验收。
    app, _, queue_adapter = build_test_context(
        crown_result=crown_result,
        consort_result=consort_result,
    )
    return app, queue_adapter


def test_create_app_mounts_phase03_gateway_route() -> None:
    # 阶段03完成后，FastAPI 应用应当显式挂载最小入口路由。
    app = create_app()

    assert any(route.path == "/api/v1/messages/ingress" for route in app.routes)


def test_ingress_routes_crown_prince_chat_messages() -> None:
    # 皇帝直连太子的闲聊应直接返回 chat 文本，不触发入队。
    _, request, queue_adapter = build_test_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )

    payload = asyncio.run(
        ingress_message(
            payload=IngressRequest(
                sender="emperor",
                recipient="crown_prince",
                raw_message="今天你心情怎么样？",
            ),
            request=request,
        )
    )

    assert payload.route == "crown_prince_chat"
    assert payload.queued is False
    assert payload.decision_intent == "chat"
    assert payload.rendered_output == "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。"
    assert queue_adapter.items == ()


def test_ingress_routes_consort_chat_messages() -> None:
    # 皇帝直连妃子的闲聊应由妃子直接回复，不经过太子或队列。
    _, request, queue_adapter = build_test_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.5,
            "chat_reply": "父皇若有垂问，儿臣在此。",
            "sanitized_decree": None,
        },
        consort_result={
            "reply": "陛下若愿意，臣妾愿继续陪陛下说说。",
        },
    )

    payload = asyncio.run(
        ingress_message(
            payload=IngressRequest(
                sender="emperor",
                recipient="consort",
                raw_message="陪朕说说话",
            ),
            request=request,
        )
    )

    assert payload.route == "consort_chat"
    assert payload.queued is False
    assert payload.rendered_output == "陛下若愿意，臣妾愿继续陪陛下说说。"
    assert queue_adapter.items == ()


def test_ingress_enqueues_decrees_from_crown_prince() -> None:
    # 当太子判断为 decree 时，入口层应转换为 Decree 并写入内存队列适配器。
    _, request, queue_adapter = build_test_context(
        crown_result={
            "intent": "decree",
            "confidence": 0.96,
            "chat_reply": "父皇所命，儿臣已将要务整理如下。",
            "decree_text": "请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。",
            "sanitized_decree": {
                "raw_message": "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
                "title": "登录模块重构",
                "note": "重构现有登录模块",
                "cleaned_text": "登录模块重构",
                "extracted_paths": ["C:\\Users\\code\\main.py"],
                "extracted_metadata": {"priority": "urgent"},
            },
        }
    )

    payload = asyncio.run(
        ingress_message(
            payload=IngressRequest(
                sender="emperor",
                recipient="crown_prince",
                raw_message="请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
            ),
            request=request,
        )
    )

    assert payload.route == "crown_prince_decree"
    assert payload.queued is True
    assert payload.decision_intent == "decree"
    assert payload.decree is not None
    assert payload.decree.status == "received"
    assert payload.queue_record is not None
    assert payload.queue_record.decree.title == "登录模块重构"
    assert len(queue_adapter.items) == 1


def test_ingress_rejects_unauthorized_paths() -> None:
    # 越权通信在入口层应直接得到 403，而不是进入任何业务处理。
    _, request, _ = build_test_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )

    with pytest.raises(HTTPException) as exc_info:
        asyncio.run(
            ingress_message(
                payload=IngressRequest(
                    sender="crown_prince",
                    recipient="consort",
                    raw_message="去陪父皇说说话",
                ),
                request=request,
            )
        )

    assert exc_info.value.status_code == 403
    assert "cannot communicate" in exc_info.value.detail


def test_http_ingress_routes_crown_prince_chat_messages() -> None:
    # 真实 HTTP 请求应当返回太子闲聊路径的响应模型。
    app, queue_adapter = build_test_http_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )

    response = asyncio.run(
        post_json(
            app,
            "/api/v1/messages/ingress",
            {
            "sender": "emperor",
            "recipient": "crown_prince",
            "raw_message": "今天你心情怎么样？",
            },
        )
    )

    payload = response.json()
    assert response.status_code == 200
    assert payload["route"] == "crown_prince_chat"
    assert payload["recipient"] == "crown_prince"
    assert payload["queued"] is False
    assert payload["decision_intent"] == "chat"
    assert payload["rendered_output"] == "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。"
    assert payload["decree"] is None
    assert payload["queue_record"] is None
    assert queue_adapter.items == ()


def test_http_ingress_routes_consort_chat_messages() -> None:
    # 真实 HTTP 请求应当能把皇帝闲聊路由到妃子并直接返回文本。
    app, queue_adapter = build_test_http_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.5,
            "chat_reply": "父皇若有垂问，儿臣在此。",
            "sanitized_decree": None,
        },
        consort_result={
            "reply": "陛下若愿意，臣妾愿继续陪陛下说说。",
        },
    )

    response = asyncio.run(
        post_json(
            app,
            "/api/v1/messages/ingress",
            {
            "sender": "emperor",
            "recipient": "consort",
            "raw_message": "陪朕说说话",
            },
        )
    )

    payload = response.json()
    assert response.status_code == 200
    assert payload["route"] == "consort_chat"
    assert payload["recipient"] == "consort"
    assert payload["queued"] is False
    assert payload["decision_intent"] is None
    assert payload["rendered_output"] == "陛下若愿意，臣妾愿继续陪陛下说说。"
    assert payload["decree"] is None
    assert payload["queue_record"] is None
    assert queue_adapter.items == ()


def test_http_ingress_enqueues_decrees_from_crown_prince() -> None:
    # 真实 HTTP 请求走 decree 路径时，应返回入队记录并保留结构化 decree。
    app, queue_adapter = build_test_http_context(
        crown_result={
            "intent": "decree",
            "confidence": 0.96,
            "chat_reply": "父皇所命，儿臣已将要务整理如下。",
            "decree_text": "请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。",
            "sanitized_decree": {
                "raw_message": "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
                "title": "登录模块重构",
                "note": "重构现有登录模块",
                "cleaned_text": "登录模块重构",
                "extracted_paths": ["C:\\Users\\code\\main.py"],
                "extracted_metadata": {"priority": "urgent"},
            },
        }
    )

    response = asyncio.run(
        post_json(
            app,
            "/api/v1/messages/ingress",
            {
            "sender": "emperor",
            "recipient": "crown_prince",
            "raw_message": "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
            },
        )
    )

    payload = response.json()
    assert response.status_code == 200
    assert payload["route"] == "crown_prince_decree"
    assert payload["recipient"] == "crown_prince"
    assert payload["queued"] is True
    assert payload["decision_intent"] == "decree"
    assert payload["rendered_output"] == "<chat>父皇所命，儿臣已将要务整理如下。</chat>\n<decree>请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。</decree>"
    assert payload["decree"]["title"] == "登录模块重构"
    assert payload["decree"]["status"] == "received"
    assert payload["queue_record"]["decree"]["title"] == "登录模块重构"
    assert len(queue_adapter.items) == 1


def test_http_ingress_rejects_unauthorized_paths() -> None:
    # 越权通信应通过 HTTP 层返回 403，而不是泄漏服务层异常。
    app, _ = build_test_http_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )

    response = asyncio.run(
        post_json(
            app,
            "/api/v1/messages/ingress",
            {
            "sender": "crown_prince",
            "recipient": "consort",
            "raw_message": "去陪父皇说说话",
            },
        )
    )

    assert response.status_code == 403
    assert "cannot communicate" in response.json()["detail"]


def test_http_ingress_returns_501_for_unimplemented_recipient() -> None:
    # 当前阶段只实现太子/妃子接收消息，其余允许但未实现的接收方应返回 501。
    app, _ = build_test_http_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )

    response = asyncio.run(
        post_json(
            app,
            "/api/v1/messages/ingress",
            {
            "sender": "emperor",
            "recipient": "cabinet",
            "raw_message": "把此事转给内阁拟票。",
            },
        )
    )

    assert response.status_code == 501
    assert "phase-03 gateway" in response.json()["detail"]


def test_http_ingress_rejects_blank_messages() -> None:
    # 只包含空白的请求应在请求模型层直接被拒绝。
    app, _ = build_test_http_context(
        crown_result={
            "intent": "chat",
            "confidence": 0.88,
            "chat_reply": "父皇今日所问，儿臣一切安稳。若父皇愿意，儿臣可继续陪父皇说说。",
            "sanitized_decree": None,
        }
    )

    response = asyncio.run(
        post_json(
            app,
            "/api/v1/messages/ingress",
            {
            "sender": "emperor",
            "recipient": "crown_prince",
            "raw_message": "   ",
            },
        )
    )

    assert response.status_code == 422
    assert any(error["loc"][-1] == "raw_message" for error in response.json()["detail"])
