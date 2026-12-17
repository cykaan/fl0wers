// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tree species: shape, size and colour by what the map says (species, genus, leaf type),
//! the climate (latitude) and a little chance, so a park is a mix rather than a row of cones.
//! Each species is its own scene node (`trees_<species>`), plus trunks, so a game can swap in
//! its own tree models per species.

use crate::mesh::{normal, Mesh};
use crate::osm::Tags;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Species {
    /// Plane, linden, oak, maple, chestnut, ash, horse chestnut: a broad round crown.
    Broadleaf,
    /// Pine, spruce, fir, cedar: tiers of cones.
    Conifer,
    /// Stone pine (fıstık çamı): a flat umbrella crown on a tall bare trunk.
    StonePine,
    /// Lombardy poplar (kavak): tall and narrow.
    Poplar,
    /// Italian cypress (servi): a dark green spindle.
    Cypress,
    /// Birch: white trunk, light oval crown.
    Birch,
    /// Olive, fig, fruit trees: short trunk, low wide crown.
    Olive,
    /// Weeping willow (söğüt): wide crown with a drooping skirt.
    Willow,
    /// Palms: a slim curved trunk and a fan of fronds.
    Palm,
    /// Dead or winter-bare: trunk and branches only.
    Bare,
}

impl Species {
    pub fn name(self) -> &'static str {
        match self {
            Species::Broadleaf => "broadleaf",
            Species::Conifer => "conifer",
            Species::StonePine => "stone_pine",
            Species::Poplar => "poplar",
            Species::Cypress => "cypress",
            Species::Birch => "birch",
            Species::Olive => "olive",
            Species::Willow => "willow",
            Species::Palm => "palm",
            Species::Bare => "bare",
        }
    }

    pub fn all() -> [Species; 10] {
        use Species::*;
        [
            Broadleaf, Conifer, StonePine, Poplar, Cypress, Birch, Olive, Willow, Palm, Bare,
        ]
    }

    /// Typical height in metres.
    fn height(self) -> f64 {
        match self {
            Species::Broadleaf => 10.0,
            Species::Conifer => 12.0,
            Species::StonePine => 11.0,
            Species::Poplar => 18.0,
            Species::Cypress => 12.0,
            Species::Birch => 9.0,
            Species::Olive => 5.0,
            Species::Willow => 9.0,
            Species::Palm => 9.0,
            Species::Bare => 8.0,
        }
    }

    /// Leaf colour in summer.
    fn summer(self) -> [f32; 3] {
        match self {
            Species::Broadleaf => [0.3, 0.46, 0.2],
            Species::Conifer => [0.16, 0.32, 0.18],
            Species::StonePine => [0.22, 0.36, 0.2],
            Species::Poplar => [0.34, 0.5, 0.22],
            Species::Cypress => [0.12, 0.26, 0.14],
            Species::Birch => [0.45, 0.6, 0.26],
            Species::Olive => [0.48, 0.55, 0.38],
            Species::Willow => [0.48, 0.6, 0.27],
            Species::Palm => [0.38, 0.52, 0.2],
            Species::Bare => [0.3, 0.24, 0.18],
        }
    }

    /// Loses its leaves in winter.
    fn deciduous(self) -> bool {
        matches!(
            self,
            Species::Broadleaf | Species::Poplar | Species::Birch | Species::Willow
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Season {
    #[default]
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn parse(s: &str) -> Option<Season> {
        Some(match s.to_lowercase().as_str() {
            "summer" | "yaz" | "spring" | "ilkbahar" | "bahar" => Season::Summer,
            "autumn" | "fall" | "sonbahar" | "güz" | "guz" => Season::Autumn,
            "winter" | "kış" | "kis" => Season::Winter,
            _ => return None,
        })
    }
}

/// Leaf colour of a species in a season (autumn varies tree by tree).
pub fn leaf_colour(sp: Species, season: Season, pick: f64) -> [f32; 3] {
    let c = sp.summer();
    if season == Season::Autumn && sp.deciduous() {
        let autumn = [
            [0.78, 0.5, 0.16],
            [0.7, 0.3, 0.12],
            [0.82, 0.66, 0.22],
            [0.55, 0.42, 0.18],
        ];
        return autumn[((pick * 4.0) as usize).min(3)];
    }
    c
}

/// 0..1 for a tree at (x, y): keyed on its real position (stable across areas and tiles).
fn phash(x: f64, y: f64, salt: u64) -> f64 {
    crate::seed::unit(crate::seed::key_xy(x, y) ^ salt.rotate_left(40), "tree")
}

fn hash(x: f64, y: f64, seed: u64) -> f64 {
    let s = (x * 12.9898 + y * 78.233 + seed as f64 * 0.618).sin() * 43758.5453;
    s - s.floor()
}

/// Which species a tree is: from its tags (species, genus, taxon, leaf type), else a mix for
/// the climate at `lat`, chosen per position so it is stable from build to build.
/// `alt`: ground height above sea level when known; it cools the climate by 0.65 degC per
/// 100 m, so slopes change from Mediterranean or lowland mixes to mountain conifers.
pub fn species_for(t: &Tags, x: f64, y: f64, lat: f64, lon: f64, alt: Option<f64>) -> Species {
    let txt = [
        "species",
        "genus",
        "taxon",
        "species:en",
        "species:tr",
        "genus:en",
        "name",
    ]
    .iter()
    .filter_map(|k| t.get(*k))
    .map(|s| s.to_lowercase())
    .collect::<Vec<_>>()
    .join(" ");
    let has = |w: &[&str]| w.iter().any(|x| txt.contains(x));
    // the fruit trees Fl0wers plants in orchards (no species of their own): exactly this
    // value, so no name merely containing "fruit" is caught
    if t.get("species:en")
        .is_some_and(|s| s.eq_ignore_ascii_case("fruit tree"))
        && !t.contains_key("species")
        && !t.contains_key("genus")
    {
        return Species::Olive;
    }
    if has(&[
        "pinus pinea",
        "stone pine",
        "fıstık çamı",
        "fistik cami",
        "umbrella pine",
    ]) {
        return Species::StonePine;
    }
    if has(&["cupressus", "cypress", "servi", "selvi"]) {
        return Species::Cypress;
    }
    if has(&["populus", "poplar", "kavak"]) {
        return Species::Poplar;
    }
    if has(&["salix", "willow", "söğüt", "sogut"]) {
        return Species::Willow;
    }
    if has(&["betula", "birch", "huş"]) {
        return Species::Birch;
    }
    if has(&[
        "olea", "olive", "zeytin", "ficus", "incir", "prunus", "malus", "pyrus", "citrus", "erik",
        "elma", "kayısı", "kiraz",
    ]) {
        return Species::Olive;
    }
    if has(&[
        "phoenix",
        "washingtonia",
        "palm",
        "trachycarpus",
        "chamaerops",
        "hurma",
    ]) {
        return Species::Palm;
    }
    if has(&[
        "pinus", "picea", "abies", "cedrus", "larix", "pine", "spruce", "fir", "cedar", "çam",
        "cam ", "sedir", "ladin", "köknar",
    ]) {
        return Species::Conifer;
    }
    if has(&[
        "platanus",
        "tilia",
        "quercus",
        "acer",
        "aesculus",
        "fraxinus",
        "ulmus",
        "castanea",
        "robinia",
        "çınar",
        "ıhlamur",
        "meşe",
        "akçaağaç",
        "kestane",
        "dişbudak",
        "karaağaç",
        "akasya",
    ]) {
        return Species::Broadleaf;
    }
    let r = phash(x, y, 7);
    match t.get("leaf_type").map(|s| s.as_str()) {
        Some("needleleaved") => {
            return if lat < 41.5 && r < 0.3 {
                Species::StonePine
            } else {
                Species::Conifer
            };
        }
        Some("broadleaved") => {
            return if r < 0.7 {
                Species::Broadleaf
            } else if r < 0.82 {
                Species::Birch
            } else if r < 0.92 {
                Species::Poplar
            } else {
                Species::Willow
            };
        }
        _ => {}
    }
    // no word on it: a mix for the climate
    // Mediterranean climate: the south coast and further south, and the Aegean coast; inland
    // Anatolia (Ankara, Malatya, Konya) is continental. Rough, by position only.
    let coast = lat < 37.3 || (lat < 39.5 && (-10.0..28.5).contains(&lon)) || lat < 36.0;
    // rough mean yearly temperature: by latitude at sea level, minus the lapse rate
    let temp = mean_temperature(lat, alt.unwrap_or(0.0));
    let warm = coast && temp >= 15.0;
    let table: &[(f64, Species)] = if temp < 4.0 {
        // near the tree line: spruce, fir, birch
        &[(0.8, Species::Conifer), (1.0, Species::Birch)]
    } else if temp < 8.5 {
        // mountain forest
        &[
            (0.55, Species::Conifer),
            (0.80, Species::Broadleaf),
            (0.93, Species::Birch),
            (1.00, Species::Willow),
        ]
    } else if warm && temp < 17.5 {
        // Mediterranean but too cool for palms
        &[
            (0.32, Species::Broadleaf),
            (0.47, Species::Olive),
            (0.60, Species::Cypress),
            (0.80, Species::StonePine),
            (0.90, Species::Conifer),
            (1.00, Species::Poplar),
        ]
    } else if warm {
        &[
            (0.30, Species::Broadleaf),
            (0.45, Species::Olive),
            (0.58, Species::Cypress),
            (0.70, Species::StonePine),
            (0.80, Species::Palm),
            (0.90, Species::Conifer),
            (1.00, Species::Poplar),
        ]
    } else {
        &[
            (0.42, Species::Broadleaf),
            (0.60, Species::Conifer),
            (0.70, Species::Poplar),
            (0.78, Species::Birch),
            (0.85, Species::Cypress),
            (0.91, Species::StonePine),
            (0.96, Species::Olive),
            (1.00, Species::Willow),
        ]
    };
    table
        .iter()
        .find(|(p, _)| r <= *p)
        .map(|x| x.1)
        .unwrap_or(Species::Broadleaf)
}

/// Mean yearly temperature (degC), roughly: about 27 at 20 deg latitude falling 0.42 per
/// degree towards the poles, and 0.65 per 100 m of height.
pub fn mean_temperature(lat: f64, alt: f64) -> f64 {
    27.0 - 0.42 * (lat.abs() - 20.0).max(0.0) - 0.0065 * alt.max(0.0)
}

/// Height for a tree of this species here: the tag if any, else typical, varied by position.
pub fn height_for(sp: Species, tagged: Option<f64>, x: f64, y: f64) -> f64 {
    tagged.unwrap_or_else(|| sp.height() * (0.75 + 0.5 * phash(x, y, 3)))
}

fn v(x: f64, y: f64, z: f64) -> [f32; 3] {
    [x as f32, y as f32, z as f32]
}

/// A tapered prism between two points (trunks, branches): `n` sides, radii r0 -> r1.
fn limb(m: &mut Mesh, a: [f64; 3], b: [f64; 3], r0: f64, r1: f64, n: usize) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
    let w = [d[0] / l, d[1] / l, d[2] / l];
    // any vector across the limb
    let up = if w[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let mut u = [
        w[1] * up[2] - w[2] * up[1],
        w[2] * up[0] - w[0] * up[2],
        w[0] * up[1] - w[1] * up[0],
    ];
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    u = [u[0] / ul, u[1] / ul, u[2] / ul];
    let s = [
        w[1] * u[2] - w[2] * u[1],
        w[2] * u[0] - w[0] * u[2],
        w[0] * u[1] - w[1] * u[0],
    ];
    let ring = |c: [f64; 3], r: f64| -> Vec<[f32; 3]> {
        (0..n)
            .map(|i| {
                let t = i as f64 / n as f64 * std::f64::consts::TAU;
                let (cs, sn) = (t.cos() * r, t.sin() * r);
                v(
                    c[0] + u[0] * cs + s[0] * sn,
                    c[1] + u[1] * cs + s[1] * sn,
                    c[2] + u[2] * cs + s[2] * sn,
                )
            })
            .collect()
    };
    let (ra, rb) = (ring(a, r0), ring(b, r1));
    for i in 0..n {
        let j = (i + 1) % n;
        m.quad(ra[i], ra[j], rb[j], rb[i]);
    }
}

/// A low-poly ellipsoid crown centred at c with radii rx (across) and rz (up), squashed or
/// stretched; `wobble` roughens the outline per vertex.
fn blob(m: &mut Mesh, c: [f64; 3], rx: f64, rz: f64, wobble: f64, seed: f64) {
    let (nu, nv) = (8usize, 5usize);
    let mut pts = vec![[0.0f32; 3]; nu * (nv - 1) + 2];
    let top = nu * (nv - 1);
    pts[top] = v(c[0], c[1], c[2] + rz);
    pts[top + 1] = v(c[0], c[1], c[2] - rz * 0.85);
    for j in 1..nv {
        let phi = j as f64 / nv as f64 * std::f64::consts::PI;
        for i in 0..nu {
            let th = i as f64 / nu as f64 * std::f64::consts::TAU + (j % 2) as f64 * 0.39;
            let k = 1.0 + wobble * (hash(i as f64 + seed, j as f64, 11) - 0.5);
            let r = rx * phi.sin() * k;
            pts[(j - 1) * nu + i] = v(
                c[0] + r * th.cos(),
                c[1] + r * th.sin(),
                c[2] + rz * phi.cos() * k,
            );
        }
    }
    let p = |j: usize, i: usize| pts[(j - 1) * nu + (i % nu)];
    for i in 0..nu {
        m.tri(pts[top], p(1, i), p(1, i + 1));
        m.tri(pts[top + 1], p(nv - 1, i + 1), p(nv - 1, i));
        for j in 1..nv - 1 {
            m.quad(p(j, i), p(j + 1, i), p(j + 1, i + 1), p(j, i + 1));
        }
    }
    // make sure faces point outwards: flip any facing the centre
    let cc = v(c[0], c[1], c[2]);
    let n = m.indices.len();
    let mut k = n.saturating_sub(nu * 2 * 3 + (nv - 2) * nu * 6);
    while k + 2 < n {
        let (a, b, d) = (
            m.indices[k] as usize,
            m.indices[k + 1] as usize,
            m.indices[k + 2] as usize,
        );
        let nn = normal(m.positions[a], m.positions[b], m.positions[d]);
        let mid = [
            (m.positions[a][0] + m.positions[b][0] + m.positions[d][0]) / 3.0 - cc[0],
            (m.positions[a][1] + m.positions[b][1] + m.positions[d][1]) / 3.0 - cc[1],
            (m.positions[a][2] + m.positions[b][2] + m.positions[d][2]) / 3.0 - cc[2],
        ];
        if nn[0] * mid[0] + nn[1] * mid[1] + nn[2] * mid[2] < 0.0 {
            m.indices.swap(k + 1, k + 2);
            let fl = [-nn[0], -nn[1], -nn[2]];
            for q in [a, b, d] {
                m.normals[q] = fl;
            }
        }
        k += 3;
    }
}

/// A cone from radius r at z0 to a point at z1 (conifer tiers, cypress tips).
#[allow(clippy::too_many_arguments)]
fn cone(m: &mut Mesh, x: f64, y: f64, z0: f64, z1: f64, r: f64, n: usize, twist: f64) {
    let apex = v(x, y, z1);
    let ring: Vec<[f32; 3]> = (0..n)
        .map(|i| {
            let t = twist + i as f64 / n as f64 * std::f64::consts::TAU;
            v(x + r * t.cos(), y + r * t.sin(), z0)
        })
        .collect();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        m.tri(a, b, apex);
        m.tri(b, a, v(x, y, z0));
    }
}

/// One tree: (trunk mesh, crown mesh). `bare` drops the leaves (winter, dead).
pub fn tree(sp: Species, x: f64, y: f64, z: f64, h: f64, bare: bool) -> (Mesh, Mesh) {
    let (mut trunk, mut crown) = (Mesh::default(), Mesh::default());
    let r = phash(x, y, 5);
    let tw = r * std::f64::consts::TAU;
    let tr = (0.08 + h * 0.018).min(0.45);
    match sp {
        Species::Conifer => {
            limb(&mut trunk, [x, y, z], [x, y, z + h * 0.35], tr, tr * 0.8, 6);
            if !bare || !sp.deciduous() {
                let tiers = 3;
                for i in 0..tiers {
                    let f = i as f64 / tiers as f64;
                    let z0 = z + h * (0.2 + f * 0.27);
                    let z1 = z0 + h * (0.5 - f * 0.08);
                    let rr = h * 0.27 * (1.0 - f * 0.3);
                    cone(
                        &mut crown,
                        x,
                        y,
                        z0,
                        z1.min(z + h),
                        rr,
                        8,
                        tw + i as f64 * 0.4,
                    );
                }
            }
        }
        Species::StonePine => {
            // a bare, slightly leaning trunk and a flat umbrella on top
            let lean = [(r - 0.5) * h * 0.12, (phash(x, y, 2) - 0.5) * h * 0.12];
            let top = [x + lean[0], y + lean[1], z + h * 0.72];
            limb(&mut trunk, [x, y, z], top, tr * 1.1, tr * 0.7, 6);
            if !bare {
                blob(
                    &mut crown,
                    [top[0], top[1], z + h * 0.84],
                    h * 0.42,
                    h * 0.14,
                    0.35,
                    r * 10.0,
                );
            }
        }
        Species::Poplar => {
            limb(&mut trunk, [x, y, z], [x, y, z + h * 0.3], tr, tr * 0.8, 6);
            if !bare {
                blob(
                    &mut crown,
                    [x, y, z + h * 0.6],
                    h * 0.1,
                    h * 0.42,
                    0.2,
                    r * 10.0,
                );
            } else {
                limb(
                    &mut trunk,
                    [x, y, z + h * 0.3],
                    [x, y, z + h * 0.95],
                    tr * 0.8,
                    0.03,
                    5,
                );
            }
        }
        Species::Cypress => {
            limb(&mut trunk, [x, y, z], [x, y, z + h * 0.12], tr, tr * 0.9, 6);
            blob(
                &mut crown,
                [x, y, z + h * 0.5],
                h * 0.09,
                h * 0.42,
                0.12,
                r * 10.0,
            );
            cone(&mut crown, x, y, z + h * 0.82, z + h, h * 0.05, 6, tw);
        }
        Species::Birch => {
            limb(
                &mut trunk,
                [x, y, z],
                [x, y, z + h * 0.85],
                tr * 0.7,
                tr * 0.35,
                6,
            );
            if !bare {
                blob(
                    &mut crown,
                    [x, y, z + h * 0.62],
                    h * 0.2,
                    h * 0.3,
                    0.3,
                    r * 10.0,
                );
            }
        }
        Species::Olive => {
            let top = [x + (r - 0.5) * 0.6, y, z + h * 0.4];
            limb(&mut trunk, [x, y, z], top, tr * 1.3, tr * 0.9, 6);
            if !bare {
                blob(
                    &mut crown,
                    [top[0], top[1], z + h * 0.62],
                    h * 0.42,
                    h * 0.27,
                    0.45,
                    r * 10.0,
                );
            }
        }
        Species::Willow => {
            limb(&mut trunk, [x, y, z], [x, y, z + h * 0.45], tr * 1.2, tr, 6);
            if !bare {
                blob(
                    &mut crown,
                    [x, y, z + h * 0.68],
                    h * 0.4,
                    h * 0.3,
                    0.3,
                    r * 10.0,
                );
                // the drooping skirt: a hanging ring of leaves
                let n = 10;
                let (rr, z0, z1) = (h * 0.42, z + h * 0.18, z + h * 0.62);
                for i in 0..n {
                    let a0 = tw + i as f64 / n as f64 * std::f64::consts::TAU;
                    let a1 = tw + (i + 1) as f64 / n as f64 * std::f64::consts::TAU;
                    let lo = z0 + (hash(i as f64, r, 4) * 0.8);
                    let (p0, p1) = (
                        [x + rr * a0.cos(), y + rr * a0.sin()],
                        [x + rr * a1.cos(), y + rr * a1.sin()],
                    );
                    crown.quad(
                        v(p0[0], p0[1], lo),
                        v(p1[0], p1[1], lo),
                        v(p1[0] * 0.9 + x * 0.1, p1[1] * 0.9 + y * 0.1, z1),
                        v(p0[0] * 0.9 + x * 0.1, p0[1] * 0.9 + y * 0.1, z1),
                    );
                    crown.quad(
                        v(p1[0], p1[1], lo),
                        v(p0[0], p0[1], lo),
                        v(p0[0] * 0.9 + x * 0.1, p0[1] * 0.9 + y * 0.1, z1),
                        v(p1[0] * 0.9 + x * 0.1, p1[1] * 0.9 + y * 0.1, z1),
                    );
                }
            }
        }
        Species::Palm => {
            // a slim curved trunk in three pieces
            let bend = [(r - 0.5) * 1.2, (phash(x, y, 9) - 0.5) * 1.2];
            let mut prev = [x, y, z];
            for k in 1..=3 {
                let f = k as f64 / 3.0;
                let p = [x + bend[0] * f * f, y + bend[1] * f * f, z + h * f];
                limb(
                    &mut trunk,
                    prev,
                    p,
                    tr * (1.0 - 0.15 * (k - 1) as f64),
                    tr * (0.85 - 0.15 * (k - 1) as f64),
                    6,
                );
                prev = p;
            }
            if !bare {
                let n = 8;
                for i in 0..n {
                    let a = tw + i as f64 / n as f64 * std::f64::consts::TAU;
                    let (dx, dy) = (a.cos(), a.sin());
                    let len = h * 0.42;
                    let mid = [
                        prev[0] + dx * len * 0.5,
                        prev[1] + dy * len * 0.5,
                        prev[2] + h * 0.04,
                    ];
                    let tip = [prev[0] + dx * len, prev[1] + dy * len, prev[2] - h * 0.18];
                    let w = h * 0.07;
                    let (sx, sy) = (-dy * w, dx * w);
                    for (pa, pb) in [(prev, mid), (mid, tip)] {
                        let q = [
                            v(pa[0] - sx * 0.3, pa[1] - sy * 0.3, pa[2]),
                            v(pb[0] - sx, pb[1] - sy, pb[2]),
                            v(pb[0] + sx, pb[1] + sy, pb[2]),
                            v(pa[0] + sx * 0.3, pa[1] + sy * 0.3, pa[2]),
                        ];
                        crown.quad(q[0], q[1], q[2], q[3]);
                        crown.quad(q[3], q[2], q[1], q[0]);
                    }
                }
            }
        }
        Species::Broadleaf | Species::Bare => {
            limb(
                &mut trunk,
                [x, y, z],
                [x, y, z + h * 0.45],
                tr * 1.1,
                tr * 0.85,
                6,
            );
            if bare || sp == Species::Bare {
                // a few branches reaching up and out
                for i in 0..5 {
                    let a = tw + i as f64 * 1.26;
                    let base = [x, y, z + h * (0.35 + 0.08 * (i % 3) as f64)];
                    let tip = [
                        x + a.cos() * h * 0.3,
                        y + a.sin() * h * 0.3,
                        z + h * (0.75 + 0.05 * (i % 2) as f64),
                    ];
                    limb(&mut trunk, base, tip, tr * 0.45, 0.025, 4);
                }
                limb(
                    &mut trunk,
                    [x, y, z + h * 0.45],
                    [x, y, z + h * 0.95],
                    tr * 0.7,
                    0.03,
                    5,
                );
            } else {
                // a main crown and one or two side lobes, so no two look alike
                blob(
                    &mut crown,
                    [x, y, z + h * 0.66],
                    h * 0.34,
                    h * 0.3,
                    0.35,
                    r * 10.0,
                );
                let lobes = 1 + (r * 2.99) as usize;
                for i in 0..lobes {
                    let a = tw + i as f64 * 2.1;
                    blob(
                        &mut crown,
                        [
                            x + a.cos() * h * 0.2,
                            y + a.sin() * h * 0.2,
                            z + h * (0.58 + 0.08 * i as f64),
                        ],
                        h * 0.22,
                        h * 0.2,
                        0.3,
                        r * 10.0 + i as f64,
                    );
                }
            }
        }
    }
    (trunk, crown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_from_tags_and_mix() {
        let t =
            |k: &str, v: &str| -> Tags { [(k.to_string(), v.to_string())].into_iter().collect() };
        assert_eq!(
            species_for(&t("genus", "Platanus"), 0.0, 0.0, 40.0, 32.0, None),
            Species::Broadleaf
        );
        assert_eq!(
            species_for(&t("species", "Pinus pinea"), 0.0, 0.0, 40.0, 32.0, None),
            Species::StonePine
        );
        assert_eq!(
            species_for(&t("species:tr", "Servi"), 0.0, 0.0, 40.0, 32.0, None),
            Species::Cypress
        );
        assert_eq!(
            species_for(&t("leaf_type", "needleleaved"), 1.0, 2.0, 45.0, 32.0, None),
            Species::Conifer
        );
        // untagged: a mix, and no palms in a cold city
        let mut kinds = std::collections::BTreeSet::new();
        for i in 0..400 {
            let s = species_for(
                &Tags::new(),
                i as f64 * 7.3,
                i as f64 * 3.1,
                39.9,
                32.8,
                None,
            );
            assert_ne!(s, Species::Palm);
            kinds.insert(s);
        }
        assert!(kinds.len() >= 5, "{kinds:?}");
        // every species builds a trunk and (in leaf) a crown
        for sp in Species::all() {
            let (t, c) = tree(sp, 0.0, 0.0, 0.0, 10.0, false);
            assert!(!t.indices.is_empty(), "{sp:?}");
            if sp != Species::Bare {
                assert!(!c.indices.is_empty(), "{sp:?}");
                let (lo, hi) = c.bounds().unwrap();
                assert!(hi[2] <= 10.5 && lo[2] > 0.5, "{sp:?} {lo:?} {hi:?}");
            }
        }
    }

    #[test]
    fn mountains_get_conifers() {
        let share = |alt: Option<f64>| {
            (0..400)
                .filter(|i| {
                    let s = species_for(
                        &Tags::new(),
                        *i as f64 * 7.3,
                        *i as f64 * 3.1,
                        39.9,
                        41.3,
                        alt,
                    );
                    s == Species::Conifer
                })
                .count()
        };
        assert!(
            share(Some(2000.0)) > 2 * share(Some(900.0)),
            "{} {}",
            share(Some(2000.0)),
            share(Some(900.0))
        );
        // the Antalya coast has palms at sea level, not at 1200 m
        let palms = |alt: f64| {
            (0..400)
                .filter(|i| {
                    species_for(
                        &Tags::new(),
                        *i as f64 * 5.1,
                        *i as f64 * 1.7,
                        36.9,
                        30.7,
                        Some(alt),
                    ) == Species::Palm
                })
                .count()
        };
        assert!(palms(10.0) > 0 && palms(1200.0) == 0);
    }
}
