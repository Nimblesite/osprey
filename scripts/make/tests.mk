# --- rust (src/toolchain/crates/) ---------------------------------------------------------
# `--no-fail-fast` runs every test binary, as the CI shards do, so one run names every failure;
# any failure still fails the target. Coverage via cargo-llvm-cov.
# `--profile ci` is the workspace's fast-compile profile (see src/toolchain/Cargo.toml).
# `_runtime_wasm_direct` (which builds `_runtime_wasm` first) is a prerequisite: osprey-wasm's
# tests and the wasm32-direct CLI tests join with its runtime modules, and the coverage gate below already
# DEPENDS on it: osprey-cli's wasm end-to-end test (src/toolchain/crates/osprey-cli/src/wasm.rs)
# self-skips unless wasm-ld, a WASI sysroot and libosprey_runtime_wasm_arc.a are all
# present, and skipping it drops osprey-cli from 96.7% to 94.8% — under its 95%
# floor. Without this line the archive is whatever an earlier target happened to
# leave behind, so a plain `make clean && make ci` fails on a coverage number
# that says nothing about the code that changed. Build what the gate measures.
_test_rust: _runtime_wasm_direct _checkout_registry_inventory _checkout_examples
	@echo "==> [rust] running tests with coverage..."
	@$(MKDIR) $(COVERAGE_DIR) $(LOG_DIR)
	set -o pipefail && RUST_TEST_THREADS=$${RUST_TEST_THREADS:-4} cargo llvm-cov --manifest-path src/toolchain/Cargo.toml --workspace --profile ci --no-fail-fast --lcov --output-path $(RUST_LCOV) -- $(addprefix --skip ,$(RUST_DOWNSTREAM_TESTS)) 2>&1 | tee $(RUST_LOG)

# CI's shards of _test_rust: the slowest tests by name, each in its own job, and everything else.
# The corpus shard takes the whole-corpus compile checks (RUST_SHARD_CORPUS), which pushed rest past its 25-minute budget.
# The coverage job merges their reports; scripts/ci/ci-scope.test.mjs holds the shards to one another.
RUST_SHARD_PACKAGES := every_ported_package_matches_its_cpython_oracle_under_every_memory_backend
# fiber_lifetime's 96 s of whole-program runs left rest the longest shard; packages had the slack.
RUST_SHARD_FIBERS := finished_fibers_are_reclaimed_in_every_backend finished_channels_are_reclaimed_in_every_backend shared_channels_end_with_their_last_sharer fibers_blocked_for_ever_are_named_by_the_collector a_wasm_wait_nothing_can_wake_reports_once_and_diverges
RUST_SHARD_CORPUS := no_corpus_program_emits_a_reference_to_an_undefined_symbol every_language_test_and_benchmark_source_compiles_to_ir failscompilation_corpus_drives_rejection_paths failscompilation_corpus_matches_its_expected_diagnostics ml_and_default_twins_emit_identical_ir shipped_sources_have_no_unused_bindings default_corpus_formats_idempotently ml_corpus_formats_idempotently ml_clause_and_match_surface_forms_are_preserved no_corpus_program_carries_a_removable_parameter_annotation no_corpus_program_carries_a_removable_return_annotation no_ml_corpus_program_carries_a_removable_signature
# [REPO-SPLIT-CANARY] These build a program of Osprey Native, the package manager or Perception, so they need
# those repositories laid. The coverage shards skip them by name; `_test_rust_downstream` runs exactly these.
RUST_DOWNSTREAM_TESTS := a_native_boundary_package_builds_one_wasm_module_exporting_the_boundary the_daw_renderer_exits_one_on_every_failure_and_zero_when_it_writes assembled_native_app_type_checks package_docs_export_the_signal_flow_package_with_its_ui_dependency
RUST_SHARD_ARGS_packages := --test python_packages --test fiber_lifetime -- $(RUST_SHARD_PACKAGES) $(RUST_SHARD_FIBERS)
RUST_SHARD_ARGS_corpus := --test emitted_ir_is_wellformed --test examples_compile --test cross_flavor_ir_equiv --test example_warning_hygiene --test corpus --test annotations_suite -- $(RUST_SHARD_CORPUS)
# The longest whole test files run in a shard of their own, so that rest stays under 15 minutes [CI-PHASES].
# rest runs every other test file of the workspace, found on disk, so a new file is in it from the start.
RUST_SHARD_SUITES := dart_flavor fiber_suite model_suite modes_suite program_suite
RUST_TEST_FILES := $(sort $(basename $(notdir $(wildcard src/toolchain/crates/*/tests/*.rs))))
RUST_SHARD_ARGS_suites := $(addprefix --test ,$(RUST_SHARD_SUITES))
RUST_SHARD_ARGS_rest := --lib --bins $(addprefix --test ,$(filter-out $(RUST_SHARD_SUITES),$(RUST_TEST_FILES))) -- $(addprefix --skip ,$(RUST_SHARD_PACKAGES) $(RUST_SHARD_FIBERS) $(RUST_SHARD_CORPUS) $(RUST_DOWNSTREAM_TESTS))

.PHONY: _checkout_registry_inventory _checkout_examples _test_rust_shard _test_rust_downstream
# CI's test-downstream-rust job lays the three repositories first (scripts/ci/downstream.sh). A filter that
# matches no test would pass, so the run must report one `ok` for each name.
RUST_DOWNSTREAM_LOG = $(LOG_DIR)/rust-downstream.log
_test_rust_downstream:
	@echo "==> [rust] the split repositories' tests..."
	@$(MKDIR) $(LOG_DIR)
	set -o pipefail && cargo test --manifest-path src/toolchain/Cargo.toml --release -p osprey-cli --bins --test cli_e2e --test project_e2e -- $(RUST_DOWNSTREAM_TESTS) 2>&1 | tee $(RUST_DOWNSTREAM_LOG)
	@ran=$$(grep -cE '^test .* \.\.\. ok$$' $(RUST_DOWNSTREAM_LOG)); [ "$$ran" -eq $(words $(RUST_DOWNSTREAM_TESTS)) ] || { echo "downstream: $$ran of $(words $(RUST_DOWNSTREAM_TESTS)) tests ran and passed" >&2; exit 1; }
_checkout_registry_inventory:
	bash scripts/ci/downstream.sh --checkout-only osprey-packages

# osprey-examples' main in $(EXAMPLES_ROOT) [EXAMPLES-CANARY]: the compiler, formatter and language server
# tests read its programs (Talon Bank's server, the graphics scenes), as do the Apple and
# Windows host targets.
_checkout_examples:
	bash scripts/ci/downstream.sh --checkout-only osprey-examples

_test_rust_shard: _runtime_wasm_direct _checkout_examples $(if $(filter rest,$(RUST_SHARD)),_checkout_registry_inventory)
	@echo "==> [rust] running shard $(RUST_SHARD) with coverage..."
	@$(MKDIR) $(COVERAGE_DIR) $(LOG_DIR)
	set -o pipefail && RUST_TEST_THREADS=$${RUST_TEST_THREADS:-4} cargo llvm-cov --manifest-path src/toolchain/Cargo.toml --workspace --profile ci --no-fail-fast --lcov --output-path $(RUST_LCOV) $(RUST_SHARD_ARGS_$(RUST_SHARD)) 2>&1 | tee $(RUST_LOG)


# Every crate under src/toolchain/crates/ must have a valid threshold and measured lines.
# Check inventory before results so an omitted crate cannot silently pass.
# Lines AND functions are gated per crate: lines-only let a crate add an
# uncalled function without moving the number the gate reads (#232). Function
# floors started at the measured value less one on 2026-11-27 and only go up.
# Every workspace member, as its path under src/toolchain: the Rust gate walks
# these, so a crate outside crates/ (tree-sitter-osprey) is gated too (#232).
RUST_WORKSPACE_MEMBERS = sed -n '/^members = \[/,/^\]/p' src/toolchain/Cargo.toml | grep -o '"[^"]*"' | tr -d '"'
# zed-extension is Zed's WASM host boundary: lib.rs is calls into Zed's host
# imports, which cannot execute outside Zed; its launch policy (command.rs) is
# unit-tested and its real stdio coverage belongs to the osprey-lsp suite.
# The browser compiler boundary is exercised as WASI by the website smoke
# test and Playwright, outside native cargo llvm-cov.
RUST_COV_EXEMPT ?= zed-extension osprey-browser
# Keep deferred Dart paths visible in the coverage report and apply the
# existing line and function floors to active source.
# Portable to Windows: `jq -j` keeps a native jq's CRLF out of the values, and an
# `SF:` path may carry a drive colon and backslashes, so it is normalized, not split on `:`.
_coverage_check_rust:
	@if [ ! -f "$(COVERAGE_THRESHOLDS_FILE)" ]; then echo "FAIL: $(COVERAGE_THRESHOLDS_FILE) not found"; exit 1; fi; \
	if [ ! -f $(RUST_LCOV) ]; then echo "[rust] FAIL: $(RUST_LCOV) not produced"; exit 1; fi; \
	fail=0; members=$$($(RUST_WORKSPACE_MEMBERS)); \
	for crate in $$(jq -ej '.projects.rust | keys | join(" ")' "$(COVERAGE_THRESHOLDS_FILE)"); do \
	  printf '%s\n' $$members | grep -q "\(^\|/\)$$crate$$" || { \
	    echo "[rust] $$crate FAIL: gated in $(COVERAGE_THRESHOLDS_FILE) but not a workspace member"; fail=1; }; \
	done; \
	for member in $$members; do \
	  crate=$${member##*/}; \
	  if printf '%s\n' $(RUST_COV_EXEMPT) | grep -qx "$$crate"; then echo "[rust] $$crate EXEMPT (RUST_COV_EXEMPT)"; continue; fi; \
	  jq -e --arg c "$$crate" '.projects.rust | has($$c)' "$(COVERAGE_THRESHOLDS_FILE)" >/dev/null || { \
	    echo "[rust] $$crate FAIL: workspace member $$member is neither gated in $(COVERAGE_THRESHOLDS_FILE) nor in RUST_COV_EXEMPT -- an ungated crate cannot regress visibly"; fail=1; continue; }; \
	  threshold=$$(jq -ej --arg c "$$crate" '.projects.rust[$$c].threshold | if type == "number" and . >= 95 and . <= 100 and floor == . then . else error("Rust coverage threshold must be an integer in 95..100") end' "$(COVERAGE_THRESHOLDS_FILE)") || exit 1; \
	  set -- $$(awk -v member="$$member" 'BEGIN { root="/src/toolchain/" member "/" } \
	    index($$0,"SF:")==1 { \
	      path=substr($$0,4); gsub(/\\/,"/",path); start=index(path,root); group=""; \
	      if (start) { \
	        relative=substr(path,start+length(root)); group="active"; \
	        if ((member=="crates/osprey-syntax" && index(relative,"src/dart/")==1) || \
	            (member=="crates/osprey-project" && relative=="src/dart_packages.rs")) group="dart"; \
	      } next \
	    } \
	    group!="" { split($$0,kv,":"); count[group,kv[1]]+=kv[2] } \
	    END { printf "%d %d %d %d %d %d %d %d", count["active","LH"], count["active","LF"], \
	      count["active","FNH"], count["active","FNF"], count["dart","LH"], count["dart","LF"], \
	      count["dart","FNH"], count["dart","FNF"] }' $(RUST_LCOV)); \
	  lh=$$1; lf=$$2; fh=$$3; ff=$$4; \
	  if [ "$$6" -gt 0 ] || [ "$$8" -gt 0 ]; then \
	    echo "[rust] $$crate Dart deferred: $$5/$$6 lines, $$7/$$8 functions"; \
	  fi; \
	  if [ "$$lf" -eq 0 ]; then echo "[rust] $$crate FAIL: no lines found in $(RUST_LCOV)"; fail=1; continue; fi; \
	  pct=$$(awk "BEGIN{printf \"%.1f\", $$lh/$$lf*100}"); \
	  pct_int=$$(awk "BEGIN{printf \"%d\", $$lh/$$lf*100}"); \
	  if [ "$$pct_int" -lt "$$threshold" ]; then \
	    echo "[rust] $$crate FAIL: $${pct}% < $${threshold}% ($$lh/$$lf lines)"; fail=1; \
	  else \
	    echo "[rust] $$crate OK: $${pct}% >= $${threshold}% ($$lh/$$lf lines)"; \
	  fi; \
	  functions=$$(jq -ej --arg c "$$crate" '.projects.rust[$$c].functions | if type == "number" and . >= 0 and . <= 100 and floor == . then . else error("Rust function threshold must be an integer in 0..100") end' "$(COVERAGE_THRESHOLDS_FILE)") || exit 1; \
	  if [ "$$ff" -eq 0 ]; then echo "[rust] $$crate FAIL: no functions found in $(RUST_LCOV)"; fail=1; continue; fi; \
	  fpct=$$(awk "BEGIN{printf \"%.1f\", $$fh/$$ff*100}"); \
	  fpct_int=$$(awk "BEGIN{printf \"%d\", $$fh/$$ff*100}"); \
	  if [ "$$fpct_int" -lt "$$functions" ]; then \
	    echo "[rust] $$crate FAIL: $${fpct}% < $${functions}% ($$fh/$$ff functions)"; fail=1; \
	  else \
	    echo "[rust] $$crate OK: $${fpct}% >= $${functions}% ($$fh/$$ff functions)"; \
	  fi; \
	done; \
	if [ "$$fail" -ne 0 ]; then echo "[rust] FAIL: one or more crates below threshold"; exit 1; fi; \
	echo "[rust] OK: all crates meet their thresholds"

# Hardened C runtime unit tests (assertion-driven; a failed assert aborts the
# binary). Covers the string cursor (BUILTIN-STRING-CURSOR), the error-message
# contract ([ERR-PAYLOAD]), complete HTTP reads/writes, the fiber/channel and
# websocket surface and the reclaiming memory
# backend and both persistent containers: memory_arc.c (header, registry,
# retain/release, every layout kind's drop walk, the shim allocators) and
# list_runtime.c / map_runtime.c / map_runtime_hamt.c (trie + HAMT persistence,
# O(1) views, node refcounting) [GC-ARC-PERCEUS], [MEM-BACKENDS]. Built as
# executables (no `-c`), so they link the runtime TUs directly. Runs on
# `make test`; Windows CI uses its own steps.
#
# Shared container suites use GC hooks; dedicated ARC suites cover ownership.
C_TEST_MEMORY_SRC = runtime/memory_gc.c
# file_runtime.c builds listDir's List<string> results, so every suite linking it
# links the string and list runtimes too; C_SUITE_BUILD dedupes overlaps.
FILE_RUNTIME_SRC = runtime/file_runtime.c runtime/random_runtime.c runtime/string_runtime.c runtime/string_runtime_list.c runtime/string_utf16.c runtime/list_runtime.c runtime/list_rebuild.c runtime/float_spelling.c
C_TEST_MEMORY_LIBS = -pthread
OSSL_CFLAGS = $(OSSL) `pkg-config --cflags openssl 2>/dev/null || echo ""`
OSSL_LIBS   = `pkg-config --libs openssl 2>/dev/null || echo "-lssl -lcrypto"`
# The profiler's sources, linked by every suite that links a thread-spawning
# runtime unit [PROF-COLLECT-REGISTRY] [PROF-ATTACH-ENDPOINT].
PROF_SRC    = runtime/profiler_runtime.c runtime/profiler_store.c runtime/profiler_dump.c \
              runtime/profiler_sampler.c runtime/profiler_stream.c runtime/profiler_endpoint.c
RT_THREADS  = runtime/fiber_runtime.c runtime/system_runtime.c $(FILE_RUNTIME_SRC) runtime/effects_runtime.c runtime/effects_coro.c \
              $(PROF_SRC)
# Frame-pointer profile for the profiler suite: its unwind tests need -g and
# real frame chains, and it predates the WARN core, so it keeps its own flags.
PROF_T = -O2 -g -fno-omit-frame-pointer -D_FORTIFY_SOURCE=2 -fstack-protector-strong -Werror -Wall -Wextra -ftrapv -std=c11 -D_GNU_SOURCE

# --- C runtime suite TABLE ---------------------------------------------------
# One row per test binary. C_SRC_<name> lists sources relative to src/toolchain/compiler/,
# C_FLAGS_<name> extra compile flags, C_LIBS_<name> trailing libraries, and
# C_PROFILE_<name> optionally replaces the default $(T) flag core.
C_TEST_SUITES ?= memory_gc_stack_root_tests memory_arc_tests container_ownership_tests memory_ownership_tests memory_gc_tests \
  host_import_gc_tests host_import_arc_tests \
  python_bridge_gc_tests python_bridge_arc_tests python_bridge_ownership_tests \
  list_take_arc_tests list_take_gc_tests \
  memory_pool_tests memory_golden_tests gpu_runtime_tests gpu_shader_tests gpu_float_tests gpu_opencl_tests gpu_selection_tests gpu_no_device_tests \
  list_tests map_tests string_runtime_tests float_spelling_portable_tests json_runtime_tests \
  effects_runtime_tests builtins_runtime_tests test_system_runtime \
  test_file_runtime tensor_list_tests \
  http_server_send_tests http_server_request_tests \
  fiber_runtime_tests http_runtime_tests http_shared_tests \
  websocket_runtime_tests net_runtime_tests file_server_tests media_render_runtime_tests \
  profiler_runtime_tests profiler_stream_tests coverage_runtime_tests
C_SRC_memory_gc_stack_root_tests = runtime/memory_gc_stack_root_tests.c runtime/memory_gc.c
C_LIBS_memory_gc_stack_root_tests = -pthread
C_SRC_memory_arc_tests = runtime/memory_arc_tests.c runtime/memory_arc_layout_tests.c runtime/memory_arc_shim_tests.c runtime/memory_arc_take_tests.c runtime/memory_arc_drop_tests.c runtime/memory_arc_reuse_tests.c $(OWNERSHIP_TEST_CONTAINERS)
# This suite includes memory_arc.c to inject allocator failures. Keep calls
# to its ABI out of line so gcov measures the entry points used by programs.
C_FLAGS_memory_arc_tests = -fno-inline
C_LIBS_memory_arc_tests = -pthread
# Lists, maps and text under ARC, held to a plain model after every step: what they
# hold, who owns each block and how many are alive [GC-ARC-PERCEUS].
C_SRC_container_ownership_tests = runtime/container_ownership_tests.c runtime/container_ownership_text_tests.c runtime/memory_arc.c \
  $(OWNERSHIP_TEST_CONTAINERS) runtime/list_rebuild.c runtime/string_runtime.c runtime/float_spelling.c
C_LIBS_container_ownership_tests = -pthread
GPU_BUFFER_TEST_SRC = runtime/gpu_runtime.c runtime/gpu_lifetime.c runtime/gpu_map_file.c runtime/gpu_elements.c runtime/gpu_host.c $(TENSOR_READER_SRC) $(FILE_RUNTIME_SRC)
OWNERSHIP_TEST_CONTAINERS = runtime/list_runtime.c runtime/map_runtime.c runtime/map_runtime_hamt.c
C_SRC_memory_ownership_tests = runtime/memory_ownership_tests.c runtime/memory_ownership.c $(OWNERSHIP_TEST_CONTAINERS) $(GPU_BUFFER_TEST_SRC)
C_LIBS_memory_ownership_tests = -pthread
C_SRC_memory_gc_tests = runtime/memory_gc_tests.c runtime/memory_gc_alloc_tests.c runtime/memory_gc_page_tests.c runtime/memory_gc_thread_tests.c runtime/memory_gc.c
C_SRC_host_import_gc_tests = runtime/host_import_tests.c runtime/native_bridge.c runtime/native_bridge_lifecycle.c runtime/native_scene.c runtime/string_runtime.c runtime/float_spelling.c runtime/memory_gc.c
C_SRC_host_import_arc_tests = $(filter-out runtime/memory_gc.c,$(C_SRC_host_import_gc_tests)) runtime/memory_arc.c
C_FLAGS_host_import_gc_tests = -DOSP_NATIVE_TEST
C_FLAGS_host_import_arc_tests = -DHOST_IMPORT_ARC -DOSP_NATIVE_TEST
C_SRC_python_bridge_gc_tests = runtime/python_bridge_tests.c runtime/memory_gc.c
C_LIBS_python_bridge_gc_tests = -pthread
C_SRC_python_bridge_arc_tests = runtime/python_bridge_tests.c runtime/memory_arc.c
C_FLAGS_python_bridge_arc_tests = -DPYTHON_BRIDGE_COUNTED
C_LIBS_python_bridge_arc_tests = -pthread
C_SRC_python_bridge_ownership_tests = runtime/python_bridge_tests.c runtime/memory_ownership.c $(GPU_BUFFER_TEST_SRC)
C_FLAGS_python_bridge_ownership_tests = -DPYTHON_BRIDGE_COUNTED
C_LIBS_python_bridge_ownership_tests = -pthread
C_LIBS_memory_gc_tests = -pthread
# [GC-ARC-PERCEUS] The consuming list inserts (osprey_list_*_take) under each
# counting backend. ARC builds list_runtime.c behind osp_arc_shim.h (the
# C_SUITE_SHIM line below), as the arc archive builds it, so every header and
# chunk carries the header its assertions read; the GC suite takes the gc shim
# through C_SUITE_GC like every shared container suite.
C_SRC_list_take_arc_tests = runtime/list_take_arc_tests.c runtime/list_runtime.c runtime/list_rebuild.c runtime/memory_arc.c
C_LIBS_list_take_arc_tests = -pthread
C_SRC_list_take_gc_tests = runtime/list_take_gc_tests.c runtime/list_runtime.c runtime/list_rebuild.c $(C_TEST_MEMORY_SRC)
C_LIBS_list_take_gc_tests = -pthread
C_SRC_memory_pool_tests = runtime/memory_pool_tests.c
# Every tensor-reader suite shares the numeric binary16 conversion.
TENSOR_READER_SRC = runtime/tensor_file.c runtime/float_spelling.c
C_SRC_memory_golden_tests = runtime/memory_golden_tests.c runtime/memory_golden_tables_tests.c runtime/memory_arc.c $(GPU_BUFFER_TEST_SRC)
C_LIBS_memory_golden_tests = -pthread
C_FLAGS_memory_golden_tests = $(GPU_DEVICE_FLAGS)
C_LIBS_memory_golden_tests += $(GPU_DEVICE_LINK) $(GPU_DEVICE_LIBS)
C_SRC_gpu_runtime_tests = runtime/gpu_runtime_tests.c $(GPU_BUFFER_TEST_SRC) $(C_TEST_MEMORY_SRC)
C_FLAGS_gpu_runtime_tests = $(GPU_DEVICE_FLAGS)
C_LIBS_gpu_runtime_tests = $(GPU_DEVICE_LINK) $(GPU_DEVICE_LIBS)
C_SRC_gpu_device_tests = runtime/gpu_device_tests.c $(GPU_BUFFER_TEST_SRC) $(C_TEST_MEMORY_SRC)
C_FLAGS_gpu_device_tests = $(GPU_DEVICE_FLAGS)
C_LIBS_gpu_device_tests = $(GPU_DEVICE_LINK) $(GPU_DEVICE_LIBS)
C_SRC_gpu_shader_tests = runtime/gpu_shader_tests.c
C_FLAGS_gpu_shader_tests = -ffp-contract=off
C_SRC_gpu_float_tests = runtime/gpu_float_tests.c runtime/float_spelling.c
C_FLAGS_gpu_float_tests = -ffp-contract=off
C_SRC_gpu_opencl_tests = runtime/gpu_opencl_tests.c runtime/gpu_opencl.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_FLAGS_gpu_opencl_tests = -DOSPREY_GPU_TESTING=1
C_LIBS_gpu_opencl_tests = -pthread $(if $(filter Linux,$(UNAME_S)),-ldl)
C_SRC_gpu_selection_tests = runtime/gpu_selection_tests.c runtime/gpu_runtime_tests.c $(GPU_BUFFER_TEST_SRC) $(C_TEST_MEMORY_SRC)
C_FLAGS_gpu_selection_tests = -DOSPREY_GPU_BUFFER_SUITE=1 -DOSPREY_GPU_METAL=1 -DOSPREY_GPU_OPENCL=1
C_SRC_gpu_no_device_tests = $(C_SRC_gpu_selection_tests)
C_FLAGS_gpu_no_device_tests = -DOSPREY_GPU_BUFFER_SUITE=1
ifeq ($(UNAME_S),Darwin)
C_TEST_SUITES += gpu_metal_tests
C_SRC_gpu_metal_tests = runtime/gpu_metal_tests.m runtime/gpu_metal.m $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_FLAGS_gpu_metal_tests = -fobjc-arc -DOSPREY_GPU_METAL=1
C_LIBS_gpu_metal_tests = -framework Foundation -framework Metal -pthread
endif
C_SRC_list_tests = runtime/list_tests.c runtime/list_persistence_tests.c runtime/list_slice_tests.c runtime/list_sort_tests.c runtime/list_rules_tests.c runtime/list_runtime.c runtime/list_rebuild.c $(C_TEST_MEMORY_SRC)
C_SRC_map_tests = runtime/map_tests.c runtime/map_lookup_tests.c runtime/map_bulk_tests.c runtime/map_order_tests.c runtime/map_runtime.c runtime/map_runtime_hamt.c $(C_TEST_MEMORY_SRC)
C_SRC_string_runtime_tests = runtime/string_runtime_tests.c runtime/string_parse_tests.c runtime/string_edge_tests.c runtime/string_cursor_tests.c runtime/string_float_tests.c runtime/string_transform_tests.c runtime/string_runtime.c runtime/float_spelling.c runtime/string_runtime_list.c runtime/string_utf16.c runtime/list_runtime.c runtime/list_rebuild.c $(C_TEST_MEMORY_SRC)
# The same suite on the portable float-spelling path wasm32 uses.
C_SRC_float_spelling_portable_tests = $(C_SRC_string_runtime_tests)
C_FLAGS_float_spelling_portable_tests = -DOSP_FLOAT_SPELLING_PORTABLE
C_SRC_json_runtime_tests = runtime/json_runtime_tests.c runtime/json_owned_text_tests.c runtime/json_grammar_tests.c runtime/json_runtime.c runtime/json_text.c runtime/json_codec.c runtime/json_codec_tests.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC) runtime/string_runtime.c runtime/float_spelling.c runtime/string_runtime_list.c runtime/string_utf16.c runtime/list_runtime.c runtime/list_rebuild.c
C_LIBS_json_runtime_tests = -pthread
C_SRC_effects_runtime_tests = runtime/effects_runtime_tests.c $(RT_THREADS) runtime/memory_arc.c runtime/gpu_runtime.c runtime/gpu_lifetime.c runtime/gpu_map_file.c runtime/gpu_elements.c
C_LIBS_effects_runtime_tests = -pthread
C_SRC_builtins_runtime_tests = runtime/builtins_runtime_tests.c runtime/builtins_tap_tests.c runtime/stdin_line_tests.c runtime/random_entropy_tests.c runtime/term_tty_tests.c runtime/ffi_runtime.c runtime/term_runtime.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC) runtime/test_runtime.c
C_SRC_test_system_runtime = runtime/test_system_runtime.c runtime/test_system_failures.c runtime/process_kill_tests.c runtime/process_spawn_argv_tests.c $(RT_THREADS) $(C_TEST_MEMORY_SRC)
C_LIBS_test_system_runtime = -pthread
C_SRC_test_file_runtime = runtime/test_file_runtime.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_LIBS_test_file_runtime = -pthread
C_SRC_tensor_list_tests = runtime/tensor_list_tests.c runtime/tensor_list.c $(TENSOR_READER_SRC) runtime/list_runtime.c runtime/list_rebuild.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_FLAGS_http_server_send_tests = $(OSSL_CFLAGS) -DOSP_HTTP_SERVER_TEST_SEAMS=1
C_SRC_http_server_send_tests = runtime/http_server_send_tests.c runtime/http_fields.c $(C_TEST_MEMORY_SRC) runtime/string_runtime.c runtime/float_spelling.c
C_LIBS_http_server_send_tests = -pthread
C_FLAGS_http_server_request_tests = $(OSSL_CFLAGS)
C_SRC_http_server_request_tests = runtime/http_server_request_tests.c runtime/http_fields.c $(C_TEST_MEMORY_SRC) runtime/string_runtime.c runtime/float_spelling.c
C_LIBS_http_server_request_tests = -pthread
C_SRC_fiber_runtime_tests = runtime/fiber_runtime_tests.c runtime/fiber_channel_tests.c runtime/fiber_handle_tests.c $(C_TEST_MEMORY_SRC) $(RT_THREADS)
C_FLAGS_fiber_runtime_tests = -DOSPREY_FIBER_TEST_CLOCK=1
C_LIBS_fiber_runtime_tests = -pthread
C_FLAGS_http_runtime_tests = $(OSSL_CFLAGS) -DOSP_HTTP_SERVER_TEST_SEAMS=1
C_SRC_http_runtime_tests = runtime/http_runtime_tests.c runtime/tests/http_origin.c runtime/http_origin_tests.c runtime/http_read_tests.c runtime/http_chunked_tests.c runtime/http_framing_tests.c runtime/http_tls_tests.c runtime/http_server_live_tests.c runtime/http_server_closure_tests.c runtime/http_server_connection_tests.c runtime/http_client_runtime.c runtime/http_client_transport.c runtime/http_client_response.c runtime/http_client_framing.c runtime/http_client_chunks.c runtime/http_server_runtime.c runtime/http_server_pool.c runtime/http_server_request.c runtime/http_server_response.c runtime/http_shared.c runtime/http_fields.c runtime/string_runtime.c runtime/float_spelling.c runtime/list_runtime.c runtime/list_rebuild.c $(C_TEST_MEMORY_SRC) runtime/random_runtime.c $(RT_THREADS)
C_LIBS_http_runtime_tests = -pthread $(OSSL_LIBS)
# http_shared.c's coverage number is OWNED by this suite: it is the only one
# that drives every helper in the unit rather than the subset one transport
# reaches. Keep it that way -- the gate takes the MAX across suites, never a
# union, so splitting these tests across transports would lower the number
# while testing exactly as much.
C_FLAGS_http_shared_tests = $(OSSL_CFLAGS)
C_SRC_http_shared_tests = runtime/http_shared_tests.c runtime/http_shared.c runtime/http_fields.c runtime/random_runtime.c $(C_TEST_MEMORY_SRC)
C_LIBS_http_shared_tests = -pthread $(OSSL_LIBS)
# Owns websocket_client_runtime.c and websocket_server_runtime.c. Binds real
# loopback ports (18086/18087) and runs a real accept loop, so it is single
# threaded across suites by construction -- the Makefile runs suites serially.
C_FLAGS_websocket_runtime_tests = $(OSSL_CFLAGS)
C_SRC_websocket_runtime_tests = runtime/websocket_runtime_tests.c runtime/websocket_lifecycle_tests.c runtime/websocket_frames_tests.c runtime/websocket_frames.c runtime/websocket_client_runtime.c runtime/websocket_server_runtime.c runtime/http_shared.c runtime/http_fields.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_LIBS_websocket_runtime_tests = -pthread $(OSSL_LIBS)
# Owns tls_client_runtime.c: a loopback OpenSSL echo server (18092/18093).
C_FLAGS_net_runtime_tests = $(OSSL_CFLAGS)
C_SRC_net_runtime_tests = runtime/net_runtime_tests.c runtime/tls_client_runtime.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_LIBS_net_runtime_tests = -pthread $(OSSL_LIBS)
# Owns file_server_runtime.c: a plain TCP client against the one-file and folder
# server on port 0. Windows CI runs it too (_test_file_server), where the server's
# Winsock start-up lives in http_shared.c.
FILE_SERVER_WINSOCK = $(if $(MSYSTEM),runtime/http_shared.c runtime/http_fields.c)
C_FLAGS_file_server_tests = -DOSP_FILE_SERVER_TEST_WAIT=1 $(if $(MSYSTEM),$(OSSL_CFLAGS))
C_SRC_file_server_tests = runtime/file_server_tests.c runtime/file_server_link_tests.c runtime/file_server_test_files.c runtime/file_server_runtime.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC) $(FILE_SERVER_WINSOCK)
C_LIBS_file_server_tests = -pthread $(if $(MSYSTEM),$(OSSL_LIBS) -lbcrypt -lws2_32)
# Windows-only runtime suite (#519 shell-free path/host/runArgv builtins and
# #492 Windows system ROOT certificate store), executed in ci-windows.yml.
C_FLAGS_windows_runtime_tests = $(OSSL_CFLAGS) -DOSP_WIN_SPAWN_SEAMS=1
C_SRC_windows_runtime_tests = runtime/windows_runtime_tests.c runtime/http_client_transport.c runtime/http_shared.c runtime/http_fields.c $(RT_THREADS) $(C_TEST_MEMORY_SRC)
C_LIBS_windows_runtime_tests = -pthread $(OSSL_LIBS) $(if $(MSYSTEM),-lcrypt32 -lbcrypt -lws2_32)
# Owns media_render_runtime.c: real posix_spawnp calls against fake tools.
C_SRC_media_render_runtime_tests = runtime/media_render_runtime_tests.c runtime/media_render_runtime.c $(FILE_RUNTIME_SRC) $(C_TEST_MEMORY_SRC)
C_LIBS_media_render_runtime_tests = -pthread
C_PROFILE_profiler_runtime_tests = $(PROF_T)
C_SRC_profiler_runtime_tests = runtime/profiler_runtime_tests.c runtime/profiler_walk_tests.c runtime/profiler_spec_tests.c $(PROF_SRC)
C_LIBS_profiler_runtime_tests = -pthread
# Drives the live-attach endpoint over its real socket [PROF-ATTACH-ENDPOINT],
# inside a private TMPDIR, so it never touches the user's diagnostics directory.
C_SRC_profiler_stream_tests = runtime/profiler_stream_tests.c runtime/profiler_stream_test_support.c runtime/profiler_stream_lifecycle_tests.c $(PROF_SRC)
C_LIBS_profiler_stream_tests = -pthread
C_SRC_coverage_runtime_tests = runtime/coverage_runtime_tests.c runtime/coverage_runtime.c

# Shared GC suites manage container allocations too; never shim the collector itself.
C_SUITE_GC = $(if $(filter-out memory_gc_tests memory_gc_stack_root_tests,$(1)),$(filter $(C_TEST_MEMORY_SRC),$(C_SRC_$(1))))
C_SUITE_FLAGS = $(or $(C_PROFILE_$(1)),$(T)) $(C_FLAGS_$(1)) $(4)
C_SUITE_OBJECT = $(3)-$(basename $(notdir $(2))).o
C_GC_SHIM_SOURCES = $(patsubst bin/gc/%.o,runtime/%.c,$(filter bin/gc/%,$(FIB_OBJ_GC))) runtime/list_tests.c runtime/list_persistence_tests.c runtime/list_slice_tests.c runtime/list_sort_tests.c runtime/list_rules_tests.c runtime/map_tests.c runtime/map_lookup_tests.c runtime/map_bulk_tests.c
# This suite asks string_runtime.c for counted text too, as the arc archive builds it.
C_SUITE_SHIM = $(if $(and $(filter container_ownership_tests,$(1)),$(filter runtime/string_runtime.c runtime/float_spelling.c,$(2))),-include $(3)runtime/osp_arc_shim.h) \
  $(if $(and $(call C_SUITE_GC,$(1)),$(filter $(2),$(C_GC_SHIM_SOURCES))),-include $(3)runtime/osp_gc_shim.h) \
  $(if $(and $(filter memory_ownership_tests memory_arc_tests list_take_arc_tests container_ownership_tests,$(1)),$(filter $(OWNERSHIP_TEST_CONTAINERS) runtime/list_rebuild.c,$(2))),-include $(3)runtime/osp_arc_shim.h)
C_SUITE_BUILD = $(foreach src,$(sort $(C_SRC_$(1))),$(CC) $(call C_SUITE_FLAGS,$(1),,,$(4)) $(call C_SUITE_SHIM,$(1),$(src),$(2)) -c $(2)$(src) -o $(call C_SUITE_OBJECT,$(1),$(src),$(3)) && ) $(CC) $(foreach src,$(sort $(C_SRC_$(1))),$(call C_SUITE_OBJECT,$(1),$(src),$(3))) $(C_LIBS_$(1)) $(C_TEST_MEMORY_LIBS) -lm $(4) $(5) -o $(3)
C_SUITE_CMD = echo "--- $(1)" && $(call C_SUITE_BUILD,$(1),,bin/$(1)) && ./bin/$(1)

# [FFI-FILE-SERVER-FOLDER] The file server's suite alone, built and run in place: how
# Windows CI proves hostile names and links answer 404 there.
.PHONY: _test_file_server _test_windows_runtime
_test_file_server:
	@echo "==> [c-runtime] file server suite..."
	@cd src/toolchain/compiler && $(call C_SUITE_CMD,file_server_tests)

_test_windows_runtime:
	@echo "==> [c-runtime] Windows builtins, runArgv and TLS ROOT store..."
	@cd src/toolchain/compiler && $(call C_SUITE_CMD,windows_runtime_tests)

# [MEM-REFUSED-STOP] Compiled programs whose heap refuses a block end with
# status 71 and never write through NULL: 395 runs over five programs.
.PHONY: _test_oom_sweep
_test_oom_sweep: _runtime
	@echo "==> [c-runtime] out-of-memory sweep..."
	@bash scripts/tests/oom-sweep.test.sh "$(abspath $(BIN))"

_test_gc_stack_root:
	@echo "==> [c-runtime] GC caller-stack root regression..."
	@cd src/toolchain/compiler && if [ "$$OS" = "Windows_NT" ]; then \
		mkdir -p bin && $(CC) $(T) -shared -DOSP_GC_DLL_FIXTURE runtime/memory_gc_stack_root_tests.c runtime/memory_gc.c $(C_TEST_MEMORY_LIBS) -lm -o bin/memory_gc_dll_roots.dll; \
	fi && $(call C_SUITE_CMD,memory_gc_stack_root_tests)

C_COV_DIR ?= src/toolchain/compiler/bin/cov
C_BUILD_TARGETS = $(addprefix _build_c_suite_,$(C_TEST_SUITES))
C_TEST_TARGETS = $(addprefix _test_c_suite_,$(C_TEST_SUITES))
C_ASAN_SUITES ?= container_ownership_tests fiber_runtime_tests test_system_runtime http_runtime_tests net_runtime_tests websocket_runtime_tests file_server_tests memory_ownership_tests list_take_arc_tests python_bridge_arc_tests python_bridge_ownership_tests
C_ASAN_BUILD_TARGETS = $(addprefix _build_c_asan_,$(C_ASAN_SUITES))
C_ASAN_TEST_TARGETS = $(addprefix _test_c_asan_,$(C_ASAN_SUITES))
.PHONY: _build_c_runtime_tests $(C_BUILD_TARGETS) $(C_TEST_TARGETS) $(C_ASAN_BUILD_TARGETS) $(C_ASAN_TEST_TARGETS)
_build_c_runtime_tests: $(C_BUILD_TARGETS) $(C_ASAN_BUILD_TARGETS)
# [MATH-CODE-C] Suites that link memory_arc.c need its generated header.
$(C_BUILD_TARGETS) $(C_TEST_TARGETS) $(C_ASAN_BUILD_TARGETS) $(C_ASAN_TEST_TARGETS): $(ARC_COUNT_H)

$(C_BUILD_TARGETS): _build_c_suite_%: $(GPU_DEVICE_NATIVE)
	@mkdir -p "$(C_COV_DIR)/$*"
	@cd "$(C_COV_DIR)/$*" && $(call C_SUITE_BUILD,$*,../../../,$*,--coverage -DOSP_COVERAGE_DUMP) && rm -f -- *.o

# The thread-limit probes hold 12,000 fibers at once. Run them after the
# other suites so the probe cannot compete with their network and sanitizer work.
C_FIBER_TEST_TARGETS = $(filter _test_c_suite_fiber_runtime_tests _test_c_asan_fiber_runtime_tests,$(C_TEST_TARGETS) $(C_ASAN_TEST_TARGETS))
_test_c_runtime: $(filter-out $(C_FIBER_TEST_TARGETS),$(C_TEST_TARGETS) $(C_ASAN_TEST_TARGETS))
	$(if $(C_FIBER_TEST_TARGETS),$(MAKE) -j1 $(C_FIBER_TEST_TARGETS))

# The suites that drive sockets, threads and fibers also run under
# AddressSanitizer, beside their coverage build (the memory safety plan). Linux reports leaks
# too; macOS has no leak detector. _FORTIFY_SOURCE is dropped because ASan
# defines it. Its strstr interceptor is off because it rescans the whole
# haystack per call, which makes the linear-scan tests quadratic. Its fake stack
# is off because it moves locals to the heap, where the conservative collector
# these suites link cannot find them as roots.
C_ASAN_OPTIONS = intercept_strstr=0:detect_stack_use_after_return=0
# test_spawn_seam.h replaces pthread_create and finds the next one with dlsym(RTLD_NEXT), which
# reaches AddressSanitizer's only when that is a shared library. GCC and Apple's clang link it
# so; clang on Linux has to be asked, and told where the library is.
C_ASAN_SHARED = $(shell bash scripts/make/asan-shared.sh $(CC))
$(C_ASAN_BUILD_TARGETS): T := $(filter-out -D_FORTIFY_SOURCE=2,$(T))
_build_c_asan_memory_ownership_tests: T += -DOSP_TEST_POISONED_FREES
_build_c_asan_list_take_arc_tests: T += -DOSP_TEST_POISONED_FREES
$(C_ASAN_BUILD_TARGETS): _build_c_asan_%: $(GPU_DEVICE_NATIVE)
	@mkdir -p "$(C_COV_DIR)/$*/asan"
	@cd "$(C_COV_DIR)/$*/asan" && $(call C_SUITE_BUILD,$*,../../../../,$*,-fsanitize=address -fno-omit-frame-pointer -g,$(C_ASAN_SHARED)) && rm -f -- *.o

$(C_ASAN_TEST_TARGETS): _test_c_asan_%:
	@echo "--- $* (AddressSanitizer)"
	@cd "$(C_COV_DIR)/$*/asan" && ASAN_OPTIONS=$(C_ASAN_OPTIONS) ./$*

$(C_TEST_TARGETS): _test_c_suite_%:
	@echo "--- $*"
	@cd "$(C_COV_DIR)/$*" && rm -f -- *.gcda summary.txt && ./$* && $(GCOV_TOOL) *.gcda > summary.txt

# The text that the runtime hands to the device's compiler, compiled as OpenCL here and as Metal on a Mac.
.PHONY: _test_gpu_shader_opencl _test_gpu_shader_metal
_test_gpu_shader_opencl _test_gpu_shader_metal: _test_gpu_shader_%: $(GPU_SHADER_SRC)
	@bash scripts/make/gpu-shader-check.sh $* $(GPU_SHADER_SRC)
ifeq ($(UNAME_S),Linux)
_test_c_runtime: _test_gpu_shader_opencl
endif

_test_gpu_device: $(GPU_DEVICE_NATIVE)
	@cd src/toolchain/compiler && $(call C_SUITE_CMD,gpu_device_tests)

# [SYMEX-REGRESSION] the mock C library behind `osprey hunt`, compiled for the
# host against its own headers and linked with the runtime units it must
# intercept (`osp_input`, `readFile`); the driver is compiled against the host
# headers. Runs without KLEE installed: the mock carries its own klee/klee.h.
# Deterministic Hunt runs [SYMEX-CLI]: each src/osprey/tests/hunt/<name>.osp must
# report exactly the findings in <name>.expected (see src/osprey/tests/hunt/README.md).
# Skipped loudly without KLEE, like the bitcode it needs. Like the two KLEE
# targets below, it is run by hand: neither `make test` nor CI runs the KLEE
# engine gates while issues #306 and #307 are open [SYMEX-CRASH-GATE].
# KNOWN_BUGS in tests/hunt_engine.rs: programs with a known complete-exploration
# defect, skipped by the expectation suite. clean.osp cannot finish inside the pinned
# 64-byte/30-second settings on either backend (~49s of solver work on idle
# Apple silicon; strictly worse under GC) — GitHub issue #306, the symbolic
# bug hunting items of the memory safety plan. Verify a fix
# with `make _test_hunt_clean`; it stays red until the fix lands.
# The KLEE engine gates are ignored Rust tests in osprey-cli
# (tests/hunt_engine.rs, tests/hunt_gc_roots.rs), run here by hand only.
HUNT_CARGO_TEST = OSPREY_KLEE="$(KLEE_PREFIX)/bin/klee" OSPREY_KLEE_LLVM="$(KLEE_LLVM_BIN)" \
  cargo test --manifest-path src/toolchain/Cargo.toml -p osprey-cli --profile ci

# Known-bug verification target, run by hand: red until the fix lands.
.PHONY: _test_hunt_clean
_test_hunt_clean:
	@if [ -z "$(KLEE_PREFIX)" ] || [ ! -f src/toolchain/compiler/bin/libosprey_runtime_klee_gc.bc ]; then \
	  echo "FAIL: KLEE or its runtime is missing, so src/osprey/tests/hunt did not run"; exit 1; fi; \
	$(HUNT_CARGO_TEST) --test hunt_engine -- --ignored --exact clean_finishes_a_complete_exploration_on_both_backends

_test_hunt:
	@if [ -z "$(KLEE_PREFIX)" ] || [ ! -f src/toolchain/compiler/bin/libosprey_runtime_klee_gc.bc ]; then \
	  echo "FAIL: KLEE or its runtime is missing, so src/osprey/tests/hunt did not run"; exit 1; fi; \
	echo "==> [hunt] src/osprey/tests/hunt expectations..."; \
	$(HUNT_CARGO_TEST) --test hunt_engine -- --ignored --exact every_deterministic_hunt_program_matches_its_expectation_on_both_backends && \
	echo "==> [hunt] every corpus module parses with KLEE's pinned LLVM 19 [SYMEX-CODEGEN]..." && \
	$(HUNT_CARGO_TEST) --bin osprey -- --ignored --exact hunt::spec_engine_tests::klee_corpus_parses_with_pinned_llvm

# No skip path: run by hand (`make -C src/osprey/tests/hunt hunt-crashes`), it must detect and natively
# reproduce every planted failure.
.PHONY: _test_hunt_crashes
_test_hunt_crashes:
	@test -x "$(KLEE_PREFIX)/bin/klee" || { echo "FAIL: KLEE is required for planted crash tests"; exit 1; }
	@test -f src/toolchain/compiler/bin/libosprey_runtime_klee_gc.bc
	@test -f src/toolchain/compiler/bin/libosprey_runtime_klee_arc.bc
	$(HUNT_CARGO_TEST) --test hunt_gc_roots -- --ignored
	$(HUNT_CARGO_TEST) --test hunt_engine -- --ignored --exact every_planted_crash_is_found_reproduced_and_benign_on_both_backends

_test_hunt_mock:
	@echo "==> [hunt] mock C library unit tests..."
	@cd src/toolchain/compiler && set -e && $(MKDIR) bin/hunt_mock && rm -f bin/hunt_mock/*.o && \
	  for u in $(HUNT_MOCK_SRC) random_runtime file_runtime; do \
	    $(CC) $(HUNT_MOCK_HOST_CFLAGS) -c runtime/$$u.c -o bin/hunt_mock/$$(basename $$u).o; \
	  done && \
	  for t in runtime/klee/hunt_mock*_tests.c; do \
	    $(CC) -std=c11 -O1 -g $(WARN_MAX) -fno-builtin -I runtime/klee -c $$t -o bin/hunt_mock/driver_$$(basename $$t .c).o; \
	  done && \
	  $(CC) bin/hunt_mock/*.o -o bin/hunt_mock_tests && ./bin/hunt_mock_tests
	@echo "==> [hunt] the corpus sweep app (scripts/hunt, an Osprey app)..."
	@./target/release/osprey test scripts/hunt/tests

# Per-library C line-coverage gate. Rebuilds every table suite with gcov
# instrumentation into src/toolchain/compiler/bin/cov/<suite>/, reruns it there (a failing
# suite still contributes whatever it covered before aborting), reduces each
# suite's gcov summaries, and gates every `language: "c"` entry in
# coverage-thresholds.json at its threshold. A library's number is the MAX
# line coverage across the suites linking it — per-TU summaries cannot be
# unioned, so max is the honest lower bound.
#
# The gate reads the JSON and looks each key up in the summaries, so a runtime
# .c that no key names is compiled, instrumented, summarised — and discarded.
# effects_coro.c reached 375 lines of the whole continuation core in exactly
# that state, split out of an already-gated effects_runtime.c and inheriting
# none of its 90% floor. The completeness check below closes it: every unit that
# SHIPS must be gated or exempt, and an unlisted one fails the gate.
#
# "Ships" is decided by ARCHIVE MEMBERSHIP, not by a name pattern over
# runtime/*.c. The first cut of this check skipped `test_*` to get past the test
# harness sources — and so skipped runtime/test_runtime.c, which is a real
# member of every native archive, leaving the gate green with it ungated and its
# exemption entry doing nothing. Membership is the fact the check actually
# wants; a filename never was. Units built only for wasm (web_runtime.c,
# wasm_builtins_runtime.c) are absent from these lists and so are not required —
# they do not build natively, so gcov has nothing to measure.
C_SHIPPED_UNITS = $(sort $(basename $(notdir $(FIB_OBJ_GC) $(HTTP_OBJ_GC) $(FIB_OBJ_ARC) $(HTTP_OBJ_ARC))))
# No GC/ARC native unit is exempt. term_runtime.c and test_runtime.c used to
# be: every one of their cases runs in a FORKED CHILD, whose gcov counters were
# never flushed back, so gcov reported 0% against thousands of passing
# assertions. The harness now calls __gcov_dump before the child _exits
# (src/toolchain/compiler/runtime/test_gcov.h), which is what that exemption was waiting for.
# runtime_version.c is one constant: it has no line for gcov to count.
C_COV_EXEMPT ?= runtime_version
GCOV_TOOL ?= $(shell if $(CC) --version 2>/dev/null | grep -qi clang; then \
    if command -v xcrun >/dev/null 2>&1; then echo "xcrun llvm-cov gcov"; \
    else echo "$$($(CC) -print-prog-name=llvm-cov) gcov"; fi; \
  else echo gcov; fi)

_coverage_check_c_runtime:
	@echo "==> [c-runtime] per-library line coverage (gcov)..."
	@command -v jq >/dev/null || { echo "[c] FAIL: jq is required to read $(COVERAGE_THRESHOLDS_FILE); a gate that cannot run must not report success"; exit 1; }
	@libs=$$(jq -r --arg platform "$(if $(filter Darwin,$(UNAME_S)),darwin,$(if $(filter Linux,$(UNAME_S)),linux,windows))" '.projects.c_runtime | to_entries[] | select((.value.platform // $$platform)==$$platform) | .key' "$(COVERAGE_THRESHOLDS_FILE)"); \
	if [ -z "$$libs" ]; then echo "[c] FAIL: no C entries in $(COVERAGE_THRESHOLDS_FILE) -- the gate would pass vacuously"; exit 1; fi; \
	fail=0; \
	for n in $(C_SHIPPED_UNITS); do \
	  printf '%s\n' $(C_COV_EXEMPT) $$libs | grep -qx "$$n" || { \
	    echo "[c] FAIL: runtime/$$n.c ships in a native archive but is neither gated in $(COVERAGE_THRESHOLDS_FILE) nor in C_COV_EXEMPT -- an ungated library cannot regress visibly"; fail=1; }; \
	done; \
	for lib in $$libs; do \
	  thr=$$(jq -er --arg l "$$lib" '.projects.c_runtime[$$l] | (if has("threshold") then .threshold else 90 end) | if type == "number" and . >= 90 and . <= 100 and floor == . then . else error("coverage threshold must be an integer in 90..100") end' "$(COVERAGE_THRESHOLDS_FILE)") || exit 1; \
	  best=$$(for f in "$(C_COV_DIR)"/*/summary.txt; do \
	    [ -f "$$f" ] || continue; \
      sed -n "\#File '.*/runtime/$$lib\.[cmh]'#{n;s/Lines executed:\([0-9.]*\)% of .*/\1/p;}" "$$f"; \
	  done | sort -rn | head -1); \
	  if [ -z "$$best" ]; then echo "[c] $$lib FAIL: no coverage data (no suite links it, or its suite died before dumping)"; fail=1; continue; fi; \
	  best_int=$${best%.*}; \
	  if [ "$${best_int:-0}" -lt "$$thr" ]; then \
	    echo "[c] $$lib FAIL: $${best}% < $${thr}%"; fail=1; \
	  else \
	    echo "[c] $$lib OK: $${best}% >= $${thr}%"; \
	  fi; \
	done; \
	if [ "$$fail" -ne 0 ]; then echo "[c] FAIL: one or more C libraries below threshold"; exit 1; fi; \
	echo "[c] OK: all C libraries meet their thresholds"

# [PROF-TEST] end-to-end profiler gate: --profile runs, exports, and reports.
_test_profiler:
	@echo "==> [profiler] osprey --profile end-to-end..."
	@bash scripts/tests/test_profiler.sh

# --- vscode-extension -------------------------------------------------------
# The extension's LSP server spawns the `osprey` binary at runtime, so the
# integration tests need a real compiler on PATH: the Rust binary is staged as
# `osprey`. vscode-test runs with V8 coverage; c8 merges the profiles into
# coverage/coverage-summary.json.
#
# `_vsix_bundle` is a prerequisite because staging PATH is NOT enough:
# `resolveServerCommand` prefers the extension's BUNDLED compiler
# (bin/<os>-<arch>/osprey) over PATH, so a bundle left behind by an earlier
# build silently shadows the one under test. That is a local-only trap — CI
# checks out a tree with no bin/ and falls through to PATH — which makes it
# exactly the kind of failure a developer cannot reproduce from a green CI run.
# Restaging keeps `make test` honest about which compiler it just tested.
# CI consumes the exact stage-1 bundle; public `make test` builds it first.
_test_vscode_extension: _vsix_abi _vsix_verify _checkout_examples $(EXT_NODE_DEPS)
	bash scripts/ci/downstream.sh --checkout-only osprey-native
	@echo "==> [vscode-extension] staging osprey as 'osprey' for LSP integration..."
	$(MKDIR) target/path-bin
	cp $(BIN) target/path-bin/osprey$(EXE)
	@echo "==> [vscode-extension] running tests with V8 coverage..."
	$(RM) $(EXT_DIR)/coverage
	cd $(EXT_DIR) && set -o pipefail && \
	  PATH="$(CURDIR)/target/path-bin:$$PATH" \
	  npm run pretest 2>&1 | tee test.log && \
	  PATH="$(CURDIR)/target/path-bin:$$PATH" \
	  ./node_modules/.bin/vscode-test --coverage --coverage-output coverage \
	    --coverage-reporter text-summary --coverage-reporter json-summary --coverage-reporter html 2>&1 | tee -a test.log
# The VS Code CLI otherwise waits for an interactive install prompt on WSL.
	@echo "==> [vscode-extension] testing the installed VSIX and its bundled compiler..."
	$(MAKE) _vsix_package
	cd $(EXT_DIR) && set -o pipefail && DONT_PROMPT_WSL_INSTALL=1 npm run test:vsix 2>&1 | tee -a test.log

# Gates EVERY metric the summary reports, not lines alone. Lines-only was the
# dishonest half of this gate: branches and functions were measured, printed by
# the text-summary reporter, and then thrown away, so a module could add an
# untested `else` arm or an unreachable handler without moving the number the
# gate reads. All four are held to the one threshold the project declares.
_coverage_check_vscode_extension:
	@if [ ! -f "$(COVERAGE_THRESHOLDS_FILE)" ]; then echo "FAIL: $(COVERAGE_THRESHOLDS_FILE) not found"; exit 1; fi; \
	THRESHOLD=$$(jq -r '.projects.editor["vscode-extension"].threshold' "$(COVERAGE_THRESHOLDS_FILE)"); \
	SUMMARY="$(EXT_DIR)/coverage/coverage-summary.json"; \
	if [ ! -f "$$SUMMARY" ]; then \
	  echo "[vscode-extension] FAIL: coverage-summary.json not produced"; exit 1; \
	fi; \
	SHORTFALL=""; \
	for METRIC in lines statements branches functions; do \
	  PCT=$$(jq -r --arg m "$$METRIC" '.total[$$m].pct' "$$SUMMARY"); \
	  if [ "$$PCT" = "null" ]; then \
	    echo "[vscode-extension] FAIL: the summary reports no $$METRIC total"; exit 1; \
	  fi; \
	  PCT_INT=$$(echo "$$PCT" | awk '{printf "%d", $$1}'); \
	  echo "[vscode-extension] $$METRIC: $${PCT}% (threshold: $${THRESHOLD}%)"; \
	  if [ "$$PCT_INT" -lt "$$THRESHOLD" ]; then SHORTFALL="$$SHORTFALL $$METRIC=$${PCT}%"; fi; \
	done; \
	if [ -n "$$SHORTFALL" ]; then \
	  echo "[vscode-extension] FAIL: below $${THRESHOLD}% -$$SHORTFALL"; exit 1; \
	fi; \
	echo "[vscode-extension] OK: lines, statements, branches and functions all >= $${THRESHOLD}%"

# =============================================================================
# Repo-Specific Targets
# =============================================================================

# _gpu-demo: Render the gpu* kernel demo (fractal, shaded sphere, composite)
#            on the host backend [GPU-BACKEND-HOST]; the raster suite uses
#            gpuScan/gpuFilter, which have no device form yet, so a selected
#            device would decline it. For pixels on the actual GPU, see `make -C src/toolchain/targets/macos graphics`.
#            FLAVOR=ml renders the ML twin, which prints byte-identical output.
_gpu-demo: build
	@echo "==> rendering gpu* kernel demo on the host backend (CPU)"
	./$(BIN) src/osprey/tests/core/gpu/raster.test.$(if $(filter ml,$(FLAVOR)),ospml,osp) --run

# _language-test: Run the assertion-driven Default + ML core language corpus.
_language-test: build
	$(MAKE) _test_language_corpus

_lint: $(EXT_NODE_DEPS)
	@echo "==> Linting..."
	node --test scripts/ci/root-layout.test.mjs scripts/ci/spec-links.test.mjs scripts/ci/preflight.test.mjs scripts/ci/overwatch-gate.test.mjs scripts/make/package-consumers.test.mjs
	node scripts/ci/root-layout.mjs
	node scripts/ci/spec-links.mjs
	node scripts/ci/verify-node-deps-guard.mjs
	node scripts/ci/verify-no-dead-code.mjs
	node scripts/ci/verify-release-gates.mjs
	node scripts/packages/verify-package-licenses.mjs
	node --test scripts/packages/test-package-licenses.mjs
	python3 scripts/ci/test-release-gate.py
	python3 scripts/packages/test-package-coverage.py
	python3 scripts/packages/test-package-coverage-projects.py
	cargo fmt --manifest-path src/toolchain/Cargo.toml --all --check
	cargo clippy --manifest-path src/toolchain/Cargo.toml --workspace --all-targets -- -D warnings
	cd $(EXT_DIR) && npm run lint

# _deslop: Code-duplication gate. Fails the build when measured
# duplication comes nearer than 0.1 points to the ceiling in .deslop.toml, which counts every file (exit 3) [DESLOP-HEADROOM].
# The installer pins the scanner for both local and hosted CI.

DESLOP_BIN_DIR := $(CURDIR)/target/ci-tools
DESLOP_LIMIT = $(shell awk -F= '/^max_duplication_percent *=/ { printf "%.2f", $$2 - 0.1 }' .deslop.toml)
_deslop:
	@echo "==> Duplication gate (deslop)..."
	bash scripts/ci/install-deslop.sh "$(DESLOP_BIN_DIR)"
	"$(DESLOP_BIN_DIR)/deslop" . --nohtml --nojson --fail-over $(DESLOP_LIMIT) --output $(CURDIR)/target/deslop-report --log-to-console --log-level error --no-color

# [OVERWATCH-CI-GATE] Broken, so CI runs none of this ([#958](https://github.com/Nimblesite/osprey/issues/958)).
# _overwatch builds Overwatch the way its gate uses it and runs its own tests: the scanner, the
# desktop view and the editor extension under both memory managers, then the gate with the real program.
# _overwatch-scan is the gate itself: it reads
# this whole repository and fails when a function is reported or nobody could decide about one. It needs the
# embedding model on this machine: `ollama pull embeddinggemma:300m-qat-q4_0`, or on Linux
# `bash src/osprey/packages/overwatch/scripts/embedder.sh`. The first run asks about every function and test,
# which takes over an hour; later runs ask about what changed.
OVERWATCH_DIR := src/osprey/packages/overwatch
OVERWATCH_SUITES := tests ui/tests ext/tests
.PHONY: _overwatch_build _overwatch-scan
_overwatch_build:
	mkdir -p target
	"$(abspath $(BIN))" $(OVERWATCH_DIR) --compile --memory=arc -o target/overwatch

_overwatch: _overwatch_build
	@set -e; for suite in $(OVERWATCH_SUITES); do for memory in gc arc; do \
		echo "==> overwatch/$$suite ($$memory)"; \
		(cd "$(OVERWATCH_DIR)/$$suite" && "$(abspath $(BIN))" . --run --memory=$$memory); \
	done; done
	node --test scripts/ci/overwatch-run.test.mjs

# [DEEZL-E2E] Every language of src/osprey/packages/deezl, from its definition to the output of the Osprey it writes,
# under both memory managers. `ONLY=report` runs one language and `ONLY=report/november` one case.
# [DEEZL-SEEDED] `SEED=77 COUNT=200` runs 200 programs of each language that nobody has seen instead.
.PHONY: _test_deezl
_test_deezl:
	DEEZL_SEED=$(SEED) DEEZL_COUNT=$(COUNT) bash scripts/tests/deezl.sh "$(abspath $(BIN))" $(ONLY)

# [OVERWATCH-VSIX-SIGNALS] The VS Code extension, built from the same sources, in a stand-in for the editor and in a
# real VS Code. The second needs a display: `xvfb-run -a make _test_overwatch_editor` where there is none.
OVERWATCH_EDITOR := src/toolchain/overwatch-vscode
.PHONY: _test_overwatch_editor
_test_overwatch_editor: $(OVERWATCH_EDITOR)/node_modules/.package-lock.json _runtime_wasm
	OSPREY="$(abspath $(BIN))" npm --prefix $(OVERWATCH_EDITOR) run build
	npm --prefix $(OVERWATCH_EDITOR) test

_overwatch-scan: _overwatch_build
	OVERWATCH_BIN=target/overwatch OVERWATCH_DIFF_ONLY=false bash $(OVERWATCH_DIR)/scripts/ci-gate.sh

# Package, agent and Python-port steps behind `make test`.
.PHONY: _test_packages _coverage_check_packages
# [CI-PROGRAMS-COMPILE] [PACKAGE-WORKSPACE] Every tracked Osprey program
# compiles: each osprey.toml project as a consumer and the editor see it, and
# every other .osp, .ospml or Python-flavour .py on its own, 16 at a time.
# failscompilation/ and the registry data are left out: each is checked
# elsewhere (see the script's docstring). The Osprey script lists each failure with the compiler's message and
# ends on "N programs, F failed"; any F above 0 fails the build.
# The models are checked first: the committed Rust must equal what each schema generates [TARGET-STAGES-MODELS].
# [CI-EDITOR-PARITY] Then the real `osprey lsp`, started as VS Code starts it on this
# workspace, must show no error the compiler does not, and each must-reject program
# must show exactly its golden errors (#569).
.PHONY: _check_programs
_check_programs: export OSPREY_BIN = $(abspath $(BIN))
_check_programs:
	node scripts/ci/test-check-programs.mjs --compiler $(abspath $(BIN))
	node scripts/ci/test-editor-parity.mjs --compiler $(abspath $(BIN))
	$(call RUST_MODEL,src/toolchain/schemas/ast.td) | diff - $(AST_MODEL)
	$(call RUST_MODEL,src/toolchain/schemas/target.td) | diff - $(TARGET_MODEL)
	$(call RUST_MODEL_JSON,src/toolchain/schemas/ast.td) | diff - $(AST_MODEL_JSON)
	$(call RUST_MODEL,src/toolchain/schemas/discipline.td) | diff - $(DISCIPLINE_MODEL)
	set -o pipefail; for one in check-snippets-test check-snippets check-programs; do $(BIN) scripts/ci/$$one.py --run --quiet --no-warnings | awk '{print; last = $$0} END {exit last !~ / 0 failed$$/}' || exit 1; done
	$(MAKE) _corpus_lists

# _corpus_lists: the lists of programs that WebAssembly, the phones and ownership refuse name every
# one, asked of the compiler alone: no simulator, no program runs. A new test without its line fails here.
.PHONY: _corpus_lists
_corpus_lists:
	OSPREY_CORPUS_PART=lists OSPREY_TARGET=wasm32 zsh src/toolchain/crates/run_test_corpus.sh
	OSPREY_CORPUS_PART=lists OSPREY_TARGET=ios-sim zsh src/toolchain/crates/run_test_corpus.sh
	OSPREY_CORPUS_PART=lists zsh src/toolchain/crates/run_test_corpus.sh ownership

# [PKG-COVERAGE-GATE] One report per package, never averaged. _test_packages
# reruns all src/osprey/packages/<name>/tests suites concurrently with --coverage-json
# into $(COVERAGE_DIR)/packages; _coverage_check_packages gates the collected
# reports alone — no suite is re-run to check what it already measured — and
# fails on a package below its projects.packages threshold or on missing,
# empty, malformed or incomplete evidence.
# The Express examples then answer over HTTP as the recorded Express did [TS-PORT-EXPRESS-ORACLE].
_test_packages:
	python3 scripts/packages/package_coverage.py --collect --compiler $(BIN) --reports $(COVERAGE_DIR)/packages --thresholds $(COVERAGE_THRESHOLDS_FILE)
	OSPREY=$(abspath $(BIN)) node src/osprey/packages/express/tests/e2e.mjs

_coverage_check_packages:
	python3 scripts/packages/package_coverage.py --compiler $(BIN) --reports $(COVERAGE_DIR)/packages --thresholds $(COVERAGE_THRESHOLDS_FILE)

.PHONY: _test_ferroui _coverage_check_ferroui
# @osprey/ferroui's suite against the pinned libferroui_capi, headless and (Mac) windowed, GC and ARC. [FERROUI-RAW]
_test_ferroui:
	bash scripts/tests/ferroui.sh $(BIN) $(COVERAGE_DIR)/ferroui

_coverage_check_ferroui:
	python3 scripts/tests/ferroui_coverage.py $(COVERAGE_DIR)/ferroui $(COVERAGE_THRESHOLDS_FILE)
