#!/usr/bin/env python3
"""bundle.py <tinydroid> <image, or - for none> <Tinydroid.app>: the program for macOS as a folder that the Finder starts. Runs on Linux and on a Mac, where it is signed as well (by nobody:
that only says that it is whole, and macOS remembers what it has been allowed by it). Needs Python and nothing else."""
import os, plistlib, re, shutil, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__)); top = os.path.join(here, '..', '..')
prog, image, app = sys.argv[1:4]
R = app + '/Contents/Resources'
shutil.rmtree(app, ignore_errors=True); os.makedirs(R); os.makedirs(app + '/Contents/MacOS')
shutil.copy(prog, app + '/Contents/MacOS/tinydroid'); os.chmod(app + '/Contents/MacOS/tinydroid', 0o755)
if image != '-': shutil.copytree(image, R + '/image', symlinks=True)
shutil.copy(here + '/tinydroid.icns', R)
for f in ['LICENSE', 'NOTICE']: shutil.copy(os.path.join(top, f), R)
t = open(here + '/Info.plist', encoding='utf-8').read().replace('VERSION', re.search(r'^version = "(.*)"', open(os.path.join(top, 'host/Cargo.toml')).read(), re.M)[1])
plain = plistlib.loads(re.sub(r'\[\[(.*?)\]\]', r'\1', t).encode())
plistlib.dump(plain, open(app + '/Contents/Info.plist', 'wb'))
open(app + '/Contents/PkgInfo', 'w').write('APPL????')
# macOS looks for a text about what may be used by its key, and for the name of a kind of file by that name
keys = [(k, s) for k, s in re.findall(r'<key>(\w+)</key><string>\[\[(.*?)\]\]', t) if k.endswith('Description') and k != 'UTTypeDescription']
names = [s for k, s in re.findall(r'<key>(\w+)</key><string>\[\[(.*?)\]\]', t) if k in ('UTTypeDescription', 'CFBundleTypeName')]
for lang in ['en'] + [f[:-4] for f in sorted(os.listdir(os.path.join(top, 'lang')))]:
    l = [] if lang == 'en' else [x for x in open(os.path.join(top, 'lang', lang + '.txt'), encoding='utf-8').read().split('\n') if x and not x.startswith('#')]
    of = dict(zip(l[::2], l[1::2]))
    d = f'{R}/{lang}.lproj'; os.mkdir(d)
    plistlib.dump({**{k: of.get(s, s) for k, s in keys}, **{s: of.get(s, s) for s in names}}, open(d + '/InfoPlist.strings', 'wb'))
if shutil.which('codesign'): subprocess.run(['codesign', '--force', '-s', '-', app], check=True)
