#!/bin/bash
# Run the same release, GPUI, AppKit, offline export and PDF checks locally.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-7}"
export CARGO_TARGET_DIR="$PWD/target"
export BB_THREAD_STORAGE="${BB_THREAD_STORAGE:-$PWD/target/checks}"
mkdir -p "$BB_THREAD_STORAGE"
out="$(cd "$BB_THREAD_STORAGE" && pwd -P)"
export BB_THREAD_STORAGE="$out"
scratch="$(mktemp -d "$PWD/target/check.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
export MILKTOWN_HOME="$scratch/home"
export MILKTOWN_TEST_CLIPBOARD=isolated
export MILKTOWN_RESOURCES="$PWD/dist/Milktown.app/Contents/Resources"
if [[ "${1:-}" == --existing ]]; then
    python3 tools/verify.py
else
    bash scripts/build.sh --zip
fi
if [[ -z "${MILKTOWN_PANDOC:-}" ]] && command -v pandoc >/dev/null; then
    export MILKTOWN_PANDOC="$(command -v pandoc)"
fi
if [[ -n "${MILKTOWN_PANDOC:-}" ]]; then
    "$MILKTOWN_PANDOC" --version >"$out/pandoc-version.txt"
else
    unset MILKTOWN_PANDOC
    echo "Pandoc is optional. Its import and export tests will be marked skipped."
fi
export MILKTOWN_CLIP="$scratch/diagnostic.mp4"
native_flags=(-fobjc-arc -arch arm64 -mmacosx-version-min=12.0 -Werror=unguarded-availability)
if [[ "${MILKTOWN_NATIVE_COVERAGE:-}" == 1 ]]; then
    native_flags+=(-fprofile-instr-generate -fcoverage-mapping)
fi
xcrun clang "${native_flags[@]}" \
    -framework AppKit tools/test_ipic.m -o "$scratch/test_ipic"
"$scratch/test_ipic" "$scratch" >"$out/ipic.json"
xcrun clang "${native_flags[@]}" \
    -framework AppKit -framework Contacts -framework ContactsUI tools/test_contacts.m -o "$scratch/test_contacts"
/usr/bin/sandbox-exec -f tools/offline.sb "$scratch/test_contacts" >"$out/contacts.json"
if [[ "${MILKTOWN_NATIVE_COVERAGE:-}" == 1 ]]; then
    cp "$scratch/test_ipic" "$scratch/test_contacts" "$out/"
fi
xcrun swiftc tools/test_clip.swift -o "$scratch/test_clip"
xcrun swiftc tools/pdf_check.swift -o "$scratch/pdf_check"
"$scratch/test_clip" "$MILKTOWN_CLIP"
rustfmt --edition 2024 --check tools/glyphs.rs
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo build --locked --examples
target/aarch64-apple-darwin/debug/examples/catalog --check
if [[ -n "${MILKTOWN_REFERENCE:-}" ]]; then
    python3 tools/menu_check.py --reference "$MILKTOWN_REFERENCE" --output "$out/menu-inventory.json"
else
    python3 tools/menu_check.py --output "$out/menu-inventory.json"
fi
cargo test --locked 2>&1 | tee "$out/tests.log"
python3 tools/smoke.py
python3 tools/lifecycle.py
/usr/bin/sandbox-exec -f tools/offline.sb target/aarch64-apple-darwin/debug/examples/offline "$out/offline" >"$out/offline.log" 2>&1 || {
    tail -n 24 "$out/offline.log"
    exit 1
}
"$scratch/pdf_check" "$out/offline/test-pdf.pdf"
python3 tools/reports.py

