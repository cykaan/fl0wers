// SPDX-License-Identifier: MIT OR Apache-2.0
//! # fl0wers-core
//!
//! Builds game-level geometry from real map data (OpenStreetMap), headless and tiny.
//!
//! Current slice: OSM XML -> building masses (height from `height`, `building:levels`
//! or a default), road ribbons, trees at their real positions, a ground plane;
//! exported as `.glb` and previewed as a PNG.

pub mod aero;
mod balyan;
pub mod banks;
mod beds;
mod bigroof;
pub mod build;
mod busstop;
mod cables;
pub mod canopy;
pub mod catenary;
pub mod contour;
pub mod crossings;
mod cutwater;
mod dormer;
pub mod engine;
pub mod evidence;
pub mod facade;
pub mod features;
pub mod footprints;
mod forts;
pub mod fuel;
pub mod gameplay;
pub mod gaps;
mod gardens;
pub mod glb;
pub mod groundcover;
pub mod heightgrid;
mod house;
pub mod interior;
pub mod landforms;
mod landmarks;
pub mod lanes;
pub mod lattice;
mod leaning;
mod market;
pub mod mesh;
mod monuments;
pub mod openings;
mod ortakoy;
pub mod osm;
mod ottoman;
mod palaces;
mod parks;
mod paving;
pub mod piap;
pub mod pier;
pub mod play;
pub mod power;
pub mod props;
pub mod render;
pub mod roadside;
pub mod roof;
mod roofland;
pub mod rooftop;
mod row;
pub mod ruin;
pub mod sea;
pub mod seed;
pub mod settled;
mod shops;
pub mod sidewalks;
mod skeleton;
mod slender;
pub mod speedsigns;
pub mod statue;
mod street;
pub mod style;
pub mod substation;
pub mod switches;
mod terrace;
pub mod terrain;
pub mod theatres;
pub mod towers;
pub mod trees;
pub mod water;
mod wonders;

pub use build::{BuildOptions, Scene, Stats};

/// Parse OSM XML and build a scene in one call.
pub fn build_from_osm(xml: &str, opts: &BuildOptions) -> Result<(Scene, Stats), osm::OsmError> {
    let data = osm::parse(xml)?;
    Ok(build::build(&data, opts))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const SAMPLE: &str = r#"<?xml version="1.0"?>
<osm version="0.6">
  <node id="1" lat="38.3500" lon="38.3100"/>
  <node id="2" lat="38.3500" lon="38.3102"/>
  <node id="3" lat="38.3502" lon="38.3102"/>
  <node id="4" lat="38.3502" lon="38.3100"/>
  <node id="5" lat="38.3499" lon="38.3095"/>
  <node id="6" lat="38.3499" lon="38.3110"/>
  <node id="7" lat="38.3504" lon="38.3105"><tag k="natural" v="tree"/></node>
  <way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
    <tag k="building" v="yes"/><tag k="building:levels" v="4"/></way>
  <way id="11"><nd ref="5"/><nd ref="6"/><tag k="highway" v="residential"/></way>
</osm>"#;

    #[test]
    fn grid_heights_give_whole_storeys_and_low_large_ones_are_doubted() {
        let osm = SAMPLE.replace(r#"<tag k="building:levels" v="4"/>"#, "");
        let (cx, cy) = heightgrid::utm(38.3501, 38.3101, 37);
        let grid = |v: f32| heightgrid::HeightGrid {
            zone: 37,
            x0: cx - 150.0,
            y0: cy + 150.0,
            cell: 15.0,
            w: 20,
            h: 20,
            data: vec![v; 400],
            source: String::new(),
        };
        let run = |v: f32| {
            let opts = BuildOptions {
                height_grid: Some(std::sync::Arc::new(grid(v))),
                guess_roofs: false,
                ..Default::default()
            };
            let (scene, st) = build_from_osm(&osm, &opts).unwrap();
            let top = scene
                .parts
                .iter()
                .filter(|p| p.name.starts_with("parapets"))
                .filter_map(|p| p.mesh.bounds())
                .map(|b| b.0[2])
                .fold(f32::MAX, f32::min);
            (st, top)
        };
        // 12.5 m over a ~390 m2 footprint: (12.5 - 1.5) / 3 -> 4 storeys, walls at 12 m
        let (st, wall_top) = run(12.5);
        assert_eq!((st.heights_from_grid, st.grid_heights_doubted), (1, 0));
        assert!((wall_top - 12.0).abs() < 0.01, "{wall_top}");
        // 3 m over the same footprint: built after the survey, the usual guess is used
        let (st, _) = run(3.0);
        assert_eq!((st.heights_from_grid, st.grid_heights_doubted), (0, 1));
        assert_eq!(st.heights_default, 1);
        // a gable: the walls stop so that walls + half the rise (its mean) is near the grid
        let gabled = osm.replace(
            r#"<tag k="building" v="yes"/>"#,
            r#"<tag k="building" v="yes"/><tag k="roof:shape" v="gabled"/>"#,
        );
        let opts = BuildOptions {
            height_grid: Some(std::sync::Arc::new(grid(12.5))),
            ..Default::default()
        };
        let (scene, _) = build_from_osm(&gabled, &opts).unwrap();
        let (eave, ridge) = scene
            .parts
            .iter()
            .filter(|p| p.name.starts_with("roofs"))
            .filter_map(|p| p.mesh.bounds())
            .fold((f32::MAX, f32::MIN), |a, b| {
                (a.0.min(b.0[2]), a.1.max(b.1[2]))
            });
        assert!(ridge > eave + 1.0, "{eave} {ridge}");
        let mean = eave + (ridge - eave) / 2.0;
        assert!((mean - 12.5).abs() <= 1.5, "eave {eave} ridge {ridge}");
        assert!(
            (eave / 3.0 - (eave / 3.0).round()).abs() < 0.01,
            "whole storeys: {eave}"
        );
    }

    #[test]
    fn a_tower_on_a_podium_gets_windows() {
        // a 4-storey podium (~44 x 35 m) with a 20-storey tower (~13 x 11 m) inside it
        let ring = |id: i64, la0: f64, lo0: f64, la1: f64, lo1: f64| {
            format!(
                r#"<node id="{a}" lat="{la0}" lon="{lo0}"/><node id="{b}" lat="{la0}" lon="{lo1}"/>
<node id="{c}" lat="{la1}" lon="{lo1}"/><node id="{d}" lat="{la1}" lon="{lo0}"/>"#,
                a = id * 10 + 1,
                b = id * 10 + 2,
                c = id * 10 + 3,
                d = id * 10 + 4
            )
        };
        let way = |id: i64, levels: Option<u32>| {
            let lv = levels
                .map(|l| format!(r#"<tag k="building:levels" v="{l}"/>"#))
                .unwrap_or_default();
            format!(
                r#"<way id="{id}"><nd ref="{a}"/><nd ref="{b}"/><nd ref="{c}"/><nd ref="{d}"/><nd ref="{a}"/>
<tag k="building" v="yes"/>{lv}</way>"#,
                a = id * 10 + 1,
                b = id * 10 + 2,
                c = id * 10 + 3,
                d = id * 10 + 4
            )
        };
        // podium levels (None: the default), tower present, tower listed first
        let osm = |podium: Option<u32>, tower: bool, tower_first: bool| {
            let mut s = String::from("<osm version=\"0.6\">");
            s += &ring(1, 38.3500, 38.3100, 38.3504, 38.3104);
            if tower {
                s += &ring(2, 38.3501, 38.3101, 38.3502, 38.31025);
            }
            let (p, t) = (way(1, podium), way(2, Some(20)));
            match (tower, tower_first) {
                (false, _) => s += &p,
                (true, false) => s = s + &p + &t,
                (true, true) => s = s + &t + &p,
            }
            s + "</osm>"
        };
        let opts = BuildOptions::default();
        let (_, alone) = build_from_osm(&osm(Some(4), false, false), &opts).unwrap();
        let (_, both) = build_from_osm(&osm(Some(4), true, false), &opts).unwrap();
        assert_eq!(both.towers_on_podiums, 1);
        // 16 storeys above the podium on four walls: over 100 more windows (none if blind)
        assert!(
            both.windows > alone.windows + 100,
            "{} vs {}",
            both.windows,
            alone.windows
        );
        // the order in the file does not matter
        let (s1, st1) = build_from_osm(&osm(Some(4), true, true), &opts).unwrap();
        let (s2, st2) = build_from_osm(&osm(Some(4), true, false), &opts).unwrap();
        assert_eq!((st1.windows, st1.towers_on_podiums), (st2.windows, 1));
        // every glass vertex height, in both orders: the tower's windows sit alike
        let glass_z = |sc: &Scene| {
            let mut v: Vec<i64> = sc
                .parts
                .iter()
                .filter(|p| p.name.starts_with("facade_glass"))
                .flat_map(|p| {
                    p.mesh
                        .positions
                        .iter()
                        .map(|q| (q[2] * 100.0).round() as i64)
                })
                .collect();
            v.sort_unstable();
            v
        };
        let (g1, g2) = (glass_z(&s1), glass_z(&s2));
        assert_eq!(g1, g2);
        // and the tower's glass reaches far above the 4-storey podium (12 m)
        assert!(
            g1.iter().filter(|&&z| z > 1300).count() > 400,
            "tower glass"
        );
        // a podium with no height in the map: the default storeys, in either order
        let (_, d1) = build_from_osm(&osm(None, true, true), &opts).unwrap();
        let (_, d2) = build_from_osm(&osm(None, true, false), &opts).unwrap();
        assert_eq!(d1.towers_on_podiums, 1);
        assert_eq!(d1.windows, d2.windows);
        // on a slope (ground rising 10 m per ~17.5 m east), the tower's lowest windows sit
        // on the podium's roof, whatever each building's own ground lift
        let mut rows = String::new();
        for _ in 0..12 {
            let row: Vec<String> = (0..12).map(|c| format!("{}", 100 + c * 10)).collect();
            rows.push_str(&row.join(" "));
            rows.push('\n');
        }
        let asc = format!(
            "ncols 12\nnrows 12\nxllcorner 38.3090\nyllcorner 38.3494\ncellsize 0.0002\n{rows}"
        );
        let slope = BuildOptions {
            terrain: Some(std::sync::Arc::new(
                terrain::Terrain::parse_asc(&asc).unwrap(),
            )),
            pcg: true,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(&osm(Some(4), true, false), &slope).unwrap();
        assert_eq!(st.towers_on_podiums, 1);
        let pcg = sc.pcg.as_ref().unwrap();
        let b = |w: i64| {
            pcg["buildings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["way"] == w)
                .unwrap()
                .clone()
        };
        let (pod, tow) = (b(1), b(2));
        let pod_top = pod["top_z"].as_f64().unwrap() as f32;
        assert!(tow["ground_z"].as_f64().unwrap() > pod["ground_z"].as_f64().unwrap() + 1.0);
        let fp: Vec<[f64; 2]> = tow["footprint"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
            .collect();
        let near_tower = |q: &[f32; 3]| {
            let (x, y) = (q[0] as f64, q[1] as f64);
            let (x0, x1) = fp
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
            let (y0, y1) = fp
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
            x > x0 - 1.0 && x < x1 + 1.0 && y > y0 - 1.0 && y < y1 + 1.0
        };
        let low = sc
            .parts
            .iter()
            .filter(|p| p.name.starts_with("facade_glass"))
            .flat_map(|p| p.mesh.positions.iter())
            .filter(|q| near_tower(q))
            .map(|q| q[2])
            .fold(f32::MAX, f32::min);
        assert!(
            low >= pod_top - 0.01 && low < pod_top + 3.0,
            "tower glass from {low}, podium roof at {pod_top}"
        );
        // with interiors on, the podium gets rooms and the tower none (its ground floor is
        // the podium's)
        let inside = BuildOptions {
            interiors: true,
            ..Default::default()
        };
        let (sc, _) = build_from_osm(&osm(Some(4), true, false), &inside).unwrap();
        let has = |w: &str| sc.parts.iter().any(|p| p.name.starts_with(w));
        assert!(has("interior_1_"), "the podium has rooms");
        assert!(!has("interior_2_"), "the tower has none");
    }

    #[test]
    fn a_car_park_gets_open_decks() {
        let osm = SAMPLE.replace(
            r#"<tag k="building" v="yes"/>"#,
            r#"<tag k="building" v="parking"/>"#,
        );
        let (scene, st) = build_from_osm(&osm, &BuildOptions::default()).unwrap();
        assert_eq!(st.styles.get("parking_garage"), Some(&1));
        let part = |n: &str| scene.parts.iter().find(|p| p.name.starts_with(n));
        let open = part("facade_openings").expect("dark openings");
        assert!(
            open.mesh.indices.len() >= 6 * 4 * 2,
            "an opening per bay and storey"
        );
        assert!(part("facade_glass").is_none(), "no glass on open decks");
        // and no flats inside it when interiors are on
        let inside = BuildOptions {
            interiors: true,
            ..Default::default()
        };
        let (scene, _) = build_from_osm(&osm, &inside).unwrap();
        assert!(!scene.parts.iter().any(|p| p.name.starts_with("interior_")));
    }

    #[test]
    fn wall_and_roof_materials_colour_the_building() {
        let osm = SAMPLE.replace(
            r#"<tag k="building" v="yes"/>"#,
            r#"<tag k="building" v="yes"/><tag k="building:material" v="brick"/><tag k="roof:material" v="copper"/><tag k="roof:shape" v="hipped"/>"#,
        );
        let (scene, _) = build_from_osm(&osm, &BuildOptions::default()).unwrap();
        let has = |kind: &str, c: [f32; 3]| {
            scene
                .parts
                .iter()
                .any(|p| p.name.starts_with(kind) && p.material.color == c)
        };
        assert!(has("walls", build::wall_material_colour("brick").unwrap()));
        assert!(has("roofs", build::roof_material_colour("copper").unwrap()));
        // a colour in the map wins over the material
        let both = osm.replace(
            r#"<tag k="building:material" v="brick"/>"#,
            r##"<tag k="building:material" v="brick"/><tag k="building:colour" v="#ffffff"/>"##,
        );
        let (scene, _) = build_from_osm(&both, &BuildOptions::default()).unwrap();
        assert!(!scene.parts.iter().any(|p| p.name.starts_with("walls")
            && p.material.color == build::wall_material_colour("brick").unwrap()));
        assert_eq!(build::wall_material_colour("plaster"), None);
        assert_eq!(
            build::roof_material_colour(" Slate"),
            build::roof_material_colour("slate")
        );
    }

    #[test]
    fn a_grandstand_by_a_pitch_gets_seating() {
        // the sample building as a grandstand, with a pitch just south of it
        let stand = SAMPLE.replace(
            r#"<tag k="building" v="yes"/><tag k="building:levels" v="4"/>"#,
            r#"<tag k="building" v="grandstand"/><tag k="height" v="6"/>"#,
        );
        let pitch = r#"<node id="91" lat="38.34985" lon="38.3100"/><node id="92" lat="38.34985" lon="38.3102"/>
<node id="93" lat="38.3496" lon="38.3102"/><node id="94" lat="38.3496" lon="38.3100"/>
<way id="90"><nd ref="91"/><nd ref="94"/><nd ref="93"/><nd ref="92"/><nd ref="91"/><tag k="leisure" v="pitch"/></way>
</osm>"#;
        let with_pitch = stand.replace("</osm>", pitch);
        let pcg = BuildOptions {
            pcg: true,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(&with_pitch, &pcg).unwrap();
        let b = &sc.pcg.as_ref().unwrap()["buildings"][0];
        assert_eq!(
            (b["style"].as_str(), b["roof"].as_str()),
            (Some("grandstand"), Some("grandstand"))
        );
        assert_eq!(st.grandstands, 1);
        assert_eq!(st.windows, 0, "seating, not a box with windows");
        assert_eq!(st.styles.get("grandstand"), Some(&1));
        assert_eq!(st.buildings, 1);
        assert_eq!(st.style_choices.len(), 1);
        // a stadium ground around the stand (and no pitch) gives it nothing to face
        let ground = pitch
            .replace(r#"lat="38.34985""#, r#"lat="38.3510""#)
            .replace(r#"lat="38.3496""#, r#"lat="38.3490""#)
            .replace(r#"lon="38.3100""#, r#"lon="38.3090""#)
            .replace(r#"lon="38.3102""#, r#"lon="38.3112""#)
            .replace(r#"v="pitch""#, r#"v="stadium""#);
        let (_, st) =
            build_from_osm(&stand.replace("</osm>", &ground), &BuildOptions::default()).unwrap();
        assert_eq!(st.grandstands, 0);
        // no pitch in the map: the usual box
        let (_, st) = build_from_osm(&stand, &BuildOptions::default()).unwrap();
        assert_eq!(st.grandstands, 0);
        // a stand mapped building=stadium beside the pitch: seating too
        let stadium_stand = with_pitch.replace(r#"v="grandstand""#, r#"v="stadium""#);
        let (_, st) = build_from_osm(&stadium_stand, &BuildOptions::default()).unwrap();
        assert_eq!(st.grandstands, 1);
        assert_eq!(st.windows, 0);
        // a building=stadium round the pitch (the pitch's middle inside it): not a stand, a box
        let bowl = stand
            .replace(r#"v="grandstand""#, r#"v="stadium""#)
            .replace(
                "</osm>",
                &pitch
                    .replace(r#"lat="38.34985""#, r#"lat="38.35005""#)
                    .replace(r#"lat="38.3496""#, r#"lat="38.35003""#),
            );
        let (_, st) = build_from_osm(&bowl, &BuildOptions::default()).unwrap();
        assert_eq!(st.grandstands, 0);
        // a full-size football pitch inside a running track (a road spans the area, so
        // nothing is cut): the track is red tartan under the pitch, the pitch gets lines
        // and goals
        let ground = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3490" lon="38.3090"/><node id="2" lat="38.3504" lon="38.3112"/>
<way id="5"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way>
<node id="11" lat="38.34935" lon="38.30955"/><node id="12" lat="38.34935" lon="38.31065"/>
<node id="13" lat="38.35005" lon="38.31065"/><node id="14" lat="38.35005" lon="38.30955"/>
<way id="10"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="leisure" v="track"/><tag k="sport" v="athletics"/></way>
<node id="21" lat="38.3494" lon="38.3095"/><node id="22" lat="38.3494" lon="38.3107"/>
<node id="23" lat="38.3500" lon="38.3107"/><node id="24" lat="38.3500" lon="38.3095"/>
<way id="20"><nd ref="21"/><nd ref="22"/><nd ref="23"/><nd ref="24"/><nd ref="21"/><tag k="leisure" v="pitch"/><tag k="sport" v="soccer"/></way>
</osm>"#;
        let (sc, _) = build_from_osm(ground, &BuildOptions::default()).unwrap();
        let low = |n: &str| {
            sc.parts
                .iter()
                .filter(|p| p.name.starts_with(n))
                .filter_map(|p| p.mesh.bounds())
                .map(|b| b.0[2])
                .fold(f32::MAX, f32::min)
        };
        assert!(
            sc.parts.iter().any(|p| p.name.starts_with("pitch_goals")),
            "goals"
        );
        assert!(
            low("ground_track") < low("ground_sport"),
            "track under the pitch"
        );
        assert!(
            low("pitch_lines") > low("ground_sport") && low("pitch_lines") < 1.0,
            "lines on the pitch"
        );
        let marked = |xml: &str| {
            let (sc, _) = build_from_osm(xml, &BuildOptions::default()).unwrap();
            sc.parts.iter().any(|p| p.name.starts_with("pitch_lines"))
        };
        // a pitch cut by the area (the road, and so the area, ends half way) is not marked
        let cut = ground.replace(
            r#"<node id="2" lat="38.3504" lon="38.3112"/>"#,
            r#"<node id="2" lat="38.3504" lon="38.3100"/>"#,
        );
        assert!(!marked(&cut), "a cut pitch gets no lines on its cut edge");
        // the same pitch mapped as a multipolygon relation is marked
        let rel = ground.replace(
            r#"<nd ref="21"/><tag k="leisure" v="pitch"/><tag k="sport" v="soccer"/></way>"#,
            r#"<nd ref="21"/></way>
<relation id="7"><member type="way" ref="20" role="outer"/><tag k="type" v="multipolygon"/><tag k="leisure" v="pitch"/><tag k="sport" v="soccer"/></relation>"#,
        );
        assert!(rel.contains("<relation"));
        assert!(marked(&rel), "a pitch mapped as a relation is marked");
        // a roofed stand: seating under a canopy at its full height
        let roofed = with_pitch.replace(
            r#"<tag k="height" v="6"/>"#,
            r#"<tag k="height" v="6"/><tag k="covered" v="yes"/>"#,
        );
        let (sc, st) = build_from_osm(&roofed, &BuildOptions::default()).unwrap();
        assert_eq!((st.grandstands, st.grandstands_roofed), (1, 1));
        let top = sc
            .parts
            .iter()
            .filter(|p| p.name.starts_with("grandstand"))
            .filter_map(|p| p.mesh.bounds())
            .map(|b| b.1[2])
            .fold(f32::MIN, f32::max);
        assert!((top - 6.3).abs() < 0.01, "{top}");
        // too low for a canopy: open seating, not counted as roofed
        let low_roofed = roofed.replace(r#"<tag k="height" v="6"/>"#, r#"<tag k="height" v="3"/>"#);
        let (_, st) = build_from_osm(&low_roofed, &BuildOptions::default()).unwrap();
        assert_eq!((st.grandstands, st.grandstands_roofed), (1, 0));
    }

    #[test]
    fn canopies_silos_and_tanks() {
        // a 30 x 12 m canopy 5 m high (its top: OSM's height), a silo node 20 m tall, a tank outline without a height
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3490" lon="38.3090"/><node id="2" lat="38.3504" lon="38.3112"/>
<way id="5"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way>
<node id="11" lat="38.3495" lon="38.3095"/><node id="12" lat="38.3495" lon="38.30985"/>
<node id="13" lat="38.34961" lon="38.30985"/><node id="14" lat="38.34961" lon="38.3095"/>
<way id="10"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="man_made" v="canopy"/><tag k="height" v="5"/></way>
<node id="20" lat="38.3500" lon="38.3105"><tag k="man_made" v="silo"/><tag k="height" v="20"/></node>
<node id="31" lat="38.3502" lon="38.3095"/><node id="32" lat="38.3502" lon="38.3097"/>
<node id="33" lat="38.35035" lon="38.3097"/><node id="34" lat="38.35035" lon="38.3095"/>
<way id="30"><nd ref="31"/><nd ref="32"/><nd ref="33"/><nd ref="34"/><nd ref="31"/><tag k="man_made" v="storage_tank"/></way>
</osm>"#;
        let (sc, _) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        let part = |n: &str| sc.parts.iter().find(|p| p.name.starts_with(n)).unwrap();
        let canopy = part("canopies").mesh.bounds().unwrap();
        assert!((canopy.1[2] - 5.0).abs() < 0.05, "slab top {:?}", canopy);
        assert!(canopy.0[2] < 0.1, "columns reach the ground");
        // the silo (20 m and a low cone) and the tank (10 m by default, as wide as drawn)
        let tanks = part("silos_tanks").mesh.bounds().unwrap();
        // a pool too small for a rim (about 2.6 x 2.2 m, under 6 m²) is still drawn, as plain
        // water
        let tiny = osm.replace(
            "</osm>",
            r#"<node id="41" lat="38.3497" lon="38.3102"/><node id="42" lat="38.3497" lon="38.31023"/>
<node id="43" lat="38.34972" lon="38.31023"/><node id="44" lat="38.34972" lon="38.3102"/>
<way id="40"><nd ref="41"/><nd ref="42"/><nd ref="43"/><nd ref="44"/><nd ref="41"/><tag k="leisure" v="swimming_pool"/></way>
</osm>"#,
        );
        let (sc2, _) = build_from_osm(&tiny, &BuildOptions::default()).unwrap();
        let water = sc2
            .parts
            .iter()
            .find(|p| p.name.starts_with("ground_pool"))
            .expect("small pool kept");
        assert_eq!(water.material.name, "pool_water");
        let lo = water.mesh.bounds().unwrap().0[2];
        assert!((lo - 0.05).abs() < 0.01, "on the ground: {lo}");
        assert!(
            !sc2.parts.iter().any(|p| p.name.starts_with("pool_rims")),
            "no rim on it"
        );
        assert!(tanks.1[2] > 20.0 && tanks.1[2] < 22.0, "{:?}", tanks);
    }

    #[test]
    fn zebra_crossings_on_marked_crossings() {
        // a 9 m secondary road with a marked crossing in the middle, an unmarked one, and a
        // marked crossing on a footway (not painted: no road for vehicles)
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3090"/>
<node id="2" lat="38.3500" lon="38.3100"><tag k="highway" v="crossing"/><tag k="crossing" v="marked"/></node>
<node id="3" lat="38.3500" lon="38.3105"><tag k="highway" v="crossing"/><tag k="crossing" v="unmarked"/></node>
<node id="4" lat="38.3500" lon="38.3110"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><tag k="highway" v="secondary"/></way>
<node id="5" lat="38.3495" lon="38.3095"/>
<node id="6" lat="38.3496" lon="38.3095"><tag k="highway" v="crossing"/><tag k="crossing" v="zebra"/></node>
<node id="7" lat="38.3497" lon="38.3095"/>
<way id="11"><nd ref="5"/><nd ref="6"/><nd ref="7"/><tag k="highway" v="footway"/></way>
</osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        assert_eq!(st.zebra_crossings, 1);
        let z = sc
            .parts
            .iter()
            .find(|p| p.name.starts_with("zebra_crossings"))
            .expect("painted");
        // 9 m road, 0.3 m kept clear at each side: 8 bars, each a quad
        assert_eq!(z.mesh.indices.len(), 8 * 6);
        let (lo, hi) = z.mesh.bounds().unwrap();
        // the bars run 3 m along the road (east-west here) and span under 9 m across it
        assert!((hi[0] - lo[0] - 3.0).abs() < 0.05);
        assert!(hi[1] - lo[1] < 8.5 && hi[1] - lo[1] > 7.0);
        assert!(z.mesh.normals.iter().all(|n| n[2] > 0.99), "facing up");
        // a road too narrow for a bar: nothing painted, nothing counted
        let narrow = osm.replace(
            r#"<tag k="highway" v="secondary"/>"#,
            r#"<tag k="highway" v="service"/><tag k="width" v="1.5"/>"#,
        );
        let (_, st) = build_from_osm(&narrow, &BuildOptions::default()).unwrap();
        assert_eq!(st.zebra_crossings, 0);
    }

    #[test]
    fn gates_barriers_blocks_and_containers() {
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3095"/>
<node id="2" lat="38.3500" lon="38.3100"><tag k="barrier" v="lift_gate"/></node>
<node id="3" lat="38.3500" lon="38.3105"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/></way>
<node id="4" lat="38.3502" lon="38.3095"/>
<node id="5" lat="38.3502" lon="38.3100"><tag k="barrier" v="gate"/></node>
<node id="6" lat="38.3502" lon="38.3105"/>
<way id="11"><nd ref="4"/><nd ref="5"/><nd ref="6"/><tag k="barrier" v="fence"/></way>
<node id="7" lat="38.34985" lon="38.3102"><tag k="barrier" v="block"/></node>
<node id="8" lat="38.34985" lon="38.3098"><tag k="amenity" v="waste_disposal"/></node>
</osm>"#;
        let (sc, _) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        let has = |n: &str| sc.parts.iter().any(|p| p.name.starts_with(n));
        assert!(has("barrier_arms") && has("barrier_blocks") && has("containers"));
        // the boom spans the 4 m service road across it (north-south here), at waist height
        let arm = sc
            .parts
            .iter()
            .find(|p| p.name.starts_with("barrier_arms"))
            .unwrap();
        let (lo, hi) = arm.mesh.bounds().unwrap();
        assert!(
            (hi[1] - lo[1] - 4.0).abs() < 0.2 && hi[0] - lo[0] < 0.5,
            "{lo:?} {hi:?}"
        );
        assert!((lo[2] - 0.85).abs() < 0.01);
        // the fence has an opening at the gate: two pieces, not one
        let fence = sc
            .parts
            .iter()
            .find(|p| p.name.starts_with("fences"))
            .unwrap();
        let near_gate = fence
            .mesh
            .positions
            .iter()
            .filter(|p| p[2] > 0.5 && p[0].abs() < 1.0 && p[1] > 15.0)
            .count();
        assert_eq!(near_gate, 0, "no fence across the gateway");
    }

    #[test]
    fn sidewalks_on_the_built_side_or_where_the_map_says() {
        // an east-west residential street with a row of houses on its north side only
        let mut osm = String::from(
            r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3000"/><node id="2" lat="38.3500" lon="38.3020"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way>"#,
        );
        for i in 0..6 {
            let lon = 38.3002 + 0.0003 * i as f64;
            let b = 100 + i * 10;
            osm += &format!(
                r#"<node id="{}" lat="38.35012" lon="{lon}"/><node id="{}" lat="38.35012" lon="{}"/>
<node id="{}" lat="38.35022" lon="{}"/><node id="{}" lat="38.35022" lon="{lon}"/>
<way id="{b}"><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/><tag k="building" v="house"/></way>"#,
                b + 1,
                b + 2,
                lon + 0.0002,
                b + 3,
                lon + 0.0002,
                b + 4,
                b + 1,
                b + 2,
                b + 3,
                b + 4,
                b + 1
            );
        }
        osm += "</osm>";
        let opts = BuildOptions {
            ground_cover: false,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(&osm, &opts).unwrap();
        assert!(st.sidewalk_km > 0.1, "{}", st.sidewalk_km);
        assert_eq!(st.sidewalk_km_mapped, 0.0);
        let road_y = build::Projection::new(st.centre[0], st.centre[1]).xy(38.35, 38.30)[1];
        let top = sc.parts.iter().find(|p| p.name == "sidewalks").unwrap();
        assert!(
            top.mesh.positions.iter().all(|p| p[1] as f64 > road_y),
            "only on the north (built) side"
        );
        // the map says both sides: both drawn, counted as mapped
        let both = osm.replace(
            r#"<tag k="highway" v="residential"/>"#,
            r#"<tag k="highway" v="residential"/><tag k="sidewalk" v="both"/>"#,
        );
        let (sc2, st2) = build_from_osm(&both, &opts).unwrap();
        assert!((st2.sidewalk_km_mapped - st2.sidewalk_km).abs() < 1e-9);
        let top2 = sc2.parts.iter().find(|p| p.name == "sidewalks").unwrap();
        assert!(top2.mesh.positions.iter().any(|p| (p[1] as f64) < road_y));
        // switched off
        let off = BuildOptions {
            sidewalks: false,
            ..opts
        };
        let (sc3, st3) = build_from_osm(&both, &off).unwrap();
        assert_eq!(st3.sidewalk_km, 0.0);
        assert!(sc3.parts.iter().all(|p| p.name != "sidewalks"));
    }

    #[test]
    fn platforms_stand_up_and_dug_channels_get_concrete_sides() {
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3100"/><node id="2" lat="38.3500" lon="38.3110"/>
<node id="3" lat="38.35005" lon="38.3110"/><node id="4" lat="38.35005" lon="38.3100"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
<tag k="railway" v="platform"/><tag k="train" v="yes"/><tag k="area" v="yes"/></way>
<node id="11" lat="38.3510" lon="38.3100"/><node id="12" lat="38.3510" lon="38.3110"/>
<node id="13" lat="38.35105" lon="38.3110"/><node id="14" lat="38.35105" lon="38.3100"/>
<way id="20"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/>
<tag k="railway" v="platform"/><tag k="subway" v="yes"/><tag k="tunnel" v="yes"/><tag k="layer" v="-2"/></way>
<node id="21" lat="38.3490" lon="38.3095"/><node id="22" lat="38.3490" lon="38.3115"/>
<way id="30"><nd ref="21"/><nd ref="22"/><tag k="waterway" v="canal"/></way>
<node id="31" lat="38.3485" lon="38.3095"/><node id="32" lat="38.3485" lon="38.3115"/>
<way id="40"><nd ref="31"/><nd ref="32"/><tag k="waterway" v="stream"/></way>
</osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        // the train platform only (the metro one is underground), 55 cm up
        assert_eq!(st.features.get("platforms"), Some(&1));
        let p = sc.parts.iter().find(|p| p.name == "platforms").unwrap();
        let top = p
            .mesh
            .positions
            .iter()
            .map(|q| q[2])
            .fold(f32::MIN, f32::max);
        assert!((top - 0.55).abs() < 0.01, "{top}");
        // the canal has sides, the stream none
        assert_eq!(st.features.get("lined channels"), Some(&1));
        let sides = sc.parts.iter().find(|p| p.name == "canal_sides").unwrap();
        let pr = build::Projection::new(st.centre[0], st.centre[1]);
        let (y_canal, y_stream) = (pr.xy(38.3490, 38.31)[1], pr.xy(38.3485, 38.31)[1]);
        // all along the canal (6 m wide: its sides 3-3.4 m either side), none at the stream
        assert!(!sides.mesh.positions.is_empty());
        for q in &sides.mesh.positions {
            assert!((q[1] as f64 - y_canal).abs() < 4.0, "{q:?}");
            assert!((q[1] as f64 - y_stream).abs() > 2.0, "{q:?}");
        }
    }

    #[test]
    fn turkish_blocks_of_flats_get_roof_heaters_unless_guessing_is_off() {
        // six 5-storey blocks of flats in Malatya, their roofs untagged (flat or hipped by
        // seed): the flat ones get heaters, on the roof
        let mut osm = String::from(r#"<?xml version="1.0"?><osm version="0.6">"#);
        for i in 0..6 {
            let lon = 38.3100 + 0.0005 * i as f64;
            let b = 100 + i * 10;
            osm += &format!(
                r#"<node id="{}" lat="38.3500" lon="{lon}"/><node id="{}" lat="38.3500" lon="{}"/>
<node id="{}" lat="38.3502" lon="{}"/><node id="{}" lat="38.3502" lon="{lon}"/>
<way id="{b}"><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/>
<tag k="building" v="apartments"/><tag k="building:levels" v="5"/></way>"#,
                b + 1,
                b + 2,
                lon + 0.0003,
                b + 3,
                lon + 0.0003,
                b + 4,
                b + 1,
                b + 2,
                b + 3,
                b + 4,
                b + 1
            );
        }
        osm += "</osm>";
        let (sc, st) = build_from_osm(&osm, &BuildOptions::default()).unwrap();
        let flat = st.roofs.get("flat").copied().unwrap_or(0);
        assert!(flat >= 1, "{:?}", st.roofs);
        // 26 x 22 m roofs: about eight heaters each
        assert!(
            st.rooftop[0] >= 4 * flat,
            "{:?} on {flat} flat roofs",
            st.rooftop
        );
        let glass = sc.parts.iter().find(|p| p.name == "rooftop_solar").unwrap();
        // 5 storeys: the roof is about 15 m up; the collectors sit on it
        assert!(glass
            .mesh
            .positions
            .iter()
            .all(|p| p[2] > 12.0 && p[2] < 19.0));
        let off = BuildOptions {
            guess_styles: false,
            ..Default::default()
        };
        let (sc2, st2) = build_from_osm(&osm, &off).unwrap();
        assert_eq!(st2.rooftop, [0, 0, 0]);
        assert!(sc2.parts.iter().all(|p| !p.name.starts_with("rooftop_")));
    }

    #[test]
    fn a_cafe_mapped_inside_a_block_gives_it_a_shop_front() {
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3100"/><node id="2" lat="38.3500" lon="38.3103"/>
<node id="3" lat="38.3502" lon="38.3103"/><node id="4" lat="38.3502" lon="38.3100"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="yes"/></way>
<node id="5" lat="38.3501" lon="38.3101"><tag k="amenity" v="cafe"/></node>
<node id="11" lat="38.3510" lon="38.3100"/><node id="12" lat="38.3510" lon="38.3103"/>
<node id="13" lat="38.3512" lon="38.3103"/><node id="14" lat="38.3512" lon="38.3100"/>
<way id="20"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="building" v="yes"/></way>
</osm>"#;
        let (_, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        let style = |w: i64| {
            st.style_choices
                .iter()
                .find(|(id, _)| *id == w)
                .map(|(_, c)| c.style.clone())
        };
        assert_eq!(style(10).as_deref(), Some("shop_apartment"));
        assert_ne!(style(20).as_deref(), Some("shop_apartment"));
        // a terraced neighbour sharing building 10's east wall, the cafe just inside that wall
        // inside 10 (about 0.9 m): the neighbour gets no shop front
        let terrace = osm
            .replace(r#"lat="38.3501" lon="38.3101""#, r#"lat="38.3501" lon="38.31029""#)
            .replace(
                "</osm>",
                r#"<node id="31" lat="38.3500" lon="38.3106"/><node id="32" lat="38.3502" lon="38.3106"/>
<way id="30"><nd ref="2"/><nd ref="31"/><nd ref="32"/><nd ref="3"/><nd ref="2"/><tag k="building" v="yes"/></way></osm>"#,
            );
        let (_, st) = build_from_osm(&terrace, &BuildOptions::default()).unwrap();
        let style = |w: i64| {
            st.style_choices
                .iter()
                .find(|(id, _)| *id == w)
                .map(|(_, c)| c.style.clone())
        };
        assert_eq!(style(10).as_deref(), Some("shop_apartment"));
        assert_ne!(style(30).as_deref(), Some("shop_apartment"));
    }

    #[test]
    fn power_lines_get_pylons_and_sagging_wires() {
        // three towers 200 m apart on a 154 kV line, and a road so the area is drawn
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3000"><tag k="power" v="tower"/></node>
<node id="2" lat="38.3500" lon="38.3023"><tag k="power" v="tower"/></node>
<node id="3" lat="38.3500" lon="38.3046"><tag k="power" v="tower"/></node>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="power" v="line"/><tag k="voltage" v="154000"/></way>
<node id="4" lat="38.3490" lon="38.2995"/><node id="5" lat="38.3510" lon="38.3050"/>
<way id="11"><nd ref="4"/><nd ref="5"/><tag k="highway" v="residential"/></way>
</osm>"#;
        let opts = BuildOptions {
            ground_cover: false,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(osm, &opts).unwrap();
        assert_eq!(st.features.get("power pylons"), Some(&3));
        assert_eq!(st.features.get("power line spans"), Some(&2));
        let pylons = sc.parts.iter().find(|p| p.name == "pylons").unwrap();
        let top = pylons
            .mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!((top - 30.0).abs() < 0.5, "154 kV: about 30 m, got {top}");
        // the wires are lowest mid-span: well below their ends
        let wires = sc.parts.iter().find(|p| p.name == "power_wires").unwrap();
        let pr = build::Projection::new(st.centre[0], st.centre[1]);
        let (x1, x2) = (pr.xy(38.35, 38.3)[0], pr.xy(38.35, 38.3023)[0]);
        let mid = (x1 + x2) / 2.0;
        let z_at = |x: f64| {
            wires
                .mesh
                .positions
                .iter()
                .filter(|p| (p[0] as f64 - x).abs() < 3.0)
                .map(|p| p[2])
                .fold(f32::MAX, f32::min)
        };
        assert!(
            z_at(x1 + 1.0) - z_at(mid) > 4.0,
            "{} {}",
            z_at(x1 + 1.0),
            z_at(mid)
        );
        assert!(z_at(mid) > 10.0, "and still well above the ground");
    }

    #[test]
    fn cemeteries_get_headstones_but_not_on_their_paths() {
        // a 60 x 45 m cemetery with a footway through its middle (east-west)
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3100"/><node id="2" lat="38.3500" lon="38.3107"/>
<node id="3" lat="38.3504" lon="38.3107"/><node id="4" lat="38.3504" lon="38.3100"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="landuse" v="cemetery"/></way>
<node id="5" lat="38.3502" lon="38.3098"/><node id="6" lat="38.3502" lon="38.3109"/>
<way id="11"><nd ref="5"/><nd ref="6"/><tag k="highway" v="footway"/></way>
</osm>"#;
        let opts = BuildOptions {
            ground_cover: false,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(osm, &opts).unwrap();
        let n = st.features.get("headstones").copied().unwrap_or(0);
        assert!(n > 300 && n < 1000, "{n}");
        let stones = sc.parts.iter().find(|p| p.name == "headstones").unwrap();
        assert_eq!(stones.material.name, "grave_stone");
        let y = build::Projection::new(st.centre[0], st.centre[1]).xy(38.3502, 38.31)[1];
        assert!(
            stones
                .mesh
                .positions
                .iter()
                .all(|p| (p[1] as f64 - y).abs() > 1.2),
            "no stone on the footway"
        );
        // a primary road 6 m north of the plot (its carriageway and sidewalk reach into it):
        // no stone within 9 m of its middle
        let road = osm.replace(
            "</osm>",
            r#"<node id="7" lat="38.35045" lon="38.3095"/><node id="8" lat="38.35045" lon="38.3112"/>
<way id="12"><nd ref="7"/><nd ref="8"/><tag k="highway" v="primary"/></way></osm>"#,
        );
        let (sc2, st2) = build_from_osm(&road, &opts).unwrap();
        let stones = sc2.parts.iter().find(|p| p.name == "headstones").unwrap();
        let yr = build::Projection::new(st2.centre[0], st2.centre[1]).xy(38.35045, 38.31)[1];
        assert!(stones
            .mesh
            .positions
            .iter()
            .all(|p| (yr - p[1] as f64) > 9.0));
        // a 30 m wide boulevard whose middle runs 13 m off the plot still reaches into it
        let wide = osm.replace(
            "</osm>",
            r#"<node id="7" lat="38.35052" lon="38.3095"/><node id="8" lat="38.35052" lon="38.3112"/>
<way id="12"><nd ref="7"/><nd ref="8"/><tag k="highway" v="primary"/><tag k="width" v="30"/></way></osm>"#,
        );
        let (sc4, st4) = build_from_osm(&wide, &opts).unwrap();
        let stones = sc4.parts.iter().find(|p| p.name == "headstones").unwrap();
        let yw = build::Projection::new(st4.centre[0], st4.centre[1]).xy(38.35052, 38.31)[1];
        assert!(stones
            .mesh
            .positions
            .iter()
            .all(|p| (yw - p[1] as f64) > 18.0));
        // a chapel in the cemetery: no stone inside it or against its walls
        let chapel = osm.replace(
            "</osm>",
            r#"<node id="21" lat="38.35026" lon="38.31010"/><node id="22" lat="38.35026" lon="38.31025"/>
<node id="23" lat="38.35036" lon="38.31025"/><node id="24" lat="38.35036" lon="38.31010"/>
<way id="20"><nd ref="21"/><nd ref="22"/><nd ref="23"/><nd ref="24"/><nd ref="21"/><tag k="building" v="chapel"/></way></osm>"#,
        );
        let (sc3, st3) = build_from_osm(&chapel, &opts).unwrap();
        let pr = build::Projection::new(st3.centre[0], st3.centre[1]);
        let (lo, hi) = (pr.xy(38.35026, 38.31010), pr.xy(38.35036, 38.31025));
        let stones = sc3.parts.iter().find(|p| p.name == "headstones").unwrap();
        assert!(stones.mesh.positions.iter().all(|p| {
            let (x, y) = (p[0] as f64, p[1] as f64);
            !(x > lo[0] - 0.3 && x < hi[0] + 0.3 && y > lo[1] - 0.3 && y < hi[1] + 0.3)
        }));
    }

    #[test]
    fn farmed_land_gets_rows_and_small_orchards_their_trees() {
        let sq = |id: i64, lat: f64, lon: f64, d: f64, tag: &str| {
            format!(
                r#"<node id="{a}" lat="{lat}" lon="{lon}"/><node id="{b}" lat="{lat}" lon="{lon2}"/>
<node id="{c}" lat="{lat2}" lon="{lon2}"/><node id="{e}" lat="{lat2}" lon="{lon}"/>
<way id="{id}"><nd ref="{a}"/><nd ref="{b}"/><nd ref="{c}"/><nd ref="{e}"/><nd ref="{a}"/>{tag}</way>"#,
                a = id * 10 + 1,
                b = id * 10 + 2,
                c = id * 10 + 3,
                e = id * 10 + 4,
                lon2 = lon + d * 1.5,
                lat2 = lat + d,
            )
        };
        let osm = format!(
            r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3480" lon="38.3080"/><node id="2" lat="38.3530" lon="38.3160"/>
<way id="5"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way>
{}{}{}{}</osm>"#,
            sq(
                100,
                38.3490,
                38.3090,
                0.0004,
                r#"<tag k="landuse" v="orchard"/>"#
            ),
            sq(
                101,
                38.3500,
                38.3110,
                0.0015,
                r#"<tag k="landuse" v="orchard"/>"#
            ),
            sq(
                102,
                38.3480,
                38.3130,
                0.0005,
                r#"<tag k="landuse" v="vineyard"/>"#
            ),
            sq(
                103,
                38.3515,
                38.3090,
                0.0005,
                r#"<tag k="landuse" v="farmland"/>"#
            ),
        );
        let opts = BuildOptions {
            ground_cover: false,
            sidewalks: false,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(&osm, &opts).unwrap();
        for part in [
            "ground_orchard",
            "orchard_rows",
            "vine_rows",
            "furrows",
            "ground_farmland",
        ] {
            assert!(sc.parts.iter().any(|p| p.name == part), "{part}");
        }
        // the small orchard (about 50 x 45 m) gets its trees, the big one (200 x 165 m) only
        // rows; no other trees on this map
        assert!(st.trees > 40 && st.trees <= 600, "{}", st.trees);
        assert_eq!(
            st.features
                .get("orchards too big for single trees (rows only)"),
            Some(&1)
        );
    }

    #[test]
    fn the_sea_lies_on_the_right_of_the_coastline() {
        // coastline running east along lat 38.3500 (land north, sea south), and a footway
        // running out from the land onto a pier (the level's ground follows what is drawn)
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<bounds minlat="38.3480" minlon="38.3080" maxlat="38.3520" maxlon="38.3120"/>
<node id="1" lat="38.3500" lon="38.2000"/><node id="2" lat="38.3500" lon="38.4000"/>
<way id="1"><nd ref="1"/><nd ref="2"/><tag k="natural" v="coastline"/></way>
<node id="3" lat="38.3515" lon="38.3100"/><node id="4" lat="38.3485" lon="38.3100"/>
<way id="2"><nd ref="3"/><nd ref="4"/><tag k="highway" v="footway"/></way>
</osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        let sea = sc.parts.iter().find(|p| p.name == "ground_sea").unwrap();
        assert_eq!(sea.material.name, "water");
        let y = build::Projection::new(st.centre[0], st.centre[1]).xy(38.35, 38.31)[1];
        assert!(sea.mesh.positions.iter().all(|p| (p[1] as f64) <= y + 0.01));
        // about half the level is sea
        let g = sc.parts.iter().find(|p| p.name == "ground").unwrap();
        let (lo, hi) = g.mesh.bounds().unwrap();
        let total = ((hi[0] - lo[0]) * (hi[1] - lo[1])) as f64;
        assert!(
            (st.sea_m2 / total - 0.5).abs() < 0.05,
            "{}",
            st.sea_m2 / total
        );
        // no grass patches out at sea
        for p in sc
            .parts
            .iter()
            .filter(|p| p.name.starts_with("ground_grass"))
        {
            assert!(p.mesh.positions.iter().all(|q| (q[1] as f64) > y - 0.5));
        }
    }

    #[test]
    fn a_file_keeps_to_its_bounds_unless_asked() {
        // a 400 m area with a house, and a ferry-like footway running 20 km off to the west
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<bounds minlat="38.3480" minlon="38.3080" maxlat="38.3520" maxlon="38.3120"/>
<node id="1" lat="38.3490" lon="38.3090"/><node id="2" lat="38.3490" lon="38.3110"/>
<node id="3" lat="38.3490" lon="38.0800"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way>
<way id="11"><nd ref="1"/><nd ref="3"/><tag k="highway" v="footway"/></way>
<node id="21" lat="38.3500" lon="38.3095"/><node id="22" lat="38.3500" lon="38.3097"/>
<node id="23" lat="38.3502" lon="38.3097"/><node id="24" lat="38.3502" lon="38.3095"/>
<way id="20"><nd ref="21"/><nd ref="22"/><nd ref="23"/><nd ref="24"/><nd ref="21"/><tag k="building" v="house"/></way>
</osm>"#;
        let width = |sc: &Scene| {
            let g = sc.parts.iter().find(|p| p.name == "ground").unwrap();
            let (lo, hi) = g.mesh.bounds().unwrap();
            hi[0] - lo[0]
        };
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        assert!(st.clipped_to_bounds);
        // centred on the bounds, not pulled west by the far node
        assert!((st.centre[0] - 38.35).abs() < 1e-9 && (st.centre[1] - 38.31).abs() < 1e-9);
        assert!(width(&sc) < 600.0, "{}", width(&sc));
        let whole = BuildOptions {
            whole_file: true,
            ..Default::default()
        };
        let (sc2, st2) = build_from_osm(osm, &whole).unwrap();
        assert!(!st2.clipped_to_bounds);
        assert!(width(&sc2) > 15_000.0, "{}", width(&sc2));
    }

    #[test]
    fn roads_get_round_joints_where_they_bend_or_meet() {
        // an L-shaped road (one bend) and a second road ending on its far end
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3000"/><node id="2" lat="38.3500" lon="38.3020"/>
<node id="3" lat="38.3515" lon="38.3020"/><node id="4" lat="38.3515" lon="38.3040"/>
<node id="5" lat="38.3490" lon="38.3000"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="residential"/></way>
<way id="11"><nd ref="3"/><nd ref="4"/><tag k="highway" v="residential"/></way>
<way id="12"><nd ref="5"/><nd ref="1"/><tag k="highway" v="residential"/></way>
</osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        // the bend at 2, the joint at 3 (once from each way), the joint at 1 (twice); none at
        // the free ends 4 and 5
        assert_eq!(st.road_joints, 5);
        let road = sc.parts.iter().find(|p| p.name == "roads").unwrap();
        let p2 = build::Projection::new(st.centre[0], st.centre[1]).xy(38.3500, 38.3020);
        // the outside corner of the bend (south-east of node 2) is covered: a vertex of the
        // joint lies there, a little beyond the ribbons' square ends
        let r = 3.0;
        assert!(road.mesh.positions.iter().any(|q| {
            let (dx, dy) = (q[0] as f64 - p2[0], q[1] as f64 - p2[1]);
            dx > 0.5 && dy < -0.5 && (dx.hypot(dy) - r).abs() < 0.05
        }));
    }

    #[test]
    fn what_meets_at_a_junction_never_shares_a_height() {
        // an avenue with a marked crossing, met by a street or path of every other surface
        let mut osm = String::from(
            r#"<osm version="0.6"><node id="1" lat="38.3500" lon="38.3000"/>
<node id="2" lat="38.3500" lon="38.3040"/><node id="3" lat="38.3500" lon="38.3010">
<tag k="highway" v="crossing"/><tag k="crossing" v="zebra"/></node>"#,
        );
        for i in 0..9 {
            let lon = 38.3015 + 0.0002 * i as f64;
            osm += &format!(
                r#"<node id="{}" lat="38.3500" lon="{lon}"/><node id="{}" lat="38.3505" lon="{lon}"/>"#,
                10 + i,
                30 + i
            );
        }
        osm += r#"<way id="1"><nd ref="1"/><nd ref="3"/>"#;
        for i in 0..9 {
            osm += &format!(r#"<nd ref="{}"/>"#, 10 + i);
        }
        osm += r#"<nd ref="2"/><tag k="highway" v="primary"/>
<tag k="lanes" v="2"/><tag k="surface" v="asphalt"/><tag k="sidewalk" v="both"/></way>"#;
        for (i, (hw, surface)) in [
            ("footway", "asphalt"),
            ("service", "concrete"),
            ("footway", "paving_stones"),
            ("residential", "sett"),
            ("track", "dirt"),
            ("track", "gravel"),
            ("footway", "wood"),
            ("footway", "metal"),
            ("residential", "asphalt"),
        ]
        .iter()
        .enumerate()
        {
            osm += &format!(
                r#"<way id="{}"><nd ref="{}"/><nd ref="{}"/><tag k="highway" v="{hw}"/><tag k="surface" v="{surface}"/></way>"#,
                50 + i,
                10 + i,
                30 + i
            );
        }
        osm += "</osm>";
        let (sc, st) = build_from_osm(&osm, &BuildOptions::default()).unwrap();
        // each of them ends on the avenue: its round joint lies in the avenue's surface
        assert_eq!(st.road_joints, 9);
        let height = |name: &str| {
            let part = sc.parts.iter().find(|p| p.name == name);
            let z = part.unwrap_or_else(|| panic!("no {name}")).mesh.bounds();
            let (lo, hi) = z.unwrap();
            assert!(hi[2] - lo[2] < 1e-4, "{name} is not flat");
            hi[2]
        };
        // from the bottom up, and those of a town about 1 cm apart
        let order = [
            "roads_unpaved",
            "roads_gravel",
            "roads_footway",
            "roads_wood",
            "roads_concrete",
            "roads_metal",
            "roads_paving",
            "roads_sett",
            "roads",
            "road_gutters",
            "lane_markings",
            "zebra_crossings",
        ];
        for w in order.windows(2) {
            let (a, b) = (height(w[0]), height(w[1]));
            assert!(b - a > 0.0045, "{} {a}, {} {b}", w[0], w[1]);
        }
        for w in [
            "roads_footway",
            "roads_concrete",
            "roads_paving",
            "roads",
            "road_gutters",
            "lane_markings",
            "zebra_crossings",
        ]
        .windows(2)
        {
            assert!(height(w[1]) - height(w[0]) > 0.0095, "{w:?}");
        }
        // and over whatever covers the ground
        for p in sc.parts.iter().filter(|p| p.name.starts_with("ground_")) {
            let top = p.mesh.bounds().unwrap().1[2];
            assert!(
                top < height("roads_unpaved") || top > 0.2,
                "{} {top}",
                p.name
            );
        }
    }

    #[test]
    fn a_dirt_road_has_a_kerb_but_no_gutter() {
        let has = |surface: &str, name: &str| {
            let osm = format!(
                r#"<osm version="0.6"><node id="1" lat="38.35" lon="38.30"/>
<node id="2" lat="38.35" lon="38.302"/><way id="1"><nd ref="1"/><nd ref="2"/>
<tag k="highway" v="residential"/><tag k="sidewalk" v="both"/><tag k="surface" v="{surface}"/>
</way></osm>"#
            );
            let (sc, _) = build_from_osm(&osm, &BuildOptions::default()).unwrap();
            sc.parts
                .iter()
                .any(|p| p.name == name && p.mesh.tri_count() > 0)
        };
        assert!(has("asphalt", "road_gutters") && has("sett", "road_gutters"));
        for s in ["dirt", "gravel"] {
            assert!(has(s, "sidewalk_kerbs") && !has(s, "road_gutters"), "{s}");
        }
    }

    #[test]
    fn roads_are_paved_as_the_map_says_or_by_their_type() {
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3000"/><node id="2" lat="38.3500" lon="38.3020"/>
<node id="3" lat="38.3510" lon="38.3000"/><node id="4" lat="38.3510" lon="38.3020"/>
<node id="5" lat="38.3520" lon="38.3000"/><node id="6" lat="38.3520" lon="38.3020"/>
<node id="7" lat="38.3530" lon="38.3000"/><node id="8" lat="38.3530" lon="38.3020"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/></way>
<way id="11"><nd ref="3"/><nd ref="4"/><tag k="highway" v="pedestrian"/></way>
<way id="12"><nd ref="5"/><nd ref="6"/><tag k="highway" v="residential"/><tag k="surface" v="sett"/></way>
<way id="13"><nd ref="7"/><nd ref="8"/><tag k="highway" v="track"/></way>
</osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        let mat = |n: &str| {
            sc.parts
                .iter()
                .find(|p| p.name == n)
                .map(|p| p.material.name.clone())
        };
        assert_eq!(mat("roads").as_deref(), Some("asphalt"));
        assert_eq!(mat("roads_paving").as_deref(), Some("paving"));
        assert_eq!(mat("roads_sett").as_deref(), Some("cobblestone"));
        assert_eq!(mat("roads_unpaved").as_deref(), Some("dirt"));
        assert_eq!(st.road_surfaces.get("paving"), Some(&1));
        assert!(!st.road_surfaces.contains_key("asphalt"));
        // a track the map calls paved is not bare earth
        let paved = osm.replace(
            r#"<tag k="highway" v="track"/>"#,
            r#"<tag k="highway" v="track"/><tag k="surface" v="paved"/>"#,
        );
        let (sc2, _) = build_from_osm(&paved, &BuildOptions::default()).unwrap();
        assert!(sc2.parts.iter().all(|p| p.name != "roads_unpaved"));
    }

    #[test]
    fn lane_lines_on_main_roads_stop_at_junctions() {
        // a primary road crossed by a secondary at node 3; a residential street off node 2
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3500" lon="38.3000"/><node id="3" lat="38.3500" lon="38.3020"/>
<node id="2" lat="38.3500" lon="38.3040"/>
<node id="4" lat="38.3490" lon="38.3020"/><node id="5" lat="38.3510" lon="38.3020"/>
<node id="6" lat="38.3520" lon="38.3040"/>
<way id="10"><nd ref="1"/><nd ref="3"/><nd ref="2"/><tag k="highway" v="primary"/></way>
<way id="11"><nd ref="4"/><nd ref="3"/><nd ref="5"/><tag k="highway" v="secondary"/></way>
<way id="12"><nd ref="2"/><nd ref="6"/><tag k="highway" v="residential"/></way>
</osm>"#;
        let opts = BuildOptions {
            ground_cover: false,
            ..Default::default()
        };
        let (sc, st) = build_from_osm(osm, &opts).unwrap();
        assert!(st.lane_marking_km > 0.1, "{}", st.lane_marking_km);
        // none of these roads has lanes on the map: all of it is by class
        assert_eq!(st.lane_marking_km_mapped, 0.0);
        let off = BuildOptions {
            lane_markings: false,
            ground_cover: false,
            ..Default::default()
        };
        let (sc_off, st_off) = build_from_osm(osm, &off).unwrap();
        assert_eq!(st_off.lane_marking_km, 0.0);
        assert!(sc_off.parts.iter().all(|p| p.name != "lane_markings"));
        let lanes = sc.parts.iter().find(|p| p.name == "lane_markings").unwrap();
        // the junction at node 3: no paint within 6 m of it on either road (the cut is the
        // widest road's half width, 5.5 m, plus 1.5 m)
        let p3 = {
            let proj = build::Projection::new(st.centre[0], st.centre[1]);
            proj.xy(38.3500, 38.3020)
        };
        for q in &lanes.mesh.positions {
            let d = (q[0] as f64 - p3[0]).hypot(q[1] as f64 - p3[1]);
            assert!(d > 6.0, "paint {d:.1} m from the junction");
        }
        // the residential street (north from node 2) is not marked: no paint north of the
        // primary's edge near node 2 (the secondary crosses about 174 m further west)
        let p2 = build::Projection::new(st.centre[0], st.centre[1]).xy(38.3500, 38.3040);
        for q in &lanes.mesh.positions {
            let north = q[1] as f64 > p2[1] + 6.0;
            assert!(
                !(north && (q[0] as f64 - p2[0]).abs() < 20.0),
                "paint on the residential at {q:?}"
            );
        }
    }

    #[test]
    fn ground_cover_grows_on_open_ground_only() {
        // a road through a 300 m area, flat (no terrain): only noise places the patches
        let osm = r#"<?xml version="1.0"?><osm version="0.6">
<node id="1" lat="38.3487" lon="38.3083"/><node id="2" lat="38.3513" lon="38.3117"/>
<way id="5"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/></way>
</osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        let gc = st.ground_cover;
        assert!(gc.grass + gc.dry_grass > 5000, "{gc:?}");
        assert_eq!(gc.rock, 0, "no rock without terrain");
        // no patch vertex on the road (11 m wide primary): every one at least ~5 m from its
        // centre line
        let road = sc.parts.iter().find(|p| p.name == "roads").unwrap();
        let (lo, hi) = road.mesh.bounds().unwrap();
        let (a, b) = ([lo[0], lo[1]], [hi[0], hi[1]]);
        let d = |p: [f32; 3]| {
            let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
            ((p[0] - a[0]) * uy - (p[1] - a[1]) * ux).abs() / (ux * ux + uy * uy).sqrt()
        };
        for part in sc
            .parts
            .iter()
            .filter(|p| p.name.starts_with("ground_grass"))
        {
            // (past the road's ends the ground is open)
            for p in part
                .mesh
                .positions
                .iter()
                .filter(|p| p[0].abs() < hi[0] - 8.0)
            {
                assert!(d(*p) > 4.0, "grass on the road at {p:?}");
            }
        }
        // the covers do not overlap: no middle of a piece of one lies inside the other
        let tris = |name: &str| -> Vec<[[f32; 2]; 3]> {
            sc.parts
                .iter()
                .filter(|p| p.name == name)
                .flat_map(|p| {
                    p.mesh.indices.chunks(3).map(|t| {
                        [0, 1, 2].map(|k| {
                            let q = p.mesh.positions[t[k] as usize];
                            [q[0], q[1]]
                        })
                    })
                })
                .collect()
        };
        let (grass, dry) = (tris("ground_grass"), tris("ground_dry_grass"));
        for t in grass.iter().step_by(7) {
            let c = [0, 1].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
            let side = |a: [f32; 2], b: [f32; 2]| {
                (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
            };
            assert!(
                !dry.iter()
                    .any(|d| (0..3).all(|k| side(d[k], d[(k + 1) % 3]) > 1e-3)),
                "grass on dry grass at {c:?}"
            );
        }
        // patches do not hang on the scene's edge: the same spot, far from a building added
        // at the edge, keeps its patch
        let more = osm.replace(
            "</osm>",
            r#"<node id="11" lat="38.3480" lon="38.3076"/><node id="12" lat="38.3480" lon="38.3078"/>
<node id="13" lat="38.3482" lon="38.3078"/><node id="14" lat="38.3482" lon="38.3076"/>
<way id="6"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="building" v="yes"/></way>
</osm>"#,
        );
        // both on the same fixed origin (a level's local frame is otherwise centred on its data)
        let fixed = BuildOptions {
            origin: Some(([38.35, 38.31], None)),
            ..Default::default()
        };
        let (sc1, _) = build_from_osm(osm, &fixed).unwrap();
        let (sc2, _) = build_from_osm(&more, &fixed).unwrap();
        let corners = |sc: &Scene| -> std::collections::BTreeSet<[i64; 2]> {
            sc.parts
                .iter()
                .filter(|p| p.name == "ground_grass")
                .flat_map(|p| p.mesh.positions.iter())
                .map(|q| [(q[0] * 10.0) as i64, (q[1] * 10.0) as i64])
                .collect()
        };
        let (a, b) = (corners(&sc1), corners(&sc2));
        let kept = a.intersection(&b).count();
        assert!(
            kept * 10 >= a.len() * 8,
            "{kept} of {} corners kept",
            a.len()
        );
        // switched off: none
        let off = BuildOptions {
            ground_cover: false,
            ..Default::default()
        };
        let (_, st) = build_from_osm(osm, &off).unwrap();
        assert_eq!(st.ground_cover, Default::default());
    }

    #[test]
    fn terrain_lifts_and_drapes() {
        // ground rises 10 m per 0.0002 deg of longitude (~17.5 m): a steep slope rising east
        let mut rows = String::new();
        for _ in 0..12 {
            let row: Vec<String> = (0..12).map(|c| format!("{}", 100 + c * 10)).collect();
            rows.push_str(&row.join(" "));
            rows.push('\n');
        }
        let asc = format!(
            "ncols 12\nnrows 12\nxllcorner 38.3090\nyllcorner 38.3494\ncellsize 0.0002\n{rows}"
        );
        let t = terrain::Terrain::parse_asc(&asc).unwrap();
        let opts = BuildOptions {
            terrain: Some(std::sync::Arc::new(t)),
            ..Default::default()
        };
        let (scene, st) = build_from_osm(SAMPLE, &opts).unwrap();
        assert!(st.terrain_base.is_some());
        assert!(st.terrain_relief > 50.0, "relief {}", st.terrain_relief);
        assert_eq!(st.buildings_on_slope, 1);
        // the building's lowest wall vertex sits on the ground at its lowest (west) corner
        let walls = scene
            .parts
            .iter()
            .find(|p| p.name.starts_with("walls"))
            .unwrap();
        let zmin = walls
            .mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MAX, f32::min);
        let [x, _] = build::Projection::new(st.centre[0], st.centre[1]).xy(38.3500, 38.3100);
        let expect = (x * 10.0 / (0.0002 * 111_195.0 * 38.35f64.to_radians().cos())) as f32;
        assert!((zmin - expect).abs() < 1.5, "zmin {zmin} expect {expect}");
        // the road follows the slope: its two ends differ by many metres
        let road = scene.parts.iter().find(|p| p.name == "roads").unwrap();
        let (lo, hi) = road
            .mesh
            .positions
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[2]), b.max(p[2])));
        assert!(hi - lo > 10.0);
    }

    #[test]
    fn parts_of_a_mosque_get_mosque_facades() {
        // a mosque outline drawn by two parts (prayer hall and courtyard), no tags on the parts
        let osm = r#"<osm version="0.6">
  <node id="1" lat="38.3500" lon="38.3100"/><node id="2" lat="38.3500" lon="38.3104"/>
  <node id="3" lat="38.3504" lon="38.3104"/><node id="4" lat="38.3504" lon="38.3100"/>
  <node id="5" lat="38.3502" lon="38.3100"/><node id="6" lat="38.3502" lon="38.3104"/>
  <way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
    <tag k="building" v="mosque"/><tag k="amenity" v="place_of_worship"/></way>
  <way id="11"><nd ref="1"/><nd ref="2"/><nd ref="6"/><nd ref="5"/><nd ref="1"/>
    <tag k="building:part" v="yes"/><tag k="building:levels" v="4"/></way>
  <way id="12"><nd ref="5"/><nd ref="6"/><nd ref="3"/><nd ref="4"/><nd ref="5"/>
    <tag k="building:part" v="yes"/><tag k="building:levels" v="4"/></way>
</osm>"#;
        let (_, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        assert_eq!(st.building_parts, 2);
        assert_eq!(st.balconies, 0, "{st:?}");
        assert_eq!(st.shop_windows, 0);
        assert!(st.windows > 0);
    }

    #[test]
    fn pcg_data_describes_the_level() {
        let opts = BuildOptions {
            pcg: true,
            ..Default::default()
        };
        let (scene, _) = build_from_osm(SAMPLE, &opts).unwrap();
        let p = scene.pcg.expect("pcg data");
        let b = &p["buildings"][0];
        assert!(b["footprint"].as_array().unwrap().len() >= 4);
        assert!(b["top_z"].as_f64().unwrap() > b["ground_z"].as_f64().unwrap());
        assert!(b["style"].is_string());
        assert!(
            p["roads"].as_array().is_some_and(|r| !r.is_empty()) || p["roads"].as_array().is_some()
        );
        let (plain, _) = build_from_osm(SAMPLE, &BuildOptions::default()).unwrap();
        assert!(plain.pcg.is_none());
    }

    #[test]
    fn builds_sample() {
        let (scene, st) = build_from_osm(SAMPLE, &BuildOptions::default()).unwrap();
        assert_eq!(st.buildings, 1);
        assert_eq!(st.heights_from_levels, 1);
        assert_eq!(st.roads, 1);
        assert_eq!(st.trees, 1);
        // 4 levels x 3 m = 12 m of walls (a tree may stand taller).
        let top = scene
            .parts
            .iter()
            .filter(|p| p.name.starts_with("walls"))
            .filter_map(|p| p.mesh.bounds())
            .map(|b| b.1[2])
            .fold(f32::MIN, f32::max);
        // a block of four storeys carries a 2.7 m stairwell head on its flat roof
        assert!(
            (top - 14.7).abs() < 0.01,
            "height {top} (scene {:?})",
            st.size_m
        );
        let glb = glb::write(&scene);
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(
            u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
            glb.len()
        );
    }

    const PARTS_AND_COURTYARD: &str = r#"<?xml version="1.0"?>
<osm version="0.6">
  <node id="1" lat="38.0000" lon="38.0000"/><node id="2" lat="38.0000" lon="38.0004"/>
  <node id="3" lat="38.0004" lon="38.0004"/><node id="4" lat="38.0004" lon="38.0000"/>
  <node id="5" lat="38.0001" lon="38.0001"/><node id="6" lat="38.0001" lon="38.0003"/>
  <node id="7" lat="38.0003" lon="38.0003"/><node id="8" lat="38.0003" lon="38.0001"/>
  <node id="11" lat="38.0010" lon="38.0000"/><node id="12" lat="38.0010" lon="38.0002"/>
  <node id="13" lat="38.0012" lon="38.0002"/><node id="14" lat="38.0012" lon="38.0000"/>
  <way id="100"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/></way>
  <way id="101"><nd ref="5"/><nd ref="6"/><nd ref="7"/><nd ref="8"/><nd ref="5"/></way>
  <relation id="1"><member type="way" ref="100" role="outer"/><member type="way" ref="101" role="inner"/>
    <tag k="type" v="multipolygon"/><tag k="building" v="yes"/><tag k="building:levels" v="2"/></relation>
  <way id="200"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/>
    <tag k="building" v="mosque"/><tag k="height" v="20"/></way>
  <way id="201"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/>
    <tag k="building:part" v="yes"/><tag k="height" v="12"/><tag k="roof:shape" v="dome"/><tag k="roof:height" v="5"/></way>
</osm>"#;

    #[test]
    fn slim_round_parts_of_a_mosque_are_minarets() {
        let mut nodes = String::new();
        let mut ways = String::new();
        for (k, (la, lo)) in [(38.0001, 38.0001), (38.0001, 38.0009)].iter().enumerate() {
            let mut refs = String::new();
            for n in 0..=12 {
                let (s, c) = (n as f64 * std::f64::consts::TAU / 12.0).sin_cos();
                let id = 20 + 20 * k + n % 12;
                if n < 12 {
                    let (la, lo) = (la + 2.7e-5 * s, lo + 3.4e-5 * c);
                    nodes += &format!(r#"<node id="{id}" lat="{la}" lon="{lo}"/>"#);
                }
                refs += &format!(r#"<nd ref="{id}"/>"#);
            }
            ways += &format!(
                r#"<way id="{}">{refs}<tag k="building:part" v="yes"/></way>"#,
                200 + k
            );
        }
        let osm = format!(
            r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
            <node id="2" lat="38.0" lon="38.001"/><node id="3" lat="38.001" lon="38.001"/>
            <node id="4" lat="38.001" lon="38.0"/>{nodes}
            <way id="100"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
            <tag k="building" v="mosque"/><tag k="religion" v="muslim"/></way>{ways}</osm>"#
        );
        let build = |on: bool| {
            let o = BuildOptions {
                guess_minarets: on,
                ..Default::default()
            };
            build_from_osm(&osm, &o).unwrap().1
        };
        assert_eq!(build(true).roofs.get("cone"), Some(&2));
        assert_eq!(build(false).roofs.get("cone"), None);
    }

    #[test]
    fn a_building_that_is_all_roof_has_no_walls() {
        // a square of 20 m with the given tags, and a second small one with its own
        let run = |tags: &str, small: &str| {
            let osm = format!(
                r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
                <node id="2" lat="38.0" lon="38.00023"/><node id="3" lat="38.00018" lon="38.00023"/>
                <node id="4" lat="38.00018" lon="38.0"/><node id="5" lat="38.00008" lon="38.0001"/>
                <node id="6" lat="38.00008" lon="38.000107"/>
                <node id="7" lat="38.0000855" lon="38.000107"/>
                <node id="8" lat="38.0000855" lon="38.0001"/>
                <way id="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>{tags}</way>
                <way id="2"><nd ref="5"/><nd ref="6"/><nd ref="7"/><nd ref="8"/><nd ref="5"/>{small}</way>
                </osm>"#
            );
            build_from_osm(&osm, &BuildOptions::default()).unwrap().0
        };
        let top = |sc: &crate::build::Scene, name: &str| {
            sc.parts
                .iter()
                .filter(|p| p.name.starts_with(name))
                .filter_map(|p| p.mesh.bounds())
                .map(|b| b.1[2])
                .fold(0.0f32, f32::max)
        };
        // the Louvre: 21.65 m, all of it roof
        let louvre = r#"<tag k="building" v="yes"/><tag k="height" v="21.65"/>
            <tag k="roof:shape" v="pyramidal"/><tag k="roof:height" v="21.65"/>"#;
        let sc = run(louvre, "");
        assert!(top(&sc, "walls_") < 0.2);
        assert!((top(&sc, "roofs_") - 21.65).abs() < 0.1);
        assert!(!sc.parts.iter().any(|p| p.name.starts_with("facade")));
        // a roof higher than the whole building is a slip: walls stay, as before
        let slip = louvre.replace(r#"roof:height" v="21.65"#, r#"roof:height" v="40"#);
        assert!(top(&run(&slip, ""), "walls_") > 10.0);
        // a mast of 60 cm on a tower is drawn, a building of that size is not
        let tower = r#"<tag k="building:part" v="yes"/><tag k="height" v="50"/>"#;
        let mast = r#"<tag k="building:part" v="yes"/><tag k="height" v="80"/>"#;
        assert!(top(&run(tower, mast), "walls_") > 79.0);
        assert!(
            top(
                &run(tower, &mast.replace("building:part", "building")),
                "walls_"
            ) < 51.0
        );
        // no part of a level is empty, and pure white keeps some shading
        assert!(sc.parts.iter().all(|p| !p.mesh.indices.is_empty()));
        assert!(crate::build::parse_colour("#ffffff").unwrap()[0] < 0.9);
    }

    #[test]
    fn a_lattice_tower_is_bars_and_a_booth_is_low() {
        // a tower of 23 m square: a shaft as a part in its outline; a booth of 5 m beside it
        let run = |construction: &str| {
            let osm = format!(
                r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
                <node id="2" lat="38.0" lon="38.00026"/><node id="3" lat="38.00021" lon="38.00026"/>
                <node id="4" lat="38.00021" lon="38.0"/><node id="5" lat="38.0005" lon="38.0"/>
                <node id="6" lat="38.0005" lon="38.00006"/><node id="7" lat="38.00055" lon="38.00006"/>
                <node id="8" lat="38.00055" lon="38.0"/>
                <way id="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
                <tag k="building" v="tower"/><tag k="tower:construction" v="{construction}"/></way>
                <way id="2"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
                <tag k="building:part" v="yes"/><tag k="height" v="60"/></way>
                <way id="3"><nd ref="5"/><nd ref="6"/><nd ref="7"/><nd ref="8"/><nd ref="5"/>
                <tag k="building" v="yes"/><tag k="building:colour" v="blue"/></way></osm>"#
            );
            let (sc, st) = build_from_osm(&osm, &BuildOptions::default()).unwrap();
            let walls = |booth: bool| {
                sc.parts
                    .iter()
                    .filter(|p| p.name.starts_with("walls_") && (p.name == "walls_40619e") == booth)
                    .map(|p| (p.mesh.tri_count(), p.mesh.bounds().unwrap().1[2]))
                    .fold((0, 0.0f32), |a, b| (a.0 + b.0, a.1.max(b.1)))
            };
            (
                st.features.get("lattice tower parts").copied(),
                walls(false),
                walls(true).1,
            )
        };
        let (n, bars, booth) = run("lattice");
        assert_eq!(n, Some(1));
        assert!(bars.0 > 1000 && (bars.1 - 60.0).abs() < 1.0, "{bars:?}");
        assert!((2.0..5.0).contains(&booth), "{booth}");
        let (n, plates, _) = run("concrete");
        assert!(n.is_none() && plates.0 < 50, "{plates:?}");
    }

    #[test]
    fn a_river_with_a_missing_shore_is_drawn() {
        // two banks of one relation cross the map from west to east, a third is not in it
        let mut x = String::from(
            r#"<osm version="0.6"><bounds minlat="38.0" minlon="38.0" maxlat="38.002" maxlon="38.002"/>
            <node id="1" lat="38.0007" lon="37.999"/><node id="2" lat="38.0007" lon="38.003"/>
            <node id="3" lat="38.0014" lon="38.003"/><node id="4" lat="38.0014" lon="37.999"/>"#,
        );
        for k in 0..8 {
            // streets on the south bank
            let (a, b, lo) = (10 + 2 * k, 11 + 2 * k, 38.0002 + 0.0002 * k as f64);
            x += &format!(
                r#"<node id="{a}" lat="38.0001" lon="{lo}"/><node id="{b}" lat="38.0004" lon="{lo}"/>
                <way id="{a}"><nd ref="{a}"/><nd ref="{b}"/><tag k="highway" v="service"/></way>"#
            );
        }
        x += r#"<way id="1"><nd ref="1"/><nd ref="2"/></way><way id="2"><nd ref="3"/><nd ref="4"/></way>
            <relation id="9"><member type="way" ref="1" role="outer"/>
            <member type="way" ref="2" role="outer"/><member type="way" ref="3" role="outer"/>
            <tag k="type" v="multipolygon"/><tag k="natural" v="water"/></relation></osm>"#;
        let (sc, st) = build_from_osm(&x, &BuildOptions::default()).unwrap();
        assert_eq!(
            st.features.get("waters closed at the edge of the map"),
            Some(&1)
        );
        assert!(sc.parts.iter().any(|p| p.name.starts_with("ground_water")));
    }

    #[test]
    fn landforms_of_the_map_are_drawn() {
        let osm = r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
            <node id="2" lat="38.0" lon="38.001"/><node id="3" lat="38.001" lon="38.001"/>
            <node id="4" lat="38.001" lon="38.0"/><node id="5" lat="38.002" lon="38.0"/>
            <node id="6" lat="38.002" lon="38.001"/><node id="7" lat="38.003" lon="38.001"/>
            <node id="8" lat="38.003" lon="38.0"/>
            <way id="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
            <tag k="natural" v="wetland"/></way>
            <way id="2"><nd ref="5"/><nd ref="6"/><nd ref="7"/><nd ref="8"/><nd ref="5"/>
            <tag k="natural" v="bare_rock"/></way>
            <way id="3"><nd ref="4"/><nd ref="5"/><tag k="natural" v="cliff"/></way>
            <way id="4"><nd ref="3"/><nd ref="6"/><tag k="man_made" v="breakwater"/></way></osm>"#;
        let (sc, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        for n in ["wetlands", "bare rock", "cliffs", "breakwaters and groynes"] {
            assert_eq!(st.features.get(n), Some(&1), "{n}");
        }
        for n in [
            "reeds",
            "boulders",
            "cliffs",
            "breakwaters",
            "ground_wetland",
        ] {
            assert!(sc.parts.iter().any(|p| p.name == n), "{n}");
        }
    }

    #[test]
    fn minarets_as_points_and_an_open_arena() {
        // a mosque of 88 x 111 m with a courtyard and no mapped dome, two minarets as points
        // (one with a height), one more as an outline; an oval amphitheatre beside it
        let mut nodes = String::new();
        let mut refs = String::new();
        for k in 0..=24 {
            let (s, c) = (k as f64 * std::f64::consts::TAU / 24.0).sin_cos();
            if k < 24 {
                nodes += &format!(
                    r#"<node id="{}" lat="{}" lon="{}"/>"#,
                    50 + k,
                    38.0005 + 5e-4 * s,
                    38.0030 + 8e-4 * c
                );
            }
            refs += &format!(r#"<nd ref="{}"/>"#, 50 + k % 24);
        }
        let minaret = r#"<tag k="man_made" v="tower"/><tag k="tower:type" v="minaret"/>"#;
        let osm = format!(
            r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
            <node id="2" lat="38.0" lon="38.001"/><node id="3" lat="38.001" lon="38.001"/>
            <node id="4" lat="38.001" lon="38.0"/><node id="5" lat="38.0006" lon="38.0002"/>
            <node id="6" lat="38.0006" lon="38.0008"/><node id="7" lat="38.0009" lon="38.0008"/>
            <node id="8" lat="38.0009" lon="38.0002"/>
            <node id="9" lat="38.0" lon="38.0">{minaret}</node>
            <node id="10" lat="38.0" lon="38.001">{minaret}<tag k="height" v="80"/></node>
            <node id="11" lat="38.00100" lon="38.00100"/><node id="12" lat="38.00100" lon="38.00104"/>
            <node id="13" lat="38.00103" lon="38.00104"/><node id="14" lat="38.00103" lon="38.00100"/>
            {nodes}
            <way id="100"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/></way>
            <way id="101"><nd ref="5"/><nd ref="6"/><nd ref="7"/><nd ref="8"/><nd ref="5"/></way>
            <way id="102"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/>
            {minaret}<tag k="building" v="yes"/></way>
            <way id="103">{refs}<tag k="building" v="amphitheatre"/></way>
            <way id="104">{refs}<tag k="building" v="yes"/><tag k="height" v="18"/></way>
            <relation id="1"><member type="way" ref="100" role="outer"/>
            <member type="way" ref="101" role="inner"/><tag k="type" v="multipolygon"/>
            <tag k="building" v="mosque"/><tag k="religion" v="muslim"/></relation></osm>"#
        );
        // (the plain block with its one dome, not laid out)
        let opts = BuildOptions {
            guess_mosques: false,
            ..Default::default()
        };
        let (_, st) = build_from_osm(&osm, &opts).unwrap();
        let count = |k: &str| st.features.get(k).copied().unwrap_or(0);
        assert_eq!(count(crate::towers::Kind::Minaret.count()), 2);
        assert_eq!(count("masts and towers"), 0);
        assert_eq!(count("amphitheatres, with seating round the arena"), 1);
        assert_eq!(st.roofs.get("cone"), Some(&1), "the outlined minaret");
        assert_eq!(st.roofs.get("dome"), Some(&1), "beside the courtyard");
        assert_eq!(st.buildings, 3, "the block over the arena is not drawn");
        assert_eq!(st.styles.get("amphitheatre"), Some(&1));
        assert!((st.size_m[2] - 80.0).abs() < 0.5, "{}", st.size_m[2]);
    }

    #[test]
    fn a_building_with_few_parts_is_drawn_whole() {
        // a mosque of about 88 x 111 m with one round part of 20 m across in its middle
        let mosque = |outline: &str, part: &str| {
            let mut nodes = String::new();
            let mut refs = String::new();
            for k in 0..=16 {
                let (s, c) = (k as f64 * std::f64::consts::TAU / 16.0).sin_cos();
                let (lat, lon) = (38.0005 + 9e-5 * s, 38.0005 + 1.14e-4 * c);
                if k < 16 {
                    nodes += &format!(r#"<node id="{}" lat="{lat}" lon="{lon}"/>"#, 20 + k);
                }
                refs += &format!(r#"<nd ref="{}"/>"#, 20 + k % 16);
            }
            let osm = format!(
                r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
                <node id="2" lat="38.0" lon="38.001"/><node id="3" lat="38.001" lon="38.001"/>
                <node id="4" lat="38.001" lon="38.0"/>{nodes}
                <way id="100"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
                <tag k="building" v="mosque"/><tag k="religion" v="muslim"/>{outline}</way>
                <way id="101">{refs}<tag k="building:part" v="yes"/>{part}</way></osm>"#
            );
            build_from_osm(&osm, &BuildOptions::default()).unwrap().1
        };
        let h = |v: &str| format!(r#"<tag k="height" v="{v}"/>"#);
        // the body is there, and the round part on it is its dome
        let st = mosque("", &h("53"));
        assert_eq!((st.outlines_hidden_by_parts, st.building_parts), (0, 1));
        assert_eq!(st.roofs.get("dome"), Some(&1));
        assert!((st.size_m[2] - 53.0).abs() < 0.1, "{}", st.size_m[2]);
        // its height is that of the dome: a body as high would swallow it
        assert_eq!(mosque(&h("53"), &h("53")).outlines_hidden_by_parts, 1);
        assert_eq!(mosque(&h("20"), &h("53")).outlines_hidden_by_parts, 0);
    }

    #[test]
    fn a_great_mosque_mapped_as_an_outline_is_laid_out() {
        // an outline of about 111 x 63 m with a court of 35 x 42 m at its west end, on a terrace
        let node = |id: i64, x: f64, y: f64, at: f64| {
            let (lat, lon) = (at + y / 111_320.0, 29.0 + x / 87_000.0);
            format!(r#"<node id="{id}" lat="{lat}" lon="{lon}"/>"#)
        };
        let osm = |at: f64| {
            let mut s = String::from(r#"<osm version="0.6">"#);
            let boxes = [
                [0.0, 0.0, 111.0, 63.0],
                [9.0, 10.0, 44.0, 52.0],
                [-20.0, -20.0, 140.0, 90.0],
                [22.0, 26.0, 32.0, 36.0], // a fountain house in the court
            ];
            let mut ways = String::new();
            for (k, b) in boxes.iter().enumerate() {
                let id = 10 * (k as i64 + 1);
                for (j, (x, y)) in [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])]
                    .into_iter()
                    .enumerate()
                {
                    s += &node(id + j as i64, x, y, at);
                }
                let refs: String = [0, 1, 2, 3, 0]
                    .iter()
                    .map(|j| format!(r#"<nd ref="{}"/>"#, id + j))
                    .collect();
                let tags = if k == 2 {
                    r#"<tag k="building" v="yes"/><tag k="building:levels" v="1"/>"#
                } else if k == 3 {
                    r#"<tag k="building:part" v="yes"/>"#
                } else {
                    ""
                };
                ways += &format!(r#"<way id="{}">{refs}{tags}</way>"#, 100 + k);
            }
            // a minaret at each corner of the hall, by the small domes of its sides
            for (k, (x, y)) in [(53.0, 2.0), (108.0, 2.0), (108.0, 61.0), (53.0, 61.0)]
                .into_iter()
                .enumerate()
            {
                s += &node(60 + k as i64, x, y, at).replace(
                    "/>",
                    r#"><tag k="man_made" v="tower"/><tag k="tower:type" v="minaret"/></node>"#,
                );
            }
            s + &ways
                + r#"<relation id="1"><member type="way" ref="100" role="outer"/>
                <member type="way" ref="101" role="inner"/><tag k="type" v="multipolygon"/>
                <tag k="building" v="mosque"/><tag k="religion" v="muslim"/></relation></osm>"#
        };
        let laid = |st: &Stats| st.features.get(ottoman::COUNT).copied();
        let (_, st) = build_from_osm(&osm(41.0), &BuildOptions::default()).unwrap();
        assert_eq!((laid(&st), st.outlines_hidden_by_parts), (Some(1), 1));
        // with none in the map, two are given; not where they are switched off
        let given = |st: &Stats| st.features.get(ottoman::MINARETS).copied();
        assert_eq!(given(&st), None);
        let none = osm(41.0).replace(r#"<tag k="tower:type" v="minaret"/>"#, "");
        let (_, two) = build_from_osm(&none, &BuildOptions::default()).unwrap();
        assert_eq!((given(&two), two.roofs["cone"]), (Some(2), 2));
        let without = BuildOptions {
            guess_minarets: false,
            ..Default::default()
        };
        assert_eq!(given(&build_from_osm(&none, &without).unwrap().1), None);
        // the fountain house in the court stays
        let bare = osm(41.0).replace(r#"<tag k="building:part" v="yes"/>"#, "");
        let (_, without) = build_from_osm(&bare, &BuildOptions::default()).unwrap();
        assert_eq!(st.building_parts, without.building_parts + 1);
        let minarets = crate::towers::Kind::Minaret.count();
        assert_eq!(st.features.get(minarets), Some(&4));
        assert!(st.roofs["dome"] > 20, "{:?}", st.roofs);
        assert_eq!(st.buildings, 1, "the terrace is still drawn");
        // not when switched off, and not outside Turkey
        let off = BuildOptions {
            guess_mosques: false,
            ..Default::default()
        };
        assert_eq!(laid(&build_from_osm(&osm(41.0), &off).unwrap().1), None);
        assert_eq!(
            laid(
                &build_from_osm(&osm(20.0), &BuildOptions::default())
                    .unwrap()
                    .1
            ),
            None
        );
    }

    #[test]
    fn an_early_great_mosque_gets_rows_of_domes_and_two_minarets() {
        let osm = |name: &str, minaret: &str| {
            let (a, b) = (40.0 + 61.0 / 111_320.0, 29.0 + 70.0 / 85_280.0);
            format!(
                r#"<osm version="0.6"><node id="1" lat="40.0" lon="29.0"/>
                <node id="2" lat="40.0" lon="{b}"/><node id="3" lat="{a}" lon="{b}"/>
                <node id="4" lat="{a}" lon="29.0"/><node id="5" lat="{a}" lon="29.0">{minaret}</node>
                <way id="9"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
                <tag k="building" v="mosque"/><tag k="name" v="{name}"/></way></osm>"#
            )
        };
        let count = |osm: &str| {
            let (_, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
            let n = |k: &str| st.features.get(k).copied().unwrap_or(0);
            (st.roofs["dome"], n(ottoman::MANY), n(ottoman::MINARETS))
        };
        assert_eq!(count(&osm("Ulu Cami", "")), (20, 20, 2));
        let one = r#"<tag k="man_made" v="minaret"/>"#;
        assert_eq!(count(&osm("Ulu Cami", one)), (20, 20, 0));
        assert_eq!(count(&osm("Merkez Camii", "")), (1, 0, 0));
    }

    #[test]
    fn a_river_with_a_width_is_no_road_and_colours_have_names() {
        let osm = r#"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
            <node id="2" lat="38.0" lon="38.002"/><node id="3" lat="38.001" lon="38.0"/>
            <node id="4" lat="38.001" lon="38.002"/>
            <way id="10"><nd ref="1"/><nd ref="2"/><tag k="waterway" v="river"/>
            <tag k="width" v="40"/></way>
            <way id="11"><nd ref="3"/><nd ref="4"/><tag k="highway" v="residential"/>
            <tag k="width" v="5"/></way></osm>"#;
        let (_, st) = build_from_osm(osm, &BuildOptions::default()).unwrap();
        assert_eq!(st.roads, 1);
        let c = |v: &str| build::parse_colour(v).unwrap();
        assert_eq!(c("Light Yellow"), c("lightyellow"));
        assert!((0.7..0.8).contains(&c("lightcoral")[0]) && c("lightcoral")[1] < 0.55);
        assert!(c("teal")[0] < 0.2 && build::parse_colour("shiny").is_none());
    }

    #[test]
    fn a_church_with_many_towers_keeps_its_body_and_its_colour() {
        // a church of about 88 x 111 m with fourteen towers 5 m across
        let church = |kind: &str| {
            let mut osm = String::from(
                r##"<osm version="0.6"><node id="1" lat="38.0" lon="38.0"/>
                <node id="2" lat="38.0" lon="38.001"/><node id="3" lat="38.001" lon="38.001"/>
                <node id="4" lat="38.001" lon="38.0"/>"##,
            );
            let mut ways = format!(
                r##"<way id="100"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/>
                <tag k="building" v="{kind}"/><tag k="roof:colour" v="#d2b48c"/></way>"##
            );
            for k in 0..14 {
                let (lat, lon) = (
                    38.0002 + 9e-5 * (k / 2) as f64,
                    38.0003 + 3e-4 * (k % 2) as f64,
                );
                let id = 10 + 4 * k;
                for (j, (a, b)) in [(0., 0.), (0., 6e-5), (4.5e-5, 6e-5), (4.5e-5, 0.)]
                    .into_iter()
                    .enumerate()
                {
                    let (y, x) = (lat + a, lon + b);
                    osm += &format!(r#"<node id="{}" lat="{y}" lon="{x}"/>"#, id + j);
                }
                ways += &format!(
                    r#"<way id="{}"><nd ref="{id}"/><nd ref="{}"/><nd ref="{}"/><nd ref="{}"/><nd ref="{id}"/>
                    <tag k="building:part" v="tower"/><tag k="height" v="90"/>
                    <tag k="roof:shape" v="pyramidal"/><tag k="roof:height" v="30"/></way>"#,
                    200 + k,
                    id + 1,
                    id + 2,
                    id + 3
                );
            }
            osm += &ways;
            osm += "</osm>";
            build_from_osm(&osm, &BuildOptions::default()).unwrap()
        };
        let (scene, st) = church("church");
        assert_eq!((st.outlines_hidden_by_parts, st.building_parts), (0, 14));
        let roofs: Vec<&str> = scene
            .parts
            .iter()
            .filter(|p| p.name.starts_with("roofs_"))
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(
            roofs.len(),
            1,
            "the towers' roofs are the church's: {roofs:?}"
        );
        // another building with as many parts is drawn by them alone
        assert_eq!(church("public").1.outlines_hidden_by_parts, 1);
    }

    #[test]
    fn courtyards_and_parts() {
        let (_, st) = build_from_osm(PARTS_AND_COURTYARD, &BuildOptions::default()).unwrap();
        assert_eq!(st.courtyards, 1);
        assert_eq!(
            st.outlines_hidden_by_parts, 1,
            "mosque outline is drawn by its part"
        );
        assert_eq!(st.building_parts, 1);
        assert_eq!(st.roofs.get("dome"), Some(&1));
        assert!(
            (st.size_m[2] - 12.0).abs() < 0.01,
            "dome part tops out at 12 m, got {}",
            st.size_m[2]
        );
    }

    #[test]
    fn writing_to_a_file_gives_the_same_bytes() {
        let (scene, _) = build_from_osm(SAMPLE, &BuildOptions::default()).unwrap();
        for drop in [false, true] {
            let mut w = Vec::new();
            glb::write_to(&mut w, &scene, glb::PropNodes::Instances, drop).unwrap();
            assert_eq!(w, glb::write_opts(&scene, glb::PropNodes::Instances, drop));
        }
    }

    #[test]
    fn deterministic_output() {
        let a = glb::write(&build_from_osm(SAMPLE, &BuildOptions::default()).unwrap().0);
        let b = glb::write(&build_from_osm(SAMPLE, &BuildOptions::default()).unwrap().0);
        assert_eq!(a, b);
    }

    /// A town with a coastline that runs on to another country: the level stays at the town.
    #[test]
    fn a_far_outline_does_not_move_the_middle() {
        let mut x = String::from("<osm>");
        for (i, (la, lo)) in [(0.0, 0.0), (0.0, 1e-4), (1e-4, 1e-4), (1e-4, 0.0)]
            .iter()
            .enumerate()
        {
            x += &format!(
                r#"<node id="{}" lat="{}" lon="{}"/>"#,
                i + 1,
                41.0473 + la,
                29.027 + lo
            );
        }
        let mut refs = String::new();
        for i in 0..400 {
            x += &format!(
                r#"<node id="{}" lat="{}" lon="{}"/>"#,
                100 + i,
                41.0 - 0.01 * i as f64,
                29.0 - 0.03 * i as f64
            );
            refs += &format!(r#"<nd ref="{}"/>"#, 100 + i);
        }
        x += r#"<way id="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="yes"/></way>"#;
        x += &format!(r#"<way id="2">{refs}<tag k="natural" v="peninsula"/></way></osm>"#);
        // asked for by its middle, and as a file
        for clip in [Some(([41.0473, 29.027], 200.0)), None] {
            let (_, st) = crate::build_from_osm(
                &x,
                &crate::BuildOptions {
                    clip,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(
                (st.centre[0] - 41.0473).abs() < 1e-3 && (st.centre[1] - 29.027).abs() < 1e-3,
                "{clip:?}: {:?}",
                st.centre
            );
            assert_eq!(st.buildings, 1);
        }
    }

    /// A lake mapped as a multipolygon: its island stays dry, whole or cut by the area's edge.
    #[test]
    fn an_island_in_a_lake_is_not_water() {
        const M: f64 = 1.0 / 111_195.0;
        let (la0, lo0) = (39.0f64, 32.0f64);
        let k = la0.to_radians().cos();
        let mut x = String::from("<osm>");
        // squares by middle and half size (m): the lake in two ways, an island, one elsewhere
        let mut id = 0;
        let mut square = |x: &mut String, cx: f64, cy: f64, r: f64| -> [i64; 4] {
            [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(dx, dy)| {
                id += 1;
                *x += &format!(
                    r#"<node id="{id}" lat="{}" lon="{}"/>"#,
                    la0 + (cy + dy) * M,
                    lo0 + (cx + dx) * M / k
                );
                id
            })
        };
        let lake = square(&mut x, 0.0, 0.0, 100.0);
        let island = square(&mut x, 20.0, 0.0, 20.0);
        let away = square(&mut x, 300.0, 0.0, 20.0);
        let house = square(&mut x, 0.0, -110.0, 5.0);
        let way = |id: i64, refs: &[i64], tags: &str| {
            let nds: String = refs.iter().map(|r| format!(r#"<nd ref="{r}"/>"#)).collect();
            format!(r#"<way id="{id}">{nds}{tags}</way>"#)
        };
        x += &way(1, &lake[..3], "");
        x += &way(2, &[lake[2], lake[3], lake[0]], "");
        for (i, r) in [(3, island), (4, away)] {
            x += &way(i, &[r[0], r[1], r[2], r[3], r[0]], "");
        }
        let h = house;
        x += &way(
            5,
            &[h[0], h[1], h[2], h[3], h[0]],
            r#"<tag k="building" v="yes"/>"#,
        );
        x += r#"<relation id="9"><member type="way" ref="1" role="outer"/><member type="way" ref="2" role="outer"/><member type="way" ref="3" role="inner"/><member type="way" ref="4" role="inner"/><tag k="type" v="multipolygon"/><tag k="natural" v="water"/></relation></osm>"#;
        let water = |half: f64| -> f64 {
            let (s, _) = crate::build_from_osm(
                &x,
                &crate::BuildOptions {
                    clip: Some(([la0, lo0], half)),
                    ..Default::default()
                },
            )
            .unwrap();
            s.parts
                .iter()
                .filter(|p| p.name == "ground_water")
                .flat_map(|p| p.mesh.indices.chunks(3).map(move |t| (p, t)))
                .map(|(p, t)| {
                    let v = |i: usize| p.mesh.positions[t[i] as usize].map(f64::from);
                    let (a, b, c) = (v(0), v(1), v(2));
                    ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
                })
                .sum()
        };
        let whole = water(200.0);
        assert!((whole - (40_000.0 - 1_600.0)).abs() < 40.0, "{whole}");
        // a square of 20 m half size (22 m kept) around 0,0 cuts lake and island: the island
        // fills its right side from x = 0 up to 20 m above and below
        let cut = water(20.0);
        assert!((cut - (44.0 * 44.0 - 22.0 * 40.0)).abs() < 10.0, "{cut}");
    }
}
