#!/usr/bin/env bash
# Refresh apt's package lists on a CI runner so the Ubuntu archive is always indexed.
# Plain `apt-get update` only warns when a source cannot be read, and some hosted images
# (ubuntu26/20261207.23) ship with no Ubuntu source at all: either way only third-party
# repos were indexed and the install that followed could not locate clang, lld or zsh.
# A missing Ubuntu source is restored, and any unreadable source fails the refresh,
# which retries from scratch. The image's packages.microsoft.com source is dropped: no CI
# step installs from it, and on ubuntu26 it answers 403 for every request.
set -euo pipefail

restore_ubuntu_sources() {
  . /etc/os-release
  [ "${ID:-}" = ubuntu ] || return 0
  grep -rqsE 'ubuntu\.com|apt-mirrors\.txt' /etc/apt/sources.list /etc/apt/sources.list.d/ && return 0
  echo "apt-update: no Ubuntu archive source configured; restoring $VERSION_CODENAME" >&2
  printf '%s\n' "Types: deb" "URIs: http://archive.ubuntu.com/ubuntu/" \
    "Suites: $VERSION_CODENAME $VERSION_CODENAME-updates $VERSION_CODENAME-backports" \
    "Components: main restricted universe multiverse" \
    "Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg" "" \
    "Types: deb" "URIs: http://security.ubuntu.com/ubuntu/" "Suites: $VERSION_CODENAME-security" \
    "Components: main restricted universe multiverse" \
    "Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg" \
    | sudo tee /etc/apt/sources.list.d/ubuntu.sources >/dev/null
}

drop_unused_sources() {
  { sudo grep -rlsE 'packages\.microsoft\.com' /etc/apt/sources.list.d/ || true; } | xargs -r sudo rm -f --
}

restore_ubuntu_sources
drop_unused_sources
for attempt in 1 2 3; do
  sudo apt-get -o Acquire::Retries=3 update --error-on=any && exit 0
  echo "apt-update: attempt $attempt could not read every source" >&2
  sleep $((attempt * 15))
done
echo "apt-update: package sources unreadable after 3 attempts" >&2
exit 1
