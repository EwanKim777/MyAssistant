from __future__ import annotations

import logging
from contextlib import asynccontextmanager
from pathlib import Path

from fastapi import FastAPI

from app.config import Settings, get_settings


def configure_logging(log_level: str) -> None:
    logging.basicConfig(
        level=getattr(logging, log_level.upper(), logging.INFO),
        format="%(asctime)s %(levelname)s [%(name)s] %(message)s",
    )


def ensure_runtime_directories(settings: Settings) -> list[str]:
    created_paths: list[str] = []

    for directory in settings.runtime_directories:
        path = Path(directory)
        path.mkdir(parents=True, exist_ok=True)
        created_paths.append(str(path))

    return created_paths


@asynccontextmanager
async def lifespan(app: FastAPI):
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
    settings = get_settings()
    app = FastAPI(title=settings.app_name, lifespan=lifespan)

    @app.get("/")
    async def root() -> dict[str, str]:
        return {
            "name": settings.app_name,
            "environment": settings.environment,
            "status": "running",
        }

    @app.get("/health")
    async def health() -> dict[str, str | int]:
        return {
            "status": "ok",
            "app_name": settings.app_name,
            "environment": settings.environment,
            "host": settings.host,
            "port": settings.port,
        }

    return app


app = create_app()