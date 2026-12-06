#!/bin/bash
# usage: rows.sh EXE OUTFILE  -- runs every all_n7 row tree through mem.py
K="$(cd "$(dirname "$0")" && pwd)"
export PATH="/c/Users/stefa/AppData/Local/Python/pythoncore-3.14-64:$PATH" MEM_TIMEOUT=1200
: > "$2"
for t in /c/Users/stefa/look/.cache/all_n7/*.tree.json; do
  echo "$(basename $t .tree.json) $(cd $K && python mem.py $1 $(cygpath -w $t) 2>&1 | tail -1)" >> "$2"
done
