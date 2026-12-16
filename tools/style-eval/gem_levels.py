#!/usr/bin/env python3
"""How well GEM-15 grid heights give storeys, against buildings whose storeys are mapped.

    python3 gem_levels.py --strip city.osm stripped.osm   # drop building:levels/height/roof:levels
    fl0wers build stripped.osm --height-grid auto --pcg gem.json -o /dev/null
    python3 gem_levels.py city.osm gem.json

Storeys are the drawn wall height / 3 m (the grid's, or the default where it has none).
"""
import json
import re
import sys

TAGS = r'\s*<tag k="(building:levels|height|roof:levels)" v="[^"]*"\s*/>'


def main(argv):
    if argv[1] == "--strip":
        with open(argv[2]) as f, open(argv[3], "w") as out:
            out.write(re.sub(TAGS, "", f.read()))
        return
    osm = open(argv[1]).read()
    gem = json.load(open(argv[2]))
    g = {b["way"]: b for b in gem["buildings"] if not b["part"] and b["way"]}
    rows = []
    for m in re.finditer(r'<way id="(\d+)"[^>]*>(.*?)</way>', osm, re.S):
        lv = re.search(r'k="building:levels" v="([\d.]+)"', m.group(2))
        w = int(m.group(1))
        if lv and 'k="building"' in m.group(2) and w in g and float(lv.group(1)) >= 1:
            h = g[w]["top_z"] - g[w]["min_z"]
            rows.append((float(lv.group(1)), round(h / 3.0)))
    n = max(1, len(rows))
    print(f"{len(rows)} mapped buildings")
    print(f"within one storey {sum(abs(s - l) <= 1 for l, s in rows) / n:.0%}, "
          f"exact {sum(s == l for l, s in rows) / n:.0%}, "
          f"mean error {sum(abs(s - l) for l, s in rows) / n:.2f} storeys")
    for thr in (3, 4):
        tp = sum(l >= thr and s >= thr for l, s in rows)
        fp = sum(l < thr and s >= thr for l, s in rows)
        fn = sum(l >= thr and s < thr for l, s in rows)
        print(f">= {thr} storeys: precision {tp / max(1, tp + fp):.2f}, "
              f"recall {tp / max(1, tp + fn):.2f}")


if __name__ == "__main__":
    main(sys.argv)
