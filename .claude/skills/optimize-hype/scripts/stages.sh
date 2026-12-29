#!/bin/bash
# stages.sh <name>...: wall and processor milliseconds of each stage of a build of base's driver, the least of three in turn.
. "$(dirname "$0")/lib.sh"; cd "$R/base"
{ echo "stage/name wall_ms cpu_ms"
for i in 1 2 3; do for n in "$@"; do fresh
"$R/bin/$n/hype" build $DRIVER --metrics --output "$T/out" 2>&1 | awk -v n="$n" '/^stage/{s=$2; sub(":","",s); match($0,/ us=[0-9]+/); w=substr($0,RSTART+4,RLENGTH-4); match($0,/cpu_us=[0-9]+/); printf "%s/%s %d %d\n",s,n,w/1000,substr($0,RSTART+7,RLENGTH-7)/1000}'
done; done | least | sort -s -t/ -k1,1; } | column -t
