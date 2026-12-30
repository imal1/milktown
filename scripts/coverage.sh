#!/bin/bash
# Profile first-party code only. Keep the signed release and all original
# acceptance checks independent of instrumented debug builds.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-7}"
export CARGO_TARGET_DIR="$PWD/target"
export MILKTOWN_TEST_CLIPBOARD=isolated
export MILKTOWN_PANDOC="${MILKTOWN_PANDOC:-$(command -v pandoc || true)}"
out="${BB_THREAD_STORAGE:-$PWD/target/checks}/coverage"
mkdir -p target "$out"
out="$(cd "$out" && pwd -P)"
rm -f "$out"/{rust,tests,native,native-map,web}.lcov "$out"/{lcov.info,missing.json,summary.txt}
scratch="$(mktemp -d "$PWD/target/coverage.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
python3 tools/test_coverage.py
if [[ ! -x "$MILKTOWN_PANDOC" ]]; then
    echo "Coverage requires Pandoc. Install pandoc or set MILKTOWN_PANDOC." >&2
    exit 1
fi
llvm="${RUST_LLVM_TOOLS:-$(rustc --print target-libdir)/../bin}"
if [[ ! -x "$llvm/llvm-cov" || ! -x "$llvm/llvm-profdata" ]]; then
    echo "Install the pinned tools with rustup component add llvm-tools-preview" >&2
    exit 1
fi
if [[ "${1:-}" != --existing ]]; then
    bash scripts/build.sh --zip
fi
python3 tools/identity.py check
debug="$CARGO_TARGET_DIR/aarch64-apple-darwin/debug"
web="$scratch/web"
mkdir -p "$web/counts"
cp tools/coverage/{package.json,package-lock.json,web.cjs} "$web/"
npm ci --prefix "$web" --ignore-scripts --no-audit --no-fund
node "$web/web.cjs" instrument "$web"

# Build the native line map without MILKTOWN_NATIVE_COVERAGE. Clang also
# counts preprocessor directives inside methods when the test hook is enabled.
xcrun clang -arch arm64 -mmacosx-version-min=12.0 -Werror=unguarded-availability \
    -fobjc-arc -fblocks -Os -fvisibility=hidden -fprofile-instr-generate -fcoverage-mapping \
    -c native/mac.m -o "$scratch/native-map.o"
"$llvm/llvm-cov" export --empty-profile -format=lcov "$scratch/native-map.o" >"$out/native-map.lcov"

run_suites() {
    export BB_THREAD_STORAGE="$scratch/$1"
    mkdir -p "$BB_THREAD_STORAGE/raw"
    export LLVM_PROFILE_FILE="$BB_THREAD_STORAGE/raw/%m-%p.profraw"
    bash scripts/test.sh --existing
    BB_THREAD_STORAGE="$BB_THREAD_STORAGE/instrumented" python3 tools/smoke.py --instrumented
    bash scripts/capture.sh
    export MILKTOWN_HOME="$BB_THREAD_STORAGE/home"
    export MILKTOWN_RESOURCES="$PWD/dist/Milktown.app/Contents/Resources"
    "$debug/examples/bench" "$BB_THREAD_STORAGE/bench.json" 1250
    "$debug/examples/scaling" "$BB_THREAD_STORAGE/scaling.json"
}

export_lcov() {
    local tool="$1" profile="$2" dest="$3"
    shift 3
    (( $# > 0 ))
    : >"$dest"
    local binary
    for binary in "$@"; do
        [[ -x "$binary" ]]
        "$tool" export -format=lcov -instr-profile="$profile" "$binary" >>"$dest"
    done
}

# rustc and Apple Clang may ship incompatible LLVM profile runtimes.
# Instrument one at a time and merge by source line, never by binary format.
(
    unset MILKTOWN_NATIVE_COVERAGE
    export RUSTC_WORKSPACE_WRAPPER="$scratch/rustc-profile"
    cat >"$RUSTC_WORKSPACE_WRAPPER" <<'WRAPPER'
#!/bin/bash
if [[ " $* " == *" --crate-name build_script_build "* ]]; then exec "$@"; fi
exec "$@" -C instrument-coverage
WRAPPER
    chmod +x "$RUSTC_WORKSPACE_WRAPPER"
    run_suites rust
    cargo test --locked --no-run --message-format=json >"$scratch/artifacts.jsonl"
    python3 - "$scratch/artifacts.jsonl" >"$scratch/tests" <<'PY'
import json, sys
for row in map(json.loads, open(sys.argv[1])):
    if row.get("executable") and row["profile"]["test"]:
        print(row["executable"])
PY
    # Export each executed binary separately: passing multiple -object flags to
    # one llvm-cov export call drops positive counts for later objects.
    objects=()
    while IFS= read -r binary; do objects+=("$binary"); done <"$scratch/tests"
    for example in catalog lifecycle offline capture bench scaling; do
        objects+=("$debug/examples/$example")
    done
    "$llvm/llvm-profdata" merge -sparse "$BB_THREAD_STORAGE"/raw/*.profraw -o "$scratch/rust.profdata"
    "$llvm/llvm-cov" export -format=lcov -instr-profile="$scratch/rust.profdata" \
        "$debug/milktown" >"$out/rust.lcov"
    export_lcov "$llvm/llvm-cov" "$scratch/rust.profdata" "$out/tests.lcov" "${objects[@]}"
)
(
    export MILKTOWN_NATIVE_COVERAGE=1 MILKTOWN_WEB_COVERAGE="$web"
    run_suites native
    xcrun llvm-profdata merge -sparse "$BB_THREAD_STORAGE"/raw/*.profraw -o "$scratch/native.profdata"
    export_lcov "$(xcrun --find llvm-cov)" "$scratch/native.profdata" "$out/native.lcov" \
        "$debug/milktown" "$BB_THREAD_STORAGE/test_ipic" "$BB_THREAD_STORAGE/test_contacts"
)
node "$web/web.cjs" report "$web" >"$out/web.lcov"
python3 tools/identity.py check
python3 tools/coverage.py "$out" | tee "$out/summary.txt"
