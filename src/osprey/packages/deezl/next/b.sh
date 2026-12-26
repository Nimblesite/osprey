#!/bin/bash
# b.sh LANG [gc|arc]: build
cd /tmp/g/n; l=$1; m=${2:-gc}
{ cat deezl.ospml $l.deezl main.part; if [ -f $l.main ]; then cat $l.main; else echo "print (deezl ($l, readLines []))"; fi; } > $l.$m.ospml
osprey $l.$m.ospml --compile --quiet --warnings-as-errors --memory=$m -o $l.$m 2>&1 | cut -c1-260 | head -${3:-25}
