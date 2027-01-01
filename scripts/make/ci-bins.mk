# [CI-PHASES] Build-once helpers for CI stage 1: instrumented Rust test binaries,
# shared proof batch checkers + ir_lean, and the parallel editor-parity check.
.PHONY: _build_rust_tests _test_rust_prebuilt _test_rust_downstream_prebuilt _build_proof_bins _check_editor_parity

_test_rust_prebuilt:
	@test "$$PWD" = "$$(cat target/rust-tests-workspace.txt)" || { echo "ERROR: prebuilt rust tests workspace mismatch" >&2; exit 1; }
	@$(MKDIR) $(COVERAGE_DIR) $(LOG_DIR)
	set -o pipefail; RUST_SHARD="$(RUST_SHARD)" $(BIN) scripts/ci/rust-test-shard.py --run --quiet | awk '{print; last = $$0} END {exit last !~ /, 0 failed$$/}'

_test_rust_downstream_prebuilt:
	@test "$$PWD" = "$$(cat target/rust-tests-workspace.txt)" || { echo "ERROR: prebuilt rust tests workspace mismatch" >&2; exit 1; }
	set -o pipefail; RUST_SHARD="downstream" RUST_FILTER="$(RUST_DOWNSTREAM_RUN)" RUST_LOG="$(RUST_DOWNSTREAM_LOG)" $(BIN) scripts/ci/rust-test-shard.py --run --quiet | awk '{print; last = $$0} END {exit last !~ /, 0 failed$$/}'

_build_rust_tests:
	@echo "==> [rust] compiling instrumented workspace test binaries once..."
	@$(MKDIR) target/llvm-cov-target/build-profraw
	@set -euo pipefail; \
	  eval "$$(cargo llvm-cov show-env --manifest-path src/toolchain/Cargo.toml --sh)"; \
	  export CARGO_TARGET_DIR="$$PWD/target/llvm-cov-target"; \
	  export LLVM_PROFILE_FILE="$$PWD/target/llvm-cov-target/build-profraw/build-%p-%14m.profraw"; \
	  cargo test --no-run --manifest-path src/toolchain/Cargo.toml --workspace --profile ci --lib --bins --tests --message-format=json > target/rust-tests-msgs.json; \
	  jq -r 'select(.reason=="compiler-artifact" and .executable != null and .profile.test == true) | ((.package_id | split("#")[1]) as $$tail | (if ($$tail | contains("@")) then ($$tail | split("@")[0]) else (.package_id | split("#")[0] | split("/")[-1]) end)) as $$pkg | [$$pkg, .target.kind[0], .target.name, (.manifest_path | sub("/Cargo\\.toml$$"; "")), .executable] | @tsv' target/rust-tests-msgs.json | sort -u > target/rust-tests-manifest.tsv; \
	  jq -r 'select(.reason=="compiler-artifact" and .executable != null and .profile.test == false and (.target.kind | index("bin"))) | [.target.name, .executable] | @tsv' target/rust-tests-msgs.json | sort -u > target/rust-tests-bins.tsv; \
	  jq -r 'select(.reason=="compiler-artifact" and (.package_id | startswith("path+file://")) and (.target.kind | index("custom-build"))) | .filenames[]' target/rust-tests-msgs.json | sort -u > target/rust-tests-build-scripts.txt; \
	  printf '%s\n' "$$PWD" > target/rust-tests-workspace.txt; \
	  { cut -f5 target/rust-tests-manifest.tsv; cut -f2 target/rust-tests-bins.tsv; cat target/rust-tests-build-scripts.txt; } | sed "s|^$$PWD/||" | sort -u > target/rust-tests-files.txt; \
	  if compgen -G "target/llvm-cov-target/build-profraw/*.profraw" >/dev/null; then printf '%s\n' target/llvm-cov-target/build-profraw/*.profraw >> target/rust-tests-files.txt; fi; \
	  tar -cf target/rust-tests.tar -T target/rust-tests-files.txt; \
	  rm -f target/rust-tests-msgs.json target/rust-tests-files.txt

_build_proof_bins: $(PROOF_BATCH_TARGETS)
	@$(MKDIR) target/proof
	./$(BIN) src/osprey/examples/proof/ir_lean --compile --quiet --no-warnings -o target/proof/ir_lean

_check_editor_parity:
	node scripts/ci/test-editor-parity.mjs --compiler $(abspath $(BIN))
