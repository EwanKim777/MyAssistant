from __future__ import annotations

import logging
from contextlib import asynccontextmanager
from pathlib import Path

from fastapi import FastAPI

from app.config import Settings, get_settings
from app.gateway.handlers import build_default_ingress_service
from app.gateway.routes import router as gateway_router


def configure_logging(log_level: str) -> None:
    """配置应用的标准日志输出格式。

    当前阶段只使用 Python 标准库 logging，保证最小可运行；
    等后续接入观测能力时，再扩展结构化日志或 tracing。
    """

    logging.basicConfig(
        level=getattr(logging, log_level.upper(), logging.INFO),
        format="%(asctime)s %(levelname)s [%(name)s] %(message)s",
    )


def ensure_runtime_directories(settings: Settings) -> list[str]:
    """按配置创建运行时目录，并返回创建检查过的路径列表。"""

    created_paths: list[str] = []

    for directory in settings.runtime_directories:
        path = Path(directory)
        path.mkdir(parents=True, exist_ok=True)
        created_paths.append(str(path))

    return created_paths


@asynccontextmanager
async def lifespan(app: FastAPI):
    """FastAPI 生命周期钩子。

    启动时完成日志初始化和目录准备，并把关键配置挂到 app.state，
    便于后续阶段在不重新读取环境变量的情况下直接复用。
    """

    settings = get_settings()
    configure_logging(settings.log_level)

    created_paths = ensure_runtime_directories(settings)
    logger = logging.getLogger("myassistant.bootstrap")
    logger.info(
        "Application bootstrapped in %s on %s:%s",
        settings.environment,
        settings.host,
        settings.port,
    )
    logger.info("Runtime directories ready: %s", ", ".join(created_paths))

    app.state.settings = settings
    app.state.created_paths = created_paths
    yield


def create_app() -> FastAPI:
    """创建 FastAPI 应用实例。

    阶段01/02只暴露根路由和健康检查路由，用于验证启动和配置读取是否正常。
    """

    settings = get_settings()
    app = FastAPI(title=settings.app_name, lifespan=lifespan)
    app.state.ingress_service = build_default_ingress_service()
    app.include_router(gateway_router)

    @app.get("/")
    async def root() -> dict[str, str]:
        """返回最小运行态信息，便于人工快速确认服务已启动。"""

        return {
            "name": settings.app_name,
            "environment": settings.environment,
            "status": "running",
        }

    @app.get("/health")
    async def health() -> dict[str, str | int]:
        """返回用于探活的健康检查结果。"""

        return {
            "status": "ok",
            "app_name": settings.app_name,
            "environment": settings.environment,
            "host": settings.host,
            "port": settings.port,
        }

    return app


# 模块级 app 变量供 uvicorn 直接导入使用。
app = create_app()