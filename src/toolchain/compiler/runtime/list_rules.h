// list_rules.h — the pure ownership decisions behind in-place List<T>
// persistence (#617) [MATH-CODE-C] [MEM-OWNERSHIP-STATIC-SHARING].
//
// Nothing here is written by hand: the build writes `list_rules_gen.h` from
// `list_rules.lean` (`make` remakes it whenever that file or the generator
// changes), and `ListRulesProofs.lean` proves those definitions.
#ifndef OSPREY_LIST_RULES_H
#define OSPREY_LIST_RULES_H

#include <stdbool.h>
#include <stdint.h>

#include "collection_runtime.h"

// The archives copy each rule into its callers.
#define OSP_LIST_RULE static inline __attribute__((always_inline))

#include "list_rules_gen.h"

_Static_assert(OSP_LIST_BRANCH == OSPREY_LIST_BRANCH, "the proved leaf width is the runtime's");

#endif // OSPREY_LIST_RULES_H
