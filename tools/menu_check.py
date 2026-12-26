#!/usr/bin/env python3
"""Check the hand-mapped menu inventory. This does not test UI behavior."""
import argparse
import collections
import hashlib
import json
import plistlib
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REFERENCE = 'cb846f27152544984c52dc902809bfc7baa92b8dbf74699617e1679f21da5d31'
VERSION = ('1.14.18', '7793')


def digest(key):
    return hashlib.sha256(key.encode('utf-8')).hexdigest()[:12]


def check(reference=None):
    catalog = (ROOT / 'docs/菜单与快捷键.md').read_text()
    inventory = (ROOT / 'docs/菜单核对.md').read_text()
    menus = (ROOT / 'src/menus.rs').read_text()
    commands = (ROOT / 'src/editor/commands.rs').read_text()
    settings = (ROOT / 'src/settings.rs').read_text()
    labels = collections.Counter()
    ids = set()
    for key, name, kind, target in re.findall(
        r'^\| `([0-9a-f]{12})` \| ([^|]+) \| ([^|]+) \| `([^`]+)` \|$', inventory, re.M
    ):
        if key in ids:
            raise ValueError(f'Duplicate menu key {key}')
        ids.add(key)
        labels[kind] += 1
        if kind in ('品牌服务', '缺少'):
            ok = target == '—'
        elif kind == '入口':
            ok = f'`{target}`' in catalog and f'"{target}"' in menus + settings
        elif kind == '分组':
            ok = f'"{target}" =>' in menus or f'("{target}",' in menus
        elif kind == '动态':
            ok = f'"{target}"' in commands
        elif kind == '部分':
            ok = f'"{target}"' in commands + menus
        else:
            ok = False
        if not ok:
            raise ValueError(f'No matching route for {name} ({target}, {kind})')
    if len(ids) != 301 or hashlib.sha256('\n'.join(sorted(ids)).encode()).hexdigest() != REFERENCE:
        raise ValueError('Menu key inventory is incomplete')
    summary = {'reference': '1.14.18 (7793)', 'keys': len(ids), 'routes': labels, 'localReference': False}
    if reference:
        contents = reference / 'Contents'
        info = plistlib.loads((contents / 'Info.plist').read_bytes())
        if (info.get('CFBundleShortVersionString'), str(info.get('CFBundleVersion'))) != VERSION:
            raise ValueError('The local app must be Typora 1.14.18 (7793)')
        source = contents / 'Resources/zh-Hans.lproj/Menu.strings'
        keys = json.loads(subprocess.check_output(['plutil', '-convert', 'json', '-o', '-', str(source)]))
        if len(keys) != len(ids) or set(map(digest, keys)) != ids:
            raise ValueError('Local menu keys do not match the reference')
        summary['localReference'] = True
    return summary


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reference', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    data = json.dumps(check(args.reference), ensure_ascii=False, indent=2)
    if args.output:
        args.output.write_text(data + '\n')
    print(data)

