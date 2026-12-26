#!/bin/bash
# Benchmark the editor with the same product sources and assets as the app.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-7}"
export CARGO_TARGET_DIR="$PWD/target"
export MILKTOWN_RESOURCES="$PWD/dist/Milktown 2.app/Contents/Resources"
export MILKTOWN_TEST_CLIPBOARD=isolated
out="${BB_THREAD_STORAGE:-$PWD/target/checks}"
mkdir -p "$out" target
scratch="$(mktemp -d "$PWD/target/benchmark.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
export MILKTOWN_HOME="$scratch/home"
rm -f "$out/benchmark-id"
identity="$(python3 tools/identity.py check)"
cargo build --locked --release --example bench --example scaling
examples="$CARGO_TARGET_DIR/aarch64-apple-darwin/release/examples"
"$examples/bench" "$out/bench.json" 1250
"$examples/scaling" "$out/scaling.json"
[[ "$identity" == "$(python3 tools/identity.py check)" ]]
printf '%s\n' "$identity" >"$out/benchmark-id"

