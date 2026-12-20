# The Mac slice's tests: the C ABI fixture and the whole corpus against the native goldens. [IOS-TARGET-MACOS]
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile
.PHONY: examples

## examples: The iPhone C ABI fixture and the whole corpus against the same goldens and skip manifest,
##           on this Mac.
examples: _macos-examples _runtime
	$(MAKE) _test_macos

endif
