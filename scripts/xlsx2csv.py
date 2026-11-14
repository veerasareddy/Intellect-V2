#!/usr/bin/env python3
"""Dependency-free xlsx → one CSV per sheet (inline and shared strings). Usage: xlsx2csv.py in.xlsx outdir"""
import csv, re, sys, zipfile, xml.etree.ElementTree as ET, os
NS = {'m': 'http://schemas.openxmlformats.org/spreadsheetml/2006/main',
      'r': 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'}
src, out = sys.argv[1], sys.argv[2]
z = zipfile.ZipFile(src)
shared = []
if 'xl/sharedStrings.xml' in z.namelist():
    for si in ET.fromstring(z.read('xl/sharedStrings.xml')).findall('m:si', NS):
        shared.append(''.join(t.text or '' for t in si.iter('{%s}t' % NS['m'])))
wb = ET.fromstring(z.read('xl/workbook.xml'))
rels = {r.get('Id'): r.get('Target') for r in ET.fromstring(z.read('xl/_rels/workbook.xml.rels'))}
def col(ref):
    n = 0
    for ch in re.match(r'[A-Z]+', ref).group(0): n = n * 26 + ord(ch) - 64
    return n - 1
os.makedirs(out, exist_ok=True)
for sh in wb.find('m:sheets', NS):
    name = sh.get('name'); target = rels[sh.get('{%s}id' % NS['r'])].lstrip('/')
    path = target if target.startswith('xl/') else 'xl/' + target
    rows = []
    for row in ET.fromstring(z.read(path)).iter('{%s}row' % NS['m']):
        cells = {}
        for c in row.findall('m:c', NS):
            t = c.get('t'); v = c.find('m:v', NS)
            if t == 'inlineStr': val = ''.join(x.text or '' for x in c.iter('{%s}t' % NS['m']))
            elif t == 's': val = shared[int(v.text)] if v is not None else ''
            else: val = v.text if v is not None else ''
            cells[col(c.get('r'))] = val
        if cells: rows.append([cells.get(i, '') for i in range(max(cells) + 1)])
    fn = re.sub(r'[^A-Za-z0-9]+', '_', name).strip('_') + '.csv'
    with open(os.path.join(out, fn), 'w', newline='') as f: csv.writer(f).writerows(rows)
    print(f'{name}: {len(rows)} rows -> {fn}')
