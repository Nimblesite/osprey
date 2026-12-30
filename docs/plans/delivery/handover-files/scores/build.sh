set -e
cd /home/user/mutantkit
o=$(scripts/osprey-compiler.sh); echo $o > /tmp/mk/osprey-path
for p in engine generator-osprey; do time "$o" src/osprey/packages/$p/cli --memory=arc --warnings-as-errors; find src/osprey/packages/$p/cli/target -type f -perm -u+x | head; done
