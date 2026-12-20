// Shared between the translation units of the system-runtime suite.
//
// They are one BINARY -- system_runtime.c and system_process_posix.h each
// measure coverage across this whole suite -- but several objects, because the allocator, fork,
// thread and mutex interposers that the failure tests need may be defined in
// exactly one of them. Everything the behavioural half already had stays
// there; only what the halves touch is declared here.
#ifndef OSPREY_TEST_SYSTEM_SHARED_H
#define OSPREY_TEST_SYSTEM_SHARED_H

#include <pthread.h>
#include <stdint.h>

#include "collection_runtime.h"

// Builds a List<string> from a NULL-terminated array of C strings.
OspreyList *pc_args_list(const char *const *items);

// Everything capture_handler saw since the last capture_reset.
typedef struct {
  char out[4096];
  char err[4096];
  int exit_events;
  int64_t exit_code;
  pthread_mutex_t mutex;
} CaptureData;

extern CaptureData g_capture;

// Empties g_capture before a run.
void capture_reset(void);

// Records every event the runtime reports about a process.
void capture_handler(int64_t process_id, int64_t event_type, char *data);

// Every half-built teardown: the record, its mutex, its command copy, its
// pipes, its fork, and its monitor thread. Runs FIRST -- the seams need a
// process with one thread and no children of its own.
void run_spawn_failure_tests(void);

// killProcess on a grandchild, after exit, on unknown handles and racing
// spawn and exit [BUILTIN-PROCESS-KILL].
void run_process_kill_tests(void);

// spawnArgv's stdio modes, cwd, exec failures, handle lifecycle, and the kill
// of a descendant that left its group
// [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-TREE].
void run_process_spawn_argv_tests(void);

// The out-of-descriptors and out-of-handles paths. Runs LAST: it burns the
// handle space for the rest of the program.
void run_descriptor_exhaustion_tests(void);

// Leaves `spare` descriptors available for `probe`, capping RLIMIT_NOFILE so
// every allocation past them fails with EMFILE: the only way to reach the
// out-of-descriptors branches.
void with_descriptor_budget(int spare, void (*probe)(void));

#endif // OSPREY_TEST_SYSTEM_SHARED_H
