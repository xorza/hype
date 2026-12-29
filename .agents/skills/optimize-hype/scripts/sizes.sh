#!/bin/bash
# sizes.sh <name> [n]: bytes of code by function, the instances of a generic one summed.
. "$(dirname "$0")/lib.sh"
nm --defined-only -n "$R/bin/$1/hype.debug" | python3 -I -c '
import collections, re, sys
names = []
for line in sys.stdin:
    at, kind, name = line.rstrip("\n").split(" ", 2)
    if kind.lower() == "t":
        names.append((int(at, 16), name))
size, count = collections.Counter(), collections.Counter()
for (at, name), (end, _) in zip(names, names[1:]):
    key = re.sub(r"(?<=[\w}])<.*$", "", re.sub(r"^<.* as (\S+)>", r"<_ as \1>", name))
    size[key] += end - at
    count[key] += 1
total = sum(size.values())
print(total, "bytes,", len(names), "functions")
for key, bytes in size.most_common(int(sys.argv[1])):
    print(f"{bytes:9} {100 * bytes / total:5.2f}% {count[key]:5}  {key}")
' "${2:-40}"
