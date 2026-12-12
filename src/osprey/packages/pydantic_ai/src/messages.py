# osprey: flavor=python
# osprey: namespace=pydantic_ai
# osprey: module=Messages
"""pydantic_ai.messages: the parts of a request and of a response, the two
message kinds, the streaming events and the JSON wire form.

Port of pydantic_ai/messages.py (2.46.0). The dataclasses become three sum
types: `ModelRequestPart` (SystemPromptPart, UserPromptPart, ToolReturnPart,
RetryPromptPart, InstructionPart), `ModelResponsePart` (TextPart, ThinkingPart,
ToolCallPart) and `ModelMessage`, which wraps the `ModelRequest` and
`ModelResponse` records as `Request(request=)` / `Response(response=)` where
CPython's history list holds either directly. Optional
CPython fields are spelled as empty strings (`instructions`, `tool_name`,
`finish_reason`, `provider_response_id`); timestamps, file content, retries
of structured output and the native-tool parts are not ported. The methods
become functions: `ModelResponse.text` is `text`, `ToolCallPart.args_as_dict`
is `args_as_dict`, `RetryPromptPart.model_response` is `retry_model_response`,
and `ModelMessagesTypeAdapter.dump_python(mode="json")` / `validate_python`
are `dump_messages` / `validate_messages`, reading and writing the same
`kind`/`part_kind` discriminated objects.
"""
from pydantic_ai import JsonUtil as J
from pydantic_ai import Usage

__all__ = [
    "ModelRequestPart", "ModelResponsePart", "ModelRequest", "ModelResponse", "ModelMessage", "ModelResponsePartDelta", "ModelResponseStreamEvent",
    "of_request", "of_response", "responses", "requests", "dump_request", "dump_response",
    "model_response", "model_request", "text", "tool_calls", "has_tool_calls", "args_as_dict", "args_as_json_str",
    "retry_model_response", "tool_call_id_of", "tool_name_of", "dump_messages", "validate_messages",
    "dump_message", "validate_message", "is_response", "is_request", "request_parts", "response_parts",
    "generate_tool_call_id", "part_text", "is_text", "is_tool_call", "collect", "map_indexed",
]

TOOL_CALL_ID = "tool_call_id"
"""The JSON member carrying the id of the tool call a part belongs to."""


def map_indexed(xs, read):
    """`xs` rebuilt with its indices: element `i` of the result is `read(i)`.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    def show():
        print(f"{toString(Messages.map_indexed(["a", "b", "c"], lambda i: i * 10))}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [0, 10, 20]
    ```
    """
    return toList(map(range(len(xs)), read))


@union
class ModelRequestPart:
    """A part of a `ModelRequest`: what the program sends the model."""
    class SystemPromptPart:
        """A system prompt."""
        content: str
    class UserPromptPart:
        """The user's text."""
        content: str
    class ToolReturnPart:
        """What a tool returned for the call `tool_call_id`."""
        tool_name: str
        content: str
        tool_call_id: str
    class RetryPromptPart:
        """Feedback asking the model to try again; `tool_name` is empty for a plain validation retry."""
        content: str
        tool_name: str
        tool_call_id: str
    class InstructionPart:
        """An instruction the agent adds to every request."""
        content: str


@union
class ModelResponsePart:
    """A part of a `ModelResponse`: what the model answered."""
    class TextPart:
        """Plain text."""
        content: str
    class ThinkingPart:
        """The model's reasoning text."""
        content: str
    class ToolCallPart:
        """A request to call `tool_name` with the JSON-object text `args`."""
        tool_name: str
        args: str
        tool_call_id: str


class ModelRequest:
    """A request to the model; `instructions` is empty when none are given."""
    parts: list[ModelRequestPart]
    instructions: str


class ModelResponse:
    """A response from the model."""
    parts: list[ModelResponsePart]
    usage: Usage.RequestUsage
    model_name: str
    provider_name: str
    provider_response_id: str
    finish_reason: str


@union
class ModelMessage:
    """One message of a conversation: CPython's `ModelRequest | ModelResponse`."""
    class Request:
        """A `ModelRequest` in the history."""
        request: ModelRequest
    class Response:
        """A `ModelResponse` in the history."""
        response: ModelResponse


@union
class ModelResponsePartDelta:
    """A streamed change to a response part."""
    class TextPartDelta:
        """More text for a `TextPart`."""
        content_delta: str
    class ThinkingPartDelta:
        """More text for a `ThinkingPart`."""
        content_delta: str
    class ToolCallPartDelta:
        """More of a `ToolCallPart`."""
        tool_name_delta: str
        args_delta: str
        tool_call_id: str


@union
class ModelResponseStreamEvent:
    """An event of a streamed response."""
    class PartStartEvent:
        """A new part at `index`, with whatever content it opened with."""
        index: int
        part: ModelResponsePart
    class PartDeltaEvent:
        """A change to the part at `index`."""
        index: int
        delta: ModelResponsePartDelta
    class PartEndEvent:
        """The part at `index` is complete."""
        index: int
        part: ModelResponsePart
    class FinalResultEvent:
        """The response holds the run's final result."""
        tool_name: str
        tool_call_id: str


def model_request(parts):
    """`ModelRequest(parts=parts)`: no instructions.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    request = Messages.model_request([Messages.SystemPromptPart(content="be brief"), Messages.UserPromptPart(content="hello")])
    briefed = Messages.ModelRequest(parts=request.parts, instructions="cite sources")
    print(f"{len(request.parts)} [{request.instructions}] [{briefed.instructions}]")
    ```
    ```output
    2 [] [cite sources]
    ```
    """
    return ModelRequest(parts=parts, instructions="")


def model_response(parts, model_name):
    """`ModelResponse(parts=parts, model_name=model_name)`: zero usage, no provider details.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    response = Messages.model_response([Messages.TextPart(content="hi")], "gpt-4o")
    print(f"{response.model_name} [{response.provider_name}] [{response.provider_response_id}] [{response.finish_reason}] {response.usage.input_tokens} {len(Messages.tool_calls(response))}")
    ```
    ```output
    gpt-4o [] [] [] 0 0
    ```
    """
    return ModelResponse(parts=parts, usage=Usage.request_usage(), model_name=model_name, provider_name="", provider_response_id="", finish_reason="")


def generate_tool_call_id(n) -> str:
    """A tool call id for the n-th generated call (CPython draws a random one).

    # Examples
    ```osprey
    from pydantic_ai import Messages

    print(f"{Messages.generate_tool_call_id(0)} {Messages.generate_tool_call_id(7)}")
    ```
    ```output
    pyd_ai_0 pyd_ai_7
    ```
    """
    return f"pyd_ai_{n}"


def of_request(request) -> ModelMessage:
    """A `ModelRequest` as a history message.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    message = Messages.of_request(Messages.model_request([Messages.UserPromptPart(content="hello")]))
    print(f"{Messages.is_request(message)} {len(Messages.request_parts(message))} {Messages.is_response(message)}")
    ```
    ```output
    true 1 false
    ```
    """
    return Request(request=request)


def of_response(response) -> ModelMessage:
    """A `ModelResponse` as a history message.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    message = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    print(f"{Messages.is_response(message)} {Messages.part_text(unwrap_or(listGet(Messages.response_parts(message), 0), Messages.TextPart(content="")))} {Messages.is_request(message)}")
    ```
    ```output
    true hi false
    ```
    """
    return Response(response=response)


def is_response(message) -> bool:
    """Whether a history message is a `ModelResponse`.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    request = Messages.of_request(Messages.model_request([]))
    answer = Messages.of_response(Messages.model_response([], "m"))
    print(f"{Messages.is_response(request)} {Messages.is_response(answer)}")
    ```
    ```output
    false true
    ```
    """
    match message:
        case Request():
            return False
        case Response():
            return True


def is_request(message) -> bool:
    """Whether a history message is a `ModelRequest`.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    request = Messages.of_request(Messages.model_request([]))
    answer = Messages.of_response(Messages.model_response([], "m"))
    print(f"{Messages.is_request(request)} {Messages.is_request(answer)}")
    ```
    ```output
    true false
    ```
    """
    return not is_response(message)


def request_parts(message) -> list[ModelRequestPart]:
    """The parts of a request, `[]` for a response.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    request = Messages.of_request(Messages.model_request([Messages.UserPromptPart(content="hello"), Messages.ToolReturnPart(tool_name="f", content="3", tool_call_id="c")]))
    answer = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    print(f"{len(Messages.request_parts(request))} {len(Messages.request_parts(answer))}")
    ```
    ```output
    2 0
    ```
    """
    match message:
        case Request(request=request):
            return request.parts
        case Response():
            return []


def response_parts(message) -> list[ModelResponsePart]:
    """The parts of a response, `[]` for a request.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    request = Messages.of_request(Messages.model_request([Messages.UserPromptPart(content="hello")]))
    answer = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    print(f"{Messages.part_text(unwrap_or(listGet(Messages.response_parts(answer), 0), Messages.TextPart(content="")))} {len(Messages.response_parts(request))}")
    ```
    ```output
    hi 0
    ```
    """
    match message:
        case Request():
            return []
        case Response(response=response):
            return response.parts


def picked_messages(messages, step):
    """The history messages `step` keeps, in order."""
    return foldList(messages, [], lambda acc, m: step(acc, m))


def responses(messages) -> list[ModelResponse]:
    """Every `ModelResponse` in the history, in order.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    history = [Messages.of_request(Messages.model_request([])), Messages.of_response(Messages.model_response([Messages.TextPart(content="first")], "a")), Messages.of_response(Messages.model_response([Messages.TextPart(content="second")], "b"))]
    picked = Messages.responses(history)
    print(f"{len(picked)} {Messages.text(unwrap_or(listGet(picked, 1), Messages.model_response([], "none")))}")
    ```
    ```output
    2 second
    ```
    """
    return picked_messages(messages, response_step)


def response_step(acc, message):
    match message:
        case Request():
            return acc
        case Response(response=response):
            return listAppend(acc, response)


def requests(messages) -> list[ModelRequest]:
    """Every `ModelRequest` in the history, in order.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    history = [Messages.of_request(Messages.ModelRequest(parts=[], instructions="be brief")), Messages.of_response(Messages.model_response([], "a")), Messages.of_request(Messages.model_request([]))]
    picked = Messages.requests(history)
    print(f"{len(picked)} [{unwrap_or(listGet(picked, 0), Messages.model_request([])).instructions}] {len(Messages.responses(history))}")
    ```
    ```output
    2 [be brief] 1
    ```
    """
    return picked_messages(messages, request_step)


def request_step(acc, message):
    match message:
        case Request(request=request):
            return listAppend(acc, request)
        case Response():
            return acc


def part_text(part) -> str:
    """A text part's content; empty for any other part.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    print(f"[{Messages.part_text(Messages.TextPart(content="hi"))}][{Messages.part_text(Messages.ThinkingPart(content="hm"))}][{Messages.part_text(Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c"))}]")
    ```
    ```output
    [hi][][]
    ```
    """
    match part:
        case TextPart(content=content):
            return content
        case _:
            return ""


def is_text(part) -> bool:
    """Whether a response part is a `TextPart`.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    parts = [Messages.TextPart(content="hi"), Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c")]
    print(f"{toString(mapList(parts, lambda p: Messages.is_text(p)))}")
    ```
    ```output
    [true, false]
    ```
    """
    match part:
        case TextPart():
            return True
        case _:
            return False


def is_tool_call(part) -> bool:
    """Whether a response part is a `ToolCallPart`.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    parts = [Messages.TextPart(content="hi"), Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c")]
    print(f"{toString(mapList(parts, lambda p: Messages.is_tool_call(p)))}")
    ```
    ```output
    [false, true]
    ```
    """
    match part:
        case ToolCallPart():
            return True
        case _:
            return False


class TextFold:
    """Accumulator of `text`: the closed text groups, the open group and whether one is open."""
    texts: list[str]
    current: str
    open: bool


def text_step(acc, part):
    if is_text(part):
        return TextFold(texts=acc.texts, current=acc.current + part_text(part), open=True)
    elif acc.open:
        return TextFold(texts=listAppend(acc.texts, acc.current), current="", open=False)
    else:
        return acc


def text(response) -> str:
    """`ModelResponse.text`: adjacent text parts joined, separated groups split by a blank line; empty when there is no text.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    joined = Messages.model_response([Messages.TextPart(content="a"), Messages.TextPart(content="b")], "m")
    split = Messages.model_response([Messages.TextPart(content="first"), Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c"), Messages.TextPart(content="second")], "m")
    thinking = Messages.model_response([Messages.ThinkingPart(content="hm")], "m")
    print(f"[{Messages.text(joined)}]|[{Messages.text(thinking)}]|{Messages.text(split)}|end")
    ```
    ```output
    [ab]|[]|first

    second|end
    ```
    """
    folded = foldList(response.parts, TextFold(texts=[], current="", open=False), text_step)
    groups = listAppend(folded.texts, folded.current) if folded.open else folded.texts
    return join(groups, "\n\n")


def tool_calls(response) -> list[ModelResponsePart]:
    """`ModelResponse.tool_calls`: the tool call parts in order.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    response = Messages.model_response([Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c1"), Messages.TextPart(content="calling"), Messages.ToolCallPart(tool_name="g", args="{}", tool_call_id="c2")], "m")
    print(f"{toString(mapList(Messages.tool_calls(response), lambda p: Messages.tool_name_of(p)))} {len(response.parts)}")
    ```
    ```output
    ["f", "g"] 3
    ```
    """
    return filterList(response.parts, is_tool_call)


def has_tool_calls(response) -> bool:
    """`ModelResponse.tool_calls` is non-empty.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    plain = Messages.model_response([Messages.TextPart(content="hi")], "m")
    calling = Messages.model_response([Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c")], "m")
    print(f"{Messages.has_tool_calls(plain)} {Messages.has_tool_calls(calling)}")
    ```
    ```output
    false true
    ```
    """
    return len(tool_calls(response)) > 0


def tool_field(part, want_id):
    """A `ToolCallPart`'s name or id; empty for any other part."""
    match part:
        case ToolCallPart(tool_name=tool_name, tool_call_id=tool_call_id):
            return tool_call_id if want_id else tool_name
        case _:
            return ""


def tool_name_of(part) -> str:
    """`ToolCallPart.tool_name`; empty for any other part.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    call = Messages.ToolCallPart(tool_name="get_weather", args="{}", tool_call_id="c1")
    print(f"{Messages.tool_name_of(call)} [{Messages.tool_name_of(Messages.TextPart(content="hi"))}]")
    ```
    ```output
    get_weather []
    ```
    """
    return tool_field(part, False)


def tool_call_id_of(part) -> str:
    """`ToolCallPart.tool_call_id`; empty for any other part.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    call = Messages.ToolCallPart(tool_name="get_weather", args="{}", tool_call_id="call_1")
    print(f"{Messages.tool_call_id_of(call)} [{Messages.tool_call_id_of(Messages.ThinkingPart(content="hm"))}]")
    ```
    ```output
    call_1 []
    ```
    """
    return tool_field(part, True)


def args_text(part):
    match part:
        case ToolCallPart(args=args):
            return args
        case _:
            return ""


def args_as_dict(part) -> dict[str, Json]:
    """`ToolCallPart.args_as_dict()`: the arguments; `{}` when empty and `{'INVALID_JSON': args}` when not a JSON object.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    call = Messages.ToolCallPart(tool_name="f", args='{"b": 2, "a": 1}', tool_call_id="c")
    invalid = Messages.ToolCallPart(tool_name="f", args="[1]", tool_call_id="c")
    empty = Messages.ToolCallPart(tool_name="f", args="", tool_call_id="c")
    print(f"{toString(listSort(mapKeys(Messages.args_as_dict(call))))}|{JsonUtil.encode(JsonUtil.of_map(Messages.args_as_dict(invalid)))}|{len(Messages.args_as_dict(empty))}")
    ```
    ```output
    ["a", "b"]|{"INVALID_JSON":"[1]"}|0
    ```
    """
    raw = args_text(part)
    if raw == "":
        return J.to_map(JsonNull())
    else:
        match J.decode(raw):
            case Success(value=value):
                return J.to_map(value) if has_object_shape(value) else {"INVALID_JSON": JsonString(raw)}
            case Failure:
                return {"INVALID_JSON": JsonString(raw)}


def args_as_json_str(part) -> str:
    """`ToolCallPart.args_as_json_str()`: the arguments as JSON object text, `{}` when empty.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    call = Messages.ToolCallPart(tool_name="f", args='{"b": 2, "a": 1}', tool_call_id="c")
    empty = Messages.ToolCallPart(tool_name="f", args="", tool_call_id="c")
    odd = Messages.ToolCallPart(tool_name="f", args="[1]", tool_call_id="c")
    print(f"{Messages.args_as_json_str(call)}|{Messages.args_as_json_str(empty)}|{Messages.args_as_json_str(odd)}")
    ```
    ```output
    {"b": 2, "a": 1}|{}|{"INVALID_JSON":"[1]"}
    ```
    """
    raw = args_text(part)
    return J.encode(J.of_map(args_as_dict(part))) if raw == "" or not is_object_text(raw) else raw


def is_object_text(raw):
    match J.decode(raw):
        case Success(value=value):
            return has_object_shape(value)
        case Failure:
            return False


def has_object_shape(value):
    """Whether a decoded JSON value is an object, the empty one included."""
    return len(J.members_of(value)) > 0 or J.encode(value) == "{}"


def retry_model_response(part) -> str:
    """`RetryPromptPart.model_response()`: the text the model is shown.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    plain = Messages.RetryPromptPart(content="bad city", tool_name="", tool_call_id="c")
    tool = Messages.RetryPromptPart(content="bad city", tool_name="weather", tool_call_id="c")
    print(f"{Messages.retry_model_response(tool)}|{Messages.retry_model_response(plain)}|[{Messages.retry_model_response(Messages.UserPromptPart(content=""))}]")
    ```
    ```output
    bad city

    Fix the errors and try again.|Validation feedback:
    bad city

    Fix the errors and try again.|[]
    ```
    """
    match part:
        case RetryPromptPart(content=content, tool_name=tool_name):
            description = f"Validation feedback:\n{content}" if tool_name == "" else content
            return f"{description}\n\nFix the errors and try again."
        case _:
            return ""


# Wire form: ModelMessagesTypeAdapter.dump_python(messages, mode="json") / validate_python


def null_if_empty(value):
    """Optional CPython string fields ride the wire as `null` when empty."""
    return JsonNull() if value == "" else JsonString(value)


def part_json(members, kind):
    """A part's JSON form: its members closed by its `part_kind` tag."""
    return J.obj(listConcat(members, [J.member("part_kind", JsonString(kind))]))


def content_part(content, kind):
    """A part's JSON form when its content and its part_kind are all it has."""
    return part_json([J.member("content", JsonString(content))], kind)


def tool_part(kind, tool_name, middle_name, middle, tool_call_id):
    """A part's JSON form: its `tool_name`, its `middle_name` member and its `tool_call_id`."""
    return part_json([J.member("tool_name", JsonString(tool_name)), J.member(middle_name, JsonString(middle)), J.member(TOOL_CALL_ID, JsonString(tool_call_id))], kind)


def dump_request_part(part):
    """A request part in the `ModelMessagesTypeAdapter` JSON form."""
    match part:
        case SystemPromptPart(content=content): return content_part(content, "system-prompt")
        case UserPromptPart(content=content): return content_part(content, "user-prompt")
        case ToolReturnPart(tool_name=tool_name, content=content, tool_call_id=tool_call_id): return tool_part("tool-return", tool_name, "content", content, tool_call_id)
        case RetryPromptPart(content=content, tool_name=tool_name, tool_call_id=tool_call_id): return part_json([J.member("content", JsonString(content)), J.member("tool_name", null_if_empty(tool_name)), J.member(TOOL_CALL_ID, JsonString(tool_call_id))], "retry-prompt")
        case InstructionPart(content=content): return content_part(content, "instruction")


def dump_response_part(part):
    """A response part in the `ModelMessagesTypeAdapter` JSON form."""
    match part:
        case TextPart(content=content): return content_part(content, "text")
        case ThinkingPart(content=content): return content_part(content, "thinking")
        case ToolCallPart(tool_name=tool_name, args=args, tool_call_id=tool_call_id): return tool_part("tool-call", tool_name, "args", args, tool_call_id)


def dump_usage(usage):
    """A `Usage` in the `ModelMessagesTypeAdapter` JSON form."""
    token_members = [
        J.member("input_tokens", JsonInt(usage.input_tokens)), J.member("cache_write_tokens", JsonInt(usage.cache_write_tokens)),
        J.member("cache_read_tokens", JsonInt(usage.cache_read_tokens)), J.member("output_tokens", JsonInt(usage.output_tokens)),
        J.member("input_audio_tokens", JsonInt(usage.input_audio_tokens)), J.member("cache_audio_read_tokens", JsonInt(usage.cache_audio_read_tokens)),
        J.member("output_audio_tokens", JsonInt(usage.output_audio_tokens)),
    ]
    details = JsonObject(mapList(mapKeys(usage.details), lambda key: JsonMember(key, JsonInt(unwrap_or(mapGet(usage.details, key), 0)))))
    return J.obj(listAppend(token_members, J.member("details", details)))


def message_json(parts, dump_part, members):
    """A message's JSON form: its `parts` followed by its `members`."""
    return J.obj(listConcat([J.member("parts", JsonArray(mapList(parts, dump_part)))], members))


def dump_request(request) -> Json:
    """A `ModelRequest` in the `ModelMessagesTypeAdapter` JSON form.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    request = Messages.model_request([Messages.SystemPromptPart(content="sys"), Messages.UserPromptPart(content="hello")])
    print(f"{JsonUtil.encode(Messages.dump_request(request))}")
    ```
    ```output
    {"parts":[{"content":"sys","part_kind":"system-prompt"},{"content":"hello","part_kind":"user-prompt"}],"instructions":null,"kind":"request"}
    ```
    """
    return message_json(request.parts, dump_request_part, [J.member("instructions", null_if_empty(request.instructions)), J.member("kind", JsonString("request"))])


def dump_response(response) -> Json:
    """A `ModelResponse` in the `ModelMessagesTypeAdapter` JSON form.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    response = Messages.model_response([Messages.TextPart(content="hi"), Messages.ToolCallPart(tool_name="f", args="{}", tool_call_id="c")], "gpt-4o")
    print(f"{JsonUtil.encode(Messages.dump_response(response))}")
    ```
    ```output
    {"parts":[{"content":"hi","part_kind":"text"},{"tool_name":"f","args":"{}","tool_call_id":"c","part_kind":"tool-call"}],"usage":{"input_tokens":0,"cache_write_tokens":0,"cache_read_tokens":0,"output_tokens":0,"input_audio_tokens":0,"cache_audio_read_tokens":0,"output_audio_tokens":0,"details":{}},"model_name":"gpt-4o","kind":"response","provider_name":null,"provider_response_id":null,"finish_reason":null}
    ```
    """
    named = [J.member("usage", dump_usage(response.usage)), J.member("model_name", null_if_empty(response.model_name)), J.member("kind", JsonString("response"))]
    return message_json(response.parts, dump_response_part, listConcat(named, [J.member("provider_name", null_if_empty(response.provider_name)), J.member("provider_response_id", null_if_empty(response.provider_response_id)), J.member("finish_reason", null_if_empty(response.finish_reason))]))


def dump_message(message) -> Json:
    """One message in the `ModelMessagesTypeAdapter` JSON form.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    message = Messages.of_request(Messages.model_request([Messages.UserPromptPart(content="hello")]))
    answer = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    print(f"{JsonUtil.text_at(Messages.dump_message(message), "kind", "")} {JsonUtil.text_at(Messages.dump_message(answer), "kind", "")} {len(JsonUtil.list_at(Messages.dump_message(answer), "parts"))}")
    ```
    ```output
    request response 1
    ```
    """
    match message:
        case Request(request=request):
            return dump_request(request)
        case Response(response=response):
            return dump_response(response)


def dump_messages(messages) -> Json:
    """`ModelMessagesTypeAdapter.dump_python(messages, mode="json")` as a JSON array.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    message = Messages.of_request(Messages.model_request([Messages.UserPromptPart(content="hello")]))
    answer = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    dumped = JsonUtil.items_of(Messages.dump_messages([message, answer]))
    print(f"{len(dumped)} {JsonUtil.text_at(unwrap_or(listGet(dumped, 1), JsonNull()), "kind", "")}")
    ```
    ```output
    2 response
    ```
    """
    return JsonArray(mapList(messages, dump_message))


def validate_request_part(value):
    """A request part from its `ModelMessagesTypeAdapter` JSON form."""
    kind = field_at(value, "part_kind")
    content = field_at(value, "content")
    tool_call_id = field_at(value, TOOL_CALL_ID)
    if kind == "system-prompt": return Success(value=SystemPromptPart(content=content))
    elif kind == "user-prompt": return Success(value=UserPromptPart(content=content))
    elif kind == "tool-return": return Success(value=ToolReturnPart(tool_name=field_at(value, "tool_name"), content=object_text(value, "content"), tool_call_id=tool_call_id))
    elif kind == "retry-prompt": return Success(value=RetryPromptPart(content=content, tool_name=field_at(value, "tool_name"), tool_call_id=tool_call_id))
    elif kind == "instruction": return Success(value=InstructionPart(content=content))
    else: return Failure(error=f"unknown request part_kind: {kind}")


def content_text(value):
    """A tool return's content: text verbatim, any other JSON as its text."""
    match value:
        case JsonString(s):
            return s
        case JsonNull():
            return ""
        case _:
            return J.encode(value)


def field_at(value, key):
    """An optional string field of a JSON object, empty when absent."""
    return J.text_at(value, key, "")


def object_text(value, key):
    """A nested JSON object's text: verbatim when a string, its JSON text otherwise."""
    return content_text(J.object_at(value, key))


def validate_response_part(value):
    """A response part from its `ModelMessagesTypeAdapter` JSON form."""
    kind = field_at(value, "part_kind")
    content = field_at(value, "content")
    if kind == "text": return Success(value=TextPart(content=content))
    elif kind == "thinking": return Success(value=ThinkingPart(content=content))
    elif kind == "tool-call": return Success(value=ToolCallPart(tool_name=field_at(value, "tool_name"), args=object_text(value, "args"), tool_call_id=field_at(value, TOOL_CALL_ID)))
    else: return Failure(error=f"unknown response part_kind: {kind}")


def validate_usage(value) -> Usage.RequestUsage:
    details = J.to_map(J.object_at(value, "details"))
    return Usage.RequestUsage(
        input_tokens=J.int_at(value, "input_tokens", 0),
        cache_write_tokens=J.int_at(value, "cache_write_tokens", 0),
        cache_read_tokens=J.int_at(value, "cache_read_tokens", 0),
        output_tokens=J.int_at(value, "output_tokens", 0),
        input_audio_tokens=J.int_at(value, "input_audio_tokens", 0),
        cache_audio_read_tokens=J.int_at(value, "cache_audio_read_tokens", 0),
        output_audio_tokens=J.int_at(value, "output_audio_tokens", 0),
        details=foldList(mapKeys(details), {}, lambda acc, key: mapSet(acc, key, unwrap_or(jsonInt(unwrap_or(mapGet(details, key), JsonNull())), 0))),
    )


def collect(items, validate):
    """Every validated item in order, or the first error.

    # Examples
    ```osprey
    from pydantic_ai import Messages

    def positive(n):
        return Success(value=n) if n > 0 else Failure(error=f"not positive: {n}")

    print(f"{Messages.collect([1, 2], positive)}|{Messages.collect([1, -2, 3], positive)}")
    ```
    ```output
    Success([1, 2])|Failure(not positive: -2)
    ```
    """
    return foldList(items, Success(value=[]), lambda acc, item: collect_step(acc, validate(item)))


def collect_step(acc, r):
    match acc:
        case Success(value=items):
            match r:
                case Success(value=item):
                    return Success(value=listAppend(items, item))
                case Failure(error=message):
                    return Failure(error=message)
        case Failure(error=message):
            return Failure(error=message)


def validate_message(data) -> Result[ModelMessage, str]:
    """One message from its `ModelMessagesTypeAdapter` JSON form.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    answer = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    restored = Messages.validate_message(Messages.dump_message(answer))
    other = Messages.validate_message(unwrap_or(jsonDecode('{"kind":"other"}'), JsonNull()))
    print(f"{JsonUtil.rewrap(restored, lambda m: Messages.is_response(m))}|{JsonUtil.rewrap(other, lambda _m: "ok")}")
    ```
    ```output
    Success(true)|Failure(unknown message kind: other)
    ```
    """
    kind = J.text_at(data, "kind", "")
    if kind == "request":
        return J.rewrap(collect(J.list_at(data, "parts"), validate_request_part), lambda parts: Request(request=ModelRequest(parts=parts, instructions=J.text_at(data, "instructions", ""))))
    elif kind == "response":
        return J.rewrap(collect(J.list_at(data, "parts"), validate_response_part), lambda parts: Response(response=ModelResponse(parts=parts, usage=validate_usage(J.object_at(data, "usage")), model_name=J.text_at(data, "model_name", ""), provider_name=J.text_at(data, "provider_name", ""), provider_response_id=J.text_at(data, "provider_response_id", ""), finish_reason=J.text_at(data, "finish_reason", ""))))
    else:
        return Failure(error=f"unknown message kind: {kind}")


def validate_messages(value) -> Result[list[ModelMessage], str]:
    """`ModelMessagesTypeAdapter.validate_python(payload)` from a JSON array.

    # Examples
    ```osprey
    from pydantic_ai import JsonUtil
    from pydantic_ai import Messages

    message = Messages.of_request(Messages.model_request([Messages.UserPromptPart(content="hello")]))
    answer = Messages.of_response(Messages.model_response([Messages.TextPart(content="hi")], "m"))
    restored = Messages.validate_messages(Messages.dump_messages([message, answer]))
    odd = Messages.validate_messages(unwrap_or(jsonDecode("{}"), JsonNull()))
    print(f"{JsonUtil.rewrap(restored, lambda ms: len(ms))}|{JsonUtil.rewrap(odd, lambda ms: len(ms))}")
    ```
    ```output
    Success(2)|Failure(messages must be a JSON array)
    ```
    """
    match value:
        case JsonArray(items):
            return collect(items, validate_message)
        case _:
            return Failure(error="messages must be a JSON array")
