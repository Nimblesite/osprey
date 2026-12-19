# Process control: status, trees and stdio

Open issues: [#786](https://github.com/Nimblesite/osprey/issues/786), [#787](https://github.com/Nimblesite/osprey/issues/787), [#788](https://github.com/Nimblesite/osprey/issues/788).
Spec: [BUILTIN-PROCESS] in [0012-Built-InFunctions.md](../../specs/runtime/0012-Built-InFunctions.md).

## Termination status [BUILTIN-PROCESS-STATUS] (#788)

A normal exit and a death by signal never share a number:

- `awaitProcess` and the exit event report a normal exit as its code, `0` to `255`, and death by signal `N` as `-N` (Python's `returncode` rule): `SIGSEGV` is `-11`, `SIGABRT` `-6`, `SIGKILL` `-9`. `exit 139` stays `139`. A process `killProcess` ended reports `-9` on every platform, so a caller that killed it and sees `-9` knows its own kill ended it, and a fault (`-11`, `-6`, `-8`, `-10`, `-4`, `-5`) is never mistaken for one. `-1` still also means a dead handle; a caller holds its own live handle, so only `SIGHUP` shares it.
- `runStatus` is `Success(code)` for a normal exit and `Error` naming the signal for a signal death ("process 3 ended by signal 11 (SIGSEGV)"): `Result<int>` builtins read a negative C return as `Error`, and `128 + N` collided with real exit codes.
- New `runSignal(handle) -> Result<int, string>`: the signal number, `0` for a normal exit, `Error` for a dead handle.
- Windows has no signals: exit codes are reported as is and `runSignal` is `0`, except a `killProcess` kill, which reports `-9`.

- [ ] Test first: the issue's probe as an end-to-end test (exit 0/1/139, `kill -11/-6/-9 $$`) through both `spawnProcess` and `runArgv`, plus `killProcess` then `awaitProcess == -9`.
- [ ] Runtime: `process_status_code` reports `-WTERMSIG`; `capture_run` keeps the exit code and the signal apart; Windows reports `-9` for a kill.
- [ ] `runSignal` in `builtins/host.rs`, `extern_call.rs`, sandbox and target refusals, builtin docs; spec and website pages updated.

## Whole descendant trees [BUILTIN-PROCESS-TREE] (#787)

A process group is not a tree: `setsid()` or `setpgid(0, 0)` leaves it. Ending a tree freezes it (`SIGSTOP` to the group, then to each process whose parent or group is in the set, until a snapshot adds nothing) and then kills every member. Windows already holds the whole tree in a Job Object.

- [x] Test first: the issue's two repros (`killProcess` and parent `SIGKILL` with a `start_new_session` grandchild) in `children_die_with_parent.rs`.
- [x] Runtime tree freeze in `kill_process` and the watchdog (`process_tree_posix.h`); macOS hides other processes' environments, so the cookie gave way to a parent/group walk.
- [x] Spec: the `setsid` limitation line in [BUILTIN-PROCESS-KILL] replaced by [BUILTIN-PROCESS-TREE]; the one remaining limit (a descendant orphaned before the freeze) stated.

## Killable argv runs with file stdio [BUILTIN-PROCESS-SPAWN-ARGV] (#786)

- [x] `runArgv` stops waiting when its program exits: it drains what is already buffered and returns, so a grandchild holding the pipes cannot hang it. Test: `pc_test_inherited_pipes` returns in under two seconds on POSIX and Windows (04102d4dd, 84e2177af).
- [ ] `spawnArgv(program, args, cwd, stdio, callback) -> Result<int, string>`: no shell, `cwd`, a handle that `awaitProcess`, `killProcess` and `cleanupProcess` accept. `stdio` is three strings for stdin, stdout and stderr: `"pipe"`, `"null"`, `"<path"` (stdin read from a file) or `">path"` (stdout or stderr into a file created new, `O_CREAT | O_EXCL`).
- [ ] Spec, website function page, end-to-end tests across every stdio mode and a kill.
