# osprey: flavor=python
# [ERR-MODEL-GAPS-DAEMON] The Python twin of daemon_worker.test.osp, sharing its
# golden: a worker Osprey cannot prove terminates starts with the DaemonToken only
# main receives; a timed worker needs no token.


def pump(n, acc):
    return acc if n == 0 else pump(wrapSub(n, 1), wrapAdd(acc, n))


def main(daemon: DaemonToken):
    small = spawn(lambda: pump(9, 0), daemon=daemon)
    deep = spawn(lambda: pump(100000, 0), daemon=daemon)
    text = spawn(lambda: f"w{pump(3, 0)}", daemon=daemon)
    timed = spawn(lambda: 5, deadline=600000)
    print(f"daemon {await_fiber(small)} {await_fiber(deep)} {await_fiber(text)} timed {unwrap_or(await_fiber(timed), 0)} again {await_fiber(small)}")
