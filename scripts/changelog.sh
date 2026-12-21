#!/usr/bin/env bash
# Renders the release being cut with git-cliff (config: cliff.toml).
#
#   scripts/changelog.sh               regenerate CHANGELOG.md with it (the version-bump PR)
#   scripts/changelog.sh --notes FILE  write the GitHub Release notes (release.yml)
#
# Both modes first refuse a release that carries a breaking commit without the
# bump VERSIONING.md asks for: the next minor in 0.x, the next major from 1.0.
set -euo pipefail
if [ "${1:-}" = "--notes" ]; then
	[ -n "${2:-}" ] || { echo "usage: $0 --notes FILE" >&2; exit 2; }
	# Resolve before the cd below, so a relative FILE stays relative to the caller.
	notes="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
fi
cd "$(dirname "$0")/.."

# The root devDependency, so bun.lock pins its integrity (run `bun install` first).
cliff() { ./node_modules/.bin/git-cliff "$@"; }

version="$(bun -p "require('./packages/client/package.json').version")"
tag="v$version"
# Same tags cliff.toml's tag_pattern counts: plain vX.Y.Z, no pre-release suffix.
previous="$(git tag --merged HEAD --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | head -n 1 || true)"
previous="${previous:-v0.0.0}"

breaking="$(cliff --unreleased --context |
	bun -e 'const r = JSON.parse(await Bun.stdin.text()); console.log((r[0]?.commits ?? []).filter((c) => c.conventional && c.breaking).map((c) => `  ${c.message}`).join("\n"))')"
# cliff.toml drops a subject without a type: say so rather than lose it silently.
range="HEAD"
[ "$previous" = v0.0.0 ] || range="$previous..HEAD"
unconventional="$(git log --format='  %s' "$range" | grep -vE '^  [a-z]+(\([^)]*\))?!?: ' || true)"
if [ -n "$unconventional" ]; then
	echo "warning: not in the changelog (no conventional type):" >&2
	echo "$unconventional" >&2
fi
# The part of the version a breaking change must move: major.minor in 0.x, major after.
line() { case "$1" in v0.*) echo "${1%.*}" ;; *) echo "${1%%.*}" ;; esac; }
if [ -n "$breaking" ] && [ "$(line "$previous")" = "$(line "$tag")" ]; then
	echo "error: breaking commits since $previous, but $tag does not bump the version they need:" >&2
	echo "$breaking" >&2
	echo "see VERSIONING.md" >&2
	exit 1
fi
# A breaking release needs host steps: at least one ### entry under its UPGRADE.md heading.
# A pre-release (1.0.0-rc.1) belongs to the minor it previews (1.0).
minor="${tag#v}"
minor="${minor%%-*}"
minor="${minor%.*}"
if [ -n "$breaking" ] && ! awk -v want="→ $minor" '
	/^## / { inside = index($0, want) > 0 && substr($0, length($0) - length(want) + 1) == want; next }
	inside && /^### / { found = 1 }
	END { exit !found }' UPGRADE.md; then
	echo "error: breaking commits since $previous, but UPGRADE.md has no entry under '## … → $minor':" >&2
	echo "$breaking" >&2
	exit 1
fi

if [ "${1:-}" = "--notes" ]; then
	# The release title already names the version: drop the heading line.
	cliff --unreleased --tag "$tag" --strip all | sed '1{/^## /d;}' | sed '/./,$!d' > "$notes"
	exit 0
fi

# The whole file is a function of git history + cliff.toml: regenerate, never patch
# it. Safe to rerun when more PRs merge before the bump does.
cliff --tag "$tag" | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}' > CHANGELOG.md
echo "CHANGELOG.md: regenerated with $version (since $previous)"
