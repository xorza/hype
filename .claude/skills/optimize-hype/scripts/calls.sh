#!/bin/bash
# calls.sh <name> <regex> [n]: who calls the functions of the regex in a check, by the calls that the processor recorded.
. "$(dirname "$0")/lib.sh"; cd "$R/base"; fresh
record "$CORE" "$(event instructions)" 1000003 -j any_call,u -- "$R/bin/$1/hype" check $DRIVER
perf script -i "$T/p" -F brstacksym 2>/dev/null >"$T/s"
python3 -I - "$T/s" "$2" "${3:-30}" <<'P'
import collections, re, sys
path, of, n = sys.argv[1], re.compile(sys.argv[2]), int(sys.argv[3])
call = re.compile(r"(\S.*?)\+0x[0-9a-f]+/(.*?)\+0x[0-9a-f]+/[A-Z-]/\S*?/CALL/-\s*")
callers, count = collections.Counter(), 0
for line in open(path):
    for m in call.finditer(line):
        count += 1
        if of.search(m[2]):
            callers[m[1]] += 1
found = sum(callers.values())
if not found:
    sys.exit(f"none of {count} calls is of one")
print(f"{found} of {count} calls, {100 * found / count:.1f}%")
for name, k in callers.most_common(n):
    print(f"{100 * k / found:5.1f}% {name[:150]}")
P
