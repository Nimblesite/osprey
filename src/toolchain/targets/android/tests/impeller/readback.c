// [FLAVOR-DART-FLUTTER-IMPELLER] Device-side pixel test for the Osprey frame
// ABI.
#include "frame.h"
#include "impeller.h"
#include <EGL/egl.h>
#include <GLES2/gl2.h>
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

enum { side = 32 };
static ImpellerDisplayListBuilder active_builder;

static void *resolve_gl(const char *name, void *gles) {
  void *symbol = dlsym(gles, name);
  return symbol ? symbol : (void *)eglGetProcAddress(name);
}

static float channel(uint32_t argb, unsigned shift) {
  return (float)((argb >> shift) & 255u) / 255.0f;
}

int64_t impeller_test_rect(double x, double y, double w, double h,
                           int64_t packed) {
  if (!active_builder)
    return -1;
  ImpellerPaint paint = ImpellerPaintNew();
  if (!paint)
    return -1;
  uint32_t argb = (uint32_t)packed;
  ImpellerColor color = {channel(argb, 16), channel(argb, 8), channel(argb, 0),
                         channel(argb, 24), kImpellerColorSpaceSRGB};
  ImpellerRect rect = {(float)x, (float)y, (float)w, (float)h};
  ImpellerPaintSetColor(paint, &color);
  ImpellerDisplayListBuilderDrawRect(active_builder, &rect, paint);
  ImpellerPaintRelease(paint);
  return 1;
}

static ImpellerDisplayList build_frame(void) {
  active_builder = ImpellerDisplayListBuilderNew(NULL);
  if (!active_builder)
    return NULL;
  ImpellerDisplayList list = NULL;
  if (impeller_test_rect(0, 0, side, side, 0xff000000) == 1 &&
      osprey_frame_paint(side, side) == 1) {
    list = ImpellerDisplayListBuilderCreateDisplayListNew(active_builder);
  }
  ImpellerDisplayListBuilderRelease(active_builder);
  active_builder = NULL;
  return list;
}

static bool frame_matches(void) {
  uint8_t pixels[side][side][4] = {0};
  glReadPixels(0, 0, side, side, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
  if (glGetError() != GL_NO_ERROR)
    return false;
  for (int y = 0; y < side; ++y) {
    for (int x = 0; x < side; ++x) {
      bool divider = x >= 3 && x < side - 5 && y >= 14 && y < 18;
      uint8_t expected[] = {divider ? 244 : 0, divider ? 67 : 0,
                            divider ? 54 : 0, 255};
      if (memcmp(pixels[y][x], expected, sizeof(expected)) != 0) {
        fprintf(stderr, "Unexpected pixel at (%d,%d): %u,%u,%u,%u\n", x, y,
                pixels[y][x][0], pixels[y][x][1], pixels[y][x][2],
                pixels[y][x][3]);
        return false;
      }
    }
  }
  return true;
}

static bool render(ImpellerContext context) {
  const ImpellerISize size = {side, side};
  ImpellerSurface surface = ImpellerSurfaceCreateWrappedFBONew(
      context, 0, kImpellerPixelFormatRGBA8888, &size);
  if (!surface)
    return false;
  ImpellerDisplayList list = build_frame();
  bool ok =
      list && ImpellerSurfaceDrawDisplayList(surface, list) && frame_matches();
  if (list)
    ImpellerDisplayListRelease(list);
  ImpellerSurfaceRelease(surface);
  return ok;
}

static bool test_context(void) {
  void *gles = dlopen("libGLESv3.so", RTLD_NOW);
  if (!gles)
    return false;
  ImpellerContext context =
      ImpellerContextCreateOpenGLESNew(IMPELLER_VERSION, resolve_gl, gles);
  bool ok = context && render(context);
  if (context)
    ImpellerContextRelease(context);
  dlclose(gles);
  return ok;
}

int main(void) {
  if (osprey_main() || ImpellerGetVersion() != IMPELLER_VERSION)
    return 1;
  EGLDisplay display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
  if (!eglInitialize(display, NULL, NULL))
    return 1;
  const EGLint format[] = {EGL_SURFACE_TYPE,
                           EGL_PBUFFER_BIT,
                           EGL_RENDERABLE_TYPE,
                           EGL_OPENGL_ES3_BIT,
                           EGL_RED_SIZE,
                           8,
                           EGL_GREEN_SIZE,
                           8,
                           EGL_BLUE_SIZE,
                           8,
                           EGL_ALPHA_SIZE,
                           8,
                           EGL_STENCIL_SIZE,
                           8,
                           EGL_NONE};
  EGLConfig config;
  EGLint count;
  if (!eglChooseConfig(display, format, &config, 1, &count) || count != 1)
    return 1;
  const EGLint surface_attrs[] = {EGL_WIDTH, side, EGL_HEIGHT, side, EGL_NONE};
  const EGLint context_attrs[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
  EGLSurface surface = eglCreatePbufferSurface(display, config, surface_attrs);
  EGLContext gl =
      eglCreateContext(display, config, EGL_NO_CONTEXT, context_attrs);
  bool ok = eglMakeCurrent(display, surface, surface, gl) && test_context();
  eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
  if (gl != EGL_NO_CONTEXT)
    eglDestroyContext(display, gl);
  if (surface != EGL_NO_SURFACE)
    eglDestroySurface(display, surface);
  eglTerminate(display);
  if (ok)
    puts(
        "Impeller rendered the Osprey Material divider: all 1024 pixels match");
  return ok ? 0 : 1;
}
