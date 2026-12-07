# SPDX-License-Identifier: AGPL-3.0-or-later
"""Building heights for an OSM extract from 3D-GloBFP (Che et al. 2024, ESSD 16, 5357-5374;
CC BY 4.0), written as a heights file that `fl0wers build --heights` reads.

  python globfp_heights.py <area.osm> <out.json> <tile.zip> [<tile.zip> ...]

3D-GloBFP gives a satellite-estimated height for buildings worldwide, Turkey included
(Microsoft's footprints carry no heights there). It is split into grid tiles (world_grid.shp
in https://zenodo.org/records/11397014; files on figshare, named
<grid>_<lon1>_<lat1>_<lon2>_<lat2>_<countries>.zip, ~100 MB each). For each OSM building the
footprints whose centre falls inside it give its height (area-weighted mean).
Needs: pip install pyshp"""
import sys, os, io, json, zipfile
import shapefile
from ms_heights import area_xy, inside, osm_buildings

SOURCE = '3D-GloBFP, Che et al. 2024 (CC BY 4.0)'


def main():
    a = sys.argv[1:]
    if len(a) < 3:
        sys.exit(__doc__)
    osm, out, tiles = a[0], a[1], a[2:]
    blds, xy, (s, n, w, e) = osm_buildings(osm)
    ms = []
    for t in tiles:
        z = zipfile.ZipFile(t)
        base = next(x[:-4] for x in z.namelist() if x.endswith('.shp'))
        r = shapefile.Reader(shp=io.BytesIO(z.read(base + '.shp')), shx=io.BytesIO(z.read(base + '.shx')),
                             dbf=io.BytesIO(z.read(base + '.dbf')))
        names = [f[0] for f in r.fields[1:]]
        hk = next(k for k in names if k.lower() in ('height', 'h', 'bh', 'build_h', 'hei'))
        for sr in r.iterShapeRecords():
            x0, y0, x1, y1 = sr.shape.bbox
            if x1 < w or x0 > e or y1 < s or y0 > n:
                continue
            h = sr.record[names.index(hk)]
            if not h or h <= 0:
                continue
            pts = [xy(p[1], p[0]) for p in sr.shape.points]
            cx = sum(p[0] for p in pts) / len(pts); cy = sum(p[1] for p in pts) / len(pts)
            ms.append(((cx, cy), abs(area_xy(pts)), float(h)))
    res = {}
    for way, ring in blds:
        xs = [p[0] for p in ring]; ys = [p[1] for p in ring]
        hits = [(ar, h) for (c, ar, h) in ms
                if min(xs) <= c[0] <= max(xs) and min(ys) <= c[1] <= max(ys) and inside(ring, c)]
        if hits:
            res[way] = round(sum(ar * h for ar, h in hits) / sum(ar for ar, _ in hits), 1)
    json.dump({'source': SOURCE, 'buildings': res}, open(out, 'w'), indent=0)
    print(f'{len(ms)} 3D-GloBFP footprints in the area; {len(res)} of {len(blds)} OSM buildings got a height -> {out}')


if __name__ == '__main__':
    main()
