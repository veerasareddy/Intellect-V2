#!/usr/bin/env python3
"""Lists ui/src files not reachable from ui/src/main.tsx through static or dynamic imports.
Test files (__tests__, *.test.*) are reported separately with the unreachable files they import."""
import os, re, sys
ROOT = os.path.join(os.path.dirname(__file__), '..', 'ui')
SRC = os.path.normpath(os.path.join(ROOT, 'src'))
ALIAS = {'@engine/': os.path.join(SRC, 'engine') + '/'}
EXT = ['', '.ts', '.tsx', '.js', '.jsx', '.json', '/index.ts', '/index.tsx', '.css']
IMP = re.compile(r"""(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|import\s*\(\s*['"]([^'"]+)['"]\s*\)|import\s+['"]([^'"]+)['"]|vi\.mock\(\s*['"]([^'"]+)['"]""")
def resolve(frm, spec):
    spec = spec.split('?')[0]
    for a, t in ALIAS.items():
        if spec.startswith(a): base = t + spec[len(a):]; break
    else:
        if not spec.startswith('.'): return None
        base = os.path.join(os.path.dirname(frm), spec)
    for e in EXT:
        p = os.path.normpath(base + e)
        if os.path.isfile(p): return p
    return None
def deps(f):
    try: s = open(f, encoding='utf-8').read()
    except Exception: return []
    out = []
    for m in IMP.finditer(s):
        spec = next(g for g in m.groups() if g)
        r = resolve(f, spec)
        if r: out.append(r)
    return out
def is_test(p): return '__tests__' in p or '.test.' in p
allf = [os.path.normpath(os.path.join(d, f)) for d, _, fs in os.walk(SRC) for f in fs]
seen, stack = set(), [os.path.join(SRC, 'main.tsx')]
while stack:
    f = stack.pop()
    if f in seen: continue
    seen.add(f); stack += [d for d in deps(f) if not is_test(d)]
unused = sorted(p for p in allf if p not in seen and not is_test(p) and not p.endswith('.d.ts'))
for p in unused: print('UNUSED', os.path.relpath(p, ROOT))
for t in sorted(p for p in allf if is_test(p) and '/engine/' not in p):
    bad = [d for d in deps(t) if d in unused]
    if bad: print('TEST-USES-UNUSED', os.path.relpath(t, ROOT), len(bad))
