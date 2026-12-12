#!/usr/bin/env python3
"""Offline syntax, helper closure, checksums and privacy checks. No network."""
import argparse
import hashlib
import pathlib
import re
import shutil
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent
p = argparse.ArgumentParser()
p.add_argument('--page-only', action='store_true')
p.add_argument('--leaks-only', action='store_true')
p.add_argument('--skip-shell', action='store_true', help='Run remaining checks if Bash is blocked by the host sandbox')
args = p.parse_args()

def page_check():
    page = (ROOT/'source/bss-macro/crates/hub/src/page.html').read_text(encoding='utf8')
    scripts = re.findall(r'<script>([\s\S]*?)</script>', page)
    assert scripts, 'No page script found'
    for script in scripts:
        subprocess.run(['node', '--check'], input=script.encode('utf8'), check=True)
    subprocess.run(['node', '--input-type=module', '--check'],
                   input=(ROOT/'server/novnc/bss-revo.js').read_bytes(), check=True)
    print('Node page/module syntax: PASS')

def leak_check():
    # Same expressions as the public exporter plus the requested additional checks.
    # Split the literal secret-name markers so this checker does not match itself.
    patterns = [
        r'tail[0-9a-f]{6}',
        r'\b(192\.168|10\.\d{1,3}|172\.(1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}\b',
        r'109\.198\.', 'see'+'jay',
        r'(privateServerLinkCode|linkCode|code)=[0-9A-Za-z_-]{8,}',
        r'\b([0-9a-f]{2}:){5}[0-9a-f]{2}\b',
        'na'+'jal', r'@gmail\.', 'ROBLO'+'SECURITY=',
        r'ts\.net', 'mini'+'server', '/'+'data/', r'192\.168\.',
        r'100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.',
        'ROBLO'+r'SECURITY=\S', 'privateServerLinkCode'+r'=\S',
    ]
    hits = []
    count = 0
    for path in sorted(ROOT.rglob('*')):
        if not path.is_file():
            continue
        count += 1
        # Include binary assets and all generated manifest files too.
        text = path.read_bytes().decode('latin1')
        for n, line in enumerate(text.splitlines(), 1):
            for idx, pattern in enumerate(patterns):
                if re.search(pattern, line, re.I):
                    hits.append(f'{path.relative_to(ROOT).as_posix()}:{n}: pattern {idx+1}')
    for hit in hits:
        print(hit)  # Never echo matched values.
    print(f'Leak check: {len(hits)} hits across {count} files')
    return not hits

if args.page_only:
    page_check()
    raise SystemExit(0)
if args.leaks_only:
    raise SystemExit(0 if leak_check() else 1)

bash = shutil.which('bash')
git_bash = pathlib.Path('C:/Program Files/Git/bin/bash.exe')
if git_bash.exists():
    bash = str(git_bash)
assert bash or args.skip_shell, 'Bash is required'
shells = []
for path in sorted(ROOT.rglob('*')):
    if not path.is_file():
        continue
    data = path.read_bytes()
    if data.startswith((b'#!/bin/sh', b'#!/bin/bash', b'#!/usr/bin/env bash')) or path.name == 'cordial-env':
        if not args.skip_shell:
            subprocess.run([bash, '-n', str(path)], check=True)
        shells.append(path)
    if path.suffix == '.py' or data.startswith(b'#!/usr/bin/python3'):
        compile(data, str(path), 'exec')
print(f'bash -n: {"SKIPPED" if args.skip_shell else "PASS"} ({len(shells)} scripts); Python syntax: PASS')
shellcheck = shutil.which('shellcheck')
if shellcheck:
    subprocess.run([shellcheck, '-S', 'error', *map(str, shells)], check=True)
    print('shellcheck error severity: PASS')
else:
    print('shellcheck: unavailable; not installed')
page_check()

# Literal in-tree helper calls must have an exported implementation.
missing = set()
for path in list((ROOT/'server').rglob('*')) + list((ROOT/'source').rglob('*.rs')):
    if not path.is_file() or path.suffix == '.png':
        continue
    text = path.read_text(encoding='utf8')
    # nested too (aurex/aurex-ctl); a bare folder name (lib=/usr/local/lib/bss/aurex) must exist as one
    for name in (n.rstrip('.') for n in re.findall(r'/usr/local/lib/bss/([a-z][a-z0-9.-]*(?:/[a-z][a-z0-9.-]*)*)', text)):
        if name.split('/')[0] in {'revo-bin', 'wlroots'}:
            continue
        if not (ROOT/'server'/name).exists():
            missing.add(name)
assert not missing, f'Missing helpers: {sorted(missing)}'
assert all((ROOT/'source/bss-macro/crates'/c/'Cargo.toml').is_file() for c in ('hub','ctl','wl','vision','path'))
print('Literal helper call closure: PASS (see CALLERS.md for dynamic aliases and packages)')
manifest = ROOT/'MANIFEST.sha256'
if manifest.exists():
    for line in manifest.read_text().splitlines():
        sha, name = line.split('  ', 1)
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == sha, f'Checksum mismatch: {name}'
    print('Bundle checksums: PASS')
raise SystemExit(0 if leak_check() else 1)
