#!/usr/bin/env bash
# [PROOF-GUARD-RELEASE] The IR of the runtime archives, made with the release build's own command for each object, through
# `runtime-ir.sh`. Nothing can be added to that command here: IR made with another flag is not what ships.
# Source it; the caller sets `root`.

source "$(dirname "${BASH_SOURCE[0]}")/runtime-ir.sh"

# release_ir CC OUT OBJECT [TREE]: the sources are this repository's, or those of the broken copy TREE.
release_ir() { RUNTIME_IR_TREE=${4:-$root} runtime_ir "$1" "$2" "$3"; }

# windows_cc ARGUMENT...: the proofs' own clang, for the target of the Windows release.
windows_cc() {
  local headers
  headers=$(bash "$root/scripts/proof/windows-headers.sh" "$root/target/proof/windows-headers") || return 1
  "${OSPREY_PROOF_CLANG:-cc}" --target=x86_64-w64-windows-gnu -isystem "$headers" "$@"
}

# subject_ir OUT "OBJECT [windows]" [TREE]: the IR that a line of compiled-proofs.txt is about.
subject_ir() {
  local object system
  read -r object system <<< "$2"
  case "$system" in
    '') release_ir "${OSPREY_PROOF_CLANG:-cc}" "$1" "$object" "${3:-$root}" ;;
    windows) release_ir windows_cc "$1" "$object" "${3:-$root}" ;;
    *) echo "release-ir: no build for $system" >&2; return 1 ;;
  esac
}
