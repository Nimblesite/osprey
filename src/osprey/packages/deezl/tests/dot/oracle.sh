#!/usr/bin/env bash
# What Graphviz itself reads in a graph: every node and edge with its attributes, one JSON text a line.
# Usage: oracle.sh PROGRAM. Needs gvpr (Graphviz) and python3. The order of the lines is not compared.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
gvpr -f "$here/oracle.g" "$1" | python3 -I -c '
import json, sys
data = sys.stdin.buffer.read()
try: text = data.decode()
except UnicodeDecodeError: text = data.decode("latin1")
for one in text.split("\x01"):
    head, *marks = one.lstrip("\n").split("\t")
    if head.strip(): print(json.dumps("\t".join([head, *sorted(m for m in marks if m)]), ensure_ascii=False))'
