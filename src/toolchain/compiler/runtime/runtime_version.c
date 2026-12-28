// The Osprey release this archive belongs to. The compiler reads the text out of
// the archive before it links it, and refuses an archive of another release
// [FFI-LINK-OWN-RUNTIME]. It is a line of
// its own, for grep. No program refers to it, so none carries it.
#ifndef OSP_RUNTIME_VERSION
#error "build this unit with the release it belongs to: -DOSP_RUNTIME_VERSION"
#endif

extern const char osp_runtime_version[];
const char osp_runtime_version[] = "\nosprey-runtime-version=" OSP_RUNTIME_VERSION "\n";
