#!/usr/bin/env bash
# Dependency gates from the spec, run in CI on every commit.
#
# 1. Core purity (working rule 10): every crate in bugtussle-core's normal and
#    build dependency tree must be listed in
#    crates/bugtussle-core/allowed-deps.txt. All targets are walked, so a
#    Windows-only or macOS-only dependency cannot slip past a Linux CI job.
# 2. No window before correctness (milestone order): until the T2 gate report
#    docs/reports/T2.md exists, no windowing or GPU crate may appear anywhere
#    in the workspace's dependency graph.
set -euo pipefail
cd "$(dirname "$0")/.."

fail=0

allow=crates/bugtussle-core/allowed-deps.txt
allowed=$(grep -v '^[[:space:]]*#' "$allow" | sed 's/[[:space:]]//g' | grep -v '^$' | sort -u)
actual=$(cargo tree --locked -p bugtussle-core -e normal,build --target all --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u)

extra=$(comm -23 <(echo "$actual") <(echo "$allowed"))
if [ -n "$extra" ]; then
  echo "FAIL core purity: bugtussle-core depends on crates not in $allow:"
  echo "$extra" | sed 's/^/  /'
  fail=1
else
  echo "ok   core purity: $(echo "$actual" | wc -l | tr -d ' ') crate(s), all allowed"
fi

unused=$(comm -13 <(echo "$actual") <(echo "$allowed"))
if [ -n "$unused" ]; then
  echo "FAIL core purity: $allow lists crates the core no longer uses:"
  echo "$unused" | sed 's/^/  /'
  fail=1
fi

if [ ! -f docs/reports/T2.md ]; then
  window='^(winit|wgpu|wgpu-core|wgpu-hal|glutin|softbuffer|raw-window-handle|sdl2|glfw|minifb|pixels)$'
  found=$(cargo tree --locked --workspace -e all --target all --prefix none --format '{p}' \
    | awk '{print $1}' | sort -u | grep -E "$window" || true)
  if [ -n "$found" ]; then
    echo "FAIL no-window gate: windowing/GPU crates present before the T2 gate passed:"
    echo "$found" | sed 's/^/  /'
    fail=1
  else
    echo "ok   no-window gate: no windowing or GPU crate in the workspace"
  fi
else
  echo "skip no-window gate: docs/reports/T2.md exists"
fi

exit "$fail"
