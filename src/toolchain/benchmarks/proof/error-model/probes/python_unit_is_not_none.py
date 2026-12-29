# osprey: flavor=python
# [FLAVOR-PYTHON-FUNCTIONS] `None` is distinct from Unit
# [PROBE-EXPECT] reject: Unit
def quiet() -> None:
    print("done")

def show(line):
    match line:
        case None:
            return "end"
        case Some(value):
            return value

print(show(quiet()))
