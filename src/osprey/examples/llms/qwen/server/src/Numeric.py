# osprey: flavor=python
# osprey: namespace=qwen_server
# osprey: module=Numeric
"""The server's arithmetic policy: a fault ends the served region, never substitutes a value.

A served request computes in a region with no `Arith` policy of its own
([ARITH-EFFECT-DISCHARGE]), so the server installs one here. This is the strict
shape: an integer overflow or a division by zero ends the region with the
message that named it, because a serving process that answered with a wrapped
count or an invented zero would be telling a caller something false. That
differs from `@osprey/testing`'s `Check.strictly`, which fails a suite
assertion; a server is not a suite and must not depend on the test package.
"""

__all__ = ["Fault", "halting", "guarded"]


@effect
class Fault:
    """An arithmetic fault ends the served region with the message that named it."""
    @control
    def halt(message: str) -> int: ...


@handler(Fault)
class halting:
    """The fault policy: report the fault on the server's log and end the region."""

    def halt(message):
        print(f"arithmetic fault: {message}")
        return 1


def guarded(work):
    """Run `work` under `halting` and sealed `Arith` (`attempt`)."""
    with halting:
        match attempt(work):
            case Success(value=code):
                return code
            case Failure(error=fault):
                print(f"arithmetic fault: {toString(fault)}")
                return 1
