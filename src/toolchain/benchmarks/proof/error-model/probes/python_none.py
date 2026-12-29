# osprey: flavor=python
# [FLAVOR-PYTHON-FUNCTIONS] None as a value is `Option.None`
# [PROBE-EXPECT] run: end
def show(line):
    match line:
        case None:
            return "end"
        case Some(value):
            return value

print(show(input()))
