#!/bin/bash
# check.sh <name>...: counters of a check of base's driver on one performance core, the least of three in turn.
. "$(dirname "$0")/lib.sh"; cd "$R/base"
events="$(event instructions),$(event cycles),$(event branch-misses),$(event L1-dcache-load-misses),$(event L1-icache-load-misses),page-faults"
{ echo "name instr_G cycles_G branch_M l1d_M l1i_M faults"
for i in 1 2 3; do for n in "$@"; do fresh
perf stat -x, -o "$T/s" -e "$events" -- taskset -c "$CORE" "$R/bin/$n/hype" check $DRIVER >/dev/null 2>&1 || echo "$n failed" >&2
awk -F, -v n="$n" '/instructions/{a=$1/1e9}/cycles/{b=$1/1e9}/branch/{c=$1/1e6}/dcache/{d=$1/1e6}/icache/{e=$1/1e6}/faults/{f=$1}END{printf "%s %.3f %.3f %.1f %.1f %.1f %d\n",n,a,b,c,d,e,f}' "$T/s"
done; done | least; } | column -t
