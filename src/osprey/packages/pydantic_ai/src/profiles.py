# osprey: flavor=python
# osprey: namespace=pydantic_ai
# osprey: module=Profiles
"""pydantic_ai.profiles: what a model supports and how its API is spoken.

Port of pydantic_ai/profiles/__init__.py, profiles/openai.py, profiles/deepseek.py,
profiles/moonshotai.py and profiles/zai.py (2.46.0). `ModelProfile` is a dataclass in
CPython; here it is a JSON-valued map keyed by the dataclass field names, so
`OpenAIModelProfile(openai_chat_supports_max_completion_tokens=False)` is
spelled `openai_model_profile_with({"openai_chat_supports_max_completion_tokens": JsonBool(False)})`
and `merge_profile` is the dict spread CPython performs.
"""

from pydantic_ai import JsonUtil as J

__all__ = [
    "ModelProfile", "model_profile", "merge_profile", "profile_bool", "profile_text",
    "openai_model_profile", "openai_model_profile_with", "deepseek_model_profile", "ollama_model_profile",
    "moonshotai_model_profile", "moonshotai_provider_profile", "zai_model_profile", "zai_provider_profile",
    "thinking_levels", "thinking_setting",
]

type ModelProfile = dict[str, Json]
"""A model profile keyed as CPython's `ModelProfile` dataclass fields."""

# The `ModelProfile` field names the provider tables key on, the DeepSeek
# reasoner's model name, and the member carrying its reasoning.
SUPPORTS_JSON_SCHEMA_OUTPUT = "supports_json_schema_output"
SUPPORTS_JSON_OBJECT_OUTPUT = "supports_json_object_output"
SUPPORTS_THINKING = "supports_thinking"
THINKING_ALWAYS_ENABLED = "thinking_always_enabled"
IGNORE_STREAMED_LEADING_WHITESPACE = "ignore_streamed_leading_whitespace"
OPENAI_SUPPORTS_TOOL_CHOICE_REQUIRED = "openai_supports_tool_choice_required"
JSON_SCHEMA_TRANSFORMER = "json_schema_transformer"
OPENAI_CHAT_THINKING_FIELD = "openai_chat_thinking_field"
OPENAI_CHAT_SEND_BACK_THINKING_PARTS = "openai_chat_send_back_thinking_parts"
ZAI_SUPPORTS_REASONING_EFFORT = "zai_supports_reasoning_effort"
ZAI_REASONING_EFFORT_MAPPING = "zai_reasoning_effort_mapping"
DEEPSEEK_REASONER = "deepseek-reasoner"
REASONING_CONTENT = "reasoning_content"


def model_profile():
    """`ModelProfile()`: the dataclass defaults every model shares.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    profile = Profiles.model_profile()
    print(f"{len(mapKeys(profile))} {Profiles.profile_bool(profile, "supports_tools", False)} {Profiles.profile_bool(profile, "supports_thinking", True)} {Profiles.profile_text(profile, "json_schema_transformer", "none")}")
    ```
    ```output
    20 true false none
    ```
    """
    return {
        "supports_tools": JsonBool(True),
        SUPPORTS_JSON_SCHEMA_OUTPUT: JsonBool(False),
        SUPPORTS_JSON_OBJECT_OUTPUT: JsonBool(False),
        "supports_image_output": JsonBool(False),
        SUPPORTS_THINKING: JsonBool(False),
        THINKING_ALWAYS_ENABLED: JsonBool(False),
        IGNORE_STREAMED_LEADING_WHITESPACE: JsonBool(False),
        "openai_supports_strict_tool_definition": JsonBool(True),
        "openai_supports_sampling_settings": JsonBool(True),
        OPENAI_SUPPORTS_TOOL_CHOICE_REQUIRED: JsonBool(True),
        "openai_chat_supports_max_completion_tokens": JsonBool(True),
        JSON_SCHEMA_TRANSFORMER: JsonString(""),
        "openai_system_prompt_role": JsonString(""),
        OPENAI_CHAT_THINKING_FIELD: JsonString(""),
        OPENAI_CHAT_SEND_BACK_THINKING_PARTS: JsonString(""),
        "openai_supports_forced_tool_choice_with_thinking": JsonBool(True),
        "openai_reasoning_enabled_by_default": JsonBool(False),
        ZAI_SUPPORTS_REASONING_EFFORT: JsonBool(False),
        ZAI_REASONING_EFFORT_MAPPING: JsonObject([]),
        "zai_thinking_body": JsonBool(False),
    }


def merge_profile(base, overrides):
    """`merge_profile(base, overrides)`: the overrides' keys replace the base's.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    base = Profiles.openai_model_profile("gpt-4o")
    merged = Profiles.merge_profile(base, {"supports_tools": JsonBool(False), "openai_system_prompt_role": JsonString("developer")})
    print(f"{Profiles.profile_bool(merged, "supports_tools", True)} {Profiles.profile_text(merged, "openai_system_prompt_role", "")} {Profiles.profile_text(merged, "json_schema_transformer", "")}")
    ```
    ```output
    false developer openai
    ```
    """
    return mapMerge(base, overrides)


def profile_setting(profile, key):
    """The value under `key`, JSON null when absent."""
    return unwrap_or(mapGet(profile, key), JsonNull())


def profile_bool(profile, key, fallback) -> bool:
    """The boolean under `key`, `fallback` when absent.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    profile = {"supports_thinking": JsonBool(True), "json_schema_transformer": JsonString("openai")}
    print(f"{Profiles.profile_bool(profile, "supports_thinking", False)} {Profiles.profile_bool(profile, "thinking_always_enabled", False)} {Profiles.profile_bool(profile, "json_schema_transformer", True)}")
    ```
    ```output
    true false true
    ```
    """
    return unwrap_or(jsonBool(profile_setting(profile, key)), fallback)


def profile_text(profile, key, fallback) -> str:
    """The string under `key`, `fallback` when absent or empty.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    profile = {"openai_system_prompt_role": JsonString("user"), "openai_chat_thinking_field": JsonString("")}
    print(f"{Profiles.profile_text(profile, "openai_system_prompt_role", "system")}|{Profiles.profile_text(profile, "openai_chat_thinking_field", "none")}|{Profiles.profile_text(profile, "openai_reasoning_effort", "none")}")
    ```
    ```output
    user|none|none
    ```
    """
    text = unwrap_or(jsonText(profile_setting(profile, key)), fallback)
    return fallback if text == "" else text


def openai_model_profile(model_name):
    """`openai_model_profile(model_name)`: the OpenAI profile of a model name.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    reasoner = Profiles.openai_model_profile("o1-mini")
    chat = Profiles.openai_model_profile("gpt-4o")
    print(f"{Profiles.profile_bool(reasoner, "supports_thinking", False)} {Profiles.profile_text(reasoner, "openai_system_prompt_role", "")} {Profiles.profile_bool(chat, "supports_thinking", True)} {Profiles.profile_bool(chat, "openai_supports_sampling_settings", False)}")
    ```
    ```output
    true user false true
    ```
    """
    reasoning = startsWith(model_name, "o1") or startsWith(model_name, "o3") or startsWith(model_name, "o4") or startsWith(model_name, "gpt-5")
    return merge_profile(model_profile(), {
        JSON_SCHEMA_TRANSFORMER: JsonString("openai"),
        SUPPORTS_JSON_SCHEMA_OUTPUT: JsonBool(True),
        SUPPORTS_JSON_OBJECT_OUTPUT: JsonBool(True),
        SUPPORTS_THINKING: JsonBool(reasoning),
        "openai_supports_sampling_settings": JsonBool(not reasoning),
        "openai_system_prompt_role": JsonString("user" if startsWith(model_name, "o1-mini") else ""),
    })


def openai_model_profile_with(overrides):
    """`OpenAIModelProfile(**overrides)` merged over the shared defaults.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    profile = Profiles.openai_model_profile_with({"openai_chat_supports_max_completion_tokens": JsonBool(False), "openai_system_prompt_role": JsonString("developer")})
    print(f"{Profiles.profile_bool(profile, "openai_chat_supports_max_completion_tokens", True)} {Profiles.profile_text(profile, "openai_system_prompt_role", "")} {Profiles.profile_bool(profile, "supports_tools", False)}")
    ```
    ```output
    false developer true
    ```
    """
    return merge_profile(model_profile(), overrides)


def deepseek_model_profile(model_name):
    """`DeepSeekProvider.model_profile(model_name)`: DeepSeek's chat API quirks.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    reasoner = Profiles.deepseek_model_profile("deepseek-reasoner")
    chat = Profiles.deepseek_model_profile("deepseek-chat")
    print(f"{Profiles.profile_bool(reasoner, "thinking_always_enabled", False)} {Profiles.profile_text(reasoner, "openai_chat_thinking_field", "")} {Profiles.profile_bool(chat, "supports_thinking", True)} {Profiles.profile_bool(chat, "openai_supports_tool_choice_required", False)}")
    ```
    ```output
    true reasoning_content false true
    ```
    """
    is_r1 = model_name == "r1" or startsWith(model_name, "deepseek-r1") or model_name == DEEPSEEK_REASONER
    is_v4 = startsWith(model_name, "deepseek-v4-")
    return merge_profile(model_profile(), {
        JSON_SCHEMA_TRANSFORMER: JsonString("openai"),
        IGNORE_STREAMED_LEADING_WHITESPACE: JsonBool(is_r1),
        SUPPORTS_THINKING: JsonBool(is_r1 or is_v4),
        THINKING_ALWAYS_ENABLED: JsonBool(is_r1),
        SUPPORTS_JSON_OBJECT_OUTPUT: JsonBool(True),
        OPENAI_CHAT_THINKING_FIELD: JsonString(REASONING_CONTENT),
        OPENAI_CHAT_SEND_BACK_THINKING_PARTS: JsonString("field"),
        OPENAI_SUPPORTS_TOOL_CHOICE_REQUIRED: JsonBool(model_name != DEEPSEEK_REASONER),
        "openai_supports_forced_tool_choice_with_thinking": JsonBool(not is_v4),
        "openai_reasoning_enabled_by_default": JsonBool(is_v4 or model_name == DEEPSEEK_REASONER),
    })


def ollama_model_profile(_model_name):
    """`OllamaProvider.model_profile(model_name)`: the overrides Ollama needs.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    profile = Profiles.ollama_model_profile("llama3")
    print(f"{Profiles.profile_bool(profile, "supports_json_schema_output", False)} {Profiles.profile_bool(profile, "openai_supports_strict_tool_definition", True)} {Profiles.profile_text(profile, "openai_chat_thinking_field", "")}")
    ```
    ```output
    true false reasoning
    ```
    """
    return merge_profile(model_profile(), {
        SUPPORTS_JSON_SCHEMA_OUTPUT: JsonBool(True),
        SUPPORTS_JSON_OBJECT_OUTPUT: JsonBool(True),
        "openai_supports_strict_tool_definition": JsonBool(False),
        OPENAI_CHAT_THINKING_FIELD: JsonString("reasoning"),
    })


KIMI_REASONING_PREFIXES = ["kimi-k2.5", "kimi-k2.6", "kimi-k2.7", "kimi-k2-thinking", "kimi-k3", "kimi-thinking"]
"""The Kimi model-name prefixes that reason and emit `reasoning_content`."""


def kimi_reasoning(model_name):
    """Whether a Kimi model name is one of the reasoning prefixes."""
    lowered = toLowerCase(model_name)
    return len(filterList(KIMI_REASONING_PREFIXES, lambda prefix: startsWith(lowered, prefix))) > 0


def moonshotai_model_profile(model_name):
    """`moonshotai_model_profile(model_name)`: the Kimi model-name profile, before the provider's overrides.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    kimi = Profiles.moonshotai_model_profile("kimi-k2.5")
    older = Profiles.moonshotai_model_profile("moonshot-v1-8k")
    print(f"{Profiles.profile_bool(kimi, "supports_thinking", False)} {Profiles.profile_bool(older, "supports_thinking", True)} {Profiles.profile_bool(older, "ignore_streamed_leading_whitespace", False)}")
    ```
    ```output
    true false true
    ```
    """
    return merge_profile(model_profile(), {
        IGNORE_STREAMED_LEADING_WHITESPACE: JsonBool(True),
        SUPPORTS_THINKING: JsonBool(kimi_reasoning(model_name)),
    })


def moonshotai_provider_profile(model_name):
    """`MoonshotAIProvider.model_profile(model_name)`: the OpenAI-compatible base, the Kimi profile, then
    the endpoint's overrides — no `tool_choice='required'`, `reasoning_content` sent back as a field, and
    reasoning always on, so a `thinking` of `false` omits `reasoning_effort` instead of sending `'none'`.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    kimi = Profiles.moonshotai_provider_profile("kimi-k3")
    print(f"{Profiles.profile_text(kimi, "json_schema_transformer", "")} {Profiles.profile_bool(kimi, "openai_supports_tool_choice_required", True)} {Profiles.profile_text(kimi, "openai_chat_thinking_field", "")} {Profiles.profile_bool(kimi, "thinking_always_enabled", False)}")
    ```
    ```output
    openai false reasoning_content true
    ```
    """
    return merge_profile(moonshotai_model_profile(model_name), {
        JSON_SCHEMA_TRANSFORMER: JsonString("openai"),
        SUPPORTS_JSON_OBJECT_OUTPUT: JsonBool(True),
        OPENAI_SUPPORTS_TOOL_CHOICE_REQUIRED: JsonBool(False),
        OPENAI_CHAT_THINKING_FIELD: JsonString(REASONING_CONTENT),
        OPENAI_CHAT_SEND_BACK_THINKING_PARTS: JsonString("field"),
        THINKING_ALWAYS_ENABLED: JsonBool(kimi_reasoning(model_name)),
    })


GLM_THINKING_PREFIXES = ["glm-5", "glm-4.7", "glm-4.6", "glm-4.5"]
"""The GLM model-name prefixes that think; GLM-5.2 and GLM-5.3 additionally take an effort level."""


def glm_thinking(model_name):
    lowered = toLowerCase(model_name)
    return len(filterList(GLM_THINKING_PREFIXES, lambda prefix: startsWith(lowered, prefix))) > 0


def glm_53(model_name):
    return startsWith(toLowerCase(model_name), "glm-5.3")


def glm_effort(model_name):
    lowered = toLowerCase(model_name)
    return glm_53(model_name) or startsWith(lowered, "glm-5.2")


def zai_reasoning_effort_mapping():
    """`_GLM_5_3_REASONING_EFFORT_MAPPING` made total: GLM-5.3 takes only `low`, `high` and `max`, so every
    unified level names the wire level it becomes."""
    return JsonObject([
        JsonMember("minimal", JsonString("low")),
        JsonMember("low", JsonString("low")),
        JsonMember("medium", JsonString("high")),
        JsonMember("high", JsonString("high")),
        JsonMember("xhigh", JsonString("max")),
    ])


def zai_model_profile(model_name):
    """`zai_model_profile(model_name)`: the GLM model-name profile (the shared defaults for a name that is not a thinking GLM).

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Profiles

    glm = Profiles.zai_model_profile("glm-5.3")
    older = Profiles.zai_model_profile("glm-3-turbo")
    print(f"{Profiles.profile_bool(glm, "thinking_always_enabled", False)} {Profiles.profile_bool(glm, "zai_supports_reasoning_effort", False)} {JsonUtil.encode(unwrap_or(mapGet(glm, "zai_reasoning_effort_mapping"), JsonNull()))} {Profiles.profile_bool(older, "supports_thinking", True)}")
    ```
    ```output
    true true {"minimal":"low","low":"low","medium":"high","high":"high","xhigh":"max"} false
    ```
    """
    if not glm_thinking(model_name):
        return model_profile()
    else:
        overrides = {
            SUPPORTS_THINKING: JsonBool(True),
            THINKING_ALWAYS_ENABLED: JsonBool(glm_53(model_name)),
            ZAI_SUPPORTS_REASONING_EFFORT: JsonBool(glm_effort(model_name)),
        }
        with_mapping = mapSet(overrides, ZAI_REASONING_EFFORT_MAPPING, zai_reasoning_effort_mapping()) if glm_53(model_name) else overrides
        return merge_profile(model_profile(), with_mapping)


def zai_provider_profile(model_name):
    """`ZaiProvider.model_profile(model_name)`: the OpenAI-compatible base, the GLM profile, then the
    endpoint's overrides. `zai_thinking_body` (not upstream: the port has one model class where upstream
    has `ZaiModel`) marks Z.AI's request shape, where thinking travels as `extra_body`'s `thinking` object
    rather than the OpenAI `reasoning_effort` parameter.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    glm = Profiles.zai_provider_profile("glm-5.3")
    print(f"{Profiles.profile_text(glm, "json_schema_transformer", "")} {Profiles.profile_text(glm, "openai_chat_thinking_field", "")} {Profiles.profile_bool(glm, "zai_thinking_body", False)} {Profiles.profile_bool(glm, "thinking_always_enabled", False)}")
    ```
    ```output
    openai reasoning_content true true
    ```
    """
    return merge_profile(zai_model_profile(model_name), {
        JSON_SCHEMA_TRANSFORMER: JsonString("openai"),
        SUPPORTS_JSON_OBJECT_OUTPUT: JsonBool(True),
        OPENAI_CHAT_THINKING_FIELD: JsonString(REASONING_CONTENT),
        OPENAI_CHAT_SEND_BACK_THINKING_PARTS: JsonString("field"),
        "zai_thinking_body": JsonBool(True),
    })


EFFORT_LEVELS = ["minimal", "low", "medium", "high", "xhigh"]
"""CPython's `ThinkingLevel` strings, in order."""


def thinking_levels(profile, provider_kind) -> list[str]:
    """Not upstream (an Osprey addition): the effort choices a person may pick for this model, as text, in
    order — `[]` when the model does not think or always thinks with no choice of level. Kimi reasoning
    models are never off; GLM-5.3 takes its mapped `low`, `high`, `max`; GLM-5.2 every level with `off`;
    older thinking GLM only `off` and `on`; DeepSeek v4 `off`, `on` and every level upstream forwards.

    # Examples
    ```osprey
    from pydantic_ai import Profiles

    glm = Profiles.zai_provider_profile("glm-5.2")
    kimi = Profiles.moonshotai_provider_profile("kimi-k3")
    gpt = Profiles.openai_model_profile("gpt-5")
    plain = Profiles.openai_model_profile("gpt-4o")
    print(f"{join(Profiles.thinking_levels(glm, "zai"), ",")}|{join(Profiles.thinking_levels(kimi, "moonshotai"), ",")}|{join(Profiles.thinking_levels(gpt, "openai"), ",")}|{len(Profiles.thinking_levels(plain, "openai"))}")
    ```
    ```output
    off,minimal,low,medium,high,xhigh|minimal,low,medium,high|off,minimal,low,medium,high,xhigh|0
    ```
    """
    supports = profile_bool(profile, SUPPORTS_THINKING, False)
    always = profile_bool(profile, THINKING_ALWAYS_ENABLED, False)
    if not supports and not always:
        return []
    elif provider_kind == "moonshotai":
        return ["minimal", "low", "medium", "high"]
    elif provider_kind == "zai":
        return zai_thinking_levels(profile)
    elif provider_kind == "deepseek":
        if always:
            return []
        else:
            return listConcat(["off", "on"], EFFORT_LEVELS)
    else:
        if always:
            return []
        else:
            return listPrepend(EFFORT_LEVELS, "off")


def zai_thinking_levels(profile):
    if not profile_bool(profile, ZAI_SUPPORTS_REASONING_EFFORT, False):
        return ["off", "on"]
    else:
        mapping = effort_map(profile)
        if len(mapKeys(mapping)) == 0:
            return listPrepend(EFFORT_LEVELS, "off")
        else:
            return distinct(mapList(EFFORT_LEVELS, lambda level: mapped_effort(mapping, level)))


def effort_map(profile):
    """`zai_reasoning_effort_mapping` as a text map."""
    raw = unwrap_or(mapGet(profile, ZAI_REASONING_EFFORT_MAPPING), JsonNull())
    table = J.to_map(raw)
    return foldList(mapKeys(table), {}, lambda acc, key: mapSet(acc, key, J.text_at(raw, key, "")))


def mapped_effort(mapping, level):
    """The wire effort a unified level maps to; the level itself when the map has none (upstream's forward)."""
    return unwrap_or(mapGet(mapping, level), level)


def distinct(levels) -> list[str]:
    """A list's first occurrences, in order."""
    return foldList(levels, [], lambda acc, level: distinct_step(acc, level))


def distinct_step(acc, level):
    if listContains(acc, level):
        return acc
    else:
        return listAppend(acc, level)


def thinking_setting(level):
    """Not upstream (an Osprey addition): the JSON `thinking` value a picked level text spells — `off` and
    `on` are the booleans, `max` is GLM-5.3's mapped `xhigh`, a level is itself, anything else null.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Profiles

    print(f"{JsonUtil.encode(Profiles.thinking_setting("off"))} {JsonUtil.encode(Profiles.thinking_setting("on"))} {JsonUtil.encode(Profiles.thinking_setting("max"))} {JsonUtil.encode(Profiles.thinking_setting("low"))} {JsonUtil.encode(Profiles.thinking_setting("turbo"))}")
    ```
    ```output
    false true "xhigh" "low" null
    ```
    """
    if level == "off":
        return JsonBool(False)
    elif level == "on":
        return JsonBool(True)
    elif level == "max":
        return JsonString("xhigh")
    elif listContains(EFFORT_LEVELS, level):
        return JsonString(level)
    else:
        return JsonNull()
