#!/usr/bin/env bash
# Breaks a valid program in one named way. Usage: mutate.sh KIND < program > broken. Exit 3 when the kind does not apply.
case $1 in
  unknown-drum) sed '0,/kick\|snare\|hat\|clap/s//cowbell/' ;;
  unclosed-pattern) awk 'BEGIN{d=0} /^}$/ && !d {d=1; next} {print}' ;;
  missing-pattern) sed '$s/^play [^ ]*/play ghost/' ;;
  length-mismatch) awk 'BEGIN{ok=0; tracks=0}
    /^pattern / {tracks=0}
    /^    [a-z]+  / { tracks++; if (tracks==2 && !ok) { print $0 "x"; ok=1; next } }
    {print} END { if (!ok) exit 3 }' ;;
  bad-character) sed '0,/  [xX.]/s//  q/' ;;
  zero-tempo) sed 's/^tempo .*/tempo 0/' ;;
  no-tempo) sed '/^tempo /d' ;;
esac
