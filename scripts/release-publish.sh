#!/bin/zsh
# The last step of a release: put what this Mac built on a GitHub Release
# and publish it. No build on GitHub is waited for. Refuses unless
# release-check.sh passed on the tag's own commit and both images in dist/
# are notarized, stapled and newer than that commit. Everything goes up to
# a draft, each file is held to the checksum GitHub has for it, and only
# then is the draft made public.
#
#   scripts/release-publish.sh 0.1.6
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/bin:$PATH"
REPO="${TOKI_REPO:-alkaline-software/toki}"
v="${1:?version, e.g. 0.1.6}"
fail() { print -u2 "release-publish: $1"; exit 1; }
# What the release must hold.
need=(Toki-mac-arm64.dmg Toki-mac-x64.dmg)

sha=$(git rev-parse "v$v^{commit}" 2>/dev/null) || fail "there is no tag v$v here"
[[ "$(git ls-remote origin "refs/tags/v$v^{}" | cut -f1)" == "$sha" ]] || fail "v$v on GitHub is not the commit it is here, or was not pushed"
[[ "$(cat target/release-checked 2>/dev/null)" == "$sha" ]] || fail "release-check.sh has not passed on the commit v$v points at"
running=$(gh run list --repo "$REPO" --workflow release --branch "v$v" --json status -q '[.[]|select(.status!="completed")]|length')
[[ "$running" == 0 ]] || fail "a release workflow for v$v is running and would write over this; cancel it or let it end"

for f in $need; do [[ -f dist/$f ]] || fail "dist/$f is missing (docs/release.md, step 5)"; done
for img in dist/*-mac-*.dmg; do
  spctl -a -t open --context context:primary-signature -v "$img" 2>&1 | grep -q "Notarized Developer ID" || fail "$img is not notarized"
  xcrun stapler validate "$img" > /dev/null || fail "$img has no stapled ticket"
  # Built before the tag's commit was made: an image of other code.
  (( $(stat -f %m "$img") >= $(git log -1 --format=%ct "v$v") )) || fail "$img is older than the commit v$v points at; rebuild it"
done

state=$(gh release view "v$v" --repo "$REPO" --json isDraft -q .isDraft 2>/dev/null || true)
[[ "$state" == false ]] && fail "v$v is published already"
if [[ -z "$state" ]]; then
  notes=$(mktemp); scripts/release-notes.sh "$v" > "$notes"
  gh release create "v$v" --repo "$REPO" --verify-tag --draft --title "Toki v$v" --notes-file "$notes" > /dev/null
  rm -f "$notes"
fi
# Those and nothing else dist/ holds, such as what the signing read.
files=(dist/${^need})
gh release upload "v$v" $files --clobber --repo "$REPO"

# GitHub's own checksum of each file against the one here.
held=$(gh release view "v$v" --repo "$REPO" --json assets -q '.assets[]|"\(.name) \(.digest)"')
for f in $files; do
  print -r -- "$held" | grep -qxF "${f:t} sha256:$(shasum -a 256 "$f" | cut -d' ' -f1)" || fail "${f:t} on the release is not the one in dist/"
done
gh release edit "v$v" --draft=false --latest --repo "$REPO" > /dev/null
print "release-publish: v$v is published with notarized Mac images"
gh release view "v$v" --repo "$REPO" --json url,isDraft -q '"\(.url) draft=\(.isDraft)"'
