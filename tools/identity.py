#!/usr/bin/env python3
"""Bind local check results to the product inputs used by the signed bundle."""
from pathlib import Path
import hashlib
import json
import os
import plistlib
import sys

from source import ROOT

# Exclude reports, fixtures and test harnesses. Include all product source,
# linker configuration, font and script manifests, and packaging inputs.
PRODUCT = (
    '.cargo/config.toml', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml',
    'build.rs', 'assets/emoji.tsv', 'assets/*.css', 'assets/*.js',
    'assets/*.md', 'assets/resources.lock', 'licenses/*.txt', 'native/*.m',
    'native/*.inc', 'packaging/Info.plist', 'src/**/*.rs', 'scripts/build.sh',
    'tools/build_id.py', 'tools/resources.py', 'tools/glyphs.rs', 'tools/icon.swift',
    'tools/icon_compress.py', 'tools/identity.py',
)


def product_digest():
    output = hashlib.sha256()
    for path in sorted({p for glob in PRODUCT for p in ROOT.glob(glob)}):
        output.update(path.relative_to(ROOT).as_posix().encode() + b'\0')
        output.update(hashlib.sha256(path.read_bytes()).digest())
    return output.hexdigest()


def current_build(build):
    bundle = ROOT / "dist/Milktown 2.app/Contents"
    info = plistlib.loads((bundle / 'Info.plist').read_bytes())
    exe = bundle / 'MacOS/milktown2'
    return (info.get('MTSourceDigest') == build.get('sourceDigest') == product_digest()
            and build['sha256'] == hashlib.sha256(exe.read_bytes()).hexdigest()
            and build['passed'])


if __name__ == '__main__':
    if len(sys.argv) == 1:
        print(product_digest())
    elif sys.argv[1] == 'check':
        report = json.loads((ROOT / 'dist/verified.json').read_bytes())
        if not current_build(report):
            raise SystemExit('Product inputs changed. Rebuild before collecting this evidence.')
        print(report['buildId'])
    elif sys.argv[1] == 'stamp':
        path, before = Path(sys.argv[2]), sys.argv[3]
        if before != product_digest():
            raise SystemExit('Source changed while compiling. Rebuild before signing.')
        info = plistlib.loads((ROOT / 'packaging/Info.plist').read_bytes())
        info['MTSourceDigest'] = before
        path.write_bytes(plistlib.dumps(info, sort_keys=False))
        os.chmod(path, 0o644)
    else:
        raise SystemExit('Expected check or stamp')

