// Shared heap-ceiling child harness for GC and ARC runtime suites
// ([MEM-HEAP-CEILING], [DESLOP-HEADROOM]).
#ifndef OSPREY_MEMORY_CEILING_TEST_H
#define OSPREY_MEMORY_CEILING_TEST_H

#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>

typedef struct {
  const char *limit_mb; // OSPREY_HEAP_MAX_MB as the child sees it
  const char *mode;
  int dies;
} CeilingCase;

// A run that dies names the backend, the limit, a peak within one window of it
// and the request it refused, exits with the heap status and still delivers
// what it printed. A run that fits, or whose knob is not a size, finishes
// untouched.
static inline void check_ceiling_case_for(const char *self,
                                          const char *env_prefix,
                                          const char *backend,
                                          size_t expected_limit,
                                          size_t expected_request,
                                          size_t peak_slack,
                                          const CeilingCase *c) {
  char command[4096], fmt[128], line[256];
  int length = snprintf(command, sizeof command,
                        "%sOSPREY_HEAP_MAX_MB='%s' '%s' --ceiling %s 2>&1",
                        env_prefix, c->limit_mb, self, c->mode);
  CHECK(length > 0 && (size_t)length < sizeof command);
  int flen = snprintf(
      fmt, sizeof fmt,
      "osprey: heap limit exceeded: backend=%s limit_bytes=%%zu peak_bytes=%%zu request_bytes=%%zu",
      backend);
  CHECK(flen > 0 && (size_t)flen < sizeof fmt);
  FILE *child = popen(command, "r");
  CHECK(child != NULL);
  int filling = 0, survived = 0, records = 0;
  size_t limit = 0, peak = 0, request = 0;
  while (fgets(line, sizeof line, child)) {
    filling += strcmp(line, "filling\n") == 0;
    survived += strcmp(line, "survived\n") == 0;
    records += sscanf(line, fmt, &limit, &peak, &request) == 3;
  }
  int status = pclose(child);
  CHECK(WIFEXITED(status) &&
        WEXITSTATUS(status) == (c->dies ? HEAP_EXHAUSTED_STATUS : 0));
  CHECK(filling == 1 && survived == !c->dies && records == c->dies);
  if (c->dies) {
    CHECK(limit == expected_limit && request == expected_request);
    CHECK(peak <= limit && peak > limit - peak_slack);
  }
}

#endif // OSPREY_MEMORY_CEILING_TEST_H
