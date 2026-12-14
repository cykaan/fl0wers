# SPDX-License-Identifier: MIT OR Apache-2.0
"""Building heights (and use, construction epoch) from GHS-OBAT (EU JRC 2024, CC BY 4.0,
commercial use allowed) for an OSM file, as a heights file for `fl0wers build --heights`.

GHS-OBAT gives every Overture building footprint a mean height taken from the 100 m
GHS-BUILT-H grid, a use (1 residential, 2 non-residential) and an epoch (1 <1980,
2 1980-90, 3 1990-2000, 4 2000-10, 5 2010-20). Per-country CSVs:
https://jeodpp.jrc.ec.europa.eu/ftp/jrc-opendata/GHSL/GHS_OBAT_GLOBE_R2024A/GHS_OBAT_CSV_GLOBE_R2024A/V1-0/
Each OSM building takes the area-weighted mean of the GHS-OBAT entries whose centre lies in it.

Usage: python3 obat_heights.py <map.osm> <obat.csv> -o heights.json
"""
import csv, json, sys, math, xml.etree.ElementTree as ET


def inside(poly, q):
    c = False
    for i in range(len(poly)):
        a, b = poly[i], poly[i - 1]
        if (a[0] > q[0]) != (b[0] > q[0]) and q[1] < (b[1] - a[1]) * (q[0] - a[0]) / (b[0] - a[0]) + a[1]:
            c = not c
    return c


def main():
    osm, src = sys.argv[1], sys.argv[2]
    out = sys.argv[sys.argv.index('-o') + 1]
    root = ET.parse(osm).getroot()
    nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
    B = []
    for w in root.iter('way'):
        tg = {x.get('k'): x.get('v') for x in w.iter('tag')}
        refs = [nd.get('ref') for nd in w.iter('nd')]
        if 'building' in tg and len(refs) >= 4 and refs[0] == refs[-1] and all(r in nodes for r in refs):
            ring = [nodes[r] for r in refs[:-1]]
            B.append((w.get('id'), ring, (min(p[0] for p in ring), min(p[1] for p in ring), max(p[0] for p in ring), max(p[1] for p in ring))))
    lat_lo = min(b[2][0] for b in B); lat_hi = max(b[2][2] for b in B)
    lon_lo = min(b[2][1] for b in B); lon_hi = max(b[2][3] for b in B)
    rows = []
    with open(src, newline='', encoding='utf-8') as f:
        for r in csv.DictReader(f):
            la, lo = float(r['lat']), float(r['lon'])
            if lat_lo <= la <= lat_hi and lon_lo <= lo <= lon_hi:
                rows.append((la, lo, float(r['height']), float(r['area']), int(r['use']), int(r['epoch'])))
    res, extra = {}, {}
    for way, ring, bb in B:
        acc = [x for x in rows if bb[0] <= x[0] <= bb[2] and bb[1] <= x[1] <= bb[3] and inside(ring, (x[0], x[1]))]
        if acc:
            a = sum(x[3] for x in acc)
            h = sum(x[2] * x[3] for x in acc) / max(a, 1e-9)
            if h >= 2.0:
                res[way] = round(h, 1)
                extra[way] = {'use': max(acc, key=lambda x: x[3])[4], 'epoch': max(acc, key=lambda x: x[3])[5]}
    json.dump({'source': 'GHS-OBAT R2024A, European Commission JRC (2024)', 'licence': 'CC BY 4.0',
               'buildings': res, 'attributes': extra}, open(out, 'w'), indent=0)
    print(f'{len(B)} OSM buildings, {len(rows)} GHS-OBAT entries in the box, {len(res)} got a height -> {out}')


if __name__ == '__main__':
    main()
