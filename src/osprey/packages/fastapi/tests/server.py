# osprey: flavor=python
from fastapi import Applications as A
from fastapi_tests import Fixture


def server_application(port, mode):
    if mode == "benchmark":
        return Success(value=A.application(Fixture.routes(), []))
    elif listContains(["cors-nap", "cors-restricted", "cors-all"], mode):
        return Success(value=Fixture.cors_application(mode))
    elif mode == "normal":
        return Success(value=Fixture.application(port))
    else:
        return Failure(error="service mode must be normal or benchmark")


def serve_on(port, mode):
    match andThen(server_application(port, mode), lambda app: A.serve(port, "127.0.0.1", app)):
        case Success(value=server):
            sleep(60000)
            match httpStopServer(server):
                case Success():
                    return print("stopped")
                case Failure(error=message):
                    return print(f"stop error: {message}")
        case Failure(error=message):
            return print(f"server error: {message}")


def read_line():
    match input():
        case Some(value=s):
            return s
        case None:
            return ""


def main():
    match parseInt(read_line()):
        case Success(value=port):
            return serve_on(port, read_line())
        case Failure(error=message):
            return print(f"port error: {message}")
