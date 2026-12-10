// file_paths_posix.h — the shell-free path builtins on POSIX hosts, included
// once by file_runtime.c beside listDir/kindOf/makeDir. Every call is one
// syscall family (lstat, unlink, rmdir, rename, mkdir), never a shell, so a
// program means the same thing on every host (#519). Implements
// [BUILTIN-FILE-REMOVE], [BUILTIN-FILE-REMOVE-TREE], [BUILTIN-FILE-RENAME],
// [BUILTIN-FILE-PATHKIND], [BUILTIN-FILE-MODE], [BUILTIN-FILE-LINKS],
// [BUILTIN-FILE-MAKEDIR-EXCLUSIVE].
#ifndef OSPREY_FILE_PATHS_POSIX_H
#define OSPREY_FILE_PATHS_POSIX_H

#include <unistd.h>

// An errno that says the path is not there: absent, or a component is a file.
static int path_absent(int err) { return err == ENOENT || err == ENOTDIR; }

// lstat into `info`: 0, or the errno. A NULL path is EINVAL.
static int path_lstat(const char *path, struct stat *info) {
  if (path == NULL) {
    return EINVAL;
  }
  return lstat(path, info) == 0 ? 0 : errno;
}

// The kind word for an lstat mode: a symlink is never followed.
static const char *path_kind_word(mode_t mode) {
  return S_ISLNK(mode) ? "symlink" : S_ISDIR(mode) ? "dir" : S_ISREG(mode) ? "file" : "other";
}

char *osprey_path_kind(const char *path) {
  osp_io_error_clear();
  struct stat info;
  int failure = path_lstat(path, &info);
  if (failure != 0 && !path_absent(failure)) {
    osp_io_error_set(OP_PATH_KIND, path, failure);
    return NULL;
  }
  return path_word(OP_PATH_KIND, path, failure != 0 ? "missing" : path_kind_word(info.st_mode));
}

int64_t osprey_file_mode(const char *path) {
  osp_io_error_clear();
  struct stat info;
  int failure = path_lstat(path, &info);
  if (failure != 0) {
    osp_io_error_set(OP_FILE_MODE, path, failure);
    return -1;
  }
  return (int64_t)(info.st_mode & 07777);
}

int64_t osprey_link_count(const char *path) {
  osp_io_error_clear();
  struct stat info;
  int failure = path_lstat(path, &info);
  if (failure != 0) {
    osp_io_error_set(OP_LINK_COUNT, path, failure);
    return -1;
  }
  return (int64_t)info.st_nlink;
}

int64_t osprey_remove_file(const char *path) {
  osp_io_error_clear();
  int failure = path == NULL ? EINVAL : unlink(path) == 0 ? 0 : errno;
  return path_done(OP_REMOVE_FILE, path, path_absent(failure) ? 0 : failure);
}

static int remove_entry(const char *path);

// Every entry under the directory `path`, removed depth first; 0 or the errno.
static int remove_children(const char *path) {
  DIR *dir = opendir(path);
  if (dir == NULL) {
    return errno;
  }
  char child[OSP_PATH_MAX];
  int failure = 0;
  for (struct dirent *entry; failure == 0 && (errno = 0, entry = readdir(dir)) != NULL;) {
    if (!is_dot_entry(entry->d_name)) {
      failure = osp_path_child(child, sizeof child, path, entry->d_name) == 0 ? ENAMETOOLONG : remove_entry(child);
    }
  }
  failure = failure != 0 ? failure : errno;
  (void)closedir(dir);
  return failure;
}

// One path removed: a directory after its children, anything else (a symlink
// included, never followed) by unlink. 0, or the errno.
static int remove_entry(const char *path) {
  struct stat info;
  int failure = path_lstat(path, &info);
  if (failure != 0) {
    return path_absent(failure) ? 0 : failure;
  }
  if (!S_ISDIR(info.st_mode)) {
    return unlink(path) == 0 ? 0 : errno;
  }
  failure = remove_children(path);
  return failure != 0 ? failure : rmdir(path) == 0 ? 0 : errno;
}

int64_t osprey_remove_tree(const char *path) {
  osp_io_error_clear();
  return path_done(OP_REMOVE_TREE, path, path == NULL ? EINVAL : remove_entry(path));
}

int64_t osprey_rename_path(const char *from, const char *to) {
  osp_io_error_clear();
  int failure = from == NULL || to == NULL ? EINVAL : rename(from, to) == 0 ? 0 : errno;
  return path_done(OP_RENAME_PATH, from, failure);
}

int64_t osprey_make_dir_exclusive(const char *path) {
  osp_io_error_clear();
  int failure = path == NULL ? EINVAL : mkdir(path, 0700) == 0 ? 0 : errno;
  return path_done(OP_MAKE_DIR_EXCLUSIVE, path, failure);
}

#endif // OSPREY_FILE_PATHS_POSIX_H
