# Fl0wers roadmap: draw every kind of building in its own style

> **Open to contributors.** Fl0wers is complete as of v0.11.2 and its maintainer adds no new
> features. The phases below that are still open (Phase 3, Turkey's modern range, and Phase 5,
> learning style from photos, beyond its first step) are left for other contributors to take on;
> their gates and measures stay as written. Open an issue saying which part you take, then a pull
> request.

Today every building without a clear type is drawn with one "modern apartment" rule set,
so historic Ottoman houses around Sultanahmet got 1,332 balconies. In that 220 m area,
290 of 307 buildings are tagged only `building=yes`; 4 have `start_date` and none has
`building:architecture`. The style must usually be inferred, not read.

## Principles

- Decide first, draw second: every building gets a type + style, a confidence and the reason.
- Evidence order: street photos > explicit tags (`building:architecture`, `building=*`,
  `historic`, `heritage`, `start_date`, `building:material`, `roof:material`) > context
  (country/region, historic district, neighbours) > form (footprint, storeys, courtyard,
  domes) > the region's most common type.
- Unsure means plain: a wrong detail (balconies on a mosque) looks worse than a missing one.
- Styles are data, not code: a new style is one file, which an AI agent can write too.

## Architecture

1. Style detection (new): type, style, confidence, reason per building.
2. Style packs (files): storey height, window shape and spacing, balcony rule, roof, eaves,
   materials, palette.
3. Facade grammar: building → storeys → bays → elements; ground floor, middle, attic.
4. Element library: rectangular / round / pointed-arch windows, oriel (cumba), eaves,
   arcade, cornice, shutters, curtain wall, sawtooth roof.

## Phases (each closes only when its gate is measured)

| Phase | Scope | Gate |
| --- | --- | --- |
| 1. Style foundation (done in 0.6) | detection layer, style file format, current apartment + mosque rules as files, "unsure = plain", style + reason in the report | Malatya and Sultanahmet same or better; zero balconies on mosques and historic buildings |
| 2. Turkey's historic fabric (closed at 62%: drawing done in 0.7, gate not met, accepted) | Ottoman house (cumba, wide eaves, tall narrow windows, hipped tile roof); külliye buildings (medrese, han, hamam, türbe: arcades, rows of domes); context signals | 80% correct style on the Sultanahmet + Safranbolu test set |
| 3. Turkey's modern range | gecekondu, mass housing, early Republic public buildings, industrial, malls, office towers; L/U hipped roofs, sawtooth, mansard | 80% on 5 test areas; 1 km² still builds in under 1 s |
| 4. World styles + agent-written styles (done in 0.8) | churches, European city blocks, Soviet panel blocks, Mediterranean, North American houses, rural; MCP tools to define, apply and preview a style | an agent writes a described style (e.g. a Safranbolu house) as a file and applies it |
| 5. Learning style from photos (gate met, first step) | style classifier from street photos, regional priors from photos, East Asian and other regional styles | on buildings with photos, style accuracy at least 10 points above rules |

## Phase 1 result

| Area | Balconies before | After | Styles |
| --- | --- | --- | --- |
| Sultanahmet, 220 m | 1,332 | 0 | 81 mosque (incl. parts), 195 plain, 9 generic |
| Malatya pilot | 926 | 720 | 9 apartment, 11 shop + homes, 1 mosque, 18 plain |
| Synthetic sample | 570 | 490 | 41 apartment, 9 house, 13 shop, 6 mosque, 1 generic, 5 plain |

No mosque, mosque part or historic building gets balconies. The cost: 18 Malatya buildings
with neither a type nor a height in the map are drawn plain; most are probably apartment
blocks, which phase 2's context signals (region, neighbours, footprint) should recognise.

## Phase 2 result (0.7)

Drawing: Ottoman house and külliye styles, jetties, eaves, painted walls, roof domes, arcades.
Test set: 39 buildings labelled from street photos in Sultanahmet and Odunpazarı (Safranbolu
was dropped: only 20 buildings are mapped in its old town). Correct style 21% → 62%, one
harmful choice. The 80% gate is not met: Sultanahmet's modern buildings and Ottoman houses
look the same in the map, and 13 of 15 modern ones are drawn as Ottoman houses. Next step
under discussion: a signal from outside the map (storey counts or heights from another
dataset, or the street photos) — see `tools/style-eval/README.md`.

Heights from another dataset (tried after 0.7): Microsoft's footprints have no heights in
Turkey; 3D-GloBFP does, and separates the two styles in Odunpazarı but not in Sultanahmet
(Ottoman houses estimated at 20–35 m), where it made things worse (harmful 1 → 8). Heights are
now an input (`--heights`) that raises buildings but does not choose styles; the score stays
62%. Details: `tools/heights/README.md`.

## Phase 3 baseline (before any change)

Five 1 km² test areas (OSM, Dec 2026), each built in under 0.25 s, so the speed gate holds today.

| Area | Buildings | Map says | Fl0wers draws today |
| --- | --- | --- | --- |
| Altındağ, Ankara (gecekondu) | 884 | 819 `yes`, 19 with storeys | 409 plain, 392 Ottoman house (castle landmarks make it a "historic quarter") |
| Kayaşehir, İstanbul (TOKİ) | 130 | 65 `apartments`, 70 with storeys | 65 apartment, 36 plain |
| Bakanlıklar, Ankara (early Republic) | 356 | 208 `yes`, 42 `office`, 122 with storeys | 174 plain, 89 apartment, 54 generic, 26 Ottoman house |
| OSTİM, Ankara (industrial) | 793 | 704 `industrial`, 1 with storeys | 622 generic, 108 shop + homes |
| Levent, İstanbul (towers, malls) | 841 | 766 `yes`, 19 with storeys | 778 plain |

## Phase 3, first step

New styles: industrial hall (one 6 m storey, high strip windows, roller doors), store / mall,
office (ribbon windows), public building (tall windows, portal, hipped roof). Styles may now set
their own storey height and assumed storeys. New context: the land-use area a building stands in
(industrial estate, shopping street, residential area, school or hospital site).

Measured on the five areas with the hold-out test (`tools/style-eval/README.md`): 12% → 87%
correct overall; per area 82%, 90%, 45%, 98%, 38%. The gate (80% in every area) is met in three
of five; offices in shopping streets (Kızılay, Levent) are the gap.

Second step: gecekondu (a dense patch of very small houses: one or two low storeys, small
windows, low tile roof), TOKİ tower block (8+ storeys, compact, two-tone render, few balconies)
and sawtooth roofs on workshop halls. New context: the neighbourhood's grain (how many buildings
stand within 60 m, and their median size). Scores unchanged (87%; phase 2 still 62%); every
area still builds in under 0.1 s. Mansard roofs followed (steep attic band under a low hipped top; used by the European city block). Offices in shopping streets are still open.

![Gecekondu](docs/phase3_gecekondu.png)
![TOKİ](docs/phase3_toki.png)

![OSTİM](docs/phase3_ostim.png)

## Phase 4 result (0.8)

World styles as files: church (also chosen for Christian places of worship instead of the mosque
style), European city block, Soviet panel block, Mediterranean house, timber-frame house. They
are picked from `building:architecture` (and aliases) or set by the caller; picking them from
the country alone is left for later, since one country holds many styles.

Agents can now write styles: `list_styles` (styles + the file format + an example),
`define_style` (checked, refused with a clear message if wrong), `preview_style` (a made-up
street of four buildings), and `build_level` with `style` / `style_for`. CLI: `--style`,
`--style-for`, `--list-styles`.

Gate met: driving the MCP server as an agent would, a "Safranbolu house" was written from a
two-sentence description (closed stone ground floor with small windows, two white upper storeys
with paired tall windows projecting on every open side, wide-eaved hipped roof), previewed, and
applied to Safranbolu's old town (16 houses; mosques keep their own style):
`tools/style-examples/safranbolu_house.json`.

![Safranbolu](docs/phase4_safranbolu.png)

Right-angled L, T, U and Z outlines now get hipped and gabled roofs too: the outline is covered
with up to four rectangles, each with its own roof, meeting like a cross roof. Outlines that are
neither convex nor right-angled still fall back to a flat roof.

## Phase 5, first step

A zero-shot image model (CLIP) looks at each building's street photo and picks a style; where it
is sure it overrules the map rules, places of worship stay with the map. On the 39 hand-labelled
buildings: 62% → 79% correct (74% on the first, untouched run), harmful choices 1 → 0. Gate
(10 points above rules on buildings with photos) met. The model runs as a separate tool
(`tools/style-eval/photo_style.py`, Python, ~350 MB of weights) and hands Fl0wers a file
(`--style-file`); Fl0wers itself stays small. In the modern test areas the photos (mostly
night dashcam frames) are poor and the model alone is wrong two times in three, so it may now
overrule only map choices that are themselves unsure: 81% → 84% there, 79% unchanged in the
historic areas. Still to come: more labelled buildings, offices
in shopping streets, regional priors from photos.

## Engine packages

Unreal first (PIAP runs on Unreal): GLB + markers in UE centimetres + an editor Python script
(PlayerStarts, tagged TargetPoints, NavMeshBoundsVolume, collision). Godot and Unity get the same
package. Unreal script tested in UE 5.7 (all markers land on the ground, collision on, re-run
replaces); CI also dry-runs it. Godot package run in Godot 4.3, headless (`tools/godot-check`):
collision on every mesh, navigation baked, every marker in its group, spawns on the ground;
the climb height now matches Godot's navigation cells. Unity not yet tried in its editor.
Next: a runtime loader (Blueprint/C++ reading the manifest) and World Partition for big areas.

## Measures

- Hand-labelled test set: at least 30 buildings per style.
- Wrong-detail count (balconies on mosques, historic houses, industrial buildings): zero.
- Photo vs. Fl0wers side-by-side sheet regenerated on every release.
- The style layer may add at most 20% to build time.

The Turkish working copy of this roadmap, with diagrams, is kept as a shared doc.
