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

Grid heights are footprint means, so under a pitched roof the walls now stop a third of the
roof's height below the grid height (not the whole roof height).
