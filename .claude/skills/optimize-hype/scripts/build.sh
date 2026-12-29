#!/bin/bash
# build.sh <name>...: seconds and the peak memory of a build of base's driver on all cores, the least of four in turn.
. "$(dirname "$0")/lib.sh"; cd "$R/base"; TIMEFORMAT="%R %U %S"
{ echo "name wall user kernel peak_MB"
for i in 1 2 3 4; do for n in "$@"; do fresh
{ time "$R/bin/$n/hype" build $DRIVER --metrics --output "$T/out" >"$T/m" 2>&1; } 2>"$T/t" || echo "$n failed" >&2
echo "$n $(cat "$T/t") $(awk '/memory_max/{sub(/.*memory_max=/,""); print int($0/1e6)}' "$T/m")"
done; done | least; } | column -t
