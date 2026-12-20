// Shared by the Windows and POSIX process test executables [BUILTIN-PROCESS-ARGV].
#ifndef OSPREY_TEST_PROCESS_ARGS_H
#define OSPREY_TEST_PROCESS_ARGS_H

#include <assert.h>
#include "collection_runtime.h"
#include "string_runtime.h"

static inline OspreyList *pc_args_list(const char *const *items) {
  OspreyListBuilder *b = osprey_list_builder_new_of(1);
  assert(b != NULL);
  for (size_t i = 0; items[i] != NULL; i++) {
    char *copy = osp_host_string_copy(items[i]);
    assert(copy != NULL);
    osprey_list_builder_push_of(b, (int64_t)(intptr_t)copy, 1);
  }
  OspreyList *list = osprey_list_builder_seal(b);
  assert(list != NULL);
  return list;
}
#endif
