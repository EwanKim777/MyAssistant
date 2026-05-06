from __future__ import annotations

from typing import Any


def normalize_required_text(value: Any, field_name: str) -> Any:
    """规范化必填文本字段。

    这里统一做两件事：
    1. 去掉前后空白，避免“只含空格”的字符串绕过 min_length 校验。
    2. 保持对非字符串类型的宽容，让 Pydantic 继续负责类型错误提示。
    """

    if not isinstance(value, str):
        return value

    normalized = value.strip()
    if not normalized:
        raise ValueError(f"{field_name} cannot be blank")
    return normalized


def normalize_optional_text(value: Any, field_name: str) -> Any:
    """规范化可选文本字段。

    对可空字段只在值实际存在时做 strip 与空白拒绝，
    这样既允许 None，又能阻止 "   " 这类无意义输入进入领域层。
    """

    if value is None or not isinstance(value, str):
        return value

    normalized = value.strip()
    if not normalized:
        raise ValueError(f"{field_name} cannot be blank")
    return normalized


def normalize_string_mapping(value: Any) -> Any:
    """规范化字符串字典。

    当前策略偏向宽松：
    - key/value 两端空白会被移除。
    - 规范化后为空的条目会被丢弃。
    - 非字符串键值保留给 Pydantic 做后续类型校验。
    """

    if not isinstance(value, dict):
        return value

    normalized: dict[Any, Any] = {}
    for raw_key, raw_value in value.items():
        if not isinstance(raw_key, str) or not isinstance(raw_value, str):
            normalized[raw_key] = raw_value
            continue

        key = raw_key.strip()
        mapped_value = raw_value.strip()
        if key and mapped_value:
            normalized[key] = mapped_value

    return normalized