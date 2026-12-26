// An OpenCL driver with no GPU: it builds the kernels it is handed as C, with
// the host's compiler, and runs every lane of a launch on the CPU. Lanes run in
// a scattered order on four threads, as a device is free to do. The runtime
// under test loads it as libOpenCL.so.1 and cannot tell [GPU-DEVICE-FAULT].
// OSPREY_TEST_KERNELS names a folder the build may write in.
#include <dlfcn.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_ARGS 24
#define THREADS 4
#define STRIDE 7919 // a prime: no work size here is a multiple of it
#define EXPORT __attribute__((visibility("default")))

// A kernel takes pointers and 64-bit words only, then the number of its lane.
// Handing it more words than it takes is harmless in every Unix calling
// convention this suite runs on.
typedef void (*Lane)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t,
                     uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
typedef struct {
  Lane run;
  uint64_t args[MAX_ARGS];
  unsigned count;
} Kernel;
typedef struct {
  const Kernel *kernel;
  uint64_t first, lanes;
} Share;

static int token;
static void *library;
static char *program_source;
static char build_log[512];

static void *given(int *status) {
  *status = 0;
  return &token;
}

EXPORT int clGetPlatformIDs(unsigned count, void **out, unsigned *found) {
  if (found) *found = 1;
  if (count && out) *out = &token;
  return 0;
}
EXPORT int clGetDeviceIDs(void *platform, uint64_t kind, unsigned count, void **out, unsigned *found) {
  (void)platform; (void)kind; (void)count; (void)found;
  *out = &token;
  return 0;
}
EXPORT int clGetDeviceInfo(void *device, unsigned key, size_t size, void *out, size_t *used) {
  (void)device; (void)key; (void)used;
  (void)snprintf(out, size, "cpu");
  return 0;
}
EXPORT void *clCreateContext(const void *a, unsigned b, void *const *c, void *d, void *e, int *status) {
  (void)a; (void)b; (void)c; (void)d; (void)e;
  return given(status);
}
EXPORT void *clCreateCommandQueue(void *context, void *device, uint64_t options, int *status) {
  (void)context; (void)device; (void)options;
  return given(status);
}
EXPORT void *clCreateProgramWithSource(void *context, unsigned count, const char **text, const size_t *size, int *status) {
  (void)context; (void)count;
  free(program_source);
  program_source = malloc(*size + 1);
  if (!program_source) { *status = -6; return NULL; }
  memcpy(program_source, *text, *size);
  program_source[*size] = '\0';
  return given(status);
}

// The program log a caller asks for is what the host's compiler said.
static void keep_log(const char *path) {
  FILE *file = fopen(path, "r");
  if (!file) return;
  build_log[fread(build_log, 1, sizeof build_log - 1, file)] = '\0';
  (void)fclose(file);
}

// math.h stands in for the functions OpenCL C has built in: C compilers since
// clang 16 and gcc 14 refuse a call of one that is not declared.
EXPORT int clBuildProgram(void *a, unsigned b, void *const *c, const char *d, void *e, void *f) {
  (void)a; (void)b; (void)c; (void)d; (void)e; (void)f;
  static int built;
  const char *folder = getenv("OSPREY_TEST_KERNELS");
  char source[512], object[512], command[2200];
  if (!folder) return -11;
  built++;
  (void)snprintf(source, sizeof source, "%s/kernels%d.c", folder, built);
  (void)snprintf(object, sizeof object, "%s/kernels%d.so", folder, built);
  FILE *file = fopen(source, "w");
  if (!file) return -11;
  (void)fputs(program_source, file);
  if (fclose(file)) return -11;
  (void)snprintf(command, sizeof command, "cc -w -O1 -ffp-contract=off -std=gnu11 -include math.h -shared -fPIC '%s' -o '%s' -lm 2> '%s.log'",
                 source, object, object);
  if (system(command)) {
    (void)snprintf(command, sizeof command, "%s.log", object);
    keep_log(command);
    return -11;
  }
  library = dlopen(object, RTLD_NOW | RTLD_LOCAL);
  return library ? 0 : -11;
}
EXPORT int clGetProgramBuildInfo(void *a, void *b, unsigned c, size_t size, void *out, size_t *used) {
  (void)a; (void)b; (void)c; (void)used;
  (void)snprintf(out, size, "the host compiler refused the kernels: %s", build_log);
  return 0;
}

EXPORT void *clCreateKernel(void *program, const char *name, int *status) {
  (void)program;
  Kernel *kernel = calloc(1, sizeof *kernel);
  void *address = dlsym(library, name);
  *status = kernel && address ? 0 : -46;
  if (*status) return NULL;
  memcpy(&kernel->run, &address, sizeof address);
  return kernel;
}
// A buffer's handle is the address of its words, which is what the lane wants.
EXPORT void *clCreateBuffer(void *context, uint64_t flags, size_t size, const void *words, int *status) {
  (void)context; (void)flags;
  void *copy = malloc(size);
  *status = copy ? 0 : -4;
  return copy ? memcpy(copy, words, size) : NULL;
}
EXPORT int clSetKernelArg(void *raw, unsigned at, size_t size, const void *value) {
  Kernel *kernel = raw;
  if (at + 1 >= 16 || size != 8) return -51;
  memcpy(&kernel->args[at], value, size);
  if (at + 1 > kernel->count) kernel->count = at + 1;
  return 0;
}

static void *run_share(void *raw) {
  const Share *share = raw;
  uint64_t a[MAX_ARGS];
  memcpy(a, share->kernel->args, sizeof a);
  for (uint64_t i = share->first; i < share->lanes; i += THREADS) {
    a[share->kernel->count] = i * STRIDE % share->lanes;
    share->kernel->run(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14], a[15]);
  }
  return NULL;
}
EXPORT int clEnqueueNDRangeKernel(void *queue, void *kernel, unsigned rank, const size_t *offset, const size_t *global,
                                  const size_t *local, unsigned events, const void *list, void *event) {
  (void)queue; (void)rank; (void)offset; (void)local; (void)events; (void)list; (void)event;
  pthread_t threads[THREADS];
  Share shares[THREADS];
  for (unsigned i = 0; i < THREADS; i++) {
    shares[i] = (Share){kernel, i, *global};
    if (pthread_create(&threads[i], NULL, run_share, &shares[i])) return -5;
  }
  for (unsigned i = 0; i < THREADS; i++) (void)pthread_join(threads[i], NULL);
  return 0;
}
EXPORT int clEnqueueReadBuffer(void *queue, void *buffer, unsigned blocking, size_t offset, size_t size, void *out,
                               unsigned events, const void *list, void *event) {
  (void)queue; (void)blocking; (void)offset; (void)events; (void)list; (void)event;
  memcpy(out, buffer, size);
  return 0;
}
EXPORT int clReleaseMemObject(void *buffer) { free(buffer); return 0; }
EXPORT int clReleaseKernel(void *kernel) { free(kernel); return 0; }
EXPORT int clReleaseProgram(void *program) { (void)program; return 0; }
EXPORT int clReleaseCommandQueue(void *queue) { (void)queue; return 0; }
EXPORT int clReleaseContext(void *context) { (void)context; return 0; }
