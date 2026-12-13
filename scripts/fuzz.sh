#!/usr/bin/env bash
# Run one fuzz target for a fixed time. Used by CI and by hand.
#
#   scripts/fuzz.sh <parser|screen> <seconds>
#
# Needs a nightly toolchain and cargo-fuzz (see fuzz/README.md). Exits
# non-zero if the fuzzer finds anything. Each input it saves is also printed
# as a GitHub Actions error annotation, base64-encoded, so a crash found in
# CI can be reproduced from the check run alone.
set -uo pipefail

target=${1:?usage: scripts/fuzz.sh <parser|screen> <seconds>}
seconds=${2:?usage: scripts/fuzz.sh <parser|screen> <seconds>}
toolchain=${FUZZ_TOOLCHAIN:-nightly}

case "$target" in
  parser) max_len=4096 ;;
  screen) max_len=2048 ;;
  *) echo "unknown fuzz target: $target" >&2; exit 2 ;;
esac

cd "$(dirname "$0")/../fuzz"
mkdir -p "corpus/$target" "artifacts/$target"

cargo "+$toolchain" fuzz run "$target" -- \
  -max_total_time="$seconds" \
  -dict=dict/terminal.dict \
  -max_len="$max_len" \
  -timeout=10 \
  -rss_limit_mb=4096 \
  -fork="$(nproc)" \
  -print_final_stats=1
status=$?

found=0
for input in "artifacts/$target"/*; do
  [ -f "$input" ] || continue
  found=$((found + 1))
  echo "::error title=fuzz $target found $(basename "$input")::base64 of the input: $(base64 -w0 "$input")"
done

if [ "$status" -ne 0 ] || [ "$found" -ne 0 ]; then
  echo "fuzz $target: FAILED (exit $status, saved inputs: $found)" >&2
  exit 1
fi
echo "fuzz $target: clean after ${seconds}s"
