//! Piers (`man_made=pier`): a deck on piles.
//!
//! An area (a closed way) is the deck's outline; a line is a deck `width` wide (else 2.5 m)
//! along it. The deck is 0.3 m thick and level, its top 0.35 m above the lowest ground under
//! it (a step a walker can take from the shore; where the bank rises higher, the deck runs
//! into it, as a jetty set into a slope, and no pile stands where the ground reaches it). Wood where `surface` says so (wood, decking),
//! else concrete. Piles stand round its edge (0.3 m in from an area's, 0.2 m in from a
//! band's), one every 3 m or less, from 1.5 m below the ground (into the water) up to the
//! deck. A pier on another layer than the ground's
//! (`layer` other than 0, `bridge`) or indoors is left to its own drawing.

use crate::build::Projection;
use crate::features::offset;
use crate::mesh::{self, Mesh};
use crate::osm::{OsmData, Tags};
use crate::power::beam;
use std::collections::BTreeMap;

type P2 = [f64; 2];

/// The deck top above the lowest ground under it, and its thickness.
pub const DECK_TOP: f64 = 0.35;
pub const DECK: f64 = 0.3;

#[derive(Default)]
pub struct Drawn {
    pub wood: Mesh,
    pub concrete: Mesh,
    pub piles: Mesh,
    pub counts: BTreeMap<&'static str, usize>,
}

fn on(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

/// Whether a way is a pier this module draws (so the ground covers leave it).
pub fn is_pier(t: &Tags) -> bool {
    on(t, "man_made", &["pier"])
        && !t.get("layer").is_some_and(|l| l != "0")
        && !t.get("bridge").is_some_and(|b| b != "no")
        && !on(t, "location", &["indoor", "underground"])
}

fn piles(d: &mut Drawn, ring: &[P2], closed: bool, gz: &dyn Fn(f64, f64) -> f64, top: f64) {
    let n = ring.len();
    let sides = if closed { n } else { n - 1 };
    for i in 0..sides {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let k = (l / 3.0).ceil().max(1.0) as usize;
        let last = if closed || i + 1 < sides { k } else { k + 1 };
        for j in 0..last {
            let s = j as f64 / k as f64;
            let p = [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
            // none where the ground comes up to the deck (the deck runs into the bank there)
            let g = gz(p[0], p[1]);
            if g < top - DECK {
                beam(
                    &mut d.piles,
                    [p[0], p[1], g - 1.5],
                    [p[0], p[1], top - DECK],
                    0.25,
                );
            }
        }
    }
}

/// Draw them.
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    in_clip: &dyn Fn(P2) -> bool,
) -> Drawn {
    let mut d = Drawn::default();
    for w in osm.ways.iter().filter(|w| is_pier(&w.tags)) {
        let Some(line) = w
            .refs
            .iter()
            .map(|id| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon)))
            .collect::<Option<Vec<P2>>>()
        else {
            continue;
        };
        if line.len() < 2 || !line.iter().any(|&p| in_clip(p)) {
            continue;
        }
        let wood = on(&w.tags, "surface", &["wood", "decking"]);
        let closed = line.len() >= 4 && line.first() == line.last();
        // a line's half width
        let half = w
            .tags
            .get("width")
            .and_then(|v| v.trim_end_matches('m').trim().parse::<f64>().ok())
            .filter(|v| *v > 0.5 && *v < 60.0)
            .unwrap_or(2.5)
            / 2.0;
        // the deck's outline: the area, or a band along the line
        let ring: Vec<P2> = if closed {
            line[..line.len() - 1].to_vec()
        } else {
            let (l, r) = (offset(&line, half), offset(&line, -half));
            l.into_iter().chain(r.into_iter().rev()).collect()
        };
        let low = ring.iter().map(|p| gz(p[0], p[1])).fold(f64::MAX, f64::min);
        let top = low + DECK_TOP;
        let Some(x) = mesh::extrude(&ring, top - DECK, top) else {
            continue;
        };
        if wood {
            d.wood.append(&x);
        } else {
            d.concrete.append(&x);
        }
        if closed {
            // 0.3 m in from each edge (along its inward normal), so none shows outside the
            // deck
            let n = ring.len();
            let twice: f64 = (0..n)
                .map(|i| {
                    let (a, b) = (ring[i], ring[(i + 1) % n]);
                    a[0] * b[1] - b[0] * a[1]
                })
                .sum();
            let mut ccw = ring.clone();
            if twice < 0.0 {
                ccw.reverse();
            }
            let inner = crate::roof::offset_ring(&ccw, -0.3);
            piles(&mut d, &inner, true, gz, top);
        } else {
            // down both edges of the band, 0.2 m in
            piles(&mut d, &offset(&line, half - 0.2), false, gz, top);
            piles(&mut d, &offset(&line, -(half - 0.2)), false, gz, top);
        }
        *d.counts.entry("piers").or_default() += 1;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str) -> Drawn {
        let osm = crate::osm::parse(&format!("<osm>{body}</osm>")).unwrap();
        build(&osm, &Projection::new(39.92, 32.85), &|_, _| 0.0, &|_| true)
    }

    #[test]
    fn a_wooden_pier_area_is_a_deck_on_piles() {
        // a 20 x 4 m wooden deck
        let d = run(
            r#"<node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.850234"/>
<node id="3" lat="39.920036" lon="32.850234"/><node id="4" lat="39.920036" lon="32.85000"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="man_made" v="pier"/><tag k="surface" v="wood"/><tag k="highway" v="pedestrian"/><tag k="area" v="yes"/></way>"#,
        );
        assert_eq!(d.counts.get("piers"), Some(&1));
        assert!(d.concrete.indices.is_empty());
        let (lo, hi) = d.wood.bounds().unwrap();
        assert!(
            (hi[2] - 0.35).abs() < 0.01 && (lo[2] - 0.05).abs() < 0.01,
            "{lo:?} {hi:?}"
        );
        // piles every 3 m or less round 48 m of edge: 16 or more, into the water
        let (plo, phi) = d.piles.bounds().unwrap();
        assert!((plo[2] + 1.5).abs() < 0.01 && (phi[2] - 0.05).abs() < 0.01);
        // every pile inside the deck by at least 0.15 m (0.3 m in, 0.125 m half wide)
        let (dlo, dhi) = d.wood.bounds().unwrap();
        for p in &d.piles.positions {
            assert!(
                p[0] >= dlo[0] + 0.15
                    && p[0] <= dhi[0] - 0.15
                    && p[1] >= dlo[1] + 0.15
                    && p[1] <= dhi[1] - 0.15,
                "{p:?} outside {dlo:?} {dhi:?}"
            );
        }
        assert!(d.piles.positions.len() >= 16 * 8);
    }

    #[test]
    fn a_pier_is_no_ground_cover_and_one_on_a_layer_is_left_alone() {
        // a pier tagged as a pedestrian area too (which alone would be paving), and one on
        // layer 1
        let pier = |extra: &str| {
            format!(
                r#"<osm><node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.850234"/>
<node id="3" lat="39.920036" lon="32.850234"/><node id="4" lat="39.920036" lon="32.85000"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="man_made" v="pier"/><tag k="highway" v="pedestrian"/><tag k="area" v="yes"/>{extra}</way></osm>"#
            )
        };
        let parts = |xml: &str| -> Vec<String> {
            let (sc, _) = crate::build_from_osm(xml, &Default::default()).unwrap();
            sc.parts.iter().map(|p| p.name.clone()).collect()
        };
        let on_ground = parts(&pier(""));
        assert!(
            on_ground.iter().any(|n| n.starts_with("pier_decks")),
            "{on_ground:?}"
        );
        assert!(
            !on_ground.iter().any(|n| n.starts_with("ground_paving")),
            "{on_ground:?}"
        );
        let raised = parts(&pier(r#"<tag k="layer" v="1"/>"#));
        assert!(!raised.iter().any(|n| n.starts_with("pier_")), "{raised:?}");
    }

    #[test]
    fn no_pile_stands_where_the_bank_reaches_the_deck() {
        // a 20 m pier line east, the ground rising 1.2 m over its last 10 m
        let osm = crate::osm::parse(
            r#"<osm><node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.850234"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="man_made" v="pier"/></way></osm>"#,
        )
        .unwrap();
        let d = build(
            &osm,
            &Projection::new(39.92, 32.85),
            &|x, _| if x > 10.0 { 1.2 } else { 0.0 },
            &|_| true,
        );
        // the deck stays level on the low end; every pile stands upright, none past 10 m
        let (lo, hi) = d.concrete.bounds().unwrap();
        assert!((hi[2] - 0.35).abs() < 0.01 && (lo[2] - 0.05).abs() < 0.01);
        assert!(!d.piles.positions.is_empty());
        for p in &d.piles.positions {
            assert!(p[0] <= 10.5, "{p:?}");
        }
    }

    #[test]
    fn a_pier_line_is_a_band_of_its_width() {
        // 30 m east, 4 m wide, concrete
        let d = run(
            r#"<node id="1" lat="39.92000" lon="32.85000"/><node id="2" lat="39.92000" lon="32.85035"/>
<way id="10"><nd ref="1"/><nd ref="2"/><tag k="man_made" v="pier"/><tag k="width" v="4"/></way>
<way id="11"><nd ref="1"/><nd ref="2"/><tag k="man_made" v="pier"/><tag k="layer" v="1"/></way>"#,
        );
        assert_eq!(d.counts.get("piers"), Some(&1));
        let (lo, hi) = d.concrete.bounds().unwrap();
        assert!((hi[1] - lo[1] - 4.0).abs() < 0.05, "{lo:?} {hi:?}");
        assert!((hi[0] - lo[0] - 29.9).abs() < 0.3, "{lo:?} {hi:?}");
    }
}
