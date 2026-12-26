#!/usr/bin/env bash
# Install pinned prebuilt cargo-llvm-cov binary with SHA256 verification so CI
# shards do not compile it from source (~54s x 3 shards).
set -euo pipefail

LLVM_COV_VERSION="0.9.4"
case "$(uname -m)" in
  x86_64) LLVM_COV_SHA256="d01fe75620737e7319bedcee93cd3a44d312ed0c0702cff6d4ea3e1a1f98b482" ;;
  aarch64) LLVM_COV_SHA256="ec696360f94e7fca7ab941f4ac234edb5e6172c3132eff7fd6458b240f8d22b9" ;;
  *) echo "install-cargo-llvm-cov: unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

if command -v cargo-llvm-cov >/dev/null 2>&1 && cargo llvm-cov --version | grep -qF " ${LLVM_COV_VERSION}"; then
  exit 0
fi

archive=$(mktemp /tmp/cargo-llvm-cov.XXXXXX.tar.gz)
trap 'rm -f "$archive"' EXIT
curl -fsSL --retry 7 --retry-max-time 180 -o "$archive" \
  "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v${LLVM_COV_VERSION}/cargo-llvm-cov-$(uname -m)-unknown-linux-gnu.tar.gz"
echo "${LLVM_COV_SHA256}  ${archive}" | sha256sum --check
sudo tar -xzf "$archive" -C /usr/local/bin cargo-llvm-cov
cargo llvm-cov --version
