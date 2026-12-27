// Python-hosted JSON calls. The host owns the callback and its temporary reply;
// copy each reply into Osprey's allocator before returning, and return a static
// JSON error envelope if the host is missing, returns NULL, or allocation fails
// ([PYTHON-CALL], [FAILURE-EXPLICIT]).
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "python_bridge.h"
#include "memory_hooks.h"

static PythonCall python_call;
static PythonObject python_object;

static const char *const missing_host =
    "{\"error\":{\"type\":\"RuntimeError\",\"message\":\"Python host is not installed\"}}";
static const char *const null_reply =
    "{\"error\":{\"type\":\"RuntimeError\",\"message\":\"Osprey Python callback returned a null reply\"}}";
static const char *const oversized_reply =
    "{\"error\":{\"type\":\"MemoryError\",\"message\":\"Osprey Python reply exceeds the allocator limit\"}}";
static const char *const alloc_failed =
    "{\"error\":{\"type\":\"MemoryError\",\"message\":\"Osprey Python reply allocation failed\"}}";

static const char *copy_reply(const char *reply) {
  if (!reply) {
    return null_reply;
  }
  size_t len = strlen(reply);
  if (len >= (size_t)UINT32_MAX) {
    return oversized_reply;
  }
  size_t size = len + 1;
  char *copy = osp_try_alloc_tagged((int64_t)size, OSP_MEM_STRING);
  if (!copy) {
    return alloc_failed;
  }
  memcpy(copy, reply, size);
  return copy;
}

void osprey_python_install(PythonCall callback, PythonObject objects) {
  python_call = callback;
  python_object = objects;
}

const char *osprey_python_call(const char *module, const char *name,
                               const char *args) {
  if (!python_call) {
    return missing_host;
  }
  return copy_reply(python_call(module, name, args));
}

const char *osprey_python_object(const char *operation, int64_t object_id,
                                 const char *name, const char *args) {
  if (!python_object) {
    return missing_host;
  }
  return copy_reply(python_object(operation, object_id, name, args));
}
