#!/bin/sh
# Builds PengTube as a PengVIn mod folder, target/PengTube; arguments go to cargo build.
set -eu
cd "$(dirname "$0")"
cargo build --release "$@"
out=target/PengTube
rm -rf "$out"
mkdir -p "$out"
cp target/release/libpengtube.so "$out/pengtube.so"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
sed "s/@VERSION@/$version/" mod/mod.toml > "$out/mod.toml"
cp mod/README.md "$out/README.md"
