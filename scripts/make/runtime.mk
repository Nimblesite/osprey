# ---------------------------------------------------------------------------
# Internal helpers — NOT public targets, NOT in .PHONY
# ---------------------------------------------------------------------------

# [MATH-CODE-C] The runtime's rules are written as C from their Lean
# definitions; no generated file is in git. Make remakes an included file
# before it does anything else, so every target that compiles the runtime, on
# every platform, finds the header current. A header that did not change is
# left alone, so an unchanged runtime is not rebuilt.
RUNTIME_GENERATED_STAMP := src/toolchain/compiler/bin/.runtime-generated.mk
RUNTIME_LEAN_TO_C_BIN := target/release/examples/c
RUNTIME_LEAN_TO_C := $(if $(filter 1,$(RUNTIME_PREBUILT)),$(abspath $(RUNTIME_LEAN_TO_C_BIN)),cargo run --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-lean --example c --)
# Each entry: the Lean file's name, the prefix of its C names, the qualifier of its functions.
RUNTIME_ARC_COUNT := osp_count_ 'static inline __attribute__((always_inline))'
RUNTIME_RULES := list_rules:osp_list_:OSP_LIST_RULE process_rules:osp_:OSP_PROCESS_RULE process_table:osp_:OSP_PROCESS_RULE host_rules:osp_:OSP_HOST_RULE deadline_rules:osp_deadline_:OSP_DEADLINE_RULE channel_rules:osp_channel_:OSP_CHANNEL_RULE gpu_fault_rules:osp_gpu_fault_:OSP_GPU_FAULT_RULE wait_rules:osp_wait_:OSP_WAIT_RULE
ifneq ($(RUNTIME_PREBUILT),1)
$(RUNTIME_GENERATED_STAMP): scripts/make/runtime.mk $(foreach rule,$(RUNTIME_RULES),src/toolchain/compiler/runtime/$(firstword $(subst :, ,$(rule))).lean) $(wildcard src/toolchain/crates/osprey-lean/src/*.rs) src/toolchain/crates/osprey-lean/examples/c.rs
	@$(MKDIR) src/toolchain/compiler/bin
	@set -e; for rule in $(RUNTIME_RULES); do \
	  name="$${rule%%:*}"; rest="$${rule#*:}"; out="src/toolchain/compiler/runtime/$${name}_gen.h"; tmp="$$out.tmp.$$$$"; \
	  $(RUNTIME_LEAN_TO_C) "src/toolchain/compiler/runtime/$$name.lean" "$${rest%%:*}" "$${rest#*:}" "$$tmp" || { rm -f "$$tmp"; exit 1; }; \
	  if cmp -s "$$tmp" "$$out"; then rm -f "$$tmp"; else mv -f "$$tmp" "$$out"; fi; \
	done; echo "# the generated rule headers are current" > $@
# Not `-include`: a rule file that the generator refuses has to stop the build, not leave a stale header.
include $(RUNTIME_GENERATED_STAMP)
endif

# Build the pure-C runtime archives osprey links at `--run` time. One shell
# so `cd` persists; faithful port of the original hardened C recipes.
_test_runtime_incremental: _runtime
	@runtime_mtime() { stat -c %Y "$$1" 2>/dev/null || stat -f %m "$$1"; }; \
	  before="$$(runtime_mtime $(RTB)/libfiber_runtime_gc.a)"; \
	  $(MAKE) _runtime >/dev/null; \
	  after="$$(runtime_mtime $(RTB)/libfiber_runtime_gc.a)"; \
	  if [ "$$before" != "$$after" ]; then \
	    echo "ERROR: unchanged native runtime rebuilt and invalidated the test cache"; \
	    exit 1; \
	  fi

# [FFI-LINK-OLDEST-GLIBC] The compiler and the native archives need no symbol of a newer glibc than the spec names. The first
# line asks for a system so old that the check has to refuse them, so a check that reads nothing can't pass.
.PHONY: _check_runtime_symbols
_check_runtime_symbols:
	OLDEST=2 $(BIN) scripts/ci/runtime-symbols.py --run --quiet | grep -q '^FAIL '
	$(BIN) scripts/ci/runtime-symbols.py --run --quiet | awk '{print; last = $$0} END {exit last !~ /, 0 failed$$/}'

# RUNTIME_PREBUILT=1: a CI job that downloaded the release's archives runs on those, never on its own build of them.
ifeq ($(RUNTIME_PREBUILT),1)
_runtime:
	@for archive in $(filter $(RTB)/%,$(NATIVE_RUNTIME_ARCHIVES)); do \
	  test -s "$$archive" || { echo "ERROR: RUNTIME_PREBUILT=1, and $$archive is not there"; exit 1; }; \
	done
else
_runtime:
	@$(MKDIR) $(RTB)
	@set -e; config_tmp="$(NATIVE_RUNTIME_CONFIG).$$$$"; \
	  { printf '%s\n' \
	      "CC=$(CC)" "AR=$(AR)" "A=$(A)" "B=$(B)" "WARN_MAX=$(WARN_MAX)" "GPU_DEVICE_FLAGS=$(GPU_DEVICE_FLAGS)" \
	      "OSSL=$(OSSL)" "OSPREY_VERSION=$(OSPREY_VERSION)" "FIB_OBJ_OWNERSHIP=$(FIB_OBJ_OWNERSHIP)" "HTTP_OBJ_OWNERSHIP=$(HTTP_OBJ_OWNERSHIP)" \
	      "FIB_OBJ_GC=$(FIB_OBJ_GC)" "HTTP_OBJ_GC=$(HTTP_OBJ_GC)" \
	      "FIB_OBJ_ARC=$(FIB_OBJ_ARC)" "HTTP_OBJ_ARC=$(HTTP_OBJ_ARC)"; \
	    command -v "$(firstword $(CC))" 2>/dev/null || true; \
	    $(CC) --version 2>&1 | sed -n '1p' || true; \
	    command -v "$(firstword $(AR))" 2>/dev/null || true; \
	    $(AR) --version 2>&1 | sed -n '1p' || true; \
	    pkg-config --cflags openssl 2>/dev/null || true; \
	    pkg-config --modversion openssl 2>/dev/null || true; \
	  } >"$$config_tmp"; \
	  if cmp -s "$$config_tmp" "$(NATIVE_RUNTIME_CONFIG)"; then \
	    rm -f "$$config_tmp"; \
	  else \
	    mv "$$config_tmp" "$(NATIVE_RUNTIME_CONFIG)"; \
	  fi; \
	  for archive in $(NATIVE_RUNTIME_ARCHIVES); do \
	    if [ ! -s "$$archive" ]; then rm -f "$(NATIVE_RUNTIME_STAMP)"; break; fi; \
	  done
	@$(MAKE) --no-print-directory -s $(NATIVE_RUNTIME_STAMP)
endif

# GCC stays a choice: the runtime builds with it, warnings as errors. Leaves the default compiler's archives behind.
_test_runtime_gcc:
	$(MAKE) --no-print-directory _runtime CC=gcc
	@strings -a $(RTB)/libfiber_runtime_arc.a | grep -m1 'GCC: '
	$(MAKE) --no-print-directory _runtime

# [RUNTIME-RELEASE-COMPILER] The archives of the Windows release, built on Linux: the clang that the runtime's proofs
# are about, for the target that they are about, with the same pinned MSYS2 headers. MSYS2 ships only its newest clang.
_runtime_windows:
	@headers="$$(bash scripts/proof/windows-headers.sh "$(CURDIR)/target/proof/windows-headers")" && \
	  PKG_CONFIG_LIBDIR=/nonexistent $(MAKE) --no-print-directory _runtime UNAME_S=MINGW64_NT \
	    CC="$(CC) --target=x86_64-w64-windows-gnu -isystem $$headers" AR="$$($(CC) -print-prog-name=llvm-ar)"
	@strings -a $(RTB)/libfiber_runtime_arc.a | grep -m1 'clang version'

GPU_SHADER_SRC := src/toolchain/compiler/runtime/gpu_f64.metal src/toolchain/compiler/runtime/gpu_math64.metal src/toolchain/compiler/runtime/gpu_math_ext.metal src/toolchain/compiler/runtime/gpu_fault_prelude.metal src/toolchain/compiler/runtime/gpu_fault_rules_gen.h src/toolchain/compiler/runtime/gpu_device_lib.metal src/toolchain/compiler/runtime/gpu_quant_lib.metal
# [MATH-CODE-C] [GC-ARC-PERCEUS] memory_arc.c's count decisions, written from their
# proven Lean definitions. A build output: gitignored, never edited.
OSPREY_LEAN_SRC := $(wildcard src/toolchain/crates/osprey-lean/src/*.rs) src/toolchain/crates/osprey-lean/examples/c.rs
ifeq ($(RUNTIME_PREBUILT),1)
$(ARC_COUNT_H):
	@test -s "$@" || { echo "ERROR: RUNTIME_PREBUILT=1, and $@ is not there"; exit 1; }
else
$(ARC_COUNT_H): src/toolchain/compiler/runtime/arc_count.lean $(OSPREY_LEAN_SRC)
	@echo "==> generating $@ from $<"
	@set -e; tmp="$@.tmp.$$$$"; trap 'rm -f "$$tmp"' EXIT; \
	  $(RUNTIME_LEAN_TO_C) $< $(RUNTIME_ARC_COUNT) "$$tmp"; \
	  mv -f "$$tmp" $@
endif

# _runtime_header: the header of a changed copy FROM of one of these Lean files, written beside it as the build writes it [PROOF-GUARD-SIGNED].
_runtime_header: name = $(basename $(notdir $(FROM)))
_runtime_header:
	@$(RUNTIME_LEAN_TO_C) $(FROM) $(if $(filter arc_count,$(name)),$(RUNTIME_ARC_COUNT) $(dir $(FROM))$(name).h,$(patsubst $(name):%,%,$(subst :, ,$(patsubst $(name):%,%,$(filter $(name):%,$(RUNTIME_RULES))))) $(dir $(FROM))$(name)_gen.h)

src/toolchain/compiler/bin/gpu_shader_source.h: $(GPU_SHADER_SRC) scripts/make/embed_gpu_shader.awk
	@$(MKDIR) src/toolchain/compiler/bin
	@set -e; tmp="$@.tmp.$$$$"; trap 'rm -f "$$tmp"' EXIT; awk -f scripts/make/embed_gpu_shader.awk $(GPU_SHADER_SRC) > "$$tmp"; mv -f "$$tmp" $@

src/toolchain/compiler/bin/gpu_metal.o: src/toolchain/compiler/runtime/gpu_metal.m src/toolchain/compiler/bin/gpu_shader_source.h src/toolchain/compiler/runtime/gpu_device.h $(wildcard $(NATIVE_RUNTIME_CONFIG)) Makefile scripts/make/config.mk scripts/make/runtime.mk
	@set -e; tmp="$@.tmp.$$$$"; trap 'rm -f "$$tmp"' EXIT; $(CC) $(A) -fobjc-arc $(GPU_DEVICE_FLAGS) $< -o "$$tmp"; mv -f "$$tmp" $@

src/toolchain/compiler/bin/gpu_opencl.o: src/toolchain/compiler/runtime/gpu_opencl.c src/toolchain/compiler/bin/gpu_shader_source.h src/toolchain/compiler/runtime/gpu_opencl_api.h $(wildcard $(NATIVE_RUNTIME_CONFIG)) Makefile scripts/make/config.mk scripts/make/runtime.mk
	@set -e; tmp="$@.tmp.$$$$"; trap 'rm -f "$$tmp"' EXIT; $(CC) $(B) $< -o "$$tmp"; mv -f "$$tmp" $@

$(NATIVE_RUNTIME_STAMP): $(NATIVE_RUNTIME_INPUTS) $(NATIVE_RUNTIME_CONFIG) Makefile scripts/make/config.mk scripts/make/runtime.mk scripts/make/parallel-jobs.sh $(GPU_DEVICE_NATIVE)
	@echo "==> building C runtime archives ($(RTB)/lib*_runtime.a)"
	@set -e; source "$(CURDIR)/scripts/make/parallel-jobs.sh"; \
	  cd src/toolchain/compiler; $(MKDIR) bin lib; \
	  stage=$$(mktemp -d bin/.native-stage.XXXXXX); \
	  trap 'rm -rf "$$stage"' EXIT; \
	  $(MKDIR) "$$stage/bin/gc" "$$stage/bin/arc"; \
	  for dev in gpu_metal.o gpu_opencl.o; do if [ -f "bin/$$dev" ]; then cp "bin/$$dev" "$$stage/bin/$$dev"; fi; done; \
	  ossl_cflags=$$(pkg-config --cflags openssl 2>/dev/null || true); \
	  run_bg $(CC) $(B) runtime/memory_gc.c            -o "$$stage/bin/memory_gc.o"; \
	  run_bg $(CC) $(B) runtime/memory_arc.c           -o "$$stage/bin/memory_arc.o"; \
	  run_bg $(CC) $(B) runtime/memory_ownership.c     -o "$$stage/bin/memory_ownership.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_gc_shim.h runtime/list_runtime.c     -o "$$stage/bin/gc/list_runtime.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_gc_shim.h runtime/list_rebuild.c     -o "$$stage/bin/gc/list_rebuild.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_gc_shim.h runtime/map_runtime.c      -o "$$stage/bin/gc/map_runtime.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_gc_shim.h runtime/map_runtime_hamt.c -o "$$stage/bin/gc/map_runtime_hamt.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/list_runtime.c        -o "$$stage/bin/arc/list_runtime.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/list_rebuild.c        -o "$$stage/bin/arc/list_rebuild.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/map_runtime.c         -o "$$stage/bin/arc/map_runtime.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/map_runtime_hamt.c    -o "$$stage/bin/arc/map_runtime_hamt.o"; \
	  run_bg $(CC) $(A) -include runtime/osp_arc_shim.h runtime/string_runtime.c      -o "$$stage/bin/arc/string_runtime.o"; \
	  run_bg $(CC) $(A) -include runtime/osp_arc_shim.h runtime/string_runtime_list.c -o "$$stage/bin/arc/string_runtime_list.o"; \
	  run_bg $(CC) $(A) -include runtime/osp_arc_shim.h runtime/string_utf16.c -o "$$stage/bin/arc/string_utf16.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/json_runtime.c        -o "$$stage/bin/arc/json_runtime.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/json_text.c           -o "$$stage/bin/arc/json_text.o"; \
	  run_bg $(CC) $(B) -include runtime/osp_arc_shim.h runtime/json_codec.c          -o "$$stage/bin/arc/json_codec.o"; \
	  run_bg $(CC) $(A) -include runtime/osp_arc_shim.h runtime/file_runtime.c        -o "$$stage/bin/arc/file_runtime.o"; \
	  run_bg $(CC) -c -fPIC -O2 $(FRAME_POINTERS) $(WARN_MAX) -Wpedantic -std=c11 -D_GNU_SOURCE runtime/fiber_runtime.c -o "$$stage/bin/fiber_runtime.o"; \
	  run_bg $(CC) $(A) runtime/system_runtime.c       -o "$$stage/bin/system_runtime.o"; \
	  run_bg $(CC) $(A) runtime/file_runtime.c         -o "$$stage/bin/file_runtime.o"; \
	  run_bg $(CC) $(A) runtime/effects_runtime.c      -o "$$stage/bin/effects_runtime.o"; \
	  run_bg $(CC) $(A) runtime/effects_coro.c         -o "$$stage/bin/effects_coro.o"; \
	  run_bg $(CC) $(A) runtime/string_runtime.c       -o "$$stage/bin/string_runtime.o"; \
	  run_bg $(CC) $(A) runtime/string_runtime_list.c  -o "$$stage/bin/string_runtime_list.o"; \
	  run_bg $(CC) $(A) runtime/string_utf16.c         -o "$$stage/bin/string_utf16.o"; \
	  run_bg $(CC) $(B) runtime/float_spelling.c       -o "$$stage/bin/float_spelling.o"; \
	  run_bg $(CC) $(B) runtime/list_runtime.c         -o "$$stage/bin/list_runtime.o"; \
	  run_bg $(CC) $(B) runtime/list_rebuild.c         -o "$$stage/bin/list_rebuild.o"; \
	  run_bg $(CC) $(B) runtime/map_runtime.c          -o "$$stage/bin/map_runtime.o"; \
	  run_bg $(CC) $(B) runtime/map_runtime_hamt.c     -o "$$stage/bin/map_runtime_hamt.o"; \
	  run_bg $(CC) $(B) runtime/json_runtime.c         -o "$$stage/bin/json_runtime.o"; \
	  run_bg $(CC) $(B) runtime/json_text.c            -o "$$stage/bin/json_text.o"; \
	  run_bg $(CC) $(B) runtime/json_codec.c           -o "$$stage/bin/json_codec.o"; \
	  run_bg $(CC) $(B) runtime/ffi_runtime.c          -o "$$stage/bin/ffi_runtime.o"; \
	  run_bg $(CC) $(B) runtime/term_runtime.c         -o "$$stage/bin/term_runtime.o"; \
	  run_bg $(CC) $(B) runtime/random_runtime.c       -o "$$stage/bin/random_runtime.o"; \
	  run_bg $(CC) $(B) $(GPU_DEVICE_FLAGS) runtime/gpu_runtime.c -o "$$stage/bin/gpu_runtime.o"; \
	  run_bg $(CC) $(B) runtime/gpu_lifetime.c         -o "$$stage/bin/gpu_lifetime.o"; \
	  run_bg $(CC) $(B) runtime/gpu_map_file.c         -o "$$stage/bin/gpu_map_file.o"; \
	  run_bg $(CC) $(B) runtime/gpu_elements.c         -o "$$stage/bin/gpu_elements.o"; \
	  run_bg $(CC) $(B) runtime/gpu_host.c             -o "$$stage/bin/gpu_host.o"; \
	  run_bg $(CC) $(B) runtime/tensor_file.c          -o "$$stage/bin/tensor_file.o"; \
	  run_bg $(CC) $(B) runtime/tensor_list.c          -o "$$stage/bin/tensor_list.o"; \
	  run_bg $(CC) $(B) runtime/test_runtime.c         -o "$$stage/bin/test_runtime.o"; \
	  run_bg $(CC) $(B) runtime/native_bridge.c        -o "$$stage/bin/native_bridge.o"; \
	  run_bg $(CC) $(B) runtime/native_bridge_lifecycle.c -o "$$stage/bin/native_bridge_lifecycle.o"; \
	  run_bg $(CC) $(B) runtime/native_scene.c         -o "$$stage/bin/native_scene.o"; \
	  run_bg $(CC) $(B) runtime/coverage_runtime.c     -o "$$stage/bin/coverage_runtime.o"; \
	  run_bg $(CC) $(B) runtime/profiler_runtime.c     -o "$$stage/bin/profiler_runtime.o"; \
	  run_bg $(CC) $(B) runtime/profiler_sampler.c     -o "$$stage/bin/profiler_sampler.o"; \
	  run_bg $(CC) $(B) runtime/profiler_store.c       -o "$$stage/bin/profiler_store.o"; \
	  run_bg $(CC) $(B) runtime/profiler_dump.c        -o "$$stage/bin/profiler_dump.o"; \
	  run_bg $(CC) $(B) $(RUNTIME_VERSION_FLAG) runtime/profiler_stream.c -o "$$stage/bin/profiler_stream.o"; \
	  run_bg $(CC) $(B) $(RUNTIME_VERSION_FLAG) runtime/runtime_version.c -o "$$stage/bin/runtime_version.o"; \
	  run_bg $(CC) $(B) runtime/profiler_endpoint.c     -o "$$stage/bin/profiler_endpoint.o"; \
	  run_bg $(CC) -c -fPIC -O2 $(FRAME_POINTERS) -D_FORTIFY_SOURCE=2 -fstack-protector-strong $(WARN_MAX) \
	        -Wformat -Werror=format-security -Werror=implicit-function-declaration \
	        -Werror=incompatible-pointer-types -Werror=int-conversion -Warray-bounds -ftrapv \
	        -fno-delete-null-pointer-checks -fno-strict-overflow -fno-strict-aliasing \
	        -DWITH_OPENSSL $(OSSL) $$ossl_cflags \
	        runtime/http_shared.c -o "$$stage/bin/http_shared.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_fields.c -o "$$stage/bin/http_fields.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_client_runtime.c      -o "$$stage/bin/http_client_runtime.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_client_transport.c    -o "$$stage/bin/http_client_transport.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_client_response.c     -o "$$stage/bin/http_client_response.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_client_framing.c      -o "$$stage/bin/http_client_framing.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_client_chunks.c       -o "$$stage/bin/http_client_chunks.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_server_request.c     -o "$$stage/bin/http_server_request.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_server_response.c    -o "$$stage/bin/http_server_response.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_server_runtime.c      -o "$$stage/bin/http_server_runtime.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/http_server_pool.c      -o "$$stage/bin/http_server_pool.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/websocket_client_runtime.c -o "$$stage/bin/websocket_client_runtime.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/websocket_server_runtime.c -o "$$stage/bin/websocket_server_runtime.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/websocket_frames.c         -o "$$stage/bin/websocket_frames.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/tls_client_runtime.c        -o "$$stage/bin/tls_client_runtime.o"; \
	  run_bg $(CC) $(A) $(OSSL) $$ossl_cflags runtime/file_server_runtime.c       -o "$$stage/bin/file_server_runtime.o"; \
	  run_bg $(CC) $(A) runtime/media_render_runtime.c -o "$$stage/bin/media_render_runtime.o"; \
	  flush_jobs; \
	  publish_archive() { \
	    name=$$1; shift; \
	    (cd "$$stage" && $(AR) rcs "$$name" "$$@") && \
	    cp "$$stage/$$name" "$$stage/lib-copy" && \
	    mv -f "$$stage/$$name" "bin/$$name" && \
	    mv -f "$$stage/lib-copy" "lib/$$name"; \
	  }; \
	  publish_archive libfiber_runtime_gc.a $(FIB_OBJ_GC); \
	  publish_archive libhttp_runtime_gc.a $(HTTP_OBJ_GC); \
	  publish_archive libfiber_runtime_arc.a $(FIB_OBJ_ARC); \
	  publish_archive libhttp_runtime_arc.a $(HTTP_OBJ_ARC); \
	  publish_archive libfiber_runtime_ownership.a $(FIB_OBJ_OWNERSHIP); \
	  publish_archive libhttp_runtime_ownership.a $(HTTP_OBJ_OWNERSHIP)
	@touch $@

# Build the ARC and ownership WASI archives [WASM-TARGET-MEMORY].
# WASM_RUNTIME_PREBUILT=1: a CI job that downloaded build-wasm-runtime's archives runs on those, never rebuilding them.
ifeq ($(WASM_RUNTIME_PREBUILT),1)
_runtime_wasm:
	@for archive in $(RTB)/$(WASM_ARC_LIB) src/toolchain/compiler/lib/$(WASM_ARC_LIB) $(RTB)/$(WASM_OWNERSHIP_LIB) src/toolchain/compiler/lib/$(WASM_OWNERSHIP_LIB); do \
	  test -s "$$archive" || { echo "ERROR: WASM_RUNTIME_PREBUILT=1, and $$archive is not there"; exit 1; }; \
	done

_runtime_wasm_direct: _runtime_wasm
	@for mod in $(RTB)/osprey_runtime_wasm_arc.wasm src/toolchain/compiler/lib/osprey_runtime_wasm_arc.wasm $(RTB)/osprey_runtime_wasm_ownership.wasm src/toolchain/compiler/lib/osprey_runtime_wasm_ownership.wasm; do \
	  test -s "$$mod" || { echo "ERROR: WASM_RUNTIME_PREBUILT=1, and $$mod is not there"; exit 1; }; \
	done
else
_runtime_wasm: $(ARC_COUNT_H)
	@if [ -z "$(WASI_SYSROOT)" ]; then \
	  echo "ERROR: no WASI sysroot found. Install it with 'brew install lld wasi-libc'"; \
	  echo "       (macOS) or the wasi-sdk, or set WASI_SYSROOT=/path/to/wasi-sysroot."; \
	  exit 1; fi
	@echo "==> building wasm runtime archives ($(WASM_TARGET), sysroot $(WASI_SYSROOT))"
	@set -e; source "$(CURDIR)/scripts/make/parallel-jobs.sh"; \
	  cd src/toolchain/compiler; $(MKDIR) bin lib; \
	  stage=$$(mktemp -d bin/.wasm-stage.XXXXXX); \
	  trap 'rm -rf "$$stage"' EXIT; \
	  $(MKDIR) "$$stage/bin/wasm/arc"; \
	  for u in $(WASM_ARC_RT_SRC); do \
	    shim=""; case " $(WASM_ARC_SHIM_SRC) " in *" $$u "*) shim="-include runtime/osp_arc_shim.h";; esac; \
	    run_bg $(WASM_CC) $(WASM_CFLAGS) $(RUNTIME_VERSION_FLAG) $$shim runtime/$$u.c -o "$$stage/bin/wasm/arc/$$u.o"; \
	  done; \
	  run_bg $(WASM_CC) $(WASM_CFLAGS) runtime/memory_ownership.c -o "$$stage/bin/wasm/arc/memory_ownership.o"; \
	  flush_jobs; \
	  (cd "$$stage" && $(WASM_AR) rcs "$(WASM_ARC_LIB)" $(addprefix bin/wasm/arc/,$(addsuffix .o,$(WASM_ARC_RT_SRC)))); \
	  (cd "$$stage" && $(WASM_AR) rcs "$(WASM_OWNERSHIP_LIB)" $(addprefix bin/wasm/arc/,$(addsuffix .o,$(WASM_OWNERSHIP_RT_SRC)))); \
	  if [ -n "$(WASM_NM)" ]; then \
	    bad=$$($(WASM_NM) -u "$$stage/$(WASM_ARC_LIB)" "$$stage/$(WASM_OWNERSHIP_LIB)" | grep -E ' U (abort|exit)$$' || true); \
	    if [ -n "$$bad" ]; then echo "ERROR: WASI runtime archive imports abort/exit [FAILURE-EXPLICIT]: $$bad" >&2; exit 1; fi; \
	  fi; \
	  for libname in $(WASM_ARC_LIB) $(WASM_OWNERSHIP_LIB); do \
	    cp "$$stage/$$libname" "$$stage/lib-copy"; \
	    mv -f "$$stage/$$libname" "bin/$$libname"; \
	    mv -f "$$stage/lib-copy" "lib/$$libname"; \
	  done

# The runtime modules `wasm32-direct` joins with each program, one per memory
# backend [WASM-TARGET-DIRECT-RUNTIME]: the WASI archive, wasi-libc's command
# entry and every libc and libm function, exported by name. The join keeps only
# what a program reaches, so carrying all of libc costs a program nothing.
_runtime_wasm_direct: _runtime_wasm
	@echo "==> building wasm32-direct runtime modules"
	@set -e; cd src/toolchain/compiler; $(MKDIR) bin lib; \
	  stage=$$(mktemp -d bin/.wasm-direct-stage.XXXXXX); \
	  trap 'rm -rf "$$stage"' EXIT; \
	  sys="$(WASI_SYSROOT)/lib/$(WASM_TARGET)"; \
	  $(WASM_CC) $(WASM_CFLAGS) runtime/wasm_direct_entry.c -o "$$stage/wasm_direct_entry.o"; \
	  forced=$$($(WASM_NM) --defined-only -g -j "$$sys/libc.a" "$$sys/libm.a" 2>/dev/null \
	    | grep -v ':$$' | grep -v '^$$' | sort -u | sed 's/^/-u /'); \
	  case "$$forced" in *"-u puts"*) ;; *) echo "error: '$(WASM_NM)' listed no libc symbols to keep, puts among them; install llvm-nm or set WASM_NM" >&2; exit 1;; esac; \
	  for mem in arc ownership; do \
	    wasm-ld "$$sys/crt1-command.o" "$$stage/wasm_direct_entry.o" \
	      --whole-archive bin/libosprey_runtime_wasm_$$mem.a --no-whole-archive \
	      "$$sys/libc.a" "$$sys/libm.a" $$forced --stack-first -z stack-size=8388608 \
	      --export-all --export-table --allow-undefined -o "$$stage/osprey_runtime_wasm_$$mem.wasm"; \
	    cp "$$stage/osprey_runtime_wasm_$$mem.wasm" "$$stage/lib-copy"; \
	    mv -f "$$stage/osprey_runtime_wasm_$$mem.wasm" "bin/osprey_runtime_wasm_$$mem.wasm"; \
	    mv -f "$$stage/lib-copy" "lib/osprey_runtime_wasm_$$mem.wasm"; \
	  done
endif

# The runtime bitcode `osprey hunt` links under KLEE [SYMEX-RUNTIME-BITCODE]:
# the portable runtime subset plus the mock C library, compiled with KLEE's
# clang and linked into one module. Skips loudly without the toolchain, so
# `make build` stays green on a machine without KLEE. The closed-module check
# [SYMEX-MOCK-CLOSED] fails the build on any undefined symbol KLEE does not
# itself provide: that is a libc call the mock forgot.
# Every unit, plugin, and `opt` pass writes to distinct files inside a per-run
# staging directory and publishes atomically with `mv -f` only after closure
# verification, preventing in-place `opt` truncation and concurrent-build races.
_runtime_klee:
	@if [ -z "$(KLEE_PREFIX)" ] || [ ! -x "$(KLEE_CC)" ]; then \
	  echo "(KLEE toolchain not found — symbolic GC/ARC runtimes not built)"; exit 0; fi; \
	set -e; source "$(CURDIR)/scripts/make/parallel-jobs.sh"; \
	mkdir -p src/toolchain/compiler/bin; \
	cd src/toolchain/compiler; \
	stage=$$(mktemp -d bin/.klee-stage.XXXXXX); \
	trap 'rm -rf "$$stage"' EXIT; \
	mkdir -p "$$stage/gc" "$$stage/arc"; \
	plugin="$$stage/libosprey_gc_roots.so"; \
	run_bg $(KLEE_LLVM_BIN)/clang++ -fPIC -fno-exceptions -fno-rtti -shared \
	  $$($(KLEE_LLVM_BIN)/llvm-config --cxxflags) llvm/gc_roots.cpp \
	  -o "$$plugin" $$($(KLEE_LLVM_BIN)/llvm-config --ldflags --libs --system-libs); \
	for backend in gc arc; do \
	  echo "==> building symbolic $$backend runtime"; \
	  case $$backend in gc) shims="$(KLEE_GC_SHIMS)";; arc) shims="$(KLEE_ARC_SHIMS)";; esac; \
	  for u in $(KLEE_RT_SRC) memory_$$backend; do \
	    shim=""; case " $$shims " in *" $$u "*) shim="-include runtime/osp_$${backend}_shim.h";; esac; \
	    run_bg $(KLEE_CC) $(KLEE_CFLAGS) $$shim runtime/$$u.c -o "$$stage/$$backend/$$(basename $$u).bc"; \
	  done; \
	done; \
	flush_jobs; \
	prepare_backend() { \
	  backend=$$1; \
	  objects=""; \
	  for u in $(KLEE_RT_SRC) memory_$$backend; do objects="$$objects $$stage/$$backend/$$(basename $$u).bc"; done; \
	  linked="$$stage/$$backend/linked.bc"; \
	  o2="$$stage/$$backend/o2.bc"; \
	  final="$$stage/$$backend/final.bc"; \
	  $(KLEE_LINK) $$objects -o "$$linked"; \
	  $(KLEE_LLVM_BIN)/opt -disable-simplify-libcalls -vectorize-loops=false -vectorize-slp=false \
	    -passes='default<O2>' "$$linked" -o "$$o2"; \
	  if [ "$$backend" = gc ]; then \
	    $(KLEE_LLVM_BIN)/opt -load-pass-plugin="$$plugin" \
	      -passes='osprey-gc-roots,osprey-runtime-prepared' -verify-each "$$o2" -o "$$final"; \
	  else \
	    $(KLEE_LLVM_BIN)/opt -load-pass-plugin="$$plugin" \
	      -passes=osprey-runtime-prepared -verify-each "$$o2" -o "$$final"; \
	  fi; \
	  $(MAKE) -C "$(CURDIR)" --no-print-directory -s _klee_closure \
	    RUNTIME="$$(pwd)/$$final" KLEE_BACKEND=$$backend; \
	}; \
	run_bg prepare_backend gc; \
	run_bg prepare_backend arc; \
	flush_jobs; \
	mv -f "$$plugin" bin/libosprey_gc_roots.so; \
	mv -f "$$stage/gc/final.bc" bin/libosprey_runtime_klee_gc.bc; \
	mv -f "$$stage/arc/final.bc" bin/libosprey_runtime_klee_arc.bc

# [SYMEX-MOCK-CLOSED] A closed KLEE module needs no symbol KLEE does not
# provide. RUNTIME is the linked bitcode; KLEE_BACKEND only labels the error.
# Each stage reports its own failure: a broken nm or awk is an error even
# though it prints no symbols, and only grep's exit 1 (no matches) means the
# closure is empty. A swallowing `|| true` here would accept an empty result
# from a tool that never ran.
_klee_closure:
	@set -e; status=0; symbols="$$("$(KLEE_NM)" --undefined-only "$(RUNTIME)")" \
	  || { echo "ERROR: $(KLEE_NM) failed on $(RUNTIME)"; exit 1; }; \
	  names="$$(printf '%s\n' "$$symbols" | awk '{print $$2}')" \
	  || { echo "ERROR: cannot read symbol names from $(RUNTIME)"; exit 1; }; \
	  open="$$(printf '%s\n' "$$names" | grep -Ev '$(KLEE_PROVIDED)')" || status=$$?; \
	  if [ "$$status" -gt 1 ]; then echo "ERROR: cannot filter provided symbols from $(RUNTIME)"; exit 1; fi; \
	  if [ -n "$$open" ]; then echo "ERROR: symbolic $(KLEE_BACKEND) runtime is not closed:"; echo "$$open"; exit 1; fi

# _corpus_lists: the lists of programs that WebAssembly, the phones and ownership refuse name every
# one, asked of the compiler alone: no simulator, no program runs. A new test without its line fails here.
.PHONY: _corpus_lists
_corpus_lists:
	OSPREY_CORPUS_PART=lists OSPREY_TARGET=wasm32 zsh src/toolchain/crates/run_test_corpus.sh
	OSPREY_CORPUS_PART=lists OSPREY_TARGET=ios-sim zsh src/toolchain/crates/run_test_corpus.sh
	OSPREY_CORPUS_PART=lists zsh src/toolchain/crates/run_test_corpus.sh ownership
