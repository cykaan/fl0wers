// SPDX-License-Identifier: MIT OR Apache-2.0
//! Towers mapped as a point, or as an outline that is not a building: minarets, bell towers,
//! towers of a town wall, chimneys and lighthouses.
//!
//! What stands where is in the map; many mosques of Türkiye have their minarets as such points
//! (Edirne's Selimiye, Bursa's Ulu Cami). The size often is not: it is taken from the building
//! a tower belongs to, else a usual one. Masts stay in features.rs.

use crate::mesh::{extrude, Mesh};
use crate::osm::Tags;

type P2 = [f64; 2];

const STONE: [f32; 3] = [0.86, 0.84, 0.78];
const WALL_STONE: [f32; 3] = [0.72, 0.68, 0.60];
const LEAD: [f32; 3] = [0.52, 0.55, 0.58];
const TILE: [f32; 3] = [0.66, 0.33, 0.22];
const BRICK: [f32; 3] = [0.62, 0.36, 0.28];
const DARK: [f32; 3] = [0.24, 0.25, 0.27];
const WHITE: [f32; 3] = [0.92, 0.92, 0.90];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Minaret,
    Bell,
    Defensive,
    Chimney,
    Lighthouse,
}

impl Kind {
    /// What it is called in the counts.
    pub fn count(self) -> &'static str {
        match self {
            Kind::Minaret => {
                "minarets as high as usual for their mosque where the map does not say"
            }
            Kind::Bell => "bell towers mapped as points",
            Kind::Defensive => "wall towers mapped as points",
            Kind::Chimney => "chimneys",
            Kind::Lighthouse => "lighthouses",
        }
    }
}

/// The kind of tower these tags name, where it is not mapped as a building.
pub fn kind(t: &Tags) -> Option<Kind> {
    if t.contains_key("building") || t.contains_key("building:part") {
        return None;
    }
    let v = |k: &str| t.get(k).map(String::as_str);
    match (v("man_made")?, v("tower:type")) {
        ("minaret", _) | ("tower", Some("minaret")) => Some(Kind::Minaret),
        ("tower", Some("bell_tower" | "campanile")) => Some(Kind::Bell),
        ("tower", Some("defensive")) => Some(Kind::Defensive),
        ("chimney", _) => Some(Kind::Chimney),
        ("lighthouse", _) => Some(Kind::Lighthouse),
        _ => None,
    }
}

/// A usual height for a minaret whose mosque covers `area` square metres (with its courtyard):
/// some 20 m for one of a neighbourhood, 60 to 70 m for a sultan's.
pub fn minaret_height(area: Option<f64>) -> f64 {
    area.map_or(20.0, |a| (12.0 + 0.6 * a.max(0.0).sqrt()).clamp(16.0, 70.0))
}

/// The height where the map gives none. `host` is the area and the wall top, above the
/// tower's own ground, of the building it stands in or beside.
pub fn usual_height(kind: Kind, host: Option<(f64, f64)>) -> f64 {
    let top = host.map(|h| h.1).unwrap_or(0.0);
    match kind {
        // it always tops the walls well
        Kind::Minaret => minaret_height(host.map(|h| h.0)).max(1.6 * top),
        Kind::Bell => (1.6 * top).clamp(22.0, 60.0),
        Kind::Defensive => 12f64.max(top + 2.0),
        Kind::Chimney => 30f64.max(top + 10.0),
        Kind::Lighthouse => 20f64.max(top + 6.0),
    }
}

fn ring(p: P2, r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = (i as f64 + 0.5) / n as f64 * std::f64::consts::TAU;
            [p[0] + r * a.cos(), p[1] + r * a.sin()]
        })
        .collect()
}

fn block(m: &mut Mesh, p: P2, r: f64, n: usize, z0: f64, z1: f64) {
    if let Some(x) = extrude(&ring(p, r, n), z0, z1) {
        m.append(&x);
    }
}

/// Sides from one ring up to a narrower or wider one; `r1` = 0 is a point.
fn taper(m: &mut Mesh, p: P2, (r0, r1): (f64, f64), n: usize, (z0, z1): (f64, f64)) {
    let (a, b) = (ring(p, r0, n), ring(p, r1, n));
    let v = |q: P2, z: f64| [q[0] as f32, q[1] as f32, z as f32];
    for i in 0..n {
        let k = (i + 1) % n;
        m.tri(v(a[i], z0), v(a[k], z0), v(b[k], z1));
        if r1 > 0.0 {
            m.tri(v(a[i], z0), v(b[k], z1), v(b[i], z1));
        }
    }
}

/// How many balconies a minaret has, and at which share of its height.
fn balcony_levels(h: f64) -> &'static [f64] {
    if h >= 48.0 {
        &[0.52, 0.70]
    } else {
        &[0.70]
    }
}

/// The balconies of a minaret `h` high whose shaft has radius `r`.
pub fn balconies(m: &mut Mesh, p: P2, r: f64, z: f64, h: f64) {
    for s in balcony_levels(h) {
        let b = z + s * h;
        taper(m, p, (r, r * 1.65), 12, (b - r * 0.9, b));
        block(m, p, r * 1.65, 12, b, b + 0.9);
    }
}

/// The parts of a tower with its foot at `z`, `h` high: name, colour, mesh. `size` is the
/// radius of its outline, where it has one.
pub fn build(
    kind: Kind,
    p: P2,
    z: f64,
    h: f64,
    size: Option<f64>,
) -> Vec<(&'static str, [f32; 3], Mesh)> {
    let (mut body, mut top) = (Mesh::default(), Mesh::default());
    match kind {
        Kind::Minaret => {
            // a foot, the shaft, its balconies, the narrower neck and the lead cone
            let r = (h / 38.0).clamp(0.8, 2.6);
            let base = size.map_or(r * 1.7, |s| s.clamp(r * 1.2, r * 3.0));
            let (foot, neck, cone) = (z + 0.16 * h, z + 0.70 * h, z + 0.84 * h);
            block(&mut body, p, base, 8, z, foot);
            taper(&mut body, p, (base, r), 8, (foot, foot + r * 1.5));
            block(&mut body, p, r, 12, foot, neck);
            balconies(&mut body, p, r, z, h);
            block(&mut body, p, r * 0.78, 12, neck, cone);
            taper(&mut top, p, (r * 0.95, 0.0), 12, (cone, z + h));
            // the cone's underside
            taper(&mut top, p, (r * 0.78, r * 0.95), 12, (cone - 0.05, cone));
            vec![("minarets", STONE, body), ("minaret_caps", LEAD, top)]
        }
        Kind::Bell => {
            // a square shaft, an open belfry shown dark, a tiled pyramid
            let r = size.unwrap_or(h / 11.0).clamp(1.5, 7.0) * 1.2;
            let (sill, head, eaves) = (z + 0.70 * h, z + 0.82 * h, z + 0.87 * h);
            let mut dark = Mesh::default();
            block(&mut body, p, r, 4, z, sill);
            block(&mut dark, p, r * 0.86, 4, sill, head);
            for c in ring(p, r * 0.86, 4) {
                block(&mut body, c, r * 0.16, 4, sill, head);
            }
            block(&mut body, p, r, 4, head, eaves);
            taper(&mut top, p, (r * 1.08, 0.0), 4, (eaves, z + h));
            vec![
                ("bell_towers", WALL_STONE, body),
                ("bell_openings", DARK, dark),
                ("bell_tower_roofs", TILE, top),
            ]
        }
        Kind::Defensive => {
            // a round tower with battlements
            let r = size.unwrap_or(4.0).clamp(1.5, 12.0);
            block(&mut body, p, r, 16, z, z + h - 1.0);
            for (i, c) in ring(p, r - 0.3, 16).into_iter().enumerate() {
                if i % 2 == 0 {
                    block(&mut body, c, 0.6, 4, z + h - 1.0, z + h);
                }
            }
            vec![("wall_towers", WALL_STONE, body)]
        }
        Kind::Chimney => {
            let r = size.unwrap_or(h / 22.0).clamp(0.5, 6.0);
            taper(&mut body, p, (r, r * 0.65), 16, (z, z + h - 0.8));
            block(&mut top, p, r * 0.72, 16, z + h - 0.8, z + h);
            vec![("chimneys", BRICK, body), ("chimney_rims", DARK, top)]
        }
        Kind::Lighthouse => {
            let r = size.unwrap_or(h / 9.0).clamp(1.2, 5.0);
            let (deck, lamp) = (z + 0.80 * h, z + 0.92 * h);
            taper(&mut body, p, (r, r * 0.7), 16, (z, deck));
            block(&mut body, p, r * 0.95, 16, deck, deck + 0.4);
            let mut glass = Mesh::default();
            block(&mut glass, p, r * 0.5, 12, deck + 0.4, lamp);
            taper(&mut top, p, (r * 0.62, 0.0), 12, (lamp, z + h));
            vec![
                ("lighthouses", WHITE, body),
                ("lighthouse_lamps", DARK, glass),
                ("lighthouse_caps", [0.70, 0.18, 0.14], top),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_heights() {
        let t = |v: &[(&str, &str)]| -> Tags {
            v.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let tower = |k: &str| t(&[("man_made", "tower"), ("tower:type", k)]);
        assert_eq!(kind(&tower("minaret")), Some(Kind::Minaret));
        assert_eq!(kind(&tower("bell_tower")), Some(Kind::Bell));
        assert_eq!(kind(&tower("communication")), None);
        assert_eq!(kind(&t(&[("man_made", "tower")])), None);
        let mut b = tower("minaret");
        b.insert("building".into(), "yes".into());
        assert_eq!(kind(&b), None, "a building draws itself");
        assert!((18.0..22.0).contains(&minaret_height(Some(200.0))));
        assert!((60.0..70.1).contains(&minaret_height(Some(8000.0))));
        assert!(usual_height(Kind::Minaret, Some((200.0, 20.0))) >= 32.0);
    }

    #[test]
    fn every_tower_is_as_high_as_asked() {
        for k in [
            Kind::Minaret,
            Kind::Bell,
            Kind::Defensive,
            Kind::Chimney,
            Kind::Lighthouse,
        ] {
            let parts = build(k, [3.0, 4.0], 10.0, 40.0, None);
            let z = parts
                .iter()
                .flat_map(|(_, _, m)| m.positions.iter().map(|p| p[2]));
            let (lo, hi) = z.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
            assert!(
                (lo - 10.0).abs() < 1e-3 && (hi - 50.0).abs() < 1e-3,
                "{k:?}"
            );
        }
    }
}
