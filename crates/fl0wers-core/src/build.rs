// SPDX-License-Identifier: MIT OR Apache-2.0
//! Turn OSM data into a scene: buildings (real footprints, parts, courtyards, roof
//! shapes, colours), roads, trees and ground.

use crate::evidence::Evidence;
use crate::facade::{self, EdgeEvidence, FacadeMeshes};
use crate::mesh::{self, Mesh};
use crate::osm::{OsmData, Tags};
use crate::roof::{self, RoofShape, P2};
use crate::style;
use crate::towers;
use std::collections::{BTreeMap, HashMap};

/// Display colour (sRGB, 0..1) plus roughness for one material.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub color: [f32; 3],
    pub roughness: f32,
}

/// A material by name, colour and roughness (for other modules adding parts).
pub fn material(name: &str, color: [f32; 3], roughness: f32) -> Material {
    mat(name, color, roughness)
}

fn mat(name: &str, color: [f32; 3], roughness: f32) -> Material {
    Material {
        name: name.to_string(),
        color,
        roughness,
    }
}

const C_GROUND: [f32; 3] = [0.46, 0.43, 0.36];
const C_ROAD: [f32; 3] = [0.22, 0.22, 0.23];
const C_PLASTER: [f32; 3] = [0.80, 0.76, 0.68];
const C_STONE: [f32; 3] = [0.86, 0.84, 0.78];
const C_TILE: [f32; 3] = [0.66, 0.33, 0.22];
const C_FLAT_ROOF: [f32; 3] = [0.58, 0.57, 0.55];
const C_WHITEWASH: [f32; 3] = [0.95, 0.95, 0.93];
const C_LEAD: [f32; 3] = [0.52, 0.55, 0.58];
const C_TRUNK: [f32; 3] = [0.36, 0.26, 0.17];
const C_GLASS: [f32; 3] = [0.30, 0.38, 0.45];
const C_FRAME: [f32; 3] = [0.30, 0.31, 0.32];
const C_SLAB: [f32; 3] = [0.78, 0.77, 0.74];
const C_DOOR: [f32; 3] = [0.36, 0.24, 0.16];

#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub material: Material,
    pub mesh: Mesh,
}

#[derive(Debug, Default)]
pub struct Scene {
    pub parts: Vec<Part>,
    /// Walkability, cover, loot and spawn points (when `BuildOptions::gameplay`).
    pub gameplay: Option<crate::gameplay::Gameplay>,
    /// Data attribution written into exported files.
    pub attribution: String,
    /// Level as data for procedural tools (when `BuildOptions::pcg`), see `pcg_doc`.
    pub pcg: Option<serde_json::Value>,
    /// Written into the .glb's `extras`: where the level is on Earth (centre, ground height
    /// of z = 0, axes), data sources, and the recipe that rebuilds it.
    pub extras: serde_json::Value,
    /// Props: Sculta-TR models, each written once and placed many times (see `props`).
    pub props: Vec<crate::props::PropSet>,
}

impl Scene {
    /// A copy with everything above height `z` cut away (a doll's-house view for previews).
    /// Split every part (except building interiors, already one group per building) into
    /// square cells of `cell` metres on a grid fixed to the scene's 0,0, by triangle centre:
    /// `walls_c8b08a` becomes `walls_c8b08a__c0_m1` and so on. Engines can then load, cull and
    /// stream the level cell by cell (Unreal World Partition, Godot visibility ranges).
    pub fn chunked(&self, cell: f64) -> Scene {
        let mut out = Scene {
            parts: Vec::new(),
            gameplay: self.gameplay.clone(),
            attribution: self.attribution.clone(),
            extras: self.extras.clone(),
            pcg: self.pcg.clone(),
            props: self.props.clone(),
        };
        let key = |v: i64| {
            if v < 0 {
                format!("m{}", -v)
            } else {
                v.to_string()
            }
        };
        for p in &self.parts {
            if p.name.starts_with("interior_") || cell <= 0.0 {
                out.parts.push(p.clone());
                continue;
            }
            // flat ground is one big quad: lay it out again cell by cell
            if p.name == "ground" && p.mesh.tri_count() <= 4 {
                if let Some((lo, hi)) = p.mesh.bounds() {
                    let z = lo[2] as f64;
                    let (i0, i1) = (
                        (lo[0] as f64 / cell).floor() as i64,
                        (hi[0] as f64 / cell).ceil() as i64,
                    );
                    let (j0, j1) = (
                        (lo[1] as f64 / cell).floor() as i64,
                        (hi[1] as f64 / cell).ceil() as i64,
                    );
                    for j in j0..j1 {
                        for i in i0..i1 {
                            let x0 = (i as f64 * cell).max(lo[0] as f64);
                            let x1 = ((i + 1) as f64 * cell).min(hi[0] as f64);
                            let y0 = (j as f64 * cell).max(lo[1] as f64);
                            let y1 = ((j + 1) as f64 * cell).min(hi[1] as f64);
                            if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
                                continue;
                            }
                            out.parts.push(Part {
                                name: format!("ground__c{}_{}", key(i), key(j)),
                                material: p.material.clone(),
                                mesh: mesh::ground([x0, y0], [x1, y1], z),
                            });
                        }
                    }
                    continue;
                }
            }
            let pos = &p.mesh.positions;
            let mut cells: BTreeMap<(i64, i64), (Mesh, HashMap<u32, u32>)> = BTreeMap::new();
            for t in p.mesh.indices.chunks(3) {
                let c = [0, 1, 2].map(|k| pos[t[k] as usize]);
                let cx = ((c[0][0] + c[1][0] + c[2][0]) as f64 / 3.0 / cell).floor() as i64;
                let cy = ((c[0][1] + c[1][1] + c[2][1]) as f64 / 3.0 / cell).floor() as i64;
                let (m, map) = cells.entry((cx, cy)).or_default();
                for &i in t {
                    let j = *map.entry(i).or_insert_with(|| {
                        m.positions.push(pos[i as usize]);
                        m.normals.push(p.mesh.normals[i as usize]);
                        (m.positions.len() - 1) as u32
                    });
                    m.indices.push(j);
                }
            }
            for ((cx, cy), (mesh, _)) in cells {
                out.parts.push(Part {
                    name: format!("{}__c{}_{}", p.name, key(cx), key(cy)),
                    material: p.material.clone(),
                    mesh,
                });
            }
        }
        out
    }

    pub fn cutaway(&self, z: f32) -> Scene {
        let mut out = Scene {
            parts: Vec::new(),
            gameplay: None,
            attribution: self.attribution.clone(),
            extras: self.extras.clone(),
            pcg: self.pcg.clone(),
            props: self.props.clone(),
        };
        for p in &self.parts {
            let mut m = Mesh::default();
            let pos = &p.mesh.positions;
            for t in p.mesh.indices.chunks(3) {
                let v = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
                // clip the triangle against the plane z = cut (keep below)
                let mut poly: Vec<[f32; 3]> = Vec::new();
                for i in 0..3 {
                    let (a, b) = (v[i], v[(i + 1) % 3]);
                    let (ia, ib) = (a[2] <= z, b[2] <= z);
                    if ia {
                        poly.push(a);
                    }
                    if ia != ib {
                        let k = (z - a[2]) / (b[2] - a[2]);
                        poly.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, z]);
                    }
                }
                for k in 1..poly.len().saturating_sub(1) {
                    m.tri(poly[0], poly[k], poly[k + 1]);
                }
            }
            if !m.indices.is_empty() {
                out.parts.push(Part {
                    name: p.name.clone(),
                    material: p.material.clone(),
                    mesh: m,
                });
            }
        }
        out
    }

    pub fn tri_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.tri_count()).sum::<usize>()
            + self
                .props
                .iter()
                .map(|s| {
                    s.instances.len() * s.parts.iter().map(|p| p.mesh.tri_count()).sum::<usize>()
                })
                .sum::<usize>()
    }
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut acc: Option<([f32; 3], [f32; 3])> = None;
        for p in &self.parts {
            if let Some((lo, hi)) = p.mesh.bounds() {
                acc = Some(match acc {
                    None => (lo, hi),
                    Some((a, b)) => (
                        [a[0].min(lo[0]), a[1].min(lo[1]), a[2].min(lo[2])],
                        [b[0].max(hi[0]), b[1].max(hi[1]), b[2].max(hi[2])],
                    ),
                });
            }
        }
        acc
    }
}

#[derive(Debug, Clone)]
pub struct BuildOptions {
    /// Summer leaves, autumn colours, or winter (broadleaf trees bare).
    pub season: crate::trees::Season,
    /// Age or ruin the level (aged, abandoned, post-apocalyptic).
    pub ruin: Option<crate::ruin::Ruin>,
    /// Fixed (lat, lon) for the scene's 0,0 and, optionally, the ground height there (m above
    /// sea level) for 0 m: levels built with the same origin line up side by side.
    pub origin: Option<([f64; 2], Option<f64>)>,
    /// Treat `clip` as an exact tile: nothing past its edge, ground cut to the square, so
    /// neighbouring tiles meet without overlap.
    pub tile_exact: bool,
    /// Street objects seen in photos (lat, lon, tags), added where the map lacks them.
    pub street_objects: Vec<([f64; 2], crate::osm::Tags)>,
    /// Keep only what lies in a square of this half-size (m) around this (lat, lon); used for
    /// downloaded areas so long streets do not stretch the level.
    pub clip: Option<([f64; 2], f64)>,
    /// Keep everything in the file, even what lies beyond its `<bounds>` (by default a file
    /// with bounds is cut to them, a little wider, like a downloaded area). Stray points far
    /// from the rest of the map are left out when the file is read, whatever this says.
    pub whole_file: bool,
    /// Storeys assumed when OSM has neither `height` nor `building:levels`.
    pub default_levels: u32,
    /// Houses with no height get the storeys usual in their country (roofland.rs), not
    /// `default_levels`; turn it off when the caller chose `default_levels`.
    pub guess_house_storeys: bool,
    /// Fit measured heights, and the default for all buildings, to the storeys the map gives
    /// the buildings nearby (street.rs).
    pub nearby_storeys: bool,
    /// Take a guessed roof from the roofs the map gives the buildings nearby (street.rs).
    pub nearby_roofs: bool,
    /// Turn the ridges of houses built wall to wall along the street (row.rs).
    pub row_roofs: bool,
    /// Dormers on the pitched roofs of town buildings (dormer.rs). A guess.
    pub guess_dormers: bool,
    /// Fronts with sign and awning for the shops the map has as points (shops.rs). Their looks
    /// are a guess.
    pub guess_shop_fronts: bool,
    /// Rows of tables where the map says there is seating outside (terrace.rs), their number a
    /// guess.
    pub guess_tables: bool,
    /// Stalls on open-air markets (market.rs). A guess.
    pub guess_stalls: bool,
    /// Trees in parks the map has none of (parks.rs). A guess.
    pub guess_park_trees: bool,
    /// Metres per storey.
    pub level_height: f64,
    /// Default tree height in metres.
    pub tree_height: f64,
    /// Guess roof shapes when OSM has no `roof:shape` (small houses hipped,
    /// minarets conical, mosques domed, others flat).
    pub guess_roofs: bool,
    /// Generate windows, doors, shop fronts and balconies.
    pub facades: bool,
    /// Facade geometry detail.
    pub facade_detail: facade::Detail,
    /// Facades observed in street photos; they replace the rules on matching walls.
    pub evidence: Option<std::sync::Arc<Evidence>>,
    /// Building styles (built-in packs plus any added with `--style-pack`).
    pub styles: std::sync::Arc<style::StyleSet>,
    /// Styles set by the caller: per OSM way id, and one for every building that is not a
    /// place of worship (per-way wins). Ids must be in `styles`.
    pub style_for: BTreeMap<i64, String>,
    /// Compute the gameplay layer (walkable grid, cover, loot, spawns) and, with
    /// `gameplay_markers`, show it as small coloured posts in the scene.
    pub gameplay: bool,
    pub gameplay_markers: bool,
    /// Also describe the level as data for procedural tools (Unreal PCG and the like):
    /// footprints, heights, styles, street fronts, road centre lines, trees (Scene::pcg).
    pub pcg: bool,
    /// Enterable ground floors: door openings, rooms with partition walls (four-sided
    /// buildings with a door).
    pub interiors: bool,
    /// What each shop sells, by OSM way id (e.g. read from street photos), used where the map
    /// does not say; values like OSM `shop=*` (bakery, pharmacy, ...).
    pub shop_for: BTreeMap<i64, String>,
    /// Fit out only buildings within this many metres of a point (lat, lon), e.g. around the
    /// player's start; the rest stay closed. None: all of them.
    pub interiors_near: Option<([f64; 2], f64)>,
    pub style_all: Option<String>,
    /// Building heights from another dataset, used where the map has none.
    pub heights: Option<std::sync::Arc<crate::evidence::Heights>>,
    /// Real ground heights. Without it the ground is flat at z = 0.
    pub terrain: Option<std::sync::Arc<crate::terrain::Terrain>>,
    /// Satellite height grids measure roofs and tree tops: lower the ground under
    /// buildings and woods to the surrounding terrain (on by default).
    pub clean_ground: bool,
    /// Patches of grass, dry grass and rock on the open ground, placed by the ground's
    /// shape (on by default; see groundcover.rs).
    pub ground_cover: bool,
    /// Lane lines on roads (on by default; see lanes.rs). Off keeps every road plain asphalt.
    pub lane_markings: bool,
    /// Raised sidewalks along streets (on by default; see sidewalks.rs).
    pub sidewalks: bool,
    /// Guess a style where the map says nothing but footprint and neighbours speak (Turkish
    /// town blocks as apartments; on by default; see style.rs).
    pub guess_styles: bool,
    /// The St Andrew's cross sign on road crossings of a main line with no barriers mapped
    /// (on by default; see crossings.rs).
    pub guess_crossing_signs: bool,
    /// The standard painted markings on runways, taxiways and helipads (on by default; see
    /// aero.rs).
    pub guess_airfield_markings: bool,
    /// Speed limit signs where a road's limit changes (on by default; see speedsigns.rs).
    pub guess_speed_signs: bool,
    /// Pump islands (and, where none is mapped, a canopy) at fuel stations (on by default;
    /// see fuel.rs).
    pub guess_fuel_stations: bool,
    /// A fence and transformers in substation yards (on by default; see substation.rs).
    pub guess_substations: bool,
    /// Point machines and levers at railway switches (on by default; see switches.rs).
    pub guess_switch_machines: bool,
    /// Let a building part that hangs in the air down onto what is below it (gaps.rs).
    pub close_gaps: bool,
    /// Take the slim round parts of a mosque that say nothing of themselves for minarets.
    pub guess_minarets: bool,
    /// Bands of another stone across paved squares (paving.rs), hard ground between close
    /// town buildings (groundcover.rs).
    pub guess_paving: bool,
    /// Ventilation units and skylights on large flat roofs (bigroof.rs).
    pub guess_big_roofs: bool,
    /// Lean the towers known to lean (leaning.rs).
    pub known_leans: bool,
    /// Famous buildings in their own shape (landmarks.rs).
    pub known_landmarks: bool,
    /// Bridge decks lie at street level instead of 5 m and more above it, for games that walk
    /// on one level: no ramps, no stairs, and no railing across a street that passes below.
    pub low_bridges: bool,
    /// Ground, and sea where the coastline says so, at least over this area (south, west,
    /// north, east), however little the map has there.
    pub cover: Option<[f64; 4]>,
    /// Lay out great Turkish mosques the map gives only the outline of (ottoman.rs).
    pub guess_mosques: bool,
    /// Lawns, driveways and fences round detached houses (gardens.rs).
    pub guess_gardens: bool,
    /// Chimneys and garage doors (house.rs).
    pub guess_house_details: bool,
    /// On a level without terrain, let open water down below the ground (banks.rs).
    pub sink_water: bool,
    /// Canopy height map (Meta/WRI): adds the trees the map lacks and gives every tree its
    /// measured height.
    pub canopy: Option<std::sync::Arc<crate::canopy::Canopy>>,
    /// When each spot was first built up (WSF Evolution): a style hint for untyped buildings.
    pub settled: Option<std::sync::Arc<crate::settled::Settled>>,
    /// Props (fountains, statues, kiosks... modelled with Sculta-TR) in place of the simple
    /// street-object shapes. None: no props.
    pub props: Option<std::sync::Arc<crate::props::Props>>,
    /// Building outlines from outside the map (satellite footprints), added where the map
    /// has no building.
    pub footprints: Option<std::sync::Arc<ExtraFootprints>>,
    /// Surface-minus-terrain heights (e.g. GEM-15) for buildings with no height on the map
    /// and none in `heights`.
    pub height_grid: Option<std::sync::Arc<crate::heightgrid::HeightGrid>>,
    /// Leave out buildings first built up after this year (needs `settled`), to show a
    /// place as it was, e.g. 2004.
    pub built_by: Option<u16>,
}

/// Footprints to add where the map has no building, with their source.
#[derive(Debug, Clone, Default)]
pub struct ExtraFootprints {
    pub list: Vec<crate::footprints::Footprint>,
    /// Short source name for the ways' tag, e.g. "microsoft".
    pub label: String,
    /// Credit line for the attribution.
    pub credit: String,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            season: crate::trees::Season::Summer,
            ruin: None,
            origin: None,
            tile_exact: false,
            street_objects: Vec::new(),
            clip: None,
            whole_file: false,
            default_levels: 3,
            guess_house_storeys: true,
            nearby_storeys: true,
            nearby_roofs: true,
            row_roofs: true,
            guess_dormers: true,
            guess_shop_fronts: true,
            guess_tables: true,
            guess_stalls: true,
            guess_park_trees: true,
            level_height: 3.0,
            tree_height: 7.0,
            guess_roofs: true,
            facades: true,
            facade_detail: facade::Detail::Full,
            evidence: None,
            styles: Default::default(),
            heights: None,
            style_for: BTreeMap::new(),
            gameplay: false,
            gameplay_markers: false,
            pcg: false,
            interiors: false,
            shop_for: BTreeMap::new(),
            interiors_near: None,
            style_all: None,
            terrain: None,
            clean_ground: true,
            ground_cover: true,
            lane_markings: true,
            sidewalks: true,
            guess_styles: true,
            guess_crossing_signs: true,
            guess_airfield_markings: true,
            guess_speed_signs: true,
            guess_fuel_stations: true,
            guess_substations: true,
            guess_switch_machines: true,
            close_gaps: true,
            guess_minarets: true,
            guess_paving: true,
            guess_big_roofs: true,
            known_leans: true,
            known_landmarks: true,
            low_bridges: false,
            cover: None,
            guess_mosques: true,
            guess_gardens: true,
            guess_house_details: true,
            sink_water: true,
            canopy: None,
            settled: None,
            props: None,
            footprints: None,
            height_grid: None,
            built_by: None,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Walls found to face a street (fronts).
    pub street_walls: usize,
    /// Trees by species.
    pub tree_species: BTreeMap<String, usize>,
    /// What the ruin pass added (with --ruin).
    pub ruin: Option<crate::ruin::Report>,
    /// Big or odd-shaped buildings fitted out with the ring plan.
    pub interiors_big: usize,
    /// Buildings standing on bridge decks.
    pub on_bridges: usize,
    /// Other things drawn from the map, by kind (bridges, kiosks, benches, parks...).
    pub features: BTreeMap<String, usize>,
    /// What the prop pass placed, made or skipped (with props on).
    pub props: Option<crate::props::Report>,
    /// Satellite footprints added where the map had no building.
    pub footprints: Option<crate::footprints::Merge>,
    /// Buildings left out because they were built after `built_by`.
    pub newer_dropped: usize,
    pub buildings: usize,
    pub building_parts: usize,
    pub outlines_hidden_by_parts: usize,
    pub courtyards: usize,
    pub skipped_buildings: usize,
    pub heights_from_tag: usize,
    pub heights_from_levels: usize,
    pub heights_default: usize,
    /// Guessed town blocks given storeys by their footprint (a guess; see `town_storeys`).
    pub heights_town_guessed: usize,
    pub roofs: BTreeMap<String, usize>,
    pub roofs_from_tag: usize,
    pub roofs_guessed: usize,
    pub roofs_simplified: usize,
    pub windows: usize,
    pub doors: usize,
    pub shop_windows: usize,
    pub balconies: usize,
    pub blind_walls: usize,
    pub walls_from_photo: usize,
    pub windows_from_photo: usize,
    pub balconies_from_photo: usize,
    /// Buildings drawn with each style.
    pub styles: BTreeMap<String, usize>,
    /// Small domes placed on flat roofs by a style (medreses, hans).
    pub roof_domes: usize,
    /// Buildings with an enterable ground floor, and their rooms.
    pub interiors: usize,
    pub interior_floors: usize,
    /// Of those, L-shaped (corner hub, day wing, night wing).
    pub interiors_l: usize,
    /// Enterable buildings by program (government, office, school, hospital, hotel, public).
    pub programs: BTreeMap<String, usize>,
    /// Shops fitted out, by where their trade came from: [map, photo, chosen].
    pub shops: [usize; 3],
    pub shop_kinds: BTreeMap<String, usize>,
    pub rooms: usize,
    /// Gameplay layer: spawns, cover points, loot points.
    pub gameplay: [usize; 3],
    /// Workshop halls given a sawtooth roof.
    pub sawtooth_roofs: usize,
    /// Flat roofs given a low parapet wall round the edge.
    pub parapets: usize,
    /// Grid heights not used: a large footprint at ground level (built after the survey).
    pub grid_heights_doubted: usize,
    /// Ground cover patches added on the open ground.
    pub ground_cover: crate::groundcover::Counts,
    /// Zebra crossings painted on roads where the map marks a crossing.
    pub zebra_crossings: usize,
    /// Square metres of sea drawn from the map's coastline.
    pub sea_m2: f64,
    /// The level's area came from the file's <bounds> (see BuildOptions::whole_file); set
    /// whether or not anything lay past them.
    pub clipped_to_bounds: bool,
    /// Nodes left out for lying far from the rest of the map (stray points in the file;
    /// left out with `whole_file` too, see `osm::drop_far`).
    pub far_nodes_dropped: usize,
    /// Round joints drawn where roads bend or meet.
    pub road_joints: usize,
    /// Road pieces drawn in something other than asphalt, by material (paving, cobblestone,
    /// dirt, gravel, concrete, wood_deck, metal_deck).
    pub road_surfaces: BTreeMap<String, usize>,
    /// Kilometres of lane lines painted (each line counted, dashes by their painted length).
    pub lane_marking_km: f64,
    /// Of those, the kilometres on roads whose lanes or markings the map gives; the rest are on
    /// main roads painted by their class alone.
    pub lane_marking_km_mapped: f64,
    /// Kilometres of sidewalk (each side counted), and of those the ones the map gives.
    pub sidewalk_km: f64,
    pub sidewalk_km_mapped: f64,
    /// Towers on a podium: the facade starts on the podium's roof.
    pub towers_on_podiums: usize,
    /// Grandstands drawn as stepped seating facing their pitch.
    pub grandstands: usize,
    /// Of those, the ones under a canopy (covered=yes or a roof shape in the map).
    pub grandstands_roofed: usize,
    /// Flat roofs of blocks of four storeys or more given a stairwell head.
    pub roof_heads: usize,
    /// Guessed roof things on Turkish blocks of flats: solar water heaters, water tanks,
    /// TV antennas (rooftop.rs).
    pub rooftop: [usize; 3],
    /// Buildings drawn plain because the map said too little.
    pub styles_unsure: usize,
    /// Per building (OSM way id): the style, how sure, and why.
    pub style_choices: Vec<(i64, style::Choice)>,
    /// Blocks added for facade relief measured from photos.
    pub relief_blocks: usize,
    /// Photo walls whose positions were anchored (measured plane, photos agree).
    pub walls_anchored: usize,
    pub heights_from_photo: usize,
    /// Heights taken from another dataset (`--heights`).
    pub heights_from_dataset: usize,
    /// Heights read from the height grid (`BuildOptions::height_grid`).
    pub heights_from_grid: usize,
    /// Dataset heights dropped because they contradict a low-rise style.
    pub heights_dataset_rejected: usize,
    pub roads: usize,
    pub road_km: f64,
    pub trees: usize,
    /// Trees added from the canopy height map, and map trees that got their height from it.
    pub trees_from_canopy: usize,
    pub tree_heights_from_canopy: usize,
    pub tris: usize,
    /// Ground height (m above sea level) at the scene centre, and the relief across the level.
    pub terrain_base: Option<f64>,
    pub terrain_relief: f64,
    /// Ground cleaning under buildings and woods (share masked, mean and largest drop).
    pub ground_cleaned: Option<crate::terrain::CleanStats>,
    /// Buildings standing on a slope: the downhill side gets a plinth (exposed basement wall).
    pub buildings_on_slope: usize,
    /// Sampled points beyond the height grid (held at the grid's edge height).
    pub terrain_points_outside: usize,
    pub size_m: [f32; 3],
    /// Latitude/longitude the local metre grid is centred on.
    pub centre: [f64; 2],
}

/// The 0,0 point of a file with no bounds: `mean`, the average of its nodes, unless that lies
/// outside the box its buildings fill (a coastline or a region's outline in the file pulls it
/// away, up to another country); then the average of the buildings' own nodes.
fn middle_of_buildings(osm: &OsmData, mean: [f64; 2]) -> [f64; 2] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let (mut sum, mut n) = ([0.0, 0.0], 0usize);
    for w in osm.ways.iter().filter(|w| w.tags.contains_key("building")) {
        for nd in w.refs.iter().filter_map(|r| osm.nodes.get(r)) {
            b = [
                b[0].min(nd.lat),
                b[1].min(nd.lon),
                b[2].max(nd.lat),
                b[3].max(nd.lon),
            ];
            sum = [sum[0] + nd.lat, sum[1] + nd.lon];
            n += 1;
        }
    }
    let inside = mean[0] >= b[0] && mean[0] <= b[2] && mean[1] >= b[1] && mean[1] <= b[3];
    if n == 0 || inside {
        mean
    } else {
        [sum[0] / n as f64, sum[1] / n as f64]
    }
}

/// Local equirectangular projection around a centre point (good to a few km).
pub struct Projection {
    lat0: f64,
    lon0: f64,
    kx: f64,
    ky: f64,
}

impl Projection {
    pub fn new(lat0: f64, lon0: f64) -> Self {
        let r = 6_371_008.8_f64;
        let ky = r * std::f64::consts::PI / 180.0;
        Self {
            lat0,
            lon0,
            kx: ky * lat0.to_radians().cos(),
            ky,
        }
    }
    pub fn xy(&self, lat: f64, lon: f64) -> [f64; 2] {
        [(lon - self.lon0) * self.kx, (lat - self.lat0) * self.ky]
    }
    /// Anchor `seed` keys to Earth for this build (see `seed::anchor`).
    pub fn anchor(&self) -> crate::seed::AnchorGuard {
        crate::seed::anchor(self.lat0, self.lon0, self.kx, self.ky)
    }
    pub fn latlon(&self, x: f64, y: f64) -> [f64; 2] {
        [self.lat0 + y / self.ky, self.lon0 + x / self.kx]
    }
}

fn parse_metres(s: &str) -> Option<f64> {
    let t = s.trim().trim_end_matches('m').trim().replace(',', ".");
    t.parse::<f64>().ok().filter(|v| *v >= 0.0 && *v < 1000.0)
}

pub(crate) fn parse_num(tags: &Tags, k: &str) -> Option<f64> {
    tags.get(k).and_then(|v| parse_metres(v))
}

/// A wall colour for the map's `building:material`, where it names one that has a usual
/// colour (sRGB). Plaster and others say nothing about the colour: None.
pub fn wall_material_colour(m: &str) -> Option<[f32; 3]> {
    Some(match m.trim().to_ascii_lowercase().as_str() {
        "brick" => [0.62, 0.33, 0.24],
        "stone" | "sandstone" | "limestone" => [0.78, 0.74, 0.64],
        "tuff" => [0.70, 0.52, 0.47],
        "concrete" | "cement_block" => [0.66, 0.66, 0.64],
        "glass" | "mirror" => [0.45, 0.55, 0.62],
        "metal" | "steel" | "aluminium" => [0.62, 0.64, 0.66],
        "wood" | "timber_framing" => [0.52, 0.38, 0.26],
        "marble" => [0.90, 0.89, 0.86],
        _ => return None,
    })
}

/// A roof colour for the map's `roof:material`, where it names one that has a usual colour.
pub fn roof_material_colour(m: &str) -> Option<[f32; 3]> {
    Some(match m.trim().to_ascii_lowercase().as_str() {
        "roof_tiles" | "tile" | "tiles" | "clay" => [0.66, 0.33, 0.22],
        "slate" => [0.30, 0.32, 0.35],
        "metal" | "tin" | "steel" => [0.55, 0.58, 0.62],
        "copper" => [0.42, 0.62, 0.55],
        "lead" => [0.52, 0.55, 0.58],
        "concrete" | "asphalt" | "tar_paper" => [0.50, 0.50, 0.49],
        "glass" => [0.50, 0.60, 0.66],
        "thatch" | "wood" | "shingle" => [0.48, 0.38, 0.27],
        "grass" | "plants" => [0.38, 0.50, 0.30],
        _ => return None,
    })
}

/// What is left as wall under a roof that is the whole building, in metres.
const NO_WALL: f64 = 0.05;

/// OSM colour: `#rgb`, `#rrggbb` or a common name. The purest white is that of fresh paint
/// (as the name `white`): one that gives back all light has no shading left, and the roof of
/// the Dubai Mall was a hole in the picture.
pub fn parse_colour(v: &str) -> Option<[f32; 3]> {
    const PAINT: f32 = 0.88;
    let c = colour_as_written(v)?;
    // (only what is close to white: a pure red keeps its red)
    let least = c[0].min(c[1]).min(c[2]);
    let k = (PAINT / least.max(PAINT)).min(1.0);
    Some(c.map(|x| x * k))
}

/// CSS colour names mappers write beside the everyday ones, and a few they make up.
const PALE: [(&str, u32); 34] = [
    ("antiquewhite", 0xfaebd7),
    ("azure", 0xf0ffff),
    ("bisque", 0xffe4c4),
    ("blanchedalmond", 0xffebcd),
    ("bronze", 0x7d5a35),
    ("burlywood", 0xdeb887),
    ("cornsilk", 0xfff8dc),
    ("darkkhaki", 0xbdb76b),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("floralwhite", 0xfffaf0),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("honeydew", 0xf0fff0),
    ("lavender", 0xe6e6fa),
    ("lemonchiffon", 0xfffacd),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightsteelblue", 0xb0c4de),
    ("linen", 0xfaf0e6),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("oldlace", 0xfdf5e6),
    ("palegoldenrod", 0xeee8aa),
    ("peachpuff", 0xffdab9),
    ("powderblue", 0xb0e0e6),
    ("rosybrown", 0xbc8f8f),
    ("seashell", 0xfff5ee),
    ("snow", 0xfffafa),
    ("thistle", 0xd8bfd8),
    ("wheat", 0xf5deb3),
    ("whitesmoke", 0xf5f5f5),
];

/// Coloured ones: paint, tile and stone never come out as pure as the name, so they are greyed a little.
const STRONG: [(&str, u32); 40] = [
    ("aquamarine", 0x7fffd4),
    ("brick", 0xb22222),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkbrown", 0x5c4033),
    ("darkorange", 0xff8c00),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("firebrick", 0xb22222),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("indianred", 0xcd5c5c),
    ("khaki", 0xf0e68c),
    ("lightbrown", 0xb5895b),
    ("lightcoral", 0xf08080),
    ("lightgreen", 0x90ee90),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lime", 0x00ff00),
    ("navy", 0x000080),
    ("olive", 0x808000),
    ("palegreen", 0x98fb98),
    ("peru", 0xcd853f),
    ("plum", 0xdda0dd),
    ("purple", 0x800080),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("sienna", 0xa0522d),
    ("skyblue", 0x87ceeb),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("steelblue", 0x4682b4),
    ("teal", 0x008080),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
];

fn colour_by_name(v: &str) -> Option<[f32; 3]> {
    let find = |t: &[(&str, u32)]| t.iter().find(|k| k.0 == v).map(|k| k.1);
    let rgb = |c: u32| [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0);
    find(&PALE).map(rgb).or_else(|| {
        let c = rgb(find(&STRONG)?);
        let grey = (c[0] + c[1] + c[2]) / 3.0;
        Some(c.map(|x| 0.85 * (x + 0.3 * (grey - x)) + 0.03))
    })
}

fn colour_as_written(v: &str) -> Option<[f32; 3]> {
    // ("Light Yellow", "light_yellow")
    let v = v.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
    if let Some(h) = v.strip_prefix('#') {
        let hex = |s: &str| u8::from_str_radix(s, 16).ok().map(|x| x as f32 / 255.0);
        return match h.len() {
            6 => Some([hex(&h[0..2])?, hex(&h[2..4])?, hex(&h[4..6])?]),
            3 => {
                let d = |i: usize| hex(&h[i..i + 1].repeat(2));
                Some([d(0)?, d(1)?, d(2)?])
            }
            _ => None,
        };
    }
    Some(match v.as_str() {
        "white" => [0.88, 0.88, 0.86],
        "black" => [0.12, 0.12, 0.12],
        "grey" | "gray" => [0.55, 0.55, 0.55],
        "lightgrey" | "lightgray" | "silver" => [0.75, 0.75, 0.75],
        "darkgrey" | "darkgray" => [0.35, 0.35, 0.35],
        "red" => [0.70, 0.22, 0.18],
        "darkred" | "maroon" => [0.48, 0.15, 0.12],
        "brown" => [0.45, 0.30, 0.20],
        "orange" => [0.85, 0.50, 0.20],
        "yellow" => [0.90, 0.80, 0.35],
        "lightyellow" => [0.90, 0.86, 0.71],
        "beige" | "tan" => [0.85, 0.78, 0.62],
        "cream" | "ivory" => [0.93, 0.90, 0.80],
        "green" => [0.30, 0.50, 0.30],
        "darkgreen" => [0.18, 0.32, 0.18],
        "blue" => [0.25, 0.38, 0.62],
        "lightblue" => [0.60, 0.72, 0.85],
        "pink" => [0.88, 0.62, 0.65],
        "terracotta" => C_TILE,
        _ => return colour_by_name(&v),
    })
}

fn colour_key(c: [f32; 3]) -> String {
    format!(
        "{:02x}{:02x}{:02x}",
        (c[0] * 255.0).round() as u8,
        (c[1] * 255.0).round() as u8,
        (c[2] * 255.0).round() as u8
    )
}

/// Whether a node is a crossing the map says is painted (zebra or marked, or one with
/// traffic signals, which in most countries is striped too); not an unmarked one.
fn zebra_marked(t: &Tags) -> bool {
    let g = |k: &str| t.get(k).map(String::as_str);
    if g("highway") != Some("crossing") {
        return false;
    }
    if matches!(g("crossing"), Some("unmarked" | "no" | "informal"))
        || matches!(g("crossing:markings"), Some("no"))
    {
        return false;
    }
    matches!(g("crossing:markings"), Some(m) if m != "no")
        || matches!(
            g("crossing"),
            Some("zebra" | "marked" | "uncontrolled" | "traffic_signals")
        )
        || g("crossing_ref") == Some("zebra")
}

/// A zebra crossing at `p` on a road `width` wide running along `dir`: white bars 0.5 m
/// wide and 3 m long, along the road, one per metre across it (as many as fit with at least
/// 0.3 m to spare at each edge), centred. Returns whether any bar was painted.
fn zebra(p: P2, dir: P2, width: f64, z: &dyn Fn(f64, f64) -> f32, m: &mut Mesh) -> bool {
    let across = [-dir[1], dir[0]];
    let usable = width - 0.6;
    let n = (usable / 1.0).floor() as usize;
    if n == 0 {
        return false;
    }
    let first = -(n as f64 - 1.0) / 2.0;
    for i in 0..n {
        let c = first + i as f64; // bar centre, metres across from the middle
        let corner = |a: f64, b: f64| {
            let x = p[0] + dir[0] * a + across[0] * (c + b);
            let y = p[1] + dir[1] * a + across[1] * (c + b);
            [x as f32, y as f32, z(x, y)]
        };
        // counter-clockwise from above: along the road, then across to the left
        m.quad(
            corner(-1.5, -0.25),
            corner(1.5, -0.25),
            corner(1.5, 0.25),
            corner(-1.5, 0.25),
        );
    }
    true
}

/// Heights over the ground on a level without terrain. Everything that can lie across something
/// else has one of its own, or the two flicker through each other where they meet: at a
/// junction the asphalt covers the paving, the paving the concrete, the concrete the footway,
/// and the paint lies over them all.
pub const ROAD_TOP: f64 = 0.11;
pub const GUTTER: f64 = 0.12;
pub const LANE_PAINT: f64 = 0.13;
pub const ZEBRA_PAINT: f64 = 0.14;
/// On terrain the ground grid is coarser than the road, so all of them float this much higher.
const OVER_TERRAIN: f64 = 0.19;

/// The height of a road surface, by the part it goes in (see `road_surface`). The lowest lies
/// over every ground cover (0.06 at most).
pub fn surface_height(part: &str) -> f64 {
    match part {
        "roads_unpaved" => 0.065,
        "roads_gravel" => 0.07,
        "roads_footway" => 0.075,
        "roads_wood" => 0.08,
        "roads_concrete" => 0.085,
        "roads_metal" => 0.09,
        "roads_paving" => 0.095,
        "roads_sett" => 0.1,
        _ => ROAD_TOP,
    }
}

/// What a road is paved with, for its look: the part it goes in, its material and colour.
/// The map's `surface` first; without one, footways, pedestrian streets and steps are paved
/// with stone slabs, paths, tracks and bridleways are bare earth, everything else asphalt.
pub fn road_surface(t: &Tags) -> (&'static str, &'static str, [f32; 3]) {
    const ASPHALT: (&str, &str, [f32; 3]) = ("roads", "asphalt", C_ROAD);
    const CONCRETE: (&str, &str, [f32; 3]) = ("roads_concrete", "concrete", [0.55, 0.55, 0.53]);
    const PAVING: (&str, &str, [f32; 3]) = ("roads_paving", "paving", [0.62, 0.6, 0.56]);
    const SETT: (&str, &str, [f32; 3]) = ("roads_sett", "cobblestone", [0.43, 0.41, 0.38]);
    const EARTH: (&str, &str, [f32; 3]) = ("roads_unpaved", "dirt", [0.5, 0.44, 0.34]);
    const GRAVEL: (&str, &str, [f32; 3]) = ("roads_gravel", "gravel", [0.6, 0.57, 0.52]);
    const WOOD: (&str, &str, [f32; 3]) = ("roads_wood", "wood_deck", [0.45, 0.33, 0.22]);
    const METAL: (&str, &str, [f32; 3]) = ("roads_metal", "metal_deck", [0.4, 0.42, 0.44]);
    match t.get("surface").map(String::as_str) {
        // worn and pale where only people walk
        Some("asphalt" | "chipseal")
            if matches!(
                t.get("highway").map(String::as_str),
                Some("footway" | "pedestrian" | "path" | "steps")
            ) =>
        {
            return ("roads_footway", "asphalt", [0.47, 0.47, 0.47])
        }
        Some("asphalt" | "chipseal") => return ASPHALT,
        Some(s) if s.starts_with("concrete") => return CONCRETE,
        Some("paving_stones" | "paving_stones:lanes" | "bricks" | "tiles" | "stone") => {
            return PAVING
        }
        Some("sett" | "cobblestone" | "unhewn_cobblestone" | "cobblestone:flattened") => {
            return SETT
        }
        Some("gravel" | "fine_gravel" | "pebblestone" | "compacted") => return GRAVEL,
        Some("unpaved" | "dirt" | "ground" | "earth" | "mud" | "sand" | "grass" | "soil") => {
            return EARTH
        }
        Some("wood" | "woodchips") => return WOOD,
        Some("grass_paver") => return PAVING,
        Some("rock") => return GRAVEL,
        Some("metal" | "metal_grid") => return METAL,
        _ => {}
    }
    // only "some hard surface": paved like its kind, but never bare earth
    let paved = t.get("surface").map(String::as_str) == Some("paved");
    match t.get("highway").map(String::as_str) {
        Some("footway" | "pedestrian" | "steps" | "corridor" | "platform") => PAVING,
        Some("path" | "track" | "bridleway") if !paved => EARTH,
        _ => ASPHALT,
    }
}

fn road_width(tags: &Tags) -> Option<f64> {
    // (rivers and walls have widths too)
    let kind = tags.get("highway")?;
    if let Some(w) = parse_num(tags, "width").filter(|w| *w > 0.0) {
        return Some(w);
    }
    Some(match kind.as_str() {
        "motorway" | "trunk" => 14.0,
        "primary" => 11.0,
        "secondary" => 9.0,
        "tertiary" => 7.5,
        "residential" | "unclassified" | "living_street" => 6.0,
        "service" => 4.0,
        "pedestrian" => 5.0,
        "footway" | "path" | "cycleway" | "steps" => 2.0,
        _ => 5.0,
    })
}

fn is_worship(t: &Tags) -> bool {
    t.get("amenity")
        .map(|a| a == "place_of_worship")
        .unwrap_or(false)
        || matches!(
            t.get("building").map(|s| s.as_str()),
            Some(
                "mosque" | "church" | "cathedral" | "basilica" | "chapel" | "temple" | "synagogue"
            )
        )
}

/// The faces of a building part as trusses (lattice.rs), in place of its walls and roof.
/// Floors, domes and thin masts stay solid. False: nothing of it was a face for bars.
fn lattice_faces(
    s: &roof::BuildingShape,
    used: RoofShape,
    wall: &mut Mesh,
    roof: &mut Mesh,
) -> bool {
    let n = s.outer.len();
    let at = |p: P2, z: f64| [p[0], p[1], z];
    let mut bars = Mesh::default();
    let mut any = false;
    // the walls, where the part is a shaft and not a floor
    let high = s.wall_top - s.min_z;
    let shaft = high >= 8.0 && used != RoofShape::Skillion;
    if shaft {
        for i in 0..n {
            let (a, b) = (s.outer[i], s.outer[(i + 1) % n]);
            any |= crate::lattice::face(
                &[
                    at(a, s.min_z),
                    at(b, s.min_z),
                    at(b, s.wall_top),
                    at(a, s.wall_top),
                ],
                &mut bars,
            );
        }
        if any {
            *wall = Mesh::default();
        }
    }
    match used {
        // the roof mesh of a lean-to is its one sloped face, and carries the height at each
        // corner; its sides stand inside the tower, against the next part
        RoofShape::Skillion => {
            let top = |p: P2| {
                roof.positions
                    .iter()
                    .min_by(|a, b| {
                        let d = |q: &[f32; 3]| (q[0] as f64 - p[0]).hypot(q[1] as f64 - p[1]);
                        d(a).total_cmp(&d(b))
                    })
                    .map_or(s.wall_top, |q| q[2] as f64)
            };
            let poly: Vec<[f64; 3]> = s.outer.iter().map(|&p| at(p, top(p))).collect();
            if crate::lattice::face(&poly, &mut bars) {
                any = true;
                *wall = Mesh::default();
                *roof = Mesh::default();
            }
        }
        RoofShape::Pyramidal if s.roof_h >= 4.0 => {
            let tip = at(roof::centroid(s.outer), s.wall_top + s.roof_h);
            let mut sides = false;
            for i in 0..n {
                let (a, b) = (s.outer[i], s.outer[(i + 1) % n]);
                sides |=
                    crate::lattice::face(&[at(a, s.wall_top), at(b, s.wall_top), tip], &mut bars);
            }
            if sides {
                any = true;
                *roof = Mesh::default();
            }
        }
        _ => {}
    }
    wall.append(&bars);
    any
}

fn orthodox(t: &Tags) -> bool {
    t.get("denomination")
        .is_some_and(|d| d.contains("orthodox"))
}

/// Where the tower of a church stands that has only an outline: over the middle in orthodox
/// ones, else at the west end of its length. A square, about a fifth of the church wide.
fn church_tower(outer: &[P2], holes: &[Vec<P2>], t: &Tags) -> Option<Vec<P2>> {
    let f = crate::balyan::Frame::round(outer)?;
    let half = 0.1 * (4.0 * f.long * f.short).sqrt().clamp(25.0, 80.0);
    let room = |p: P2| {
        (roof::contains(outer, p) && !holes.iter().any(|h| roof::contains(h, p)))
            .then(|| roof::dist_to_ring(outer, p))
    };
    let at = if orthodox(t) {
        roof::deepest_point(outer, holes)?.0
    } else {
        let g = if f.long >= f.short { f } else { f.turned() };
        let west = if g.u[0] < 0.0 { 1.0 } else { -1.0 };
        (0..30)
            .map(|k| g.at(west * g.long * (1.0 - k as f64 / 15.0), 0.0))
            .find(|p| room(*p).is_some_and(|d| d >= half))?
    };
    room(at)?;
    let u = f.u;
    let on = |s: f64, t: f64| [at[0] + u[0] * s - u[1] * t, at[1] + u[1] * s + u[0] * t];
    Some(vec![
        on(-half, -half),
        on(half, -half),
        on(half, half),
        on(-half, half),
    ])
}

/// Where a mosque with no mapped dome gets one, and its radius: over the middle of the hall,
/// which with a courtyard in the outline is the widest place beside it.
fn dome_seat(c: &Candidate) -> (P2, f64) {
    if c.holes.is_empty() {
        let (short, _) = roof::short_long(&c.outer);
        return (roof::centroid(&c.outer), short * 0.36);
    }
    const N: usize = 40;
    let b = c.bbox;
    let mut best = (roof::centroid(&c.outer), 0.0f64);
    for k in 0..N * N {
        let q = [
            b[0] + (b[2] - b[0]) * ((k % N) as f64 + 0.5) / N as f64,
            b[1] + (b[3] - b[1]) * ((k / N) as f64 + 0.5) / N as f64,
        ];
        if !roof::contains(&c.outer, q) || c.holes.iter().any(|h| roof::contains(h, q)) {
            continue;
        }
        let room = c
            .holes
            .iter()
            .chain([&c.outer])
            .map(|r| roof::dist_to_ring(r, q))
            .fold(f64::MAX, f64::min);
        if room > best.1 + 1e-6 {
            best = (q, room);
        }
    }
    (best.0, best.1 * 0.72)
}

/// A part drawn as a dome by its tags, or a wide round one that says nothing of its roof.
fn is_dome(c: &Candidate) -> bool {
    match c.tags.get("roof:shape").map(String::as_str) {
        Some(s) => s == "dome",
        None => {
            !is_minaret(&c.tags) && crate::gaps::circle(&c.outer).is_some_and(|(_, r)| r >= 4.5)
        }
    }
}

fn is_minaret(t: &Tags) -> bool {
    t.get("building").map(|v| v == "minaret").unwrap_or(false)
        || t.get("man_made").map(|v| v == "minaret").unwrap_or(false)
        || t.get("tower:type").map(|v| v == "minaret").unwrap_or(false)
}

/// Join way pieces (node-id lists) into closed rings (for other modules).
pub fn assemble_rings_pub(pieces: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    assemble_rings(pieces)
}

/// Add trees to the parts of their kind already in the scene.
fn merge_trees(scene: &mut Scene, trees: Vec<(String, Material, Mesh)>) {
    for (name, material, mesh) in trees {
        match scene.parts.iter_mut().find(|p| p.name == name) {
            Some(p) => p.mesh.append(&mesh),
            None if mesh.indices.is_empty() => {}
            None => scene.parts.push(Part {
                name,
                material,
                mesh,
            }),
        }
    }
}

/// Join way pieces (node-id lists) into closed rings.
fn assemble_rings(mut pieces: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    let mut rings = Vec::new();
    pieces.retain(|p| p.len() >= 2);
    while let Some(mut ring) = pieces.pop() {
        loop {
            if ring.len() >= 4 && ring.first() == ring.last() {
                rings.push(ring);
                break;
            }
            let end = *ring.last().unwrap();
            let pos = pieces
                .iter()
                .position(|p| p.first() == Some(&end) || p.last() == Some(&end));
            match pos {
                Some(i) => {
                    let mut p = pieces.swap_remove(i);
                    if p.first() != Some(&end) {
                        p.reverse();
                    }
                    ring.extend_from_slice(&p[1..]);
                }
                None => break, // unclosed: drop
            }
        }
    }
    rings
}

/// Whether this building gets facades at all (sheds, garages, ruins, towers do not).
fn gets_facade(t: &Tags) -> bool {
    if is_minaret(t) || style::no_windows(t) || t.contains_key("bridge:support") {
        return false;
    }
    if style::old_tower(t) {
        return true;
    }
    if t.get("window").is_some_and(|w| w == "no") {
        return false;
    }
    let b = t
        .get("building")
        .or(t.get("building:part"))
        .map(|s| s.as_str())
        .unwrap_or("yes");
    !matches!(
        b,
        "garage"
            | "garages"
            | "shed"
            | "roof"
            | "carport"
            | "ruins"
            | "construction"
            | "greenhouse"
            | "silo"
            | "storage_tank"
            | "tank"
            | "bunker"
            | "container"
            | "transformer_tower"
            | "service"
            | "balcony"
            | "column"
            | "pillar"
            | "tower"
            | "chimney"
            | "bridge"
    )
}

/// Not a house of any kind: castles, town walls, towers, silos, tanks. A game that dresses the
/// buildings from a kit of house fronts must leave these as they are drawn.
fn no_kit(t: &Tags) -> bool {
    let is = |k: &str, v: &[&str]| t.get(k).is_some_and(|x| v.contains(&x.as_str()));
    // (a palace or a manor is a house, whatever the map files it under)
    let lived_in = is(
        "castle_type",
        &["palace", "stately", "manor", "burg;schloss", "residenz"],
    );
    let kinds = [
        "castle",
        "fort",
        "fortress",
        "citadel",
        "citywalls",
        "city_wall",
        "city_gate",
        "wall",
        "tower",
        "bell_tower",
        "clock_tower",
        "watchtower",
        "water_tower",
        "cooling_tower",
        "communications_tower",
        "triumphal_arch",
        "lighthouse",
        "windmill",
        "chimney",
        "silo",
        "storage_tank",
        "tank",
        "gasometer",
        "digester",
        "bunker",
        "pagoda",
    ];
    !lived_in
        && (is("building", &kinds)
            || is("building:part", &kinds)
            || is("historic", &kinds)
            || is("man_made", &kinds)
            || is("barrier", &["wall", "city_wall"])
            || is("military", &["bunker"])
            || is(
                "tower:type",
                &[
                    "defensive",
                    "bell_tower",
                    "watchtower",
                    "observation",
                    "communication",
                    "cooling",
                    "lighting",
                ],
            ))
}

fn point_in_ring(ring: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Shop points (by 50 m cell) inside an outline, or within 2 m of its wall when they lie in
/// no building at all (a point inside the next-door house is that house's).
fn shops_inside(
    cells: &HashMap<(i64, i64), Vec<(P2, bool)>>,
    ring: &[P2],
    bbox: [f64; 4],
) -> usize {
    if cells.is_empty() {
        return 0;
    }
    let cell = |v: f64| (v / 50.0).floor() as i64;
    let mut n = 0;
    for cx in cell(bbox[0] - 2.0)..=cell(bbox[2] + 2.0) {
        for cy in cell(bbox[1] - 2.0)..=cell(bbox[3] + 2.0) {
            for (p, in_some) in cells.get(&(cx, cy)).into_iter().flatten() {
                if p[0] < bbox[0] - 2.0
                    || p[0] > bbox[2] + 2.0
                    || p[1] < bbox[1] - 2.0
                    || p[1] > bbox[3] + 2.0
                {
                    continue;
                }
                let on_wall = !in_some
                    && (0..ring.len())
                        .any(|i| seg_dist(ring[i], ring[(i + 1) % ring.len()], *p) < 2.0);
                if on_wall || roof::contains(ring, *p) {
                    n += 1;
                }
            }
        }
    }
    n
}

pub(crate) fn nearest_on(a: P2, b: P2, p: P2) -> P2 {
    let e = [b[0] - a[0], b[1] - a[1]];
    let l2 = (e[0] * e[0] + e[1] * e[1]).max(1e-12);
    let t = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0);
    [a[0] + e[0] * t, a[1] + e[1] * t]
}

/// A neighbourhood is loose when what stands within 60 m of a building covers less than this
/// (square metres).
const LOOSE: f64 = 0.3 * std::f64::consts::PI * 60.0 * 60.0;

pub(crate) fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1])
}

/// Stable seed of one building for one stage (see `seed`).
/// Storeys for a guessed town block that has no height in the map or any dataset: 4 on a
/// 250 m² footprint up to 7 on 1200 m² (bigger blocks are taller), give or take half a storey
/// shared by everything in the same 60 m square (so a street's blocks stay alike) and a
/// little of the building's own. A guess, made only with the town_block guess itself.
fn town_storeys(area: f64, ctr: [f64; 2], own: u64) -> f64 {
    let f = ((area - 250.0) / (1200.0 - 250.0)).clamp(0.0, 1.0);
    let cell = crate::seed::key_xy(
        (ctr[0] / 60.0).floor() * 60.0,
        (ctr[1] / 60.0).floor() * 60.0,
    );
    let street = crate::seed::unit(cell, "town_storeys") - 0.5;
    let mine = (crate::seed::of(own, "jitter", 0) >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
    (4.0 + 3.0 * f + street + 0.5 * mine)
        .round()
        .clamp(4.0, 7.0)
}

fn bseed(c: &Candidate, stage: &str) -> u64 {
    crate::seed::of(crate::seed::key_osm(c.way, c.outer[0]), stage, 0)
}

struct Candidate {
    /// OSM way id (0 for relations).
    way: i64,
    outer: Vec<P2>,
    holes: Vec<Vec<P2>>,
    tags: Tags,
    is_part: bool,
    bbox: [f64; 4],
    /// A part laid out by us, not the map (ottoman.rs).
    laid: bool,
    /// How far the seating of an amphitheatre reaches in.
    arena: Option<f64>,
}

/// What a building is used for, as far as its interior goes: a ministry or public office,
/// an office block, a school, a hospital, a hotel. None for homes, shops and the rest.
/// Cut a polyline to an axis-aligned square [x0, y0, x1, y1]; returns the pieces inside.
pub fn clip_line(line: &[P2], q: [f64; 4]) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut cur: Vec<P2> = Vec::new();
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        // Liang-Barsky
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        let mut ok = true;
        for (p, qq) in [
            (-d[0], a[0] - q[0]),
            (d[0], q[2] - a[0]),
            (-d[1], a[1] - q[1]),
            (d[1], q[3] - a[1]),
        ] {
            if p == 0.0 {
                if qq < 0.0 {
                    ok = false;
                    break;
                }
            } else {
                let r = qq / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
            }
        }
        if !ok || t0 > t1 {
            if cur.len() >= 2 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
            continue;
        }
        // (a point of the line itself, not one a rounding away: a closed line stays closed)
        let at = |t: f64| match t {
            _ if t <= 0.0 => a,
            _ if t >= 1.0 => b,
            _ => [a[0] + d[0] * t, a[1] + d[1] * t],
        };
        let (p0, p1) = (at(t0), at(t1));
        if cur.is_empty() {
            cur.push(p0);
        }
        cur.push(p1);
        if t1 < 1.0 {
            if cur.len() >= 2 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// Built below the street (metro halls, underground malls): nothing to draw on the surface.
pub fn underground(t: &Tags) -> bool {
    if matches!(
        t.get("location").map(|s| s.as_str()),
        Some("underground" | "underwater")
    ) {
        return true;
    }
    let below = t
        .get("layer")
        .and_then(|l| l.trim().parse::<i32>().ok())
        .is_some_and(|l| l < 0);
    below && !t.contains_key("height") && !t.contains_key("building:levels")
}

pub fn program_of(t: &Tags) -> Option<&'static str> {
    let g = |k: &str| t.get(k).map(|s| s.as_str());
    let name = g("name").unwrap_or("").to_lowercase();
    let gov_name = [
        "bakanl",
        "müdürlü",
        "valilik",
        "belediye",
        "başkanlığ",
        "kurumu",
        "ministry",
        "directorate",
        "ministero",
        "ministère",
        "ministerium",
    ]
    .iter()
    .any(|w| name.contains(w));
    if matches!(
        g("building"),
        Some("government" | "public" | "civic" | "townhall" | "courthouse")
    ) || g("office") == Some("government")
        || t.contains_key("government")
        || matches!(
            g("amenity"),
            Some("townhall" | "courthouse" | "police" | "embassy")
        )
        || gov_name
    {
        return Some("government");
    }
    if matches!(
        g("amenity"),
        Some("school" | "college" | "university" | "kindergarten")
    ) || matches!(
        g("building"),
        Some("school" | "college" | "university" | "kindergarten")
    ) {
        return Some("school");
    }
    if matches!(g("amenity"), Some("hospital" | "clinic"))
        || matches!(g("building"), Some("hospital"))
        || g("healthcare") == Some("hospital")
    {
        return Some("hospital");
    }
    if matches!(
        g("tourism"),
        Some("hotel" | "hostel" | "guest_house" | "motel")
    ) || g("building") == Some("hotel")
    {
        return Some("hotel");
    }
    if g("shop") == Some("mall")
        || g("shop") == Some("department_store")
        || (matches!(g("building"), Some("retail" | "commercial"))
            && ["avm", "çarşı", "mall", "pasaj", "alışveriş"]
                .iter()
                .any(|w| name.contains(w)))
    {
        return Some("mall");
    }
    if g("building") == Some("office")
        || (t.contains_key("office") && g("office") != Some("government"))
        || name.contains("iş merkezi")
        || name.contains("plaza")
    {
        return Some("office");
    }
    None
}

/// What kind of place a land-use or site area is, for choosing building styles.
fn zone_of(t: &Tags) -> Option<&'static str> {
    let is = |k: &str, v: &str| t.get(k).map(String::as_str) == Some(v);
    if !t.contains_key("building")
        && (is("historic", "palace") || is("historic", "castle") && is("castle_type", "palace"))
    {
        return Some("palace");
    }
    match t.get("landuse").map(|s| s.as_str()) {
        Some("industrial") => return Some("industrial"),
        Some("commercial") => return Some("commercial"),
        Some("retail") => return Some("retail"),
        Some("residential") => return Some("residential"),
        _ => {}
    }
    match t.get("amenity").map(|s| s.as_str()) {
        Some("school" | "hospital" | "university" | "college" | "kindergarten") => Some("grounds"),
        _ => (t.get("leisure").map(String::as_str) == Some("park")).then_some("park"),
    }
}

/// Storeys in a building of total height `h` (roof included): a pitched roof or a parapet
/// takes about 1.5 m, each storey `lh`.
fn storeys_of(h: f64, lh: f64) -> f64 {
    ((h - 1.5).max(lh) / lh).round().max(1.0)
}

fn bbox(r: &[P2]) -> [f64; 4] {
    r.iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}

/// For each edge of `outer`, find a photographed facade of the same OSM way lying along it
/// (same direction, midpoint within 2 m of the edge) and re-express its window positions
/// as fractions along this edge.
fn match_evidence(
    ev: Option<&Evidence>,
    way: i64,
    outer: &[P2],
    proj: &Projection,
) -> Vec<Option<EdgeEvidence>> {
    let mut out = vec![None; outer.len()];
    let Some(ev) = ev else { return out };
    if way == 0 {
        return out;
    }
    for f in ev.facades.iter().filter(|f| f.way == way) {
        let (fa, fb) = (proj.xy(f.a[0], f.a[1]), proj.xy(f.b[0], f.b[1]));
        let fd = [fb[0] - fa[0], fb[1] - fa[1]];
        let fl = (fd[0] * fd[0] + fd[1] * fd[1]).sqrt();
        if fl < 1.0 {
            continue;
        }
        let fm = [(fa[0] + fb[0]) / 2.0, (fa[1] + fb[1]) / 2.0];
        for (i, slot) in out.iter_mut().enumerate() {
            let (ea, eb) = (outer[i], outer[(i + 1) % outer.len()]);
            let ed = [eb[0] - ea[0], eb[1] - ea[1]];
            let el = (ed[0] * ed[0] + ed[1] * ed[1]).sqrt();
            if el < 1.0 || slot.is_some() {
                continue;
            }
            let (eu, fu) = ([ed[0] / el, ed[1] / el], [fd[0] / fl, fd[1] / fl]);
            if eu[0] * fu[0] + eu[1] * fu[1] < 0.95 {
                continue;
            }
            let rel = [fm[0] - ea[0], fm[1] - ea[1]];
            let along = rel[0] * eu[0] + rel[1] * eu[1];
            let off = (rel[0] * eu[1] - rel[1] * eu[0]).abs();
            if off > 2.0 || along < 0.0 || along > el {
                continue;
            }
            let to_edge = |u: f64| -> f64 {
                let p = [fa[0] + fd[0] * u - ea[0], fa[1] + fd[1] * u - ea[1]];
                (p[0] * eu[0] + p[1] * eu[1]) / el
            };
            let storeys = f
                .storeys
                .iter()
                .map(|(z, us)| {
                    (
                        *z,
                        us.iter()
                            .map(|&u| to_edge(u))
                            .filter(|t| (0.0..=1.0).contains(t))
                            .collect(),
                    )
                })
                .collect();
            if std::env::var_os("FL0WERS_DEBUG").is_some() {
                eprintln!("evidence way {way}: photo wall {fl:.1} m -> edge {i} ({el:.1} m), offset {off:.2} m, along {along:.1} m");
            }
            let balconies = f
                .balconies
                .iter()
                .filter_map(|b| {
                    let t = to_edge(b.u);
                    (0.0..=1.0).contains(&t).then_some(facade::EdgeBalcony {
                        u: t,
                        z: b.z,
                        w: b.w,
                        depth: b.depth,
                        glazed: b.glazed,
                    })
                })
                .collect();
            let relief = f
                .relief
                .iter()
                .filter_map(|r| {
                    let (a, b) = (to_edge(r.u0).clamp(0.0, 1.0), to_edge(r.u1).clamp(0.0, 1.0));
                    let (a, b) = (a.min(b), a.max(b));
                    (b - a > 0.02).then_some((a, b, r.z0, r.z1, r.depth))
                })
                .collect();
            *slot = Some(EdgeEvidence {
                storeys,
                win_w: f.win_w,
                win_h: f.win_h,
                shopfront: f.shopfront,
                anchored: f.anchored,
                balconies,
                relief,
            });
        }
    }
    out
}

/// Meshes grouped by material name (BTreeMap keeps output order deterministic).
#[derive(Default)]
struct Bins(BTreeMap<String, (Material, Mesh)>);

impl Bins {
    fn get(&mut self, m: Material) -> &mut Mesh {
        &mut self
            .0
            .entry(m.name.clone())
            .or_insert_with(|| (m, Mesh::default()))
            .1
    }
}

/// A street segment: ends and half width.
type StreetSeg = (P2, P2, f64);

/// Outlines whose ground the satellite heights get wrong: buildings above ground (with a
/// 12 m buffer, a 30 m pixel smears a roof out) and woods (no buffer).
fn ground_masks(osm: &OsmData) -> Vec<crate::terrain::MaskRing> {
    use crate::terrain::MaskRing;
    let ring_of = |refs: &[i64]| -> Option<Vec<[f64; 2]>> {
        if refs.len() < 4 || refs.first() != refs.last() {
            return None;
        }
        refs[..refs.len() - 1]
            .iter()
            .map(|r| osm.nodes.get(r).map(|n| [n.lat, n.lon]))
            .collect()
    };
    let buffer_for = |t: &Tags| -> Option<f64> {
        let g = |k: &str| t.get(k).map(|s| s.as_str());
        if t.contains_key("building") && g("building") != Some("no") && !underground(t) {
            return Some(12.0);
        }
        if g("landuse") == Some("forest") || g("natural") == Some("wood") {
            return Some(0.0);
        }
        None
    };
    // no more than what stands there: crowns (woods have no buffer), or the building
    let most_for = |t: &Tags, buffer: f64| {
        if buffer == 0.0 {
            20.0
        } else {
            parse_num(t, "height").map_or(60.0, |h| h.max(5.0) + 10.0)
        }
    };
    let mut out = Vec::new();
    for w in &osm.ways {
        if let (Some(b), Some(ring)) = (buffer_for(&w.tags), ring_of(&w.refs)) {
            let most_m = most_for(&w.tags, b);
            out.push(MaskRing {
                ring,
                buffer_m: b,
                most_m,
            });
        }
    }
    let ways: std::collections::HashMap<i64, &crate::osm::Way> =
        osm.ways.iter().map(|w| (w.id, w)).collect();
    for r in &osm.relations {
        if r.tags.get("type").map(|s| s.as_str()) != Some("multipolygon") {
            continue;
        }
        let Some(b) = buffer_for(&r.tags) else {
            continue;
        };
        for m in &r.members {
            if m.kind == "way" && m.role == "outer" {
                if let Some(ring) = ways.get(&m.id).and_then(|w| ring_of(&w.refs)) {
                    let most_m = most_for(&r.tags, b);
                    out.push(MaskRing {
                        ring,
                        buffer_m: b,
                        most_m,
                    });
                }
            }
        }
    }
    out
}

/// Build a scene from parsed OSM data.
pub fn build(osm: &OsmData, opts: &BuildOptions) -> (Scene, Stats) {
    let extra = opts.footprints.as_ref().filter(|f| !f.list.is_empty());
    let cut = opts.built_by.zip(opts.settled.as_ref());
    if extra.is_none() && cut.is_none() {
        return build_map(osm, opts, None);
    }
    let mut more = osm.clone();
    // buildings the map lacks, from satellite footprints
    let m = extra.map(|e| {
        (
            crate::footprints::merge(&mut more, &e.list, &e.label),
            e.credit.clone(),
        )
    });
    // buildings that were not there yet in the chosen year
    let mut dropped = 0;
    if let Some((year, g)) = cut {
        let nodes = &more.nodes;
        more.ways.retain(|w| {
            if !w.tags.contains_key("building") && !w.tags.contains_key("building:part") {
                return true;
            }
            let pts: Vec<[f64; 2]> = w
                .refs
                .iter()
                .filter_map(|r| nodes.get(r))
                .map(|n| [n.lat, n.lon])
                .collect();
            // only outlines 30 m pixels cannot miss count as built after 2015 on bare ground:
            // a small village house may simply be too small for the data
            let k = 111_195.0 * pts.first().map_or(1.0, |p| p[0].to_radians().cos());
            let area = pts
                .windows(2)
                .map(|e| (e[0][1] * e[1][0] - e[1][1] * e[0][0]) * k * 111_195.0)
                .sum::<f64>()
                .abs()
                / 2.0;
            let newer = g.year_of(&pts, area >= 400.0).is_some_and(|y| y > year);
            dropped += newer as usize;
            !newer
        });
    }
    let (scene, mut st) = build_map(&more, opts, m);
    st.newer_dropped = dropped;
    (scene, st)
}

fn build_map(
    osm: &OsmData,
    opts: &BuildOptions,
    footprints: Option<(crate::footprints::Merge, String)>,
) -> (Scene, Stats) {
    let mut st = Stats {
        footprints: footprints.as_ref().map(|f| f.0),
        far_nodes_dropped: osm.far_dropped,
        ..Default::default()
    };
    let lh = opts.level_height;

    let (mut lat_s, mut lon_s) = (0.0, 0.0);
    for nd in osm.nodes.values() {
        lat_s += nd.lat;
        lon_s += nd.lon;
    }
    let n = osm.nodes.len().max(1) as f64;
    // a file kept to its bounds is centred on them, not on every node (ways running far past
    // them would pull the 0,0 point kilometres away from what is kept)
    let bounds_cut = osm
        .bounds
        .filter(|_| opts.clip.is_none() && !opts.whole_file);
    st.centre = match (opts.origin, opts.clip, bounds_cut) {
        (Some((o, _)), _, _) => o,
        // an area asked for by its middle is centred there: the map comes with whole streets
        // and outlines that reach far past it, and their average can lie in another country
        (None, Some((c, _)), _) => c,
        (None, None, Some(b)) => [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
        (None, None, None) => middle_of_buildings(osm, [lat_s / n, lon_s / n]),
    };
    let proj = Projection::new(st.centre[0], st.centre[1]);
    let _anchor = proj.anchor();

    // Satellite heights include roofs and tree crowns: clean them off first.
    let terrain: Option<std::sync::Arc<crate::terrain::Terrain>> = match opts.terrain.as_ref() {
        Some(t) if opts.clean_ground => {
            let masks = ground_masks(osm);
            if masks.is_empty() {
                Some(t.clone())
            } else {
                // the area in use: the requested square, else around the masked outlines
                // (not every node: big land-use outlines reach far beyond the area)
                let mut w = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                if let Some((c, r)) = opts.clip {
                    // clip is a (lat, lon) centre and a half-size in metres
                    let h = if opts.tile_exact { r } else { r * 1.1 };
                    let (dla, dlo) = (h / 111_195.0, h / (111_195.0 * c[0].to_radians().cos()));
                    w = [c[0] - dla, c[1] - dlo, c[0] + dla, c[1] + dlo];
                } else {
                    for m in masks.iter().filter(|m| m.buffer_m > 0.0) {
                        for p in &m.ring {
                            w[0] = w[0].min(p[0]);
                            w[1] = w[1].min(p[1]);
                            w[2] = w[2].max(p[0]);
                            w[3] = w[3].max(p[1]);
                        }
                    }
                    if w[0] > w[2] {
                        w = [
                            st.centre[0] - 0.005,
                            st.centre[1] - 0.005,
                            st.centre[0] + 0.005,
                            st.centre[1] + 0.005,
                        ];
                    }
                }
                let mut c = (**t).clone();
                st.ground_cleaned = Some(c.clean_surface(&masks, w));
                Some(std::sync::Arc::new(c))
            }
        }
        other => other.cloned(),
    };
    // Ground height relative to the scene centre (0 everywhere without terrain data).
    let base = terrain.as_ref().and_then(|t| {
        opts.origin
            .and_then(|o| o.1)
            .or_else(|| t.height(st.centre[0], st.centre[1]))
    });
    st.terrain_base = base;
    let outside = std::cell::Cell::new(0usize);
    let gz = |x: f64, y: f64| -> f64 {
        match (terrain.as_ref(), base) {
            (Some(t), Some(b)) => {
                let [la, lo] = proj.latlon(x, y);
                match t.height_clamped(la, lo) {
                    Some((h, inside)) => {
                        if !inside {
                            outside.set(outside.get() + 1);
                        }
                        h - b
                    }
                    None => 0.0,
                }
            }
            _ => 0.0,
        }
    };

    let pts_of = |refs: &[i64]| -> Option<Vec<P2>> {
        refs.iter()
            .map(|r| osm.nodes.get(r).map(|nd| proj.xy(nd.lat, nd.lon)))
            .collect()
    };
    let ring_over = |refs: &[i64], ccw: bool, least: f64| -> Option<Vec<P2>> {
        if refs.len() < 4 || refs.first() != refs.last() {
            return None;
        }
        let mut r = roof::simplify(&pts_of(&refs[..refs.len() - 1])?);
        if r.len() < 3 || mesh::signed_area(&r).abs() < least {
            return None;
        }
        if (mesh::signed_area(&r) > 0.0) != ccw {
            r.reverse();
        }
        Some(r)
    };
    let clean_ring = |refs: &[i64], ccw: bool| ring_over(refs, ccw, 1.0);
    // a mast or spire on a building may be thin (Burj Khalifa's top is one metre wide)
    let least = |t: &Tags| {
        let thin =
            t.contains_key("building:part") && parse_num(t, "height").is_some_and(|h| h > 10.0);
        if thin {
            0.1
        } else {
            1.0
        }
    };

    // 1. Collect building candidates from ways and multipolygon relations.
    let mut cands: Vec<Candidate> = Vec::new();
    // columns and the like, too thin to be buildings (slender.rs)
    let mut shafts: Vec<crate::slender::Shaft> = Vec::new();
    let shaft = |ring: Vec<P2>, t: &Tags| {
        (t.contains_key("building:part")
            && !t.contains_key("building")
            && mesh::signed_area(&ring).abs() < crate::slender::SLENDER
            && crate::slender::span(t).is_some())
        .then(|| crate::slender::Shaft {
            ring,
            tags: t.clone(),
        })
    };
    // famous ones that are no building to the map, where the outline is what we know by that name
    // (any other stays what the map says it is, everywhere)
    let known: std::collections::HashSet<&String> = osm
        .ways
        .iter()
        .filter(|w| opts.known_landmarks && crate::landmarks::unmarked(&w.tags))
        .filter(|w| {
            ring_over(&w.refs, true, 1.0)
                .is_some_and(|o| !crate::landmarks::unknown_shape(&w.tags, &o))
        })
        .filter_map(|w| w.tags.get("name"))
        .collect();
    let is_bld = |t: &Tags| {
        (t.contains_key("building")
            || t.contains_key("building:part")
            || t.get("name").is_some_and(|n| known.contains(n)) && crate::landmarks::unmarked(t))
            && !underground(t)
    };
    let ways_by_id: BTreeMap<i64, &crate::osm::Way> = osm.ways.iter().map(|w| (w.id, w)).collect();
    for w in &osm.ways {
        // an open shelter mapped as a building way is drawn as a roof on posts, and a roof with
        // no walls (building=roof) as a canopy on columns (features.rs); one mapped as a
        // multipolygon stays a building, as those drawings read ways only
        if !is_bld(&w.tags)
            || crate::features::open_shelter(&w.tags)
            || crate::features::walls_free_roof(&w.tags)
        {
            continue;
        }
        match ring_over(&w.refs, true, least(&w.tags)) {
            Some(outer) => cands.push(Candidate {
                way: w.id,
                bbox: bbox(&outer),
                outer,
                holes: vec![],
                is_part: w.tags.contains_key("building:part") && !w.tags.contains_key("building"),
                tags: w.tags.clone(),
                arena: None,
                laid: false,
            }),
            None => match ring_over(&w.refs, true, crate::slender::LEAST)
                .and_then(|r| shaft(r, &w.tags))
            {
                Some(s) => shafts.push(s),
                None => st.skipped_buildings += 1,
            },
        }
    }
    for r in &osm.relations {
        let mp = matches!(
            r.tags.get("type").map(|s| s.as_str()),
            Some("multipolygon" | "building")
        );
        if !mp || !is_bld(&r.tags) {
            continue;
        }
        let piece = |role: &str| -> Vec<Vec<i64>> {
            r.members
                .iter()
                .filter(|m| {
                    m.kind == "way" && (m.role == role || (role == "outer" && m.role.is_empty()))
                })
                .filter_map(|m| ways_by_id.get(&m.id).map(|w| w.refs.clone()))
                .collect()
        };
        let mut outers: Vec<Vec<P2>> = Vec::new();
        let slender = shafts.len();
        for ring in assemble_rings(piece("outer")) {
            if let Some(r) = clean_ring(&ring, true) {
                outers.push(r);
            } else if let Some(s) =
                ring_over(&ring, true, crate::slender::LEAST).and_then(|p| shaft(p, &r.tags))
            {
                shafts.push(s);
            }
        }
        let mut inners: Vec<Vec<P2>> = assemble_rings(piece("inner"))
            .iter()
            .filter_map(|r| clean_ring(r, false))
            .collect();
        // roles the wrong way round: a yard drawn round its building (Rumeli Hisarı)
        if let ([o], [i]) = (&mut outers[..], &mut inners[..]) {
            if mesh::signed_area(i).abs() > mesh::signed_area(o).abs()
                && roof::contains(i, roof::centroid(o))
            {
                std::mem::swap(o, i);
                o.reverse();
                i.reverse();
                *st.features
                    .entry("yards mapped the wrong way round, turned".into())
                    .or_default() += 1;
            }
        }
        if outers.is_empty() && shafts.len() > slender {
            continue;
        }
        if outers.is_empty() {
            st.skipped_buildings += 1;
            continue;
        }
        for outer in outers {
            let holes: Vec<Vec<P2>> = inners
                .iter()
                .filter(|h| roof::contains(&outer, h[0]))
                .cloned()
                .collect();
            st.courtyards += holes.len();
            cands.push(Candidate {
                way: 0,
                bbox: bbox(&outer),
                outer,
                holes,
                is_part: r.tags.contains_key("building:part") && !r.tags.contains_key("building"),
                tags: r.tags.clone(),
                arena: None,
                laid: false,
            });
        }
    }

    // (an "amphitheatre" is a theatre where it has a stage side)
    let theatre = |t: &Tags, ring: &[P2]| {
        crate::theatres::is_theatre(t)
            && t.get("building").map(String::as_str) != Some("amphitheatre")
            || style::is_arena(t) && crate::theatres::has_stage(ring)
    };
    // Open-air theatres, mapped as buildings or not: seats, in place of a block (theatres.rs).
    let mut theatres: Vec<(Vec<P2>, Tags)> = Vec::new();
    cands.retain(|c| {
        let one = !c.is_part && theatre(&c.tags, &c.outer);
        if one {
            theatres.push((c.outer.clone(), c.tags.clone()));
        }
        !one
    });
    for w in &osm.ways {
        if is_bld(&w.tags) || !crate::theatres::is_theatre(&w.tags) && !style::is_arena(&w.tags) {
            continue;
        }
        if let Some(r) = clean_ring(&w.refs, true).filter(|r| theatre(&w.tags, r)) {
            theatres.push((r, w.tags.clone()));
        }
    }
    // The amphitheatre is one outline and the building on it another that says nothing of it
    // (Pula): the building is the amphitheatre.
    for w in &osm.ways {
        if !style::is_arena(&w.tags) || is_bld(&w.tags) {
            continue;
        }
        let Some(r) = clean_ring(&w.refs, true) else {
            continue;
        };
        let (m, area) = (roof::centroid(&r), mesh::signed_area(&r).abs());
        for c in cands.iter_mut().filter(|c| !c.is_part) {
            let q = roof::centroid(&c.outer);
            let size = mesh::signed_area(&c.outer).abs() / area;
            if (0.6..1.5).contains(&size)
                && (q[0] - m[0]).hypot(q[1] - m[1]) < 0.1 * area.sqrt()
                && c.tags.get("building").map(String::as_str) == Some("yes")
            {
                c.tags
                    .insert("archaeological_site".into(), "amphitheatre".into());
            }
        }
    }
    // An amphitheatre: its seating steps down to an arena, whether or not the map draws that.
    // The arena is as wide as mapped, else the seating takes two thirds of the shorter
    // radius all round, as at the Colosseum.
    for c in &mut cands {
        if !style::is_arena(&c.tags) || c.is_part || c.holes.len() > 1 {
            continue;
        }
        let m = roof::centroid(&c.outer);
        let far = |p: &P2| (p[0] - m[0]).hypot(p[1] - m[1]);
        let (lo, hi) = c
            .outer
            .iter()
            .map(far)
            .fold((f64::MAX, 0.0f64), |(a, b), d| (a.min(d), b.max(d)));
        // the whole oval, not half of one round a stage
        if lo < 12.0 || hi > 1.8 * lo {
            continue;
        }
        let depth = c.holes.pop().map_or(0.65 * lo, |h| {
            h.iter()
                .map(|p| roof::dist_to_ring(&c.outer, *p))
                .sum::<f64>()
                / h.len() as f64
        });
        c.arena = Some(depth.clamp(3.0, 0.8 * lo));
        *st.features
            .entry("amphitheatres, with seating round the arena".into())
            .or_default() += 1;
    }

    // One mapped twice, the second time as a solid block over it (the Arena of Verona): the
    // block goes, and its height, where the arena has none, stays.
    let arenas: Vec<(usize, P2, f64)> = (0..cands.len())
        .filter(|&k| cands[k].arena.is_some())
        .map(|k| {
            let r = &cands[k].outer;
            (k, roof::centroid(r), mesh::signed_area(r).abs())
        })
        .collect();
    let mut twice = vec![false; cands.len()];
    for &(k, m, area) in &arenas {
        for j in 0..cands.len() {
            let c = &cands[j];
            let q = roof::centroid(&c.outer);
            let size = mesh::signed_area(&c.outer).abs() / area;
            if j == k
                || c.is_part
                || c.arena.is_some()
                || !(0.7..1.3).contains(&size)
                || (q[0] - m[0]).hypot(q[1] - m[1]) > 0.1 * area.sqrt()
            {
                continue;
            }
            twice[j] = true;
            if let Some(h) = c.tags.get("height").cloned() {
                cands[k].tags.entry("height".into()).or_insert(h);
            }
        }
    }
    if !arenas.is_empty() {
        let mut n = twice.iter();
        cands.retain(|_| !n.next().unwrap());
    }

    // A downloaded area keeps to the square asked for: buildings by their middle, roads cut
    // at its edge (map servers return whole streets, often kilometres long).
    // A file cut for an area (its <bounds>) keeps to that area the same way: ferry routes,
    // tram lines and long streets run on for kilometres past it.
    let clip_sq: Option<[f64; 4]> = opts
        .clip
        .map(|(c, r)| {
            let [x, y] = proj.xy(c[0], c[1]);
            let h = if opts.tile_exact { r } else { r * 1.1 };
            [x - h, y - h, x + h, y + h]
        })
        .or_else(|| {
            let b = bounds_cut?;
            let ([x0, y0], [x1, y1]) = (proj.xy(b[0], b[1]), proj.xy(b[2], b[3]));
            let m = (0.05 * (x1 - x0).max(y1 - y0)).max(20.0);
            st.clipped_to_bounds = true;
            Some([x0 - m, y0 - m, x1 + m, y1 + m])
        });
    if let Some(q) = clip_sq {
        cands.retain(|c| {
            let mx = (c.bbox[0] + c.bbox[2]) / 2.0;
            let my = (c.bbox[1] + c.bbox[3]) / 2.0;
            mx >= q[0] && mx <= q[2] && my >= q[1] && my <= q[3]
        });
    }

    // The beam between the legs of a bridge tower, given with its top and no lower edge: from
    // the ground up it would wall off the road (the west tower of the Bosphorus Bridge).
    let hung = crate::cables::find(osm, &proj, &|t| parse_num(t, "height"));
    for c in cands
        .iter_mut()
        .filter(|c| c.tags.contains_key("bridge:support"))
    {
        let beam = !c.tags.contains_key("min_height") && hung.iter().any(|h| h.across(&c.outer));
        if let Some(h) = parse_num(&c.tags, "height").filter(|h| beam && *h > 20.0) {
            c.tags
                .insert("min_height".into(), format!("{:.1}", h - 4.0));
        }
    }

    // Great mosques of which the map has only the outline, the court and perhaps the dome are
    // laid out in parts (guessed, ottoman.rs).
    if opts.guess_mosques && style::in_turkey(st.centre[0], st.centre[1]) {
        let mut added = Vec::new();
        let mut dropped = std::collections::BTreeSet::new();
        let minarets: Vec<P2> = osm
            .nodes
            .values()
            .filter(|n| is_minaret(&n.tags))
            .map(|n| proj.xy(n.lat, n.lon))
            .chain(
                osm.ways
                    .iter()
                    .filter(|w| is_minaret(&w.tags))
                    .filter_map(|w| Some(roof::centroid(&pts_of(&w.refs)?))),
            )
            .chain(cands.iter().filter_map(|c| {
                let (m, r) = crate::gaps::circle(&c.outer)?;
                (is_minaret(&c.tags) || c.is_part && r < 4.5).then_some(m)
            }))
            .collect();
        for i in 0..cands.len() {
            let c = &cands[i];
            let is = |k: &str, v: &str| c.tags.get(k).is_some_and(|x| x == v);
            let mosque =
                is("building", "mosque") || is_worship(&c.tags) && is("religion", "muslim");
            let court = match &c.holes[..] {
                [h] => Some(h.clone()),
                // one court in two pieces, a canopy between them (Beyazıt)
                [a, b] => crate::ottoman::joined(a, b),
                _ => None,
            };
            let (Some(court), false, true) = (court, c.is_part, mosque) else {
                continue;
            };
            let on_it: Vec<usize> = (0..cands.len())
                .filter(|&k| {
                    cands[k].is_part && roof::contains(&c.outer, roof::centroid(&cands[k].outer))
                })
                // what stands in the open court (a fountain house) is no part of the body
                .filter(|&k| {
                    let ring = &cands[k].outer;
                    !c.holes
                        .iter()
                        .any(|h| ring.iter().all(|p| roof::contains(h, *p)))
                })
                .filter(|&k| {
                    // minarets, also those the map only shows as thin and round
                    !is_minaret(&cands[k].tags)
                        && crate::gaps::circle(&cands[k].outer).is_none_or(|(_, r)| r >= 4.5)
                })
                .collect();
            // the body drawn once more as a part that says nothing of itself (Fatih, Kocatepe)
            let silent = |k: usize| {
                !is_dome(&cands[k])
                    && !["height", "min_height", "building:levels", "roof:shape"]
                        .iter()
                        .any(|x| cands[k].tags.contains_key(*x))
            };
            let again: Vec<usize> = on_it.iter().copied().filter(|&k| silent(k)).collect();
            if again.len() > 2 || on_it.iter().any(|&k| !is_dome(&cands[k]) && !silent(k)) {
                continue; // mapped in detail already
            }
            let great = on_it
                .iter()
                .filter(|&&k| is_dome(&cands[k]))
                .filter_map(|&k| Some((k, crate::gaps::circle(&cands[k].outer)?)))
                .max_by(|a, b| a.1 .1.total_cmp(&b.1 .1));
            // or a dome that is no part of a building to us (building=roof)
            let loose = osm
                .ways
                .iter()
                .filter(|w| w.tags.get("building:part").is_some_and(|v| v == "dome"))
                .filter_map(|w| {
                    let ring = clean_ring(&w.refs, true)?;
                    let (m, r) = crate::gaps::circle(&ring)?;
                    roof::contains(&c.outer, m).then_some(((m, r), &w.tags))
                })
                .max_by(|a, b| a.0 .1.total_cmp(&b.0 .1));
            let top = great
                .map(|(k, _)| &cands[k].tags)
                .or(loose.as_ref().map(|l| l.1))
                .and_then(|t| parse_num(t, "height"))
                .or_else(|| parse_num(&c.tags, "height"));
            let seat = great.map(|g| g.1);
            let Some(plan) =
                crate::ottoman::plan(&c.outer, &court, &c.holes, seat, loose.map(|l| l.0), top)
            else {
                continue;
            };
            dropped.extend(again);
            // the map's dome keeps its outline and stands on the block
            if let Some((k, _)) = great {
                let [foot, springs, top] = plan.dome;
                let t = &mut cands[k].tags;
                for (key, v) in [
                    ("height", top),
                    ("min_height", foot),
                    ("roof:height", top - springs),
                ] {
                    t.insert(key.into(), format!("{v:.2}"));
                }
                t.insert("roof:shape".into(), "dome".into());
            }
            // one stone for the whole of it
            let said = ["building:colour", "colour", "building:material"]
                .iter()
                .any(|k| cands[i].tags.contains_key(*k));
            // a pair of minarets where the map shows none at all (Fatih, Şehzade)
            let bare = !minarets.iter().any(|q| {
                roof::contains(&cands[i].outer, *q)
                    || roof::dist_to_ring(&cands[i].outer, *q) < 15.0
            });
            let pair: Vec<P2> = if opts.guess_minarets && bare {
                plan.corners.to_vec()
            } else {
                Vec::new()
            };
            let high = towers::minaret_height(Some(mesh::signed_area(&cands[i].outer).abs()))
                .max(1.25 * plan.dome[2]);
            let own: Vec<_> = pair
                .iter()
                .map(|p| crate::ottoman::minaret(*p, high))
                .collect();
            if !own.is_empty() {
                *st.features
                    .entry(crate::ottoman::MINARETS.into())
                    .or_default() += own.len();
            }
            // a small dome gives way to a minaret in its place
            let clear = |p: &crate::ottoman::Piece| {
                p.tags.get("roof:shape").is_none_or(|v| v != "dome")
                    || crate::gaps::circle(&p.outer).is_none_or(|(m, r)| {
                        !minarets
                            .iter()
                            .chain(&pair)
                            .any(|q| (q[0] - m[0]).hypot(q[1] - m[1]) < r + 1.6)
                    })
            };
            let parts = plan.pieces.into_iter().filter(clear).map(|mut p| {
                if !said {
                    let stone = format!("#{}", colour_key(C_STONE));
                    p.tags.insert("building:colour".into(), stone);
                }
                p
            });
            added.extend(parts);
            added.extend(own);
            if let Some((k, _)) = great.filter(|_| !said) {
                cands[k]
                    .tags
                    .entry("building:colour".into())
                    .or_insert_with(|| format!("#{}", colour_key(C_STONE)));
            }
            *st.features.entry(crate::ottoman::COUNT.into()).or_default() += 1;
        }
        let mut k = 0;
        cands.retain(|_| {
            k += 1;
            !dropped.contains(&(k - 1))
        });
        cands.extend(added.into_iter().map(|p| Candidate {
            way: 0,
            bbox: bbox(&p.outer),
            outer: p.outer,
            holes: p.holes,
            is_part: true,
            tags: p.tags,
            arena: None,
            laid: true,
        }));
    }

    // a fountain under a roof, as in the yard of a mosque: one low storey of stone under lead
    for c in cands.iter_mut().filter(|c| !c.is_part) {
        let t = &mut c.tags;
        let fountain = t.get("historic").is_some_and(|v| v == "fountain")
            || t.get("amenity").is_some_and(|v| v == "fountain");
        if !fountain
            || t.contains_key("height")
            || t.contains_key("building:levels")
            || mesh::signed_area(&c.outer).abs() > 90.0
        {
            continue;
        }
        let round = c.outer.len() > 7;
        for (k, v) in [
            ("height", "5.5"),
            ("windows", "no"),
            ("roof:shape", if round { "dome" } else { "pyramidal" }),
            ("roof:height", "1.6"),
            ("roof:colour", "#8c969e"),
            ("building:colour", "#d9d4c7"),
        ] {
            t.entry(k.into()).or_insert_with(|| v.into());
        }
    }

    // a shop or a room mapped on a floor (`indoor=room`, or `level=1` in Cologne's station)
    // is as high as a room; a dome of a bazaar whose body is not on the map stands on a low one
    let halls: Vec<(Vec<P2>, f64, bool)> = cands
        .iter()
        .filter(|c| !c.laid && c.outer.len() > 2)
        .map(|c| {
            (
                c.outer.clone(),
                mesh::signed_area(&c.outer).abs(),
                c.is_part,
            )
        })
        .collect();
    for c in cands.iter_mut().filter(|c| !c.laid && c.outer.len() > 2) {
        let t = &mut c.tags;
        if [
            "height",
            "building:levels",
            "min_height",
            "building:min_level",
        ]
        .iter()
        .any(|k| t.contains_key(*k))
        {
            continue;
        }
        let area = mesh::signed_area(&c.outer).abs();
        let at = roof::centroid(&c.outer);
        let within =
            |o: &(Vec<P2>, f64, bool)| !o.2 && o.1 > 1.5 * area && roof::contains(&o.0, at);
        // (what the map puts on the first floor or higher is in something, be it only a roof on
        // posts, which is no building here; below the ground is another matter)
        let room = t.get("indoor").is_some_and(|v| v != "no")
            || t.get("level")
                .and_then(|l| l.trim().parse::<f64>().ok())
                .is_some_and(|l| l > 0.0);
        if !c.is_part && room && area < 250.0 {
            t.insert("height".into(), "3.2".into());
            *st.features
                .entry("rooms and shops on a floor of a hall".into())
                .or_default() += 1;
        } else if c.is_part && t.get("roof:shape").is_some_and(|v| v == "dome") {
            if let Some((_, r)) = crate::gaps::circle(&c.outer).filter(|k| k.1 < 8.0) {
                if !halls.iter().any(within) {
                    t.insert("height".into(), format!("{:.2}", 4.0 + 0.9 * r));
                    t.insert("roof:height".into(), format!("{:.2}", 0.9 * r));
                }
            }
        }
    }
    let keeps: Vec<P2> = cands
        .iter()
        .filter(|c| c.tags.get("castle_type").is_some_and(|k| k == "shiro"))
        .filter(|c| c.tags.contains_key("building") && c.outer.len() > 2)
        .map(|c| roof::centroid(&c.outer))
        .collect();
    for c in cands.iter_mut().filter(|c| c.is_part) {
        if c.tags.get("building:shape").is_some_and(|v| v == "sphere") {
            c.tags.insert("windows".into(), "no".into());
        }
    }
    for c in cands.iter_mut().filter(|c| !c.is_part && !c.laid) {
        let t = &mut c.tags;
        let is = |t: &Tags, k: &str, v: &[&str]| t.get(k).is_some_and(|x| v.contains(&x.as_str()));
        let no_height = !t.contains_key("height") && !t.contains_key("building:levels");
        // walls that still stand, and no roof (Machu Picchu)
        if (is(t, "building", &["ruins"]) || is(t, "ruins", &["yes"]))
            && no_height
            && c.holes.is_empty()
        {
            let within = crate::skeleton::roof(&c.outer, &[], 0.7);
            if let Some([ring]) = within.as_ref().map(|r| &r.top[..]) {
                if mesh::signed_area(ring) > 4.0 {
                    let mut hole = ring.clone();
                    hole.reverse();
                    c.holes.push(hole);
                    t.insert("height".into(), "2.8".into());
                    t.insert("windows".into(), "no".into());
                    t.insert("roof:shape".into(), "flat".into());
                    *st.features
                        .entry("ruins, their walls without a roof".into())
                        .or_default() += 1;
                }
            }
        }
        // a ball has no windows, nor has a great stupa of stone (Borobudur)
        if is(t, "building:shape", &["sphere"])
            || is(t, "building", &["temple"])
                && is(t, "building:material", &["stone"])
                && crate::gaps::circle(&c.outer).is_none()
                && mesh::signed_area(&c.outer).abs() > 4000.0
        {
            t.entry("windows".into()).or_insert_with(|| "no".into());
        }
        // a monument has no rooms (Queen Victoria's in London)
        if is(t, "historic", &["monument", "memorial"])
            && is(t, "building", &["yes", "monument", "memorial"])
            && !is(t, "tourism", &["museum", "gallery"])
            && !t.contains_key("building:levels")
            && !t.contains_key("amenity")
            && mesh::signed_area(&c.outer).abs() < 500.0
        {
            t.entry("windows".into()).or_insert_with(|| "no".into());
            t.entry("roof:shape".into())
                .or_insert_with(|| "flat".into());
        }
        // the towers and galleries on the walls of a Japanese castle (yagura) and whatever
        // else stands by the keep: two white storeys under tiles
        let by_keep = || {
            let q = roof::centroid(&c.outer);
            keeps
                .iter()
                .any(|k| (k[0] - q[0]).hypot(k[1] - q[1]) < 80.0)
        };
        if no_height
            && is(t, "building", &["yes"])
            && !is(t, "castle_type", &["shiro"])
            && (t.get("name").is_some_and(|n| n.contains('櫓')) || by_keep())
        {
            for (k, v) in [
                ("height", "7.5"),
                ("building:colour", "#ecebe6"),
                ("roof:colour", "#5c636b"),
                ("roof:shape", "hipped"),
            ] {
                t.entry(k.into()).or_insert_with(|| v.into());
            }
        }
        // the pyramids of Egypt are of the stone of the desert, not of bright brick
        if is(t, "historic:civilization", &["ancient_egyptian"])
            && is(t, "roof:shape", &["pyramidal"])
        {
            t.insert("roof:colour".into(), "#cdb58a".into());
            t.insert("building:colour".into(), "#cdb58a".into());
        }
    }

    // A church of which the map has an outline and a height: 81 m is how high its tower goes,
    // not a block of that height (the Saviour on the Blood in St Petersburg).
    if opts.guess_styles {
        let (mut towers, mut churches) = (Vec::new(), 0);
        for i in 0..cands.len() {
            let c = &cands[i];
            let is = |k: &str, v: &[&str]| c.tags.get(k).is_some_and(|x| v.contains(&x.as_str()));
            let area = mesh::signed_area(&c.outer).abs();
            if c.is_part
                || c.laid
                || !is("building", &["church", "cathedral", "basilica"])
                || is("religion", &["muslim"])
                || crate::landmarks::of(&c.tags).is_some()
                || area < 300.0
            {
                continue;
            }
            // what a nave of that size may reach
            let nave = (0.45 * area.sqrt()).clamp(9.0, 26.0);
            let Some(h) = parse_num(&c.tags, "height").filter(|h| *h > 28.0 && *h > 1.8 * nave)
            else {
                continue;
            };
            // (domes and towers of its own on the map: only the body is brought down)
            let with_parts = cands.iter().any(|o| {
                o.is_part && o.outer.len() > 2 && roof::contains(&c.outer, roof::centroid(&o.outer))
            });
            if with_parts {
                cands[i].tags.insert("height".into(), format!("{nave:.2}"));
                continue;
            }
            let Some(tower) = church_tower(&c.outer, &c.holes, &c.tags) else {
                continue;
            };
            let colour = c.tags.get("building:colour").cloned();
            let onion = orthodox(&c.tags);
            let mut raise = |ring: Vec<P2>, h: f64, cap: f64| {
                let top = if onion { "onion" } else { "pyramidal" };
                let mut t = Tags::new();
                for (k, v) in [
                    ("building:part", "yes".to_string()),
                    ("height", format!("{h:.2}")),
                    ("roof:shape", top.to_string()),
                    ("roof:height", format!("{cap:.2}")),
                    ("windows", "no".to_string()),
                ] {
                    t.insert(k.into(), v);
                }
                if let Some(v) = &colour {
                    t.insert("building:colour".into(), v.clone());
                }
                towers.push(Candidate {
                    way: 0,
                    bbox: bbox(&ring),
                    outer: ring,
                    holes: Vec::new(),
                    is_part: true,
                    tags: t,
                    arena: None,
                    laid: true,
                });
            };
            if onion {
                // five domes: a great one over the middle, four small ones round it
                let m = roof::centroid(&tower);
                let r = 0.7 * roof::short_long(&tower).0;
                let eight = |c: P2, r: f64| -> Vec<P2> {
                    (0..8)
                        .map(|k| {
                            let a = (k as f64 + 0.5) * std::f64::consts::FRAC_PI_4;
                            [c[0] + r * a.cos(), c[1] + r * a.sin()]
                        })
                        .collect()
                };
                raise(eight(m, r), h, 0.24 * h);
                for q in &tower {
                    let c = [0, 1].map(|k| m[k] + 2.1 * (q[k] - m[k]));
                    let there = roof::contains(&cands[i].outer, c)
                        && roof::dist_to_ring(&cands[i].outer, c) > 0.5 * r;
                    if there {
                        raise(eight(c, 0.55 * r), 0.62 * h, 0.13 * h);
                    }
                }
            } else {
                raise(tower, h, (0.3 * h).min(0.8 * area.sqrt()));
            }
            churches += 1;
            let t = &mut cands[i].tags;
            let hips = !t.contains_key("roof:shape");
            t.insert("height".into(), format!("{nave:.2}"));
            if hips {
                t.insert("roof:shape".into(), "hipped".into());
                t.insert("roof:height".into(), format!("{:.2}", 0.3 * nave));
            }
        }
        if churches > 0 {
            st.features.insert(
                "churches whose height is their tower's, on a lower body, guessed \
                 (--no-guessed-styles)"
                    .into(),
                churches,
            );
        }
        cands.extend(towers);
    }

    // fortresses and towers of defence: bare stone, flat, with battlements (forts.rs)
    let mut fort = vec![false; cands.len()];
    for (c, fort) in cands.iter_mut().zip(&mut fort) {
        if opts.known_landmarks && !c.is_part {
            crate::forts::known(&mut c.tags);
        }
        *fort = !c.laid && crate::forts::is_fort(&c.tags) && crate::forts::dress(&mut c.tags);
    }

    // a museum whose parts say how high they are and nothing of their skin
    if opts.known_landmarks {
        let whole = cands
            .iter()
            .find(|c| !c.is_part && crate::landmarks::is_guggenheim_bilbao(&c.tags))
            .map(|c| c.outer.clone());
        if let Some(outer) = whole {
            let mid = roof::centroid(&outer);
            let mut skinned = 0;
            for c in cands.iter_mut().filter(|c| c.is_part) {
                let p = roof::centroid(&c.outer);
                if roof::contains(&outer, p) {
                    let out = (p[0] - mid[0]).atan2(p[1] - mid[1]);
                    crate::landmarks::skin(&c.outer, out, &mut c.tags);
                    skinned += 1;
                }
            }
            if skinned > 0 {
                *st.features
                    .entry(crate::landmarks::COUNT.into())
                    .or_default() += 1;
            }
        }
    }

    // 2. Outlines that contain building:parts are drawn by their parts instead (S3DB rule).
    let part_centres: Vec<(P2, usize)> = cands
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_part)
        .map(|(i, c)| (roof::centroid(&c.outer), i))
        .collect();
    let mut has_parts = vec![false; cands.len()];
    let mut parts_in: Vec<Vec<usize>> = vec![Vec::new(); cands.len()];
    // Parts of a mosque or church outline are parts of a place of worship too: the
    // courtyard arcade of a mosque must not get apartment windows and balconies.
    let mut in_worship: Vec<Option<usize>> = vec![None; cands.len()];
    // A dome drawn as a part with its height alone stands on the building, not on the ground
    // (the 57 domes of the Sheikh Zayed mosque, whose outline says how high the body is).
    {
        let bodies: Vec<(Vec<P2>, f64, Option<String>)> = cands
            .iter()
            .filter(|c| !c.is_part && is_worship(&c.tags))
            .filter_map(|c| {
                let colour = c.tags.get("roof:colour").cloned();
                Some((c.outer.clone(), parse_num(&c.tags, "height")?, colour))
            })
            .collect();
        for c in cands.iter_mut().filter(|c| c.is_part && !c.laid) {
            let is_dome = c.tags.get("building:part").is_some_and(|v| v == "dome");
            let low = ["min_height", "building:min_level"];
            if !is_dome || low.iter().any(|k| c.tags.contains_key(*k)) {
                continue;
            }
            let Some((m, r)) = crate::gaps::circle(&c.outer) else {
                continue;
            };
            let Some(h) = parse_num(&c.tags, "height") else {
                continue;
            };
            let body = bodies
                .iter()
                .find(|(o, z, _)| *z < h - 1.0 && *z >= 3.0 && roof::contains(o, m));
            if let Some((_, z, colour)) = body {
                if let Some(k) = colour {
                    c.tags
                        .entry("roof:colour".into())
                        .or_insert_with(|| k.clone());
                }
                c.tags.insert("min_height".into(), format!("{z:.2}"));
                c.tags.insert("roof:shape".into(), "dome".into());
                c.tags
                    .insert("roof:height".into(), format!("{:.2}", r.min(h - z)));
                *st.features
                    .entry("domes set on the body of their mosque or church".into())
                    .or_default() += 1;
            }
        }
    }

    // The outline each part stands in, where it says what the building is: the smallest
    // such one (Anıtkabir's columns stand in two, and the inner one is only building=yes).
    let mut outline_of: Vec<Option<usize>> = vec![None; cands.len()];
    for (i, c) in cands.iter().enumerate() {
        if c.is_part {
            continue;
        }
        let b = c.bbox;
        let worship_outline = is_worship(&c.tags);
        for (p, j) in &part_centres {
            // (the terrace a mosque stands on is not drawn by the mosque's parts)
            if (worship_outline || !cands[*j].laid)
                && p[0] >= b[0]
                && p[0] <= b[2]
                && p[1] >= b[1]
                && p[1] <= b[3]
                && roof::contains(&c.outer, *p)
            {
                has_parts[i] = true;
                parts_in[i].push(*j);
                let area = |k: usize| mesh::signed_area(&cands[k].outer).abs();
                if style::says_kind(&c.tags) && outline_of[*j].is_none_or(|k| area(i) < area(k)) {
                    outline_of[*j] = Some(i);
                }
                if worship_outline {
                    in_worship[*j] = Some(i);
                }
            }
        }
    }

    // Mosques with a mapped dome (Hagia Sophia is building=church, building:use=mosque).
    let leaded: Vec<bool> = cands
        .iter()
        .zip(&parts_in)
        .map(|(c, parts)| {
            let is = |k: &str, v: &str| c.tags.get(k).is_some_and(|x| x == v);
            (is("building", "mosque") || is("building:use", "mosque") || is("religion", "muslim"))
                && parts
                    .iter()
                    .any(|&p| cands[p].tags.get("roof:shape").is_some_and(|s| s == "dome"))
        })
        .collect();

    // An outline of which a few parts cover less than half is only begun: Istanbul's
    // Süleymaniye Mosque has one part and its minarets, Venice's Palazzo Bembo a corner. It
    // is drawn as well, or most of the building would be missing. Many parts are a building
    // drawn in detail, with open space between (the columns of Anıtkabir), but not in a
    // church: its outline is roofed over, so the same half decides however many towers it
    // has (the Sagrada Família). Where the parts cover more than that, they are the body.
    const FEW: usize = 12;
    for i in 0..cands.len() {
        let c = &cands[i];
        let church = matches!(
            c.tags.get("building").map(String::as_str),
            Some("church" | "cathedral" | "basilica" | "chapel")
        );
        if !has_parts[i] || (parts_in[i].len() > FEW && !church) {
            continue;
        }
        let b = c.bbox;
        const N: usize = 24;
        let (mut n, mut covered) = (0, 0);
        for k in 0..N * N {
            let q = [
                b[0] + (b[2] - b[0]) * ((k % N) as f64 + 0.5) / N as f64,
                b[1] + (b[3] - b[1]) * ((k / N) as f64 + 0.5) / N as f64,
            ];
            let on = |c: &Candidate| {
                roof::contains(&c.outer, q) && !c.holes.iter().any(|h| roof::contains(h, q))
            };
            if on(c) {
                n += 1;
                covered += parts_in[i].iter().any(|&p| on(&cands[p])) as usize;
            }
        }
        // The height of a tower or a mosque is that of its tallest part: a body that high
        // would swallow the rest, and how high the body is the map does not say.
        let tallest = parts_in[i]
            .iter()
            .filter_map(|&p| parse_num(&cands[p].tags, "height"))
            .fold(0.0, f64::max);
        let of_its_top = parse_num(&c.tags, "height")
            .is_some_and(|h| (h - tallest).abs() <= 1.0 && (h > 30.0 || is_worship(&c.tags)));
        // The leaning tower of Pisa: its foot is a part, 13 m of 56, the rest only the outline.
        let rises = style::old_tower(&c.tags)
            && tallest > 0.0
            && parse_num(&c.tags, "height").is_some_and(|h| h > 1.5 * tallest);
        // what begins in the air is no outline of what stands under it, but a piece on top
        // (the decks and the mast of Tokyo Tower, each a building of its own)
        let above = ["min_height", "building:min_level"]
            .iter()
            .filter_map(|k| parse_num(&c.tags, k))
            .any(|z| z >= 5.0);
        if rises || above {
            has_parts[i] = false;
        } else if covered * 2 < n && !of_its_top {
            has_parts[i] = false;
            *st.features
                .entry("buildings drawn whole, as their parts cover less than half".into())
                .or_default() += 1;
        }
    }

    // A tower of which the map has only the top as parts, all of them high in the air (Giotto's
    // campanile): the outline is its body, up to the lowest of them.
    for i in 0..cands.len() {
        if !has_parts[i] || parts_in[i].iter().any(|&p| cands[p].laid) {
            continue;
        }
        // (minarets beside the body, from the ground up, are not it)
        let slim = |p: usize| mesh::signed_area(&cands[p].outer).abs() < 45.0;
        let low = parts_in[i]
            .iter()
            .map(|&p| (p, parse_num(&cands[p].tags, "min_height").unwrap_or(0.0)))
            .filter(|&(p, z)| z > 0.0 || !slim(p))
            .map(|(_, z)| z)
            .fold(f64::MAX, f64::min);
        let top = parse_num(&cands[i].tags, "height").unwrap_or(0.0);
        if (8.0..f64::MAX).contains(&low) && low > 0.4 * top && low <= top + 1.0 {
            has_parts[i] = false;
            cands[i].tags.insert("height".into(), format!("{low:.2}"));
            cands[i].tags.insert("roof:shape".into(), "flat".into());
            *st.features
                .entry("towers drawn up to the parts at their top".into())
                .or_default() += 1;
        }
    }

    // Spatial grid of drawn footprints, to find walls that touch a neighbour.
    const CELL: f64 = 32.0;
    let cell = |x: f64, y: f64| ((x / CELL).floor() as i64, (y / CELL).floor() as i64);
    let mut grid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, c) in cands.iter().enumerate() {
        if has_parts[i] {
            continue;
        }
        let (a, b) = (cell(c.bbox[0], c.bbox[1]), cell(c.bbox[2], c.bbox[3]));
        for gx in a.0..=b.0 {
            for gy in a.1..=b.1 {
                grid.entry((gx, gy)).or_default().push(i);
            }
        }
    }
    let mut facades = FacadeMeshes::default();

    // Context for choosing styles: the country, and landmarks of a historic quarter
    // (named Ottoman monuments, historic or heritage objects, notable places of worship, museums).
    let turkey = style::in_turkey(st.centre[0], st.centre[1]);
    let country = style::country(st.centre[0], st.centre[1]);
    let mut small_house = vec![false; cands.len()];
    // castles and the like, for the parts that stand on them
    let forts: Vec<Vec<P2>> = cands
        .iter()
        .filter(|c| opts.pcg && !c.is_part && no_kit(&c.tags))
        .map(|c| c.outer.clone())
        .collect();
    // what roofs houses have here (roofland.rs)
    let land = crate::roofland::at(st.centre[0], st.centre[1]);
    let mut landmarks: Vec<P2> = Vec::new();
    for nd in osm.nodes.values() {
        if style::is_landmark(&nd.tags) {
            landmarks.push(proj.xy(nd.lat, nd.lon));
        }
    }
    for w in &osm.ways {
        if style::is_landmark(&w.tags) {
            if let Some(p) = w.refs.first().and_then(|r| osm.nodes.get(r)) {
                landmarks.push(proj.xy(p.lat, p.lon));
            }
        }
    }

    // Land-use areas (industrial estate, shopping street, a school's grounds, ...): the
    // smallest one holding a building's centre says what kind of place it stands in.
    let mut zones: Vec<(&'static str, Vec<P2>, f64)> = Vec::new();
    for w in &osm.ways {
        if let Some(z) = zone_of(&w.tags) {
            if w.refs.len() >= 4 && w.refs.first() == w.refs.last() {
                if let Some(r) = clean_ring(&w.refs, true) {
                    let a = mesh::signed_area(&r).abs();
                    zones.push((z, r, a));
                }
            }
        }
    }
    for r in &osm.relations {
        let Some(z) = zone_of(&r.tags) else { continue };
        if r.tags.get("type").map(|s| s.as_str()) != Some("multipolygon") {
            continue;
        }
        let outer: Vec<Vec<i64>> = r
            .members
            .iter()
            .filter(|m| m.kind == "way" && (m.role == "outer" || m.role.is_empty()))
            .filter_map(|m| ways_by_id.get(&m.id).map(|w| w.refs.clone()))
            .collect();
        for ring in assemble_rings(outer)
            .iter()
            .filter_map(|x| clean_ring(x, true))
        {
            let a = mesh::signed_area(&ring).abs();
            zones.push((z, ring, a));
        }
    }

    // Neighbourhood grain: how many buildings stand within 60 m and how big they are.
    let cinfo: Vec<(P2, f64)> = cands
        .iter()
        .map(|c| (roof::centroid(&c.outer), mesh::signed_area(&c.outer).abs()))
        .collect();
    let mut ngrid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, (p, _)) in cinfo.iter().enumerate() {
        if !cands[i].is_part {
            ngrid
                .entry(((p[0] / 60.0).floor() as i64, (p[1] / 60.0).floor() as i64))
                .or_default()
                .push(i);
        }
    }
    let neighbours = |i: usize| -> (usize, f64) {
        let p = cinfo[i].0;
        let (gx, gy) = ((p[0] / 60.0).floor() as i64, (p[1] / 60.0).floor() as i64);
        let mut a: Vec<f64> = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &j in ngrid.get(&(gx + dx, gy + dy)).into_iter().flatten() {
                    let q = cinfo[j].0;
                    if j != i && (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) < 3600.0 {
                        a.push(cinfo[j].1);
                    }
                }
            }
        }
        a.sort_by(|x, y| x.total_cmp(y));
        (a.len(), a.get(a.len() / 2).copied().unwrap_or(0.0))
    };

    // corners by the buildings that have them (sheds left out), for houses in a row
    let corner = |p: &P2| ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64);
    let mut corners: HashMap<(i64, i64), u32> = HashMap::new();
    for (c, (_, area)) in cands.iter().zip(&cinfo) {
        if !c.is_part && *area >= 40.0 {
            for p in &c.outer {
                *corners.entry(corner(p)).or_default() += 1;
            }
        }
    }
    let in_a_row = |i: usize| {
        let shared = |p: &&P2| corners.get(&corner(p)).is_some_and(|n| *n > 1);
        cands[i].outer.iter().filter(shared).count() > 1
    };

    // the streets, driveways and barriers that gardens and garages go by (gardens.rs)
    let lawns = land.garden != crate::roofland::Garden::None;
    let mut ways = Vec::new();
    let (mut drives, mut barriers) = (Vec::new(), Vec::new());
    if opts.guess_gardens && lawns || opts.guess_house_details {
        for w in &osm.ways {
            let road = road_width(&w.tags).filter(|_| !w.tags.contains_key("area"));
            let barrier = w.tags.contains_key("barrier");
            if road.is_none() && !barrier || is_bld(&w.tags) {
                continue;
            }
            let Some(line) = pts_of(&w.refs) else {
                continue;
            };
            let drive = w.tags.get("service").is_some_and(|s| s == "driveway");
            // (not off a motorway, nor along a back lane)
            let street = matches!(
                w.tags.get("highway").map(String::as_str),
                Some(
                    "residential"
                        | "living_street"
                        | "unclassified"
                        | "tertiary"
                        | "secondary"
                        | "road"
                        | "service"
                )
            ) && !w.tags.contains_key("service");
            for s in line.windows(2) {
                if let Some(width) = road {
                    ways.push(crate::gardens::Way {
                        a: s[0],
                        b: s[1],
                        half: width / 2.0,
                        cars: street,
                    });
                }
                if drive {
                    drives.push((s[0], s[1]));
                }
                if barrier {
                    barriers.push((s[0], s[1]));
                }
            }
        }
    }
    let family_home = |t: &Tags, area: f64| {
        (45.0..420.0).contains(&area)
            && matches!(
                t.get("building").map(String::as_str),
                Some(
                    "yes"
                        | "house"
                        | "detached"
                        | "semidetached_house"
                        | "bungalow"
                        | "villa"
                        | "residential"
                        | "cabin"
                )
            )
    };
    let drive_spots = {
        let outlines: Vec<&[P2]> = cands.iter().map(|c| &c.outer[..]).collect();
        let homes: Vec<bool> = cands
            .iter()
            .zip(&cinfo)
            .map(|(c, (_, area))| lawns && !c.is_part && family_home(&c.tags, *area))
            .collect();
        crate::gardens::drives(&outlines, &homes, &ways, &drives, land.garden)
    };
    // how far a road, of any kind, is from a wall that looks its way
    let mut roads_near: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let square = |v: f64| (v / 30.0).floor() as i64;
    for (k, w) in ways.iter().enumerate() {
        for x in square(w.a[0].min(w.b[0]))..=square(w.a[0].max(w.b[0])) {
            for y in square(w.a[1].min(w.b[1]))..=square(w.a[1].max(w.b[1])) {
                roads_near.entry((x, y)).or_default().push(k);
            }
        }
    }
    let road_before = |p: P2, normal: P2| -> Option<f64> {
        let (cx, cy) = (square(p[0]), square(p[1]));
        (cx - 1..=cx + 1)
            .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
            .filter_map(|k| roads_near.get(&k))
            .flatten()
            .filter_map(|&k| {
                let w = &ways[k];
                let q = nearest_on(w.a, w.b, p);
                let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                let d = dx.hypot(dy);
                let faces = dx * normal[0] + dy * normal[1] > 0.7 * d;
                (faces && d < 25.0).then_some(d)
            })
            .min_by(f64::total_cmp)
    };

    // famous buildings in their own shape, and what the map has within them, which they draw
    let mut famous: Vec<Option<crate::landmarks::Built>> = Vec::new();
    famous.resize_with(cands.len(), || None);
    let mut arches = vec![false; cands.len()];
    let mut in_famous = vec![false; cands.len()];
    let mut additions: Vec<(Vec<P2>, crate::landmarks::Built)> = Vec::new();
    for i in 0..cands.len() {
        let c = &cands[i];
        let Some(what) = crate::landmarks::of(&c.tags) else {
            // an arch of triumph is there to walk through, whichever it is
            // (three ways of one size in Hadrian's gate, a building of no kind to the map)
            let is = |k: &str, v: &str| c.tags.get(k).is_some_and(|x| x == v);
            let hadrian = is("wikidata", "Q1283114");
            let arch = is("building", "triumphal_arch") || hadrian;
            let gate = is("historic", "city_gate") || is("building", "city_gate");
            // the towers and the bells of the temples of the south-east of Asia
            let [la, lo] = st.centre;
            let there = (-11.0..21.5).contains(&la) && (92.0..125.0).contains(&lo);
            let buddhist = c.tags.get("religion").is_none_or(|r| r == "buddhist");
            let temple = there && buddhist && is("building", "temple") || is("man_made", "stupa");
            if opts.known_landmarks && temple && !in_famous[i] && !has_parts[i] {
                let ring = &c.outer;
                let r = (mesh::signed_area(ring).abs() / std::f64::consts::PI).sqrt();
                let m = roof::centroid(ring);
                let h = parse_num(&c.tags, "height");
                let on = parse_num(&c.tags, "min_height").unwrap_or(0.0);
                if is("tower:type", "pagoda") && r < 12.0 && on == 0.0 {
                    famous[i] = crate::wonders::prang(m, r, h.unwrap_or(5.2 * r), None);
                } else if let Some((m, r)) = crate::gaps::circle(ring).filter(|k| k.1 < 9.0) {
                    // what it stands on: the highest of the terraces under it
                    let under = cands
                        .iter()
                        .filter(|o| o.outer.len() > 3 && roof::contains(&o.outer, m))
                        .filter(|o| mesh::signed_area(&o.outer).abs() > 6.0 * r * r)
                        .filter_map(|o| parse_num(&o.tags, "height"))
                        .fold(0.0, f64::max);
                    let foot = if under > 0.0 { under } else { on };
                    let high = h.filter(|h| *h > foot + r).map_or(2.0 * r, |h| h - foot);
                    let mut b = crate::landmarks::Built::default();
                    let skin = crate::wonders::STUPA;
                    crate::wonders::stupa(&mut b, m, r, foot, high, skin);
                    famous[i] = Some(b);
                }
                continue;
            }
            if opts.known_landmarks
                && (arch || gate)
                && !c.is_part
                && parts_in[i].is_empty()
                && c.holes.is_empty()
                && !in_famous[i]
            {
                let h = parse_num(&c.tags, "height").or(hadrian.then_some(8.5));
                famous[i] = if arch {
                    crate::balyan::triumphal(&c.outer, h, hadrian)
                } else {
                    crate::balyan::town_gate(&c.outer, h)
                };
                arches[i] = famous[i].is_some();
            }
            continue;
        };
        // (the first of that name; a building drawn by its parts knows its own shape)
        if !opts.known_landmarks
            || c.is_part
            || in_famous[i]
            || parts_in[i].len() > 3 && !what.over_parts() && !what.adds()
        {
            continue;
        }
        let within = |r: &[P2]| r.len() > 2 && roof::contains(&c.outer, roof::centroid(r));
        let inside: Vec<(&Tags, Vec<P2>)> = osm
            .ways
            .iter()
            .filter(|w| w.id != c.way && w.refs.len() > 3 && w.refs.first() == w.refs.last())
            .filter(|w| {
                ["building", "building:part", "amenity"]
                    .iter()
                    .any(|k| w.tags.contains_key(*k))
            })
            .filter_map(|w| {
                let mut r = pts_of(&w.refs)?;
                r.pop();
                within(&r).then_some((&w.tags, r))
            })
            .collect();
        let site = crate::landmarks::Site {
            outer: &c.outer,
            holes: &c.holes,
            inside: &inside,
            xy: &|la, lo| proj.xy(la, lo),
            ground: &|p| gz(p[0], p[1]),
            height: parse_num(&c.tags, "height"),
        };
        let built = crate::landmarks::build(what, &site);
        if what.adds() {
            let Some(built) = built else { continue };
            for (j, o) in cands.iter().enumerate() {
                in_famous[j] |= o.is_part && what.stands_for(&o.tags) && within(&o.outer);
            }
            additions.push((c.outer.clone(), built));
            continue;
        }
        famous[i] = built;
        if famous[i].is_some() {
            for (j, o) in cands.iter().enumerate() {
                in_famous[j] |= j != i && within(&o.outer);
            }
        }
    }

    let mut g_buildings: Vec<crate::gameplay::GBuilding> = Vec::new();
    let (mut garage_doors, mut chimneys) = (0, 0);
    let mut g_doors: Vec<(i64, String, [f64; 5])> = Vec::new();
    let mut g_roads: Vec<(Vec<P2>, f64)> = Vec::new();
    let mut r_buildings: Vec<(i64, Vec<P2>, f64, f64)> = Vec::new();
    let mut r_roads: Vec<(Vec<P2>, f64, f64)> = Vec::new();
    let mut p_buildings: Vec<serde_json::Value> = Vec::new();
    let mut p_roads: Vec<serde_json::Value> = Vec::new();
    let mut p_trees: Vec<serde_json::Value> = Vec::new();
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let mut g_rooms: Vec<crate::interior::Room> = Vec::new();
    // ministries, schools, hotels... mapped as points inside buildings
    let prog_pois: Vec<(P2, &'static str)> = osm
        .nodes
        .values()
        .filter_map(|n| program_of(&n.tags).map(|p| (proj.xy(n.lat, n.lon), p)))
        .collect();
    // shops, cafes, banks... mapped as points, by 50 m cell (for the shop-front rule)
    // (each with whether it lies inside some building: then only that building has it)
    let mut shop_points: HashMap<(i64, i64), Vec<(P2, bool)>> = HashMap::new();
    for n in osm.nodes.values() {
        let t = &n.tags;
        let shop = t.contains_key("shop")
            || matches!(
                t.get("amenity").map(String::as_str),
                Some(
                    "restaurant"
                        | "cafe"
                        | "bank"
                        | "pharmacy"
                        | "fast_food"
                        | "bar"
                        | "pub"
                        | "ice_cream"
                        | "bureau_de_change"
                )
            );
        if shop && !t.contains_key("building") {
            let p = proj.xy(n.lat, n.lon);
            let in_some = cands.iter().any(|c| {
                p[0] >= c.bbox[0]
                    && p[0] <= c.bbox[2]
                    && p[1] >= c.bbox[1]
                    && p[1] <= c.bbox[3]
                    && roof::contains(&c.outer, p)
            });
            shop_points
                .entry(((p[0] / 50.0).floor() as i64, (p[1] / 50.0).floor() as i64))
                .or_default()
                .push((p, in_some));
        }
    }
    // the same with what they are called and sell, for their fronts; each is drawn once
    let mut front_shops: HashMap<(i64, i64), Vec<crate::shops::Shop>> = HashMap::new();
    let mut shops_drawn: std::collections::HashSet<[u64; 2]> = Default::default();
    let mut shop_fronts = crate::shops::Fronts::default();
    let mut shop_front_count = 0;
    if opts.guess_shop_fronts && opts.facades {
        for n in osm.nodes.values() {
            let p = proj.xy(n.lat, n.lon);
            let Some(mut s) = crate::shops::shop(&n.tags, p, false) else {
                continue;
            };
            s.inside = cands.iter().any(|c| {
                (c.bbox[0]..=c.bbox[2]).contains(&p[0])
                    && (c.bbox[1]..=c.bbox[3]).contains(&p[1])
                    && roof::contains(&c.outer, p)
            });
            let at = ((p[0] / 50.0).floor() as i64, (p[1] / 50.0).floor() as i64);
            front_shops.entry(at).or_default().push(s);
        }
    }
    // shops and cafes mapped as points inside buildings
    let pois: Vec<(P2, &'static str)> = osm
        .nodes
        .values()
        .filter_map(|n| {
            ["shop", "amenity", "craft"]
                .iter()
                .find_map(|k| n.tags.get(*k).and_then(|v| crate::interior::shop_kind(v)))
                .map(|kind| (proj.xy(n.lat, n.lon), kind))
        })
        .collect();
    // each enterable building's insides, kept apart so a game can load them one by one
    let mut insides: Vec<(i64, [Mesh; 4])> = Vec::new();
    // landing places, some of them on roofs
    let helipads: Vec<(P2, f64)> = osm
        .ways
        .iter()
        .filter(|w| w.tags.get("aeroway").map(String::as_str) == Some("helipad"))
        .filter_map(|w| pts_of(&w.refs))
        .filter(|l| !l.is_empty())
        .map(|l| {
            let n = l.len() as f64;
            let sum = l.iter().fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
            let mid = [sum[0] / n, sum[1] / n];
            let r = l
                .iter()
                .map(|p| (p[0] - mid[0]).hypot(p[1] - mid[1]))
                .fold(8.0, f64::max);
            (mid, r)
        })
        .collect();
    let (mut rooftop_glass, mut rooftop_metal, mut rooftop_tanks) =
        (Mesh::default(), Mesh::default(), Mesh::default());

    // 3. Build each candidate.
    // Without a requested area, keep parks, woods and walls to the built-up part (land-use
    // polygons can be kilometres wide).
    let feat_clip = clip_sq.or_else(|| {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for c in &cands {
            b = [
                b[0].min(c.bbox[0]),
                b[1].min(c.bbox[1]),
                b[2].max(c.bbox[2]),
                b[3].max(c.bbox[3]),
            ];
        }
        for w in osm.ways.iter().filter(|w| w.tags.contains_key("highway")) {
            for p in w.refs.iter().filter_map(|r| osm.nodes.get(r)) {
                let [x, y] = proj.xy(p.lat, p.lon);
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
        b = [b[0] - 30.0, b[1] - 30.0, b[2] + 30.0, b[3] + 30.0];
        if let Some(q) = opts.cover {
            let (p, q) = (proj.xy(q[0], q[1]), proj.xy(q[2], q[3]));
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(q[0]),
                b[3].max(q[1]),
            ];
        }
        (b[0] < b[2]).then_some(b)
    });
    // On real terrain the ground grid is coarse, so lay covers a little higher (roads: 0.25).
    let fz = |x: f64, y: f64| gz(x, y) + if base.is_some() { 0.15 } else { 0.0 };
    // Props take the map objects they have a model for; the street-object pass skips those.
    let mut placer = opts
        .props
        .as_deref()
        .map(|p| crate::props::Placer::new(p, &gz));
    let mut claim = |spot: crate::props::Spot| placer.as_mut().is_some_and(|pl| pl.place(spot));
    let mut feats = crate::features::build(
        osm,
        &proj,
        &fz,
        feat_clip,
        &is_bld,
        &opts.street_objects,
        opts.guess_paving,
        opts.guess_tables,
        opts.guess_stalls,
        // (just over the roads)
        opts.low_bridges
            .then_some(ROAD_TOP + 0.02 + if base.is_some() { OVER_TERRAIN } else { 0.0 }),
        &mut claim,
    );
    let (prop_sets, prop_report) = match placer {
        Some(pl) => {
            let (s, r) = pl.finish();
            (s, Some(r))
        }
        None => (Vec::new(), None),
    };
    st.props = prop_report;
    // inside the features' area (crossings and roadside things)
    let clip_ok = |p: P2| {
        feat_clip.is_none_or(|q| p[0] >= q[0] && p[0] <= q[2] && p[1] >= q[1] && p[1] <= q[3])
    };
    // Railway level crossings and buffer stops (crossings.rs)
    {
        let d = crate::crossings::build(
            osm,
            &proj,
            &gz,
            &clip_ok,
            &|t: &Tags| road_width(t).unwrap_or(6.0),
            opts.guess_crossing_signs,
        );
        for (name, material, color, mesh) in [
            (
                "crossing_posts",
                "street_metal",
                [0.30, 0.31, 0.33],
                d.posts,
            ),
            ("crossing_red", "sign_paint", [0.80, 0.12, 0.10], d.red),
            ("crossing_white", "sign_paint", [0.93, 0.93, 0.92], d.white),
            ("crossing_lamps", "sign_paint", [0.95, 0.15, 0.10], d.lamps),
            ("buffer_stops", "concrete", [0.66, 0.65, 0.62], d.concrete),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.6,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Overhead lines over electrified track (catenary.rs)
    {
        let d = crate::catenary::build(osm, &proj, &gz, &clip_ok, &feats.skip_ways, &road_width);
        for (name, material, color, mesh) in [
            (
                "overhead_masts",
                "street_metal",
                [0.42, 0.45, 0.42],
                d.masts,
            ),
            ("overhead_wires", "wire", [0.30, 0.22, 0.15], d.wires),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.5,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Airfields: runways, taxiways, aprons, helipads (aero.rs)
    {
        let d = crate::aero::build(osm, &proj, &gz, &clip_ok, opts.guess_airfield_markings);
        for (name, material, color, mesh) in [
            (
                "airfield_concrete",
                "concrete",
                [0.70, 0.69, 0.66],
                d.concrete,
            ),
            ("airfield_asphalt", "asphalt", [0.24, 0.24, 0.25], d.asphalt),
            (
                "airfield_paint_white",
                "road_marking",
                [0.95, 0.95, 0.93],
                d.white,
            ),
            (
                "airfield_paint_yellow",
                "road_marking",
                [0.95, 0.78, 0.15],
                d.yellow,
            ),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.8,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Speed limit signs where the limit changes (speedsigns.rs; a guess)
    if opts.guess_speed_signs {
        let d = crate::speedsigns::build(osm, &proj, &gz, &clip_ok, &|t: &Tags| {
            road_width(t).unwrap_or(6.0)
        });
        for (name, material, color, mesh) in [
            (
                "speed_sign_poles",
                "street_metal",
                [0.55, 0.56, 0.57],
                d.poles,
            ),
            ("speed_sign_red", "sign_paint", [0.80, 0.10, 0.10], d.red),
            (
                "speed_sign_white",
                "sign_paint",
                [0.95, 0.95, 0.94],
                d.white,
            ),
            (
                "speed_sign_figures",
                "sign_paint",
                [0.05, 0.05, 0.05],
                d.black,
            ),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.6,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Fuel stations: pump islands, and a canopy where none is mapped (fuel.rs; guessed)
    if opts.guess_fuel_stations {
        let d = crate::fuel::build(osm, &proj, &gz, &clip_ok, &|t: &Tags| {
            road_width(t).unwrap_or(6.0)
        });
        for (name, material, color, mesh) in [
            ("fuel_islands", "concrete", [0.70, 0.69, 0.66], d.islands),
            ("fuel_pumps", "street_metal", [0.88, 0.88, 0.86], d.pumps),
            ("fuel_pump_faces", "sign_paint", [0.08, 0.09, 0.10], d.faces),
            (
                "fuel_canopies",
                "canopy_metal",
                [0.93, 0.93, 0.92],
                d.canopy,
            ),
            (
                "fuel_canopy_bands",
                "sign_paint",
                [0.10, 0.45, 0.30],
                d.fascia,
            ),
            (
                "fuel_canopy_columns",
                "street_metal",
                [0.80, 0.80, 0.80],
                d.columns,
            ),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.6,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Railway switches: blades and frogs; guessed machines and levers (switches.rs)
    {
        let d = crate::switches::build(osm, &proj, &gz, &clip_ok, opts.guess_switch_machines);
        for (name, material, color, mesh) in [
            ("switch_blades", "rail_steel", [0.45, 0.43, 0.42], d.blades),
            ("switch_frogs", "rail_steel", [0.40, 0.39, 0.38], d.frogs),
            (
                "switch_machines",
                "street_metal",
                [0.33, 0.36, 0.34],
                d.machines,
            ),
            (
                "switch_levers",
                "street_metal",
                [0.55, 0.20, 0.15],
                d.levers,
            ),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.5,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Piers: decks on piles (pier.rs)
    {
        let d = crate::pier::build(osm, &proj, &gz, &clip_ok);
        for (name, material, color, mesh) in [
            // a wooden deck walks like a wooden bridge deck (PIAP: yol); the piles keep a
            // name of their own, as shelter_wood does (no wood section in the game)
            ("pier_decks_wood", "wood_deck", [0.52, 0.38, 0.25], d.wood),
            ("pier_decks", "concrete", [0.68, 0.67, 0.64], d.concrete),
            ("pier_piles", "pier_wood", [0.36, 0.27, 0.19], d.piles),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.8,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Substation yards: a fence and transformers (substation.rs; guessed)
    if opts.guess_substations {
        let d = crate::substation::build(osm, &proj, &gz, &clip_ok);
        for (name, material, color, mesh) in [
            (
                "substation_fences",
                "fence_metal",
                [0.62, 0.64, 0.64],
                d.fence,
            ),
            (
                "substation_fence_posts",
                "street_metal",
                [0.50, 0.52, 0.52],
                d.posts,
            ),
            ("transformers", "street_metal", [0.42, 0.47, 0.44], d.tanks),
            (
                "transformer_fins",
                "street_metal",
                [0.36, 0.40, 0.38],
                d.fins,
            ),
            (
                "transformer_bushings",
                "concrete",
                [0.55, 0.36, 0.24],
                d.bushings,
            ),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.6,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    // Cameras, tram stop signs and underground car park entrances (roadside.rs)
    {
        let d = crate::roadside::build(osm, &proj, &gz, &clip_ok, &|t: &Tags| {
            road_width(t).unwrap_or(6.0)
        });
        for (name, material, color, mesh) in [
            (
                "roadside_poles",
                "street_metal",
                [0.45, 0.46, 0.48],
                d.metal,
            ),
            (
                "speed_cameras",
                "street_metal",
                [0.85, 0.85, 0.82],
                d.cameras,
            ),
            ("tram_stop_signs", "sign_paint", [0.10, 0.30, 0.65], d.signs),
            (
                "tram_stop_plates",
                "sign_paint",
                [0.93, 0.93, 0.92],
                d.plates,
            ),
            ("garage_portals", "concrete", [0.62, 0.61, 0.58], d.concrete),
            ("garage_dark", "concrete", [0.06, 0.06, 0.07], d.dark),
        ] {
            if !mesh.indices.is_empty() {
                feats.layers.push(crate::features::Layer {
                    name,
                    material,
                    color,
                    roughness: 0.6,
                    mesh,
                });
            }
        }
        for (k, n) in d.counts {
            *feats.counts.entry(k).or_default() += n;
        }
    }
    for (k, n) in &feats.counts {
        st.features.insert(k.to_string(), *n);
    }
    // Street segments in a 25 m grid, to find which walls face a street (front facades).
    let mut street_grid: HashMap<(i64, i64), Vec<StreetSeg>> = HashMap::new();
    for w in &osm.ways {
        let t = &w.tags;
        let Some(kind) = t.get("highway") else {
            continue;
        };
        if t.contains_key("area")
            || matches!(
                kind.as_str(),
                "footway"
                    | "path"
                    | "cycleway"
                    | "steps"
                    | "track"
                    | "bridleway"
                    | "corridor"
                    | "service"
            )
        {
            continue;
        }
        let half = road_width(t).unwrap_or(6.0) / 2.0;
        let Some(line) = pts_of(&w.refs) else {
            continue;
        };
        for sgm in line.windows(2) {
            let (a, b) = (sgm[0], sgm[1]);
            let (x0, x1) = (
                (a[0].min(b[0]) / 25.0).floor() as i64,
                (a[0].max(b[0]) / 25.0).floor() as i64,
            );
            let (y0, y1) = (
                (a[1].min(b[1]) / 25.0).floor() as i64,
                (a[1].max(b[1]) / 25.0).floor() as i64,
            );
            for gx in x0..=x1 {
                for gy in y0..=y1 {
                    street_grid.entry((gx, gy)).or_default().push((a, b, half));
                }
            }
        }
    }
    let near_street = |p: P2| -> bool {
        let k = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        street_grid.get(&k).is_some_and(|v| {
            v.iter().any(|(a, b, half)| {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = (dx * dx + dy * dy).max(1e-9);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let (qx, qy) = (a[0] + dx * t, a[1] + dy * t);
                ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt() <= half + 1.5
            })
        })
    };
    let mut bins = Bins::default();
    // wall tops (level heights, terrain lift included) of the buildings drawn so far, for
    // towers standing on them
    let mut drawn_tops: Vec<Option<f64>> = vec![None; cands.len()];
    // The mosque a minaret belongs to: the one it stands in, or the nearest within 30 m.
    let mosques: Vec<usize> = (0..cands.len())
        .filter(|&k| {
            let t = &cands[k].tags;
            !cands[k].is_part
                && is_worship(t)
                && !is_minaret(t)
                && (t.get("religion").map(String::as_str) == Some("muslim")
                    || t.get("building").map(String::as_str) == Some("mosque"))
        })
        .collect();
    let mosque_by = |p: P2| -> Option<usize> {
        let far = |k: usize| {
            if roof::contains(&cands[k].outer, p) {
                0.0
            } else {
                roof::dist_to_ring(&cands[k].outer, p)
            }
        };
        mosques
            .iter()
            .map(|&k| (k, far(k)))
            .filter(|x| x.1 <= 30.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    };
    // A building standing wholly inside a larger one (a tower on a podium) is drawn after
    // the others, largest first, so the podium's real wall top is known by then.
    let inside_larger = |i: usize| -> bool {
        let c = &cands[i];
        if c.is_part || c.outer.len() < 3 {
            return false;
        }
        let ctr = roof::centroid(&c.outer);
        let a = mesh::signed_area(&c.outer).abs();
        grid.get(&cell(ctr[0], ctr[1])).is_some_and(|v| {
            v.iter().any(|&j| {
                let o = &cands[j];
                j != i
                    && !o.is_part
                    && mesh::signed_area(&o.outer).abs() >= 1.5 * a
                    && c.outer.iter().all(|&p| roof::contains(&o.outer, p))
            })
        })
    };
    let (mut towers, mut order): (Vec<usize>, Vec<usize>) =
        (0..cands.len()).partition(|&i| inside_larger(i));
    towers.sort_by(|&a, &b| {
        mesh::signed_area(&cands[b].outer)
            .abs()
            .total_cmp(&mesh::signed_area(&cands[a].outer).abs())
            .then(a.cmp(&b))
    });
    order.extend(towers);
    // domes last: they stand on the roofs drawn before them
    order.sort_by_key(|&i| cands[i].is_part && is_dome(&cands[i]));
    // A building's height on the height grid. A large footprint the grid puts at ground level
    // was built after the survey (Malatya's post-2023 blocks read 2.5-5 m) or is a hall: not a
    // height to trust, the usual guess is closer (tools/style-eval/gem_levels.md): Err.
    // the tallest height the map gives in each cell of 60 m, for the huts beside a tower
    let cell60 = |v: f64| (v / 60.0).floor() as i64;
    let mut tallest_in: BTreeMap<(i64, i64), f64> = BTreeMap::new();
    for c in &cands {
        let Some(h) = parse_num(&c.tags, "height").filter(|h| *h > 10.0) else {
            continue;
        };
        for x in cell60(c.bbox[0])..=cell60(c.bbox[2]) {
            for y in cell60(c.bbox[1])..=cell60(c.bbox[3]) {
                let t = tallest_in.entry((x, y)).or_default();
                *t = t.max(h);
            }
        }
    }
    let tall_near = |b: &[f64; 4]| -> Option<f64> {
        (cell60(b[0] - 30.0)..=cell60(b[2] + 30.0))
            .flat_map(|x| (cell60(b[1] - 30.0)..=cell60(b[3] + 30.0)).map(move |y| (x, y)))
            .filter_map(|k| tallest_in.get(&k).copied())
            .max_by(f64::total_cmp)
    };
    let mut at_cliff = std::collections::HashSet::new();
    for w in &osm.ways {
        if w.tags.get("natural").map(String::as_str) != Some("cliff") {
            continue;
        }
        for p in pts_of(&w.refs).unwrap_or_default() {
            let (x, y) = ((p[0] / 50.0).floor() as i64, (p[1] / 50.0).floor() as i64);
            at_cliff.extend((-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j))));
        }
    }
    let white_isles = crate::roofland::white_isles(st.centre[0], st.centre[1]);
    let on_grid = |c: &Candidate| -> Result<Option<f64>, ()> {
        let Some(g) = opts.height_grid.as_ref() else {
            return Ok(None);
        };
        let ring: Vec<[f64; 2]> = c.outer.iter().map(|p| proj.latlon(p[0], p[1])).collect();
        let h = g.height_for(&ring);
        if h.is_some_and(|h| h < 5.0) && mesh::signed_area(&c.outer).abs() >= 200.0 {
            return Err(());
        }
        // A hut at the foot of a tower: the cell it lies in has measured the tower (the Eiffel
        // Tower made one 54 m high). Only beside something taller in the map: a slim tower of its own keeps its height.
        let side = mesh::signed_area(&c.outer).abs().sqrt();
        let slender =
            h.is_some_and(|h| h > 2.5 * side && tall_near(&c.bbox).is_some_and(|k| k > h));
        if slender {
            return Err(());
        }
        // at the edge of a cliff the cell has measured the drop (the Acropolis: huts of 30 m)
        let m = roof::centroid(&c.outer);
        if h.is_some_and(|h| h > 10.0)
            && at_cliff.contains(&((m[0] / 50.0).floor() as i64, (m[1] / 50.0).floor() as i64))
        {
            return Err(());
        }
        // (villages on the edge of a volcano: the cells hold the drop as well)
        Ok(if white_isles {
            h.map(|h| h.min(7.5))
        } else {
            h
        })
    };
    // How tall the buildings within 100 m of each one are, measured from above: the median of
    // their storeys on the height grid, the building itself among them. Worked out only where
    // a guess uses it, in Turkey.
    let grid_near: Vec<Option<f64>> = match opts.height_grid.as_ref() {
        Some(_) if turkey && opts.guess_styles => {
            const R: f64 = 100.0;
            let at = |p: P2| ((p[0] / R).floor() as i64, (p[1] / R).floor() as i64);
            let mut cells: BTreeMap<(i64, i64), Vec<(P2, f64)>> = BTreeMap::new();
            for (c, (p, _)) in cands.iter().zip(&cinfo) {
                // the ones that take their own height from the grid too
                let known = parse_num(&c.tags, "height")
                    .or(parse_num(&c.tags, "building:levels"))
                    .is_some()
                    || opts
                        .evidence
                        .as_ref()
                        .is_some_and(|e| e.levels.contains_key(&c.way))
                    || opts
                        .heights
                        .as_ref()
                        .is_some_and(|h| h.by_way.contains_key(&c.way));
                if c.is_part || known {
                    continue;
                }
                if let Ok(Some(h)) = on_grid(c) {
                    cells.entry(at(*p)).or_default().push((*p, h / lh));
                }
            }
            cinfo
                .iter()
                .map(|(p, _)| {
                    let (x, y) = at(*p);
                    let mut v: Vec<f64> = (-1..=1)
                        .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
                        .filter_map(|k| cells.get(&k))
                        .flatten()
                        .filter(|(q, _)| (q[0] - p[0]).hypot(q[1] - p[1]) < R)
                        .map(|q| q.1)
                        .collect();
                    v.sort_by(f64::total_cmp);
                    let n = v.len();
                    (n > 0).then(|| (v[(n - 1) / 2] + v[n / 2]) / 2.0)
                })
                .collect()
        }
        _ => vec![None; cands.len()],
    };
    // the storeys the map gives the ordinary buildings (street.rs)
    let ordinary = |c: &Candidate, area: f64| {
        let is = |k: &str| c.tags.contains_key(k);
        !c.is_part
            && area >= 40.0
            && !is_worship(&c.tags)
            && !is_minaret(&c.tags)
            && !no_kit(&c.tags)
            && !is("man_made")
            && !matches!(
                c.tags.get("building").map(String::as_str),
                Some(
                    "garage"
                        | "garages"
                        | "shed"
                        | "roof"
                        | "carport"
                        | "greenhouse"
                        | "industrial"
                        | "warehouse"
                        | "hangar"
                        | "stadium"
                        | "grandstand"
                        | "sports_hall"
                        | "train_station"
                        | "ruins"
                        | "construction"
                )
            )
    };
    // (a grid height is a mean with the roof in it, some 2 m over the walls)
    let on_grid_storeys = |h: f64| ((h - 2.0) / lh).max(1.0);
    let street = if opts.nearby_storeys {
        let known = cands.iter().zip(&cinfo).filter_map(|(c, (at, area))| {
            let storeys = parse_num(&c.tags, "building:levels")
                .or_else(|| parse_num(&c.tags, "height").map(|h| (h / lh).round()))
                .filter(|l| *l >= 1.0)?;
            ordinary(c, *area).then(|| crate::street::Known {
                at: *at,
                area: *area,
                storeys,
                grid: on_grid(c).ok().flatten().map(on_grid_storeys),
            })
        });
        crate::street::Street::new(known.collect())
    } else {
        Default::default()
    };
    let grey_roof = |t: &Tags| {
        let said = t.get("roof:colour").and_then(|v| parse_colour(v));
        crate::street::grey(said.or_else(|| roof_material_colour(t.get("roof:material")?)))
    };
    let roofs = if opts.nearby_roofs && opts.guess_roofs {
        let known = cands.iter().zip(&cinfo).filter_map(|(c, (at, area))| {
            let shape = RoofShape::from_osm(c.tags.get("roof:shape")?)?.0;
            ordinary(c, *area).then(|| crate::street::Roof {
                at: *at,
                area: *area,
                storeys: parse_num(&c.tags, "building:levels"),
                shape,
                grey: grey_roof(&c.tags),
            })
        });
        crate::street::Roofs::new(known.collect())
    } else {
        Default::default()
    };
    // The slim round parts of a mosque that say nothing of their kind (Ankara's
    // Kocatepe has its four minarets so): taken for minarets. Two or more, as a single one
    // may be a stair or a fountain.
    let mut slim = vec![false; cands.len()];
    if opts.guess_minarets {
        let mut of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, c) in cands.iter().enumerate() {
            let unsaid = ["min_height", "roof:shape", "man_made"]
                .iter()
                .all(|k| !c.tags.contains_key(*k));
            if !c.is_part || c.laid || !unsaid || is_minaret(&c.tags) {
                continue;
            }
            let Some((m, r)) = crate::gaps::circle(&c.outer) else {
                continue;
            };
            // of no height in the map, or far too tall for its width to be anything else
            // (the six of Adana's Sabancı, 99 m)
            let tall = parse_num(&c.tags, "height")
                .map_or(!c.tags.contains_key("building:levels"), |h| h > 16.0 * r);
            if (1.0..4.5).contains(&r) && tall {
                if let Some(k) = mosque_by(m) {
                    of.entry(k).or_default().push(i);
                }
            }
        }
        for v in of.into_values().filter(|v| (2..=6).contains(&v.len())) {
            *st.features
                .entry("minarets, guessed from slim round parts (--no-guessed-minarets)".into())
                .or_default() += v.len();
            for i in v {
                slim[i] = true;
            }
        }
    }
    // Parts in the air over the building below them (gaps.rs): the lower edge of the body put
    // under each and the building it takes after; and how high the half domes beside them rise.
    let lower_edge = |t: &Tags| {
        parse_num(t, "min_height")
            .or_else(|| parse_num(t, "building:min_level").map(|l| l * lh))
            .unwrap_or(0.0)
    };
    let has_lattice = cands
        .iter()
        .any(|c| c.tags.get("tower:construction").map(String::as_str) == Some("lattice"));
    let mut under: Vec<Option<(f64, usize)>> = vec![None; cands.len()];
    let mut in_dome = vec![false; cands.len()];
    let mut half_domes: Vec<Option<(f64, usize)>> = vec![None; cands.len()];
    if opts.close_gaps {
        let pieces: Vec<crate::gaps::Piece> = cands
            .iter()
            .map(|c| crate::gaps::Piece {
                outer: &c.outer,
                holes: &c.holes,
                bbox: c.bbox,
                lo: lower_edge(&c.tags),
                // not from storeys: how tall those are drawn depends on the style
                hi: parse_num(&c.tags, "height"),
                may: c.is_part
                    && !c.tags.contains_key("bridge")
                    && !matches!(
                        c.tags.get("building:part").map(String::as_str),
                        Some(
                            "roof"
                                | "canopy"
                                | "balcony"
                                | "bridge"
                                | "corridor"
                                | "passage"
                                | "skyway"
                                | "no"
                        )
                    ),
            })
            .collect();
        let mut hung: Vec<(usize, Vec<usize>)> = Vec::new();
        for i in 0..cands.len() {
            // most parts start at the ground: no need to look around those
            if !pieces[i].may || pieces[i].lo < 2.0 {
                continue;
            }
            // the arm of a cross or a rod hangs on what is beside it, not on a wall under it
            if roof::short_long(&cands[i].outer).0 < 0.6 {
                continue;
            }
            let b = pieces[i].bbox;
            let (p, q) = (cell(b[0] - 0.5, b[1] - 0.5), cell(b[2] + 0.5, b[3] + 0.5));
            let mut near: Vec<usize> = (p.0..=q.0)
                .flat_map(|x| (p.1..=q.1).map(move |y| (x, y)))
                .filter_map(|k| grid.get(&k))
                .flatten()
                .copied()
                .collect();
            near.sort_unstable();
            near.dedup();
            under[i] = crate::gaps::body_under(&pieces, i, &near);
            if under[i].is_some() {
                hung.push((i, near));
            }
        }
        let roof = |i: usize| cands[i].tags.get("roof:shape").map(String::as_str);
        let mut lids = Vec::new();
        for (i, near) in &hung {
            if roof(*i) == Some("dome") {
                for &j in near {
                    if matches!(roof(j), None | Some("flat")) && cands[j].is_part {
                        if let Some(rise) = crate::gaps::half_dome(&pieces, *i, j) {
                            half_domes[j] = Some((rise, *i));
                        }
                    }
                }
            }
            for &j in near {
                if under[j].is_some() && crate::gaps::lid_on(&pieces, *i, j) {
                    lids.push(*i);
                    in_dome[j] |= roof(*i) == Some("dome");
                }
            }
        }
        for i in lids {
            under[i] = None;
        }
    }
    for (outer, built) in additions {
        let low = outer
            .iter()
            .map(|p| gz(p[0], p[1]))
            .fold(f64::MAX, f64::min);
        for (skin, mut m) in built.0 {
            m.lift(low as f32);
            bins.get(mat(skin.0, skin.1, skin.2)).append(&m);
        }
        *st.features
            .entry(crate::landmarks::COUNT.into())
            .or_default() += 1;
    }
    for i in order {
        if in_famous[i] {
            continue;
        }
        let c = &cands[i];
        if has_parts[i] && famous[i].is_none() {
            st.outlines_hidden_by_parts += 1;
            continue;
        }
        let t = &c.tags;
        let worship = is_worship(t) || in_worship[i].is_some();
        let minaret = is_minaret(t) || slim[i];
        let min_z = lower_edge(t);

        // Roof shape: tag, else guess, else flat.
        let tag_levels = parse_num(t, "building:levels");
        let photo_levels = if tag_levels.is_none() && parse_num(t, "height").is_none() {
            opts.evidence
                .as_ref()
                .and_then(|e| e.levels.get(&c.way).copied())
        } else {
            None
        };
        let levels = tag_levels.or(photo_levels);
        // a height from another dataset, only where the map has neither height nor levels
        let mut ds_height = if levels.is_none() && parse_num(t, "height").is_none() {
            opts.heights
                .as_ref()
                .and_then(|h| h.by_way.get(&c.way).copied())
        } else {
            None
        };
        // then the height grid (GEM-15 and the like)
        let mut grid_height = false;
        // (its cells are far wider than a minaret)
        if !minaret && ds_height.is_none() && levels.is_none() && parse_num(t, "height").is_none() {
            match on_grid(c) {
                Ok(h) => ds_height = h,
                Err(()) => st.grid_heights_doubted += 1,
            }
            grid_height = ds_height.is_some();
        }
        let area = mesh::signed_area(&c.outer).abs();
        // fitted to what the map says of the neighbours
        let unsaid = levels.is_none() && parse_num(t, "height").is_none();
        let fitted = (unsaid
            && (grid_height || ds_height.is_none() && opts.guess_house_storeys)
            && !worship
            && !minaret
            && ordinary(c, area))
        .then(|| street.storeys(cinfo[i].0, area, ds_height.map(on_grid_storeys)))
        .flatten();
        if let Some(n) = fitted.filter(|_| grid_height) {
            ds_height = Some(n * lh + 1.5);
        }

        // Style: decided before the roof and colours, which it may set.
        let ctr = roof::centroid(&c.outer);
        let near = landmarks
            .iter()
            .filter(|p| (p[0] - ctr[0]).powi(2) + (p[1] - ctr[1]).powi(2) < 200.0 * 200.0)
            .count();
        // The style is chosen from the map, plus GEM-15 grid heights for blocks of flats in
        // Turkey (see style.rs). Other satellite height estimates were tested as a
        // style signal (3D-GloBFP, tools/style-eval): in old Istanbul they put 2-3 storey wooden
        // houses at 20-35 m, so they made more wrong choices than they fixed.
        let lv_map = levels
            .or_else(|| parse_num(t, "height").map(|h| storeys_of(h, lh)))
            .unwrap_or(opts.default_levels as f64);
        let known = levels.is_some() || parse_num(t, "height").is_some();
        let (nb_n, nb_a) = neighbours(i);
        let bare = outline_of[i].is_some_and(|k| {
            style::windowless_monument(&cands[k].tags) || style::no_windows(&cands[k].tags)
        });
        // a beam or a rib in the air, too thin for a room: no windows
        let (short, long) = roof::short_long(&c.outer);
        let beam = min_z >= 2.0
            && (c.is_part && short < 3.0
                || !t.contains_key("building:levels") && short < 7.0 && long > 5.0 * short);
        let bare = bare
            || beam
            || !hung.is_empty()
                && parse_num(t, "height")
                    .is_some_and(|h| hung.iter().any(|b| b.is_tower(roof::centroid(&c.outer), h)));
        let choice = (opts.facades && gets_facade(t) && !bare).then(|| {
            let mut ch = style::detect(
                &opts.styles,
                &style::Facts {
                    tags: t,
                    worship,
                    levels: lv_map,
                    levels_known: known,
                    zone: zones
                        .iter()
                        .filter(|(_, r, _)| roof::contains(r, ctr))
                        .min_by(|a, b| a.2.total_cmp(&b.2))
                        .map(|z| z.0),
                    neighbours: nb_n,
                    neighbour_area: nb_a,
                    turkey,
                    country,
                    landmarks: near,
                    area,
                    is_part: c.is_part,
                    outline: in_worship[i].or(outline_of[i]).map(|k| &cands[k].tags),
                    grid_levels: ds_height.filter(|_| grid_height).map(|h| h / lh),
                    grid_levels_near: grid_near[i],
                    guess: opts.guess_styles,
                    shops_in: shops_inside(&shop_points, &c.outer, c.bbox),
                    settled: opts.settled.as_ref().and_then(|g| {
                        let mut pts: Vec<[f64; 2]> =
                            c.outer.iter().map(|p| proj.latlon(p[0], p[1])).collect();
                        pts.push(proj.latlon(ctr[0], ctr[1]));
                        g.year_of(&pts, area >= 250.0)
                    }),
                },
            );
            if ch.confidence < style::MIN_CONFIDENCE && ch.style != "plain" {
                ch.reason = format!(
                    "{} (unsure, drawn plain instead of {})",
                    ch.reason, ch.style
                );
                ch.style = "plain".into();
            }
            // a style set by the caller (an agent or the user) wins
            let set_one = opts.style_for.get(&c.way).filter(|_| c.way != 0);
            let set_all = opts.style_all.as_ref().filter(|_| !worship);
            if let Some(id) = set_one.or(set_all) {
                if opts.styles.styles.contains_key(id) {
                    ch = style::choice(id, 1.0, format!("set by the caller (was: {})", ch.style));
                }
            }
            ch
        });
        // a dataset height that contradicts a low-rise style is dropped (default height instead)
        let max_storeys = choice.as_ref().and_then(|ch| match ch.style.as_str() {
            "ottoman_house" | "house" => Some(3.0),
            _ => None,
        });
        if let (Some(h), Some(m)) = (ds_height, max_storeys) {
            if storeys_of(h, lh) > m {
                ds_height = None;
                st.heights_dataset_rejected += 1;
            }
        }
        // the style, settled for this building (weighted choices, values from its map tags)
        let resolved = choice
            .as_ref()
            .map(|ch| opts.styles.get(&ch.style).resolve(bseed(c, "style"), t));
        let sty = resolved.as_ref();
        // storey height and assumed storeys of the chosen style (a factory floor is ~6 m)
        let lh = sty.and_then(|s| s.storey).unwrap_or(lh);
        // (the fitted storeys stay the same number at this storey height)
        if let (Some(n), Some(_)) = (fitted, ds_height) {
            ds_height = Some(n * lh + 1.5);
        }
        let def_lv = sty
            .and_then(|s| s.default_storeys)
            .unwrap_or(opts.default_levels as f64);
        // A guessed town block with no height from anywhere: its storeys guessed too, from its
        // footprint (see town_storeys), not the one default for the whole town.
        // (only when the guess chose town_block, not when the caller set it)
        let town_guess = choice.as_ref().is_some_and(|ch| {
            ch.style == "town_block" && !ch.reason.starts_with("set by the caller")
        }) && opts.guess_styles
            && fitted.is_none()
            && levels.is_none()
            && parse_num(t, "height").is_none()
            && ds_height.is_none()
            && !c.is_part;
        // a booth or a shed: nothing six metres square stands three storeys high
        let def_lv = if !c.is_part && !minaret && area < 40.0 {
            def_lv.min(1.0)
        } else {
            def_lv
        };
        // a building the map calls a house, or the style guess takes for one: as high as
        // houses are in this country (roofland.rs), not the default for all buildings
        let kind = t.get("building").map_or("", String::as_str);
        // (of no type in the map, but small and loose among small ones, in a land of such suburbs)
        let suburban = kind == "yes"
            && land.garden != crate::roofland::Garden::None
            && area
                < match land.garden {
                    crate::roofland::Garden::Boards => 420.0,
                    _ => 260.0,
                }
            && nb_n > 3
            && nb_a < 260.0
            && nb_n as f64 * nb_a < LOOSE
            // (town houses in rows, but for lands where a row is a house and its annexe)
            && (land.garden == crate::roofland::Garden::Boards || !in_a_row(i))
            || kind == "yes" && land.low && area < 200.0;
        // (a measured height dropped as too tall for the style leaves the fitted storeys, up to
        // the style's most)
        let from_street = fitted
            .filter(|_| ds_height.is_none() && sty.is_none_or(|s| s.default_storeys.is_none()))
            .map(|n| max_storeys.map_or(n, |m: f64| n.min(m)));
        let house_guess = opts.guess_styles
            && from_street.is_none()
            && opts.guess_house_storeys
            && !town_guess
            && !c.is_part
            && !worship
            && area >= 40.0
            && levels.is_none()
            && parse_num(t, "height").is_none()
            && ds_height.is_none()
            && sty.is_none_or(|s| s.default_storeys.is_none())
            && match choice.as_ref().map(|ch| ch.style.as_str()) {
                Some("house" | "plain" | "mediterranean_house") => {
                    crate::roofland::is_house(kind)
                        || suburban
                        || kind == "yes" && choice.as_ref().unwrap().style == "house"
                }
                None => suburban || crate::roofland::is_house(kind),
                _ => false,
            };
        let def_lv = if town_guess {
            town_storeys(area, ctr, bseed(c, "town_storeys"))
        } else if let Some(n) = from_street {
            n
        } else if house_guess {
            let u = crate::seed::unit(bseed(c, "house_storeys"), "storeys");
            crate::roofland::storeys_of_house(&land, kind, area, in_a_row(i), u)
        } else {
            def_lv
        };
        let lv_est = levels
            .or_else(|| {
                parse_num(t, "height")
                    .or(ds_height)
                    .map(|h| storeys_of(h, lh))
            })
            .unwrap_or(def_lv);
        // projecting upper storeys must stay under the roof
        let jetty_d = sty
            .and_then(|s| s.jetty.as_ref())
            .filter(|j| lv_est > j.from_storey as f64 && !c.is_part)
            .map(|j| j.depth)
            .unwrap_or(0.0);
        let (mut shape, mut guessed) = (RoofShape::Flat, false);
        let mut hips_nearby = false;
        if let Some((s, approx)) = t.get("roof:shape").and_then(|v| RoofShape::from_osm(v)) {
            shape = s;
            st.roofs_from_tag += 1;
            if approx {
                st.roofs_simplified += 1;
            }
        } else if opts.guess_roofs {
            let flats = matches!(
                t.get("building").map(String::as_str),
                Some("apartments" | "dormitory" | "hotel" | "school")
            );
            let house_like = matches!(
                t.get("building")
                    .or(t.get("building:part"))
                    .map(|s| s.as_str()),
                Some(
                    "house"
                        | "detached"
                        | "semidetached_house"
                        | "bungalow"
                        | "villa"
                        | "farm"
                        | "cabin"
                        | "hut"
                        | "residential"
                        | "yes"
                        | "terrace"
                        | "farm_auxiliary"
                        | "shed"
                        | "garage"
                )
            );
            let style_roof = sty
                .filter(|_| !c.is_part && !worship)
                .and_then(|s| s.roof.as_deref())
                .and_then(RoofShape::from_osm);
            if minaret {
                shape = RoofShape::Cone;
                guessed = true;
            } else if in_worship[i].is_some_and(|k| {
                cands[k].tags.get("religion").map(String::as_str) == Some("muslim")
            }) && crate::gaps::circle(&c.outer).is_some_and(|(_, r)| r >= 4.5)
            {
                // a round part of a mosque, wider than any minaret, is a dome on its drum
                shape = RoofShape::Dome;
                guessed = true;
            } else if let Some(s) = (ordinary(c, area)
                && area < land.area.max(1200.0)
                // a style with a roof of its own (TOKI blocks, Ottoman houses) or set by the
                // caller keeps it
                && choice.as_ref().is_none_or(|ch| {
                    !ch.reason.starts_with("set by the caller")
                        && matches!(
                            ch.style.as_str(),
                            "apartment"
                                | "shop_apartment"
                                | "town_block"
                                | "plain"
                                | "house"
                                | "public"
                                | "hotel"
                                | "office"
                        )
                }))
            .then(|| roofs.shape(cinfo[i].0, area, lv_est, grey_roof(t)))
            .flatten()
            {
                shape = s;
                guessed = s != RoofShape::Flat;
                hips_nearby = s == RoofShape::Hipped;
                *st.features.entry(crate::street::ROOFS.into()).or_default() += 1;
            } else if let Some((s_, _)) = style_roof.filter(|_| {
                // (where every roof is a terrace, a style guessed for its walls brings no tiles)
                land.storeys > 0.0
                    || choice
                        .as_ref()
                        .is_some_and(|ch| ch.reason.starts_with("set by the caller"))
            }) {
                shape = s_;
                guessed = s_ != RoofShape::Flat;
            } else if !worship
                && (house_like || flats && land.flats)
                && lv_est <= land.storeys + 0.01
                && area < land.area
                && !c.is_part
                // works, stores and offices are flat everywhere
                && choice.as_ref().is_none_or(|ch| {
                    !matches!(ch.style.as_str(), "industrial" | "commercial" | "office")
                })
            {
                shape = RoofShape::Hipped;
                guessed = true;
            }
        }
        // (Naples' central station is a "public" building, but no house to be tiled over)
        if guessed
            && !worship
            && matches!(
                shape,
                RoofShape::Hipped | RoofShape::Gabled | RoofShape::Mansard
            )
            && !(c.holes.is_empty() && roof::is_quad(&c.outer))
            && roof::deepest_point(&c.outer, &c.holes)
                .is_some_and(|d| d.1 > crate::roofland::DEEPEST)
        {
            (shape, guessed) = (RoofShape::Flat, false);
        }
        if guessed {
            st.roofs_guessed += 1;
        }

        // in a row the ridge runs from neighbour to neighbour, unless the map says how
        let pitched =
            shape == RoofShape::Gabled || guessed && !hips_nearby && shape == RoofShape::Hipped;
        let said = ["roof:orientation", "roof:direction", "roof:ridge"]
            .iter()
            .any(|k| t.contains_key(*k));
        let in_row = opts.row_roofs && pitched && !said && !worship && ordinary(c, area);
        let joined = |p: P2| {
            grid.get(&cell(p[0], p[1])).is_some_and(|v| {
                v.iter().any(|&j| {
                    let o = &cands[j];
                    j != i
                        && !o.is_part
                        && (o.bbox[0]..=o.bbox[2]).contains(&p[0])
                        && (o.bbox[1]..=o.bbox[3]).contains(&p[1])
                        && roof::contains(&o.outer, p)
                })
            })
        };
        let ridge = (in_row && crate::row::wells(&c.outer, &c.holes))
            .then(|| crate::row::ridge(&c.outer, &joined))
            .flatten();
        // round a corner or with wings: up to the neighbours at the end of each
        let wings = (in_row && ridge.is_none())
            .then(|| crate::row::ends(&c.outer, &joined))
            .flatten()
            .and_then(|e| crate::row::Wings::new(&c.outer, &c.holes, &e));
        if ridge.is_some() || wings.is_some() {
            shape = if ridge.is_some() {
                RoofShape::Gabled
            } else {
                RoofShape::Hipped
            };
            *st.features.entry(crate::row::COUNT.into()).or_default() += 1;
        }

        let mut roof_h = parse_num(t, "roof:height")
            .or_else(|| parse_num(t, "roof:levels").map(|l| l * lh))
            .unwrap_or_else(|| {
                if let Some(r) = ridge {
                    return crate::row::height(&c.outer, r);
                }
                if let Some(w) = &wings {
                    return w.height();
                }
                let plain = c.holes.is_empty() && roof::is_quad(&c.outer);
                if shape == RoofShape::Hipped && !plain {
                    roof::hip_height(&c.outer, &c.holes)
                } else {
                    roof::default_roof_height(shape, &c.outer)
                }
            });
        if minaret && t.get("roof:height").is_none() {
            roof_h = roof_h.max(4.0);
        }

        // Wall top: `height` includes the roof; `building:levels` does not.
        let tag_h = parse_num(t, "height").filter(|h| *h > 0.0);
        let wall_top = if let Some(h) = tag_h.or(ds_height) {
            if tag_h.is_some() {
                st.heights_from_tag += 1;
            } else if grid_height {
                st.heights_from_grid += 1;
            } else {
                st.heights_from_dataset += 1;
            }
            if tag_h.is_none() && grid_height {
                // A grid height is a mean over the footprint, roof included. Take off the
                // roof's own mean (half the rise of a gable or lean-to, a third of a hip or
                // pyramid, two thirds of a dome), at least 1.5 m (parapets, roof clutter),
                // and round to whole storeys: the walls carry exactly that many floors.
                // (the shape actually built: a sloped roof may fall back on this footprint)
                let built = if ridge.is_some() || wings.is_some() {
                    shape
                } else {
                    roof::shape_on(&c.outer, &c.holes, shape, roof_h)
                };
                let roof_mean = roof_h
                    * match built {
                        RoofShape::Flat => 0.0,
                        RoofShape::Gabled | RoofShape::Skillion => 0.5,
                        RoofShape::Dome | RoofShape::Onion | RoofShape::Mansard => 0.67,
                        _ => 0.34,
                    };
                // The domes on a mosque's flat roof are in the mean as well: the mapped ones,
                // else the one put on it below (a half ball on a low drum).
                let on_top = if built == RoofShape::Flat && worship {
                    let bulk = |r: f64| std::f64::consts::PI * r * r * r * (2.0 / 3.0 + 0.25);
                    let mapped: f64 = cands
                        .iter()
                        .filter(|p| {
                            p.is_part
                                && is_dome(p)
                                && roof::contains(&c.outer, roof::centroid(&p.outer))
                        })
                        .filter_map(|p| crate::gaps::circle(&p.outer))
                        .map(|(_, r)| bulk(r))
                        .sum();
                    let own = !c.is_part
                        && opts.guess_roofs
                        && choice.as_ref().is_none_or(|ch| ch.style == "mosque");
                    if mapped == 0.0 && own {
                        bulk(dome_seat(c).1) / area
                    } else {
                        mapped / area
                    }
                } else {
                    0.0
                };
                let measured = ((h - roof_mean.max(1.5) - on_top).max(lh) / lh)
                    .round()
                    .max(1.0);
                if fitted.is_some() {
                    *st.features.entry(crate::street::COUNT.into()).or_default() += 1;
                }
                let storeys = fitted.unwrap_or(measured);
                (storeys * lh).max(min_z + 0.5)
            } else {
                if h - roof_h < min_z + 0.5 {
                    // a dome part up on a building is all dome, down to its edge; its walls
                    // are the drum, a part of its own
                    let all_dome = c.is_part
                        && min_z > 0.0
                        && shape == RoofShape::Dome
                        && !t.contains_key("roof:height");
                    let room = h - min_z;
                    // The map says how high the roof is, and it is all there is: a pyramid
                    // (the Louvre), a spire, a leg of the Eiffel Tower. No walls under it.
                    let all_roof = tag_h.is_some()
                        && parse_num(t, "roof:height").is_some_and(|r| r <= room + 0.5);
                    roof_h = if all_roof {
                        (room - NO_WALL).max(0.0)
                    } else if all_dome {
                        (room - 0.3).max(room * 0.5)
                    } else {
                        (room * 0.5).max(0.0)
                    };
                }
                h - roof_h
            }
        } else if let Some(l) = levels {
            if photo_levels.is_some() {
                st.heights_from_photo += 1
            } else {
                st.heights_from_levels += 1
            }
            (l.max(0.0) * lh).max(min_z + 0.5)
        } else {
            if from_street.is_some() {
                *st.features.entry(crate::street::COUNT.into()).or_default() += 1;
            } else if town_guess {
                st.heights_town_guessed += 1;
            } else if house_guess {
                *st.features
                    .entry(crate::roofland::STOREYS.into())
                    .or_default() += 1;
            } else {
                st.heights_default += 1;
            }
            if c.is_part && min_z > 0.0 {
                min_z + 0.5
            } else if minaret {
                // by the size of its mosque
                let host = mosque_by(ctr).map(|k| mesh::signed_area(&cands[k].outer).abs());
                towers::minaret_height(host) - roof_h
            } else {
                (def_lv * lh).max(min_z + 0.5)
            }
        };
        // A dome with no height of its own stands on the roof of the body round it, not in it.
        let mut wall_top = wall_top;
        if c.is_part
            && min_z < 0.5
            && shape == RoofShape::Dome
            && tag_h.is_none()
            && levels.is_none()
        {
            let ground = gz(ctr[0], ctr[1]);
            let roof_under = (0..cands.len())
                .filter(|&k| k != i && !is_minaret(&cands[k].tags))
                .filter(|&k| {
                    let b = cands[k].bbox;
                    b[0] < ctr[0] && b[2] > ctr[0] && b[1] < ctr[1] && b[3] > ctr[1]
                })
                .filter_map(|k| Some((k, drawn_tops[k]?)))
                .filter(|&(k, _)| {
                    mesh::signed_area(&cands[k].outer).abs() > 1.3 * area
                        && roof::contains(&cands[k].outer, ctr)
                        && !cands[k].holes.iter().any(|h| roof::contains(h, ctr))
                })
                .map(|(_, top)| top - ground)
                .fold(0.0, f64::max);
            if roof_under > 0.0 {
                wall_top = wall_top.max(roof_under + 0.1 * (area / std::f64::consts::PI).sqrt());
            }
        }
        // a drum inside a dome: its rim would come through the dome's sides
        let wall_top = if in_dome[i] {
            wall_top.min(min_z + 0.2)
        } else {
            wall_top
        };
        if wall_top <= min_z {
            st.skipped_buildings += 1;
            continue;
        }
        if let Some((rise, _)) = half_domes[i] {
            (shape, roof_h) = (RoofShape::Dome, rise);
            *st.features
                .entry(crate::gaps::HALF_DOMES.into())
                .or_default() += 1;
        }

        // a part that says nothing of its own colour has that of the whole building
        let whole = |key: &str, own: &[&str]| {
            let silent = c.is_part && own.iter().all(|k| !t.contains_key(*k));
            in_worship[i]
                .or(outline_of[i])
                .filter(|_| silent)
                .and_then(|k| cands[k].tags.get(key))
        };
        // Colours. (`colour` alone is said of the whole: the white shells of Sydney's opera)
        let wall_c = t
            .get("building:colour")
            .or_else(|| t.get("colour"))
            .or_else(|| whole("building:colour", &["building:material"]))
            .and_then(|v| parse_colour(v))
            .or_else(|| {
                t.get("building:material")
                    .and_then(|m| wall_material_colour(m))
            })
            .or_else(|| {
                sty.filter(|s| !s.palette.is_empty() && !white_isles)
                    .map(|s| s.palette[(bseed(c, "palette") % s.palette.len() as u64) as usize])
            })
            .unwrap_or(if white_isles {
                C_WHITEWASH
            } else if worship {
                C_STONE
            } else {
                C_PLASTER
            });
        let wall_m = mat(&format!("walls_{}", colour_key(wall_c)), wall_c, 0.9);

        let across = t
            .get("roof:orientation")
            .map(|v| v == "across")
            .unwrap_or(false);
        let direction = t.get("roof:direction").and_then(|v| {
            v.trim()
                .parse::<f64>()
                .ok()
                .or(match v.trim().to_ascii_uppercase().as_str() {
                    "N" => Some(0.0),
                    "NE" => Some(45.0),
                    "E" => Some(90.0),
                    "SE" => Some(135.0),
                    "S" => Some(180.0),
                    "SW" => Some(225.0),
                    "W" => Some(270.0),
                    "NW" => Some(315.0),
                    _ => None,
                })
        });

        // Stand the building on its lowest footprint point; uphill walls run into the ground.
        let (z_lo, z_hi) = c
            .outer
            .iter()
            .map(|p| gz(p[0], p[1]))
            .fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
        let mut lift = if z_lo.is_finite() { z_lo as f32 } else { 0.0 };
        // Standing on a bridge (a metrobus station on a viaduct): most corners over a deck.
        if !feats.decks.is_empty() && min_z < 0.5 {
            let tops: Vec<f64> = c.outer.iter().filter_map(|p| feats.deck_top(*p)).collect();
            if tops.len() * 10 >= c.outer.len() * 7 {
                let top = tops.iter().cloned().fold(f64::MIN, f64::max) as f32;
                if top > lift + 2.0 {
                    lift = top;
                    st.on_bridges += 1;
                }
            }
        }
        drawn_tops[i] = Some(wall_top + lift as f64);
        if opts.ruin.is_some() && !c.is_part && min_z < 0.5 && !c.outer.is_empty() {
            r_buildings.push((c.way, c.outer.clone(), lift as f64, wall_top + lift as f64));
        }
        let mut pcg_i = None;
        if opts.pcg && !c.outer.is_empty() {
            pcg_i = Some(p_buildings.len());
            p_buildings.push(serde_json::json!({
                "way": c.way,
                "part": c.is_part,
                "footprint": c.outer.iter().map(|p| [r2(p[0]), r2(p[1])]).collect::<Vec<_>>(),
                "holes": c.holes.iter().map(|h| h.iter().map(|p| [r2(p[0]), r2(p[1])]).collect::<Vec<_>>()).collect::<Vec<_>>(),
                "ground_z": r2(lift as f64),
                "min_z": r2(under[i].map_or(min_z, |u| u.0) + lift as f64),
                "top_z": r2(wall_top + lift as f64),
                "levels": levels,
                "style": choice.as_ref().map(|ch| ch.style.clone()),
                "style_reason": choice.as_ref().map(|ch| ch.reason.clone()),
                "settled_year": opts.settled.as_ref().and_then(|g| {
                    let pts: Vec<[f64; 2]> = c.outer.iter().map(|p| proj.latlon(p[0], p[1])).collect();
                    g.year_of(&pts, false)
                }),
                "seed": bseed(c, "pcg"),
                "roof": format!("{shape:?}").to_ascii_lowercase(),
                "wall_colour": [wall_c[0], wall_c[1], wall_c[2]],
                "worship": worship,
                "minaret": minaret,
                "no_kit": famous[i].is_some() || no_kit(t) || forts.iter().any(|r| {
                    c.is_part && point_in_ring(r, roof::centroid(&c.outer))
                }),
                "historic": t.contains_key("historic") || t.contains_key("heritage"),
                "name": t.get("name").cloned(),
                "footprint_source": t.get(crate::footprints::SOURCE_TAG).cloned(),
            }));
        }
        if opts.gameplay && min_z < 0.5 {
            g_buildings.push(crate::gameplay::GBuilding {
                way: c.way,
                ring: c.outer.clone(),
                ground_z: lift as f64,
                style: choice
                    .as_ref()
                    .map(|ch| ch.style.clone())
                    .unwrap_or_default(),
            });
        }
        if !c.is_part && z_hi - z_lo > 0.5 {
            st.buildings_on_slope += 1;
        }
        // A grandstand facing a pitch: stepped seating rows instead of a box with windows.
        // Only where the map shows the pitch it faces (within 40 m of a wall); else the box.
        // A stand is often mapped `building=stadium` too (İTÜ's east and west stands): the
        // same, when it stands beside the pitch rather than round it (no pitch's middle inside).
        let stand_tag = match t.get("building").map(String::as_str) {
            Some("grandstand") => true,
            Some("stadium") => !feats
                .pitches
                .iter()
                .any(|r| roof::contains(&c.outer, roof::centroid(r))),
            _ => false,
        };
        if stand_tag
            && !c.is_part
            && c.arena.is_none()
            && c.holes.is_empty()
            && c.outer.len() <= 24
            // the rows are strips cut from the outline: only a convex one cuts cleanly
            && roof::is_convex(&c.outer)
        {
            let n = c.outer.len();
            let facing = (0..n)
                .filter_map(|e| {
                    let (a, b) = (c.outer[e], c.outer[(e + 1) % n]);
                    let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                    if l < 4.0 {
                        return None;
                    }
                    let out = [(b[1] - a[1]) / l, -(b[0] - a[0]) / l];
                    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                    // the nearest pitch that lies ahead of the wall (its middle in front),
                    // with a point 3 m out from the wall on it or within 40 m of it
                    let p = [mid[0] + out[0] * 3.0, mid[1] + out[1] * 3.0];
                    let near = feats
                        .pitches
                        .iter()
                        .filter(|r| {
                            let q = roof::centroid(r);
                            (q[0] - mid[0]) * out[0] + (q[1] - mid[1]) * out[1] > 0.0
                        })
                        .map(|r| {
                            if roof::contains(r, p) {
                                0.0
                            } else {
                                roof::dist_to_ring(r, p)
                            }
                        })
                        .fold(f64::MAX, f64::min);
                    (near <= 40.0).then_some((e, near, l))
                })
                // the nearest; between equals, the longest wall
                .min_by(|x, y| x.1.total_cmp(&y.1).then(y.2.total_cmp(&x.2)));
            if let Some((e, _, _)) = facing {
                let mut seats = Mesh::default();
                // a roofed stand (covered=yes, or a roof shape in the map) keeps the seating
                // under a canopy: the rows stop 3 m lower, a back wall rises to the canopy
                // and a thin roof slab covers the whole stand
                let top = wall_top - min_z;
                // (a canopy needs room: at least 4.5 m, so seats of 1.5 m fit 3 m under it)
                let roofed = (t.get("covered").map(String::as_str) == Some("yes")
                    || t.contains_key("roof:shape"))
                    && top >= 4.5;
                let seat_top = if roofed { top - 3.0 } else { top };
                let rows = roof::grandstand(&c.outer, e, min_z, 0.8, seat_top, &mut seats);
                if rows > 0 && roofed {
                    roof::grandstand_canopy(&c.outer, e, min_z, min_z + top, &mut seats);
                    st.grandstands_roofed += 1;
                }
                if rows > 0 {
                    // the decision goes into the style counts and --styles-report too
                    *st.styles.entry("grandstand".into()).or_default() += 1;
                    if c.way != 0 {
                        st.style_choices.push((
                            c.way,
                            style::choice(
                                "grandstand",
                                0.9,
                                "building=grandstand facing a mapped pitch: stepped seating, \
                                 no facade or interior",
                            ),
                        ));
                    }
                    seats.lift(lift);
                    bins.get(mat("grandstand_concrete", C_SLAB, 0.9))
                        .append(&seats);
                    st.grandstands += 1;
                    st.buildings += 1; // the end of the loop is skipped below
                    if let Some(k) = pcg_i {
                        p_buildings[k]["style"] = serde_json::json!("grandstand");
                        p_buildings[k]["style_reason"] =
                            serde_json::json!("stepped seating facing a mapped pitch");
                        p_buildings[k]["roof"] = serde_json::json!("grandstand");
                    }
                    *st.roofs.entry("grandstand".into()).or_default() += 1;
                    continue;
                }
            }
        }
        // A minaret drawn by its outline alone gets the foot, balconies and cone of one, in the
        // height the map gives. Not where those are parts of their own, or it has a colour.
        let plain_minaret = minaret
            && min_z < 0.5
            && !t.contains_key("building:colour")
            && matches!(shape, RoofShape::Cone | RoofShape::Pyramidal)
            && !cands.iter().any(|p| {
                p.is_part
                    && !p.laid
                    && lower_edge(&p.tags) > 0.5
                    && p.bbox[0] < c.bbox[2]
                    && p.bbox[2] > c.bbox[0]
                    && p.bbox[1] < c.bbox[3]
                    && p.bbox[3] > c.bbox[1]
            });
        if let Some(built) = &famous[i] {
            for (skin, m) in &built.0 {
                let mut m = m.clone();
                // (one that goes with the ground has it in its heights)
                if crate::landmarks::of(t) != Some(crate::landmarks::Landmark::RumeliHisari) {
                    m.lift(lift);
                }
                bins.get(mat(skin.0, skin.1, skin.2)).append(&m);
            }
            let kind = if arches[i] {
                "arches of triumph and town gates with their ways through"
            } else {
                crate::landmarks::COUNT
            };
            *st.features.entry(kind.into()).or_default() += 1;
            st.buildings += 1;
            continue;
        }
        if plain_minaret {
            let r = (area / std::f64::consts::PI).sqrt();
            let h = wall_top + roof_h;
            for (name, colour, m) in
                towers::build(towers::Kind::Minaret, ctr, lift as f64, h, Some(r))
            {
                bins.get(mat(name, colour, 0.85)).append(&m);
            }
            *st.roofs.entry("cone".into()).or_default() += 1;
            if c.is_part {
                st.building_parts += 1
            } else {
                st.buildings += 1
            }
            continue;
        }
        let (mut wall_mesh, mut roof_mesh) = (Mesh::default(), Mesh::default());
        let shp = roof::BuildingShape {
            outer: &c.outer,
            holes: &c.holes,
            min_z,
            wall_top,
            roof: shape,
            roof_h,
            across,
            direction,
            eaves: if c.is_part || t.contains_key("roof:shape") {
                0.0
            } else {
                sty.map(|s| s.eaves + jetty_d).unwrap_or(0.0)
            },
            eaves_from: jetty_d,
            // a roof part with nothing under it: the legs of the Eiffel Tower are four of them
            sheet: if c.is_part
                && t.get("building:part").map(String::as_str) == Some("roof")
                && wall_top - min_z <= NO_WALL + 1e-6
            {
                (roof_h * 0.03).clamp(0.25, 1.5)
            } else {
                0.0
            },
        };
        let sphere = t.get("building:shape").is_some_and(|v| v == "sphere") && wall_top > min_z;
        let used = if sphere {
            let m = crate::wonders::ball(ctr, min_z, wall_top + roof_h);
            wall_mesh.append(&m);
            *st.features
                .entry("balls (building:shape=sphere)".into())
                .or_default() += 1;
            RoofShape::Dome
        } else if let Some(r) = ridge.filter(|_| roof_h > 0.01) {
            let (w, m) = (&mut wall_mesh, &mut roof_mesh);
            crate::row::saddle(&c.outer, &c.holes, r, min_z, wall_top, roof_h, w, m);
            shape
        } else if let Some(g) = wings.as_ref().filter(|_| roof_h > 0.01) {
            let (w, m) = (&mut wall_mesh, &mut roof_mesh);
            g.build(&c.outer, &c.holes, min_z, wall_top, roof_h, w, m);
            shape
        } else {
            roof::build_shape(&shp, &mut wall_mesh, &mut roof_mesh)
        };
        if fort[i] && used == RoofShape::Flat {
            for ring in std::iter::once(&c.outer).chain(&c.holes) {
                crate::forts::merlons(&mut wall_mesh, ring, &|_| wall_top);
            }
            *st.features
                .entry("fortress walls and towers with battlements".into())
                .or_default() += 1;
        }
        // seen from below, a part in the air has an underside (engines draw one side of a face)
        if min_z >= 2.0
            && !sphere
            && under[i].is_none()
            && !(shp.sheet > 0.0 && used == RoofShape::Skillion)
        {
            roof::flat_under(&c.outer, &c.holes, min_z, &mut wall_mesh);
        }
        // the faces of a steel lattice tower: bars, not plates
        let lattice = |t: &Tags| t.get("tower:construction").map(String::as_str) == Some("lattice");
        // (its splayed feet may reach a little out of the outline: by the boxes)
        let of_one = || {
            cands.iter().any(|o| {
                !o.is_part
                    && lattice(&o.tags)
                    && c.bbox[0] > o.bbox[0] - 3.0
                    && c.bbox[1] > o.bbox[1] - 3.0
                    && c.bbox[2] < o.bbox[2] + 3.0
                    && c.bbox[3] < o.bbox[3] + 3.0
            })
        };
        if lattice(t) || c.is_part && has_lattice && of_one() {
            let bars = lattice_faces(&shp, used, &mut wall_mesh, &mut roof_mesh);
            if bars {
                *st.features.entry("lattice tower parts".into()).or_default() += 1;
            }
        }
        if let Some(depth) = c.arena {
            roof_mesh = Mesh::default();
            roof::arena_seats(&c.outer, depth, min_z, wall_top - min_z, &mut wall_mesh);
        }
        // the body under a part in the air, in the colour of the building it stands on
        if let Some((z, host)) = under[i] {
            let h = &cands[host].tags;
            let colour = h
                .get("building:colour")
                .and_then(|v| parse_colour(v))
                .or_else(|| {
                    h.get("building:material")
                        .and_then(|m| wall_material_colour(m))
                })
                .unwrap_or(if worship { C_STONE } else { wall_c });
            let (mut body, mut top) = (Mesh::default(), Mesh::default());
            let shape = roof::BuildingShape {
                outer: &c.outer,
                holes: &c.holes,
                min_z: z,
                wall_top: min_z,
                roof: RoofShape::Flat,
                roof_h: 0.0,
                across: false,
                direction: None,
                eaves: 0.0,
                eaves_from: 0.0,
                sheet: 0.0,
            };
            roof::build_shape(&shape, &mut body, &mut top);
            body.append(&top);
            body.lift(lift);
            bins.get(mat(&format!("walls_{}", colour_key(colour)), colour, 0.9))
                .append(&body);
            *st.features.entry(crate::gaps::COUNT.into()).or_default() += 1;
        }
        if used != shape {
            st.roofs_simplified += 1;
        }
        // Roof colour follows the shape actually built (a flat fallback is not tiled).
        // flat roofs differ a little building to building (screed, tar, gravel)
        const FLAT_TONES: [[f32; 3]; 4] = [
            C_FLAT_ROOF,
            [0.52, 0.51, 0.50],
            [0.63, 0.61, 0.58],
            [0.47, 0.47, 0.48],
        ];
        let roof_default = match used {
            RoofShape::Flat if white_isles => C_WHITEWASH,
            RoofShape::Flat => FLAT_TONES[(bseed(c, "flat-roof") % 4) as usize],
            RoofShape::Dome | RoofShape::Onion | RoofShape::Cone => C_LEAD,
            _ if minaret => C_LEAD,
            // a great mosque's lead runs from its domes over the slopes beside them
            _ if c.is_part && in_worship[i].is_some_and(|k| leaded[k]) => C_LEAD,
            _ => land.covers[(bseed(c, "roof-cover") % land.covers.len() as u64) as usize],
        };
        // a half dome is clad like the great dome it leans on
        let clad = half_domes[i].map_or(t, |(_, great)| &cands[great].tags);
        let roof_c = clad
            .get("roof:colour")
            .or_else(|| clad.get("colour"))
            .or_else(|| {
                // (domes are lead whatever the roofs round them are)
                whole("roof:colour", &["roof:material"])
                    .filter(|_| !matches!(used, RoofShape::Dome | RoofShape::Onion))
            })
            .and_then(|v| parse_colour(v))
            .or_else(|| {
                clad.get("roof:material")
                    .and_then(|m| roof_material_colour(m))
            })
            .unwrap_or(roof_default);
        let roof_m = mat(&format!("roofs_{}", colour_key(roof_c)), roof_c, 0.85);
        // Mosques mapped as a single outline: put a lead dome on the flat roof.
        if worship
            && choice.as_ref().is_none_or(|ch| ch.style == "mosque")
            && !c.is_part
            // (a temple in Java or a church is no mosque)
            && t.get("religion").is_none_or(|r| r == "muslim")
            && !matches!(
                t.get("building").map(String::as_str),
                Some("temple" | "church" | "chapel" | "cathedral" | "synagogue" | "shrine")
            )
            // (unless its dome is mapped, as a part on it; a minaret is not one)
            && !parts_in[i].iter().any(|&p| {
                let p = &cands[p];
                p.tags.get("roof:shape").map(String::as_str) == Some("dome")
                    || crate::gaps::circle(&p.outer).is_some_and(|(_, r)| r >= 3.0)
            })
            && used == RoofShape::Flat
            && opts.guess_roofs
            && t.get("roof:shape").is_none()
        {
            let (ctr, r) = dome_seat(c);
            let r = if turkey {
                r.min(crate::ottoman::WIDEST)
            } else {
                r
            };
            // the first great mosques: many domes in rows, not one over all (ottoman.rs)
            let many = if opts.guess_mosques
                && turkey
                && c.holes.is_empty()
                && parts_in[i].is_empty()
                && crate::ottoman::early(t, st.centre[1])
            {
                crate::ottoman::many(&c.outer)
            } else {
                Vec::new()
            };
            if !many.is_empty() {
                let lead = mat(&format!("roofs_{}", colour_key(C_LEAD)), C_LEAD, 0.6);
                let mut domes = Mesh::default();
                for (p, r) in &many {
                    roof::dome_on_top(*p, *r, wall_top, &mut domes);
                }
                domes.lift(lift);
                bins.get(lead).append(&domes);
                st.roofs_guessed += 1;
                *st.roofs.entry("dome".into()).or_default() += many.len();
                *st.features.entry(crate::ottoman::MANY.into()).or_default() += many.len();
                // and a pair of minarets, where the map shows none
                let near =
                    |p: P2| roof::contains(&c.outer, p) || roof::dist_to_ring(&c.outer, p) < 15.0;
                let bare = !osm
                    .nodes
                    .values()
                    .filter(|n| is_minaret(&n.tags))
                    .map(|n| proj.xy(n.lat, n.lon))
                    .chain(
                        osm.ways
                            .iter()
                            .filter(|w| is_minaret(&w.tags))
                            .filter_map(|w| Some(roof::centroid(&pts_of(&w.refs)?))),
                    )
                    .any(near);
                let front = crate::ottoman::front(&c.outer, st.centre[0], st.centre[1]);
                if let Some(pair) = front.filter(|_| opts.guess_minarets && bare) {
                    let h = towers::minaret_height(Some(area));
                    for p in pair {
                        let r = Some(crate::ottoman::SHAFT);
                        for (name, colour, m) in
                            towers::build(towers::Kind::Minaret, p, lift as f64, h, r)
                        {
                            bins.get(mat(name, colour, 0.85)).append(&m);
                        }
                    }
                    *st.features
                        .entry(crate::ottoman::MINARETS.into())
                        .or_default() += 2;
                }
            } else if roof::contains(&c.outer, ctr) && r >= 1.0 {
                let lead = mat(&format!("roofs_{}", colour_key(C_LEAD)), C_LEAD, 0.6);
                let mut dome = Mesh::default();
                roof::dome_on_top(ctr, r, wall_top, &mut dome);
                dome.lift(lift);
                bins.get(lead).append(&dome);
                st.roofs_guessed += 1;
                *st.roofs.entry("dome".into()).or_default() += 1;
            }
        }
        // rows of small domes on the flat roof (medreses, hans)
        // (not round the parts that stand on it: a tomb's great dome)
        let plain_top = !c.is_part && parts_in[i].is_empty();
        if let (Some((sp, r)), RoofShape::Flat, true) =
            (sty.and_then(|s| s.roof_domes), used, plain_top)
        {
            let lead = mat(&format!("roofs_{}", colour_key(C_LEAD)), C_LEAD, 0.6);
            let b = c.bbox;
            let mut domes = Mesh::default();
            let mut y = b[1] + sp / 2.0;
            while y < b[3] {
                let mut x = b[0] + sp / 2.0;
                while x < b[2] {
                    let p = [x, y];
                    let fits = roof::contains(&c.outer, p)
                        && !c.holes.iter().any(|h| roof::contains(h, p))
                        && roof::dist_to_ring(&c.outer, p) > r * 1.05
                        && c.holes.iter().all(|h| roof::dist_to_ring(h, p) > r * 1.05);
                    if fits {
                        roof::dome_on_top(p, r, wall_top, &mut domes);
                        st.roof_domes += 1;
                    }
                    x += sp;
                }
                y += sp;
            }
            domes.lift(lift);
            bins.get(lead).append(&domes);
        }
        // sawtooth roofs on large workshop halls
        if let (Some((sp, h, min_a)), RoofShape::Flat, false) =
            (sty.and_then(|s| s.sawtooth), used, c.is_part)
        {
            if area >= min_a && !t.contains_key("roof:shape") {
                let (mut r, mut g) = (Mesh::default(), Mesh::default());
                let teeth =
                    roof::sawtooth_on_top(&c.outer, &c.holes, wall_top, sp, h, &mut r, &mut g);
                if teeth > 0 {
                    r.lift(lift);
                    g.lift(lift);
                    bins.get(roof_m.clone()).append(&r);
                    facades.glass.append(&g);
                    st.sawtooth_roofs += 1;
                }
            }
        }
        // A flat roof is edged by a parapet, and a block of four storeys or more has a
        // stairwell head on top (the stairs and lift must reach the roof). Only on
        // ordinary buildings: places of worship and styles with their own roof dress
        // keep theirs.
        if used == RoofShape::Flat
            && !worship
            && !c.is_part
            && c.arena.is_none()
            && area >= 20.0
            && c.outer.len() <= 64
            && sty.is_none_or(|s| s.roof_domes.is_none() && s.sawtooth.is_none())
            && !t.contains_key("roof:shape")
        {
            let mut extra = Mesh::default();
            let ph = if area > 2000.0 { 1.0 } else { 0.8 };
            let mut edge = Mesh::default();
            roof::parapet(&c.outer, wall_top, ph, 0.22, &mut edge);
            edge.lift(lift);
            // own part (same colour as the walls) so exporters can leave it out; the
            // stairwell head below stays in the walls: one box, seen from far off
            bins.get(mat(
                &format!("parapets_{}", colour_key(wall_c)),
                wall_c,
                0.9,
            ))
            .append(&edge);
            st.parapets += 1;
            let storeys = (wall_top - min_z) / lh;
            let mut head: Option<P2> = None;
            if storeys >= 3.5 && (60.0..5000.0).contains(&area) {
                if let Some((p, d)) = roof::deepest_point(&c.outer, &c.holes) {
                    if d >= 2.4 {
                        // turned with the longest wall
                        let n = c.outer.len();
                        let a = (0..n)
                            .map(|k| {
                                let (u, v) = (c.outer[k], c.outer[(k + 1) % n]);
                                (v[0] - u[0], v[1] - u[1])
                            })
                            .max_by(|x, y| x.0.hypot(x.1).total_cmp(&y.0.hypot(y.1)))
                            .map(|e| e.1.atan2(e.0))
                            .unwrap_or(0.0);
                        roof::block(p, wall_top, 3.8, 2.8, 2.7, a, &mut extra);
                        st.roof_heads += 1;
                        head = Some(p);
                    }
                }
            }
            wall_mesh.append(&extra);
            // a Turkish block of flats' roof: solar water heaters, water tanks, an antenna
            // (guessed, see rooftop.rs)
            let flats = choice.as_ref().is_some_and(|ch| {
                matches!(
                    ch.style.as_str(),
                    "apartment" | "town_block" | "toki_block" | "shop_apartment"
                )
            });
            if opts.guess_styles
                && turkey
                && flats
                && storeys >= 2.5
                && (60.0..3000.0).contains(&area)
            {
                let mut top = crate::rooftop::Rooftop::default();
                let n = crate::rooftop::dress(
                    &c.outer,
                    &c.holes,
                    wall_top,
                    head.map(|p| (p, 2.4)),
                    bseed(c, "rooftop"),
                    &mut top,
                );
                for m in [&mut top.glass, &mut top.metal, &mut top.tanks] {
                    m.lift(lift);
                }
                rooftop_glass.append(&top.glass);
                rooftop_metal.append(&top.metal);
                rooftop_tanks.append(&top.tanks);
                st.rooftop[0] += n.heaters;
                st.rooftop[1] += n.tanks;
                st.rooftop[2] += n.antennas;
            }
        }
        // a house's chimney (guessed, house.rs)
        let homely = match choice.as_ref().map(|ch| ch.style.as_str()) {
            Some("house" | "mediterranean_house") => true,
            None => crate::roofland::is_house(kind) || suburban,
            _ => suburban,
        };
        if opts.guess_house_details
            && homely
            && used.is_sloped()
            && !c.is_part
            && parts_in[i].is_empty()
            && !worship
            && (45.0..500.0).contains(&area)
            && lv_est <= 4.01
            && crate::seed::unit(bseed(c, "chimney"), "chimney") * 10.0 < land.chimneys
        {
            use crate::roofland::Stack;
            let pots = land.stack == Stack::Pots;
            let stack =
                crate::house::chimney(&c.outer, &roof_mesh, wall_top, pots, bseed(c, "chimney.at"));
            if let Some(mut m) = stack {
                m.lift(lift);
                let colour = match land.stack {
                    Stack::Plaster => [0.80, 0.77, 0.71],
                    _ => [0.52, 0.31, 0.24],
                };
                bins.get(mat("house_chimneys", colour, 0.9)).append(&m);
                chimneys += 1;
            }
        }
        // windows of the rooms under the roof (guessed, dormer.rs)
        let attic = parse_num(t, "roof:levels");
        if opts.guess_dormers
            && opts.facades
            && matches!(
                used,
                RoofShape::Gabled | RoofShape::Hipped | RoofShape::Mansard
            )
            && !homely
            && ordinary(c, area)
            && parts_in[i].is_empty()
            && lv_est >= 2.99
            && area < 1500.0
            && attic.is_none_or(|l| l > 0.0)
            && choice.as_ref().is_none_or(|ch| {
                matches!(
                    ch.style.as_str(),
                    "apartment"
                        | "shop_apartment"
                        | "town_block"
                        | "european_block"
                        | "plain"
                        | "public"
                        | "hotel"
                        | "office"
                )
            })
            && crate::seed::unit(bseed(c, "dormers"), "dormers") * 10.0 < land.dormers
        {
            let free = |m: P2, out: P2| {
                let p = [m[0] + out[0] * 1.5, m[1] + out[1] * 1.5];
                !grid.get(&cell(p[0], p[1])).is_some_and(|v| {
                    v.iter()
                        .any(|&j| j != i && roof::contains(&cands[j].outer, p))
                })
            };
            // over every window, or every other
            let apart = [3.0, 3.4, 5.2][(bseed(c, "dormers.apart") % 3) as usize];
            let mut d = crate::dormer::along(&c.outer, &roof_mesh, wall_top, apart, &free);
            if d.count > 0 {
                for m in [&mut d.walls, &mut d.roofs, &mut d.glass] {
                    m.lift(lift);
                }
                bins.get(mat(&format!("walls_{}", colour_key(wall_c)), wall_c, 0.9))
                    .append(&d.walls);
                bins.get(mat(&format!("roofs_{}", colour_key(roof_c)), roof_c, 0.85))
                    .append(&d.roofs);
                bins.get(mat("glass", C_GLASS, 0.15)).append(&d.glass);
                *st.features.entry(crate::dormer::COUNT.into()).or_default() += d.count;
            }
        }
        // a building the map calls a garage: its doors, towards the road
        if opts.guess_house_details
            && opts.facades
            && matches!(kind, "garage" | "garages")
            && !c.is_part
            && min_z < 0.5
            && area < 1500.0
        {
            let taken = |p: P2| {
                grid.get(&cell(p[0], p[1])).is_some_and(|v| {
                    v.iter()
                        .any(|&j| j != i && roof::contains(&cands[j].outer, p))
                })
            };
            if let Some((k, n)) = crate::house::doors_of_garage(&c.outer, &road_before, &taken) {
                let (a, b) = (c.outer[k], c.outer[(k + 1) % c.outer.len()]);
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                let mut m = Mesh::default();
                let bay = l / n as f64;
                for d in 0..n {
                    let s = (d as f64 + 0.5) * bay;
                    let hw = (bay / 2.0 - 0.2).min(1.25);
                    facade::garage_door(&mut m, (a, u, [u[1], -u[0]]), s, hw, min_z, wall_top);
                }
                m.lift(lift);
                facades.garage.append(&m);
                garage_doors += n;
            }
        }
        // the great flat roof of a mall or a hall: machines and skylights (guessed, bigroof.rs)
        let style_name = choice.as_ref().map(|ch| ch.style.as_str());
        if opts.guess_big_roofs
            && used == RoofShape::Flat
            && area >= crate::bigroof::LARGE
            && wall_top - min_z <= 40.0
            && !worship
            && c.arena.is_none()
            && sty.is_none_or(|s| s.roof_domes.is_none() && s.sawtooth.is_none())
            && crate::bigroof::suits(style_name, t)
        {
            // smaller buildings and parts on this one, whatever their height
            let on_it: Vec<&[P2]> = cands
                .iter()
                .enumerate()
                .filter(|(j, o)| {
                    *j != i
                        && o.bbox[0] < c.bbox[2]
                        && o.bbox[2] > c.bbox[0]
                        && o.bbox[1] < c.bbox[3]
                        && o.bbox[3] > c.bbox[1]
                        && mesh::signed_area(&o.outer).abs() < 0.95 * area
                })
                .map(|(_, o)| &o.outer[..])
                .collect();
            let mut avoid = helipads.clone();
            if let Some((p, _)) = roof::deepest_point(&c.outer, &c.holes) {
                avoid.push((p, 2.4)); // the stairwell head
            }
            let mut d = crate::bigroof::Dress::default();
            let (units, lights) = crate::bigroof::dress(
                &c.outer,
                &c.holes,
                &on_it,
                &avoid,
                wall_top,
                style_name == Some("industrial"),
                bseed(c, "bigroof"),
                &mut d,
            );
            for (name, colour, rough, mut m) in [
                ("rooftop_units", [0.74, 0.75, 0.75], 0.5, d.metal),
                ("rooftop_fans", [0.20, 0.21, 0.22], 0.7, d.fans),
                ("rooftop_skylights", [0.62, 0.74, 0.80], 0.2, d.glass),
            ] {
                if !m.indices.is_empty() {
                    m.lift(lift);
                    bins.get(mat(name, colour, rough)).append(&m);
                }
            }
            for (what, n) in [
                (crate::bigroof::UNITS, units),
                (crate::bigroof::SKYLIGHTS, lights),
            ] {
                if n > 0 {
                    *st.features.entry(what.into()).or_default() += n;
                }
            }
        }
        if !c.is_part && lv_est <= 3.01 && family_home(t, area) {
            small_house[i] = true;
        }
        *st.roofs.entry(used.name().into()).or_default() += 1;
        // facade relief seen in photos (bay windows, projecting entrance blocks)
        if opts.facades && opts.evidence.is_some() {
            for (k, ev) in match_evidence(opts.evidence.as_deref(), c.way, &c.outer, &proj)
                .iter()
                .enumerate()
            {
                if let Some(ev) = ev {
                    st.relief_blocks +=
                        facade::build_relief(&c.outer, k, ev, min_z, wall_top, &mut wall_mesh);
                }
            }
        }
        wall_mesh.lift(lift);
        roof_mesh.lift(lift);
        bins.get(roof_m).append(&roof_mesh);
        let small_plan = (roof::is_quad(&c.outer) || crate::interior::l_cells(&c.outer).is_some())
            && (30.0..3000.0).contains(&area);
        // Big or odd-shaped: rooms round the outside, a corridor ring and a core.
        let ring_plan = opts.interiors
            && !small_plan
            && (150.0..30000.0).contains(&area)
            && c.outer.len() <= 48
            && crate::interior::ring_plan_ok(&c.outer, program_of(t).unwrap_or("office"));
        let mut enter = opts.interiors
            && opts.facades
            && !c.is_part
            // a car park has decks, not rooms
            && choice.as_ref().is_none_or(|ch| ch.style != "parking_garage")
            && c.holes.is_empty()
            && (small_plan || ring_plan)
            && min_z < 0.5
            && opts.interiors_near.is_none_or(|(ll, r)| {
                let p = proj.xy(ll[0], ll[1]);
                let q = roof::centroid(&c.outer);
                (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) <= r * r
            });
        let mut door_list: Vec<[f64; 6]> = Vec::new();
        let mut room_style = String::new();

        if opts.facades {
            let seed = bseed(c, "facade");
            let lv = levels.unwrap_or((wall_top - min_z) / lh);
            if let (Some(ch), Some(sty)) = (choice, sty) {
                *st.styles.entry(sty.id.clone()).or_default() += 1;
                if ch.confidence < style::MIN_CONFIDENCE {
                    st.styles_unsure += 1;
                }
                if !c.is_part || c.way != 0 {
                    st.style_choices.push((c.way, ch.clone()));
                }
                // A tower standing on a podium (its outline wholly inside a larger, lower
                // building): the podium is not a party wall, and the facade starts on the
                // podium's roof.
                let podium = if c.is_part {
                    None
                } else {
                    grid.get(&cell(ctr[0], ctr[1])).and_then(|v| {
                        v.iter()
                            .copied()
                            .filter(|&j| {
                                let o = &cands[j];
                                j != i
                                    && !o.is_part
                                    && mesh::signed_area(&o.outer).abs() >= 1.5 * area
                                    && c.outer.iter().all(|&p| roof::contains(&o.outer, p))
                            })
                            // only a podium that was drawn (towers come after the rest, so
                            // a drawn podium's wall top is known); a skipped one is none
                            // (its roof in this building's own frame: both are lifted by
                            // their own lowest ground point)
                            .filter_map(|j| drawn_tops[j].map(|h| (j, h - lift as f64)))
                            // lower than the tower by a storey or more; the largest such
                            .filter(|&(_, h)| h + lh <= wall_top)
                            .max_by(|a, b| {
                                let ar = |j: usize| mesh::signed_area(&cands[j].outer).abs();
                                ar(a.0).total_cmp(&ar(b.0))
                            })
                    })
                };
                if podium.is_some() {
                    st.towers_on_podiums += 1;
                    // its ground floor is the podium's: no rooms or doors of its own there
                    enter = false;
                }
                let blocked = |p: P2| -> bool {
                    grid.get(&cell(p[0], p[1]))
                        .map(|v| {
                            v.iter().any(|&j| {
                                j != i && podium.is_none_or(|(pj, _)| pj != j) && {
                                    let o = &cands[j];
                                    p[0] >= o.bbox[0]
                                        && p[0] <= o.bbox[2]
                                        && p[1] >= o.bbox[1]
                                        && p[1] <= o.bbox[3]
                                        && roof::contains(&o.outer, p)
                                        && !o.holes.iter().any(|h| roof::contains(h, p))
                                }
                            })
                        })
                        .unwrap_or(false)
                };
                let mut rings: Vec<&[P2]> = vec![&c.outer];
                rings.extend(c.holes.iter().map(|h| h.as_slice()));
                let edge_ev = match_evidence(opts.evidence.as_deref(), c.way, &c.outer, &proj);
                // walls that look across open ground onto a street within 30 m
                let n_out = c.outer.len();
                let fronts: Vec<bool> = (0..n_out)
                    .map(|e| {
                        let (a, b) = (c.outer[e], c.outer[(e + 1) % n_out]);
                        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                        if l < 2.0 {
                            return false;
                        }
                        let nrm = [(b[1] - a[1]) / l, -(b[0] - a[0]) / l];
                        [0.25, 0.5, 0.75].iter().any(|f| {
                            let m = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
                            let mut d = 1.0;
                            while d <= 30.0 {
                                let p = [m[0] + nrm[0] * d, m[1] + nrm[1] * d];
                                if blocked(p) {
                                    return false;
                                }
                                if near_street(p) {
                                    return true;
                                }
                                d += 2.0;
                            }
                            false
                        })
                    })
                    .collect();
                st.street_walls += fronts.iter().filter(|x| **x).count();
                if let Some(i) = pcg_i {
                    p_buildings[i]["front_edges"] = serde_json::json!(fronts
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| **f)
                        .map(|(e, _)| e)
                        .collect::<Vec<_>>());
                }
                let mut inp = facade::FacadeInput {
                    rings: &rings,
                    min_z: podium.map_or(min_z, |(_, h)| h.max(min_z)),
                    wall_top,
                    level_height: lh,
                    levels: lv,
                    style: sty,
                    seed,
                    detail: opts.facade_detail,
                    evidence: &edge_ev,
                    open_doors: enter,
                    fronts: &fronts,
                    garage: drive_spots[i]
                        .as_ref()
                        .filter(|_| {
                            let of_ten = match land.garden {
                                crate::roofland::Garden::Boards => 0.85,
                                _ => 0.5,
                            };
                            // (a door needs its driveway)
                            opts.guess_house_details
                                && opts.guess_gardens
                                && area >= 90.0
                                && lv_est <= 3.01
                                && sty.id == "house"
                                && nb_n as f64 * nb_a < LOOSE
                                && crate::seed::unit(bseed(c, "garage"), "garage") < of_ten
                        })
                        .map(|d| (d.edge, d.s, d.half)),
                    entrance: true,
                    shops: &[],
                };
                let mut fm = FacadeMeshes::default();
                // A part of a building sees over the lower parts beside it, and so does a tower
                // over a far lower neighbour; of two houses the taller keeps its blind gable.
                const FAR_LOWER: f64 = 30.0;
                let half = min_z + 0.5 * (wall_top - min_z);
                let cover = |p: P2| -> f64 {
                    if !blocked(p) {
                        return 0.0;
                    }
                    grid.get(&cell(p[0], p[1])).map_or(0.0, |v| {
                        v.iter()
                            .map(|&j| (j, &cands[j]))
                            .filter(|(j, o)| *j != i && roof::contains(&o.outer, p))
                            .filter(|(j, _)| podium.is_none_or(|(pj, _)| pj != *j))
                            .filter(|(_, o)| !o.holes.iter().any(|h| roof::contains(h, p)))
                            // (what only juts out over the wall leaves it free)
                            .filter(|(_, o)| lower_edge(&o.tags) < half)
                            .map(|(j, o)| {
                                parse_num(&o.tags, "height")
                                    .or_else(|| drawn_tops[j].map(|h| h - lift as f64))
                                    .filter(|h| c.is_part && o.is_part || wall_top - h >= FAR_LOWER)
                                    .unwrap_or(f64::INFINITY)
                            })
                            .fold(0.0, f64::max)
                    })
                };
                let mut fs = facade::build_facade(&inp, &cover, &mut fm);
                // the fronts of the shops in it, on the ground floor
                let floor = inp.min_z;
                if !front_shops.is_empty()
                    && podium.is_none()
                    && floor < 0.5
                    && wall_top - floor >= 2.9
                    && !worship
                    && !sty.open_bays
                {
                    let cell = |v: f64| (v / 50.0).floor() as i64;
                    let b = c.bbox;
                    let mine: Vec<&crate::shops::Shop> = (cell(b[0] - 2.0)..=cell(b[2] + 2.0))
                        .flat_map(|x| (cell(b[1] - 2.0)..=cell(b[3] + 2.0)).map(move |y| (x, y)))
                        .filter_map(|k| front_shops.get(&k))
                        .flatten()
                        .filter(|s| {
                            roof::contains(&c.outer, s.at)
                                || !s.inside && roof::dist_to_ring(&c.outer, s.at) < 2.0
                        })
                        .filter(|s| !shops_drawn.contains(&s.at.map(f64::to_bits)))
                        .collect();
                    if !mine.is_empty() {
                        let mut f = crate::shops::Fronts::default();
                        let plain = opts.facade_detail == facade::Detail::Low;
                        let run = |doors: &[[f64; 3]], f: &mut crate::shops::Fronts| {
                            crate::shops::fronts(&c.outer, &fronts, floor, &mine, doors, plain, f)
                        };
                        // clear of the front door and its canopy (shop windows of the style's
                        // own have no door that is drawn, unless one stands open)
                        let shown = enter || sty.ground != style::Ground::Shopfront;
                        let doors: Vec<[f64; 3]> = fm
                            .doors_at
                            .iter()
                            .filter(|_| shown)
                            .map(|d| [d[0], d[1], d[4].max(0.7)])
                            .collect();
                        run(&doors, &mut f);
                        if f.made.len() < mine.len() && !doors.is_empty() && !enter {
                            // no room for all beside it: people go in through the shop
                            let mut all = crate::shops::Fronts::default();
                            run(&[], &mut all);
                            if all.made.len() > f.made.len() {
                                f = all;
                                inp.entrance = false;
                            }
                        }
                        // the facade again, with no windows behind them
                        let spots: Vec<_> = f.made.iter().map(|m| m.1).collect();
                        if !spots.is_empty() {
                            fm = FacadeMeshes::default();
                            let inp = facade::FacadeInput {
                                shops: &spots,
                                ..inp
                            };
                            fs = facade::build_facade(&inp, &cover, &mut fm);
                        }
                        for (k, _) in &f.made {
                            shops_drawn.insert(mine[*k].at.map(f64::to_bits));
                        }
                        for (to, m) in shop_fronts.painted.iter_mut().zip(&mut f.painted) {
                            m.lift(lift);
                            to.append(m);
                        }
                        for (to, m) in [
                            (&mut facades.glass, &mut f.glass),
                            (&mut facades.door, &mut f.door),
                            (&mut shop_fronts.light, &mut f.light),
                        ] {
                            m.lift(lift);
                            to.append(m);
                        }
                        shop_front_count += f.made.len();
                    }
                }
                if enter {
                    door_list = fm.doors_at.clone();
                    room_style = ch.style.clone();
                }
                if opts.gameplay && podium.is_none() {
                    let style = ch.style.clone();
                    for d in &fm.doors_at {
                        g_doors.push((c.way, style.clone(), [d[0], d[1], d[2], d[3], lift as f64]));
                    }
                }
                fm.walls.lift(lift);
                bins.get(wall_m.clone()).append(&fm.walls);
                // open decks: the openings are dark voids without frames
                let (glass, frame) = if sty.open_bays {
                    let mut g = fm.glass;
                    g.lift(lift);
                    facades.void.append(&g);
                    (Mesh::default(), Mesh::default())
                } else {
                    (fm.glass, fm.frame)
                };
                for (dst, mut src) in [
                    (&mut facades.glass, glass),
                    (&mut facades.frame, frame),
                    (&mut facades.slab, fm.slab),
                    (&mut facades.door, fm.door),
                    (&mut facades.garage, fm.garage),
                ] {
                    src.lift(lift);
                    dst.append(&src);
                }
                garage_doors += fs.garages;
                st.windows += fs.windows;
                st.doors += fs.doors;
                st.shop_windows += fs.shop_windows;
                st.balconies += fs.balconies;
                st.blind_walls += fs.blind_walls;
                st.walls_from_photo += fs.walls_from_photo;
                st.windows_from_photo += fs.windows_from_photo;
                st.balconies_from_photo += fs.balconies_from_photo;
                st.walls_anchored += edge_ev.iter().flatten().filter(|e| e.anchored).count();
            }
        }
        if enter && !door_list.is_empty() {
            let z0 = min_z + lift as f64;
            wall_mesh = crate::interior::cut_doors(&wall_mesh, z0, &door_list);
            let program = program_of(t)
                .or_else(|| {
                    prog_pois
                        .iter()
                        .find(|(p, _)| roof::contains(&c.outer, *p))
                        .map(|x| x.1)
                })
                .or(match room_style.as_str() {
                    "office" => Some("office"),
                    "public" => Some("public"),
                    _ => None,
                });
            let shop = (program.is_none()
                && matches!(room_style.as_str(), "shop_apartment" | "commercial"))
            .then(|| {
                let tagged = ["shop", "amenity", "craft"]
                    .iter()
                    .find_map(|k| t.get(*k).and_then(|v| crate::interior::shop_kind(v)));
                let poi = || {
                    pois.iter()
                        .find(|(p, _)| roof::contains(&c.outer, *p))
                        .map(|x| x.1)
                };
                if let Some(k) = tagged.or_else(poi) {
                    st.shops[0] += 1;
                    k
                } else if let Some(k) = opts
                    .shop_for
                    .get(&c.way)
                    .and_then(|v| crate::interior::shop_kind(v))
                {
                    st.shops[1] += 1;
                    k
                } else {
                    st.shops[2] += 1;
                    crate::interior::any_shop(bseed(c, "shop") >> 7)
                }
            });
            if let Some(k) = shop {
                *st.shop_kinds.entry(k.to_string()).or_default() += 1;
            }
            if c.outer.len() == 6 {
                st.interiors_l += 1;
            }
            let fit = if c.outer.len() == 6 {
                crate::interior::l_floors
            } else {
                crate::interior::floors
            };
            let use_style = program.unwrap_or(room_style.as_str());
            let ring = if ring_plan {
                crate::interior::ring_floors(
                    &c.outer,
                    z0,
                    lh,
                    wall_top + lift as f64,
                    &door_list,
                    program.unwrap_or("office"),
                    bseed(c, "interior"),
                    c.way,
                    8,
                )
            } else {
                None
            };
            if ring.is_some() {
                st.interiors_big += 1;
            }
            let corridor = program
                .filter(|p| c.outer.len() == 4 && *p != "mall" && ring.is_none())
                .and_then(|p| {
                    crate::interior::corridor_floors(
                        &c.outer,
                        z0,
                        lh,
                        wall_top + lift as f64,
                        &door_list,
                        p,
                        bseed(c, "interior"),
                        c.way,
                        8,
                    )
                });
            if let Some(p) = program {
                *st.programs.entry(p.to_string()).or_default() += 1;
            }
            let it = match ring.or(corridor) {
                Some(it) => it,
                None => fit(
                    &c.outer,
                    z0,
                    lh,
                    wall_top + lift as f64,
                    &door_list,
                    use_style,
                    bseed(c, "interior"),
                    c.way,
                    8,
                    shop,
                ),
            };
            facades.glass.append(&it.glass);
            st.interiors += 1;
            st.interior_floors += it.floors;
            st.rooms += it.rooms.len();
            insides.push((c.way, [it.walls, it.furniture, it.floor, it.ceiling]));
            g_rooms.extend(it.rooms);
        }
        bins.get(wall_m.clone()).append(&wall_mesh);
        if c.is_part {
            st.building_parts += 1
        } else {
            st.buildings += 1
        }
    }

    let mut bowls: Vec<crate::theatres::Bowl> = Vec::new();
    for (k, (ring, t)) in theatres.iter().enumerate() {
        let m = roof::centroid(ring);
        let out = clip_sq.is_some_and(|q| m[0] < q[0] || m[0] > q[2] || m[1] < q[1] || m[1] > q[3]);
        // the same one mapped twice, or a building drawn in its place
        let taken = theatres[..k].iter().any(|(r, _)| roof::contains(r, m))
            || cands.iter().zip(&drawn_tops).any(|(c, top)| {
                top.is_some()
                    && !c.is_part
                    && roof::contains(&c.outer, m)
                    && !c.holes.iter().any(|h| roof::contains(h, m))
            });
        if out || taken {
            continue;
        }
        if let Some(b) = crate::theatres::Bowl::new(ring, parse_num(t, "height"), &gz) {
            let mesh = b.mesh(&gz);
            bowls.push(b);
            let (name, colour) = crate::theatres::LOOK;
            bins.get(mat(name, colour, 0.95)).append(&mesh);
            *st.features
                .entry(crate::theatres::COUNT.into())
                .or_default() += 1;
        }
    }

    // Columns and other parts too thin to be buildings (slender.rs), in their own colour or
    // that of the building they stand in.
    for s in &shafts {
        let c = roof::centroid(&s.ring);
        let Some((foot, top)) = crate::slender::span(&s.tags).filter(|_| clip_ok(c)) else {
            continue;
        };
        let host = cands
            .iter()
            .filter(|k| {
                let b = k.bbox;
                !k.is_part && c[0] > b[0] && c[0] < b[2] && c[1] > b[1] && c[1] < b[3]
            })
            .find(|k| roof::contains(&k.outer, c));
        let said = |t: &Tags| {
            t.get("building:colour")
                .or_else(|| t.get("colour"))
                .and_then(|v| parse_colour(v))
                .or_else(|| {
                    t.get("building:material")
                        .and_then(|m| wall_material_colour(m))
                })
        };
        let colour = said(&s.tags)
            .or_else(|| host.and_then(|h| said(&h.tags)))
            .unwrap_or(C_STONE);
        let z = s
            .ring
            .iter()
            .map(|p| gz(p[0], p[1]))
            .fold(f64::MAX, f64::min);
        let m = bins.get(mat(&format!("walls_{}", colour_key(colour)), colour, 0.9));
        crate::slender::draw(&s.ring, z, foot, top, m);
        *st.features.entry(crate::slender::COUNT.into()).or_default() += 1;
    }

    // Towers mapped as points or as outlines that are no building (towers.rs).
    let closed = |w: &crate::osm::Way| -> Option<(P2, f64)> {
        let r = clean_ring(&w.refs, true)?;
        let a = mesh::signed_area(&r).abs();
        Some((roof::centroid(&r), (a / std::f64::consts::PI).sqrt()))
    };
    let spots = osm
        .nodes
        .values()
        .filter_map(|n| Some((towers::kind(&n.tags)?, &n.tags, proj.xy(n.lat, n.lon), None)))
        .chain(osm.ways.iter().filter_map(|w| {
            let k = towers::kind(&w.tags)?;
            let (p, r) = closed(w)?;
            Some((k, &w.tags, p, Some(r)))
        }));
    for (kind, t, p, size) in spots {
        if clip_sq.is_some_and(|q| p[0] < q[0] || p[0] > q[2] || p[1] < q[1] || p[1] > q[3]) {
            continue;
        }
        // mapped twice: the outline of the same tower is drawn already
        let twin = cands.iter().enumerate().any(|(k, c)| {
            let b = c.bbox;
            drawn_tops[k].is_some()
                && !c.laid
                && (b[2] - b[0]).max(b[3] - b[1]) < 12.0
                && p[0] > b[0] - 2.0
                && p[0] < b[2] + 2.0
                && p[1] > b[1] - 2.0
                && p[1] < b[3] + 2.0
                && (kind != towers::Kind::Minaret
                    || is_minaret(&c.tags)
                    || parse_num(&c.tags, "height").is_some_and(|h| h > 15.0))
        });
        if twin {
            continue;
        }
        let z = gz(p[0], p[1]);
        let area = |k: usize| mesh::signed_area(&cands[k].outer).abs();
        let host = if kind == towers::Kind::Minaret {
            mosque_by(p)
        } else {
            (0..cands.len())
                .filter(|&k| drawn_tops[k].is_some() && !cands[k].is_part)
                .find(|&k| roof::contains(&cands[k].outer, p))
        };
        let host = host.map(|k| (area(k), drawn_tops[k].map_or(0.0, |h| h - z)));
        let h = parse_num(t, "height")
            .filter(|h| *h >= 2.0)
            .unwrap_or_else(|| towers::usual_height(kind, host))
            .min(400.0);
        let size = parse_num(t, "diameter").map(|d| d / 2.0).or(size);
        for (name, colour, m) in towers::build(kind, p, z, h, size) {
            bins.get(mat(name, colour, 0.85)).append(&m);
        }
        *st.features.entry(kind.count().into()).or_default() += 1;
    }

    // 4. Everything else on the map (bridges, rails, walls, kiosks, parks...), then roads
    // (except those drawn as bridges or hidden in tunnels) and trees.
    // Roads rise to bridge decks over this distance per metre of height.
    let ramp = |x: f64, y: f64| -> f64 {
        feats
            .ramps
            .iter()
            .map(|(p, h)| {
                let d = ((x - p[0]).powi(2) + (y - p[1]).powi(2)).sqrt();
                (h - d * 0.09).max(0.0)
            })
            .fold(0.0, f64::max)
    };
    // Where lane markings must stop: junctions (three or more road arms at a node), with room
    // for the widest road there, and painted crossings. Keyed by the node's position in cm.
    let is_drivable = |t: &Tags| {
        road_width(t).is_some()
            && !matches!(
                t.get("highway").map(String::as_str),
                Some(
                    "footway"
                        | "path"
                        | "cycleway"
                        | "steps"
                        | "pedestrian"
                        | "track"
                        | "bridleway"
                        | "corridor"
                        | "platform"
                )
            )
    };
    let mut lane_stops: HashMap<(i64, i64), f64> = HashMap::new();
    // junctions again for sidewalks: the widest road's half width there
    let mut walk_stops: HashMap<(i64, i64), f64> = HashMap::new();
    // where buildings stand and footways run, for sidewalks the map leaves open
    let mut built_cells = crate::sidewalks::Cells::default();
    let mut foot_cells = crate::sidewalks::Cells::default();
    if opts.sidewalks {
        for c in &cands {
            let mut ring = c.outer.clone();
            if let Some(f) = ring.first().copied() {
                ring.push(f);
            }
            built_cells.add_line(&ring);
        }
        for w in &osm.ways {
            let foot = matches!(
                w.tags.get("highway").map(String::as_str),
                Some("footway" | "path" | "pedestrian" | "cycleway" | "steps")
            );
            if foot {
                if let Some(l) = pts_of(&w.refs) {
                    foot_cells.add_line(&l);
                }
            }
        }
    }
    // Nodes where two or more road ways meet (by position in cm): their ends get a round joint
    // so the ribbons close up there.
    let mut joined: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    {
        let mut uses: HashMap<i64, usize> = HashMap::new();
        for w in &osm.ways {
            if is_bld(&w.tags) || w.tags.contains_key("area") || road_width(&w.tags).is_none() {
                continue;
            }
            for id in &w.refs {
                *uses.entry(*id).or_insert(0) += 1;
            }
        }
        for (id, n) in &uses {
            if *n >= 2 {
                if let Some(nd) = osm.nodes.get(id) {
                    let p = proj.xy(nd.lat, nd.lon);
                    joined.insert(((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64));
                }
            }
        }
    }
    let mut walk_top = Mesh::default();
    let mut walk_kerb = Mesh::default();
    let mut gutters = Mesh::default();
    let mut walk_arms: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    let mut walk_ends: Vec<crate::sidewalks::End> = Vec::new();
    {
        let mut arms: HashMap<i64, (usize, f64)> = HashMap::new();
        let at = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
        for w in &osm.ways {
            if is_bld(&w.tags) || w.tags.contains_key("area") || !is_drivable(&w.tags) {
                continue;
            }
            let half = road_width(&w.tags).unwrap_or(6.0) / 2.0;
            let last = w.refs.len().saturating_sub(1);
            for (k, id) in w.refs.iter().enumerate() {
                let e = arms.entry(*id).or_insert((0, 0.0));
                e.0 += if k == 0 || k == last { 1 } else { 2 };
                e.1 = e.1.max(half);
                // which way the arm leaves, for the sidewalks that turn the corner
                let next = [k.checked_sub(1), (k < last).then_some(k + 1)];
                for j in next.into_iter().flatten() {
                    if let (Some(p), Some(q)) = (at(id), at(&w.refs[j])) {
                        walk_arms
                            .entry(((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64))
                            .or_default()
                            .push((q[1] - p[1]).atan2(q[0] - p[0]));
                    }
                }
            }
        }
        let key = |p: P2| ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64);
        for (id, (n, half)) in &arms {
            let Some(nd) = osm.nodes.get(id) else {
                continue;
            };
            let p = proj.xy(nd.lat, nd.lon);
            if *n >= 3 {
                let e = walk_stops.entry(key(p)).or_insert(*half);
                *e = e.max(*half);
            }
            // two nodes at the same spot: keep the larger stop, whatever order they come in
            let r = if *n >= 3 {
                half + 1.5
            } else if zebra_marked(&nd.tags) {
                2.0
            } else {
                continue;
            };
            let e = lane_stops.entry(key(p)).or_insert(r);
            *e = e.max(r);
        }
    }
    let mut lanes = Mesh::default();
    let over = if base.is_some() { OVER_TERRAIN } else { 0.0 };
    // road surfaces, one part each: (material, colour, mesh) by part name
    let mut roads: BTreeMap<&'static str, (&'static str, [f32; 3], Mesh)> = BTreeMap::new();
    let mut zebras = Mesh::default();
    let mut zebra_done: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for w in &osm.ways {
        if is_bld(&w.tags) || w.tags.contains_key("area") || feats.skip_ways.contains(&w.id) {
            continue;
        }
        if let Some(width) = road_width(&w.tags) {
            let pieces: Vec<Vec<P2>> = match (pts_of(&w.refs), clip_sq) {
                (Some(l), Some(q)) => clip_line(&l, q),
                (Some(l), None) => vec![l],
                (None, _) => vec![],
            };
            let surface = road_surface(&w.tags);
            for line in pieces {
                st.roads += 1;
                st.road_km += line
                    .windows(2)
                    .map(|s| ((s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2)).sqrt())
                    .sum::<f64>()
                    / 1000.0;
                let lift = surface_height(surface.0) + over;
                if opts.gameplay {
                    g_roads.push((line.clone(), width));
                }
                if opts.ruin.is_some() {
                    r_roads.push((line.clone(), width, lift));
                }
                if opts.pcg {
                    let g = |k: &str| w.tags.get(k).cloned();
                    p_roads.push(serde_json::json!({
                        "way": w.id,
                        "highway": g("highway"),
                        "class": match w.tags.get("highway").map(|s| s.as_str()) {
                            Some("motorway" | "trunk" | "primary" | "motorway_link" | "trunk_link" | "primary_link") => "arterial",
                            Some("secondary" | "tertiary" | "secondary_link" | "tertiary_link") => "collector",
                            Some("footway" | "path" | "pedestrian" | "steps" | "cycleway" | "track" | "bridleway") => "path",
                            _ => "local",
                        },
                        "width_m": r2(width),
                        "lanes": g("lanes"),
                        "oneway": g("oneway"),
                        "surface": surface.1,
                        "bridge": w.tags.contains_key("bridge"),
                        "line": line.iter().map(|p| [r2(p[0]), r2(p[1]), r2(gz(p[0], p[1]) + lift)]).collect::<Vec<_>>(),
                    }));
                }
                let mut r = mesh::ribbon(
                    &mesh::densify_on(&line, 3.0, &|x, y| gz(x, y) + ramp(x, y)),
                    width,
                    lift,
                );
                r.drape(|x, y| gz(x, y) + ramp(x, y));
                // round joints where the road bends or meets another, so no notch shows
                let ends_at = |q: P2| {
                    joined.contains(&((q[0] * 100.0).round() as i64, (q[1] * 100.0).round() as i64))
                };
                for (i, q) in line.iter().enumerate() {
                    let joint = if i == 0 || i + 1 == line.len() {
                        ends_at(*q)
                    } else {
                        let (a, b) = (line[i - 1], line[i + 1]);
                        let (u, v) = ([q[0] - a[0], q[1] - a[1]], [b[0] - q[0], b[1] - q[1]]);
                        let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
                        lu > 1e-6
                            && lv > 1e-6
                            && (u[0] * v[0] + u[1] * v[1]) / (lu * lv) < 5f64.to_radians().cos()
                    };
                    if joint {
                        // 8 sides are round enough for a street, 12 for a wide road
                        let sides = if width > 9.0 { 12 } else { 8 };
                        let mut d = mesh::disc(*q, width / 2.0, sides, lift);
                        d.drape(|x, y| gz(x, y) + ramp(x, y));
                        r.append(&d);
                        st.road_joints += 1;
                    }
                }
                let (part, m, col) = surface;
                roads
                    .entry(part)
                    .or_insert_with(|| (m, col, Mesh::default()))
                    .2
                    .append(&r);
                if part != "roads" {
                    *st.road_surfaces.entry(m.to_string()).or_insert(0) += 1;
                }
                // sidewalks on the sides the map gives, or lined with buildings
                if let Some(sw) = crate::sidewalks::plan(&w.tags).filter(|_| opts.sidewalks) {
                    let half = width / 2.0;
                    let mut at_node = Vec::new();
                    // for the left side and the right one
                    let mut cuts = [Vec::new(), Vec::new()];
                    let mut s = 0.0;
                    for (i, q) in line.iter().enumerate() {
                        if i > 0 {
                            s += ((q[0] - line[i - 1][0]).powi(2)
                                + (q[1] - line[i - 1][1]).powi(2))
                            .sqrt();
                        }
                        let k = ((q[0] * 100.0).round() as i64, (q[1] * 100.0).round() as i64);
                        if let Some(h) = walk_stops.get(&k) {
                            let arms = walk_arms.get(&k).map_or(&[][..], |v| &v[..]);
                            let to = |j: Option<usize>| {
                                j.and_then(|j| line.get(j))
                                    .map(|n| (n[1] - q[1]).atan2(n[0] - q[0]))
                            };
                            let (back, on) = (to(i.checked_sub(1)), to(Some(i + 1)));
                            for (side, left) in [(0, true), (1, false)] {
                                let r = |way: Option<f64>, left: bool| {
                                    let far = h.max(half) + sw.width;
                                    let clear = way.map_or(0.0, |a| {
                                        crate::sidewalks::clear_of(a, left, arms, far)
                                    });
                                    (h + 3.0).max(clear)
                                };
                                // (looking back along the road, its left is on the right)
                                cuts[side].push((s - r(back, !left), s + r(on, left)));
                            }
                            at_node.push(k);
                        }
                    }
                    // (the same whatever the road is paved with, so corners meet)
                    let z = |x: f64, y: f64| gz(x, y) + ramp(x, y) + ROAD_TOP + over;
                    for (side, sign) in [(sw.left, 1.0), (sw.right, -1.0)] {
                        let draw = match side {
                            Some(d) => d,
                            None => crate::sidewalks::guess_side(
                                &line,
                                half,
                                sw.width,
                                sign,
                                &built_cells,
                                &foot_cells,
                            ),
                        };
                        if draw {
                            let cuts = &cuts[usize::from(sign < 0.0)];
                            // bare earth and gravel run up to the kerb with no gutter
                            let loose = matches!(surface.0, "roads_unpaved" | "roads_gravel");
                            let mut none = Mesh::default();
                            let m = crate::sidewalks::draw(
                                &line,
                                half,
                                sw.width,
                                sign,
                                cuts,
                                &z,
                                &mut walk_top,
                                &mut walk_kerb,
                                if loose { &mut none } else { &mut gutters },
                            );
                            crate::sidewalks::ends(
                                &line,
                                half,
                                sw.width,
                                sign,
                                cuts,
                                &at_node,
                                &mut walk_ends,
                            );
                            st.sidewalk_km += m / 1000.0;
                            if side.is_some() {
                                st.sidewalk_km_mapped += m / 1000.0;
                            }
                        }
                    }
                }
                // lane markings, stopping short of junctions and crossings
                if let Some(plan) =
                    crate::lanes::plan(&w.tags, width).filter(|_| opts.lane_markings)
                {
                    let mut cuts = Vec::new();
                    let mut s = 0.0;
                    for (i, q) in line.iter().enumerate() {
                        if i > 0 {
                            s += ((q[0] - line[i - 1][0]).powi(2)
                                + (q[1] - line[i - 1][1]).powi(2))
                            .sqrt();
                        }
                        let k = ((q[0] * 100.0).round() as i64, (q[1] * 100.0).round() as i64);
                        if let Some(r) = lane_stops.get(&k) {
                            cuts.push((s - r, s + r));
                        }
                    }
                    let z = |x: f64, y: f64| (gz(x, y) + ramp(x, y) + LANE_PAINT + over) as f32;
                    let m = crate::lanes::paint(&line, &plan, &cuts, &z, &mut lanes);
                    if m > 0.0 {
                        st.lane_marking_km += m / 1000.0;
                        if crate::lanes::from_map(&w.tags) {
                            st.lane_marking_km_mapped += m / 1000.0;
                        }
                    }
                }
            }
            // zebra crossings where the map marks a crossing on a road for vehicles
            let drivable = !matches!(
                w.tags.get("highway").map(String::as_str),
                Some(
                    "footway"
                        | "path"
                        | "cycleway"
                        | "steps"
                        | "pedestrian"
                        | "track"
                        | "bridleway"
                )
            ) && !w.tags.contains_key("bridge")
                && !w.tags.contains_key("tunnel");
            if drivable {
                for k in 0..w.refs.len() {
                    let Some(nd) = osm.nodes.get(&w.refs[k]) else {
                        continue;
                    };
                    // once per crossing, even where two road ways share the node
                    if !zebra_marked(&nd.tags) || zebra_done.contains(&w.refs[k]) {
                        continue;
                    }
                    let p = proj.xy(nd.lat, nd.lon);
                    if clip_sq.is_some_and(|q| {
                        !(q[0]..=q[2]).contains(&p[0]) || !(q[1]..=q[3]).contains(&p[1])
                    }) {
                        continue;
                    }
                    // the road's direction there, from its neighbours
                    let at = |j: usize| osm.nodes.get(&w.refs[j]).map(|n| proj.xy(n.lat, n.lon));
                    let a = if k > 0 { at(k - 1) } else { Some(p) };
                    let b = if k + 1 < w.refs.len() {
                        at(k + 1)
                    } else {
                        Some(p)
                    };
                    let (Some(a), Some(b)) = (a, b) else {
                        continue;
                    };
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l = (dx * dx + dy * dy).sqrt();
                    if l < 0.5 {
                        continue;
                    }
                    let z = |x: f64, y: f64| (gz(x, y) + ramp(x, y) + ZEBRA_PAINT + over) as f32;
                    // done only once painted: another road through the node may still paint it
                    if zebra(p, [dx / l, dy / l], width, &z, &mut zebras) {
                        zebra_done.insert(w.refs[k]);
                        st.zebra_crossings += 1;
                    }
                }
            }
        }
    }
    {
        let z = |x: f64, y: f64| gz(x, y) + ramp(x, y) + ROAD_TOP + over;
        let m = crate::sidewalks::round_corners(
            &walk_ends,
            &walk_arms,
            &z,
            &mut walk_top,
            &mut walk_kerb,
        );
        st.sidewalk_km += m / 1000.0;
    }
    // Trees by species (from tags, else a mix for the climate), season and ruin.
    let dead_share = match opts.ruin {
        Some(r) => {
            r.level.clamp(0.0, 1.0)
                * match r.preset {
                    crate::ruin::Preset::Aged => 0.02,
                    crate::ruin::Preset::Abandoned => 0.1,
                    crate::ruin::Preset::Apocalyptic => 0.3,
                }
        }
        None => 0.0,
    };
    let mut trunks: BTreeMap<&'static str, Mesh> = BTreeMap::new();
    let mut crowns: BTreeMap<(crate::trees::Species, usize), Mesh> = BTreeMap::new();
    type Trunks = BTreeMap<&'static str, Mesh>;
    type Crowns = BTreeMap<(crate::trees::Species, usize), Mesh>;
    let grow = |x: f64,
                y: f64,
                t: &Tags,
                tagged_h: Option<f64>,
                st: &mut Stats,
                (trunks, crowns): (&mut Trunks, &mut Crowns),
                p_trees: &mut Vec<serde_json::Value>| {
        let alt = base.map(|b| b + gz(x, y));
        let sp = crate::trees::species_for(t, x, y, st.centre[0], st.centre[1], alt);
        let pick = crate::seed::unit(crate::seed::key_xy(x, y), "tree.dead");
        let dead = pick < dead_share;
        let winter_bare = opts.season == crate::trees::Season::Winter
            && matches!(
                sp,
                crate::trees::Species::Broadleaf
                    | crate::trees::Species::Poplar
                    | crate::trees::Species::Birch
                    | crate::trees::Species::Willow
            );
        let sp = if dead && sp != crate::trees::Species::Palm {
            crate::trees::Species::Bare
        } else {
            sp
        };
        let h = crate::trees::height_for(sp, tagged_h, x, y);
        if opts.pcg {
            p_trees.push(serde_json::json!({
                "x": r2(x), "y": r2(y), "z": r2(gz(x, y)), "species": sp.name(), "height_m": r2(h)
            }));
        }
        let (tm, cm) = crate::trees::tree(sp, x, y, gz(x, y), h, winter_bare);
        let tk = match sp {
            crate::trees::Species::Birch => "tree_trunks_birch",
            crate::trees::Species::Palm => "tree_trunks_palm",
            crate::trees::Species::Bare => "tree_trunks_dead",
            _ => "tree_trunks",
        };
        trunks.entry(tk).or_default().append(&tm);
        if !cm.indices.is_empty() {
            let bucket = if opts.season == crate::trees::Season::Autumn {
                (pick * 4.0) as usize % 4
            } else {
                0
            };
            crowns.entry((sp, bucket)).or_default().append(&cm);
        }
        *st.tree_species.entry(sp.name().to_string()).or_default() += 1;
        st.trees += 1;
    };
    let mut add_tree = |x: f64, y: f64, t: &Tags, h: Option<f64>, st: &mut Stats| {
        grow(x, y, t, h, st, (&mut trunks, &mut crowns), &mut p_trees)
    };
    let mut placed: Vec<P2> = Vec::new();
    for nd in osm.nodes.values() {
        if nd.tags.get("natural").map(|v| v == "tree").unwrap_or(false) {
            let [x, y] = proj.xy(nd.lat, nd.lon);
            if clip_sq.is_some_and(|q| x < q[0] || x > q[2] || y < q[1] || y > q[3]) {
                continue;
            }
            let mut h = parse_num(&nd.tags, "height").filter(|h| *h > 0.5);
            if h.is_none() {
                h = opts
                    .canopy
                    .as_ref()
                    .and_then(|c| c.height(nd.lat, nd.lon))
                    .filter(|h| *h >= 3.0);
                if h.is_some() {
                    st.tree_heights_from_canopy += 1;
                }
            }
            add_tree(x, y, &nd.tags, h, &mut st);
            placed.push([x, y]);
        }
    }
    for (p, t) in &feats.trees {
        add_tree(p[0], p[1], t, None, &mut st);
        placed.push(*p);
    }
    // trees the map lacks, from the canopy height map; never where a map tree already stands
    if let Some(can) = opts.canopy.as_ref() {
        // buildings by the 32 m squares they reach into: a city has too many to ask them all
        let square = |v: f64| (v / 32.0).floor() as i64;
        let mut near: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, c) in cands.iter().enumerate() {
            for gx in square(c.bbox[0] - 1.0)..=square(c.bbox[2] + 1.0) {
                for gy in square(c.bbox[1] - 1.0)..=square(c.bbox[3] + 1.0) {
                    near.entry((gx, gy)).or_default().push(i);
                }
            }
        }
        let in_building = |x: f64, y: f64| {
            let here = near.get(&(square(x), square(y)));
            here.into_iter().flatten().map(|&i| &cands[i]).any(|c| {
                x >= c.bbox[0] - 1.0
                    && x <= c.bbox[2] + 1.0
                    && y >= c.bbox[1] - 1.0
                    && y <= c.bbox[3] + 1.0
                    && (point_in_ring(&c.outer, [x, y]) || {
                        let n = c.outer.len();
                        (0..n).any(|i| seg_dist(c.outer[i], c.outer[(i + 1) % n], [x, y]) < 1.0)
                    })
            })
        };
        let found = can.trees(&|la, lo| proj.xy(la, lo), &in_building, 0.5, {
            // as many a square kilometre for a city as for a quarter
            30_000 * (can.w * can.h).div_ceil(64_000_000).max(1)
        });
        let mut standing: HashMap<(i64, i64), Vec<P2>> = HashMap::new();
        let cell = |p: P2| ((p[0] / 8.0).floor() as i64, (p[1] / 8.0).floor() as i64);
        for p in &placed {
            standing.entry(cell(*p)).or_default().push(*p);
        }
        let none = Tags::new();
        for t in found {
            if clip_sq.is_some_and(|q| t.x < q[0] || t.x > q[2] || t.y < q[1] || t.y > q[3]) {
                continue;
            }
            // (a crown reaches at most 5 m)
            let (cx, cy) = cell([t.x, t.y]);
            if (cx - 1..=cx + 1)
                .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
                .filter_map(|k| standing.get(&k))
                .flatten()
                .any(|p| (p[0] - t.x).hypot(p[1] - t.y) < t.radius.max(3.0))
            {
                continue;
            }
            standing
                .entry(cell([t.x, t.y]))
                .or_default()
                .push([t.x, t.y]);
            add_tree(t.x, t.y, &none, Some(t.height), &mut st);
            placed.push([t.x, t.y]);
            st.trees_from_canopy += 1;
        }
    }

    // 5. Assemble the scene in a fixed order.
    let mut scene = Scene {
        props: prop_sets,
        ..Default::default()
    };
    for (name, (m, mesh)) in bins.0 {
        if !mesh.indices.is_empty() {
            scene.parts.push(Part {
                name,
                material: m,
                mesh,
            });
        }
    }
    let mut push = |name: &str, m: Material, mesh: Mesh| {
        if !mesh.indices.is_empty() {
            scene.parts.push(Part {
                name: name.to_string(),
                material: m,
                mesh,
            });
        }
    };
    push("facade_glass", mat("glass", C_GLASS, 0.15), facades.glass);
    push(
        "facade_frames",
        mat("metal_frame", C_FRAME, 0.6),
        facades.frame,
    );
    push(
        "facade_slabs",
        mat("concrete_slab", C_SLAB, 0.9),
        facades.slab,
    );
    for ((name, colour), m) in crate::shops::PAINTS.iter().zip(shop_fronts.painted) {
        push(
            &format!("shop_fronts_{name}"),
            mat(&format!("shop_paint_{name}"), *colour, 0.7),
            m,
        );
    }
    push(
        "shop_letters",
        mat("shop_lettering", [0.93, 0.90, 0.82], 0.8),
        shop_fronts.light,
    );
    if shop_front_count > 0 {
        st.features
            .insert(crate::shops::COUNT.into(), shop_front_count);
    }
    push("facade_doors", mat("door_wood", C_DOOR, 0.8), facades.door);
    push(
        "garage_doors",
        mat("garage_door", [0.95, 0.95, 0.93], 0.6),
        facades.garage,
    );
    for (what, n) in [
        (crate::house::GARAGES, garage_doors),
        (crate::house::CHIMNEYS, chimneys),
    ] {
        if n > 0 {
            st.features.insert(what.into(), n);
        }
    }
    push(
        "facade_openings",
        mat("open_void", [0.07, 0.07, 0.08], 1.0),
        facades.void,
    );
    for (part, (m, col, mesh)) in roads {
        push(part, mat(m, col, 0.95), mesh);
    }
    push(
        "rooftop_solar",
        mat("solar_glass", [0.13, 0.17, 0.26], 0.3),
        rooftop_glass,
    );
    push(
        "rooftop_metal",
        mat("roof_metal", [0.76, 0.77, 0.78], 0.5),
        rooftop_metal,
    );
    push(
        "rooftop_tanks",
        mat("tank_plastic", [0.13, 0.13, 0.14], 0.6),
        rooftop_tanks,
    );
    push(
        "sidewalks",
        mat("paving", [0.70, 0.68, 0.64], 0.9),
        walk_top,
    );
    push(
        "sidewalk_kerbs",
        mat("kerb", [0.62, 0.61, 0.58], 0.9),
        walk_kerb,
    );
    push(
        "road_gutters",
        mat("concrete", [0.52, 0.52, 0.50], 0.9),
        gutters,
    );
    push(
        "lane_markings",
        mat("road_paint", [0.92, 0.92, 0.88], 0.8),
        lanes,
    );
    push(
        "zebra_crossings",
        mat("road_paint", [0.92, 0.92, 0.88], 0.8),
        zebras,
    );
    for l in feats.layers {
        push(l.name, mat(l.material, l.color, l.roughness), l.mesh);
    }
    // one group of nodes per building: interior_<way>_walls / _furniture / _floors / _ceilings
    let insides_ways: Vec<i64> = insides.iter().map(|x| x.0).collect();
    for (way, meshes) in insides {
        for (kind, (m, mesh)) in ["walls", "furniture", "floors", "ceilings"].iter().zip(
            [
                mat("interior_plaster", [0.86, 0.84, 0.79], 0.9),
                mat("furniture_wood", [0.62, 0.45, 0.3], 0.7),
                mat("interior_floor", [0.55, 0.45, 0.35], 0.8),
                mat("interior_ceiling", [0.92, 0.92, 0.9], 0.9),
            ]
            .into_iter()
            .zip(meshes),
        ) {
            push(&format!("interior_{way}_{kind}"), m, mesh);
        }
    }
    // the parts of a set of trees: (name, material, mesh)
    let stand = |(trunks, crowns): (Trunks, Crowns)| -> Vec<(String, Material, Mesh)> {
        let mut out = Vec::new();
        for (name, m) in trunks {
            let c = match name {
                "tree_trunks_birch" => [0.85, 0.83, 0.78],
                "tree_trunks_palm" => [0.55, 0.45, 0.32],
                "tree_trunks_dead" => [0.32, 0.27, 0.22],
                _ => C_TRUNK,
            };
            out.push((
                name.to_string(),
                mat(name.trim_start_matches("tree_"), c, 0.9),
                m,
            ));
        }
        for ((sp, bucket), m) in crowns {
            let pick = (bucket as f64 + 0.5) / 4.0;
            let c = crate::trees::leaf_colour(sp, opts.season, pick);
            let name = if opts.season == crate::trees::Season::Autumn {
                format!("trees_{}_{bucket}", sp.name())
            } else {
                format!("trees_{}", sp.name())
            };
            let mname = format!("leaves_{}", &name[6..]);
            out.push((name, mat(&mname, c, 0.9), m));
        }
        out
    };
    for (name, m, mesh) in stand((trunks, crowns)) {
        push(&name, m, mesh);
    }
    // the leaning tower leans, with all that stands on it (leaning.rs)
    if opts.known_leans {
        for c in &cands {
            if let Some(by) = crate::leaning::of(&c.tags) {
                let mid = roof::centroid(&c.outer);
                let r = c
                    .outer
                    .iter()
                    .map(|p| (p[0] - mid[0]).hypot(p[1] - mid[1]))
                    .fold(0.0, f64::max);
                crate::leaning::lean(&mut scene, mid, r + 1.0, gz(mid[0], mid[1]), by);
                *st.features.entry(crate::leaning::COUNT.into()).or_default() += 1;
            }
        }
    }

    if let Some((lo, hi)) = scene.bounds() {
        let pad = 10.0;
        let (glo, ghi) = match (opts.tile_exact, clip_sq) {
            (true, Some(q)) => ([q[0], q[1]], [q[2], q[3]]),
            _ => (
                [lo[0] as f64 - pad, lo[1] as f64 - pad],
                [hi[0] as f64 + pad, hi[1] as f64 + pad],
            ),
        };
        // on a coast nothing may stand on the sea side: the level still goes to the edge of
        // the area asked for, not to the last thing drawn
        let is_coast = |t: &Tags| t.get("natural").is_some_and(|v| v == "coastline");
        let asked = match (opts.cover, opts.clip, bounds_cut) {
            _ if opts.tile_exact => None,
            (Some(b), ..) => Some(b),
            _ if !osm.ways.iter().any(|w| is_coast(&w.tags)) => None,
            (_, Some((c, r)), _) => {
                let [x, y] = proj.xy(c[0], c[1]);
                let (a, b) = (proj.latlon(x - r, y - r), proj.latlon(x + r, y + r));
                Some([a[0], a[1], b[0], b[1]])
            }
            (.., b) => b,
        };
        let (glo, ghi) = match asked {
            Some(b) => {
                let (p, q) = (proj.xy(b[0], b[1]), proj.xy(b[2], b[3]));
                (
                    [glo[0].min(p[0]), glo[1].min(p[1])],
                    [ghi[0].max(q[0]), ghi[1].max(q[1])],
                )
            }
            None => (glo, ghi),
        };
        let mut g = if base.is_some() {
            // tiles use one fixed step so their edges meet vertex for vertex
            let step = if opts.tile_exact && clip_sq.is_some() {
                5.0
            } else {
                ((ghi[0] - glo[0]).max(ghi[1] - glo[1]) / 160.0).max(3.0)
            };
            let g = mesh::ground_grid(glo, ghi, step, gz);
            let (a, b) = g
                .positions
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[2]), b.max(p[2])));
            st.terrain_relief = (b - a) as f64;
            st.terrain_points_outside = outside.get();
            g
        } else {
            mesh::ground(glo, ghi, 0.0)
        };
        // the ground, and what lies flat on it, goes under the seats of a theatre
        if base.is_some() {
            for b in &bowls {
                let q = b.bounds();
                let sheets = scene
                    .parts
                    .iter_mut()
                    .filter(|p| p.name.starts_with("ground_") || p.name.starts_with("roads"))
                    .map(|p| &mut p.mesh);
                for m in sheets.chain([&mut g]) {
                    for p in &mut m.positions {
                        let at = [p[0] as f64, p[1] as f64];
                        if at[0] < q[0] || at[0] > q[2] || at[1] < q[1] || at[1] > q[3] {
                            continue;
                        }
                        if let Some(z) = b.at(at) {
                            p[2] = p[2].min(z as f32 - 0.6);
                        }
                    }
                }
            }
        }
        // the sea, on the right of the map's coastline
        let coast: Vec<Vec<P2>> = osm
            .ways
            .iter()
            .filter(|w| w.tags.get("natural").map(String::as_str) == Some("coastline"))
            .filter_map(|w| pts_of(&w.refs))
            .collect();
        if !coast.is_empty() {
            let mut c = crate::sea::Coast::new(coast);
            c.restrict(glo, ghi);
            let step = ((ghi[0] - glo[0]).max(ghi[1] - glo[1]) / 300.0).max(4.0);
            let sea = (!c.tells_nothing(glo, ghi))
                .then(|| crate::sea::surface(&c, glo, ghi, step, &|x, y| gz(x, y) + 0.05))
                .flatten();
            if let Some((m, area)) = sea {
                st.sea_m2 = area;
                scene.parts.push(Part {
                    name: "ground_sea".into(),
                    material: mat("water", crate::features::C_WATER, 0.1),
                    mesh: m,
                });
            }
        }
        // without terrain the water is let down below the street (banks.rs)
        let banks = (base.is_none() && opts.sink_water)
            .then(|| crate::banks::plan(&scene, glo, ghi, clip_sq))
            .flatten();
        let walls = banks
            .as_ref()
            .map(|p| crate::banks::lower(&mut scene, &mut g, p));
        let terrain = base.is_some().then_some(&mut g);
        let depths = crate::water::depths(&scene, glo, ghi, &gz, terrain, banks.as_ref());
        scene.parts.extend(walls.into_iter().flatten());
        scene.parts.extend(depths);
        // gardens first: the wild cover keeps off them (gardens.rs)
        let outlines: Vec<&[P2]> = cands.iter().map(|c| &c.outer[..]).collect();
        let mut field = Vec::new();
        if opts.guess_gardens && lawns {
            let (off, covers) = crate::groundcover::plots(&scene, glo, ghi);
            let site = crate::gardens::Site {
                outlines: &outlines,
                house: &small_house,
                ways: &ways,
                drives: &drives,
                barriers: &barriers,
                kind: land.garden,
                spots: &drive_spots,
                // (with the canopy map the real trees are known)
                trees: opts.canopy.is_none().then_some(&placed[..]),
            };
            let g = crate::gardens::plan(&site, &off, &covers, &gz, base.is_some());
            for (what, n) in [
                (crate::gardens::LAWN, g.lawn_m2),
                (crate::gardens::DRIVES, g.drive_count),
                (crate::gardens::FENCES, g.fence_m.round() as usize),
                (crate::gardens::TREES, g.trees.len()),
                (crate::gardens::BUSHES, g.bush_count),
            ] {
                if n > 0 {
                    st.features.insert(what.into(), n);
                }
            }
            for (name, m, mesh) in [
                (
                    "ground_gardens",
                    mat("grass", [0.44, 0.57, 0.31], 1.0),
                    g.lawn,
                ),
                (
                    "driveways",
                    mat("concrete", [0.62, 0.61, 0.58], 0.9),
                    g.drives,
                ),
                (
                    "garden_hedges",
                    mat("hedge", [0.24, 0.42, 0.2], 0.9),
                    g.hedges,
                ),
                (
                    "garden_bushes",
                    mat("hedge", [0.27, 0.45, 0.22], 0.9),
                    g.bushes,
                ),
                (
                    "garden_fences",
                    mat("fence_wood", [0.55, 0.44, 0.32], 0.9),
                    g.boards,
                ),
            ] {
                if !mesh.indices.is_empty() {
                    scene.parts.push(Part {
                        name: name.into(),
                        material: m,
                        mesh,
                    });
                }
            }
            let mut wood = (Trunks::new(), Crowns::new());
            for (p, h) in &g.trees {
                let into = (&mut wood.0, &mut wood.1);
                grow(
                    p[0],
                    p[1],
                    &Tags::new(),
                    Some(*h),
                    &mut st,
                    into,
                    &mut p_trees,
                );
            }
            merge_trees(&mut scene, stand(wood));
            field = g.field;
        }
        // trees in bare parks (parks.rs; with the canopy map the real ones are known)
        if opts.guess_park_trees && opts.canopy.is_none() {
            let ring_of = |ids: &[i64]| -> Option<Vec<P2>> {
                (ids.len() > 3 && ids.first() == ids.last()).then_some(())?;
                ids[..ids.len() - 1]
                    .iter()
                    .map(|id| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon)))
                    .collect()
            };
            let mut parks: Vec<Vec<P2>> = (osm.ways.iter())
                .filter(|w| crate::parks::is_park(&w.tags))
                .filter_map(|w| ring_of(&w.refs))
                .collect();
            for rel in osm
                .relations
                .iter()
                .filter(|r| crate::parks::is_park(&r.tags))
            {
                let outer: std::collections::HashSet<i64> = (rel.members.iter())
                    .filter(|m| m.kind == "way" && m.role != "inner")
                    .map(|m| m.id)
                    .collect();
                let pieces = (osm.ways.iter())
                    .filter(|w| outer.contains(&w.id))
                    .map(|w| w.refs.clone())
                    .collect();
                parks.extend(assemble_rings(pieces).iter().filter_map(|r| ring_of(r)));
            }
            if !parks.is_empty() {
                let taken = crate::groundcover::Taken::but(&scene, glo, ghi, Some("ground_green"));
                let green = crate::groundcover::Taken::only(&scene, glo, ghi, "ground_green");
                let found = crate::parks::trees(&parks, &taken, &green, &placed);
                if !found.is_empty() {
                    st.features.insert(crate::parks::COUNT.into(), found.len());
                }
                let mut wood = (Trunks::new(), Crowns::new());
                for p in found {
                    let into = (&mut wood.0, &mut wood.1);
                    grow(p[0], p[1], &Tags::new(), None, &mut st, into, &mut p_trees);
                }
                merge_trees(&mut scene, stand(wood));
            }
        }
        let desert = crate::roofland::desert(st.centre[0], st.centre[1]);
        if opts.ground_cover {
            let (cover, n) =
                crate::groundcover::patches(&scene, glo, ghi, &gz, base.is_some(), desert);
            st.ground_cover = n;
            scene.parts.extend(cover);
            if opts.guess_paving {
                let yards = crate::groundcover::yards(
                    &scene,
                    &outlines,
                    &field,
                    glo,
                    ghi,
                    &gz,
                    base.is_some(),
                );
                if let Some((part, m2)) = yards {
                    st.features.insert(crate::groundcover::YARDS.into(), m2);
                    scene.parts.push(part);
                }
            }
        }
        let g_bounds = g.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
        scene.parts.insert(
            0,
            Part {
                name: "ground".into(),
                material: if desert {
                    mat("ground", crate::groundcover::DESERT_GROUND, 1.0)
                } else {
                    mat("ground", C_GROUND, 1.0)
                },
                mesh: g,
            },
        );
        if opts.gameplay {
            let mut gp = crate::gameplay::compute(
                glo,
                ghi,
                &g_buildings,
                &g_doors,
                &g_roads,
                &g_rooms,
                &gz,
                8,
            );
            st.gameplay = [gp.spawns.len(), gp.cover.len(), gp.loot.len()];
            if opts.gameplay_markers {
                for (name, col, list, h) in [
                    ("gameplay_spawns", [0.15f32, 0.75, 0.25], &gp.spawns, 3.0),
                    ("gameplay_cover", [0.95, 0.8, 0.1], &gp.cover, 1.2),
                    ("gameplay_loot", [0.2, 0.45, 0.95], &gp.loot, 1.6),
                ] {
                    let mut m = Mesh::default();
                    for k in list.iter() {
                        let w = if h > 2.0 { 0.8 } else { 0.25 };
                        let ring = [
                            [k.x - w, k.y - w],
                            [k.x + w, k.y - w],
                            [k.x + w, k.y + w],
                            [k.x - w, k.y + w],
                        ];
                        if let Some(mut post) = mesh::extrude(&ring, 0.0, h) {
                            post.lift(k.z as f32);
                            m.append(&post);
                        }
                    }
                    if !m.indices.is_empty() {
                        scene.parts.push(Part {
                            name: name.into(),
                            material: mat(name, col, 0.6),
                            mesh: m,
                        });
                    }
                }
            }
            let gb = g_bounds;
            gp.ground_min = [gb.0[0] as f64, gb.0[1] as f64, gb.0[2] as f64];
            gp.ground_max = [gb.1[0] as f64, gb.1[1] as f64, gb.1[2] as f64];
            gp.interiors = insides_ways.clone();
            scene.gameplay = Some(gp);
        }
    }
    scene.attribution = "Map data (c) OpenStreetMap contributors, ODbL".to_string();
    if let Some((m, credit)) = footprints.as_ref().filter(|f| f.0.added > 0) {
        let _ = m;
        scene
            .attribution
            .push_str(&format!("; building footprints: {credit}"));
    }
    if let (Some(t), Some(_)) = (terrain.as_ref(), base) {
        scene.attribution.push_str(&format!(
            "; elevation: {}",
            if t.source.is_empty() {
                "user-supplied height grid"
            } else {
                t.source.trim()
            }
        ));
    }
    if let Some(g) = opts.settled.as_ref().filter(|_| {
        st.style_choices
            .iter()
            .any(|(_, c)| c.reason.contains("(WSF)"))
    }) {
        scene.attribution.push_str(&format!("; {}", g.source));
    }
    if let Some(c) = opts
        .canopy
        .as_ref()
        .filter(|_| st.trees_from_canopy + st.tree_heights_from_canopy > 0)
    {
        scene.attribution.push_str(&format!("; {}", c.source));
    }
    if let Some(g) = opts
        .height_grid
        .as_ref()
        .filter(|_| st.heights_from_grid > 0)
    {
        scene
            .attribution
            .push_str(&format!("; building heights: {}", g.source));
    }
    if let Some(h) = opts
        .heights
        .as_ref()
        .filter(|_| st.heights_from_dataset > 0)
    {
        scene.attribution.push_str(&format!(
            "; building heights: {}",
            if h.source.is_empty() {
                "user-supplied dataset"
            } else {
                &h.source
            }
        ));
        if h.noncommercial() {
            scene
                .attribution
                .push_str(&format!(" ({}; NON-COMMERCIAL USE ONLY)", h.licence));
        }
    }
    if let Some(e) = opts.evidence.as_ref().filter(|_| st.walls_from_photo > 0) {
        let names: Vec<&str> = e.photographers.iter().map(|s| s.as_str()).collect();
        scene.attribution.push_str(&format!(
            "; facades from street-level photos: {} (photographers: {})",
            if e.source.is_empty() {
                "Mapillary, CC BY-SA 4.0"
            } else {
                &e.source
            },
            names.join(", ")
        ));
    }
    if let Some(r) = opts.ruin.as_ref() {
        let rep = crate::ruin::apply(
            &mut scene,
            r,
            &crate::ruin::Input {
                buildings: &r_buildings,
                roads: &r_roads,
                gz: &gz,
            },
        );
        if let Some(g) = scene.gameplay.as_mut() {
            for (p, heading, kind) in &rep.cover {
                g.cover.push(crate::gameplay::Marker {
                    x: p[0],
                    y: p[1],
                    z: p[2],
                    heading: *heading,
                    kind: kind.to_string(),
                    way: 0,
                });
            }
        }
        st.ruin = Some(rep);
    }
    st.tris = scene.tri_count();
    if let Some((lo, hi)) = scene.bounds() {
        st.size_m = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    }
    if opts.pcg {
        scene.pcg = Some(serde_json::json!({
            "fl0wers": env!("CARGO_PKG_VERSION"),
            "about": "Fl0wers level as data for procedural tools. Metres, x east, y north, z up, origin at lat/lon (z = 0 at ground_msl_m). Footprints counter-clockwise; front_edges index the footprint edge from point i to i+1 that faces a street.",
            "lat": st.centre[0],
            "lon": st.centre[1],
            "ground_msl_m": st.terrain_base,
            "buildings": p_buildings,
            "roads": p_roads,
            "trees": p_trees,
        }));
    }
    // Where this level is on Earth, for lining it up in an engine or GIS.
    scene.extras = serde_json::json!({
        "fl0wers": env!("CARGO_PKG_VERSION"),
        "location": {
            "lat": st.centre[0],
            "lon": st.centre[1],
            "crs": "WGS84; local metres, equirectangular around lat/lon",
            "ground_msl_m": st.terrain_base,
            "units": "metres",
            "axes": "glTF: +x east, +y up, -z north (Fl0wers: x east, y north, z up)",
            "tile": opts.clip.filter(|_| opts.tile_exact).map(|(c, r)| serde_json::json!({"centre_latlon": c, "half_size_m": r})),
        },
        "ground_cleaned": st.ground_cleaned.map(|c| serde_json::json!({"masked_share": c.masked, "mean_drop_m": c.mean_drop, "max_drop_m": c.max_drop})),
        "attribution": scene.attribution,
        "noncommercial": opts.heights.as_ref().is_some_and(|h| h.noncommercial() && st.heights_from_dataset > 0),
        "photo_credits": opts.evidence.as_ref().filter(|_| st.walls_from_photo > 0).map(|e| e.credits()),
    });
    // a part can lose all it had to a later step (a metal walkway cut away): engines and
    // glTF checkers refuse one with nothing in it
    scene.parts.retain(|p| !p.mesh.indices.is_empty());
    (scene, st)
}

#[cfg(test)]
mod tests {
    #[test]
    fn town_storeys_grow_with_the_footprint_and_stay_in_range() {
        let at = [123.0, 456.0];
        let mut small = Vec::new();
        let mut big = Vec::new();
        for k in 0..50u64 {
            small.push(super::town_storeys(250.0, at, k));
            big.push(super::town_storeys(1200.0, at, k));
        }
        assert!(small.iter().chain(&big).all(|s| (4.0..=7.0).contains(s)));
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        assert!(
            mean(&big) - mean(&small) > 2.0,
            "{} {}",
            mean(&small),
            mean(&big)
        );
        // the same block in the same square of town: neighbours alike (one storey apart at most)
        let a: Vec<f64> = (0..50u64)
            .map(|k| super::town_storeys(600.0, at, k))
            .collect();
        let (lo, hi) = a
            .iter()
            .fold((9.0f64, 0.0f64), |m, s| (m.0.min(*s), m.1.max(*s)));
        assert!(hi - lo <= 1.0, "{a:?}");
        // and the same answer every time
        assert_eq!(
            super::town_storeys(600.0, at, 7),
            super::town_storeys(600.0, at, 7)
        );
    }

    #[test]
    fn a_guessed_town_block_gets_its_storeys_from_the_footprint() {
        // a 4 x 4 grid of 20 x 22 m blocks of flats (440 m²), 6 m apart, in Malatya
        let (dlat, dlon) = (
            1.0 / 111_195.0,
            1.0 / (111_195.0 * 38.35f64.to_radians().cos()),
        );
        let mut xml = String::from("<osm>");
        let mut id = 1;
        for i in 0..4 {
            for j in 0..4 {
                let (y0, x0) = (i as f64 * 28.0, j as f64 * 26.0);
                let first = id;
                for (y, x) in [(0.0, 0.0), (0.0, 20.0), (22.0, 20.0), (22.0, 0.0)] {
                    xml += &format!(
                        r#"<node id="{id}" lat="{}" lon="{}"/>"#,
                        38.35 + (y0 + y) * dlat,
                        38.31 + (x0 + x) * dlon
                    );
                    id += 1;
                }
                let r: String = (0..5)
                    .map(|k| format!(r#"<nd ref="{}"/>"#, first + k % 4))
                    .collect();
                xml += &format!(
                    r#"<way id="{}">{r}<tag k="building" v="yes"/></way>"#,
                    1000 + id
                );
            }
        }
        xml += "</osm>";
        let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
        let towns = st.styles.get("town_block").copied().unwrap_or(0);
        assert!(towns > 0, "{:?}", st.styles);
        assert_eq!(st.heights_town_guessed, towns);
        // 440 m²: about 5 storeys, so taller than the 3-storey default
        assert!(
            st.size_m[2] > 12.0 && st.size_m[2] < 25.0,
            "{:?}",
            st.size_m
        );
        // with the style guesses off: all at the default
        let o = crate::BuildOptions {
            guess_styles: false,
            ..Default::default()
        };
        let (_, st) = crate::build_from_osm(&xml, &o).unwrap();
        assert_eq!(st.heights_town_guessed, 0);
    }

    use super::*;

    /// A map of rectangles: middle (m east, m north), half width and depth, tags.
    #[allow(clippy::type_complexity)]
    fn counts(things: &[([f64; 4], &[(&str, &str)])]) -> Stats {
        let dlat = 1.0 / 111_195.0;
        let dlon = 1.0 / (111_195.0 * 38.35f64.to_radians().cos());
        let (mut nodes, mut ways, mut id) = (String::new(), String::new(), 1);
        for ([x, y, w, d], tags) in things {
            let first = id;
            for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let (la, lo) = (38.35 + (y + t * d) * dlat, 38.31 + (x + s * w) * dlon);
                nodes += &format!(r#"<node id="{id}" lat="{la}" lon="{lo}"/>"#);
                id += 1;
            }
            ways += &format!(r#"<way id="{}">"#, 1000 + id);
            for k in 0..5 {
                ways += &format!(r#"<nd ref="{}"/>"#, first + k % 4);
            }
            for (k, v) in *tags {
                ways += &format!(r#"<tag k="{k}" v="{v}"/>"#);
            }
            ways += "</way>";
        }
        let xml = format!("<osm>{nodes}{ways}</osm>");
        crate::build_from_osm(&xml, &Default::default()).unwrap().1
    }

    #[test]
    fn a_tower_mapped_only_at_its_top_has_a_body() {
        let tower = [("building", "yes"), ("man_made", "tower"), ("height", "85")];
        let top = |z| {
            [
                ("building:part", "yes"),
                ("height", "85"),
                ("min_height", z),
            ]
        };
        let towers = "towers drawn up to the parts at their top";
        let map = |z| {
            let t = top(z);
            counts(&[([0.0, 0.0, 7.0, 7.0], &tower), ([0.0, 0.0, 6.5, 6.5], &t)])
        };
        assert_eq!(map("80").features.get(towers), Some(&1));
        // a part that comes down near the ground is the body itself
        assert_eq!(map("3").features.get(towers), None);
    }

    #[test]
    fn a_keep_of_no_height_is_not_taken_for_its_storehouse() {
        let keep = [("building", "yes"), ("castle_type", "shiro")];
        let st = counts(&[([0.0, 0.0, 15.0, 12.0], &keep)]);
        assert!(st.size_m[2] > 20.0, "{:?}", st.size_m);
    }

    #[test]
    fn domes_with_a_height_alone_stand_on_their_mosque() {
        let mosque = [("building", "mosque"), ("height", "33")];
        let temple = [
            ("building", "temple"),
            ("height", "12"),
            ("religion", "hindu"),
        ];
        let st = counts(&[([0.0, 0.0, 40.0, 40.0], &mosque)]);
        assert_eq!(st.roofs.get("dome"), Some(&1));
        // no lead dome on a temple
        let st = counts(&[([0.0, 0.0, 20.0, 20.0], &temple)]);
        assert_eq!(st.roofs.get("dome"), None);
        // a round part, its height all that is said of it
        let (dlat, dlon) = (
            1.0 / 111_195.0,
            1.0 / (111_195.0 * 24.4f64.to_radians().cos()),
        );
        let mut xml = String::from("<osm>");
        let square = [(-30.0, -30.0), (30.0, -30.0), (30.0, 30.0), (-30.0, 30.0)];
        let round = (0..16).map(|k| {
            let a = k as f64 * 22.5f64.to_radians();
            (6.0 * a.cos(), 6.0 * a.sin())
        });
        for (id, (x, y)) in square.into_iter().chain(round).enumerate() {
            let (la, lo) = (24.4 + y * dlat, 54.4 + x * dlon);
            xml += &format!(r#"<node id="{}" lat="{la}" lon="{lo}"/>"#, id + 1);
        }
        let nd = |k: usize| format!(r#"<nd ref="{k}"/>"#);
        let body: String = [1, 2, 3, 4, 1].into_iter().map(nd).collect();
        let dome: String = (5..21).chain([5]).map(nd).collect();
        xml += &format!(
            r#"<way id="100">{body}<tag k="building" v="mosque"/><tag k="height" v="20"/></way>
            <way id="101">{dome}<tag k="building:part" v="dome"/><tag k="height" v="30"/></way></osm>"#
        );
        let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
        let on = "domes set on the body of their mosque or church";
        assert_eq!(st.features.get(on), Some(&1));
        assert_eq!(st.outlines_hidden_by_parts, 0);
    }

    #[test]
    fn a_round_temple_is_a_stupa_only_where_they_are_built() {
        let map = |lat: f64, lon: f64, more: &str| {
            let k = 111_195.0;
            let mut xml = String::from("<osm>");
            for i in 0..16 {
                let a = i as f64 * 22.5f64.to_radians();
                let la = lat + 6.0 * a.sin() / k;
                let lo = lon + 6.0 * a.cos() / (k * lat.to_radians().cos());
                xml += &format!(r#"<node id="{}" lat="{la}" lon="{lo}"/>"#, i + 1);
            }
            xml += r#"<way id="50">"#;
            for i in (1..17).chain([1]) {
                xml += &format!(r#"<nd ref="{i}"/>"#);
            }
            xml += r#"<tag k="building" v="temple"/><tag k="height" v="12"/>"#;
            xml += more;
            xml += "</way></osm>";
            let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
            st.features.contains_key(crate::landmarks::COUNT)
        };
        // Java and Varanasi
        assert!(map(-7.6, 110.2, ""));
        assert!(!map(25.3, 83.0, ""));
        assert!(!map(-8.5, 115.2, r#"<tag k="religion" v="hindu"/>"#));
        assert!(map(27.7, 85.3, r#"<tag k="man_made" v="stupa"/>"#));
    }

    #[test]
    fn a_shop_in_a_station_is_one_storey_high() {
        let roof = [("building", "roof"), ("height", "20")];
        let shop = [("building", "yes"), ("level", "1"), ("shop", "kiosk")];
        let rooms = "rooms and shops on a floor of a hall";
        let st = counts(&[
            ([0.0, 0.0, 30.0, 30.0], &roof),
            ([0.0, 0.0, 4.0, 5.0], &shop),
        ]);
        assert_eq!(st.features.get(rooms), Some(&1));
        // the same out in the street is a building like any other
        let low = [("building", "yes"), ("level", "-1"), ("shop", "kiosk")];
        assert_eq!(
            counts(&[([0.0, 0.0, 4.0, 5.0], &low)]).features.get(rooms),
            None
        );
        let shop = [("building", "yes"), ("level", "0"), ("shop", "kiosk")];
        let st = counts(&[
            ([0.0, 0.0, 30.0, 30.0], &roof),
            ([50.0, 0.0, 4.0, 5.0], &shop),
        ]);
        assert_eq!(st.features.get(rooms), None);
    }

    #[test]
    fn the_height_of_a_church_is_its_towers() {
        let church = [("building", "cathedral"), ("height", "80")];
        let low = [("building", "church"), ("height", "18")];
        let st = counts(&[([0.0, 0.0, 30.0, 14.0], &church)]);
        let n = |st: &Stats| st.features.keys().any(|k| k.starts_with("churches whose"));
        assert!(
            n(&st) && (st.size_m[2] - 80.0).abs() < 3.0,
            "{:?}",
            st.size_m
        );
        assert_eq!(st.building_parts, 1);
        assert!(!n(&counts(&[([0.0, 0.0, 30.0, 14.0], &low)])));
    }

    #[test]
    fn each_canal_is_told_by_its_own_line() {
        // two canals across the map, each with one of its shores and pieces missing, and the
        // town between them: the line of one must not make the other's land into water
        let k = 1.0 / 111_195.0;
        let kx = k / 60f64.to_radians().cos();
        let mut nodes = String::new();
        let mut n = 0;
        let mut line = |pts: &[(f64, f64)]| -> String {
            let mut refs = String::new();
            for (x, y) in pts {
                n += 1;
                let (la, lo) = (60.0 + y * k, 30.0 + x * kx);
                nodes += &format!(r#"<node id="{n}" lat="{la}" lon="{lo}"/>"#);
                refs += &format!(r#"<nd ref="{n}"/>"#);
            }
            refs
        };
        let across = |y: f64| [(-300.0, y), (-100.0, y), (0.0, y), (100.0, y), (300.0, y)];
        let mut ways = String::new();
        for (id, y) in [(1, 60.0), (2, 70.0), (3, -60.0), (4, -70.0)] {
            ways += &format!(r#"<way id="{id}">{}</way>"#, line(&across(y)));
        }
        for (id, y, name) in [(5, 65.0, "A"), (6, -65.0, "B")] {
            ways += &format!(
                r#"<way id="{id}">{}<tag k="waterway" v="canal"/><tag k="name" v="{name}"/></way>"#,
                line(&across(y))
            );
        }
        for i in 0..6 {
            let (x, y) = (-75.0 + 30.0 * i as f64, 0.0);
            let house = [
                (x, y),
                (x + 9.0, y),
                (x + 9.0, y + 9.0),
                (x, y + 9.0),
                (x, y),
            ];
            let id = 10 + i;
            ways += &format!(
                r#"<way id="{id}">{}<tag k="building" v="yes"/></way>"#,
                line(&house)
            );
        }
        let mut water = String::new();
        for (id, a, b, name) in [(20, 1, 2, "A"), (21, 3, 4, "B")] {
            water += &format!(
                r#"<relation id="{id}"><member type="way" ref="{a}" role="outer"/><member type="way" ref="{b}" role="outer"/><member type="way" ref="999" role="outer"/><tag k="type" v="multipolygon"/><tag k="natural" v="water"/><tag k="name" v="{name}"/></relation>"#
            );
        }
        let (s, w) = (60.0 - 100.0 * k, 30.0 - 100.0 * kx);
        let (nn, e) = (60.0 + 100.0 * k, 30.0 + 100.0 * kx);
        let xml = format!(
            r#"<osm><bounds minlat="{s}" minlon="{w}" maxlat="{nn}" maxlon="{e}"/>{nodes}{ways}{water}</osm>"#
        );
        let (scene, _) = crate::build_from_osm(&xml, &Default::default()).unwrap();
        let wet: f64 = scene
            .parts
            .iter()
            .filter(|p| p.name.starts_with("ground_water"))
            .map(|p| crate::contour::area(&p.mesh))
            .sum();
        // two strips of 10 by 200 m and the lines in them, not the 24000 m² between them
        assert!((3000.0..12_000.0).contains(&wet), "{wet}");
    }

    #[test]
    fn ruins_stand_without_a_roof_and_stones_stand_up() {
        let ruin = [("building", "ruins")];
        let known = [("building", "ruins"), ("height", "9")];
        let stone = [("natural", "stone")];
        let st = counts(&[
            ([0.0, 0.0, 6.0, 5.0], &ruin),
            ([40.0, 0.0, 6.0, 5.0], &known),
            ([20.0, 0.0, 0.8, 0.5], &stone),
            // an outcrop as large as a house is one too
            ([20.0, 20.0, 10.0, 10.0], &stone),
            ([60.0, 30.0, 6.0, 5.0], &known),
        ]);
        let n = |k: &str| st.features.get(k).copied();
        assert_eq!(n("ruins, their walls without a roof"), Some(1));
        assert_eq!(n("single stones"), Some(2));
    }

    #[test]
    fn clip_line_cuts_at_the_square() {
        let l = vec![[-20.0, 0.0], [20.0, 0.0], [20.0, 30.0]];
        let p = clip_line(&l, [-10.0, -10.0, 10.0, 10.0]);
        assert_eq!(p, vec![vec![[-10.0, 0.0], [10.0, 0.0]]]);
        // goes out and comes back: two pieces
        let l = vec![[0.0, 0.0], [0.0, 30.0], [5.0, 30.0], [5.0, 0.0]];
        assert_eq!(clip_line(&l, [-10.0, -10.0, 10.0, 10.0]).len(), 2);
        let t: Tags = [
            ("building".to_string(), "train_station".to_string()),
            ("location".to_string(), "underground".to_string()),
        ]
        .into_iter()
        .collect();
        assert!(underground(&t));
    }

    #[test]
    fn colours() {
        assert_eq!(colour_key(parse_colour("#ff0000").unwrap()), "ff0000");
        assert_eq!(colour_key(parse_colour("#0f0").unwrap()), "00ff00");
        assert!(parse_colour("white").is_some());
        assert!(parse_colour("not-a-colour").is_none());
    }

    #[test]
    fn rings_join_across_pieces() {
        let rings = assemble_rings(vec![vec![1, 2, 3], vec![5, 4, 3], vec![5, 6, 1]]);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].first(), rings[0].last());
        assert_eq!(rings[0].len(), 7);
    }

    #[test]
    fn built_by_leaves_out_newer_buildings() {
        // two 10 m houses side by side: the west one on ground built up in 1990, the east
        // one on ground first built up in 2010
        let sq = |id: i64, lon: f64| {
            let d = 0.0001;
            format!(
                r#"<node id="{a}" lat="40.0" lon="{l0}"/><node id="{b}" lat="40.0" lon="{l1}"/><node id="{c}" lat="40.0001" lon="{l1}"/><node id="{e}" lat="40.0001" lon="{l0}"/>
<way id="{id}"><nd ref="{a}"/><nd ref="{b}"/><nd ref="{c}"/><nd ref="{e}"/><nd ref="{a}"/><tag k="building" v="house"/></way>"#,
                a = id * 10 + 1,
                b = id * 10 + 2,
                c = id * 10 + 3,
                e = id * 10 + 4,
                l0 = lon,
                l1 = lon + d
            )
        };
        let xml = format!(
            r#"<osm version="0.6">{}{}</osm>"#,
            sq(1, 30.0),
            sq(2, 30.001)
        );
        let osm = crate::osm::parse(&xml).unwrap();
        let g = crate::settled::Settled {
            lon0: 29.999,
            lat0: 40.001,
            px: 0.001,
            w: 3,
            h: 2,
            data: vec![1990, 1990, 2010, 1990, 1990, 2010],
            source: String::new(),
        };
        let mut o = BuildOptions {
            settled: Some(std::sync::Arc::new(g)),
            ..Default::default()
        };
        assert_eq!(build(&osm, &o).1.buildings, 2);
        o.built_by = Some(2004);
        let (_, st) = build(&osm, &o);
        assert_eq!((st.buildings, st.newer_dropped), (1, 1));
        o.built_by = Some(2012);
        assert_eq!(build(&osm, &o).1.newer_dropped, 0);
    }
}
