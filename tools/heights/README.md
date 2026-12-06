# Building heights from other datasets

`fl0wers build --heights <file.json>` (MCP: `heights_path`) fills in building heights where the
map has neither `height` nor `building:levels`. File format:

    {"source": "credit line", "buildings": {"<OSM way id>": <metres>, ...}}

Importers that write it:

- `globfp_heights.py` – 3D-GloBFP (Che et al. 2024, CC BY 4.0), worldwide incl. Turkey.
  Tiles: `grid/world_grid.shp` from https://zenodo.org/records/11397014, files on figshare
  (~100 MB per tile). Needs `pip install pyshp`.
- `gba_heights.py` – GlobalBuildingAtlas (TUM 2025), per building, worldwide. **CC BY-NC 4.0:
  no commercial use.** The file it writes says so, `fl0wers build --heights` refuses it unless
  `--noncommercial` is given (MCP: `allow_noncommercial`), and the level is then marked
  non-commercial in its credits and `.glb` extras. Not for PIAP or anything sold.
  Data from Hugging Face (zhu-xlab/GBA.LoD1 + GBA.ODbLPolygon), ~2.6 GB per 5° tile.
- `obat_heights.py` – GHS-OBAT (EU JRC 2024, CC BY 4.0, commercial use allowed): every
  Overture footprint with a mean height from the 100 m GHS-BUILT-H grid, a use and a
  construction epoch; per-country CSVs (Turkey: 571 MB zip, 1.9 GB CSV).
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

## Height sources measured on Bakanlıklar, Ankara (Dec 2026)

Against the 113-117 buildings whose height (or storey count x 3 m + 1 m) the map already has
(`ndsm_eval.py`):

| Source | Licence | Commercial use | Mean error | Within 3 m |
| --- | --- | --- | --- | --- |
| GlobalBuildingAtlas | CC BY-NC 4.0 | no | 2.8 m (RMSE 4.5 m) | 72 / 113 |
| GHS-OBAT (`obat_heights.py`) | CC BY 4.0 | yes | 4.4 m (RMSE 8.2 m) | 58 / 122 |
| Fl0wers' default without data (3 storeys, 9 m) | – | – | 8.2 m | 11 / 122 |
| Copernicus GLO-30, surface minus cleaned ground | free incl. commercial | yes | 13.1 m (heights ~0: the 30 m model smooths buildings away) | 2 / 117 |

GLO-30 cannot give building heights. GHS-OBAT halves the error of Fl0wers' default and may be
used commercially, but it only knows the average of each 100 m square, so single towers and
low houses among blocks come out wrong (correlation 0.21 against GBA's 0.59). Per-building
heights that may be used commercially in Turkey come, for now, from OpenStreetMap itself and
from Fl0wers' own street-photo step (storey counts from Mapillary photos, CC BY-SA 4.0).
