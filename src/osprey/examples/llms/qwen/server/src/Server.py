# osprey: flavor=python
"""The Qwen server: one loopback listener on 11435 speaking Ollama and OpenAI.

Two lines on stdin choose the port and the model: the port (empty for the
default) and a GGUF path (empty for the fixture table `TableModel.py`, the CI
stand-in):

    printf '11435\\n%s\\n' ~/.cache/osprey-llm/gguf/Qwen3.8-27B-UD-Q4_K_XL.gguf | OSPREY_GPU=metal target/llms/qwen-server/server-arc

Every harness that speaks either protocol points at it instead of at a real
Ollama, which cannot host this port: `ollama create` runs a GGUF on Ollama's own
engines, so no Osprey code would execute ([LLM-SERVING]). Inference sits behind
the `Generator` effect: a GGUF path installs `RealModel.Real` over the mapped
weights, and a file that is missing or invalid ends startup with its error
instead of serving anything; no route knows which handler answers it.
"""
from qwen_server import Bounded
from qwen_server import Numeric
from qwen_server import RealModel
from qwen_server import Routes
from qwen_server import TableModel
from qwen_server import Wire

DEFAULT_PORT = 11435
LOOPBACK = "127.0.0.1"
LIFETIME = 86400000
REQUEST_BUDGET_MS = 300000
JSON_MEDIA_TYPE = "application/json"
TIMEOUT_BODY = "{\"error\":\"request timed out\"}"


def read_line():
    match input():
        case Some(value=s):
            return s
        case None:
            return ""


def main():
    """Serve until the lifetime ends, then stop the listener and exit cleanly."""
    port = chosen_port()
    weights = read_line()
    print(f"qwen server on {LOOPBACK}:{port}")
    match httpCreateServer(port, LOOPBACK):
        case Success(value=server):
            return serve(server, weights)
        case Failure(error=message):
            print(f"create error: {message}")
            return 1


def chosen_port():
    """The port on the first stdin line, or the default when there is none."""
    match parseInt(read_line()):
        case Success(value=port):
            return port if port > 0 else DEFAULT_PORT
        case Failure:
            return DEFAULT_PORT


def serve(server, weights):
    """Serve with the model handler and sealed `Arith` around the loop."""
    return Numeric.guarded(lambda: served(server, weights))


def served(server, weights):
    """The fixture table, or the real weights at `weights`; a model that cannot load ends startup."""
    return serve_table(server) if weights == "" else serve_real(server, weights)


def await_spawned(ch, _worker):
    return Bounded.awaitChannel(ch, REQUEST_BUDGET_MS, timeout_reply())


def channel_error():
    return Wire.text_reply(500, "request channel failed")


def serve_table(server):
    match TableModel.installed():
        case Failure(error=message):
            return refused(message)
        case Success(value=model):
            print("serving fixture table")
            on_request = lambda method, url, _headers, body: unwrap_or(
                andThen(Channel(1), lambda ch: Success(value=await_spawned(ch, spawn(lambda: send(ch, TableModel.Table(lambda: attempted_dispatch(model, method, url, body))), deadline=REQUEST_BUDGET_MS)))),
                channel_error(),
            )
            return hold_listener(server, httpListen(server, on_request))


def serve_real(server, weights):
    match RealModel.open(weights):
        case Failure(error=message):
            return refused(message)
        case Success(value=session):
            print(f"serving {weights}")
            on_request = lambda method, url, _headers, body: unwrap_or(
                andThen(Channel(1), lambda ch: Success(value=await_spawned(ch, spawn(lambda: send(ch, RealModel.Real(lambda: attempted_dispatch(session, method, url, body))), deadline=REQUEST_BUDGET_MS)))),
                channel_error(),
            )
            return hold_listener(server, httpListen(server, on_request))


def refused(message):
    print(f"model error: {message}")
    return 1


def attempted_dispatch(model, method, url, body):
    match attempt(lambda: Routes.dispatch(method, url, body, model)):
        case Success(value=reply):
            return reply
        case Failure(error=fault):
            return Wire.failed(500, f"arithmetic fault: {toString(fault)}")


def timeout_reply():
    return Wire.reply(504, JSON_MEDIA_TYPE, TIMEOUT_BODY)


def hold_listener(server, started):
    match started:
        case Success():
            sleep(LIFETIME)
            return stopped(server)
        case Failure(error=message):
            print(f"listen error: {message}")
            return 1


def stopped(server):
    """Stop the listener and report how it ended."""
    match httpStopServer(server):
        case Success():
            print("stopped")
            return 0
        case Failure(error=message):
            print(f"stop error: {message}")
            return 1
