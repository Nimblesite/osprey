// host_rules_tests.h — [BUILTIN-FILE-RULES] the host builtins' pure decisions,
// checked as compiled on THIS host (MSVC/MinGW on Windows, gcc/clang on POSIX).
// HostRulesProofs.lean is about the definitions these functions are generated from,
// EmittedHostRules.lean about clang's IR; this pins every other compiler to the same answers.
#ifndef OSPREY_HOST_RULES_TESTS_H
#define OSPREY_HOST_RULES_TESTS_H

#include <errno.h>
#include <stdint.h>

#include "host_rules.h"

// Every errno from -64 to 4096: exactly ENOENT and ENOTDIR mean absent.
static void hr_test_path_absent(void) {
  int64_t absent = 0;
  for (int64_t err = -64; err <= 4096; err++) {
    bool want = err == ENOENT || err == ENOTDIR;
    CHECK(osp_path_absent(err) == want);
    absent += want ? 1 : 0;
  }
  CHECK(absent == 2);
  CHECK(osp_path_absent(ENOENT) && osp_path_absent(ENOTDIR));
  CHECK(!osp_path_absent(0) && !osp_path_absent(EACCES) && !osp_path_absent(EISDIR));
  CHECK(!osp_path_absent(EPERM) && !osp_path_absent(EEXIST) && !osp_path_absent(ENOTEMPTY));
  CHECK(!osp_path_absent(INT64_MIN) && !osp_path_absent(INT64_MAX));
  CHECK(!osp_path_absent(-(int64_t)ENOENT) && !osp_path_absent((int64_t)ENOENT + 0x100000000LL));
}

// All four flag pairs: exact bits, never executable files, never writable read-only.
static void hr_test_win_mode_bits(void) {
  CHECK(osp_win_mode_bits(false, false) == 0666);
  CHECK(osp_win_mode_bits(true, false) == 0444);
  CHECK(osp_win_mode_bits(false, true) == 0777);
  CHECK(osp_win_mode_bits(true, true) == 0555);
  for (int bits = 0; bits < 4; bits++) {
    bool readonly = (bits & 1) != 0, directory = (bits & 2) != 0;
    int64_t mode = osp_win_mode_bits(readonly, directory);
    CHECK((mode & ~(int64_t)0777) == 0);
    CHECK(((mode & 0222) != 0) == !readonly);
    CHECK(((mode & 0111) != 0) == directory);
    CHECK((mode & 0444) == 0444);
    CHECK((mode & 0700) >> 6 == (mode & 070) >> 3 && (mode & 070) >> 3 == (mode & 07));
  }
}

// Boundaries, both extremes, and a sweep across the cap.
static void hr_test_random_count(void) {
  CHECK(OSP_RANDOM_BYTES_MAX == 65536);
  CHECK(osp_random_count_ok(0) && osp_random_count_ok(1) && osp_random_count_ok(16));
  CHECK(osp_random_count_ok(OSP_RANDOM_BYTES_MAX - 1) && osp_random_count_ok(OSP_RANDOM_BYTES_MAX));
  CHECK(!osp_random_count_ok(OSP_RANDOM_BYTES_MAX + 1) && !osp_random_count_ok(-1));
  CHECK(!osp_random_count_ok(INT64_MIN) && !osp_random_count_ok(INT64_MAX));
  CHECK(!osp_random_count_ok(INT64_MIN + 65536) && !osp_random_count_ok(-65536));
  CHECK(!osp_random_count_ok((int64_t)UINT32_MAX) && !osp_random_count_ok(0x100000000LL));
  for (int64_t n = -300; n <= OSP_RANDOM_BYTES_MAX + 300; n++) {
    CHECK(osp_random_count_ok(n) == (n >= 0 && n <= OSP_RANDOM_BYTES_MAX));
  }
}

static void run_host_rules_tests(void) {
  hr_test_path_absent();
  hr_test_win_mode_bits();
  hr_test_random_count();
}

#endif // OSPREY_HOST_RULES_TESTS_H
