---
name: fix-bug
description: Fixes a bug test-first. Use when the user reports a bug, unexpected behaviour or something broken.
---
# Fix Bug 🐛

1. 🔍 Reproduce: state input → wrong output; find the root cause
2. 🧪 Extend the nearest E2E test with the failing case (many inputs, many assertions): Rust in `src/toolchain/crates/osprey-cli/tests/`, language suites in `src/osprey/tests/`
3. 🔴 Run only that test; it must fail because of the bug
4. 🔧 Fix the root cause, smallest diff. ❌ change the test to pass
5. 🟢 Rerun it, then the tests covering the code you touched. ❌ `make ci`, `make test` or whole-repo suites mid-item: they run in `/submit-pr`, alongside CI
6. 📋 Report cause, fix and test. Can't write a test → say why, fix anyway with a repro
