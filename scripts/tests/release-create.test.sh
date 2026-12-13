#!/usr/bin/env bash
# Tests scripts/release-create.sh against a stand-in for `gh` that records
# what it was asked to do. Run by CI's "dependency gates" job.
set -euo pipefail
script="$(cd "$(dirname "$0")/.." && pwd)/release-create.sh"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/repo/docs/reports"
echo "T1 report" > "$work/repo/docs/reports/T1.md"

# The stand-in: `gh release view` answers from $work/state (none, true or
# false); every other call is appended to $work/calls.
cat > "$work/bin/gh" <<'GH'
#!/usr/bin/env bash
state=$(cat "$GH_FAKE/state")
if [ "$1 $2" = "release view" ]; then
  case "$state" in
    none) echo "release not found" >&2; exit 1 ;;
    *) echo "$state" ;;
  esac
else
  echo "$*" >> "$GH_FAKE/calls"
fi
GH
chmod +x "$work/bin/gh"

failures=0
# check <name> <tag> <state> <expected calls, one per line, or empty>
check() {
  local name=$1 tag=$2 state=$3 expected=$4 actual
  echo "$state" > "$work/state"
  : > "$work/calls"
  (cd "$work/repo" && GH_FAKE="$work" PATH="$work/bin:$PATH" TAG="$tag" "$script" > /dev/null)
  actual=$(cat "$work/calls")
  if [ "$actual" = "$expected" ]; then
    echo "ok   $name"
  else
    echo "FAIL $name"
    echo "  expected: $expected"
    echo "  actual:   $actual"
    failures=$((failures + 1))
  fi
}

check "a new milestone tag with a report uses the report" v0.1.0 none \
  "release create v0.1.0 --title BugTussle v0.1.0 --prerelease --notes-file docs/reports/T1.md"
check "a new milestone tag without a report gets generated notes" v0.2.0 none \
  "release create v0.2.0 --title BugTussle v0.2.0 --prerelease --generate-notes"
check "v1.0.0 is a full release" v1.0.0 none \
  "release create v1.0.0 --title BugTussle v1.0.0 --generate-notes"
check "a release candidate is a pre-release" v1.0.0-rc.1 none \
  "release create v1.0.0-rc.1 --title BugTussle v1.0.0-rc.1 --prerelease --generate-notes"
check "a patch tag does not borrow a milestone report" v0.1.1 none \
  "release create v0.1.1 --title BugTussle v0.1.1 --prerelease --generate-notes"
check "a draft left by a moved tag is published with the report" v0.1.0 true \
  "release edit v0.1.0 --draft=false --prerelease --notes-file docs/reports/T1.md"
check "a draft with no report is published and keeps its notes" v0.2.0 true \
  "release edit v0.2.0 --draft=false --prerelease"
check "a published release is left alone" v0.1.0 false ""

# A failure to say what state the release is in must stop the workflow.
echo "maybe" > "$work/state"
: > "$work/calls"
if (cd "$work/repo" && GH_FAKE="$work" PATH="$work/bin:$PATH" TAG=v0.1.0 "$script" > /dev/null 2>&1); then
  echo "FAIL an unexpected answer is an error"
  failures=$((failures + 1))
elif [ -s "$work/calls" ]; then
  echo "FAIL an unexpected answer changed something: $(cat "$work/calls")"
  failures=$((failures + 1))
else
  echo "ok   an unexpected answer is an error and changes nothing"
fi

# Without a tag there is nothing to release.
if (cd "$work/repo" && env -u TAG GH_FAKE="$work" PATH="$work/bin:$PATH" "$script" > /dev/null 2>&1); then
  echo "FAIL a missing TAG is an error"
  failures=$((failures + 1))
else
  echo "ok   a missing TAG is an error"
fi

exit "$failures"
