#!/bin/sh
# Prints the section of a version in CHANGELOG.md, without its heading, as text for the release:
#   scripts/changelog.sh <version>   e.g. 0.5.0, or Unreleased
# Fails if there is no such section or it is empty.
set -eu
cd "$(dirname "$0")/.."
notes=$(awk -v v="$1" '/^## /{on = ($2 == v); next} on' CHANGELOG.md)
[ -n "$(printf %s "$notes" | tr -d '[:space:]')" ] || { echo "CHANGELOG.md says nothing about $1" >&2; exit 1; }
# GitHub shows every line break in a release, so wrapped lines (indented in a list) become one again.
printf '%s\n' "$notes" | sed '/./,$!d' | perl -0pe 's/\n +(?![-* ])/ /g'
