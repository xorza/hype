#!/usr/bin/env bash
# Runs `timing` under Valgrind, which tells of each branch and each address made of a secret.
#
#     library/crypto/tests/timing.sh <hype> <folder> [<package>]
#
# `<package>` is one like `timing`, which it is without.
set -euo pipefail

hype=$(realpath "$1")
mkdir -p "$2"
folder=$(realpath "$2")
here=$(dirname "$(realpath "$0")")

package=${3:-$here/timing}

"$hype" build "$package" --output "$folder/timing"
if [ "$(uname -m)" = aarch64 ]; then
    "$here/timing/no_half_floats.py" "$folder/timing"
fi
cc -shared -fPIC -O2 -o "$folder/libmarks.so" "$here/timing/marks.c"

watched() {
    valgrind --error-exitcode=1 --gen-suppressions=all --num-callers=20 --suppressions="$here/timing/public.supp" "$folder/timing" "$@"
}

# What follows says nothing unless a branch on a secret is told of.
status=0
watched leaks >"$folder/leaks.txt" 2>&1 || status=$?
if [ "$status" != 1 ] || ! grep -q "Conditional jump or move depends on uninitialised value" "$folder/leaks.txt"; then
    cat "$folder/leaks.txt"
    echo "Valgrind says nothing of a branch on a secret, and ends with $status"
    exit 1
fi
watched
