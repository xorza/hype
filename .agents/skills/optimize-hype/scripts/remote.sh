#!/bin/bash
# remote.sh <host> <name>...: a check and a build of base's driver on another host, the least of four in turn. The compilers for it are
# made by TARGETS of mk.sh, and TARGET says which, aarch64-macos where it is not set. All that is there lies in ~/.cache/optimize-hype.
. "$(dirname "$0")/lib.sh"; H=$1; shift; D=.cache/optimize-hype; target=${TARGET:-aarch64-macos}
commit=$(git -C "$R/base" rev-parse HEAD)
ssh "$H" "sh -c 'test -e $D/base/.at-$commit'" || git -C "$R/base" archive HEAD | ssh "$H" "sh -c 'rm -rf $D/base && mkdir -p $D/base $D/bin && tar xf - -C $D/base && touch $D/base/.at-$commit'" || exit 1
for n in "$@"; do
  sum=$(cksum <"$R/bin/$n/hype-$target") || exit 1
  ssh "$H" "sh -c 'cksum <$D/bin/$n'" 2>/dev/null | grep -qxF "$sum" || scp -q "$R/bin/$n/hype-$target" "$H:$D/bin/$n" || exit 1
done
{ echo "what/name wall user kernel instr_G cycles_G"
ssh "$H" "cd $D/base && bash -s $*" <<'S' | least | sort -s -t/ -k1,1; } | column -t
export LC_ALL=C; T=$(mktemp -d "$PWD/../t.XXXX"); trap 'rm -rf "$T"' EXIT
awake=; command -v caffeinate >/dev/null && awake="caffeinate -i"
for i in 1 2 3 4; do for n in "$@"; do for what in check build; do
rm -rf "$T/c"; mkdir "$T/c"; out=; [ $what = build ] && out="--output $T/out"
if [ "$(uname)" = Darwin ]; then
  HYPE_CACHE=$T/c $awake /usr/bin/time -l ../bin/$n $what compiler/hype/driver $out 2>&1 >/dev/null | awk -v n="$what/$n" '/ real /{r=$1;u=$3;s=$5}/instructions retired/{i=$1/1e9}/cycles elapsed/{c=$1/1e9}END{printf "%s %s %s %s %.2f %.3f\n",n,r,u,s,i,c}'
else
  TIMEFORMAT="$what/$n %R %U %S"; { time HYPE_CACHE=$T/c ../bin/$n $what compiler/hype/driver $out >/dev/null 2>&1; } 2>&1
fi; done; done; done
S
