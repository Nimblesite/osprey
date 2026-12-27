#ifndef OSPREY_OWNERSHIP_MARK_H
#define OSPREY_OWNERSHIP_MARK_H
// [FFI-OWNERSHIP] A declaration marked with this takes, drops or frees something
// the runtime owns. The compiler reads these marks from the runtime's headers and
// refuses an `extern fn` of a marked name. Keep the mark and the name on one line.
#define OSP_OWNERSHIP
#endif
