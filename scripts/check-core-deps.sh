#!/usr/bin/env bash
# Fails if bugtussle-core pulls in window, GPU, font, async-runtime or
# platform crates, directly or transitively. Runs on Linux and Windows CI.
set -euo pipefail

deny='^(winit|wgpu.*|glutin|glow|raw-window-handle|softbuffer|metal|ash|d3d12|naga|windows|windows-sys|winapi|objc2?|cocoa|core-foundation|core-graphics|core-text|x11.*|xcb|wayland-.*|smithay-.*|font-kit|fontdue|swash|cosmic-text|ab_glyph|freetype.*|harfbuzz.*|rustybuzz|tokio|async-std|mio|nix|libc|portable-pty|conpty)$'

deps=$(cargo tree -p bugtussle-core -e normal,build --target all --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | grep -v '^bugtussle-core$' || true)

bad=$(printf '%s\n' "$deps" | grep -E "$deny" || true)
if [ -n "$bad" ]; then
  echo "bugtussle-core depends on forbidden crates:" >&2
  printf '  %s\n' $bad >&2
  exit 1
fi
echo "bugtussle-core dependencies OK ($(printf '%s\n' "$deps" | grep -c . || true) external crates)"
