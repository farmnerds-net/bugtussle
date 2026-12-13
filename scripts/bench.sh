#!/usr/bin/env bash
# Instruction-count benchmarks: the performance check CI gates on.
#
# Timings on shared CI runners are too noisy to gate on, so this counts
# instructions with callgrind instead. The same binary and input give the
# same count on every run, to the instruction.
#
#   scripts/bench.sh measure [--dir <checkout>] <out.tsv>
#       Build bench-ir in release mode and count instructions for every
#       workload. Each line of <out.tsv> is: name, instructions, input bytes.
#       With --dir, measure another checkout of this repo (CI uses it for the
#       base commit). A checkout from before the benchmarks existed gives an
#       empty file.
#
#   scripts/bench.sh compare <base.tsv> <head.tsv> [<accepted.txt>]
#       Print head next to base. Exit 1 if any workload needs more than
#       BENCH_MAX_REGRESSION_PERCENT (default 5) more instructions than at
#       base, or has disappeared, unless its name is listed in
#       <accepted.txt>, one per line.
#
#   scripts/bench.sh accepted <base-rev> <head-rev>
#       Print the workloads whose regression the change accepts: each
#       "bench-accept: <name>" on a line the change adds to
#       docs/DECISIONS.md, next to the reason.
#
# Needs valgrind. On Debian or Ubuntu: sudo apt-get install valgrind
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
limit=${BENCH_MAX_REGRESSION_PERCENT:-5}

usage() {
  sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
  exit 2
}

measure() {
  local dir=$here
  if [ "${1:-}" = "--dir" ]; then
    dir=$(cd "$2" && pwd)
    shift 2
  fi
  [ $# -eq 1 ] || usage
  local out=$1

  if [ ! -f "$dir/crates/bugtussle-harness/src/bin/bench-ir.rs" ]; then
    echo "bench: $dir has no benchmarks; nothing to compare against" >&2
    : >"$out"
    return 0
  fi
  if ! command -v valgrind >/dev/null; then
    echo "bench: valgrind is not installed (sudo apt-get install valgrind)" >&2
    return 1
  fi

  (cd "$dir" && cargo build --release --locked -p bugtussle-harness --bin bench-ir) >&2
  local bin=$dir/target/release/bench-ir
  local tmp
  tmp=$(mktemp -d)

  count() {
    # The instruction count is the first number on callgrind's totals line.
    valgrind -q --tool=callgrind --cache-sim=no \
      --callgrind-out-file="$tmp/out" "$bin" "$1" "$2" >&2
    awk '/^totals:/ { print $2 }' "$tmp/out"
  }

  : >"$tmp/result"
  local name bytes about run dry
  while IFS=$'\t' read -r name bytes about; do
    run=$(count run "$name")
    dry=$(count dry "$name")
    if [ -z "$run" ] || [ -z "$dry" ] || [ "$run" -le "$dry" ]; then
      echo "bench: bad counts for $name (run=$run dry=$dry)" >&2
      rm -rf "$tmp"
      return 1
    fi
    printf '%s\t%s\t%s\n' "$name" "$((run - dry))" "$bytes" >>"$tmp/result"
    printf 'bench: %-24s %12s instructions\n' "$name" "$((run - dry))" >&2
  done < <("$bin" list)

  if [ ! -s "$tmp/result" ]; then
    echo "bench: bench-ir listed no workloads" >&2
    rm -rf "$tmp"
    return 1
  fi
  mv "$tmp/result" "$out"
  rm -rf "$tmp"
}

compare() {
  [ $# -eq 2 ] || [ $# -eq 3 ] || usage
  local base=$1 head=$2 accepted=${3:-/dev/null}
  local table status=0

  # Each line is tagged with the file it came from, so an empty file, or the
  # same file given twice, cannot be mistaken for another.
  table=$({
    sed 's/^/A\t/' "$accepted"
    sed 's/^/B\t/' "$base"
    sed 's/^/H\t/' "$head"
  } | awk -F'\t' -v limit="$limit" '
    function commas(n,    s) {
      s = sprintf("%d", n)
      while (s ~ /[0-9][0-9][0-9][0-9]/) sub(/[0-9][0-9][0-9]($|,)/, ",&", s)
      return s
    }
    $1 == "A" { if ($2 != "") accepted[$2] = 1; next }
    $1 == "B" { base[$2] = $3; order_base[++nb] = $2; next }
    {
      name = $2; ir = $3; bytes = $4
      seen[name] = 1
      per = (bytes > 0) ? sprintf("%.1f", ir / bytes) : "-"
      if (!(name in base)) {
        printf "%-24s %15s %15s %8s %9s  new\n", name, "-", commas(ir), "-", per
        next
      }
      change = (ir - base[name]) * 100 / base[name]
      verdict = "ok"
      if (change > limit) verdict = (name in accepted) ? "accepted" : "REGRESSED"
      else if (change < -limit) verdict = "improved"
      printf "%-24s %15s %15s %+7.2f%% %9s  %s\n", name, commas(base[name]), commas(ir), change, per, verdict
    }
    END {
      for (i = 1; i <= nb; i++) {
        name = order_base[i]
        if (!(name in seen)) {
          verdict = (name in accepted) ? "accepted" : "REMOVED"
          printf "%-24s %15s %15s %8s %9s  %s\n", name, commas(base[name]), "-", "-", "-", verdict
        }
      }
    }
  ')

  local header
  header=$(printf '%-24s %15s %15s %8s %9s  %s' workload "base Ir" "head Ir" change "Ir/byte" verdict)
  printf '%s\n%s\n' "$header" "$table"

  local bad
  bad=$(printf '%s\n' "$table" | awk '$NF == "REGRESSED" || $NF == "REMOVED" { print $1 }')
  if [ -n "$bad" ]; then
    status=1
    echo
    echo "bench: over the ${limit}% limit, or removed: $(echo $bad)"
    echo "bench: fix it, or accept it by adding a line with the reason and"
    echo "bench:   bench-accept: <workload>"
    echo "bench: to docs/DECISIONS.md in the same change."
  fi

  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    # Check-run annotations are the one part of a run that can be read
    # without the Actions API, so the whole table goes into one.
    local escaped
    escaped=$(printf '%s\n%s' "$header" "$table" | sed 's/%/%25/g' | awk '{ printf "%s%%0A", $0 }')
    echo "::notice title=instruction counts::$escaped"
    local name
    for name in $bad; do
      echo "::error title=benchmark regression::$name needs more than ${limit}% more instructions than at the base commit, or was removed"
    done
  fi
  return "$status"
}

accepted() {
  [ $# -eq 2 ] || usage
  git -C "$here" diff "$1" "$2" -- docs/DECISIONS.md \
    | grep '^+' | grep -v '^+++' \
    | grep -oE 'bench-accept: *[a-z0-9_/]+' | sed 's/bench-accept: *//' | sort -u || true
}

cmd=${1:-}
[ $# -gt 0 ] && shift
case "$cmd" in
  measure) measure "$@" ;;
  compare) compare "$@" ;;
  accepted) accepted "$@" ;;
  *) usage ;;
esac
