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

A process group is not a tree: `setsid()` or `setpgid(0, 0)` leaves it. Each guarded child gets a tree cookie, `OSPREY_TREE=<parent pid>.<sequence>`, in its environment, built in the parent before `fork`. Descendants inherit it, including ones that leave the group or are orphaned. Ending a tree sends `SIGKILL` to the group, then to every process whose environment carries the cookie (`KERN_PROCARGS2` on macOS, `/proc/<pid>/environ` on Linux). The watchdog does the same on parent death with `ps`/`grep`. Windows already holds the whole tree in a Job Object.

- [ ] Test first: the issue's two repros (`killProcess` and parent `SIGKILL` with a `start_new_session` grandchild) in `children_die_with_parent.rs`.
- [ ] Runtime cookie, tree scan in `kill_process`, leftovers and the watchdog.
- [ ] Spec: the `setsid` limitation line in [BUILTIN-PROCESS-KILL] replaced by the cookie rule; the one remaining limit (a descendant that clears its environment and leaves the group) stated.

## Killable argv runs with file stdio [BUILTIN-PROCESS-SPAWN-ARGV] (#786)

- [ ] `runArgv` stops waiting when its program exits: it ends the tree, drains what is already buffered and returns, so a grandchild holding the pipes cannot hang it. Test: the issue's `spawn_setsid_exit.py` repro returns in under a second.
- [ ] `spawnArgv(program, args, cwd, stdio, callback) -> Result<int, string>`: no shell, `cwd`, a handle that `awaitProcess`, `killProcess` and `cleanupProcess` accept. `stdio` is three strings for stdin, stdout and stderr: `"pipe"`, `"null"`, `"<path"` (stdin read from a file) or `">path"` (stdout or stderr into a file created new, `O_CREAT | O_EXCL`).
- [ ] Spec, website function page, end-to-end tests across every stdio mode and a kill.
