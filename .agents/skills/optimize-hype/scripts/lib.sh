# Sourced by the others: where things are, and how this processor's events are named.
export LC_ALL=C
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
main=$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")
R=${HYPE_PERF:-$main-perf}
mkdir -p "$R/bin"
T=$(mktemp -d "$R/cache.XXXX")
trap 'rm -rf "$T"' EXIT
DRIVER=compiler/hype/driver
# A processor with two kinds of cores names its events by the kind.
if [ -r /sys/devices/cpu_core/cpus ]; then
  CORES=$(cat /sys/devices/cpu_core/cpus)
  event() { echo "cpu_core/$1/u"; }
else
  CORES=0-$(($(nproc) - 1))
  event() { echo "$1:u"; }
fi
# One performance core that is not the first, which serves interrupts.
CORE=${CORE:-2}
# Every run starts with nothing kept.
fresh() { rm -rf "$T/c"; mkdir "$T/c"; export HYPE_CACHE=$T/c; }
# The least of each column by the first.
least() { awk '{n=$1; if(!(n in s))o[++k]=n; s[n]=NF; for(i=2;i<=NF;i++)if(!((n,i) in m)||$i+0<m[n,i])m[n,i]=$i+0} END{for(j=1;j<=k;j++){n=o[j]; printf "%s",n; for(i=2;i<=s[n];i++)printf " %s",m[n,i]; print ""}}'; }
# record <cores> <event> <period> <perf option...> -- <command...>: the samples of a command, in $T/p.
record() {
  local cores=$1 event=$2 period=$3; shift 3
  local options=(); while [ "$1" != -- ]; do options+=("$1"); shift; done; shift
  taskset -c "$cores" perf record -q "${options[@]}" -e "$event" -c "$period" -o "$T/p" -- "$@" >"$T/log" 2>&1 && return
  echo "perf recorded nothing, as where another of it runs:" >&2; tail -5 "$T/log" >&2; exit 1
}
