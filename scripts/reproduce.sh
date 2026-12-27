#!/bin/bash
# Verify the release from just its source ZIP, using only dependency caches.
set -euo pipefail
cd "$(dirname "$0")/.."
base="$(pwd -P)"
if [[ "${SIGN_IDENTITY:--}" != "-" ]]; then
    printf '%s\n' 'Reproduction checks require the local ad hoc identity.' >&2
    exit 1
fi
if [[ "${1:-}" != --existing ]]; then
    bash scripts/build.sh --zip
fi
out="${BB_THREAD_STORAGE:-$base/target/checks}"
mkdir -p "$out"
out="$(cd "$out" && pwd -P)"
scratch="$(mktemp -d "$base/target/reproduce.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
ditto -x -k "$base/dist/Milktown-source.zip" "$scratch"
(
    cd "$scratch/milktown"
    mkdir -p target/downloads
    cp "$base"/target/downloads/* target/downloads/
    export CARGO_NET_OFFLINE=true
    export BB_THREAD_STORAGE="$scratch/checks"
    bash scripts/build.sh --zip
    diff -qr "$base/dist/Milktown.app" "dist/Milktown.app"
    cmp "$base/dist/Milktown-arm64.zip" dist/Milktown-arm64.zip
    cmp "$base/dist/Milktown-source.zip" dist/Milktown-source.zip
)
python3 - "$out" "$scratch/milktown" <<'PY'
import hashlib, json, sys
from pathlib import Path
root = Path.cwd()
rebuilt = Path(sys.argv[2])
def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
artifacts = {}
for name in ['Milktown-arm64.zip', 'Milktown-source.zip', 'Milktown.app/Contents/MacOS/milktown']:
    artifacts[name] = {
        'original': digest(root / 'dist' / name),
        'rebuilt': digest(rebuilt / 'dist' / name),
    }
report = json.dumps({'passed': True, 'files': artifacts}, indent=2) + '\n'
for path in [root / 'dist', Path(sys.argv[1])]:
    (path / 'reproduction.json').write_text(report)
print('Clean release matches the signed application and both archives.')
PY

