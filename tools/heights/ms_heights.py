# SPDX-License-Identifier: MIT OR Apache-2.0
"""Building heights for an OSM extract from Microsoft's Global ML Building Footprints
(CDLA-Permissive-2.0), written as a heights file that `fl0wers build --heights` reads.

  python ms_heights.py <area.osm> <out.json> [--cache DIR]

Note (Dec 2026): Microsoft's data has no heights for Turkey; use globfp_heights.py there.
Microsoft publishes footprints traced from satellite imagery, about a fifth of them with an
estimated height (Turkey got 5.8 M new footprints and many heights in February 2025). For each
OSM building, the Microsoft footprints whose centre falls inside it give its height (the
area-weighted mean of those with a height). Plain Python, no extra packages.
Data: https://github.com/microsoft/GlobalMLBuildingFootprints"""
import sys, os, json, gzip, math, csv, io, urllib.request
import xml.etree.ElementTree as ET

LINKS = 'https://minedbuildings.z5.web.core.windows.net/global-buildings/dataset-links.csv'
SOURCE = 'Microsoft Global ML Building Footprints (CDLA-Permissive-2.0)'


def fetch(url, path):
    if not os.path.exists(path):
        req = urllib.request.Request(url, headers={'User-Agent': 'fl0wers-heights/0.7'})
        with urllib.request.urlopen(req, timeout=300) as r, open(path + '.part', 'wb') as f:
            f.write(r.read())
        os.replace(path + '.part', path)
    return path


def quadkey(lat, lon, z):
    x = int((lon + 180) / 360 * 2 ** z)
    s = math.sin(math.radians(lat))
    y = int((0.5 - math.log((1 + s) / (1 - s)) / (4 * math.pi)) * 2 ** z)
    q = ''
    for i in range(z, 0, -1):
        d = 0
        m = 1 << (i - 1)
        if x & m: d += 1
        if y & m: d += 2
        q += str(d)
    return q


def area_xy(r):
    return 0.5 * sum(r[i][0] * r[i - 1][1] - r[i - 1][0] * r[i][1] for i in range(len(r)))


def inside(r, p):
    c = False
    for i in range(len(r)):
        a, b = r[i], r[i - 1]
        if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]):
            c = not c
    return c


def osm_buildings(osm):
    """Closed building ways of an OSM file as rings in local metres, the projection, and the bbox."""
    root = ET.parse(osm).getroot()
    nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
    lat0 = sum(v[0] for v in nodes.values()) / len(nodes)
    lon0 = sum(v[1] for v in nodes.values()) / len(nodes)
    kx, ky = 111195 * math.cos(math.radians(lat0)), 111195
    xy = lambda la, lo: ((lo - lon0) * kx, (la - lat0) * ky)
    blds = []
    for w in root.iter('way'):
        t = {x.get('k'): x.get('v') for x in w.iter('tag')}
        if 'building' not in t and 'building:part' not in t:
            continue
        refs = [nd.get('ref') for nd in w.iter('nd')]
        if len(refs) < 4 or refs[0] != refs[-1] or any(r not in nodes for r in refs):
            continue
        blds.append((w.get('id'), [xy(*nodes[r]) for r in refs[:-1]]))
    lats = [v[0] for v in nodes.values()]; lons = [v[1] for v in nodes.values()]
    return blds, xy, (min(lats), max(lats), min(lons), max(lons))


def main():
    a = sys.argv[1:]
    if len(a) < 2:
        sys.exit(__doc__)
    osm, out = a[0], a[1]
    cache = a[a.index('--cache') + 1] if '--cache' in a else os.path.join(os.path.dirname(os.path.abspath(out)), 'ms-cache')
    os.makedirs(cache, exist_ok=True)
    blds, xy, (s, n_, w_, e) = osm_buildings(osm)
    qks = {quadkey(la, lo, 9) for la in (s, n_, (s + n_) / 2) for lo in (w_, e, (w_ + e) / 2)}
    links = list(csv.DictReader(open(fetch(LINKS, os.path.join(cache, 'dataset-links.csv')), encoding='utf-8')))
    rows = [r for r in links if r['QuadKey'] in qks]
    if not rows:
        sys.exit('no Microsoft footprints cover this area')
    ms = []
    for r in rows:
        f = fetch(r['Url'], os.path.join(cache, os.path.basename(r['Url'])))
        with gzip.open(f, 'rt', encoding='utf-8') as fh:
            for line in fh:
                g = json.loads(line)
                h = g.get('properties', {}).get('height', -1)
                if h is None or h <= 0:
                    continue
                ring = g['geometry']['coordinates'][0]
                if not any(s <= p[1] <= n_ and w_ <= p[0] <= e for p in ring):
                    continue
                pts = [xy(p[1], p[0]) for p in ring[:-1]]
                cx = sum(p[0] for p in pts) / len(pts); cy = sum(p[1] for p in pts) / len(pts)
                ms.append(((cx, cy), abs(area_xy(pts)), float(h)))
    out_b = {}
    for way, ring in blds:
        xs = [p[0] for p in ring]; ys = [p[1] for p in ring]
        hits = [(ar, h) for (c, ar, h) in ms if min(xs) <= c[0] <= max(xs) and min(ys) <= c[1] <= max(ys) and inside(ring, c)]
        if hits:
            out_b[way] = round(sum(ar * h for ar, h in hits) / sum(ar for ar, _ in hits), 1)
    json.dump({'source': SOURCE, 'buildings': out_b}, open(out, 'w'), indent=0)
    print(f'{len(ms)} Microsoft footprints with a height in the area; {len(out_b)} of {len(blds)} OSM buildings got one -> {out}')


if __name__ == '__main__':
    main()
