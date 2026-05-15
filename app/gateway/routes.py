from __future__ import annotations

from fastapi import APIRouter, HTTPException, Request

from app.core.permissions import PermissionDeniedError
from app.gateway.handlers import IngressRequest, IngressResponse, IngressService, UnsupportedRecipientError


router = APIRouter(prefix="/api/v1/messages", tags=["gateway"])


def get_ingress_service(request: Request) -> IngressService:
    """从 app.state 中取出阶段03入口服务。"""

    service = getattr(request.app.state, "ingress_service", None)
    if service is None:
        raise RuntimeError("Ingress service has not been initialized")
    return service


@router.post("/ingress", response_model=IngressResponse)
async def ingress_message(
    payload: IngressRequest,
    request: Request,
) -> IngressResponse:
    """阶段03最小 HTTP 入口。

    当前只负责打通皇帝直连太子/妃子，以及太子 decree 入队三条路径。
    """

    service = get_ingress_service(request)

    try:
        return await service.handle_message(payload)
    except PermissionDeniedError as exc:
        raise HTTPException(status_code=403, detail=exc.decision.reason) from exc
    except UnsupportedRecipientError as exc:
        raise HTTPException(status_code=501, detail=str(exc)) from exc