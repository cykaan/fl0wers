# Heights from above in historic quarters (22 Dec 2026)

In Turkey a small building of unknown type among historic landmarks is drawn as an old Ottoman
house. Many such quarters were rebuilt in concrete (Kadıköy, Trabzon), and the map rarely says
which building is which. `gem_levels.md` had left historic quarters out, because another height
dataset (3D-GloBFP) put timber houses at 20-35 m. Is GEM-15 good enough there?

Test: 12 quarters (Kadıköy, Galata, Balat, Süleymaniye, Üsküdar, Sultanahmet, Kaleiçi, Trabzon,
Odunpazarı, Safranbolu, Bursa, İzmir), map heights removed, against the buildings whose storeys
the map gives (58 with 4 or more, 50 with fewer), and against the photo labels
(`style_labels.json`: 15 old houses, 14 modern buildings taken by this rule).

| a block of flats when... | right, mapped storeys | low ones wrong | right, labels | old houses wrong |
|---|---|---|---|---|
| never (before) | 46% | 0 | 52% | 0 |
| it measures 4 storeys or more | 79% | 19 | 62% | 4 |
| it measures 5 or more | 80% | 13 | 59% | 1 |
| it and the middle one within 100 m measure 4.5 or more | 79% | 14 | 52% | 0 |

The last one is the rule: as good on storeys, and it leaves the kept quarters alone. The
finished program (`quarter_heights.py`) gives 80%, 13 low ones wrong; 2,722 of 6,691 buildings
change: Kadıköy 453 of 582, Trabzon 636 of 1,121, Kaleiçi 22 of 687, Odunpazarı 1 of 45,
Safranbolu none of 12.

Limits:
- The threshold was picked on the same buildings it is scored on, and buildings with mapped
  storeys are few and lean to the tall side; the differences between the rules above are small.
- The 4-storey concrete hotels among Sultanahmet's old houses read like the houses (3-4.5
  storeys): 13 of the 14 stay old houses.
- Galata's stone blocks of the 19th century get the right height but the modern block's look.
