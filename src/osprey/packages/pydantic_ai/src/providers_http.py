# osprey: flavor=python
# osprey: namespace=pydantic_ai
# osprey: module=ProvidersHttp
"""The providers that reach a real API over the runtime's HTTPS client.

Port of pydantic_ai/providers/openai.py, providers/ollama.py, providers/deepseek.py,
providers/moonshotai.py and providers/zai.py (2.46.0): `OpenAIProvider`, `OllamaProvider`,
`DeepSeekProvider`, `MoonshotAIProvider` and `ZaiProvider`. Separate from `Providers`, because
a target without runtime HTTP, such as a native application whose host performs requests,
cannot link it.
"""
from pydantic_ai import Providers as P

__all__ = ["OpenAIProvider", "OllamaProvider", "DeepSeekProvider", "MoonshotAIProvider", "ZaiProvider", "provider", "post_json", "reply_of", "after_close"]

REQUEST_TIMEOUT_MS = 600000
"""The 600 s timeout `openai.AsyncOpenAI` defaults to."""


def post_json(base_url, path, body, headers) -> Result[P.HttpReply, str]:
    """One POST through the runtime HTTP client; `Error` names a transport failure.

    # Examples
    ```osprey native
    from pydantic_ai import ProvidersHttp

    def canned(_method, path, _headers, _body):
        return HttpResponse(status=200, headers="Content-Type: application/json", contentType="application/json", streamFd=0, isComplete=True, partialBody='{"path":"' + path + '"}')

    def show():
        server = unwrap_or(httpCreateServer(18250, "127.0.0.1"), -1)
        listening = unwrap_or(httpListen(server, canned), -1)
        outcome = ProvidersHttp.post_json("http://127.0.0.1:18250/v1", "/chat/completions", "{}", "")
        stopped = unwrap_or(httpStopServer(server), -1)
        match outcome:
            case Success(value=reply):
                print(f"{listening}{stopped} {reply.status} {reply.body}")
            case Failure(error=message):
                print(f"{listening}{stopped} error {message}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    00 200 {"path":"/v1/chat/completions"}
    ```
    """
    match httpCreateClient(base_url, REQUEST_TIMEOUT_MS):
        case Success(value=client):
            return after_close(post_with(client, provider_path(base_url, path), body, headers), httpCloseClient(client))
        case Failure(error=message):
            return Failure(error=f"httpCreateClient failed: {message}")


def provider_path(base_url, path):
    """Add the provider's base path to the origin-relative runtime request."""
    match indexOf(base_url, "://"):
        case Success(value=scheme):
            return path_after_authority(drop(base_url, satAdd(scheme, 3)), path)
        case Failure:
            return path_after_authority(base_url, path)


def path_after_authority(authority, path):
    match indexOf(authority, "/"):
        case Failure:
            return path
        case Success(value=start):
            prefix = drop(authority, start)
            directory = prefix if endsWith(prefix, "/") else prefix + "/"
            return directory + (drop(path, 1) if startsWith(path, "/") else path)


def post_with(client, path, body, headers):
    match httpPostResponse(client, path, body, headers):
        case Success(value=handle):
            status = httpResponseStatus(handle)
            text = httpResponseBody(handle)
            return reply_of(status, text, httpResponseFree(handle))
        case Failure(error=message):
            return Failure(error=message)


def reply_of(status, text, freed) -> Result[P.HttpReply, str]:
    """The reply once the body is read and the response freed; a failed read or free is an `Error`, as httpx raises.

    # Examples
    ```osprey
    from pydantic_ai import ProvidersHttp

    def described(result):
        match result:
            case Success(value=reply):
                return f"reply {reply.status} {reply.body}"
            case Failure(error=message):
                return f"error {message}"

    def show():
        read = ProvidersHttp.reply_of(200, Success(value='{"ok":1}'), Success(value=0))
        leaky = ProvidersHttp.reply_of(200, Success(value=""), Success(value=-1))
        unread = ProvidersHttp.reply_of(200, Failure(error="out of memory"), Success(value=0))
        print(f"{described(read)}|{described(leaky)}|{described(unread)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    reply 200 {"ok":1}|error httpResponseFree returned -1|error httpResponseBody failed: out of memory
    ```
    """
    match text:
        case Success(value=body):
            return released(Success(value=P.HttpReply(status=status, body=body)), "httpResponseFree", freed)
        case Failure(error=message):
            return Failure(error=f"httpResponseBody failed: {message}")


def after_close(result, closed) -> Result[P.HttpReply, str]:
    """The request's result once the client is closed; a failed close fails a good request.

    # Examples
    ```osprey
    from pydantic_ai import Providers
    from pydantic_ai import ProvidersHttp

    def described(result):
        match result:
            case Success(value=reply):
                return f"reply {reply.status} {reply.body}"
            case Failure(error=message):
                return f"error {message}"

    def show():
        kept = ProvidersHttp.after_close(Success(value=Providers.reply(200, "kept")), Success(value=0))
        leaky = ProvidersHttp.after_close(Success(value=Providers.reply(200, "kept")), Failure(error="unknown client"))
        refused = ProvidersHttp.after_close(Failure(error="connection refused"), Failure(error="unknown client"))
        print(f"{described(kept)}|{described(leaky)}|{described(refused)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    reply 200 kept|error httpCloseClient failed: unknown client|error connection refused
    ```
    """
    match result:
        case Success(value=_reply):
            return released(result, "httpCloseClient", closed)
        case Failure(error=message):
            return Failure(error=message)


def released(result, call, code) -> Result[P.HttpReply, str]:
    """`result` when the runtime `call` that releases it returned 0, otherwise the release failure."""
    match code:
        case Success(value=value):
            return result if value == 0 else Failure(error=f"{call} returned {value}")
        case Failure(error=message):
            return Failure(error=f"{call} failed: {message}")


def provider(name, base_url, api_key):
    """A provider whose `post` sends `Authorization: Bearer <api_key>` and JSON to `base_url`.

    # Examples
    ```osprey native
    from pydantic_ai import Providers
    from pydantic_ai import ProvidersHttp

    provider = ProvidersHttp.provider("openai", "https://api.openai.com/v1", "sk-key")
    print(f"{provider.name} {provider.base_url} {provider.api_key}")
    ```
    ```output
    openai https://api.openai.com/v1 sk-key
    ```
    """
    return P.Provider(name=name, base_url=base_url, api_key=api_key, post=lambda path, body, headers: post_json(base_url, path, body, "Content-Type: application/json\r\nAuthorization: Bearer " + api_key + headers))


def OpenAIProvider(base_url, api_key):
    """`OpenAIProvider(base_url=, api_key=)`; an empty key becomes `api-key-not-set` as CPython does when a base URL is given.

    # Examples
    ```osprey native
    from pydantic_ai import ProvidersHttp

    cloud = ProvidersHttp.OpenAIProvider("", "")
    local = ProvidersHttp.OpenAIProvider("http://localhost:8000/v1", "sk-1")
    print(f"{cloud.name} {cloud.base_url} {cloud.api_key}|{local.name} {local.base_url} {local.api_key}")
    ```
    ```output
    openai https://api.openai.com/v1 api-key-not-set|openai http://localhost:8000/v1 sk-1
    ```
    """
    return provider("openai", "https://api.openai.com/v1" if base_url == "" else base_url, "api-key-not-set" if api_key == "" else api_key)


def OllamaProvider(base_url):
    """`OllamaProvider(base_url=)`: Ollama's OpenAI-compatible endpoint, no key.

    # Examples
    ```osprey native
    from pydantic_ai import ProvidersHttp

    provider = ProvidersHttp.OllamaProvider("http://localhost:11434/v1")
    print(f"{provider.name} {provider.base_url} {provider.api_key}")
    ```
    ```output
    ollama http://localhost:11434/v1 ollama
    ```
    """
    return provider("ollama", base_url, "ollama")


def DeepSeekProvider(api_key):
    """`DeepSeekProvider(api_key=)`: https://api.deepseek.com.

    # Examples
    ```osprey native
    from pydantic_ai import ProvidersHttp

    provider = ProvidersHttp.DeepSeekProvider("sk-1")
    print(f"{provider.name} {provider.base_url} {provider.api_key}")
    ```
    ```output
    deepseek https://api.deepseek.com sk-1
    ```
    """
    return provider("deepseek", "https://api.deepseek.com", api_key)


def MoonshotAIProvider(api_key):
    """`MoonshotAIProvider(api_key=)`: MoonshotAI's OpenAI-compatible endpoint.

    # Examples
    ```osprey native
    from pydantic_ai import ProvidersHttp

    provider = ProvidersHttp.MoonshotAIProvider("sk-1")
    print(f"{provider.name} {provider.base_url} {provider.api_key}")
    ```
    ```output
    moonshotai https://api.moonshot.ai/v1 sk-1
    ```
    """
    return provider("moonshotai", "https://api.moonshot.ai/v1", api_key)


def ZaiProvider(api_key):
    """`ZaiProvider(api_key=)`: Z.AI's OpenAI-compatible endpoint.

    # Examples
    ```osprey native
    from pydantic_ai import ProvidersHttp

    provider = ProvidersHttp.ZaiProvider("sk-1")
    print(f"{provider.name} {provider.base_url} {provider.api_key}")
    ```
    ```output
    zai https://api.z.ai/api/paas/v4 sk-1
    ```
    """
    return provider("zai", "https://api.z.ai/api/paas/v4", api_key)
