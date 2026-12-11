# osprey: flavor=python
# Deliberately planted Python-flavor crash [SYMEX-CRASH-GATE].
@extern
def abort() -> int:
    ...

match input():
    case Some(value=line):
        result = abort() if line == "Y" else 0
        print(f"result {result}")
    case None:
        print("result 0")
