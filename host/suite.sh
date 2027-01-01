#!/bin/bash
# suite.sh <test program>: every test, in four programs of their own at once. (In one program they share the game's switches: one may see another's.)
n=4; d=$(mktemp -d); "$1" --list 2>/dev/null | tr -d '\r' | sed -n 's/: test$//p' > $d/all
for k in $(seq 0 $((n-1))); do awk "NR%$n==$k" $d/all > $d/$k; ( "$1" --exact --test-threads=1 $(cat $d/$k) > $d/$k.txt 2>&1 ) & done; wait
grep -hE "FAILED|panicked" $d/*.txt; grep -h "test result" $d/*.txt
grep -hoE "[0-9]+ (passed|failed|ignored)" $d/*.txt | awk '{s[$2]+=$1} END{print s["passed"]" passed, "s["failed"]+0" failed, "s["ignored"]" ignored"}'; echo "of $(wc -l < $d/all)"; rm -rf "$d"
