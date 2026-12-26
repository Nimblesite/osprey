// Test-only Windows heap-ceiling seam (reads file-static g_heap_limit).
// Included from memory_heap_limit.h ONLY when windows_runtime_tests builds
// with -DOSP_WIN_SPAWN_SEAMS=1; never compiled into shipped Windows archives.
#ifndef OSPREY_MEMORY_WIN_HEAP_LIMIT_SEAM_H
#define OSPREY_MEMORY_WIN_HEAP_LIMIT_SEAM_H

size_t osp_win_heap_limit(void);
size_t osp_win_heap_limit(void) { return heap_room(0, SIZE_MAX); }

#endif
