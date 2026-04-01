from __future__ import annotations

from functools import lru_cache
from pathlib import Path

from pydantic import AliasChoices, Field
from pydantic_settings import BaseSettings, SettingsConfigDict


BASE_DIR = Path(__file__).resolve().parent.parent


class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8", extra="ignore")

    app_name: str = Field(default="MyAssistant", validation_alias=AliasChoices("APP_NAME"))
    environment: str = Field(default="development", validation_alias=AliasChoices("APP_ENVIRONMENT", "ENVIRONMENT"))
    host: str = Field(default="0.0.0.0", validation_alias=AliasChoices("FASTAPI_HOST", "HOST"))
    port: int = Field(default=8000, validation_alias=AliasChoices("FASTAPI_PORT", "PORT"))
    log_level: str = Field(default="INFO", validation_alias=AliasChoices("LOG_LEVEL"))
    data_dir: Path = Field(default=BASE_DIR / "data", validation_alias=AliasChoices("DATA_DIR"))
    workspace_root: Path = Field(
        default=BASE_DIR / "data" / "workspaces",
        validation_alias=AliasChoices("WORKSPACE_ROOT"),
    )
    decrees_dir: Path = Field(
        default=BASE_DIR / "data" / "decrees",
        validation_alias=AliasChoices("DECREES_DIR"),
    )
    project_path: Path = Field(default=BASE_DIR / "workspace", validation_alias=AliasChoices("PROJECT_PATH"))

    @property
    def runtime_directories(self) -> tuple[Path, ...]:
        return (
            self.data_dir,
            self.workspace_root,
            self.decrees_dir,
            self.project_path,
        )


@lru_cache(maxsize=1)
def get_settings() -> Settings:
    return Settings()