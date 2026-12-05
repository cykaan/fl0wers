# Building heights from other datasets

`fl0wers build --heights <file.json>` (MCP: `heights_path`) fills in building heights where the
map has neither `height` nor `building:levels`. File format:

    {"source": "credit line", "buildings": {"<OSM way id>": <metres>, ...}}

Two importers write it:

- `globfp_heights.py` – 3D-GloBFP (Che et al. 2024, CC BY 4.0), worldwide incl. Turkey.
  Tiles: `grid/world_grid.shp` from https://zenodo.org/records/11397014, files on figshare
  (~100 MB per tile). Needs `pip install pyshp`.
- `ms_heights.py` – Microsoft Global ML Building Footprints (CDLA-Permissive-2.0). Fetches its own
  tiles. Has heights in North America, Western Europe and parts elsewhere, **none in Turkey**
  (checked Dec 2026: ~770k Turkish footprints, 0 heights).

## What we learned (Dec 2026, tools/style-eval)

3D-GloBFP heights were tried as a signal for the building style (modern vs Ottoman house):

| | Ottoman houses | modern buildings |
|---|---|---|
| Odunpazarı (Eskişehir) | 9–13 m | 23 m |
| Sultanahmet (Istanbul) | 12–35 m (median ~22) | 18–36 m (median ~28) |

In Eskişehir they separate well; in old Istanbul they don't (2–3 storey wooden houses estimated
at 20–35 m), and using them raised wrong-and-harmful style choices from 1 to 8 of 39. So the style
is chosen from the map alone, and a dataset height that contradicts a low-rise style
(ottoman_house, house: over 3 storeys) is dropped. Heights still raise buildings whose style
allows it.
