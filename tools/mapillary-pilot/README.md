# Mapillary facade pilot (research tool, not part of the Fl0wers binary)

> **Research tools.** These scripts are the street-photo research pipeline behind
> `--evidence`: they work, but are not polished programs. Folders and files come from
> environment variables (see `paths.py`): `FL0WERS_PILOT_DIR`, `FL0WERS_PANO_DIR`,
> `FL0WERS_PANO_META`, `MAPILLARY_TOKEN_FILE` and others. Get your own Mapillary token at
> https://www.mapillary.com/dashboard/developers and keep it in a file outside the repository.
> The `train/` scripts use Ultralytics YOLO (AGPL-3.0) for research only; the engine's main
> path does not depend on them.

Turns street-level panoramas into facade evidence that `fl0wers build --facade-evidence` reads.
Everything runs on a server; nothing has to be installed on the user's computer.

Pipeline (Malatya pilot paths are hard-coded at the top of each script):

0. `sfm_cluster.py` (new, replaces step 1) – takes Mapillary's own OpenSfM reconstruction
   (`sfm_cluster` on each image) instead of triangulating our own: converted from its
   topocentric frame on the WGS84 ellipsoid (not a sphere), cached compressed. Each camera's
   height above the ground is measured from the cluster points under it (heights are compared
   only inside one cluster). Pilot: 9 clusters, **464,768 points (was 9,024)**, all 54 cameras
   placed, camera height median 2.16 m (1.81–3.46 m; 4 implausible ones fall back to their
   cluster's median). Set `FL0WERS_POINTS` / `FL0WERS_CAMS` to use them in the later steps.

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

Measured results with Mapillary's cloud: walls measured **74 (was 11)**; on the walls both
clouds measure, two photos of the same wall disagree by a median **0.10 m (was 0.35 m)**,
10/12 pairs within 0.5 m; over all 40 pairs now testable, 0.57 m, 19/40.

`register.py` (after Arnis) slides each panorama's cloud over a distance map of the OSM
outlines (coarse then fine, +-3 degree turns, strict acceptance) and moves the cloud, never
the map. Pilot: 11 of 54 cameras accepted, all with a similar shift (about 2 m west, 6 m
south). It helps where a wall has no measured plane (photos on the OSM plane: median
disagreement 1.70 -> 0.93 m with one shift per cluster), but it **hurts** the measured-plane
path (0.57 -> 1.5-1.7 m), because Mapillary's clusters already agree with each other and
moving some of them breaks that, while the Malatya map itself is off. So: measured planes in
the raw Mapillary frame (default); registration only for areas whose map is trusted.
`FL0WERS_REGISTER=register.json` turns it on in `geo.load_cams`.

Other steps after Arnis (pilot measurements):
- `visibility.py` – choose photos per wall from camera positions before downloading (in
  front, 4-35 m, < 60 deg off square, > 12 deg wide, 9-point line of sight past every
  outline), then blur/night/exposure gates on 512 px previews. Pilot: 48 walls in reach,
  48 of the 54 (hand-picked) panoramas needed, all previews pass.
- `fuse.py` – up to three photos of a wall lined up by phase correlation (dropped over
  1.5 m, single best view when the residual is over 0.75 m), exposure matched in OkLab,
  weighted per-pixel median, holes under 1.5 m filled. Pilot: on 3 walls the third photo was
  1.9-5.6 m off and dropped; with two photos left the median mostly keeps the best view, so
  parked cars only vanish where three photos agree.
- `make_evidence.py` – each wall gets `confidence` (geometric mean of pose, plane, frontal
  view, distance, window coverage, view count, sky) and `tier` A/B/C; the engine leaves C
  walls to the style pack. The 7 kept pilot walls all rate A (they already passed the strict
  filters). Credit lines in the form Mapillary asks for go into the .glb (`photo_credits`).
- `fl0wers openings` (Rust, in the engine) – the rule-based window/door/shop finder that
  replaces the AGPL detector on the main path; first version, still to be tuned on a
  hand-labelled golden set.

Measured results (pilot, own cloud):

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
