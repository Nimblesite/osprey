// wait_rules.h — how long a timed wait may still last
// [ERR-MODEL-GAPS-CLOCK] [ERR-DEADLINE] [MATH-CODE-C].
//
// Nothing here is written by hand: the build writes `wait_rules_gen.h` from
// `wait_rules.lean` (`make` remakes it whenever that file or the generator
// changes), and `WaitRulesProofs.lean` is about those definitions.
#ifndef OSPREY_WAIT_RULES_H
#define OSPREY_WAIT_RULES_H

#include <stdbool.h>
#include <stdint.h>

// The archives copy each rule into its callers.
#define OSP_WAIT_RULE static inline __attribute__((always_inline))

#include "wait_rules_gen.h"

#endif // OSPREY_WAIT_RULES_H
