# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Dns
"""Running the Cast device browse on this machine.

`discover` runs `dns-sd -Z _googlecast._tcp local` for a few seconds through
the system shell (macOS ships `dns-sd`) and hands what it printed to
`Discovery.browse`. It is its own module because it spawns a process, which
targets such as the macOS application archive do not offer; an application
there asks its host to run the browse instead.
"""

from chromecast import Discovery

__all__ = ["discover", "run"]

SCRATCH = ".osprey/scratch"


def ignore(_pid, _kind, _text):
    return


def run(command):
    """Runs a shell command to completion; its exit status, -1 if it never started.

    # Examples
    ```osprey native
    def show():
        print(f"{run('exit 3')} {run('exit 0')}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    3 0
    ```
"""
    match spawnProcess(command, ignore):
        case Success(value=pid):
            code = unwrap_or(awaitProcess(pid), -1)
            cleanupProcess(pid)
            return code
        case Error:
            return -1


def discover(seconds: int) -> list[Discovery.Device]:
    """The Cast devices that answer a browse lasting `seconds` seconds.

    `seconds` goes into a shell command, so it is pinned to `int`: inferred from
    the interpolation alone it would accept any printable value, a string
    carrying shell syntax included (#351).

    # Examples
    ```osprey native
    def found(devices):
        return "no Cast device answered" if isEmpty(devices) else join(mapList(devices, lambda d: f"{d.name} at {d.host}:{d.port}"), ", ")

    match attempt(lambda: print(found(discover(2)))):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
"""
    out = f"{SCRATCH}/googlecast-{unwrap_or(random(), 0)}.txt"
    _browsed = run(f"mkdir -p {SCRATCH} && perl -e 'alarm {seconds}; exec @ARGV' dns-sd -Z _googlecast._tcp local > {out} 2>/dev/null")
    text = unwrap_or(readFile(out), "")
    _removed = run(f"rm -f {out}")
    return Discovery.browse(text)

