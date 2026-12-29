#!/bin/bash
# mk.sh <worktree> <name> [seed]: builds a worktree's compiler by itself as bin/<name>/hype. The seed is a name of bin/ or a path.
# TARGETS, as "aarch64-macos", are built too, as bin/<name>/hype-<target>.
set -euo pipefail
. "$(dirname "$0")/lib.sh"
seed=${3:-base}; [ -x "$R/bin/$seed/hype" ] && seed=$R/bin/$seed/hype
N=$R/bin/$2; mkdir -p "$N"; cd "$R/$1"; fresh
"$seed" build $DRIVER --output "$T/first"
for target in ${TARGETS:-}; do "$T/first" build $DRIVER --target "$target" --output "$N/hype-$target"; done
"$T/first" build $DRIVER --output "$N/hype"
stat -c '%s %n' "$N/hype"
