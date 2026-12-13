# osprey: flavor=python
# [ERR-DEADLINE] Python twin of deadline_worker.test.osp, sharing its golden:
# timed `spawn(..., deadline=...)` polls self-TCO with managed allocations,
# mutual recursion, checked-add TCO, and blocking `recv`/`send`/`await_fiber`.


def spin_managed(n: int, acc: str) -> str:
    next_acc = f"tick_{n}" if n % 16 == 0 else acc
    return spin_managed(wrapAdd(n, 1), next_acc)


def work_step(n: int) -> int:
    return fold(range(0, 4000), n, lambda a, k: wrapAdd(a, k))


def ping(n: int) -> int:
    return pong(work_step(n))


def pong(n: int) -> int:
    return ping(work_step(n))


def checked_spin(n: int) -> int:
    return 0 if n == -1 else 1 + checked_spin(n + 1)


def expired_tag(res, label: str) -> str:
    match res:
        case Success(value=_):
            return f"UNEXPECTED_{label}"
        case Failure(error=DeadlineExceeded()):
            return f"{label}_ok"


def send_and_tag(ch: Channel[str]) -> str:
    _ = send(ch, f"payload_{42}")
    return "sent"


def await_slow(slow: Fiber[Result[str, DeadlineExceeded]]) -> str:
    match await_fiber(slow):
        case Success(value=v):
            return v
        case Failure(error=DeadlineExceeded()):
            return "inner"


def blocking_summary(ch_empty: Channel[str], ch_full: Channel[str]) -> str:
    _occ = send(ch_full, "occupied")
    r1 = expired_tag(await_fiber(spawn(lambda: recv(ch_empty), deadline=15)), "recv")
    r2 = expired_tag(await_fiber(spawn(lambda: send_and_tag(ch_full), deadline=15)), "send")
    slow = spawn(lambda: recv(ch_empty), deadline=500)
    r3 = expired_tag(await_fiber(spawn(lambda: await_slow(slow), deadline=15)), "await")
    _unb = send(ch_empty, "unblock")
    _done = await_fiber(slow)
    return f"{r1}:{r2}:{r3}"


def unwrap_ok(res: Result[str, DeadlineExceeded]) -> str:
    match res:
        case Success(value=v):
            return v
        case Failure(error=DeadlineExceeded()):
            return "UNEXPECTED_ok"


def run_channels() -> str:
    match Channel(1):
        case Failure:
            return "ch_err"
        case Success(value=ch_empty):
            match Channel(1):
                case Failure:
                    return "ch_err"
                case Success(value=ch_full):
                    return blocking_summary(ch_empty, ch_full)


def main():
    a = expired_tag(await_fiber(spawn(lambda: spin_managed(0, "seed"), deadline=15)), "tco")
    b = expired_tag(await_fiber(spawn(lambda: ping(0), deadline=15)), "mut")
    c = expired_tag(await_fiber(spawn(lambda: unwrap_or(attempt(lambda: checked_spin(0)), -1), deadline=15)), "chk")
    ok = unwrap_ok(await_fiber(spawn(lambda: f"fast_{42}", deadline=60000)))
    blocking = run_channels()
    print(f"deadline {a}:{b}:{c}:{ok}|{blocking}")
