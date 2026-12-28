#!/usr/bin/env bash
# [MATH-CODE-C] [GPU-BACKEND-PORTABILITY] The device's compiler reads the generated fault rules only when a
# program launches a kernel, and the C suites read them as host C. This compiles the text that the runtime
# embeds, in the same order, as the shader it is: a rule written with a word that the shader languages do not
# have stops here and not on somebody's GPU.
#
#   gpu-shader-check.sh opencl|metal SOURCE...
set -euo pipefail

language=$1
shift
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The release build of the OpenCL adapter hands its driver this language version.
version=$(sed -n 's/.*"-cl-std=\(CL[0-9.]*\)".*/\1/p' src/toolchain/compiler/runtime/gpu_opencl.c)
[ -n "$version" ] || { echo "ERROR: gpu_opencl.c names no OpenCL version" >&2; exit 1; }

# compiles FILE: whether the shader compiler takes it. What it says goes to $work/said.
compiles() {
  case $language in
    opencl) clang -x cl -cl-std="$version" -target spir64-unknown-unknown -Xclang -finclude-default-header -Werror -fsyntax-only "$1" ;;
    metal) xcrun -sdk macosx metal -x metal -c "$1" -o "$work/out.air" ;;
    *) echo "ERROR: no shader language is called $language" >&2; exit 2 ;;
  esac >"$work/said" 2>&1
}

cat "$@" > "$work/whole"
# What the generator writes for the least Int64, which no rule uses today.
echo 'typedef char least_int64[INT64_MIN < -INT64_C(9223372036854775807) ? 1 : -1];' >> "$work/whole"
# A rule's word for 64 bits that the shader makes narrower still compiles, and answers wrongly. So the widths are asserted.
for word in int64_t uint64_t 'INT64_C(1)' 'UINT64_C(1)'; do
  wide=$((${wide:-0} + 1))
  echo "typedef char word_is_64_bits_$wide[sizeof($word) == 8 ? 1 : -1];" >> "$work/whole"
done
# Eight bytes can still be a double or the wrong signedness. So each word is also a whole number of the right sign.
for claim in '(int64_t)-1 < 0' '(uint64_t)-1 > 0' 'INT64_C(1) - 2 < 0' 'UINT64_C(1) - 2 > 0' \
  '(int64_t)3 / 2 * 2 == 2' '(uint64_t)3 / 2 * 2 == 2' 'INT64_C(3) / 2 * 2 == 2' 'UINT64_C(3) / 2 * 2 == 2'; do
  held=$((${held:-0} + 1))
  echo "typedef char word_is_right_$held[($claim) ? 1 : -1];" >> "$work/whole"
done
compiles "$work/whole" || { cat "$work/said"; echo "ERROR: the embedded shader is not $language" >&2; exit 1; }

# The check notices a word that the language lacks: without the prelude the rules have no types.
bare=()
for file in "$@"; do case $file in *gpu_fault_prelude.metal) ;; *) bare+=("$file") ;; esac; done
[ ${#bare[@]} -eq $(($# - 1)) ] || { echo "ERROR: the shader has no fault prelude" >&2; exit 1; }
cat "${bare[@]}" > "$work/bare"
if compiles "$work/bare"; then echo "ERROR: the check passes without the fault prelude" >&2; exit 1; fi
echo "the embedded shader compiles as $language, and does not without its fault prelude"
