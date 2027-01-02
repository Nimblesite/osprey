# osprey: flavor=python
# A tour of Osprey: effects, union types, pipelines, lists and maps. Press Run, then change a line and run it again.
@effect
class Console:
    def emit(line: str) -> None: ...


@effect
class Ledger:
    def post(balance: int, amount: int) -> int: ...


# The account asks. Each handler below gives its own answer.
def account():
    perform(Console.emit("open account"))
    after_deposit = perform(Ledger.post(0, 100))
    perform(Console.emit(f"deposit 100  -> balance {after_deposit}"))
    after_draw = perform(Ledger.post(after_deposit, -40))
    perform(Console.emit(f"withdraw 40  -> balance {after_draw}"))
    return after_draw


def real_world():
    @handler(Console)
    class console:
        def emit(line):
            print(f"    money {line}")

    @handler(Ledger)
    class ledger:
        def post(balance, amount):
            return balance + amount

    with console:
        with ledger:
            return account()


def dry_run():
    @handler(Console)
    class console:
        def emit(line):
            print(f"    test  [dry-run] {line}")

    @handler(Ledger)
    class frozen:
        def post(_balance, _amount):
            return 0

    with console:
        with frozen:
            return account()


@union
class Tier:
    class Epic:
        pass

    class Solid:
        pass

    class Starter:
        pass


def tier(score):
    if score >= 200:
        return Epic()
    elif score >= 50:
        return Solid()
    else:
        return Starter()


def badge(t):
    match t:
        case Epic():
            return "EPIC"
        case Solid():
            return "SOLID"
        case Starter():
            return "STARTER"


# The sum of the squares of the even numbers below n.
def crunch(n):
    evens = filter(range(1, n), lambda x: x % 2 == 0)
    return fold(map(evens, lambda x: x * x), 0, lambda total, square: total + square)


def collections():
    nums = [3, 1, 4, 1]
    scores = {"epic": 240, "solid": 80, "starter": 5}
    return f"""list      len {len(nums)}, contains 4 = {listContains(nums, 4)}, contains 9 = {listContains(nums, 9)}
map       size {mapLength(scores)}, has epic = {mapContains(scores, "epic")}
tiers     {badge(tier(240))} / {badge(tier(80))} / {badge(tier(5))}"""


def widths():
    who = "Osprey" + " on " + "WebAssembly"
    return f"""wasm width fixes
  {who}
  length = {length(who)}
  2 * 1500000000 = {2 * 1500000000}"""


def worlds():
    print("""OSPREY -> WebAssembly  ::  language tour
======================================
effects  same logic, two worlds
  World A (real ledger):""")
    real = real_world()
    print("  World B (mock ledger):")
    mock = dry_run()
    return f"  -> realWorld returned {real}, dryRun returned {mock}"


def report():
    crunched = crunch(40)
    return f"""{worlds()}
--------------------------------------
pipeline  sum even^2 in [1,40) = {crunched}  {badge(tier(crunched))}
{collections()}
--------------------------------------
{widths()}"""


def main():
    match attempt(report):
        case Success(value=text):
            print(text)
        case Error(message=_):
            print("arithmetic fault")
