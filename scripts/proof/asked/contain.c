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
#define REFUSE(call) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, call, 0, 1), ANSWER(SECCOMP_RET_ERRNO | EPERM)

/* The machine is asked first, so that no call goes by another machine's number. A thread is a clone that shares its process. clone3
   hides its flags from a filter, so it is missing here and the C library uses clone. */
static int starts_and_signals_nothing(void) {
  struct sock_filter program[] = {
      LOAD(arch),
      BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, MACHINE, 1, 0),
      ANSWER(SECCOMP_RET_KILL_PROCESS),
      LOAD(nr),
#if defined(__x86_64__)
      BPF_JUMP(BPF_JMP | BPF_JGE | BPF_K, 0x40000000, 0, 1),
      ANSWER(SECCOMP_RET_KILL_PROCESS),
      REFUSE(SYS_fork),
      REFUSE(SYS_vfork),
      REFUSE(SYS_chmod),
      REFUSE(SYS_chown),
      REFUSE(SYS_lchown),
#endif
      REFUSE(SYS_fchmod),
      REFUSE(SYS_fchmodat),
      REFUSE(SYS_fchown),
      REFUSE(SYS_fchownat),
      REFUSE(SYS_kill),
      REFUSE(SYS_pidfd_send_signal),
      REFUSE(SYS_rt_sigqueueinfo),
      REFUSE(SYS_ptrace),
      REFUSE(SYS_process_vm_writev),
      REFUSE(SYS_socket),
      REFUSE(SYS_io_uring_setup),
      BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_clone3, 0, 1),
      ANSWER(SECCOMP_RET_ERRNO | ENOSYS),
      BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_clone, 0, 3),
      LOAD(args[0]),
      BPF_JUMP(BPF_JMP | BPF_JSET | BPF_K, CLONE_THREAD, 1, 0),
      ANSWER(SECCOMP_RET_ERRNO | EPERM),
      ANSWER(SECCOMP_RET_ALLOW),
  };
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
  if (starts_and_signals_nothing() != 0) return fails("Linux can't keep it from starting a process (seccomp)");
  execvp(words[2], words + 2);
  return fails(words[2]);
}
