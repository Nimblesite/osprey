// process_tree_posix.h — a spawned tree ends whole, including descendants
// that left its process group with setsid() or setpgid(0, 0)
// [BUILTIN-PROCESS-TREE] (#787). POSIX only; Windows holds the whole tree in
// a Job Object.
//
// A process group is not a tree: a descendant in a new session or group is
// out of reach of kill(-group). So the tree is frozen first: SIGSTOP to the
// group, then to every process whose parent or group is already in the set,
// over fresh process-table snapshots until one adds nothing. A stopped
// process cannot fork, and its children keep it as their parent, so nothing
// leaves the set while it grows. Then every member gets SIGKILL. A
// descendant whose parent exited before the freeze belongs to init and is
// beyond reach.
//
// Included once by system_runtime.c's POSIX half, before the spawn code.
#ifndef OSPREY_PROCESS_TREE_POSIX_H
#define OSPREY_PROCESS_TREE_POSIX_H

typedef struct {
  pid_t *pids;
  size_t count;
  size_t capacity;
} TreeSet;

#ifdef OSP_SYMBOLIC
// The symbolic runtime never gets this far: fork is unmodelled and stops the
// path first [SYMEX-MOCK-UNSUPPORTED].
static TreeSet tree_freeze(pid_t leader) {
  (void)leader;
  return (TreeSet){NULL, 0, 0};
}
static void tree_end_members(TreeSet *set) { (void)set; }
#else
#ifdef __APPLE__
#include <libproc.h>
#else
#include <dirent.h>
#endif

// Snapshots that may add members before the freeze is taken as complete.
#define TREE_MAX_ROUNDS 64

typedef struct {
  pid_t pid;
  pid_t parent;
  pid_t group;
} TreeEntry;

static bool tree_has(const TreeSet *set, pid_t pid) {
  for (size_t i = 0; i < set->count; i++) {
    if (set->pids[i] == pid)
      return true;
  }
  return false;
}

static bool tree_add(TreeSet *set, pid_t pid) {
  if (set->count == set->capacity) {
    size_t grown = set->capacity ? set->capacity * 2 : 64;
    pid_t *pids = realloc(set->pids, grown * sizeof(pid_t));
    if (!pids)
      return false;
    set->pids = pids;
    set->capacity = grown;
  }
  set->pids[set->count++] = pid;
  return true;
}

#ifdef __APPLE__
// Every process's parent and group; the count, or 0 when unavailable.
static size_t tree_snapshot(TreeEntry **entries) {
  int listed = proc_listallpids(NULL, 0);
  size_t room = listed > 0 ? (size_t)listed + 64 : 0;
  pid_t *pids = room ? malloc(room * sizeof(pid_t)) : NULL;
  *entries = room ? malloc(room * sizeof(TreeEntry)) : NULL;
  int got = pids && *entries ? proc_listallpids(pids, (int)(room * sizeof(pid_t))) : 0;
  size_t count = 0;
  for (int i = 0; i < got; i++) {
    struct proc_bsdshortinfo info;
    if (proc_pidinfo(pids[i], PROC_PIDT_SHORTBSDINFO, 0, &info, sizeof info) == sizeof info)
      (*entries)[count++] = (TreeEntry){pids[i], (pid_t)info.pbsi_ppid, (pid_t)info.pbsi_pgid};
  }
  free(pids);
  return count;
}
#else
// One /proc/<pid>/stat: "pid (comm) state ppid pgrp ...", comm may hold ')'.
static bool tree_read_stat(const char *pid_text, TreeEntry *entry) {
  char path[64];
  char text[512];
  snprintf(path, sizeof path, "/proc/%s/stat", pid_text);
  int fd = open(path, O_RDONLY | O_CLOEXEC);
  ssize_t got = fd >= 0 ? read(fd, text, sizeof text - 1) : -1;
  if (fd >= 0)
    close(fd);
  text[got > 0 ? got : 0] = '\0';
  const char *rest = strrchr(text, ')');
  long parent = 0;
  long group = 0;
  if (!rest || sscanf(rest + 1, " %*c %ld %ld", &parent, &group) != 2)
    return false;
  *entry = (TreeEntry){(pid_t)atol(pid_text), (pid_t)parent, (pid_t)group};
  return true;
}

// Every process's parent and group; the count, or 0 when unavailable.
static size_t tree_snapshot(TreeEntry **entries) {
  DIR *proc = opendir("/proc");
  size_t count = 0;
  size_t room = 0;
  *entries = NULL;
  for (struct dirent *item = proc ? readdir(proc) : NULL; item; item = readdir(proc)) {
    if (item->d_name[0] < '0' || item->d_name[0] > '9')
      continue;
    if (count == room) {
      room = room ? room * 2 : 1024;
      TreeEntry *grown = realloc(*entries, room * sizeof(TreeEntry));
      if (!grown)
        break;
      *entries = grown;
    }
    count += tree_read_stat(item->d_name, &(*entries)[count]);
  }
  if (proc)
    closedir(proc);
  return count;
}
#endif

// Stops and adds every entry whose parent is in the set or whose group a
// member leads; whether one was added. Repeats over the snapshot, whose order is arbitrary.
static bool tree_grow(TreeSet *set, const TreeEntry *entries, size_t count) {
  bool added = false;
  bool again = true;
  while (again) {
    again = false;
    for (size_t i = 0; i < count; i++) {
      const TreeEntry *e = &entries[i];
      // A group led by a member holds the orphans of a member that left
      // with setsid() and exited: their parent is init, their group is not.
      if (osp_tree_should_add(tree_has(set, e->group), tree_has(set, e->parent),
                              e->pid == getpid(), tree_has(set, e->pid)) &&
          tree_add(set, e->pid)) {
        (void)kill(e->pid, SIGSTOP);
        again = added = true;
      }
    }
  }
  return added;
}

// Freezes the tree led by `leader` (also its group id) and returns its
// members, the leader first. Caller frees `set->pids`.
static TreeSet tree_freeze(pid_t leader) {
  TreeSet set = {NULL, 0, 0};
  (void)kill(-leader, SIGSTOP);
  // Out of memory: the group signal alone ends what it can, as before.
  bool grew = tree_add(&set, leader);
  for (int round = 0; osp_tree_freeze_more(grew, round, TREE_MAX_ROUNDS); round++) {
    TreeEntry *entries = NULL;
    size_t count = tree_snapshot(&entries);
    grew = tree_grow(&set, entries, count);
    free(entries);
  }
  return set;
}

// Ends every frozen member but the leader, whose SIGKILL goes with its
// group so the caller can tell a refused kill.
static void tree_end_members(TreeSet *set) {
  for (size_t i = 1; i < set->count; i++)
    (void)kill(set->pids[i], SIGKILL);
  free(set->pids);
  set->pids = NULL;
}

#endif // OSP_SYMBOLIC
#endif // OSPREY_PROCESS_TREE_POSIX_H
