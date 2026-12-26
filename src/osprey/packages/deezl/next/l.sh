#!/bin/bash
# l.sh FILE [gc|arc]: compile a logic program and run it
cd /tmp/g/n; f=${1%.logic}; m=${2:-gc}
./logic.gc < $f.logic > $f.osp; if grep -qE '^(Line [0-9]|The def)' $f.osp; then cat $f.osp; exit; fi
cat logic.support.ospml $f.osp > $f.all.ospml; rm -f $f.run
osprey $f.all.ospml --compile --quiet --memory=$m -o $f.run 2>&1 | head -${3:-20}; [ -x $f.run ] && ./$f.run
