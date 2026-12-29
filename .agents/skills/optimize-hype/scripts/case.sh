#!/bin/bash
# case.sh <worktree> <case> <name|c>...: runs a case of tests/cases/run as compilers of bin/ build it, and the C one as `c`.
. "$(dirname "$0")/lib.sh"; W=$R/$1; C=$2; shift 2; mkdir "$T/p"
python3 -I - "$W" "$C" "$T/p" <<'P'
import os, sys
worktree, case, to = sys.argv[1:]
out = None
for line in open(f"{worktree}/tests/cases/run/{case}.hype"):
    if line.startswith("//- "):
        path = os.path.join(to, line[4:].strip())
        os.makedirs(os.path.dirname(path), exist_ok=True)
        out = open(path, "w")
    else:
        out.write(line.replace("{repo}", worktree))
P
cd "$T/p"
for n in "$@"; do
  hype=$R/bin/$n/hype; [ "$n" = c ] && hype=$W/build/c/native/bootstrap-c
  rm -f "$T/x"; fresh; "$hype" build --output "$T/x" 2>&1 | head -20
  { "$T/x"; echo "--- status $?"; } >"$T/o" 2>/dev/null
  if diff "$T/o" "$W/tests/cases/run/$C.out" >"$T/d"; then echo "$n: right"; else echo "$n: wrong"; cat "$T/d"; fi
done
