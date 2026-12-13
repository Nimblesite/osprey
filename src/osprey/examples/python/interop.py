# osprey: flavor=python
# Osprey source: run with Osprey's compiler or Python's osprey.build, not CPython.

@extern
def osprey_python_call(module: str, name: str, args: str) -> str:
    ...


def greeting(name: str):
    return f"hi {name}"


def square_root_json(value: float):
    return osprey_python_call("math", "sqrt", f"[{value}]")

