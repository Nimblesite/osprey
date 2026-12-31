// The process table's and spawnArgv's pure decisions [BUILTIN-PROCESS-KILL]
// [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-ARGV]
// [BUILTIN-PROCESS-STATUS] [BUILTIN-PROCESS-TREE] [BUILTIN-PROCESS-ORPHANS] [MATH-CODE-C].
//
// Nothing here is written by hand: the build writes `process_rules_gen.h` from
// `process_rules.lean` and `process_table_gen.h` from `process_table.lean` (`make`
// remakes them whenever those files or the generator change). `ProcessTableProofs.lean`
// is about the table, `ProcessRulesProofs.lean` about the status of a killed child alone.
#ifndef OSPREY_PROCESS_RULES_H
#define OSPREY_PROCESS_RULES_H

#include <stdbool.h>
#include <stdint.h>

// Never inlined: the runtime calls the very function body whose IR
// `process-rules-ir-lean` reads, as one compiled unit [IR-LEAN-PROCESS-RULES].
// External too: a static function is specialised to what its callers pass, and
// its theorems are about every input. Only system_runtime.c includes this file.
#define OSP_PROCESS_RULE __attribute__((noinline))

#include "process_rules_gen.h"
#include "process_table_gen.h"

#endif // OSPREY_PROCESS_RULES_H
