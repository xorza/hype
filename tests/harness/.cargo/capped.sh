#!/bin/sh
# Starts a program with all that it starts held to a share of the memory: `AGENTS.md`, "Verification".
# The one that has the most is killed past it, and the others go on.
capped() {
    systemd-run --user --scope --quiet --collect --expand-environment=no \
        -p MemoryMax=60% -p MemorySwapMax=0 -p OOMPolicy=continue -- "$@"
}

# A machine of CI is there for the run alone, and one with no session of systemd has nobody to ask.
if [ -z "$CI" ] && capped true 2>/dev/null; then
    capped "$@"
else
    exec "$@"
fi
