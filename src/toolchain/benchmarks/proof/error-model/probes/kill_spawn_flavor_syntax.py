# osprey: flavor=python
# Live probe for Rule 8 / 4-flavor spawn syntax trap (OspreyPi7 Step 2):
# In Python flavor (python/intrinsics.rs:31), spawn(work) always invokes work().
# So spawn(work()) fails with `int is not a function`, while spawn(lambda: work()) succeeds.
# [PROBE-EXPECT] reject: `int` is not a function, so it cannot be called.
def work() -> int:
    return 42

def main():
    task = spawn(work())
    print(await_fiber(task))
