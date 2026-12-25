#!/bin/sh
# Sets the version everywhere and gives the "Unreleased" section of CHANGELOG.md its number and date:
#   scripts/bump.sh <version>   e.g. 0.5.0
# Commits nothing.
set -eu
cd "$(dirname "$0")/.."
new=$1
echo "$new" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' || { echo "not a version: $new" >&2; exit 1; }
old=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
[ "$old" != "$new" ] && [ "$(printf '%s\n%s\n' "$old" "$new" | sort -V | tail -1)" = "$new" ] || { echo "$new is not newer than $old" >&2; exit 1; }
# Checked first, so that a failure leaves every file as it was.
scripts/changelog.sh Unreleased > /dev/null
for f in package.json src-tauri/tauri.conf.json; do
  [ "$(grep -c "\"version\": \"$old\"" "$f")" = 1 ] || { echo "$f does not have version $old exactly once" >&2; exit 1; }
done

OLD=$old NEW=$new perl -pi -e 's/^version = "\Q$ENV{OLD}\E"$/version = "$ENV{NEW}"/' Cargo.toml
OLD=$old NEW=$new perl -pi -e 's/"version": "\Q$ENV{OLD}\E"/"version": "$ENV{NEW}"/' package.json src-tauri/tauri.conf.json
NEW=$new DATE=$(date +%F) perl -pi -e 's/^## Unreleased$/## Unreleased\n\n## $ENV{NEW} – $ENV{DATE}/' CHANGELOG.md
# Only the workspace's own crates, not the dependencies.
cargo update --workspace --offline --quiet
echo "$old → $new"
