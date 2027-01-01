// Shared lazy RTLD_NEXT resolver for C runtime interposition test seams.
#ifndef OSPREY_TEST_DLSYM_H
#define OSPREY_TEST_DLSYM_H

#include <dlfcn.h>
#include <errno.h>
#include <string.h>

static inline void *osp_test_dlsym_resolve(const char *name) {
  void *sym = dlsym(RTLD_NEXT, name);
  if (sym == NULL) {
    errno = ENOSYS;
  }
  return sym;
}

#define OSP_DLSYM_NEXT(slot, name)                                             \
  do {                                                                         \
    if ((slot) == NULL) {                                                      \
      void *osp_sym_ = osp_test_dlsym_resolve(name);                           \
      memcpy(&(slot), &osp_sym_, sizeof(slot));                                \
    }                                                                          \
  } while (0)

#endif // OSPREY_TEST_DLSYM_H
