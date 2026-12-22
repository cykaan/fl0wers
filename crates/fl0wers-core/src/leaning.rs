// SPDX-License-Identifier: MIT OR Apache-2.0
//! Towers known to lean. The map has no tag for it, but it says which tower stands there
//! (`wikidata`), and how far these lean has been measured. No guess, then, but not from the
//! map either: counted apart, and `--no-known-leans` stands them upright.

use crate::build::Scene;
use crate::osm::Tags;

type P2 = [f64; 2];

pub const COUNT: &str = "towers leaning as measured, not from the map (--no-known-leans)";

/// Wikidata id, degrees off the vertical, and which way (clockwise from north).
/// Pisa: 3.97 degrees to the south since the works of 1993-2001.
const KNOWN: [(&str, f64, f64); 1] = [("Q39054", 3.97, 180.0)];

/// How far the tower of these tags leans: metres east and north for each metre up.
pub fn of(t: &Tags) -> Option<P2> {
    let id = t.get("wikidata")?;
    let (_, angle, way) = KNOWN.iter().find(|k| k.0 == id)?;
    let (s, c) = way.to_radians().sin_cos();
    let k = angle.to_radians().tan();
    Some([k * s, k * c])
}

/// Lean everything built within `r` of `c` over the ground at `z`: each level moves sideways
/// and keeps its height.
pub fn lean(scene: &mut Scene, c: P2, r: f64, z: f64, by: P2) {
    const BUILT: [&str; 7] = [
        "walls_",
        "roofs_",
        "facade_",
        "parapets_",
        "rooftop_",
        "domes",
        "interior_",
    ];
    for part in &mut scene.parts {
        if !BUILT.iter().any(|b| part.name.starts_with(b)) {
            continue;
        }
        // a face that reaches out of the circle is a neighbour's, and stays whole
        let inside = |p: &[f32; 3]| (p[0] as f64 - c[0]).hypot(p[1] as f64 - c[1]) <= r;
        let m = &mut part.mesh;
        let mut own: Vec<bool> = m.positions.iter().map(inside).collect();
        for face in m.indices.chunks(3) {
            if face.iter().any(|&i| !own[i as usize]) {
                face.iter().for_each(|&i| own[i as usize] = false);
            }
        }
        for (p, own) in m.positions.iter_mut().zip(own) {
            let up = p[2] as f64 - z;
            if own && up > 0.0 {
                p[0] += (up * by[0]) as f32;
                p[1] += (up * by[1]) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{material, Part};
    use crate::mesh::Mesh;

    #[test]
    fn pisa_leans_to_the_south_and_its_neighbours_do_not() {
        let t: Tags = [("wikidata".to_string(), "Q39054".to_string())].into();
        let by = of(&t).unwrap();
        assert!(by[0].abs() < 1e-9 && (by[1] + 0.0694).abs() < 1e-3);
        assert!(of(&Tags::new()).is_none());
        let mut m = Mesh::default();
        for x in [0.0, 50.0] {
            m.tri([x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 0.0, 50.0]);
        }
        // a neighbour's wall that comes within the circle
        m.quad(
            [5.0, 1.0, 0.0],
            [20.0, 1.0, 0.0],
            [20.0, 1.0, 30.0],
            [5.0, 1.0, 30.0],
        );
        let mut scene = Scene::default();
        scene.parts.push(Part {
            name: "walls_ffffff".into(),
            material: material("wall", [1.0; 3], 0.9),
            mesh: m,
        });
        lean(&mut scene, [0.0, 0.0], 9.0, 0.0, by);
        let p = &scene.parts[0].mesh.positions;
        assert!(
            (p[2][1] + 3.47).abs() < 0.02 && p[2][2] == 50.0,
            "{:?}",
            p[2]
        );
        assert_eq!((p[0][1], p[5][1]), (0.0, 0.0));
        assert!(p[6..].iter().all(|q| q[1] == 1.0));
    }
}
