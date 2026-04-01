from __future__ import annotations

from functools import lru_cache
from pathlib import Path

from pydantic import AliasChoices, Field
from pydantic_settings import BaseSettings, SettingsConfigDict


# BASE_DIR 统一指向仓库根目录，便于后续所有相对路径配置都从同一个基准展开。
BASE_DIR = Path(__file__).resolve().parent.parent


class Settings(BaseSettings):
    """应用运行配置。

    阶段01/02只保留启动服务和核心领域模型所需的最小配置集，
    后续阶段如需增加 Redis、LLM、队列等配置，再在此基础上扩展。
    """

    # 允许从 .env 与环境变量读取配置，同时忽略未知字段，减少早期阶段的接入阻力。
    model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8", extra="ignore")

    # 应用基础信息与监听参数，兼容 README 中给出的多个环境变量别名。
    app_name: str = Field(default="MyAssistant", validation_alias=AliasChoices("APP_NAME"))
    environment: str = Field(default="development", validation_alias=AliasChoices("APP_ENVIRONMENT", "ENVIRONMENT"))
    host: str = Field(default="0.0.0.0", validation_alias=AliasChoices("FASTAPI_HOST", "HOST"))
    port: int = Field(default=8000, validation_alias=AliasChoices("FASTAPI_PORT", "PORT"))
    log_level: str = Field(default="INFO", validation_alias=AliasChoices("LOG_LEVEL"))

    # 运行时目录全部集中在这里定义，后续启动阶段统一创建，避免业务层自己拼路径。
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
        """返回启动时必须确保存在的目录集合。"""

        return (
            self.data_dir,
            self.workspace_root,
            self.decrees_dir,
            self.project_path,
        )


@lru_cache(maxsize=1)
def get_settings() -> Settings:
    """缓存 Settings 实例，避免同一次进程运行中重复解析环境变量。"""

    return Settings()