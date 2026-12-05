# Mapillary facade pilot (research tool, not part of the Fl0wers binary)

Turns street-level panoramas into facade evidence that `fl0wers build --facade-evidence` reads.
Everything runs on a server; nothing has to be installed on the user's computer.

Pipeline (Malatya pilot paths are hard-coded at the top of each script):

1. `sfm_points.py` – matches SIFT features between neighbouring panoramas of one capture run and
   triangulates them with the camera poses Mapillary computed: a 3D point cloud of the facades
   (pilot: 9,024 points, median ray gap 0.24 m).
2. `wallmeasure.py` – compares every OSM wall with that point cloud: the real wall plane (offset
   along the wall normal), whether the map draws the wall turned, and **relief** – parts of the
   facade that stand out (bay windows, projecting entrance blocks) or sit back, per height band.
   Pilot: 11 walls measured; the map was 1.3–4.8 m off on all of them (much of central Malatya was
   rebuilt after the 2023 earthquake and the map lags behind).
3. `run_facades2.py` – for each wall, best panorama, rectified **on the measured plane** when there
   is one; a second photo checks the result (`view_agreement`); walls where both photos put the
   texture within 0.5 m of each other are `anchored` (windows used at their true positions).
   Windows / doors / shop fronts: open-vocabulary detector. Balconies: union of a detector trained
   on the CMP facade database (`train/`) and the open-vocabulary one; glazed vs open per balcony.
4. `make_evidence.py` – keeps trustworthy walls (level storey rows, window grid completion,
   storey counts) and writes the evidence JSON with `anchored`, `balconies` and `relief`.

Measured results (pilot):

| Check | Before | After |
| --- | --- | --- |
| Two photos of the same wall disagree by (median, 17 pairs) | 1.75 m (map plane) | 0.35 m (measured plane) |
| Pairs within 0.5 m | 2 / 17 | 11 / 17 |
| Balconies on 17 hand-counted Malatya walls (89 balconies): precision / recall | 0.67 / 0.56 (zero-shot only) | 0.68 / 0.70 (combined) |
| Balconies both detectors agree on: precision | – | 0.89 |

The CMP-trained detector alone scores well on CMP's own held-out facades (balcony mAP50 0.79,
window 0.92) but transfers poorly to Turkish apartment balconies seen from the street, which is
why it is combined with the zero-shot detector. The next real gain needs a few hundred hand-drawn
boxes on Malatya-like facades. Known false positives: French-window railings, shop signs.

`align.py` (corner-to-edge registration) was tried first and did not generalise (the map itself is
off); it is kept for reference. `consistency*.py` measure cross-photo agreement.

Training (`train/`): `make_yolo.py` converts the CMP base set (378 facades) from its pixel label
maps into boxes (window, door, balcony, shop); `train.py 30 cmp30` trains YOLO11n on CPU (~1 h).
`malatya_balcony_eval_counts.json` holds the hand counts used above.

Licences: Mapillary images are CC BY-SA 4.0; credit the photographers (the evidence file lists them
and Fl0wers writes them into the GLB). CMP facade database: CC BY-SA (Tylecek & Sara, GCPR 2013).
The detector stack (Ultralytics YOLO / YOLOE) is AGPL-3.0, which is why this stays a separate
research tool; a production detector should use a permissively licensed model.
