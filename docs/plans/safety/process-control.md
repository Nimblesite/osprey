# Process control: status, trees and stdio

Open issues: [#786](https://github.com/Nimblesite/osprey/issues/786), [#787](https://github.com/Nimblesite/osprey/issues/787), [#788](https://github.com/Nimblesite/osprey/issues/788).
Spec: [BUILTIN-PROCESS] in [0012-Built-InFunctions.md](../../specs/runtime/0012-Built-InFunctions.md).

## Termination status [BUILTIN-PROCESS-STATUS] (#788)

One convention for `awaitProcess`, the exit event and `runStatus`, the one Python's `returncode` uses:

- A normal exit is its exit code, `0` to `255`.
- Death by signal `N` is `-N`: `SIGSEGV` is `-11`, `SIGABRT` `-6`, `SIGKILL` `-9`. `exit 139` stays `139`, so the two never collide.
- `killProcess` returns `Success(true)` when it ended a running process and `Success(false)` when the process had already exited and keeps its own status. A caller that saw `true` knows its kill, not a fault, ended the run.
- Windows has no signals: an exit code is reported as is, and a process `killProcess` ended reports `-9`, as on POSIX.

- [ ] Test first: the issue's probe as an end-to-end test (exit 0/1/139, `kill -11/-6/-9 $$`) through both `spawnProcess` and `runArgv`, plus a `killProcess` returning `true` then `false`.
- [ ] Runtime: `process_status_code` and `capture_run` report `-WTERMSIG`; POSIX and Windows records mark a caller kill.
- [ ] `killProcess : Int -> Result<Bool, string>` in `builtins/host.rs`, codegen and docs; spec and website pages updated.

## Whole descendant trees [BUILTIN-PROCESS-TREE] (#787)

A process group is not a tree: `setsid()` or `setpgid(0, 0)` leaves it. Ending a tree freezes it (`SIGSTOP` to the group, then to each process whose parent or group is in the set, until a snapshot adds nothing) and then kills every member. Windows already holds the whole tree in a Job Object.

- [x] Test first: the issue's two repros (`killProcess` and parent `SIGKILL` with a `start_new_session` grandchild) in `children_die_with_parent.rs`.
- [x] Runtime tree freeze in `kill_process` and the watchdog (`process_tree_posix.h`); macOS hides other processes' environments, so the cookie gave way to a parent/group walk.
- [x] Spec: the `setsid` limitation line in [BUILTIN-PROCESS-KILL] replaced by [BUILTIN-PROCESS-TREE]; the one remaining limit (a descendant orphaned before the freeze) stated.

## Killable argv runs with file stdio [BUILTIN-PROCESS-SPAWN-ARGV] (#786)

- [x] `runArgv` stops waiting when its program exits: it drains what is already buffered and returns, so a grandchild holding the pipes cannot hang it. Test: `pc_test_inherited_pipes` returns in under two seconds on POSIX and Windows (04102d4dd, 84e2177af).
- [ ] `spawnArgv(program, args, cwd, stdio, callback) -> Result<int, string>`: no shell, `cwd`, a handle that `awaitProcess`, `killProcess` and `cleanupProcess` accept. `stdio` is three strings for stdin, stdout and stderr: `"pipe"`, `"null"`, `"<path"` (stdin read from a file) or `">path"` (stdout or stderr into a file created new, `O_CREAT | O_EXCL`).
- [ ] Spec, website function page, end-to-end tests across every stdio mode and a kill.
