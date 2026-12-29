#!/bin/bash
# hot.sh <name> [n]: the functions that a check of base's driver spends the most cycles in.
. "$(dirname "$0")/lib.sh"; cd "$R/base"; fresh
record "$CORE" "$(event cycles)" 500009 -- "$R/bin/$1/hype" check $DRIVER
perf report -i "$T/p" --no-children --stdio -g none -F overhead,sym 2>/dev/null | grep -v '^#\|^$' | cut -c1-160 | head -"${2:-40}"
