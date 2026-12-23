// SPDX-License-Identifier: MIT OR Apache-2.0
//! Parts of a building thinner than a square metre: the columns of Pisa's leaning tower, the
//! capitals on them, the piers of an arcade. Mapped one by one, or thirty at a time as one
//! multipolygon. They have no windows, roof or style of their own, so they are drawn here as
//! plain shafts between the heights the map gives, in the colour of their building.

use crate::mesh::Mesh;
use crate::osm::Tags;

type P2 = [f64; 2];

pub const COUNT: &str = "columns and other slender parts";

/// Below this (m²) a part is slender; below `LEAST` it is a slip of the mapper's hand.
pub const SLENDER: f64 = 1.0;
/// (The gilt pole of a cross on St Basil's is a decimetre thick.)
pub const LEAST: f64 = 0.006;

/// One such part: its outline (counter-clockwise) and tags.
pub struct Shaft {
    pub ring: Vec<P2>,
    pub tags: Tags,
}

/// From where to where it stands, where the map says how high it reaches.
pub fn span(t: &Tags) -> Option<(f64, f64)> {
    let num = |k: &str| crate::build::parse_num(t, k);
    let top = num("height")?;
    let foot = num("min_height").unwrap_or(0.0).max(0.0);
    (top > foot && top < 1000.0).then_some((foot, top))
}

/// The shaft on ground at `z`: its sides, its top, and its underside where it is in the air.
pub fn draw(ring: &[P2], z: f64, foot: f64, top: f64, m: &mut Mesh) {
    let n = ring.len();
    let at = |p: P2, h: f64| [p[0] as f32, p[1] as f32, (z + h) as f32];
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        m.quad(at(a, foot), at(b, foot), at(b, top), at(a, top));
    }
    let c = ring.iter().fold([0.0; 2], |s, p| {
        [s[0] + p[0] / n as f64, s[1] + p[1] / n as f64]
    });
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        m.tri(at(c, top), at(a, top), at(b, top));
        if foot > 0.05 {
            m.tri(at(c, foot), at(b, foot), at(a, foot));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shaft_stands_between_its_heights() {
        let tags = |v: &[(&str, &str)]| -> Tags {
            v.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            span(&tags(&[("min_height", "13"), ("height", "48")])),
            Some((13.0, 48.0))
        );
        assert_eq!(span(&tags(&[("min_height", "13")])), None);
        assert_eq!(span(&tags(&[("min_height", "9"), ("height", "8")])), None);
        let ring = [[0.0, 0.0], [0.3, 0.0], [0.3, 0.3], [0.0, 0.3]];
        let mut m = Mesh::default();
        draw(&ring, 2.0, 13.0, 48.0, &mut m);
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!((lo[2], hi[2]), (15.0, 50.0));
        // four sides, a top and an underside
        assert_eq!(m.indices.len() / 3, 4 * 2 + 4 + 4);
        let ups = m.normals.iter().filter(|n| n[2] > 0.9).count();
        assert_eq!(ups, m.normals.iter().filter(|n| n[2] < -0.9).count());
        assert!(ups > 0);
    }
}
