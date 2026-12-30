# $1 compiler $2 label : the files that differ
mkdir -p /tmp/d18/$1; 
one(){ timeout 60 /tmp/osprey.$1 "$2" --check > /tmp/d18/$1/$(basename $2).out 2>&1; echo "TIMEX $?" >> /tmp/d18/$1/$(basename $2).out; }
export -f one
R=/home/user/flosprey/src/osprey/packages/flosprey/lib/src
for f in foundation/persistent_hash_map gestures/multitap widgets/restoration material/tabs widgets/heroes widgets/focus_traversal widgets/scroll_delegate widgets/navigator foundation/diagnostics rendering/paragraph; do echo $R/$f.dart; done | xargs -P 3 -I{} bash -c 'one "$@"' _ $1 {}
