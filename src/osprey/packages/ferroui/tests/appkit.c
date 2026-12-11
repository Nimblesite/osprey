// [FERROUI-RAW] Test helper for tests/main.ospml's window journey. What macOS holds for
// @osprey/ferroui's window, read back from AppKit through the Objective-C runtime (looked up at run
// time, so this links anywhere): the titles of the window's menu bar and the process name. "" where
// AppKit is absent (Linux, Windows) or in FerroUI's headless mode.
#include <stdlib.h>
#include <string.h>
#if defined(__APPLE__)
#include <dlfcn.h>
typedef void *Object;
typedef Object (*GetClass)(const char *);
typedef Object (*Selector)(const char *);
typedef void (*GetIvar)(Object, const char *, Object *);

static Object call(Object receiver, const char *selector) {
    Selector sel = (Selector)dlsym(RTLD_DEFAULT, "sel_registerName");
    Object (*send)(Object, Object) = (Object (*)(Object, Object))dlsym(RTLD_DEFAULT, "objc_msgSend");
    return receiver == NULL ? NULL : send(receiver, sel(selector));
}

static Object class_named(const char *name) {
    GetClass get = (GetClass)dlsym(RTLD_DEFAULT, "objc_getClass");
    return get == NULL ? NULL : get(name);
}

static void append(char *out, size_t size, Object string) {
    const char *(*utf8)(Object, Object) = (const char *(*)(Object, Object))dlsym(RTLD_DEFAULT, "objc_msgSend");
    Selector sel = (Selector)dlsym(RTLD_DEFAULT, "sel_registerName");
    const char *text = string == NULL ? "" : utf8(string, sel("UTF8String"));
    if (out[0] != '\0') strncat(out, ",", size - strlen(out) - 1);
    strncat(out, text == NULL ? "" : text, size - strlen(out) - 1);
}
#endif

const char *ferroui_appkit_menu_titles(void) {
    static char out[1024];
    out[0] = '\0';
#if defined(__APPLE__)
    if (getenv("FERROUI_HEADLESS") != NULL) return out;
    Object window = call(call(call(class_named("NSApplication"), "sharedApplication"), "windows"), "firstObject");
    Object menu = NULL;
    GetIvar ivar = (GetIvar)dlsym(RTLD_DEFAULT, "object_getInstanceVariable");
    if (window == NULL || ivar == NULL) return out;
    ivar(window, "_menu", &menu);
    if (menu == NULL) return out;
    Selector sel = (Selector)dlsym(RTLD_DEFAULT, "sel_registerName");
    long (*count)(Object, Object) = (long (*)(Object, Object))dlsym(RTLD_DEFAULT, "objc_msgSend");
    _Bool (*flag)(Object, Object) = (_Bool (*)(Object, Object))dlsym(RTLD_DEFAULT, "objc_msgSend");
    Object (*item_at)(Object, Object, long) = (Object (*)(Object, Object, long))dlsym(RTLD_DEFAULT, "objc_msgSend");
    long items = count(menu, sel("numberOfItems"));
    for (long index = flag(menu, sel("hasGlobalMenuItem")) ? 1 : 0; index < items; ++index)
        append(out, sizeof out, call(call(item_at(menu, sel("itemAtIndex:"), index), "submenu"), "title"));
#endif
    return out;
}

const char *ferroui_appkit_process_name(void) {
    static char out[256];
    out[0] = '\0';
#if defined(__APPLE__)
    if (getenv("FERROUI_HEADLESS") == NULL)
        append(out, sizeof out, call(call(class_named("NSProcessInfo"), "processInfo"), "processName"));
#endif
    return out;
}

// Where the headless journey writes its PNG (FERROUI_SHOT), "" when the runner asks for none.
const char *ferroui_shot_path(void) {
    const char *path = getenv("FERROUI_SHOT");
    return path == NULL ? "" : path;
}

// 1 when AppKit holds the windowed journey's menus (a Mac, not headless), else 0.
long ferroui_appkit_present(void) {
#if defined(__APPLE__)
    return getenv("FERROUI_HEADLESS") == NULL ? 1 : 0;
#else
    return 0;
#endif
}
