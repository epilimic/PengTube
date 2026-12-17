#!/bin/sh
# Builds PengTube as a PengVIn mod folder, target/PengTube; arguments go to cargo build.
set -eu
cd "$(dirname "$0")"
cargo build --release "$@"
out=target/PengTube
rm -rf "$out"
mkdir -p "$out"
cp target/release/libpengtube.so "$out/pengtube.so"
cp mod.toml README.md "$out/"
