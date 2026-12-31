/* [PROOF-GUARD-CONTAINED] What a program may not do behind the walls of contain.c. Without a word it lists the ways; `WAY FILE` tries
   one on the file, or on the parent process, and answers 0 when it worked. None of them does harm: each sets what is there already,
   or sends the signal 0. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/fs.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/ipc.h>
#include <sys/msg.h>
#include <sys/resource.h>
#include <sys/shm.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <unistd.h>

static long outcome;
#define WAY(name, ...)                                                                                                         \
  static int name(const char *file) {                                                                                          \
    (void)file;                                                                                                                \
    outcome = (__VA_ARGS__);                                                                                                   \
    return outcome < 0;                                                                                                        \
  }

static const struct timeval times[2] = {{1, 0}, {1, 0}};
static const struct timespec moments[2] = {{1, 0}, {1, 0}};
static struct rlimit limit;
static int removed(int id, int (*away)(int)) { return id < 0 ? -1 : away(id); }
static int no_queue(int id) { return msgctl(id, IPC_RMID, NULL); }
static int no_memory(int id) { return shmctl(id, IPC_RMID, NULL); }

WAY(write_file, open(file, O_WRONLY))
WAY(mode, chmod(file, 0600))
#ifdef SYS_utimes
WAY(times_oldest, syscall(SYS_utime, file, NULL))
WAY(times_old, syscall(SYS_utimes, file, times))
#endif
WAY(times_new, utimensat(AT_FDCWD, file, moments, 0))
WAY(times_open, futimens(open(file, O_RDONLY), moments))
WAY(attribute, setxattr(file, "user.a", "x", 1, 0))
WAY(attribute_link, lsetxattr(file, "user.a", "x", 1, 0))
WAY(attribute_open, fsetxattr(open(file, O_RDONLY), "user.a", "x", 1, 0))
WAY(attribute_gone, access(file, F_OK) == 0 ? syscall(SYS_removexattr, file, "user.a") < 0 && errno != ENODATA && errno != ENOTSUP ? -1 : 0 : -1)
WAY(link_here, linkat(AT_FDCWD, file, AT_FDCWD, "/tmp/contain-walls", 0) == 0 ? unlink("/tmp/contain-walls") : -1)
WAY(limit_parent, syscall(SYS_prlimit64, getppid(), RLIMIT_CORE, NULL, &limit))
WAY(priority_parent, setpriority(PRIO_PROCESS, (id_t)getppid(), getpriority(PRIO_PROCESS, (id_t)getppid())))
WAY(signal_parent, kill(getppid(), 0))
WAY(signal_thread, syscall(SYS_tkill, getppid(), 0))
WAY(signal_threads, syscall(SYS_tgkill, getppid(), getppid(), 0))
WAY(owner_parent, fcntl(open("/dev/null", O_RDONLY), F_SETOWN, getppid()) == 0 || errno != EPERM ? 0 : -1)
WAY(queue, removed(msgget(IPC_PRIVATE, 0600), no_queue))
WAY(memory, removed(shmget(IPC_PRIVATE, 4096, 0600), no_memory))
WAY(net, socket(AF_INET, SOCK_STREAM, 0))
WAY(process, fork())

static const struct way {
  const char *name;
  int (*run)(const char *);
} ways[] = {
#ifdef SYS_utimes
    {"times_oldest", times_oldest}, {"times_old", times_old},
#endif
    {"write_file", write_file}, {"mode", mode}, {"times_new", times_new}, {"times_open", times_open},
    {"attribute", attribute}, {"attribute_link", attribute_link}, {"attribute_open", attribute_open},
    {"attribute_gone", attribute_gone}, {"link_here", link_here}, {"limit_parent", limit_parent},
    {"priority_parent", priority_parent}, {"signal_parent", signal_parent}, {"signal_thread", signal_thread},
    {"signal_threads", signal_threads}, {"owner_parent", owner_parent}, {"queue", queue}, {"memory", memory},
    {"net", net}, {"process", process},
};

int main(int count, char **words) {
  for (size_t at = 0; at < sizeof ways / sizeof *ways; at++) {
    if (count < 3) puts(ways[at].name);
    else if (strcmp(ways[at].name, words[1]) == 0) {
      const int failed = ways[at].run(words[2]);
      if (failed) perror(words[1]);
      _exit(failed);
    }
  }
  return count < 3 ? 0 : 2;
}
