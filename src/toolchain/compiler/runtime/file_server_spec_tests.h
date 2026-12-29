// Spec-driven permutations for the one-file server [FFI-FILE-SERVER] and the
// folder server's types [FFI-FILE-SERVER-FOLDER], included by
// file_server_tests.c (size budget): every range form and edge, every method
// and path that is not GET or HEAD of /media, every status line, every stop
// on nothing, the port and slot reused at once, and every extension a folder
// types its files by.
#ifndef OSPREY_FILE_SERVER_SPEC_TESTS_H
#define OSPREY_FILE_SERVER_SPEC_TESTS_H

// "GET returns 200 with the whole file, or 206 with Content-Range for
// Range: bytes=start- or bytes=start-end (an end past the file is clamped). A
// start past the end gives 416": each edge of a 200000-byte file.
static const Exchange RANGE_CASES[] = {
    {"GET /media HTTP/1.1\r\nRange: bytes=0-0\r\n\r\n", 206, {"Content-Range: bytes 0-0/200000\r\n", "Content-Length: 1\r\n"}, NULL, 0, 1},
    {"GET /media HTTP/1.1\r\nRange: bytes=199999-199999\r\n\r\n", 206, {"Content-Range: bytes 199999-199999/200000\r\n"}, NULL, 199999, 1},
    {"GET /media HTTP/1.1\r\nRange: bytes=199999-\r\n\r\n", 206, {"Content-Range: bytes 199999-199999/200000\r\n"}, NULL, 199999, 1},
    {"GET /media HTTP/1.1\r\nRange: bytes=0-199999\r\n\r\n", 206, {"Content-Range: bytes 0-199999/200000\r\n"}, NULL, 0, MEDIA_BYTES},
    {"GET /media HTTP/1.1\r\nRange: bytes=0-200000\r\n\r\n", 206, {"Content-Range: bytes 0-199999/200000\r\n"}, NULL, 0, MEDIA_BYTES},
    {"GET /media HTTP/1.1\r\nRange: bytes=0-999999\r\n\r\n", 206, {"Content-Range: bytes 0-199999/200000\r\n"}, NULL, 0, MEDIA_BYTES},
    {"GET /media HTTP/1.1\r\nRange: bytes=200000-\r\n\r\n", 416, {"Content-Range: bytes */200000\r\n"}, NULL, 0, 0},
    {"GET /media HTTP/1.1\r\nRange: bytes=200000-200000\r\n\r\n", 416, {"Content-Range: bytes */200000\r\n"}, NULL, 0, 0},
    {"GET /media HTTP/1.1\r\nRange: bytes=999999-\r\n\r\n", 416, {"Content-Range: bytes */200000\r\n"}, NULL, 0, 0},
    {"GET /media HTTP/1.1\r\nRange: bytes=100-99\r\n\r\n", 416, {"Content-Range: bytes */200000\r\n"}, NULL, 0, 0},
    {"GET /media HTTP/1.1\r\nRange: bytes=100-100\r\n\r\n", 206, {"Content-Range: bytes 100-100/200000\r\n"}, NULL, 100, 1},
    {"GET /media HTTP/1.1\r\nRange: bytes=199998-199999\r\n\r\n", 206, {"Content-Range: bytes 199998-199999/200000\r\n"}, NULL, 199998, 2},
    {"GET /media HTTP/1.1\r\nRange: bytes=0-\r\n\r\n", 206, {"Content-Range: bytes 0-199999/200000\r\n"}, NULL, 0, MEDIA_BYTES},
    {"GET /media HTTP/1.1\r\nRange: bytes=1-1\r\n\r\n", 206, {"Content-Range: bytes 1-1/200000\r\n"}, NULL, 1, 1},
    {"HEAD /media HTTP/1.1\r\nRange: bytes=0-9\r\n\r\n", 206, {"Content-Range: bytes 0-9/200000\r\n", "Content-Length: 10\r\n"}, NULL, 0, 0},
    {"HEAD /media HTTP/1.1\r\nRange: bytes=300000-\r\n\r\n", 416, {"Content-Range: bytes */200000\r\n"}, NULL, 0, 0},
};

// "HEAD sends headers only. Any other path gives 404, any other method 405":
// methods are case-sensitive tokens, so `get` is another method.
static const Exchange METHOD_CASES[] = {
    {"HEAD /media HTTP/1.1\r\nRange: bytes=0-9\r\n\r\n", 206, {"Content-Type: audio/mpeg\r\n", "Accept-Ranges: bytes\r\n"}, NULL, 0, 0},
    {"get /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"Get /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"PUT /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"DELETE /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"OPTIONS /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"PATCH /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"HEADX /media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
    {"/media HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
};

// "The file is served at /media only": every other target, in any spelling.
static const char *const OTHER_PATHS[] = {
    "/media/", "//media", "/MEDIA", "/Media", "/media?x=1", "/media#", "/medial", "/med", "/", "/media.html",
    "/./media", "/x/../media", "*", "media",
};

static void expect_other_paths_refused(int64_t port) {
  for (size_t i = 0; i < sizeof OTHER_PATHS / sizeof OTHER_PATHS[0]; i++) {
    char get[128], head[128];
    snprintf(get, sizeof get, "GET %s HTTP/1.1\r\n\r\n", OTHER_PATHS[i]);
    snprintf(head, sizeof head, "HEAD %s HTTP/1.1\r\n\r\n", OTHER_PATHS[i]);
    const Exchange refused[] = {{get, 404, {NULL}, NULL, 0, 0}, {head, 404, {NULL}, NULL, 0, 0}};
    expect_exchanges(port, refused, 2);
  }
}

// Every status the server answers with is Node's reason phrase on its line.
static const struct {
  const char *request;
  const char *line;
} STATUS_LINES[] = {
    {"GET /media HTTP/1.1\r\n\r\n", "HTTP/1.1 200 OK\r\n"},
    {"GET /media HTTP/1.1\r\nRange: bytes=0-0\r\n\r\n", "HTTP/1.1 206 Partial Content\r\n"},
    {"GET /media HTTP/1.1\r\nRange: bytes=999999-\r\n\r\n", "HTTP/1.1 416 Range Not Satisfiable\r\n"},
    {"GET /x HTTP/1.1\r\n\r\n", "HTTP/1.1 404 Not Found\r\n"},
    {"POST /media HTTP/1.1\r\n\r\n", "HTTP/1.1 405 Method Not Allowed\r\n"},
    {"garbage\r\n\r\n", "HTTP/1.1 400 Bad Request\r\n"},
    {"\r\n\r\n", "HTTP/1.1 400 Bad Request\r\n"},
};

static void expect_status_lines(int64_t port) {
  for (size_t i = 0; i < sizeof STATUS_LINES / sizeof STATUS_LINES[0]; i++) {
    Reply reply;
    fetch((int)port, STATUS_LINES[i].request, &reply);
    assert(strncmp(reply.headers, STATUS_LINES[i].line, strlen(STATUS_LINES[i].line)) == 0);
    assert(strstr(reply.headers, "Connection: close\r\n") && "every reply closes the connection");
    free(reply.body);
  }
}

// "fileServerStop returns 0, or -1 when no server runs on that port ... so its
// port and slot can be reused at once": nothing runs on any of these, and the
// stopped slot serves again.
static const int64_t NOTHING_RUNNING[] = {0, -1, 65536, INT64_MAX, INT64_MIN};

static void check_stop_on_nothing(int64_t live) {
  char type[] = "audio/mpeg";
  for (size_t i = 0; i < sizeof NOTHING_RUNNING / sizeof NOTHING_RUNNING[0]; i++) {
    assert(OSP_REFUSED(osprey_file_server_stop(NOTHING_RUNNING[i]), -1, "fileServerStop", "no server runs on that port"));
  }
  assert(osprey_file_server_stop(live) == 0);
  assert(OSP_REFUSED(osprey_file_server_stop(live), -1, "fileServerStop", "no server runs on that port") && "twice is no server");
  int64_t again = start_server(media_path, type);
  Reply reply;
  fetch((int)again, "GET /media HTTP/1.1\r\nRange: bytes=0-0\r\n\r\n", &reply);
  assert(reply.status == 206 && "the slot and path serve again at once");
  assert(osprey_file_server_stop(again) == 0);
  free(reply.body);
}

// [FFI-FILE-SERVER-FOLDER] "/<name> answers that file, typed by its extension
// (.m3u8 as application/vnd.apple.mpegurl, .ts as video/mp2t, anything else as
// application/octet-stream) ... Ranges, HEAD and the status codes are the same
// as for one file."
static const struct {
  const char *name;
  const char *type;
} FOLDER_TYPES[] = {
    {"list.m3u8", "application/vnd.apple.mpegurl"}, {"seg.ts", "video/mp2t"},
    {"clip.mp4", "application/octet-stream"},       {"notes.txt", "application/octet-stream"},
    {"data.bin", "application/octet-stream"},       {"noext", "application/octet-stream"},
    {"list.m3u8.bak", "application/octet-stream"},  {"clip.TS", "application/octet-stream"},
};

static void check_folder_types_and_statuses(char *folder) {
  static const char text[] = "0123456789";
  int64_t port;
  for (size_t i = 0; i < sizeof FOLDER_TYPES / sizeof FOLDER_TYPES[0]; i++) {
    write_text(folder, FOLDER_TYPES[i].name, text);
  }
  port = start_folder_server(folder);
  for (size_t i = 0; i < sizeof FOLDER_TYPES / sizeof FOLDER_TYPES[0]; i++) {
    char get[160], type[96];
    snprintf(get, sizeof get, "GET /%s HTTP/1.1\r\n\r\n", FOLDER_TYPES[i].name);
    snprintf(type, sizeof type, "Content-Type: %s\r\n", FOLDER_TYPES[i].type);
    const Exchange served[] = {{get, 200, {type, "Accept-Ranges: bytes\r\n"}, text, 0, 0}};
    expect_exchanges(port, served, 1);
  }
  static const Exchange same_as_one_file[] = {
      {"GET /seg.ts HTTP/1.1\r\nRange: bytes=3-5\r\n\r\n", 206, {"Content-Range: bytes 3-5/10\r\n", "Content-Type: video/mp2t\r\n"}, "345", 0, 0},
      {"GET /seg.ts HTTP/1.1\r\nRange: bytes=10-\r\n\r\n", 416, {"Content-Range: bytes */10\r\n"}, NULL, 0, 0},
      {"HEAD /seg.ts HTTP/1.1\r\n\r\n", 200, {"Content-Length: 10\r\n"}, NULL, 0, 0},
      {"POST /seg.ts HTTP/1.1\r\n\r\n", 405, {"Allow: GET, HEAD\r\n"}, NULL, 0, 0},
      {"garbage\r\n\r\n", 400, {NULL}, NULL, 0, 0},
  };
  expect_exchanges(port, same_as_one_file, sizeof same_as_one_file / sizeof same_as_one_file[0]);
  assert(osprey_file_server_stop(port) == 0);
  for (size_t i = 0; i < sizeof FOLDER_TYPES / sizeof FOLDER_TYPES[0]; i++) {
    char path[600];
    snprintf(path, sizeof path, "%s/%s", folder, FOLDER_TYPES[i].name);
    assert(unlink(path) == 0);
  }
  assert(rmdir(folder) == 0);
}

void run_file_server_spec_tests(void) {
  char type[] = "audio/mpeg";
  int64_t port = start_server(media_path, type);
  expect_exchanges(port, RANGE_CASES, sizeof RANGE_CASES / sizeof RANGE_CASES[0]);
  expect_exchanges(port, METHOD_CASES, sizeof METHOD_CASES / sizeof METHOD_CASES[0]);
  expect_other_paths_refused(port);
  expect_status_lines(port);
  check_stop_on_nothing(port);
  char folder[512];
  fs_temp_folder(folder, sizeof folder, "osprey-net-spec-folder");
  check_folder_types_and_statuses(folder);
  printf("  ok  file server spec permutations\n");
}

#endif // OSPREY_FILE_SERVER_SPEC_TESTS_H
