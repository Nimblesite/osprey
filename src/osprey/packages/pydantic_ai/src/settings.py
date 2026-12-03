# osprey: flavor=python
# osprey: namespace=pydantic_ai
# osprey: module=Settings
"""pydantic_ai.settings: the per-request model settings.

Port of pydantic_ai/settings.py (2.46.0). `ModelSettings` is a TypedDict in
CPython; here it is a JSON-valued map with the same keys (`max_tokens`,
`temperature`, `top_p`, `seed`, `stop_sequences`, `presence_penalty`,
`frequency_penalty`, `timeout`, `thinking`, `extra_body`...). A missing key is
CPython's `None`.
"""

from pydantic_ai import JsonUtil as J

__all__ = ["ModelSettings", "model_settings", "merge_model_settings", "setting_int", "setting_float", "setting_text", "has_setting"]

type ModelSettings = dict[str, Json]
"""Settings a model request honours, keyed as CPython's TypedDict."""


def model_settings():
    """`ModelSettings()`: no setting given.

    # Examples
    ```osprey
    from pydantic_ai import Settings

    settings = Settings.model_settings()
    print(f"{len(mapKeys(settings))} {Settings.has_setting(settings, "max_tokens")}")
    ```
    ```output
    0 false
    ```
    """
    empty: dict[str, Json] = {}
    return empty


def merge_model_settings(base, overrides):
    """`merge_model_settings`: `overrides` win over `base`, key by key.

    # Examples
    ```osprey
    from pydantic_ai import Settings

    merged = Settings.merge_model_settings({"max_tokens": JsonInt(10)}, {"max_tokens": JsonInt(5), "seed": JsonInt(7)})
    print(f"{mapGet(merged, "max_tokens")} {mapGet(merged, "seed")} {Settings.has_setting(merged, "temperature")}")
    ```
    ```output
    Success(JsonInt(5)) Success(JsonInt(7)) false
    ```
    """
    return mapMerge(base, overrides)


def has_setting(settings, key) -> bool:
    """Whether `key` was given.

    # Examples
    ```osprey
    from pydantic_ai import Settings

    settings = {"max_tokens": JsonInt(10), "thinking": JsonBool(False)}
    print(f"{Settings.has_setting(settings, "max_tokens")} {Settings.has_setting(settings, "thinking")} {Settings.has_setting(Settings.model_settings(), "temperature")}")
    ```
    ```output
    true true false
    ```
    """
    return mapContains(settings, key)


def setting(settings, key):
    """The value under `key`, JSON null when absent (CPython's `None`)."""
    return unwrap_or(mapGet(settings, key), JsonNull())


def setting_int(settings, key, fallback) -> int:
    """The integer setting under `key`, `fallback` when absent or not an integer.

    # Examples
    ```osprey
    from pydantic_ai import Settings

    settings = {"max_tokens": JsonInt(5), "temperature": JsonFloat(0.5)}
    print(f"{Settings.setting_int(settings, "max_tokens", 0)}|{Settings.setting_int(settings, "temperature", 0)}|{Settings.setting_int(settings, "seed", -1)}")
    ```
    ```output
    5|0|-1
    ```
    """
    return unwrap_or(jsonInt(setting(settings, key)), fallback)


def setting_float(settings, key, fallback) -> float:
    """The number setting under `key`, `fallback` when absent or not a number.

    # Examples
    ```osprey
    from pydantic_ai import Settings

    settings = {"temperature": JsonFloat(0.5), "max_tokens": JsonInt(10)}
    print(f"{Settings.setting_float(settings, "temperature", 1.0)} {Settings.setting_float(settings, "max_tokens", 1.0)} {Settings.setting_float(settings, "top_p", 1.0)} {Settings.setting_float(settings, "stop_sequences", 1.0)}")
    ```
    ```output
    0.5 10.0 1.0 1.0
    ```
    """
    return J.number(setting(settings, key), fallback)


def setting_text(settings, key, fallback) -> str:
    """The string setting under `key`, `fallback` when absent or not a string.

    # Examples
    ```osprey
    from pydantic_ai import Settings

    settings = {"openai_reasoning_effort": JsonString("low"), "seed": JsonInt(7)}
    print(f"{Settings.setting_text(settings, "openai_reasoning_effort", "none")}|{Settings.setting_text(settings, "seed", "none")}|{Settings.setting_text(settings, "model", "none")}")
    ```
    ```output
    low|none|none
    ```
    """
    return unwrap_or(jsonText(setting(settings, key)), fallback)
