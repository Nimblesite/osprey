mkdir -p /tmp/trsrc/src; rsync -a --delete /home/user/osprey/src/toolchain /tmp/trsrc/src/ && python3 /tmp/trace.py /tmp/trsrc/src/toolchain && bash /tmp/b.sh /tmp/trsrc /tmp/fast2
