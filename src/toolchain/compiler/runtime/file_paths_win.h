// file_paths_win.h — the shell-free path builtins on Windows, included once by
// file_runtime.c after file_dirs_win.h (whose win_errno/win_attributes it
// reuses). The ANSI Win32 calls keep a path meaning what it means to
// readFile's fopen. Same contract as file_paths_posix.h (#519).
#ifndef OSPREY_FILE_PATHS_WIN_H
#define OSPREY_FILE_PATHS_WIN_H

static int path_absent(int err) { return err == ENOENT || err == ENOTDIR; }

// Attributes of `path` or INVALID_FILE_ATTRIBUTES with *err set; NULL is EINVAL.
static DWORD path_attributes(const char *path, int *err) {
  *err = path == NULL ? EINVAL : 0;
  return path == NULL ? INVALID_FILE_ATTRIBUTES : win_attributes(path, err);
}

static const char *path_kind_word(DWORD attributes) {
  return (attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 ? "symlink"
         : (attributes & FILE_ATTRIBUTE_DIRECTORY) != 0   ? "dir"
         : (attributes & FILE_ATTRIBUTE_DEVICE) != 0      ? "other"
                                                          : "file";
}

char *osprey_path_kind(const char *path) {
  osp_io_error_clear();
  int failure = 0;
  DWORD attributes = path_attributes(path, &failure);
  if (failure != 0 && !path_absent(failure)) {
    osp_io_error_set(OP_PATH_KIND, path, failure);
    return NULL;
  }
  return path_word(OP_PATH_KIND, path, failure != 0 ? "missing" : path_kind_word(attributes));
}

// Windows has no permission bits: a read-only file is 0444, anything else
// 0666, and a directory adds the search bits. No file is executable.
int64_t osprey_file_mode(const char *path) {
  osp_io_error_clear();
  int failure = 0;
  DWORD attributes = path_attributes(path, &failure);
  if (failure != 0) {
    osp_io_error_set(OP_FILE_MODE, path, failure);
    return -1;
  }
  int64_t mode = (attributes & FILE_ATTRIBUTE_READONLY) != 0 ? 0444 : 0666;
  return (attributes & FILE_ATTRIBUTE_DIRECTORY) != 0 ? mode | 0111 : mode;
}

// The hard-link count from the open file's information, without following a
// reparse point; -1 with *err set when the path cannot be opened.
static int64_t win_links(const char *path, int *err) {
  HANDLE file = CreateFileA(path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL, OPEN_EXISTING,
                            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
  BY_HANDLE_FILE_INFORMATION info;
  BOOL known = file != INVALID_HANDLE_VALUE && GetFileInformationByHandle(file, &info);
  *err = known ? 0 : win_errno(GetLastError());
  if (file != INVALID_HANDLE_VALUE) {
    (void)CloseHandle(file);
  }
  return known ? (int64_t)info.nNumberOfLinks : -1;
}

int64_t osprey_link_count(const char *path) {
  osp_io_error_clear();
  int failure = path == NULL ? EINVAL : 0;
  int64_t links = path == NULL ? -1 : win_links(path, &failure);
  if (failure != 0) {
    osp_io_error_set(OP_LINK_COUNT, path, failure);
    return -1;
  }
  return links;
}

// Iterative removal work stack: avoids OSP_PATH_MAX recursion frames and keeps
// at most one FindFirstFile handle open regardless of directory depth.
typedef struct {
  char **paths;
  unsigned char *ready;
  size_t len;
  size_t cap;
} WinRemoveWork;

static int win_work_grow(WinRemoveWork *work) {
  size_t next = work->cap ? work->cap * 2 : 16;
  char **paths = (char **)realloc(work->paths, next * sizeof *paths);
  if (!paths) {
    return ENOMEM;
  }
  work->paths = paths;
  unsigned char *flags = (unsigned char *)realloc(work->ready, next * sizeof *flags);
  if (!flags) {
    return ENOMEM;
  }
  work->ready = flags;
  work->cap = next;
  return 0;
}

static int win_work_push(WinRemoveWork *work, const char *path, unsigned char ready) {
  if (work->len == work->cap && win_work_grow(work) != 0) {
    return ENOMEM;
  }
  char *copy = strdup(path);
  if (!copy) {
    return ENOMEM;
  }
  work->paths[work->len] = copy;
  work->ready[work->len] = ready;
  work->len++;
  return 0;
}

static void win_work_free(WinRemoveWork *work) {
  for (size_t i = 0; i < work->len; i++) {
    free(work->paths[i]);
  }
  free(work->paths);
  free(work->ready);
}

static int win_queue_children(WinRemoveWork *work, const char *dir) {
  WIN32_FIND_DATAA found;
  int failure = 0;
  HANDLE search = win_open_search(dir, &found, &failure);
  if (search == INVALID_HANDLE_VALUE) {
    return failure;
  }
  char *child = (char *)malloc(OSP_PATH_MAX);
  failure = child ? win_work_push(work, dir, 1) : ENOMEM;
  do {
    if (failure == 0 && strcmp(found.cFileName, ".") != 0 && strcmp(found.cFileName, "..") != 0) {
      failure = osp_path_child(child, OSP_PATH_MAX, dir, found.cFileName) == 0 ? ENAMETOOLONG
                                                                               : win_work_push(work, child, 0);
    }
  } while (failure == 0 && FindNextFileA(search, &found));
  DWORD last = failure == 0 ? GetLastError() : ERROR_NO_MORE_FILES;
  free(child);
  (void)FindClose(search);
  return failure != 0 ? failure : last == ERROR_NO_MORE_FILES ? 0 : win_errno(last);
}

static int win_remove_leaf(const char *path, DWORD attributes) {
  if ((attributes & FILE_ATTRIBUTE_READONLY) != 0) {
    (void)SetFileAttributesA(path, attributes & ~(DWORD)FILE_ATTRIBUTE_READONLY);
  }
  if ((attributes & FILE_ATTRIBUTE_DIRECTORY) == 0) {
    return DeleteFileA(path) ? 0 : win_errno(GetLastError());
  }
  return RemoveDirectoryA(path) ? 0 : win_errno(GetLastError());
}

static int win_remove_single(const char *path) {
  int failure = 0;
  DWORD attributes = win_attributes(path, &failure);
  if (failure != 0) {
    return path_absent(failure) ? 0 : failure;
  }
  return win_walkable_dir(attributes) ? EISDIR : win_remove_leaf(path, attributes);
}

static int win_remove_step(WinRemoveWork *work, const char *path, unsigned char ready) {
  if (ready) {
    return RemoveDirectoryA(path) ? 0 : win_errno(GetLastError());
  }
  int failure = 0;
  DWORD attributes = win_attributes(path, &failure);
  if (failure != 0) {
    return path_absent(failure) ? 0 : failure;
  }
  if ((attributes & FILE_ATTRIBUTE_READONLY) != 0) {
    (void)SetFileAttributesA(path, attributes & ~(DWORD)FILE_ATTRIBUTE_READONLY);
  }
  return win_walkable_dir(attributes) ? win_queue_children(work, path)
                                      : win_remove_leaf(path, attributes & ~(DWORD)FILE_ATTRIBUTE_READONLY);
}

static int win_remove_tree(const char *root) {
  WinRemoveWork work = {0};
  int failure = win_work_push(&work, root, 0);
  while (failure == 0 && work.len > 0) {
    work.len--;
    char *path = work.paths[work.len];
    failure = win_remove_step(&work, path, work.ready[work.len]);
    free(path);
  }
  win_work_free(&work);
  return failure;
}

int64_t osprey_remove_file(const char *path) {
  osp_io_error_clear();
  return path_done(OP_REMOVE_FILE, path, path == NULL ? EINVAL : win_remove_single(path));
}

int64_t osprey_remove_tree(const char *path) {
  osp_io_error_clear();
  return path_done(OP_REMOVE_TREE, path, path == NULL ? EINVAL : win_remove_tree(path));
}

// MOVEFILE_REPLACE_EXISTING gives rename(2)'s replace-the-target contract.
int64_t osprey_rename_path(const char *from, const char *to) {
  osp_io_error_clear();
  int failure = from == NULL || to == NULL                                     ? EINVAL
                : MoveFileExA(from, to, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) ? 0
                                                                               : win_errno(GetLastError());
  return path_done(OP_RENAME_PATH, from, failure);
}

// CreateDirectory fails when anything exists at `path`, the exclusive claim;
// the new directory inherits the parent's ACL (the per-user temp directory's
// is owner-only).
int64_t osprey_make_dir_exclusive(const char *path) {
  osp_io_error_clear();
  int failure = path == NULL || path[0] == '\0' ? EINVAL : CreateDirectoryA(path, NULL) ? 0 : win_errno(GetLastError());
  return path_done(OP_MAKE_DIR_EXCLUSIVE, path, failure);
}

#endif // OSPREY_FILE_PATHS_WIN_H
