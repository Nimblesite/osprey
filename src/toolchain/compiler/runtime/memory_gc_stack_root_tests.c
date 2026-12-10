// Regression test for conservative GC roots held in an outer caller frame.
// The pointer itself is volatile so it remains in main's stack slot while a
// nested allocation loop crosses the collection threshold. A collector that
// scans only its own frames can reclaim and overwrite this still-live block.

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

void *osp_alloc(int64_t size);
void osp_collect(void);

static long g_checks = 0;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

#if defined(OSP_SYMBOLIC) && defined(OSP_HUNT_ARC)
#include "memory_hooks.h"
void osp_retain(void *object);
void osp_release(void *object);
void *osp_alloc_tagged(int64_t size, int64_t meta);
static unsigned finalized;
static void *arc_root;

static void finalized_once(void *body) {
  CHECK(body == arc_root);
  CHECK(((unsigned char *)body)[16] == 'A');
  finalized++;
}

static unsigned char *new_arc_object(void) {
  unsigned char *root = osp_alloc_tagged(24, OSP_MEM_LIST_HDR_EXTERN);
  CHECK(root != NULL);
  memset(root, 0, 24);
  root[16] = root[23] = 'A';
  return root;
}

static void arc_growth_reclaims_all(void) {
  unsigned char *objects[64];
  for (unsigned i = 0; i < 64; i++) objects[i] = new_arc_object();
  CHECK(finalized == 1);
  for (unsigned i = 0; i < 64; i++) {
    arc_root = objects[i];
    osp_release(objects[i]);
    CHECK(finalized == i + 2);
  }
}

int main(void) {
  osp_mem_set_finalizer(OSP_MEM_LIST_HDR_EXTERN, finalized_once);
  CHECK(finalized == 0);
  unsigned char *root = new_arc_object();
  arc_root = root;
  osp_retain(root);
  osp_release(root);
  CHECK(finalized == 0);
  CHECK(root[16] == 'A' && root[23] == 'A');
  osp_release(root);
  CHECK(finalized == 1);
  arc_growth_reclaims_all();
  return 0;
}
#elif !defined(OSP_SYMBOLIC)
static void churn_and_clobber(unsigned char byte) {
  for (int i = 0; i < 150000; i++) {
    unsigned char *p = osp_alloc(64);
    if (p) {
      memset(p, byte, 64);
    }
  }
}

static unsigned char *alloc_filled(unsigned char byte) {
  unsigned char *p = osp_alloc(64);
  CHECK(p != NULL);
  memset(p, byte, 64);
  return p;
}

static unsigned char *g_native_bss_root;
static unsigned char *g_native_data_root = (unsigned char *)1;

__attribute__((noinline)) static void init_native_global_roots(void) {
  g_native_bss_root = alloc_filled(0x6B);
  g_native_data_root = alloc_filled(0x3D);
}

#if defined(_WIN32) && defined(OSP_GC_DLL_FIXTURE)
__declspec(dllexport) void osp_gc_dll_init_roots(void) {
  init_native_global_roots();
}

__declspec(dllexport) void osp_gc_dll_collect_and_churn(void) {
  osp_collect();
  churn_and_clobber(0xDD);
  osp_collect();
  churn_and_clobber(0xEE);
}

__declspec(dllexport) int osp_gc_dll_verify_roots(void) {
  if (g_checks <= 0) return 3;
  for (int i = 0; i < 64; i++) {
    if (g_native_bss_root[i] != 0x6B) return 1;
    if (g_native_data_root[i] != 0x3D) return 2;
  }
  return 0;
}
#else
static void check_filled(const unsigned char *p, unsigned char byte) {
  for (int i = 0; i < 64; i++) {
    CHECK(p[i] == byte);
  }
}
static void t_outer_stack_root_survives_nested_collection(void) {
  unsigned char *volatile root = alloc_filled(0x5A);
  churn_and_clobber(0xA5);
  osp_collect();
  churn_and_clobber(0xC3);
  check_filled(root, 0x5A);
}

static void t_global_roots_survive_collection(void) {
  init_native_global_roots();
  churn_and_clobber(0xB4);
  osp_collect();
  churn_and_clobber(0xD2);
  check_filled(g_native_bss_root, 0x6B);
  check_filled(g_native_data_root, 0x3D);
  g_native_bss_root = NULL;
  g_native_data_root = NULL;
}

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static void load_proc(HMODULE h, const char *name, void *dst, size_t n) {
  FARPROC p = GetProcAddress(h, name);
  CHECK(p != NULL);
  memcpy(dst, &p, n);
}

static void t_dll_global_roots_survive_collection(void) {
  typedef void (*void_fn)(void);
  typedef int (*int_fn)(void);
  HMODULE h = LoadLibraryA("bin/memory_gc_dll_roots.dll");
  CHECK(h != NULL);
  void_fn init_fn = NULL;
  void_fn churn_fn = NULL;
  int_fn verify_fn = NULL;
  load_proc(h, "osp_gc_dll_init_roots", &init_fn, sizeof(init_fn));
  load_proc(h, "osp_gc_dll_collect_and_churn", &churn_fn, sizeof(churn_fn));
  load_proc(h, "osp_gc_dll_verify_roots", &verify_fn, sizeof(verify_fn));
  init_fn();
  churn_fn();
  CHECK(verify_fn() == 0);
  FreeLibrary(h);
}
#endif

int main(void) {
  t_outer_stack_root_survives_nested_collection();
  t_global_roots_survive_collection();
#if defined(_WIN32)
  t_dll_global_roots_survive_collection();
#endif
  printf("[ok] memory_gc_stack_root: %ld assertions\n", g_checks);
  return 0;
}
#endif
#else
size_t osp_gc_live_objects(void);
size_t osp_gc_collections(void);
static unsigned char *global_root;
typedef struct { unsigned char *child; } Parent;

__attribute__((noinline)) static void make_global_root(void) {
  global_root = osp_alloc(8);
  CHECK(global_root != NULL);
  memset(global_root, 'G', 8);
}

__attribute__((noinline)) static Parent *make_parent(void) {
  Parent *parent = osp_alloc(sizeof(Parent));
  CHECK(parent != NULL);
  parent->child = osp_alloc(8);
  CHECK(parent->child != NULL);
  memset(parent->child, 'K', 8);
  return parent;
}

__attribute__((noinline)) static void make_garbage(void) {
  void *garbage = osp_alloc(8);
  CHECK(garbage != NULL);
  memset(garbage, 'D', 8);
}

__attribute__((noinline)) static void collect_nested(void) { osp_collect(); }

__attribute__((noinline)) static void roots_survive_real_collection(void) {
  unsigned char *root = osp_alloc(8);
  CHECK(root != NULL);
  memset(root, 'S', 8);
  make_global_root();
  Parent *parent = make_parent();
  make_garbage();
  collect_nested();
  CHECK(osp_gc_collections() == 1);
  CHECK(osp_gc_live_objects() == 4);
  for (int i = 0; i < 8; i++) {
    CHECK(root[i] == 'S');
    CHECK(global_root[i] == 'G');
    CHECK(parent->child[i] == 'K');
  }
}

int main(void) {
  roots_survive_real_collection();
  global_root = NULL;
  collect_nested();
  CHECK(osp_gc_collections() == 2);
  CHECK(osp_gc_live_objects() == 0);
  printf("[ok] symbolic GC roots: %ld assertions\n", g_checks);
  return 0;
}
#endif
