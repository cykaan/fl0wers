# SPDX-License-Identifier: AGPL-3.0-or-later
"""Cut a Copernicus GLO-30 tile (or any lat/lon GeoTIFF DEM) to an ESRI ASCII grid that
`fl0wers build --terrain` reads.

  python make_asc.py <dem.tif> <south,west,north,east | area.osm> <out.asc> [--margin-m 150]

Giving the .osm file uses the extent of all its nodes, so every road end is covered.

Tiles: https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N38_00_E038_00_DEM/
       Copernicus_DSM_COG_10_N38_00_E038_00_DEM.tif   (N38/E038 = the tile's SW corner)
Needs: pip install tifffile imagecodecs numpy
Note: GLO-30 is a surface model with 30 m cells. In dense towns it is slightly raised by
buildings; at 30 m resolution that reads as smooth extra relief, not as building shapes."""
import sys, math
import numpy as np, tifffile

CREDIT = ("Copernicus DEM GLO-30 (c) DLR e.V. 2010-2014 and (c) Airbus Defence and Space GmbH "
          "2014-2018, provided under COPERNICUS by the European Union and ESA; all rights reserved")

def main():
    a = sys.argv[1:]
    if len(a) < 3:
        sys.exit(__doc__)
    tif, out = a[0], a[2]
    if a[1].endswith('.osm'):
        import xml.etree.ElementTree as ET
        nodes = [(float(n.get('lat')), float(n.get('lon'))) for n in ET.parse(a[1]).getroot().iter('node')]
        bbox = [min(p[0] for p in nodes), min(p[1] for p in nodes), max(p[0] for p in nodes), max(p[1] for p in nodes)]
    else:
        bbox = [float(v) for v in a[1].split(',')]
    margin = float(a[a.index('--margin-m') + 1]) if '--margin-m' in a else 150.0
    s, w, n, e = bbox
    dlat = margin / 111_195.0; dlon = dlat / math.cos(math.radians((s + n) / 2))
    s, w, n, e = s - dlat, w - dlon, n + dlat, e + dlon
    with tifffile.TiffFile(tif) as t:
        p = t.pages[0]
        sx, sy, _ = p.tags['ModelPixelScaleTag'].value
        tp = p.tags['ModelTiepointTag'].value
        lon0, lat0 = tp[3] - tp[0] * sx, tp[4] + tp[1] * sy   # top-left corner of the raster
        dem = p.asarray()
    c0 = max(0, int(math.floor((w - lon0) / sx))); c1 = min(dem.shape[1], int(math.ceil((e - lon0) / sx)) + 1)
    r0 = max(0, int(math.floor((lat0 - n) / sy))); r1 = min(dem.shape[0], int(math.ceil((lat0 - s) / sy)) + 1)
    if c1 - c0 < 2 or r1 - r0 < 2:
        sys.exit('bounding box is not inside this tile')
    sub = dem[r0:r1, c0:c1].astype(np.float64)
    if abs(sx - sy) > 1e-12:
        # GLO-30 above 50 degrees has wider cells in longitude; resample to square cells
        xs = np.arange(c0 * sx, c1 * sx - 1e-12, sy) / sx - c0
        sub = np.stack([np.interp(xs, np.arange(sub.shape[1]), row) for row in sub])
    xll = lon0 + c0 * sx; yll = lat0 - r1 * sy
    with open(out, 'w') as f:
        f.write(f"ncols {sub.shape[1]}\nnrows {sub.shape[0]}\nxllcorner {xll:.10f}\nyllcorner {yll:.10f}\n"
                f"cellsize {sy:.12f}\nNODATA_value -9999\n")
        for row in sub:
            f.write(' '.join(f'{v:.2f}' for v in row) + '\n')
    open(out[:-4] + '.source.txt' if out.endswith('.asc') else out + '.source.txt', 'w').write(CREDIT + '\n')
    print(f'{out}: {sub.shape[1]}x{sub.shape[0]} cells, {sub.min():.1f}..{sub.max():.1f} m')

if __name__ == '__main__':
    main()
