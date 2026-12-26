// Shared between the translation units of the builtins suite: the behaviour
// half (builtins_runtime_tests.c), the entropy-source half
// (random_entropy_tests.c) and the real-terminal half (term_tty_tests.c).
//
// They are one BINARY -- gcov measures random_runtime.c across the whole suite
// -- but two objects, because the `getrandom`/`fopen` interposers the entropy
// half installs replace those symbols for every caller in the image, and the
// behaviour half's stdin/TAP scenarios must not run under them. The assertion
// counter is declared here rather than duplicated: main prints one total, and
// two copies would print the wrong one.
#ifndef OSPREY_BUILTINS_TESTS_SHARED_H
#define OSPREY_BUILTINS_TESTS_SHARED_H

#include "random_runtime.h"
#include <assert.h>
#include <stddef.h>
#include <stdint.h>

int64_t osp_random(void);
int64_t osp_random_below(int64_t n);

extern long g_checks;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

// The entropy half: what `osp_random_bytes` writes, and what it does when the
// OS source cannot supply it [BUILTIN-RANDOM].
void t_entropy_source(void);

// The real-terminal half: raw mode, window size and exit-time restoration
// against a pseudo-terminal [BUILTIN-TERM].
void t_term_tty(void);

// The pipe half: soft failures off a terminal, the exact ANSI sequences and
// the key decoder over fed bytes [BUILTIN-TERM].
void t_term(void);

// `input()` on files and pipes: each line whole, nothing behind it taken
// [BUILTIN-INPUT-PIECES].
void t_stdin_lines(void);

// Run `fn` in a forked child with stdin fed `input` and stdout captured; assert
// its exit code and, when `want_out` is non-NULL, its exact output.
void run_child_expect(int (*fn)(void), const char *input, const char *want_out, int want_exit);

// The TAP half: what test_runtime.c prints for every kind of run [TESTING-TAP].
void t_tap(void);

#endif // OSPREY_BUILTINS_TESTS_SHARED_H
