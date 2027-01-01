#!/bin/sh
# Starts a program with all that it starts held to a share of the memory: `AGENTS.md`, "Verification".
# The one that has the most is killed past it, and the others go on.
# No program that breaks down is kept as a file, which takes seconds and makes it look like one that does not end: a limit of 1
# byte says so, as with 0 the kernel still hands all of it to systemd.
capped() {
    systemd-run --user --scope --quiet --collect --expand-environment=no \
        -p MemoryMax=60% -p MemorySwapMax=0 -p OOMPolicy=continue -- prlimit --core=1: -- "$@"
}

# A machine of CI is there for the run alone, and one with no session of systemd has nobody to ask.
if [ -z "$CI" ] && capped true 2>/dev/null; then
    capped "$@"
else
    exec "$@"
fi
