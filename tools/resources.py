#!/usr/bin/env python3
"""Prepare auditable, compressed offline libraries. No downloads in the app."""
import concurrent.futures as pool
import ctypes as ct
import hashlib, io, json, os, pathlib, re, struct, subprocess, sys, tarfile, tempfile, zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
LOCK = ROOT / 'assets' / 'resources.lock'
CACHE = ROOT / 'target' / 'downloads'
CACHE.mkdir(exist_ok=True, parents=True)
VENDOR = ROOT / 'assets' / 'vendor'
STAGE = tempfile.TemporaryDirectory(prefix='resources-', dir=CACHE.parent)
OUT = pathlib.Path(STAGE.name) / 'vendor'
OUT.mkdir()
pins = json.loads(LOCK.read_text()) if LOCK.exists() else {}
initial = '--lock' in sys.argv
if not pins and not initial:
    sys.exit("No resource hashes. Maintainers can initialize with --lock")
lib = ct.CDLL('/usr/lib/libcompression.dylib')
for name in ['compression_encode_buffer','compression_decode_buffer']:
    fn = getattr(lib,name)
    fn.argtypes = [ct.c_void_p,ct.c_size_t,ct.c_void_p,ct.c_size_t,ct.c_void_p,ct.c_int]
    fn.restype = ct.c_size_t

def fetch(name, urls):
    cached = CACHE / name
    expected = pins.get(name)
    if not expected and not initial:
        raise ValueError('Missing pin for ' + name)
    if cached.exists() and hashlib.sha256(cached.read_bytes()).hexdigest() == expected:
        return cached.read_bytes()
    for url in urls * 2:
        try:
            print('Fetching', name, flush=True)
            b = subprocess.check_output([
                '/usr/bin/curl', '--fail', '--silent', '--show-error', '--location',
                '--compressed', '--proto', '=https', '--connect-timeout', '10', '--max-time', '90', url])
            if len(b) < 100 or b.startswith(b'<!DOCTYPE'):
                raise ValueError('Not a library')
            digest = hashlib.sha256(b).hexdigest()
            if expected and expected != digest:
                raise ValueError('Checksum mismatch for ' + name)
            pins[name] = digest
            tmp = OUT.parent / name
            tmp.write_bytes(b)
            os.replace(tmp,cached)
            return b
        except Exception as err:
            last = str(err)
            print(name,last,flush=True)
    raise RuntimeError(last)

def pack(name,b):
    dest = ct.create_string_buffer(len(b)+65536)
    size = lib.compression_encode_buffer(dest,len(dest),b,len(b),None,0x306)
    raw = ct.create_string_buffer(len(b)+1)
    if not size or lib.compression_decode_buffer(raw,len(raw),dest,size,None,0x306)!=len(b) or raw.raw[:-1]!=b:
        raise RuntimeError('LZMA failed: '+name)
    path = OUT / name
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_bytes(struct.pack('<I',len(b))+dest.raw[:size])

FACES={
    'open-sans':('Open Sans', (400,700),('normal','italic')),
    'pt-serif':('PT Serif', (400,700),('normal','italic')),
    'merriweather':('Merriweather', (300,700),('normal','italic')),
    'lato':('Lato', (300,900),('normal','italic')),
}

def typefaces(key, archive):
    family, weights, styles = FACES[key]
    output=OUT/'type'
    output.mkdir(exist_ok=True)
    for weight in weights:
        for style in styles:
            suffix=f'{weight}-{style}.woff2'
            data=archive.extractfile(f'package/files/{key}-latin-{suffix}').read()
            if not data.startswith(b'wOF2'):
                raise ValueError('Invalid WOFF2 font')
            (output/f'{family}-{suffix}').write_bytes(data)

def one(item):
    name,urls = item
    content = fetch(name,urls)
    if name=='GUST-FONT-LICENSE.txt':
        return
    if name=='adventor.zip':
        group=[]
        with zipfile.ZipFile(io.BytesIO(content)) as z:
            for index,face in enumerate(['regular','italic','bold','bolditalic']):
                font=z.read(f'texgyreadventor-{face}.otf')
                if not font.startswith(b'OTTO'):
                    raise ValueError("Invalid OpenType font")
                group.append(struct.pack('<II',1,len(font))+str(index).encode()+font)
        pack('adventor.bin',b''.join(group))
        return
    if not name.endswith('.tgz'):
        pack(name,content)
        return
    group = []
    with tarfile.open(fileobj=io.BytesIO(content),mode='r:gz') as tar:
        if name.removesuffix('.tgz') in FACES:
            typefaces(name.removesuffix('.tgz'),tar)
            return
        for entry in tar.getmembers():
            path = entry.name.removeprefix('package/')
            if not entry.isfile() or '..' in path or path.startswith('/'):
                continue
            if name=='mathjax.tgz':
                if not re.fullmatch(r'tex-svg\.js|input/tex/extensions/[\w.-]+\.js|ui/safe.js',path):
                    continue
                output='math/'+path
            elif name=='mhchem.tgz':
                if path!='svg.js':
                    continue
                output='mathjax-mhchem-font-extension/svg.js'
            elif name=='font.tgz':
                if not re.fullmatch(r'svg/dynamic/[\w.-]+\.js',path):
                    continue
                output='newcm/'+path
            else:
                if path!='highlight.min.js' and not re.fullmatch(r'languages/[\w.-]+\.min\.js',path):
                    continue
                output='syntax/'+path
            raw = tar.extractfile(entry).read()
            if output in ('math/tex-svg.js', 'syntax/highlight.min.js'):
                pack(output, raw)
            else:
                group.append((output.encode(), raw))
    data = b''.join(struct.pack('<II',len(n),len(d)) + n + d for n,d in sorted(group))
    if not data:
        raise ValueError("No resource data for " + name)
    if name == 'font.tgz':
        encoder = OUT.parent / 'glyphs'
        subprocess.run(['rustc', '--edition=2024', '-O', ROOT / 'tools/glyphs.rs', '-o', encoder],
                       cwd=ROOT, check=True)
        data = subprocess.check_output([encoder], input=data)
    pack(name[:-4] + '.bin', data)

def npm(file):
    return ['https://cdn.jsdelivr.net/npm/'+file,'https://unpkg.com/'+file]

def cdn(file):
    return ['https://cdnjs.cloudflare.com/ajax/libs/'+file]

sources = {
    'adventor.zip':['https://www.gust.org.pl/projects/e-foundry/tex-gyre/adventor/tg_adventor-otf-2_609-31_03_2026.zip'],
    'GUST-FONT-LICENSE.txt':['https://www.gust.org.pl/projects/e-foundry/licenses/GUST-FONT-LICENSE.txt'],
    'mermaid.js':npm('mermaid@12.2.0/dist/mermaid.min.js'),
    'zenuml.js':npm('@mermaid-js/mermaid-zenuml@1.0.1/dist/mermaid-zenuml.min.js'),
    'mathjax.tgz':['https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz'],
    'mhchem.tgz':['https://registry.npmjs.org/@mathjax/mathjax-mhchem-font-extension/-/mathjax-mhchem-font-extension-4.1.3.tgz'],
    'font.tgz':['https://registry.npmjs.org/@mathjax/mathjax-newcm-font/-/mathjax-newcm-font-4.1.3.tgz'],
    'syntax.tgz':['https://registry.npmjs.org/@highlightjs/cdn-assets/-/cdn-assets-11.11.1.tgz'],
    'flow.js':cdn('flowchart/1.18.0/flowchart.min.js'),
    'sequence.js':cdn('js-sequence-diagrams/1.0.6/sequence-diagram-min.js'),
    'raphael.js':cdn('raphael/2.3.0/raphael.min.js'),
    'underscore.js':cdn('underscore.js/1.13.7/underscore-min.js'),
}
# Static releases with distinct Core Text PostScript names for every weight.
versions={'lato':'5.0.23','merriweather':'5.0.15','open-sans':'5.0.30','pt-serif':'6.0.0'}
for face in FACES:
    sources[face+'.tgz']=[f'https://registry.npmjs.org/@fontsource/{face}/-/{face}-{versions[face]}.tgz']
with pool.ThreadPoolExecutor(max_workers=5) as workers:
    list(workers.map(one,sources.items()))
if initial:
    LOCK.write_text(json.dumps(pins,indent=2,sort_keys=True)+'\n')
print('Compressed libraries', sum(p.stat().st_size for p in OUT.rglob('*') if p.is_file()))

if '--notices' in sys.argv:
    meta = json.loads(subprocess.check_output([
        'cargo','metadata','--locked','--format-version','1','--filter-platform','aarch64-apple-darwin'
    ],cwd=ROOT))
    fragments = ['# Milktown 2\n\nOpen-source components and notices\n']
    for file in sorted((ROOT / 'licenses').glob('*.txt')):
        fragments.append('\n## ' + file.stem + '\n\n' + file.read_text())
    for archive in ['syntax.tgz','mathjax.tgz','mhchem.tgz','font.tgz',*[name+'.tgz' for name in FACES]]:
        with tarfile.open(CACHE / archive) as tar:
            description = json.load(tar.extractfile('package/package.json'))
            fragments.append('\n## ' + description['name'] + ' ' + description['version'] + ' · ' + description['license'] + '\n')
            for member in tar:
                if member.name.lower() in ('package/license','package/license.md','package/notice') and member.isfile():
                    fragments.append(tar.extractfile(member).read().decode(errors='replace'))
    fragments.append('\n## TeX Gyre Adventor 2.609\n\nThe Polish TeX Users Group GUST on behalf of Local TeX Users Groups\n')
    fragments.append('Original unmodified fonts from '+sources['adventor.zip'][0]+'\n\n')
    fragments.append((CACHE/'GUST-FONT-LICENSE.txt').read_text())
    notices={}
    fragments.append('\n## Rust crates\n')
    for p in sorted(meta['packages'],key=lambda p:(p['name'],p['version'])):
        if p['name']=='milktown2':
            continue
        label = p['name']+' '+p['version']
        fragments.append('- '+label+' · '+(p['license'] or p.get('license_file') or '')+' · '+(p.get('repository') or '')+'\n')
        base=pathlib.Path(p['manifest_path']).parent
        for file in sorted(base.iterdir()):
            if file.is_file() and file.name.lower().startswith(('license','licence','notice','copying','unlicense','ofl.')):
                raw=file.read_text(errors='replace').strip()
                if raw:
                    notices.setdefault(raw, []).append(label)
    for notice,packages in notices.items():
        fragments.append('\n### '+', '.join(packages)+'\n\n'+notice+'\n')
    pack('notices.bin','\n'.join(fragments).encode())


# Publish only after all archives and unpacked data passed verification.
previous = OUT.parent / 'previous'
if VENDOR.exists():
    VENDOR.rename(previous)
try:
    OUT.rename(VENDOR)
except BaseException:
    if previous.exists():
        previous.rename(VENDOR)
    raise
STAGE.cleanup()

