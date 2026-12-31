// list_rules.h — the pure ownership decisions behind in-place List<T>
// persistence (#617) [MATH-CODE-C] [MEM-OWNERSHIP-STATIC-SHARING].
//
// Nothing here is written by hand: the build writes `list_rules_gen.h` from
// `list_rules.lean` (`make` remakes it whenever that file or the generator
// changes), and `ListRulesProofs.lean` is about those definitions.
#ifndef OSPREY_LIST_RULES_H
#define OSPREY_LIST_RULES_H

#include <stdbool.h>
#include <stdint.h>

#include "collection_runtime.h"

// Never inlined: the runtime calls the very function body whose IR the
// `list-*-rules-ir-lean` gates prove. `used` keeps the compiler from fitting a
// body to what its callers pass, and `static` lets two files include the rules.
#define OSP_LIST_RULE static __attribute__((noinline, used))

#include "list_rules_gen.h"

_Static_assert(OSP_LIST_BRANCH == OSPREY_LIST_BRANCH, "the leaf width of list_rules.lean is the runtime's");

#endif // OSPREY_LIST_RULES_H
