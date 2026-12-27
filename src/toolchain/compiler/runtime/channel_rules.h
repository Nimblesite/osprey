// channel_rules.h — the steps of a channel's buffer [CONCURRENCY-CHANNEL] [MATH-CODE-C].
//
// Nothing here is written by hand: the build writes `channel_rules_gen.h` from
// `channel_rules.lean` (`make` remakes it whenever that file or the generator
// changes), and `ChannelRulesProofs.lean` is about those definitions.
#ifndef OSPREY_CHANNEL_RULES_H
#define OSPREY_CHANNEL_RULES_H

#include <stdbool.h>
#include <stdint.h>

// The archives copy each rule into its callers.
#define OSP_CHANNEL_RULE static inline __attribute__((always_inline))

#include "channel_rules_gen.h"

#endif // OSPREY_CHANNEL_RULES_H
