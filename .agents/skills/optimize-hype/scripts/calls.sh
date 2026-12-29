#!/bin/bash
# calls.sh <name> <regex> [n]: who calls the functions of the regex in a check, by the calls that the processor recorded.
. "$(dirname "$0")/lib.sh"; cd "$R/base"; fresh
record "$CORE" "$(event instructions)" 1000003 -j any_call,u -- "$R/bin/$1/hype" check $DRIVER
perf script -i "$T/p" -F brstacksym 2>/dev/null >"$T/s"
python3 -I - "$T/s" "$2" "${3:-30}" <<'P'
import collections, re, sys
path, of, n = sys.argv[1], re.compile(sys.argv[2]), int(sys.argv[3])
callers, count = collections.Counter(), 0
for line in open(path):
    # Each is `from+0x1/to+0x2/P/-/-/9/CALL/-`, and a name may have a space or a `/`.
    for one in line.split("/CALL/-")[:-1]:
        way = re.split(r"\+0x[0-9a-f]+/", one)
        if len(way) == 3:
            count += 1
            if of.search(way[1]):
                callers[way[0].strip()] += 1
found = sum(callers.values())
if not found:
    sys.exit(f"none of {count} calls is of one")
print(f"{found} of {count} calls, {100 * found / count:.1f}%")
for name, k in callers.most_common(n):
    print(f"{100 * k / found:5.1f}% {name[:150]}")
P
