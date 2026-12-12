# osprey: flavor=python
# osprey: namespace=pydantic_ai
# osprey: module=Providers
"""pydantic_ai.providers: where a model's HTTP API lives and how it is called.

Port of pydantic_ai/providers/openai.py, providers/ollama.py and
providers/deepseek.py (2.46.0). CPython wraps an `AsyncOpenAI` client; here
a `Provider` carries the base URL, the API key and a `post` function that
performs one HTTP POST and answers the status and body. `ProvidersHttp` builds
the real ones over the runtime's HTTPS client; a native application, whose host
performs the HTTP, needs only this module. `scripted` is the test double: its
`post` answers from a list of canned replies, chosen by how many tool results
the request carries, so a multi-step tool conversation can be scripted without a
network.
"""
from typing import Callable

__all__ = ["HttpReply", "Provider", "scripted", "reply"]


class HttpReply:
    """One HTTP response: its status code and body text."""
    status: int
    body: str


class Provider:
    """A model API: `post(path, body, headers)` performs a JSON POST against `base_url`."""
    name: str
    base_url: str
    api_key: str
    post: Callable[[str, str, str], Result[HttpReply, str]]


def reply(status, body):
    """`HttpReply(status, body)`.

    # Examples
    ```osprey
    from pydantic_ai import Providers

    reply = Providers.reply(201, '{"created":true}')
    print(f"{reply.status} {reply.body}")
    ```
    ```output
    201 {"created":true}
    ```
    """
    return HttpReply(status=status, body=body)


def tool_message_count(body):
    """How many `"role":"tool"` messages a request body carries."""
    return len(unwrap_or(split(body, "\"role\":\"tool\""), [body])) - 1


def scripted(name, replies):
    """A provider called `name` answering `replies[n]` to the request carrying `n` tool results (the last reply repeats).

    # Examples
    ```osprey
    from pydantic_ai import Providers

    def show():
        first = Providers.reply(200, "one")
        second = Providers.reply(200, "two")
        provider = Providers.scripted("openai", [first, second])
        path = "/chat/completions"
        plain = unwrap_or(provider.post(path, '{"messages":[]}', ""), Providers.reply(0, "none"))
        after_one = unwrap_or(provider.post(path, '{"messages":[{"role":"tool","content":"3"}]}', ""), Providers.reply(0, "none"))
        after_many = unwrap_or(provider.post(path, '{"messages":[{"role":"tool"},{"role":"tool"},{"role":"tool"}]}', ""), Providers.reply(0, "none"))
        print(f"{provider.name} {provider.base_url} {plain.body} {after_one.body} {after_many.body}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    openai scripted:// one two two
    ```
    """
    return Provider(name=name, base_url="scripted://", api_key="", post=lambda _path, body, _headers: scripted_post(replies, body))


def scripted_post(replies, body) -> Result[HttpReply, str]:
    n = tool_message_count(body)
    index = n if n < len(replies) else len(replies) - 1
    match listGet(replies, index):
        case Success(value=r):
            return Success(value=r)
        case Failure(error=_m):
            return Failure(error="scripted provider has no replies")
