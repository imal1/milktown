#!/usr/bin/env python3
"""Fail the release build on the complete signed bundle or either language threshold."""
import hashlib
import json
import os
import pathlib
import plistlib
import re
import subprocess
import sys
from identity import product_digest

root=pathlib.Path(__file__).resolve().parents[1]
bundle=pathlib.Path(sys.argv[1] if len(sys.argv)>1 else root / 'dist' / 'Milktown.app').absolute()
exe=bundle/'Contents/MacOS/milktown'
limit=10_000_000

def capture(*args):
    return subprocess.check_output(args,text=True).strip()

def count_code(path):
    data=path.read_bytes()
    lines=data.decode('utf-8').splitlines()
    block=False
    count=0
    for line in lines:
        s=line.lstrip()
        if path.suffix in ('.sh','.py'):
            if s and not s.startswith('#'):
                count+=1
            continue
        while block or s.startswith('/*'):
            if '*/' not in s:
                s='';block=True
                break
            s=s.split('*/',1)[1].lstrip()
            block=False
        if s and not s.startswith('//'):
            count+=1
    return {'path':str(path.relative_to(root)), 'bytes':len(data), 'sloc':count, 'rust':path.suffix=='.rs'}

def language(paths):
    rows=[count_code(path) for path in sorted(set(paths)) if path.is_file()]
    result={'files':rows}
    for metric in ('bytes','sloc'):
        total=sum(f[metric] for f in rows)
        rust=sum(f[metric] for f in rows if f['rust'])
        result[metric]={'total':total,'rust':rust,'percent':round(100*rust/total,3),'passed':rust*5>total*3}
    return result

def components(path):
    return [{'name':p.name,'children':components(p)} if p.is_dir() else {'name':p.name,'value':p.stat().st_size}
            for p in sorted(path.iterdir())]

app_source=[*root.glob('src/**/*.rs'),*root.glob('native/*'),*root.glob('assets/*.js'),*root.glob('assets/*.css')]
product=language(app_source)
broad=language(app_source+[root/'build.rs',*root.glob('scripts/*.sh'),*root.glob('tools/*.swift'),*root.glob('tools/*.m'),*root.glob('tools/*.py'),*root.glob('tools/*.rs')])
files=[p for p in bundle.rglob('*') if p.is_file()]
if any(p.is_symlink() for p in bundle.rglob('*')):
    raise SystemExit("Unexpected symbolic link in bundle")
subprocess.run(['codesign','--verify','--deep','--strict','--verbose=2',str(bundle)],check=True)
subprocess.run(['plutil','-lint',str(bundle/'Contents/Info.plist')],check=True)
arch=capture('lipo','-archs',str(exe))
build=capture('xcrun','vtool','-show-build',str(exe))
min_os=re.search(r'\bminos\s+([\d.]+)',build).group(1)
size=sum(p.stat().st_size for p in files)
plist=plistlib.loads((bundle/'Contents/Info.plist').read_bytes())
libraries=[line.strip().split(' (compatibility')[0] for line in capture('otool','-L',str(exe)).splitlines()[1:]]
resource_dir=bundle/'Contents/Resources'
resources={str(path.relative_to(resource_dir)):hashlib.sha256(path.read_bytes()).hexdigest()
           for path in files if path.is_relative_to(resource_dir)}
def from_assets():
    for item,digest in resources.items():
        if item=='Milktown.icns':
            continue
        source=root/'assets'/item
        if not source.is_file() or not source.stat().st_size or hashlib.sha256(source.read_bytes()).hexdigest()!=digest:
            return False
    return True
checks={
    'bundleSize':size<limit,
    'identity':(bundle.name=='Milktown.app' and plist.get('CFBundleIdentifier')=='io.milktown.editor'
                and plist.get('CFBundleName')==plist.get('CFBundleDisplayName')=='Milktown'
                and plist['NSServices'][0]['NSPortName']=='Milktown'),
    'sourceMatch':plist.get('MTSourceDigest')==product_digest(),
    'arm64':arch=='arm64',
    'deployment':min_os in ('12.0','12.0.0') and plist['LSMinimumSystemVersion']=='12.0',
    'noExternalRuntime': bool(libraries) and all(path.startswith(('/usr/lib/', '/System/Library/')) for path in libraries),
    'embeddedAssets':from_assets(),
    'launchable':os.access(exe, os.X_OK) and plist['CFBundleExecutable']==exe.name and plist['CFBundlePackageType']=='APPL',
    'localizations':{'en','zh-Hans'}<=set(plist['CFBundleLocalizations']),
    'rustBytes':product['bytes']['passed'],
    'rustSloc':product['sloc']['passed'],
    'gpuiFast':re.search(r'name = "gpui-fast"\nversion = "0\.1\.24"',(root/'Cargo.lock').read_text()) is not None,
    'rustVersion':capture('rustc','--version').startswith('rustc 1.101.0 '),
    'offlineResources':all((bundle/'Contents/Resources'/name).is_file() for name in (
        'vendor/mermaid.js','vendor/zenuml.js','vendor/sequence.js','vendor/raphael.js','vendor/flow.js',
        'vendor/underscore.js','vendor/syntax.bin','vendor/syntax/highlight.min.js','vendor/math/tex-svg.js',
        'vendor/font.bin','vendor/adventor.bin','vendor/mhchem.bin','vendor/mathjax.bin','vendor/notices.bin','offscreen.js','Milktown.icns')),
    'fonts':len(list((bundle/'Contents/Resources/vendor/type').glob('*.woff2')))==16,
    'signature':True,
}
report={'passed':all(checks.values()),'checks':checks,'bytes':size,'limit':limit,'bundle':bundle.name,
        'allocatedBytes':sum(p.stat().st_blocks*512 for p in files),'executableBytes':exe.stat().st_size,
        'sha256':hashlib.sha256(exe.read_bytes()).hexdigest(),'files':len(files),'arch':arch,'minos':min_os,
        'sourceDigest':plist.get('MTSourceDigest'),
        'components':components(bundle),'product':product,'withTools':broad,
        'toolchain':capture('rustc','--version'), 'libraries':libraries,'resourceSHA256':resources,
        'buildId':re.search(r'\buuid ([A-F0-9a-f-]+)',capture('otool','-l',str(exe))).group(1)}
usage=subprocess.check_output(['du','-a','-k',bundle.name],cwd=bundle.parent,text=True)
for location in {bundle.parent, pathlib.Path(os.environ.get('BB_THREAD_STORAGE',bundle.parent))}:
    location.mkdir(parents=True,exist_ok=True)
    (location/'verified.json').write_text(json.dumps(report,indent=2,ensure_ascii=False)+'\n')
    (location/'bundle.du').write_text(usage)
print(f"{size:,} bytes    Rust {product['sloc']['percent']}% SLOC / {product['bytes']['percent']}% bytes    {arch} macOS {min_os}")
if not all(checks.values()):
    sys.exit("Release gate failed: "+', '.join(k for k,v in checks.items() if not v))

