// deadline_rules.h — the pure decisions behind a fiber's deadline
// [ERR-DEADLINE] [CANCEL-FINALLY] [MATH-CODE-C].
//
// Nothing here is written by hand: the build writes `deadline_rules_gen.h` from
// `deadline_rules.lean` (`make` remakes it whenever that file or the generator
// changes), and `DeadlineRulesProofs.lean` is about those definitions.
#ifndef OSPREY_DEADLINE_RULES_H
#define OSPREY_DEADLINE_RULES_H

#include <stdbool.h>
#include <stdint.h>

// The archives copy each rule into its callers.
#define OSP_DEADLINE_RULE static inline __attribute__((always_inline))

#include "deadline_rules_gen.h"

#endif // OSPREY_DEADLINE_RULES_H
