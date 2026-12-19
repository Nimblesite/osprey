// Mock <sys/wait.h> for symbolic execution [SYMEX-MOCK-HEADERS]; `waitpid` and `waitid` are
// unmodelled [SYMEX-MOCK-UNSUPPORTED].
#ifndef OSP_HUNT_SYS_WAIT_H
#define OSP_HUNT_SYS_WAIT_H
#include <signal.h>
#include <sys/types.h>
#define WNOHANG 1
#define WEXITED 4
#define WNOWAIT 0x20
#define P_PID 1
#define WIFEXITED(status) (((status) & 0x7f) == 0)
#define WEXITSTATUS(status) (((status) >> 8) & 0xff)
#define WIFSIGNALED(status) (((status) & 0x7f) != 0 && ((status) & 0x7f) != 0x7f)
#define WTERMSIG(status) ((status) & 0x7f)
pid_t waitpid(pid_t pid, int *status, int options);
int waitid(int idtype, pid_t id, siginfo_t *info, int options);
#endif
