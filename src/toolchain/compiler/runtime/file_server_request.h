// What the media file server reads out of a request's text and a file's name, split
// from file_server_runtime.c (its only includer) to keep that unit under the repo
// size budget [FFI-FILE-SERVER].
#ifndef OSPREY_FILE_SERVER_REQUEST_H
#define OSPREY_FILE_SERVER_REQUEST_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// The first header line split into method and path; false if malformed.
static bool request_line(const char *request, char *method, size_t method_cap, char *path,
                         size_t path_cap) {
  const char *space = strchr(request, ' ');
  if (!space || (size_t)(space - request) >= method_cap) {
    return false;
  }
  memcpy(method, request, (size_t)(space - request));
  method[space - request] = '\0';
  const char *end = strpbrk(space + 1, " \r\n");
  if (!end || (size_t)(end - space - 1) >= path_cap) {
    return false;
  }
  memcpy(path, space + 1, (size_t)(end - space - 1));
  path[end - space - 1] = '\0';
  return true;
}

// Finds `Range: bytes=start-end` (end optional). Returns false when the
// request has no Range header; `*end` is -1 for an open range.
static bool range_header(const char *request, int64_t *start, int64_t *end) {
  const char *header = strstr(request, "\r\nRange: bytes=");
  if (!header) {
    return false;
  }
  const char *spec = header + strlen("\r\nRange: bytes=");
  char *after = NULL;
  long long first = strtoll(spec, &after, 10);
  if (after == spec || *after != '-' || first < 0) {
    return false;
  }
  char *tail = NULL;
  long long last = strtoll(after + 1, &tail, 10);
  *start = first;
  *end = tail == after + 1 ? -1 : last;
  return true;
}

// The type a folder's file is served as, by its extension.
static const char *folder_type(const char *name) {
  const char *dot = strrchr(name, '.');
  if (dot && strcmp(dot, ".m3u8") == 0) {
    return "application/vnd.apple.mpegurl";
  }
  if (dot && strcmp(dot, ".ts") == 0) {
    return "video/mp2t";
  }
  return "application/octet-stream";
}

// Whether a folder's file can have this name. Every platform refuses the separators
// and colons of all of them: on Windows a backslash climbs out of the folder, and a
// colon names a drive or an alternate stream.
static bool is_plain_name(const char *name) {
  return name[0] != '\0' && name[0] != '.' && !strpbrk(name, "/\\:");
}

#endif
