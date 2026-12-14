# SPDX-License-Identifier: MIT OR Apache-2.0
"""Building heights from GlobalBuildingAtlas (TUM 2025) for an OSM file.

LICENCE: GBA.Height / GBA.LoD1 are CC BY-NC 4.0 - NO COMMERCIAL USE. The output file says
so ("licence"), and `fl0wers build --heights` refuses it unless `--noncommercial` is given;
the level is then marked non-commercial. Do not use it for anything that is sold (PIAP).

Data (one 5 x 5 degree tile, e.g. e030_n40_e035_n35 for Ankara), from Hugging Face:
  zhu-xlab/GBA.LoD1           LoD1/<region>/<tile>.json      id -> {"height", "var"}
  zhu-xlab/GBA.LoD1           Polygon/<region>/<tile>.geojson  polygons (non-ODbL part)
  zhu-xlab/GBA.ODbLPolygon    <region>/<tile>.geojson         polygons (ODbL part, large)
Polygons are EPSG:3857; a LoD1 key is source + id + region ("ms" "Turkey_..._43" "TUR").

Each OSM building gets the footprint-area-weighted mean height of the GBA polygons whose
centre lies inside it (or of the polygon its own centre lies in).

Usage: python3 gba_heights.py <map.osm> <lod1.json> <polygons.geojson>... -o heights.json
"""
import json, math, re, sys, xml.etree.ElementTree as ET

R = 6378137.0


def merc(lat, lon):
    return R * math.radians(lon), R * math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))


def inside(poly, p):
    c = False
    n = len(poly)
    for i in range(n):
        a, b = poly[i], poly[i - 1]
        if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]:
            c = not c
    return c


def area_centre(poly):
    a = cx = cy = 0.0
    for i in range(len(poly)):
        x0, y0 = poly[i - 1]
        x1, y1 = poly[i]
        k = x0 * y1 - x1 * y0
        a += k; cx += (x0 + x1) * k; cy += (y0 + y1) * k
    if abs(a) < 1e-9:
        return 0.0, poly[0]
    return abs(a) / 2, (cx / (3 * a), cy / (3 * a))


def osm_buildings(path):
    root = ET.parse(path).getroot()
    nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
    out = {}
    for w in root.iter('way'):
        tags = {t.get('k'): t.get('v') for t in w.iter('tag')}
        if 'building' not in tags:
            continue
        refs = [nd.get('ref') for nd in w.iter('nd')]
        if len(refs) < 4 or refs[0] != refs[-1] or not all(r in nodes for r in refs):
            continue
        out[w.get('id')] = ([merc(*nodes[r]) for r in refs[:-1]], tags)
    return out


def main():
    args = sys.argv[1:]
    out_path = args[args.index('-o') + 1]
    osm, lod1, polys = args[0], args[1], [a for a in args[2:] if a != '-o' and a != out_path]
    B = osm_buildings(osm)
    xs = [p[0] for r, _ in B.values() for p in r]; ys = [p[1] for r, _ in B.values() for p in r]
    box = (min(xs) - 50, min(ys) - 50, max(xs) + 50, max(ys) + 50)
    num = re.compile(r'\[ ?(-?[\d.]+), (-?[\d.]+) ?\]')
    gba = {}  # key -> (area, centre, ring)
    for path in polys:
        with open(path, encoding='utf-8') as f:
            for line in f:
                if '"Feature"' not in line:
                    continue
                m = num.search(line)
                if not m:
                    continue
                x, y = float(m.group(1)), float(m.group(2))
                if not (box[0] <= x <= box[2] and box[1] <= y <= box[3]):
                    continue
                ft = json.loads(line.rstrip().rstrip(','))
                pr = ft['properties']
                g = ft['geometry']
                ring = g['coordinates'][0] if g['type'] == 'Polygon' else g['coordinates'][0][0]
                a, c = area_centre(ring)
                gba[pr['source'] + pr['id'] + pr.get('region', '')] = (a, c, ring)
    # heights for those keys, streamed (the file is a single large JSON object)
    want = set(gba)
    heights = {}
    pat = re.compile(r'"([^"]+)": \{"height": (-?[\d.eE+-]+)')
    with open(lod1, encoding='utf-8') as f:
        tail = ''
        while True:
            chunk = f.read(1 << 24)
            if not chunk:
                break
            buf = tail + chunk
            for m in pat.finditer(buf):
                if m.group(1) in want:
                    heights[m.group(1)] = float(m.group(2))
            tail = buf[-200:]
    res, n_match = {}, 0
    items = [(k, v) for k, v in gba.items() if k in heights]
    for way, (ring, tags) in B.items():
        _, c = area_centre(ring)
        lo = (min(p[0] for p in ring), min(p[1] for p in ring), max(p[0] for p in ring), max(p[1] for p in ring))
        acc = []
        for k, (a, gc, gring) in items:
            if lo[0] <= gc[0] <= lo[2] and lo[1] <= gc[1] <= lo[3] and inside(ring, gc):
                acc.append((a, heights[k]))
        if not acc:
            for k, (a, gc, gring) in items:
                if inside(gring, c):
                    acc.append((a, heights[k]))
                    break
        if acc:
            h = sum(a * v for a, v in acc) / max(1e-9, sum(a for a, _ in acc))
            if h >= 2.0:
                res[way] = round(h, 1)
                n_match += 1
    json.dump({'source': 'GlobalBuildingAtlas (Zhu et al. 2025, TUM)', 'licence': 'CC BY-NC 4.0',
               'buildings': res}, open(out_path, 'w'), indent=0)
    print(f'{len(B)} OSM buildings, {len(gba)} GBA polygons in the box ({len(items)} with a height); '
          f'{n_match} buildings got a height -> {out_path}  (CC BY-NC 4.0: NO COMMERCIAL USE)')


if __name__ == '__main__':
    main()
