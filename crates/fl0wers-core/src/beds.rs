// SPDX-License-Identifier: MIT OR Apache-2.0
//! What grows on a flower bed (`landuse=flowerbed`), in a shrubbery (`natural=shrubbery`) and
//! on scrub (`natural=scrub`, `heath`): the map gives the ground, and as with the stones of
//! bare rock and the reeds of a marsh each plant stands where chance puts it.

use crate::mesh::Mesh;

type P2 = [f64; 2];

/// Largest bed that is flowers all over, m², and how wide their border is round a larger one.
pub const ALL_FLOWERS: f64 = 260.0;
pub const BORDER: f64 = 1.7;

pub const SOIL: [f32; 3] = [0.36, 0.27, 0.19];
pub const SHRUB_GROUND: [f32; 3] = [0.36, 0.36, 0.23];
pub const SCRUB: [f32; 3] = [0.46, 0.53, 0.32];
pub const LEAVES: [f32; 3] = [0.29, 0.45, 0.20];

pub const BLOOMS: [(&str, [f32; 3]); 6] = [
    ("flowers_red", [0.80, 0.16, 0.17]),
    ("flowers_yellow", [0.95, 0.80, 0.22]),
    ("flowers_white", [0.94, 0.93, 0.88]),
    ("flowers_pink", [0.90, 0.45, 0.60]),
    ("flowers_purple", [0.48, 0.28, 0.62]),
    ("flowers_orange", [0.93, 0.50, 0.15]),
];

/// The three colours of a bed: along its edge, and by turns inside.
pub fn palette(seed: u64) -> [usize; 3] {
    let n = BLOOMS.len();
    let a = (seed >> 11) as usize % n;
    let b = (a + 1 + (seed >> 23) as usize % (n - 1)) % n;
    let c = (0..n)
        .map(|k| ((seed >> 37) as usize + k) % n)
        .find(|k| *k != a && *k != b)
        .unwrap_or(a);
    [a, b, c]
}

/// Which of them grows this far from the edge: the first within 0.8 m of the edge, inside bands of the others.
pub fn bloom(to_edge: f64, colours: [usize; 3]) -> usize {
    if to_edge < 0.8 {
        colours[0]
    } else {
        colours[1 + ((to_edge - 0.8) / 1.1) as usize % 2]
    }
}

/// A clump of flowers `r` wide and high: leaves with four sides, a pointed top in bloom.
pub fn clump(leaves: &mut Mesh, bloom: &mut Mesh, p: P2, z: f64, r: f64, turn: f64) {
    let ring = |r: f64, h: f64| -> [[f32; 3]; 4] {
        std::array::from_fn(|k| {
            let a = turn + k as f64 * std::f64::consts::FRAC_PI_2;
            [
                (p[0] + r * a.cos()) as f32,
                (p[1] + r * a.sin()) as f32,
                (z + h) as f32,
            ]
        })
    };
    let (low, high) = (ring(r * 0.7, -0.04), ring(r, r * 0.65));
    let top = [p[0] as f32, p[1] as f32, (z + r * 1.05) as f32];
    for k in 0..4 {
        let j = (k + 1) % 4;
        leaves.quad(low[k], low[j], high[j], high[k]);
        bloom.tri(high[k], high[j], top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bed_has_three_colours_in_bands() {
        for seed in (0..500u64).map(|k| k.wrapping_mul(0x9e37_79b9_7f4a_7c15)) {
            let [a, b, c] = palette(seed);
            assert!(a != b && b != c && a != c && a.max(b).max(c) < BLOOMS.len());
        }
        assert_eq!(bloom(0.3, [4, 1, 2]), 4);
        assert_eq!((bloom(1.0, [4, 1, 2]), bloom(2.5, [4, 1, 2])), (1, 2));
    }

    #[test]
    fn beds_and_scrub_are_planted_and_the_path_is_not() {
        // a flower bed and a scrub of 20 x 10 m, a path through the middle of both
        let run = |tag: &str| {
            let mut x = String::from("<osm version=\"0.6\">");
            let at = [
                [0.0, 0.0],
                [20.0, 0.0],
                [20.0, 10.0],
                [0.0, 10.0],
                [10.0, -20.0],
                [10.0, 30.0],
            ];
            for (k, p) in at.iter().enumerate() {
                x += &format!(
                    "<node id=\"{}\" lat=\"{:.8}\" lon=\"{:.8}\"/>",
                    k + 1,
                    48.1 + p[1] / 111_320.0,
                    11.5 + p[0] / 74_343.0
                );
            }
            x += "<way id=\"1\">";
            for k in [1, 2, 3, 4, 1] {
                x += &format!("<nd ref=\"{k}\"/>");
            }
            x += &format!(
                "{tag}</way><way id=\"2\"><nd ref=\"5\"/><nd ref=\"6\"/>\
                 <tag k=\"highway\" v=\"footway\"/></way></osm>"
            );
            crate::build_from_osm(&x, &Default::default()).unwrap().0
        };
        // the way's own middle line: that of its mesh
        let plants = |tag: &str, name: &str| {
            let scene = run(tag);
            let road = scene
                .parts
                .iter()
                .find(|p| p.name.starts_with("road"))
                .unwrap();
            let (lo, hi) = road.mesh.bounds().unwrap();
            let mid = (lo[0] + hi[0]) / 2.0;
            let part = scene.parts.iter().filter(|p| p.name.starts_with(name));
            let all: Vec<f32> = part
                .flat_map(|p| p.mesh.positions.iter().map(|v| (v[0] - mid).abs()))
                .collect();
            assert!(all.iter().all(|d| *d > 0.9), "{name} on the path");
            all.len()
        };
        assert!(plants("<tag k=\"landuse\" v=\"flowerbed\"/>", "flowers_") > 1000);
        assert!(plants("<tag k=\"natural\" v=\"scrub\"/>", "shrubs") > 200);
        assert!(plants("<tag k=\"natural\" v=\"shrubbery\"/>", "shrubs") > 1000);
    }
}
