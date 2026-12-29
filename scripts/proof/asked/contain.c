/* [PROOF-GUARD-CONTAINED] contain FOLDER PROGRAM ARGUMENT…: runs the program so that it, and whatever code it is given, writes in no
   place but FOLDER, starts no other process, opens no socket and signals no process. Linux only: ask.sh does it on macOS. It is C
   because these are calls to the kernel and nothing else. A rule that the kernel refuses to take ends the run: nothing is ever run
   without it. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <sched.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <unistd.h>

#if defined(__x86_64__)
#define MACHINE AUDIT_ARCH_X86_64
#elif defined(__aarch64__)
#define MACHINE AUDIT_ARCH_AARCH64
#else
#error "contain.c names no system calls for this machine"
#endif

/* Since Linux 5.19 and 6.2: a write needs them all, and older headers lack them. */
#define REFER (1ULL << 13)
#define TRUNCATE (1ULL << 14)
#define NEEDED_ABI 3
#define FILE_WRITES (LANDLOCK_ACCESS_FS_WRITE_FILE | TRUNCATE)
#define ALL_WRITES                                                                                                             \
  (FILE_WRITES | REFER | LANDLOCK_ACCESS_FS_REMOVE_DIR | LANDLOCK_ACCESS_FS_REMOVE_FILE | LANDLOCK_ACCESS_FS_MAKE_CHAR |       \
   LANDLOCK_ACCESS_FS_MAKE_DIR | LANDLOCK_ACCESS_FS_MAKE_REG | LANDLOCK_ACCESS_FS_MAKE_SOCK | LANDLOCK_ACCESS_FS_MAKE_FIFO |   \
   LANDLOCK_ACCESS_FS_MAKE_BLOCK | LANDLOCK_ACCESS_FS_MAKE_SYM)

static int fails(const char *what) {
  fprintf(stderr, "contain: %s: %s, so nothing is run\n", what, strerror(errno));
  return 125;
}

static int allow(int rules, const char *path, __u64 access) {
  struct landlock_path_beneath_attr place = {.allowed_access = access, .parent_fd = open(path, O_PATH | O_CLOEXEC)};
  if (place.parent_fd < 0) return -1;
  const int status = (int)syscall(SYS_landlock_add_rule, rules, LANDLOCK_RULE_PATH_BENEATH, &place, 0);
  close(place.parent_fd);
  return status;
}

static int only_writes_in(const char *folder) {
  const struct landlock_ruleset_attr handled = {.handled_access_fs = ALL_WRITES};
  if (syscall(SYS_landlock_create_ruleset, NULL, 0, LANDLOCK_CREATE_RULESET_VERSION) < NEEDED_ABI) return -1;
  const int rules = (int)syscall(SYS_landlock_create_ruleset, &handled, sizeof handled, 0);
  if (rules < 0 || allow(rules, folder, ALL_WRITES) != 0 || allow(rules, "/dev/null", FILE_WRITES) != 0) return -1;
  return (int)syscall(SYS_landlock_restrict_self, rules, 0);
}

#define LOAD(field) BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, field))
#define ANSWER(value) BPF_STMT(BPF_RET | BPF_K, value)
#define REFUSED (SECCOMP_RET_ERRNO | EPERM)
/* The C library takes this for an old kernel and does without the call, as it does with clone3, whose flags a filter can't see. */
#define UNKNOWN (SECCOMP_RET_ERRNO | ENOSYS)
/* The rest of the filter is for the call, when it is this one. */
#define SKIP_UNLESS(value, steps) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, value, 0, steps)
#define ALLOW(call) SKIP_UNLESS(call, 1), ANSWER(SECCOMP_RET_ALLOW)
/* Allowed when the low half of an argument is one of the two values. The kernel reads no more than that half of any of these. */
#define ALLOW_WITH(call, at, one, other)                                                                                       \
  SKIP_UNLESS(call, 5), LOAD(args[at]), BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, (__u32)(one), 1, 0),                               \
      SKIP_UNLESS((__u32)(other), 1), ANSWER(SECCOMP_RET_ALLOW), ANSWER(REFUSED)

/* Stands for the number of this process, which the table can't know. No call and no argument has it. */
#define ITSELF 0xFFFFFFFFU

/* What Lean and the C library need, and no other call: a list of the harmful ones misses the next. None of these changes anything
   that Landlock doesn't watch, but for the process itself. The machine is asked first, so that no call goes by another machine's
   number. A thread is a clone that shares its process. */
static struct sock_filter program[] = {
  LOAD(arch),
  BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, MACHINE, 1, 0),
  ANSWER(SECCOMP_RET_KILL_PROCESS),
  LOAD(nr),
  /* Files, which Landlock watches. */
  ALLOW(SYS_read), ALLOW(SYS_write), ALLOW(SYS_readv), ALLOW(SYS_writev), ALLOW(SYS_pread64), ALLOW(SYS_pwrite64),
  ALLOW(SYS_openat), ALLOW(SYS_close), ALLOW(SYS_lseek), ALLOW(SYS_fstat), ALLOW(SYS_newfstatat), ALLOW(SYS_statx),
  ALLOW(SYS_faccessat), ALLOW(SYS_readlinkat), ALLOW(SYS_getdents64), ALLOW(SYS_getcwd), ALLOW(SYS_chdir), ALLOW(SYS_dup),
  ALLOW(SYS_dup3), ALLOW(SYS_flock), ALLOW(SYS_fsync), ALLOW(SYS_ftruncate), ALLOW(SYS_mkdirat),
  ALLOW(SYS_unlinkat), ALLOW(SYS_renameat2), ALLOW(SYS_statfs), ALLOW(SYS_fstatfs),
  /* Whether it is a terminal, and closing on exec. The others can change a file that is open for reading only. */
  ALLOW_WITH(SYS_ioctl, 1, TCGETS, FIOCLEX),
  /* All but a request that the kernel signals another process. */
  SKIP_UNLESS(SYS_fcntl, 5), LOAD(args[1]), BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, F_SETOWN, 1, 0), SKIP_UNLESS(F_SETOWN_EX, 1),
  ANSWER(REFUSED), ANSWER(SECCOMP_RET_ALLOW),
  /* Memory. */
  ALLOW(SYS_mmap), ALLOW(SYS_munmap), ALLOW(SYS_mprotect), ALLOW(SYS_mremap), ALLOW(SYS_madvise), ALLOW(SYS_brk),
  /* Threads, and waiting. */
  SKIP_UNLESS(SYS_clone, 4), LOAD(args[0]), BPF_JUMP(BPF_JMP | BPF_JSET | BPF_K, CLONE_THREAD, 0, 1), ANSWER(SECCOMP_RET_ALLOW),
  ANSWER(REFUSED),
  ALLOW(SYS_futex), ALLOW(SYS_set_robust_list), ALLOW(SYS_rseq), ALLOW(SYS_set_tid_address), ALLOW(SYS_sched_yield),
  ALLOW(SYS_nanosleep), ALLOW(SYS_clock_nanosleep), ALLOW(SYS_pipe2), ALLOW(SYS_eventfd2), ALLOW(SYS_epoll_create1),
  ALLOW(SYS_epoll_ctl), ALLOW(SYS_epoll_pwait), ALLOW(SYS_ppoll), ALLOW(SYS_restart_syscall),
  /* Signals to itself. */
  ALLOW(SYS_rt_sigaction), ALLOW(SYS_rt_sigprocmask), ALLOW(SYS_rt_sigreturn), ALLOW(SYS_sigaltstack),
  ALLOW_WITH(SYS_tgkill, 0, ITSELF, ITSELF),
  /* Questions about the machine and itself. */
  ALLOW(SYS_getpid), ALLOW(SYS_getppid), ALLOW(SYS_gettid), ALLOW(SYS_getuid), ALLOW(SYS_geteuid), ALLOW(SYS_getgid),
  ALLOW(SYS_getegid), ALLOW(SYS_getrandom), ALLOW(SYS_uname), ALLOW(SYS_sysinfo), ALLOW(SYS_getrusage),
  ALLOW(SYS_sched_getaffinity), ALLOW(SYS_clock_gettime), ALLOW(SYS_clock_getres), ALLOW(SYS_gettimeofday),
  ALLOW_WITH(SYS_prlimit64, 0, 0, ITSELF),
  /* It becomes the program it was given, and ends. */
  ALLOW(SYS_execve), ALLOW(SYS_exit), ALLOW(SYS_exit_group),
#if defined(__x86_64__)
  ALLOW(SYS_open), ALLOW(SYS_stat), ALLOW(SYS_lstat), ALLOW(SYS_access), ALLOW(SYS_readlink), ALLOW(SYS_dup2),
  ALLOW(SYS_pipe), ALLOW(SYS_poll), ALLOW(SYS_select), ALLOW(SYS_mkdir), ALLOW(SYS_unlink), ALLOW(SYS_rmdir),
  ALLOW(SYS_rename), ALLOW(SYS_arch_prctl), ALLOW(SYS_epoll_wait),
#endif
  ANSWER(UNKNOWN),
};

static int does_nothing_else(void) {
  for (size_t at = 0; at < sizeof program / sizeof *program; at++)
    if (program[at].k == ITSELF) program[at].k = (__u32)getpid();
  const struct sock_fprog filter = {.len = sizeof program / sizeof *program, .filter = program};
  return prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &filter);
}

int main(int count, char **words) {
  if (count < 3) {
    fprintf(stderr, "contain: contain FOLDER PROGRAM ARGUMENT...\n");
    return 125;
  }
  if (close_range(3, ~0U, 0) != 0) return fails("open files can't be closed");
  if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0) return fails("privileges can't be given up");
  if (only_writes_in(words[1]) != 0) return fails("Linux can't keep it from writing elsewhere (Landlock, Linux 6.2)");
  if (does_nothing_else() != 0) return fails("Linux can't keep it to the calls that Lean needs (seccomp)");
  execvp(words[2], words + 2);
  return fails(words[2]);
}
