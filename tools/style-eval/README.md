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
