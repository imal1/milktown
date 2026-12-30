#!/usr/bin/env python3
"""Merge first-party executable lines and enforce the release coverage gate."""
import json
from pathlib import Path
import re
import sys


def product_files():
    paths = {}
    for pattern in ('src/**/*.rs', 'native/**/*', 'assets/*.js'):
        for path in Path('.').glob(pattern):
            if not path.is_file():
                continue
            lines = path.read_text().splitlines()
            # A module declaration has no executable line in the LLVM map.
            if path.suffix == '.rs' and all(
                    re.fullmatch(r'(?:pub )?mod \w+;', line.strip())
                    for line in lines if line.strip()):
                continue
            paths[path] = len(lines)
    return paths


def read_lcov(report, product):
    files = {}
    counts = None
    for line in report.read_text().splitlines():
        if line.startswith('SF:'):
            source = Path(line[3:]).resolve()
            path = source.relative_to(Path.cwd()) if source.is_relative_to(Path.cwd()) else None
            counts = files.setdefault(path, {}) if path in product else None
        elif line.startswith('DA:') and counts is not None:
            number, count, *_ = line[3:].split(',')
            number, count = int(number), int(count)
            if not 1 <= number <= product[path] or count < 0:
                raise SystemExit(f'Invalid execution record at {path}:{number}')
            counts[number] = max(counts.get(number, 0), count)
    if report.name == 'native-map.lcov':
        if not any(files.values()):
            raise SystemExit('Missing native product line map')
    elif not any(any(counts.values()) for counts in files.values()):
        raise SystemExit(f'No product execution in {report.name}')
    return files


def main(directory):
    files = {}
    product = product_files()
    for language in ('rust', 'web'):
        files.update(read_lcov(directory / f'{language}.lcov', product))
    # The map comes from a build without the test-only WKWebView hook.
    # Hits must come from real execution, never from the map's zero counts.
    native = read_lcov(directory / 'native.lcov', product)
    for path, lines in read_lcov(directory / 'native-map.lcov', product).items():
        if path in native:
            files[path] = {number: native[path].get(number, 0) for number in lines}
    for path in sorted(product):
        if not files.get(path):
            raise SystemExit(f'Missing coverage for {path}')
    # Unit-test binaries also contain #[cfg(test)] code. Keep the app's
    # executable line map and only add hits to positions in that map.
    for path, hits in read_lcov(directory / 'tests.lcov', product).items():
        for number, count in hits.items():
            if number in files[path]:
                files[path][number] = max(files[path][number], count)
    missing = {}
    with (directory / 'lcov.info').open('w') as output:
        for path, counts in sorted(files.items()):
            print(f'SF:{path}', file=output)
            for number, count in sorted(counts.items()):
                print(f'DA:{number},{count}', file=output)
                if count == 0:
                    missing.setdefault(str(path), []).append(number)
            print(f'LF:{len(counts)}', file=output)
            print(f'LH:{sum(n > 0 for n in counts.values())}', file=output)
            print('end_of_record', file=output)
    (directory / 'missing.json').write_text(json.dumps(missing, indent=2) + '\n')
    modules = [Path('src/editor/plain_compare'), Path('src/layout/compare')]
    compare = {path: counts for path, counts in files.items()
               if any(path == root.with_suffix('.rs') or path.is_relative_to(root)
                      for root in modules)}
    passed = True
    for group, data in [('product', files), ('plain_compare', compare)]:
        total = sum(map(len, data.values()))
        if not total:
            raise SystemExit(f'No executable lines for {group}')
        covered = sum(n > 0 for counts in data.values() for n in counts.values())
        ok = covered * 100 >= total * 98
        status = 'PASS' if ok else 'FAIL'
        print(f'{status} {group}: {covered}/{total} ({100 * covered / total:.4f}%), required >= 98%')
        passed = passed and ok
    return 0 if passed else 1


if __name__ == '__main__':
    sys.exit(main(Path(sys.argv[1])))
