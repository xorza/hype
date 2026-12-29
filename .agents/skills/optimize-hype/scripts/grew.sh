#!/bin/bash
# grew.sh <a> <b> [n]: the functions whose instructions in a build of base's driver, in millions, grew the most from a to b.
. "$(dirname "$0")/lib.sh"; cd "$R/base"
for i in 1 2; do for n in "$1" "$2"; do fresh
record "$CORES" "$(event instructions)" 1000003 -- "$R/bin/$n/hype" build $DRIVER --output "$T/out"
perf report -i "$T/p" --no-children --stdio -g none -F sample,sym 2>/dev/null | grep -v '^#\|^$' >"$T/$n.$i"; done; done
python3 -I - "$T" "$1" "$2" "${3:-24}" <<'P'
import re, sys
t, a, b, n = sys.argv[1:]
seen = {}
for name in (a, b):
    for i in "12":
        for line in open(f"{t}/{name}.{i}"):
            if m := re.match(r"\s*(\d+)\s+\[\.\] (.*)", line):
                of = seen.setdefault(m[2].strip(), {})
                of[name] = of.get(name, 0) + int(m[1]) / 2
print(*(round(sum(v.get(x, 0) for v in seen.values())) for x in (a, b)), "in all")
for name, v in sorted(seen.items(), key=lambda x: x[1].get(a, 0) - x[1].get(b, 0))[: int(n)]:
    print(round(v.get(a, 0)), round(v.get(b, 0)), name[:130])
P
