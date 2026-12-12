# Style evaluation (does Fl0wers pick the right building style?)

A small hand-labelled test set and the scripts that made it. Research tool, not part of the binary.

- `style_labels.json` – 39 buildings in Sultanahmet (Istanbul) and Odunpazarı (Eskişehir),
  labelled by eye from Mapillary street photos (CC BY-SA 4.0) in December 2026:
  `ottoman_house` 15, `modern` 14, `mosque` 8, `kulliye` 2 (scored).
  One building with conflicting labels is left out when scoring.
- `data/*.osm.gz` – the OpenStreetMap extracts the labels refer to (© OpenStreetMap contributors, ODbL).
- `label_sheets.py` (360° panoramas) and `label_persp.py` (ordinary photos) – for each building,
  pick the photo that sees it best and crop it with the map outline drawn on it, as numbered
  contact sheets to label.
- `score.py` – compares `fl0wers build --styles-report` output with the labels.

```sh
gunzip -k data/*.osm.gz
fl0wers build data/sultanahmet.osm --styles-report s.json
fl0wers build data/odunpazari.osm --styles-report o.json
python score.py style_labels.json sultanahmet=s.json odunpazari=o.json
```

Results:

| Version | Correct style | Harmful (e.g. balconies on a mosque or an Ottoman house) |
| --- | --- | --- |
| 0.6 (style foundation) | 8 / 39 = 21% | 0 |
| 0.7 (Ottoman house, külliye, historic-quarter context) | 24 / 39 = 62% | 1 (a 48 m² külliye part drawn as a house) |

What limits it: in Sultanahmet, Ottoman houses and modern 4–6 storey buildings stand side by
side, and the map tells them apart in no way (both `building=yes`, similar size, no storey
count). 13 of the 15 modern buildings are drawn as Ottoman houses. Telling them apart needs a
signal the map does not carry: storey counts, building heights from another dataset, or the
street photos themselves.

## Phase 3: hold-out test on modern Turkey (`holdout.py`)

Street photos are too few for modern areas (7 usable buildings in Kayaşehir, night shots in
OSTİM), so phase 3 is measured differently: buildings whose type the map already gives
(`building=industrial`, `apartments`, `office`, `school`, ...) are the answer key. `holdout.py`
erases those types (and names, shop/office/amenity tags) from a copy of the map, builds it, and
compares the style Fl0wers picks with the erased type. Land-use areas, storey counts and shapes
stay — what Fl0wers would have for an untyped building.

```sh
for f in data/{gecekondu_altindag,toki_kayasehir,cumhuriyet_bakanliklar,sanayi_ostim,plaza_levent}.osm.gz; do gunzip -k $f; done
python holdout.py fl0wers data/gecekondu_altindag.osm data/toki_kayasehir.osm \
  data/cumhuriyet_bakanliklar.osm data/sanayi_ostim.osm data/plaza_levent.osm
```

| Area (1 km²) | 0.7 | Phase 3 first step |
| --- | --- | --- |
| Altındağ, Ankara | 0/17 = 0% | 14/17 = 82% |
| Kayaşehir, İstanbul (TOKİ) | 65/83 = 78% | 75/83 = 90% |
| Bakanlıklar, Ankara | 53/133 = 40% | 60/133 = 45% |
| OSTİM, Ankara | 0/751 = 0% | 739/751 = 98% |
| Levent, İstanbul | 6/69 = 9% | 26/69 = 38% |
| All | 124/1053 = 12% (harmful 9) | 914/1053 = 87% (harmful 9) |

By kind: industrial 100%, house 83%, public 77%, apartment 75%, commercial 27%, office 14%.
Offices in Kızılay and Levent look like their neighbours in every way the map shows (same
size, same shopping-street land use, similar storeys), so most are drawn as shops with flats
above.

### Offices (December 2026)

Rules added: an `office=*` (not `government`) or `building:office=yes` tag on the building
outline means an office anywhere; in a commercial zone a 5–7 storey building is an office only
with a footprint of 500 m² or more among four or more big neighbours (other mid-rise blocks
stay shops below, flats above).

Three office districts were added to measure this (`data/ofis_maslak`, `ofis_levent`,
`ofis_cukurambar`, 900 m around a point, OSM 12.12.2026). Tagged offices are rare in Turkey:
across 4,182 buildings, 17 outlines carry `office=*`, 12 are `building=office` and none
`building:office=yes`. `FL0WERS_KEEP_TAGS="office building:office" FL0WERS_TAG_TRUTH=1`
keeps those tags and scores the tagged buildings as offices.

| | main | these rules |
| --- | --- | --- |
| 7 earlier areas, all | 915/1063 = 86% (harmful 10) | 925/1063 = 87% (harmful 4) |
| 7 earlier areas, apartment | 125/166 = 75% | 123/166 = 74% |
| 7 earlier areas, office | 7/51 = 14% | 16/51 = 31% |
| 3 office areas, office (tags erased) | 3/12 = 25% | 5/12 = 42% |
| 3 office areas, office (tags kept) | 5/26 = 19% | 16/26 = 62% |

The Phase 3 target (80% in every area) is still not met: without tags, most offices look
like shops-with-flats in the map.

```sh
for f in data/ofis_*.osm.gz; do gunzip -k $f; done
FL0WERS_KEEP_TAGS="office building:office" FL0WERS_TAG_TRUTH=1 \
  python holdout.py fl0wers data/ofis_maslak.osm data/ofis_levent.osm data/ofis_cukurambar.osm
```

## Phase 5: style from street photos (`photo_style.py`)

Each labelled building's photo crop (clean crops saved by `label_persp.py` / `label_sheets.py` as
`crops/<way id>.jpg`) is shown to CLIP (ViT-B/32, OpenAI weights, via `open_clip`, zero-shot)
with a few fixed descriptions per style, written once before the first run. Where the photo is
sure (p ≥ 0.6) it decides; elsewhere the map rules do. `--write` saves the photo's choices as
`{"<way id>": "<style id>"}` for `fl0wers build --style-file` (MCP: `style_file_path`).

| On the 39 labelled buildings | Correct | Harmful |
| --- | --- | --- |
| Map rules (0.7–0.8) | 24 = 62% | 1 |
| Photo alone | 26 = 67% | – |
| Photo if sure, else rules | 29 = 74% | – |
| Same, places of worship left to the map (as written to Fl0wers) | 31 = 79% | 0 |

The worship rule was added after seeing the first result (two mosques were taken for other
buildings by the photo), so 74% is the honest first-run number; both clear the phase 5 gate
(10 points above the rules). 39 buildings is a small set: one building is 2.6 points.
The photo mostly fixes Sultanahmet's modern buildings (7 of 15 now right) and still takes some
4–6 storey modern buildings for Ottoman houses.

### Photos in modern areas (`photo_holdout.py`)

The same model on the five modern test areas, where buildings typed in the map are the answer
key (67 typed buildings with a usable photo; `label_persp.py --loose` also takes tall buildings
seen only in part). These photos are mostly dashcam frames, many at night, and the model does
badly on its own: OSTİM workshops with shop signs look like stores to it.

| On 67 typed buildings with a photo | Correct |
| --- | --- |
| Map rules, type erased | 54 = 81% |
| Photo alone | 23 = 34% |
| Photo if sure, else map | 24 = 36% |
| Photo only where it is sure **and the map is unsure** (confidence ≤ 0.6), else map | 56 = 84% |

So the photo is now used only where the map's own choice is unsure (the historic-quarter
guesses, plain buildings); a land-use or type-based choice stays. On the 39 historic-area
buildings this changes nothing (still 79%). Both rules (worship stays with the map, unsure map
only) were added after seeing results; the first-run numbers are kept above.

Labelling more buildings by eye in the modern areas was tried and dropped: of ~190 photo crops,
most are night or blurred dashcam frames, or the camera position is too far off for the map
outline to land on the right building.

## Settlement age as a style hint (`--settled`)

DLR's World Settlement Footprint Evolution gives the year each 30 m spot was first built up
(1985-2015, CC BY 4.0). For buildings whose map gives neither type nor height it marks new
districts: a block in a district built up from 2003 on, among similar blocks, is drawn as a
TOKİ block; a mid-size building in a district built up from 1995 on as an apartment block.
Old districts (1985 = "by 1985") get no hint. Hold-out test (`FL0WERS_EXTRA="--settled
<tile>.tif"`; `FL0WERS_ERASE_LEVELS=1` also erases storey counts, the common case in Turkey):

| Area | storeys kept: without / with | storeys erased: without / with |
| --- | --- | --- |
| Kayaşehir (TOKİ) | 75/83 / 75/83 | 10/83 = 12% / **69/83 = 83%** |
| Altındağ, Bakanlıklar, OSTİM, Levent | unchanged | unchanged |

No building was made harmful by it.
