#!/bin/sh
# Builds hanko and packs it for a release:
#   scripts/package.sh <target>   e.g. aarch64-apple-darwin, x86_64-apple-darwin
# Result: target/dist/hanko-<version>-<target>.tar.gz
set -eu
cd "$(dirname "$0")/.."
target=$1
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
bun run tauri build --target "$target"
mkdir -p target/dist
# No Finder metadata (`._hanko`) in the archive.
COPYFILE_DISABLE=1 tar -czf "target/dist/hanko-$version-$target.tar.gz" \
  -C "$PWD/target/$target/release" hanko -C "$PWD" LICENSE README.md
shasum -a 256 "target/dist/hanko-$version-$target.tar.gz"
