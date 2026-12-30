# $1 label. Release build of HEAD, then all programs, 2 at a time.
rm -rf /tmp/versrc /tmp/lto/release/osprey; mkdir -p /tmp/versrc; cd /home/user/osprey && git archive HEAD src/toolchain src/osprey/packages docs | tar x -C /tmp/versrc
cd /tmp/versrc/src/toolchain && CARGO_TARGET_DIR=/tmp/lto nice cargo build --release -p osprey-cli 2>&1 | grep -E "^error|Finished" && cp /tmp/lto/release/osprey /tmp/osprey.$1 || exit 1
sed -i 's/timeout 300/timeout 60/' /tmp/dumpall.sh; bash /tmp/dumpall.sh /tmp/osprey.$1 $1
