#!/bin/bash
# On a development Mac, run from any directory. The finished app has no build-time dependencies.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname -s)/$(uname -m)" != Darwin/arm64 ]]; then
    printf '%s\n' "Milktown 2 requires an Apple Silicon Mac." >&2
    exit 1
fi
export MACOSX_DEPLOYMENT_TARGET=12.0
export COPYFILE_DISABLE=1
export CARGO_HTTP_MULTIPLEXING=false
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-7}"
export CARGO_TARGET_DIR="$PWD/target"
# Prevent host-specific dependency paths in panic locations. Use Cargo's unit
# separator encoding so home and checkout names may contain spaces.
flags="${CARGO_ENCODED_RUSTFLAGS:-}"
if [[ -z "$flags" && -n "${RUSTFLAGS:-}" ]]; then
    read -r -a user_flags <<< "$RUSTFLAGS"
    flags="$(IFS=$'\037'; echo "${user_flags[*]}")"
fi
cargo_root="$(python3 -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).resolve())' "${CARGO_HOME:-$HOME/.cargo}")"
for arg in "--remap-path-prefix=$(pwd -P)=/milktown2" "--remap-path-prefix=$cargo_root=/cargo" "-Clink-arg=-Wl,-reproducible"; do
    flags="${flags:+$flags$'\037'}$arg"
done
export CARGO_ENCODED_RUSTFLAGS="$flags"
# rustup includes the matching Mach-O linker in the pinned compiler. Limit
# the linker choice to the application, retaining the SDK for frameworks.
ld="$(rustc --print sysroot)/lib/rustlib/aarch64-apple-darwin/bin/gcc-ld/ld64.lld"
digest="$(python3 tools/identity.py)"
cargo rustc --release --locked --target aarch64-apple-darwin --bin milktown2 -- \
    "-Clink-arg=-fuse-ld=$ld" -Clink-arg=-Wl,--icf=safe,-objc_stubs_small,-final_output,milktown2,-no_adhoc_codesign
python3 tools/resources.py --notices
if [[ ! -x target/icon || tools/icon.swift -nt target/icon ]]; then
    xcrun swiftc tools/icon.swift -o target/icon
fi
mkdir -p dist
app="$PWD/dist/Milktown 2.app"
staging="$(mktemp -d "$PWD/target/stage.XXXXXX")"
trap 'rm -rf "$staging"' EXIT
stage_app="$staging/Milktown 2.app"
resources="$stage_app/Contents/Resources"
mkdir -p "$stage_app/Contents/MacOS" "$resources/vendor"
install -m 755 target/aarch64-apple-darwin/release/milktown2 "$stage_app/Contents/MacOS/milktown2"
python3 tools/build_id.py "$staging"
python3 tools/identity.py stamp "$stage_app/Contents/Info.plist" "$digest"
install -m 644 assets/offscreen.js "$resources/offscreen.js"
for library in mermaid.js zenuml.js flow.js raphael.js sequence.js underscore.js math/tex-svg.js mathjax.bin mhchem.bin font.bin adventor.bin syntax/highlight.min.js syntax.bin notices.bin; do
    mkdir -p "$resources/vendor/$(dirname "$library")"
    install -m 644 "assets/vendor/$library" "$resources/vendor/$library"
done
mkdir -p "$resources/vendor/type"
install -m 644 assets/vendor/type/*.woff2 "$resources/vendor/type/"
target/icon "$resources/Milktown.icns"
python3 tools/icon_compress.py "$resources/Milktown.icns"
codesign --sign "${SIGN_IDENTITY:--}" --timestamp=none --force "$stage_app"
python3 tools/verify.py "$stage_app"
if [[ "${1:-}" == "--zip" ]]; then
    python3 tools/source.py --app "$stage_app" "$staging/Milktown-2-arm64.zip"
    ditto -x -k "$staging/Milktown-2-arm64.zip" "$staging/unpacked"
    python3 tools/verify.py "$staging/unpacked/Milktown 2.app"
    diff -qr "$stage_app" "$staging/unpacked/Milktown 2.app"
    python3 tools/source.py "$staging/Milktown-2-source.zip"
fi
if [[ -d "$app" ]]; then
    mv "$app" "$staging/previous.app"
fi
if ! mv "$stage_app" "$app"; then
    if [[ -d "$staging/previous.app" ]]; then
        mv "$staging/previous.app" "$app"
    fi
    exit 1
fi
python3 tools/verify.py "$app"
# The old archive comparison is no longer evidence for this build.
rm -f dist/reproduction.json
if [[ "${1:-}" == "--zip" ]]; then
    mv -f "$staging/Milktown-2-arm64.zip" dist/Milktown-2-arm64.zip
    mv -f "$staging/Milktown-2-source.zip" dist/Milktown-2-source.zip
fi
printf 'Ready    %s\n' "$app"

