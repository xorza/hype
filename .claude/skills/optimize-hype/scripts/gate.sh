#!/bin/bash
# gate.sh <worktree>: the full gate, lint and doc beside the tests. Its logs are gate/<worktree>.*
. "$(dirname "$0")/lib.sh"; L=$R/gate/$1; mkdir -p "$R/gate"; rm -f "$L".*
cd "$R/$1/tests/harness" || exit 1
# As in CI, where the scratch folders of the tests lie inside the repository.
export CARGO_BUILD_BUILD_DIR=$PWD/../../build/rust
cargo fmt --all || exit 1
( cargo gate-lint >"$L.lint" 2>&1; echo "lint $?" >>"$L.end"; cargo gate-doc >"$L.doc" 2>&1; echo "doc $?" >>"$L.end" ) &
cargo gate-all >"$L.all" 2>&1; echo "all $?" >>"$L.end"; wait
cat "$L.end"; grep -ah 'FAILED\|panicked at\|^error\|^warning' "$L".{lint,doc,all} | sort -u | head -40
! grep -qv ' 0$' "$L.end"
