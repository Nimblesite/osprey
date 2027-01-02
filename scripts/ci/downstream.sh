#!/usr/bin/env bash
# Brings the split repositories' main branches into target/downstream/<name> [REPO-SPLIT-CANARY].
# osprey-packages builds there with its own Makefile (BIN=<this compiler>), so it only gets its
# released toolchain's packages; Perception builds in its own checkout, which gets its locked registry
# packages. A repository with a `paths` file (osprey-native) is also laid over this checkout, each file
# at the path it had before the split; those paths are gitignored here. Only CI tests read them: the
# canaries, the compiler-side tests that build their programs and the checks that the package manager
# still builds on each platform.
# Usage: scripts/ci/downstream.sh [--checkout-only] [name...]
# With no name, fetch every repository. A repository already
# checked out under target/downstream/<name> (CI checks out its main) is used as it is; otherwise
# main is cloned, or fetched and reset when the clone exists.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
checkout_only=false
if [ "${1:-}" = --checkout-only ]; then checkout_only=true; shift; fi
# Laying writes thousands of untracked files over this checkout: only a CI runner's throwaway checkout
# takes them. Locally, a split repository's tests run in its own repository.
if ! "$checkout_only" && [ -z "${CI:-}" ]; then
    echo "downstream: lays split repositories only in CI; run their suites in their own repositories" >&2
    exit 2
fi
# osprey-pkg has no Linux arm64 release, so a dev container on an arm64 host runs the x64 one through the
# Docker VM's emulation: these scripts pick the release by `uname -m`.
if [ "$(uname -s)-$(uname -m)" = Linux-aarch64 ]; then
    x64=$(mktemp -d)
    trap 'rm -rf "$x64"' EXIT
    printf '#!/bin/sh\n[ "$*" != -m ] || exec echo x86_64\nexec /usr/bin/uname "$@"\n' > "$x64/uname"
    chmod +x "$x64/uname"
fi
lay_packages() { PATH="${x64:+$x64:}$PATH" bash "$1/scripts/osprey-packages.sh"; }
clone_main() {
    rm -rf "$2"
    git -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=45 clone --quiet --depth 1 --branch main "https://github.com/Nimblesite/$1.git" "$2"
}
# GitHub or the network can be away for a moment.
attempt_thrice() {
    local what=$1 attempt
    shift
    for attempt in 1 2 3; do
        "$@" && return
        [ "$attempt" -eq 3 ] || sleep 5
    done
    echo "downstream: failed to $what after 3 attempts" >&2
    return 1
}
[ "$#" -gt 0 ] || set -- osprey-native osprey-packages perception
for name in "$@"; do
    dir="$root/target/downstream/$name"
    if [ ! -e "$dir/.git" ]; then
        attempt_thrice "clone $name" clone_main "$name" "$dir"
    elif [ -z "${CI:-}" ]; then
        attempt_thrice "fetch $name" git -C "$dir" fetch --quiet --depth 1 origin main
        git -C "$dir" reset --quiet --hard FETCH_HEAD
    fi
    if "$checkout_only"; then
        # Lay the clone's own locked packages inside target/downstream/<name>
        # so compiler/LSP tests reading its manifests see every source root
        # (never touches the osprey checkout itself).
        if [ -f "$dir/scripts/osprey-packages.sh" ]; then
            lay_packages "$dir"
        fi
        echo "downstream: $name at main $(git -C "$dir" rev-parse --short HEAD) in $dir"
        continue
    fi
    if [ ! -f "$dir/paths" ]; then
        # Its released toolchain's @osprey packages, which the package workspace builds on. The
        # Windows release ships none and osprey-toolchain.sh cannot lay it there
        # (Nimblesite/osprey-packages#3); the Windows canary runs only the package frontend.
        # Perception builds from its own checkout: it lays only its locked registry packages there.
        if [ -f "$dir/scripts/osprey-packages.sh" ]; then
            lay_packages "$dir"
        else
            case "$(uname -s)" in MINGW* | MSYS*) ;; *) bash "$dir/scripts/osprey-toolchain.sh" ;; esac
        fi
        # Perception's projects read the package manager core at its pre-split path.
        if [ -d "$dir/src/manager" ]; then
            rm -rf "$root/src/osprey/packages/manager"
            cp -R "$dir/src/manager" "$root/src/osprey/packages/manager"
        fi
        # Its editor reads @osprey packages the registry has not pinned yet from this checkout.
        [ ! -f "$dir/src/manager/web/editor/osprey.toml" ] || bash "$root/scripts/ci/package-sources.sh" "$dir"
        echo "downstream: $name at main $(git -C "$dir" rev-parse --short HEAD) in $dir"
        continue
    fi
    paths=()
    # A Windows checkout gives `paths` CRLF line ends: read them as LF.
    # `|| [ -n "$path" ]` keeps a last line with no newline.
    while IFS= read -r path || [ -n "$path" ]; do path=${path%$'\r'}; [ -n "$path" ] && paths+=("$path"); done < "$dir/paths"
    # A path ospreylang still tracks keeps ospreylang's copy, so either repository can merge a move
    # first: nothing tracked is ever overwritten, and the next ospreylang commit that drops it is laid.
    laid=()
    for path in "${paths[@]}"; do
        # The root is locked [REPO-ROOT-LAYOUT]: a split repository never lays a file there.
        if [ "${path%%/*}" = "$path" ]; then
            echo "downstream: $name lays $path in the root, which is locked; skipping it" >&2
            continue
        fi
        if [ -n "$(git -C "$root" ls-files -- "$path")" ]; then
            echo "downstream: $path is still tracked by ospreylang; keeping its copy" >&2
            continue
        fi
        rm -rf "${root:?}/${path:?}"
        laid+=("$path")
    done
    if [ "${#laid[@]}" -eq 0 ]; then
        echo "downstream: $name at main $(git -C "$dir" rev-parse --short HEAD), every path still tracked here"
        continue
    fi
    paths=("${laid[@]}")
    files=$(git -C "$dir" ls-files -- "${paths[@]}" | wc -l | tr -d " ")
    [ "$files" -gt 0 ] || { echo "downstream: $name lays no files; its paths match nothing" >&2; exit 1; }
    # -h lays a symlink's target, not the link: a link into the split repository's root (its
    # rust-toolchain.toml) would dangle here, and Windows tar refuses to create one.
    git -C "$dir" ls-files -z -- "${paths[@]}" | tar -C "$dir" -h --null -T - -cf - | tar -C "$root" -xf -
    echo "downstream: $name at main $(git -C "$dir" rev-parse --short HEAD), $files files"
done
