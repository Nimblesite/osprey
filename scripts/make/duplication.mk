# _deslop: Code-duplication gate. Fails the build when measured
# duplication comes nearer than 0.1 points to the ceiling in .deslop.toml, which counts every file (exit 3) [DESLOP-HEADROOM].
# The installer pins the scanner for both local and hosted CI.

DESLOP_BIN_DIR := $(CURDIR)/target/ci-tools
DESLOP_CONFIG := .deslop.toml
DESLOP_BASE = target/rules-base/$(shell cat target/rules-base/commit)
deslop_ceiling = $(shell awk -F= '/^max_duplication_percent *=/ { printf "%.2f", $$2 - $(2) }' $(1))
DESLOP_LIMIT = $(call deslop_ceiling,$(DESLOP_CONFIG),0.1)
.PHONY: _deslop-base
_deslop: _rules-base
	@echo "==> Duplication gate (deslop)..."
	bash scripts/ci/install-deslop.sh "$(DESLOP_BIN_DIR)"
	"$(DESLOP_BIN_DIR)/deslop" . --nohtml --nojson --fail-over $(DESLOP_LIMIT) --output $(CURDIR)/target/deslop-report --log-to-console --log-level error --no-color
	$(MAKE) _deslop-base

# A newer scanner counts differently, so with one the ceiling may rise (scripts/ci/repo-rules.py), but stays under what that
# scanner measures on the base. It exits 3 then; a scan that breaks fails as well.
_deslop-base:
	now=$(call deslop_ceiling,$(DESLOP_CONFIG),0); was=$(call deslop_ceiling,$(DESLOP_BASE)/.deslop.toml,0); \
	if awk "BEGIN { exit !($$now > $$was + 0) }"; then \
		code=0; "$(DESLOP_BIN_DIR)/deslop" $(DESLOP_BASE) --nohtml --nojson --fail-over $$now --output $(CURDIR)/target/deslop-base || code=$$?; \
		test $$code -eq 3 || { echo "FAIL .deslop.toml: the ceiling rose from $$was to $$now, and the scan of the base answered $$code, not 3 (over $$now)"; exit 1; }; \
	fi
