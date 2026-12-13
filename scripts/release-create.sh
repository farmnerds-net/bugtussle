#!/usr/bin/env bash
# Makes sure the GitHub release for the tag in $TAG exists and is published.
# Run by the Release workflow before the builds are attached.
#
# - No release yet: create one. v0.x tags and tags with a suffix are
#   pre-releases. A milestone tag v0.<n>.0 uses docs/reports/T<n>.md as its
#   notes when the report exists at the tag; otherwise GitHub writes them.
# - A draft: publish it. GitHub turns a release into a draft when its tag is
#   deleted, so this is what a moved tag leaves behind (it happened with
#   v0.0.0 on 2026-12-13, and the release stayed a draft until published by
#   hand). Its notes described the old commit, so the report replaces them
#   when there is one.
# - Already published: left alone, title and notes included. Only the builds
#   are replaced, by the jobs that follow.
set -euo pipefail
: "${TAG:?set TAG to the tag being released}"

flags=()
case "$TAG" in v0.* | *-*) flags+=(--prerelease) ;; esac

notes=()
report="docs/reports/T$(echo "$TAG" | sed -nE 's/^v0\.([0-9]+)\.0$/\1/p').md"
if [ -f "$report" ]; then notes=(--notes-file "$report"); fi

draft=$(gh release view "$TAG" --json isDraft --jq .isDraft 2>/dev/null || echo none)
case "$draft" in
  none)
    if [ ${#notes[@]} -eq 0 ]; then notes=(--generate-notes); fi
    gh release create "$TAG" --title "BugTussle $TAG" "${flags[@]}" "${notes[@]}"
    ;;
  true)
    gh release edit "$TAG" --draft=false "${flags[@]}" "${notes[@]}"
    ;;
  false)
    echo "release $TAG exists and is published; leaving its title and notes alone"
    ;;
  *)
    echo "unexpected answer about release $TAG: $draft" >&2
    exit 1
    ;;
esac
