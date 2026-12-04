// Spec-driven permutations for a folder's entries [FFI-FILE-SERVER-FOLDER],
// included by file_server_link_tests.c (size budget): "A symbolic link found
// at lookup gives 404" for every shape of link, to a file inside the folder,
// outside it, missing, relative, chained, named like a segment or aimed at a
// device; an entry that opens but is not a regular file is refused (a
// subfolder, a FIFO, a socket); and a hard link is the regular file it is.
#ifndef OSPREY_FILE_SERVER_LINK_SPEC_TESTS_H
#define OSPREY_FILE_SERVER_LINK_SPEC_TESTS_H

#include <sys/socket.h>
#include <sys/un.h>

// `folder/name` into `out`; a path that does not fit fails the suite, never a
// truncated path that names some other entry.
static void join_path(char *out, size_t size, const char *folder, const char *name) {
  int n = snprintf(out, size, "%s/%s", folder, name);
  assert(n >= 0 && (size_t)n < size);
}

// GET and HEAD of `name` answer 404 with no body, by name and status line.
static void expect_entry_refused(int64_t port, const char *name) {
  char get[128], head[128];
  snprintf(get, sizeof get, "GET /%s HTTP/1.1\r\n\r\n", name);
  snprintf(head, sizeof head, "HEAD /%s HTTP/1.1\r\n\r\n", name);
  const Exchange refused[] = {{get, 404, {"HTTP/1.1 404 Not Found\r\n", "Content-Length: 0\r\n"}, NULL, 0, 0},
                             {head, 404, {"HTTP/1.1 404 Not Found\r\n", "Content-Length: 0\r\n"}, NULL, 0, 0}};
  expect_exchanges(port, refused, 2);
}

// One symbolic link of every shape: the entry is a link, so it is refused
// whatever it points at.
typedef enum {
  TO_INSIDE,      // a file the folder serves
  TO_OUTSIDE,     // a file outside the folder
  DANGLING,       // nothing
  TO_A_LINK,      // another link
  RELATIVE,       // a relative target that climbs out
  RELATIVE_INSIDE, // a relative target that climbs out and back in
  TO_A_DEVICE,    // /dev/null
  TO_A_SYSTEM_FILE, // /etc/passwd
  TO_A_DIRECTORY, // a directory outside the folder
  TO_THE_FOLDER,  // the served folder itself
  TO_THE_PARENT,  // its parent
} LinkKind;

static const struct {
  const char *name;
  LinkKind kind;
} LINKS[] = {
    {"inside.txt", TO_INSIDE},           {"outside.txt", TO_OUTSIDE},
    {"missing.txt", DANGLING},           {"chain.txt", TO_A_LINK},
    {"seg00000.ts", TO_INSIDE},          {"relative.txt", RELATIVE},
    {"device.txt", TO_A_DEVICE},         {"passwd.txt", TO_A_SYSTEM_FILE},
    {"tmp.txt", TO_A_DIRECTORY},         {"self.txt", TO_THE_FOLDER},
    {"up.txt", TO_THE_PARENT},           {"back-in.txt", RELATIVE_INSIDE},
    {"list.m3u8", TO_INSIDE},            {"seg00001.ts", DANGLING},
    {"x.ts", TO_THE_FOLDER},             {"y.m3u8", TO_THE_PARENT},
    {"z", DANGLING},                     {"w.bin", TO_A_DIRECTORY},
};

static void make_case_link(const char *folder, const char *outside, LinkKind kind, const char *link) {
  char target[512], basename[256];
  snprintf(target, sizeof target, "%s", folder);
  snprintf(basename, sizeof basename, "%s", strrchr(folder, '/') + 1);
  switch (kind) {
  case TO_INSIDE:
    join_path(target, sizeof target, folder, "spec-plain.txt");
    make_link(target, link);
    return;
  case TO_OUTSIDE:
    make_link(outside, link);
    return;
  case DANGLING:
    assert(symlink("/nonexistent/osprey-target", link) == 0);
    return;
  case TO_A_LINK:
    join_path(target, sizeof target, folder, "inside.txt");
    make_link(target, link);
    return;
  case RELATIVE:
    make_link("../outside.txt", link);
    return;
  case RELATIVE_INSIDE:
    snprintf(target, sizeof target, "../%s/spec-plain.txt", basename);
    make_link(target, link);
    return;
  case TO_A_DEVICE:
    make_link("/dev/null", link);
    return;
  case TO_A_SYSTEM_FILE:
    make_link("/etc/passwd", link);
    return;
  case TO_A_DIRECTORY:
    make_link("/tmp", link);
    return;
  case TO_THE_FOLDER:
    make_link(folder, link);
    return;
  case TO_THE_PARENT:
    make_link("..", link);
    return;
  }
  assert(0 && "every link kind is made");
}

static void check_every_link_is_refused(const char *folder, int64_t port) {
  char outside[512], link[512], outer[512];
  write_text(folder, "spec-plain.txt", "plain");
  write_outside(outside, sizeof outside, "osprey-net-link-outside");
  snprintf(outer, sizeof outer, "%s", folder);
  *strrchr(outer, '/') = '\0';
  write_text(outer, "outside.txt", "outside"); // where ../outside.txt climbs to
  for (size_t i = 0; i < sizeof LINKS / sizeof LINKS[0]; i++) {
    join_path(link, sizeof link, folder, LINKS[i].name);
    make_case_link(folder, outside, LINKS[i].kind, link);
  }
  for (size_t i = 0; i < sizeof LINKS / sizeof LINKS[0]; i++) {
    expect_entry_refused(port, LINKS[i].name);
    join_path(link, sizeof link, folder, LINKS[i].name);
    assert(unlink(link) == 0);
  }
  static const Exchange still_served[] = {{"GET /spec-plain.txt HTTP/1.1\r\n\r\n", 200, {NULL}, "plain", 0, 0}};
  expect_exchanges(port, still_served, 1);
  unlink(outside);
  join_path(link, sizeof link, folder, "spec-plain.txt");
  assert(unlink(link) == 0);
  join_path(link, sizeof link, outer, "outside.txt");
  assert(unlink(link) == 0);
}

// An entry that opens but is not a regular file is refused: a subfolder named
// like a segment, a FIFO named like a playlist, and a socket named like a segment.
static void make_non_regular_entries(const char *folder) {
  char path[512];
  struct sockaddr_un address = {.sun_family = AF_UNIX};
  int sock;
  join_path(path, sizeof path, folder, "seg00001.ts");
  fs_make_folder(path);
  join_path(path, sizeof path, folder, "dir.ts");
  fs_make_folder(path);
  join_path(path, sizeof path, folder, "dir.ts");
  write_text(path, "inner.ts", "inner");
  join_path(path, sizeof path, folder, "list.m3u8");
  fs_make_folder(path);
  join_path(path, sizeof path, folder, "pipe.m3u8");
  assert(mkfifo(path, 0600) == 0);
  join_path(path, sizeof path, folder, "sock.ts");
  sock = socket(AF_UNIX, SOCK_STREAM, 0);
  assert(sock >= 0);
  int n = snprintf(address.sun_path, sizeof address.sun_path, "%s", path);
  assert(n >= 0 && (size_t)n < sizeof address.sun_path);
  assert(bind(sock, (struct sockaddr *)&address, sizeof address) == 0);
  close(sock);
}

static void remove_non_regular_entries(const char *folder) {
  char path[512];
  static const char *const dirs[] = {"seg00001.ts", "dir.ts", "list.m3u8"};
  static const char *const files[] = {"dir.ts/inner.ts", "pipe.m3u8", "sock.ts"};
  for (size_t i = 0; i < 3; i++) {
    join_path(path, sizeof path, folder, files[i]);
    assert(unlink(path) == 0);
  }
  for (size_t i = 0; i < 3; i++) {
    join_path(path, sizeof path, folder, dirs[i]);
    assert(rmdir(path) == 0);
  }
}

static void check_non_regular_entries_are_refused(const char *folder, int64_t port) {
  static const char *const names[] = {"seg00001.ts", "dir.ts",     "dir.ts/inner.ts", "list.m3u8",
                                      "pipe.m3u8",      "sock.ts"};
  make_non_regular_entries(folder);
  for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
    expect_entry_refused(port, names[i]);
  }
  remove_non_regular_entries(folder);
}

// A hard link is the regular file it is: an entry of the folder, served whole
// and by range like any other file.
static void check_a_hard_link_is_served(const char *folder, int64_t port) {
  char plain[512], hard[512];
  write_text(folder, "spec-hard-source.txt", "plain");
  join_path(plain, sizeof plain, folder, "spec-hard-source.txt");
  join_path(hard, sizeof hard, folder, "spec-hard.txt");
  assert(link(plain, hard) == 0);
  static const Exchange served[] = {
      {"GET /spec-hard.txt HTTP/1.1\r\n\r\n", 200, {"Content-Type: application/octet-stream\r\n"}, "plain", 0, 0},
      {"GET /spec-hard.txt HTTP/1.1\r\nRange: bytes=1-2\r\n\r\n", 206, {"Content-Range: bytes 1-2/5\r\n"}, "la", 0, 0},
      {"GET /spec-hard.txt HTTP/1.1\r\nRange: bytes=0-4\r\n\r\n", 206, {"Content-Range: bytes 0-4/5\r\n"}, "plain", 0, 0},
      {"HEAD /spec-hard.txt HTTP/1.1\r\n\r\n", 200, {"Content-Length: 5\r\n"}, NULL, 0, 0},
      {"GET /spec-hard.txt HTTP/1.1\r\nRange: bytes=5-\r\n\r\n", 416, {"Content-Range: bytes */5\r\n"}, NULL, 0, 0},
  };
  expect_exchanges(port, served, sizeof served / sizeof served[0]);
  assert(unlink(hard) == 0 && unlink(plain) == 0);
}

void run_file_server_link_spec_tests(const char *folder, int64_t port) {
  check_every_link_is_refused(folder, port);
  check_non_regular_entries_are_refused(folder, port);
  check_a_hard_link_is_served(folder, port);
  printf("  ok  file server link spec permutations\n");
}

#endif // OSPREY_FILE_SERVER_LINK_SPEC_TESTS_H
