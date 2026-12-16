# GEM-15 heights as a style signal (Malatya, 2026-12-16)

Most buildings in Turkish OpenStreetMap data have neither a type nor a storey count, so
Fl0wers drew them plain. GEM-15 (Google's 15 m building height grid, `--height-grid auto`)
gives a height for nearly all of them. Is it good enough to say "this is a block of flats"?

Test: Malatya, every building with `building:levels` in the map, rebuilt with the height
tags removed so only GEM-15 speaks (`gem_levels.py`). 166 buildings had a grid height.

| question | precision | recall |
|---|---|---|
| 3 or more storeys | 0.93 (104 right, 8 wrong) | 0.78 |
| 4 or more storeys | 0.94 (89 right, 6 wrong) | 0.70 |

The exact storey count is poor (26% within one storey; GEM tends to read a storey low), so it
is used only for the yes/no question, and conservatively.

Rule (style.rs): in Turkey, a building with no type and no height in the map, outside a
historic quarter, 100-1200 m², whose grid height is 3.5 storeys or more, is drawn as an
apartment block at confidence 0.55, with the reason in `--styles-report`.

Why not before: 3D-GloBFP heights were tested the same way in old Istanbul and put 2-3 storey
wooden houses at 20-35 m (see the comment in build.rs). Historic quarters stay excluded.

Grid heights are footprint means, roof included (see the second pass below for how they
become storeys).

## Storey counts (same day, second pass)

The drawn storey count matched the map within one storey for only 37% of Malatya's mapped
buildings (exact 14%, mean error 2.3 storeys). Looking at the cells under each building:

- The worst misses are buildings mapped in 2024-25 (way ids 15xxxxxxxx): blocks rebuilt after
  the 2023 earthquake, which GEM-15 still sees as bare ground (2.5-5 m). A large footprint
  (200 m² or more) that the grid puts under 5 m is now not trusted; the usual guess is used.
- A grid height is a mean over the footprint, roof included. The roof's own mean is taken
  off (half the rise of a gable or lean-to, a third of a hip or pyramid, two thirds of a
  dome; at least 1.5 m for parapets and roof clutter), the rest is rounded to whole storeys,
  and the walls carry exactly that many floors (before: h / 3 with a third of any roof off).
- Other estimators (highest cell, coverage-weighted mean, cell mean / coverage) and a fitted
  metres-per-storey were tried on held-out halves; none beat the 75th percentile by more
  than noise, so it stays.

| drawn storeys vs map | within 1 | exact | mean error | 4+ storeys precision / recall |
|---|---|---|---|---|
| before (212 buildings) | 37% | 14% | 2.29 | 0.95 / 0.53 |
| after (216 buildings) | 50% | 16% | 2.05 | 0.95 / 0.58 |

What is left is mostly the grid itself: 15 m cells over small buildings, and rebuilt
quarters. Exact storey counts need the map (`building:levels`) or street photos
(`--facade-evidence`).
