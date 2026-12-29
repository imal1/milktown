#!/usr/bin/env python3
"""Deterministic source and application archives, without caches or user data."""
from pathlib import Path
import os
import sys
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
SOURCES = (
    '.cargo/config.toml', '.gitignore', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml',
    'build.rs', 'README.md', 'assets/emoji.tsv', 'assets/*.css', 'assets/*.js',
    'assets/*.md', 'assets/resources.lock', 'docs/*.md', 'examples/**/*.rs',
    'fixtures/*.md', 'fixtures/*.css', 'fixtures/subtitles/*.vtt', 'licenses/*.txt', 'native/*.m', 'native/*.inc', 'packaging/Info.plist',
    'tools/coverage/*.m', 'tools/coverage/*.cjs', 'tools/coverage/*.json',
    'scripts/*.sh', 'src/**/*.rs', 'tests/**/*.rs', 'tools/*.py', 'tools/*.rs', 'tools/*.sb', 'tools/*.swift', 'tools/*.m',
)


def archive(destination):
    paths = set()
    for pattern in SOURCES:
        matches = list(ROOT.glob(pattern))
        if not matches:
            raise SystemExit(f'Missing source {pattern}')
        paths.update(matches)
    write_archive(destination, paths, ROOT, Path('milktown'))


def write_archive(destination, paths, parent, prefix):
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as stage:
        temp = Path(stage) / 'source.zip'
        with ZipFile(temp, 'w') as output:
            for path in sorted(paths):
                if not path.is_file() or path.resolve() != path:
                    raise SystemExit(f'Unexpected source path {path}')
                entry = ZipInfo((prefix / path.relative_to(parent)).as_posix())
                entry.create_system = 3
                executable = path.suffix == '.sh' or path.parent.name == 'MacOS'
                entry.external_attr = (0o100755 if executable else 0o100644) << 16
                output.writestr(entry, path.read_bytes(), ZIP_DEFLATED, compresslevel=9)
        with ZipFile(temp, 'r') as check:
            invalid = check.testzip()
            if invalid or len(check.infolist()) != len(paths):
                raise SystemExit(f'Invalid source archive {invalid}')
        os.replace(temp, destination)
    print(f'{destination.name} includes {len(paths)} files')


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == '--app':
        app = Path(sys.argv[2]).resolve()
        files = [p for p in app.rglob('*') if p.is_file()]
        write_archive(Path(sys.argv[3]), files, app.parent, Path())
    else:
        archive(Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / 'dist/Milktown-source.zip')

