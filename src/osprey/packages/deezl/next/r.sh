#!/bin/bash
# r.sh LANG FILE OUT [gc|arc]: compile FILE with LANG's compiler, build the Osprey, leave the program in OUT
cd /tmp/g/n; m=${4:-gc}
./$1.gc < "$2" > $3.osp; if [ ! -s $3.osp ] || head -1 $3.osp | grep -qaE '^(Line [0-9]|The def)'; then head -3 $3.osp; exit 1; fi
cat $1.support.ospml $3.osp > $3.ospml; rm -f $3
osprey $3.ospml --compile --quiet --memory=$m -o $3 2>&1 | grep -vE "warning:|^$|^[0-9]* warning|^/tmp[^:]*$" | cut -c1-250| head -${5:-12}; [ -x $3 ]
