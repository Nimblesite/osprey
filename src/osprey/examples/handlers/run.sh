#!/usr/bin/env bash
# Run each real language tool and optionally compare its output byte for byte.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
build=$root/target/handler-demo
tools=$root/target/demo-tools
demo=handlers language=all check=false picked=false
usage() { echo "Usage: $0 [all|osprey|osprey-ml|koka|ocaml|eff|effekt] [--demo DEMO] [--check]"; }
while [ "$#" -gt 0 ]; do
    case "$1" in
        -h|--help) usage; exit ;;
        --demo) demo=${2:?--demo needs a demo name}; shift ;;
        --check) check=true ;;
        all|osprey|osprey-ml|koka|ocaml|eff|effekt)
            if "$picked"; then usage >&2; exit 2; fi
            language=$1 picked=true ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done
case "$demo" in
    handlers|semantics|returns) available=(osprey osprey-ml koka ocaml eff effekt) ;;
    open-rows) available=(osprey osprey-ml koka) ;;
    staged-rows) available=(osprey osprey-ml) ;;
    *) echo "Unknown demo: $demo" >&2; exit 2 ;;
esac
if [ "$language" != all ]; then
    case " ${available[*]} " in
        *" $language "*) available=("$language") ;;
        *) echo "$demo has no $language comparison source" >&2; exit 2 ;;
    esac
fi
mkdir -p "$build"

run() {
    local directory=$1 log=$2
    shift 2
    if ! (cd "$directory" && "$@") > "$build/$log.out" 2> "$build/$log.err"; then
        cat "$build/$log.out" "$build/$log.err" >&2
        echo "$log failed" >&2
        return 1
    fi
    cat "$build/$log.out" "$build/$log.err" > "$build/$log.log"
}

tool() {
    local name=$1 configured=$2 fallback=$3 location
    location=${configured:-$(command -v "$name" || printf '%s' "$fallback")}
    [ -x "$location" ] || { echo "Missing $name (see README.md)" >&2; return 1; }
    printf '%s\n' "$location"
}

compare() {
    local directory=$build/$1 executable=$build/$1/$demo compiler output=$build/$1.out
    mkdir -p "$directory"
    case "$1" in
        osprey|osprey-ml)
            compiler=${OSPREY:-$("$root/scripts/osprey-compiler.sh")}
            local ext=osp
            if [ "$1" = osprey-ml ]; then ext=ospml; fi
            run "$root" "$1" "$compiler" "$here/$demo.$ext" --run ;;
        eff)
            compiler=$(tool eff "${EFF:-}" "$tools/eff/eff.exe")
            run "$root" "$1" "$compiler" --no-wrapper "$here/$demo.eff"
            sed '/^val /d; /^- : /d' "$output" > "$directory/output"
            output=$directory/output ;;
        effekt)
            compiler=$(tool effekt "${EFFEKT:-}" "$tools/effekt/node_modules/.bin/effekt")
            run "$directory" "$1" "$compiler" "$here/$demo.effekt" ;;
        koka)
            compiler=$(tool koka "${KOKA:-}" "$tools/koka/bin/koka")
            run "$directory" koka-build "$compiler" -o "$executable" "$here/$demo.kk"
            chmod u+x "$executable"
            run "$directory" "$1" "$executable" ;;
        ocaml)
            compiler=$(tool ocamlopt "${OCAMLOPT:-}" /opt/homebrew/bin/ocamlopt)
            cp "$here/$demo.ml" "$directory/"
            run "$directory" ocaml-build "$compiler" -o "$executable" "$demo.ml"
            run "$directory" "$1" "$executable" ;;
    esac
    printf '[%s]\n' "$1"
    cat "$output"
    if "$check"; then diff -u "$here/$demo.expectedoutput" "$output"; fi
}

for language in "${available[@]}"; do
    compare "$language"
done
