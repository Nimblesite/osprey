#!/usr/bin/env bash
# Refresh apt's package lists on a CI runner, failing when any source cannot be read.
# Plain `apt-get update` only warns: a runner whose Ubuntu mirror list was unreachable
# indexed only its third-party sources, and the install that followed could not locate
# clang, lld or zsh. Each source error now fails the refresh, which retries from scratch.
set -euo pipefail

for attempt in 1 2 3; do
  sudo apt-get -o Acquire::Retries=3 update --error-on=any && exit 0
  echo "apt-update: attempt $attempt could not read every source" >&2
  sleep $((attempt * 15))
done
echo "apt-update: package sources unreadable after 3 attempts" >&2
exit 1
