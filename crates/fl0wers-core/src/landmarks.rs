// SPDX-License-Identifier: MIT OR Apache-2.0
//! Famous buildings whose form no tag of the map can tell: a sail, a gilded shrine, a palace
//! with a mosque in it.
//!
//! The map says which building stands there (`wikidata`) and gives its outline; the form is
//! from published descriptions, named beside each. Not from the map, then, and not a guess
//! about an unknown building either: counted apart, and `--no-known-landmarks` draws the
//! outline as any other.

use crate::balyan::Work;
use crate::mesh::{self, Mesh};
use crate::monuments::Monument;
use crate::ortakoy::Shore;
use crate::osm::Tags;
use crate::palaces::Palace;
use crate::roof::{self, P2};
use crate::wonders::Wonder;

pub const COUNT: &str =
    "famous buildings in their own shape, not from the map (--no-known-landmarks)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landmark {
    BurjAlArab,
    GoldenTemple,
    IshakPasha,
    SydneyOpera,
    TajMahal,
    GalataTower,
    Palace(Palace),
    Balyan(Work),
    Shore(Shore),
    RumeliHisari,
    Monument(Monument),
    Wonder(Wonder),
}

impl Landmark {
    /// Whether it is drawn in place of the parts the map has, however many: they give its
    /// plan (the opera house) but not its form.
    pub fn over_parts(self) -> bool {
        matches!(
            self,
            Landmark::SydneyOpera | Landmark::Monument(Monument::Anitkabir)
        )
    }

    /// Whether it only adds to what the map draws, which stays.
    pub fn adds(self) -> bool {
        matches!(
            self,
            Landmark::TajMahal
                | Landmark::Monument(Monument::Liberty)
                | Landmark::Wonder(Wonder::Atakule)
        )
    }

    /// Parts of the map that what it adds stands in for.
    pub fn stands_for(self, t: &Tags) -> bool {
        // (the great dome, as a half ball, and its finial)
        let high = t.get("height").map(String::as_str);
        match self {
            Landmark::TajMahal => matches!(high, Some("60" | "68")),
            // (the tower as one fat cylinder)
            Landmark::Wonder(Wonder::Atakule) => high == Some("125"),
            _ => false,
        }
    }
}

/// The Guggenheim in Bilbao, whose parts get their skin and tops from `skin`.
pub fn is_guggenheim_bilbao(t: &Tags) -> bool {
    t.get("wikidata").is_some_and(|w| w == "Q179199")
}

/// Ten galleries of the Guggenheim in Bilbao are square and clad in limestone, nine are curved
/// and clad in titanium (archdaily.com, AD Classics), which the map does not say: tags for a
/// part with this outline, which stands `out` (radians from north, clockwise) of the middle.
pub fn skin(ring: &[P2], out: f64, t: &mut Tags) {
    let mut put = |k: &str, v: String| {
        t.entry(k.into()).or_insert(v);
    };
    put("windows", "no".into());
    if is_square(ring) {
        put("building:colour", "#d3bd94".into());
        put("roof:colour", "#b9ab90".into());
    } else {
        put("building:colour", "#b4b1a9".into());
        put("roof:colour", "#c3c1ba".into());
        // the petals of the flower open outwards: their tops fall away from the middle
        put("roof:shape", "skillion".into());
        put("roof:height", "6".into());
        put(
            "roof:direction",
            format!("{:.0}", out.to_degrees().rem_euclid(360.0)),
        );
    }
}

/// Whether nearly all of an outline runs along or across its longest wall, however many corners
/// it was traced with.
fn is_square(ring: &[P2]) -> bool {
    let ring = roof::simplify(ring);
    let n = ring.len();
    let sides: Vec<(P2, f64)> = (0..n).map(|k| unit(ring[k], ring[(k + 1) % n])).collect();
    let Some((u, _)) = sides.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return false;
    };
    let (mut all, mut squared) = (0.0, 0.0);
    for (v, l) in &sides {
        all += l;
        let (c, s) = (u[0] * v[0] + u[1] * v[1], u[0] * v[1] - u[1] * v[0]);
        // (within 8 degrees)
        if c.abs().min(s.abs()) < 0.14 {
            squared += l;
        }
    }
    squared > 0.8 * all
}

/// The great gates of Dolmabahçe, which have a way through.
pub fn is_gate(t: &Tags) -> bool {
    let gate = |w| matches!(w, Work::TreasuryGate | Work::SultansGate);
    t.contains_key("building")
        && t.get("name")
            .is_some_and(|n| crate::balyan::named(n).is_some_and(gate))
}

/// Known, but mapped with no `building`: the sea kiosks of Beylerbeyi, museums to the map,
/// the fountain of Küçüksu, and the Redeemer of Rio.
pub fn unmarked(t: &Tags) -> bool {
    !t.contains_key("building")
        && (t.contains_key("tourism") || t.contains_key("amenity"))
        && matches!(
            of(t),
            Some(
                Landmark::Balyan(Work::SeaKiosk)
                    | Landmark::Shore(Shore::Fountain)
                    | Landmark::Monument(Monument::Redeemer)
            )
        )
}

pub fn of(t: &Tags) -> Option<Landmark> {
    // (the three buildings that make up Dolmabahçe have no number of their own, but a name)
    let name = t.get("name").map_or("", String::as_str);
    if name.starts_with("Dolmabahçe Sarayı") && t.get("building").is_some_and(|b| b == "palace") {
        return Some(Landmark::Palace(if name.contains("Muayede") {
            Palace::Hall
        } else if name.contains("Harem") {
            Palace::Harem
        } else {
            Palace::Mabeyn
        }));
    }
    if let Some(w) = crate::balyan::named(name) {
        return Some(Landmark::Balyan(w));
    }
    if let Some(w) = crate::wonders::named(name).filter(|_| t.contains_key("building")) {
        return Some(Landmark::Wonder(w));
    }
    if name == "Anıtkabir Şeref Holü" {
        return Some(Landmark::Monument(Monument::Anitkabir));
    }
    // (the chapel in the pedestal is what has an outline)
    if t.get("seamark:name")
        .is_some_and(|n| n == "Cristo Redentor")
        && t.get("religion").is_some_and(|r| r == "christian")
    {
        return Some(Landmark::Monument(Monument::Redeemer));
    }
    if t.get("castle_type").is_some_and(|c| c == "shiro") && t.contains_key("building") {
        return Some(Landmark::Monument(Monument::Keep));
    }
    if name == "Mihrişah Sultan Çeşmesi" && t.get("amenity").is_some_and(|a| a == "fountain") {
        return Some(Landmark::Shore(Shore::Fountain));
    }
    match t.get("wikidata")?.as_str() {
        "Q9202" => Some(Landmark::Monument(Monument::Liberty)),
        "Q90801" => Some(Landmark::RumeliHisari),
        "Q176380" => Some(Landmark::Shore(Shore::Mosque)),
        "Q2073624" => Some(Landmark::Shore(Shore::Mansion)),
        "Q1755906" => Some(Landmark::Palace(Palace::Kucuksu)),
        "Q1818013" => Some(Landmark::Balyan(Work::ClockTower)),
        "Q794349" => Some(Landmark::Palace(Palace::Beylerbeyi)),
        // the heir's quarters of Dolmabahçe, a museum of painting
        "Q20051041" => Some(Landmark::Palace(Palace::Harem)),
        "Q273225" => Some(Landmark::Palace(Palace::Ciragan)),
        "Q62939" => Some(Landmark::BurjAlArab),
        "Q180422" => Some(Landmark::GoldenTemple),
        "Q1501534" => Some(Landmark::IshakPasha),
        "Q45178" => Some(Landmark::SydneyOpera),
        "Q9141" => Some(Landmark::TajMahal),
        "Q91274" => Some(Landmark::GalataTower),
        _ => None,
    }
}

/// What the builder may ask of the map round the building.
pub struct Site<'a> {
    pub outer: &'a [P2],
    pub holes: &'a [Vec<P2>],
    /// Other outlines within it (a restaurant, a mosque) with their tags.
    pub inside: &'a [(&'a Tags, Vec<P2>)],
    pub xy: &'a dyn Fn(f64, f64) -> P2,
    /// The height of the ground there.
    pub ground: &'a dyn Fn(P2) -> f64,
    /// How high it is, where the map says so.
    pub height: Option<f64>,
}

/// A part: material name, colour, roughness.
pub type Skin = (&'static str, [f32; 3], f32);

#[derive(Default)]
pub struct Built(pub Vec<(Skin, Mesh)>);

impl Built {
    pub fn of(&mut self, skin: Skin) -> &mut Mesh {
        let i = self
            .0
            .iter()
            .position(|(s, _)| s.0 == skin.0)
            .unwrap_or_else(|| {
                self.0.push((skin, Mesh::default()));
                self.0.len() - 1
            });
        &mut self.0[i].1
    }
}

/// None: the outline is not what the builder knows, so it is drawn as any building.
pub fn build(what: Landmark, site: &Site) -> Option<Built> {
    match what {
        Landmark::BurjAlArab => burj(site),
        Landmark::GoldenTemple => golden_temple(site),
        Landmark::IshakPasha => ishak_pasha(site),
        Landmark::SydneyOpera => sydney_opera(site),
        Landmark::TajMahal => taj_mahal(site),
        Landmark::GalataTower => galata_tower(site),
        Landmark::Palace(p) => crate::palaces::build(p, site),
        Landmark::Balyan(w) => crate::balyan::build(w, site),
        Landmark::Shore(w) => crate::ortakoy::build(w, site),
        Landmark::RumeliHisari => crate::forts::rumeli(site),
        Landmark::Monument(w) => crate::monuments::build(w, site),
        Landmark::Wonder(w) => crate::wonders::build(w, site),
    }
}

pub fn p3(p: P2, z: f64) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, z as f32]
}

pub fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

pub fn unit(a: P2, b: P2) -> (P2, f64) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    (
        [(b[0] - a[0]) / l.max(1e-9), (b[1] - a[1]) / l.max(1e-9)],
        l,
    )
}

/// The walls round `ring` (counterclockwise) from `z0` to `z1`.
pub fn walls(m: &mut Mesh, ring: &[P2], z0: f64, z1: f64) {
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        m.quad(p3(a, z0), p3(b, z0), p3(b, z1), p3(a, z1));
    }
}

/// A solid turned round an upright axis: `profile` is (radius, height), from below up.
/// `ribs` > 0 flutes it.
pub fn lathe(m: &mut Mesh, c: P2, profile: &[(f64, f64)], seg: usize, ribs: f64) {
    let at = |r: f64, k: usize| {
        let a = (k % seg) as f64 / seg as f64 * std::f64::consts::TAU;
        let r = r * if k.is_multiple_of(2) { 1.0 } else { 1.0 - ribs };
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    };
    for w in profile.windows(2) {
        let ((r0, z0), (r1, z1)) = (w[0], w[1]);
        for k in 0..seg {
            let (a, b) = (p3(at(r0, k), z0), p3(at(r0, k + 1), z0));
            let (d, e) = (p3(at(r1, k), z1), p3(at(r1, k + 1), z1));
            match (r0 < 1e-6, r1 < 1e-6) {
                (true, true) => {}
                (true, _) => m.tri(a, e, d),
                (_, true) => m.tri(a, b, d),
                _ => m.quad(a, b, e, d),
            }
        }
    }
}

/// A pointed dome of radius `r` standing on `z`, with its finial.
fn dome(m: &mut Mesh, c: P2, r: f64, z: f64, tall: f64, seg: usize, ribs: f64) {
    let mut profile = vec![(r * 0.94, z), (r, z + 0.16 * tall * r)];
    for k in 1..7 {
        let t = k as f64 / 7.0;
        let a = t * std::f64::consts::FRAC_PI_2;
        profile.push((
            r * a.cos().powf(0.9),
            z + tall * r * (0.16 + 0.84 * a.sin()),
        ));
    }
    let top = z + tall * r;
    profile.push((r * 0.05, top + 0.05 * r));
    profile.push((r * 0.09, top + 0.16 * r));
    profile.push((0.0, top + 0.42 * r));
    lathe(m, c, &profile, seg, ribs);
}

/// A square beam from `a` to `b`, `half` its half width.
pub fn beam(m: &mut Mesh, a: [f64; 3], b: [f64; 3], half: f64) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l < 1e-6 {
        return;
    }
    let d = d.map(|v| v / l);
    // two directions across it, one of them level
    let flat = d[0].hypot(d[1]);
    let s = if flat > 1e-6 {
        [-d[1] / flat, d[0] / flat, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t = [
        d[1] * s[2] - d[2] * s[1],
        d[2] * s[0] - d[0] * s[2],
        d[0] * s[1] - d[1] * s[0],
    ];
    let at = |p: [f64; 3], u: f64, v: f64| -> [f32; 3] {
        std::array::from_fn(|k| (p[k] + half * (u * s[k] + v * t[k])) as f32)
    };
    let c = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for k in 0..4 {
        let (p, q) = (c[k], c[(k + 1) % 4]);
        m.quad(
            at(a, p.0, p.1),
            at(a, q.0, q.1),
            at(b, q.0, q.1),
            at(b, p.0, p.1),
        );
    }
    let cap = |e: [f64; 3]| c.map(|(u, v)| at(e, u, v));
    let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (cap(a), cap(b));
    m.quad(a3, a2, a1, a0);
    m.quad(b0, b1, b2, b3);
}

/// Panels on the wall from `a` to `b` (outside on its right), one about every `every` metres.
fn panels(m: &mut Mesh, a: P2, b: P2, every: f64, wide: f64, (z0, z1): (f64, f64)) {
    let (u, l) = unit(a, b);
    let n = (l / every).floor() as usize;
    for k in 0..n {
        let s = (k as f64 + 0.5) * l / n as f64;
        let c = [a[0] + u[0] * s, a[1] + u[1] * s];
        slab(m, c, u, wide, 0.12, z0, z1);
    }
}

/// A box `wide` along `u`, `deep` across it to both sides of `c`, from `z0` to `z1`.
pub fn slab(m: &mut Mesh, c: P2, u: P2, wide: f64, deep: f64, z0: f64, z1: f64) {
    roof::block(c, z0, wide, deep, z1 - z0, u[1].atan2(u[0]), m);
}

fn cap(m: &mut Mesh, ring: &[P2], z: f64) {
    roof::flat_top(ring, &[], z, m);
}

/// The Burj Al Arab: a mast at the point of a V of two wings, and on the third side, towards
/// the shore, a sail of white fabric. 321 m to the tip of the mast, the walls up to 210 m
/// (Modern Steel Construction, August 2000); floors 7 m high; the restaurant at 200 m reaches
/// 27 m out to each side of the mast; the helipad is at 210 m.
fn burj(site: &Site) -> Option<Built> {
    const FABRIC: Skin = ("landmark_fabric", [0.93, 0.94, 0.95], 0.6);
    const STEEL: Skin = ("landmark_steel", [0.88, 0.89, 0.90], 0.4);
    const GLASS: Skin = ("landmark_glass", [0.24, 0.40, 0.55], 0.15);
    const PAD: Skin = ("landmark_helipad", [0.35, 0.52, 0.42], 0.8);
    /// Where the bows of the sail would meet the mast; the top of the walls.
    const BOW: f64 = 290.0;
    const TOP: f64 = 206.0;
    let ring = site.outer;
    let n = ring.len();
    // the mast stands at the corner farthest from the rest
    let c = roof::centroid(ring);
    let far = |p: &P2| (p[0] - c[0]).hypot(p[1] - c[1]);
    let tip = (0..n).max_by(|&a, &b| far(&ring[a]).total_cmp(&far(&ring[b])))?;
    let mast = ring[tip];
    // from the mast round the building: a wing, the sail, the other wing
    let rest: Vec<P2> = (1..n).map(|k| ring[(tip + k) % n]).collect();
    let (one, two) = (*rest.first()?, *rest.last()?);
    let wing = unit(mast, one).1;
    if rest.len() < 4 || !(60.0..160.0).contains(&wing) {
        return None;
    }
    // how far the sail stands out from the mast at a height, 1 at the ground
    let out = |z: f64| (1.0 - (z / BOW).min(1.0).powf(1.8)).max(0.0).powf(0.6);
    let at = |p: P2, z: f64| lerp(mast, p, out(z));
    let mut b = Built::default();
    // two storeys of 7 m a band: glass, and the white edge of a floor
    let mut z = 0.0;
    while z < TOP - 0.1 {
        let floor = (z + 4.6).min(TOP);
        let next = (z + 7.0).min(TOP);
        for (z0, z1, skin) in [(z, floor, GLASS), (floor, next, STEEL)] {
            if z1 - z0 < 0.05 {
                continue;
            }
            for (p, q) in [(mast, one), (two, mast)] {
                b.of(skin).quad(
                    p3(at(p, z0), z0),
                    p3(at(q, z0), z0),
                    p3(at(q, z1), z1),
                    p3(at(p, z1), z1),
                );
            }
        }
        for w in rest.windows(2) {
            b.of(FABRIC).quad(
                p3(at(w[0], z), z),
                p3(at(w[1], z), z),
                p3(at(w[1], next), next),
                p3(at(w[0], next), next),
            );
        }
        z = next;
    }
    let roof: Vec<P2> = ring.iter().map(|p| at(*p, TOP)).collect();
    cap(b.of(STEEL), &roof, TOP);
    // the steel outside: the bows from the ground to the mast, three trusses on each side,
    // and beams across the sail
    let mid = rest[rest.len() / 2];
    let (ahead, _) = unit(mast, mid);
    for (corner, sign) in [(one, -1.0), (two, 1.0)] {
        let (u, _) = unit(mast, corner);
        // (out from the wing's wall)
        let side = [-u[1] * sign * 2.5, u[0] * sign * 2.5];
        let bow = |z: f64| {
            let p = at(corner, z);
            [p[0] + side[0], p[1] + side[1], z]
        };
        let pole = |z: f64| [mast[0] + side[0], mast[1] + side[1], z];
        let steps = 29;
        for k in 0..steps {
            let (z0, z1) = (
                BOW * k as f64 / steps as f64,
                BOW * (k + 1) as f64 / steps as f64,
            );
            beam(b.of(STEEL), bow(z0), bow(z1), 1.6);
        }
        for (low, high) in [(8.0, 78.0), (72.0, 142.0), (136.0, 206.0)] {
            beam(b.of(STEEL), bow(low), pole(high), 1.2);
        }
    }
    for z in [36.0, 72.0, 108.0, 142.0, 176.0] {
        for w in rest.windows(2) {
            let (p, q) = (at(w[0], z), at(w[1], z));
            beam(b.of(STEEL), [p[0], p[1], z], [q[0], q[1], z], 0.6);
        }
    }
    // the mast
    let profile = [
        (4.6, 0.0),
        (4.6, 226.0),
        (2.4, 232.0),
        (2.0, 292.0),
        (0.7, 296.0),
        (0.4, 321.0),
        (0.0, 321.5),
    ];
    lathe(b.of(STEEL), mast, &profile, 16, 0.0);
    // the restaurant: where the map has it, else over the mast's end of the wings
    let bar = site
        .inside
        .iter()
        .map(|(_, r)| r)
        .find(|r| (800.0..1800.0).contains(&mesh::signed_area(r).abs()))
        .map_or_else(
            || [mast[0] + ahead[0] * 40.0, mast[1] + ahead[1] * 40.0],
            |r| roof::centroid(r),
        );
    let across = [-ahead[1], ahead[0]];
    for (skin, wide, deep, z0, z1) in [
        (STEEL, 56.0, 15.0, 196.5, 198.0),
        (GLASS, 60.0, 18.0, 198.0, 202.5),
        (STEEL, 62.0, 19.0, 202.5, 204.0),
    ] {
        slab(b.of(skin), bar, across, wide, deep, z0, z1);
    }
    // the helipad, on arms from the roof
    let edge = unit(mast, mid).1 * out(210.0);
    let pad = [
        mast[0] + ahead[0] * (edge + 8.0),
        mast[1] + ahead[1] * (edge + 8.0),
    ];
    for s in [-6.0, 0.0, 6.0] {
        let from = [
            mast[0] + ahead[0] * (edge - 12.0) + across[0] * s,
            mast[1] + ahead[1] * (edge - 12.0) + across[1] * s,
            TOP - 6.0,
        ];
        let to = [pad[0] + across[0] * s, pad[1] + across[1] * s, 208.6];
        beam(b.of(STEEL), from, to, 0.7);
    }
    let rim = [
        (0.0, 208.8),
        (11.0, 208.8),
        (12.0, 209.4),
        (12.0, 210.0),
        (0.0, 210.0),
    ];
    lathe(b.of(PAD), pad, &rim, 24, 0.0);
    Some(b)
}

/// The Harmandir Sahib: marble below, the storey over it and the dome in gilded copper since
/// 1830. The first roof at 26 ft 9 in, a parapet of 4 ft with a kiosk at each corner, a small
/// square room in the middle, and on it a low fluted dome on a lotus (bharatonline.com;
/// designingbuildings.co.uk). The kiosks' and the room's sizes are from the look of it.
fn golden_temple(site: &Site) -> Option<Built> {
    const MARBLE: Skin = ("landmark_marble", [0.94, 0.93, 0.90], 0.5);
    const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
    const DARK: Skin = ("landmark_opening_brown", [0.32, 0.22, 0.10], 0.6);
    const MID: f64 = 4.2;
    const ROOF: f64 = 8.15;
    let ring = site.outer;
    let n = ring.len();
    if !(120.0..500.0).contains(&mesh::signed_area(ring).abs()) {
        return None;
    }
    let mut b = Built::default();
    walls(b.of(MARBLE), ring, 0.0, MID);
    walls(b.of(GOLD), ring, MID, ROOF);
    cap(b.of(MARBLE), ring, ROOF);
    // a cornice between the storeys and one under the parapet
    for (z, h, t) in [(MID - 0.1, 0.35, 0.7), (ROOF - 0.15, 0.3, 0.9)] {
        for k in 0..n {
            let (p, q) = (ring[k], ring[(k + 1) % n]);
            let (u, l) = unit(p, q);
            slab(b.of(GOLD), lerp(p, q, 0.5), u, l + 0.3, t, z, z + h);
        }
    }
    roof::parapet(ring, ROOF, 1.2, 0.3, b.of(GOLD));
    for k in 0..n {
        let (p, q) = (ring[k], ring[(k + 1) % n]);
        panels(b.of(DARK), p, q, 3.6, 1.7, (0.0, 2.9));
        panels(b.of(DARK), p, q, 2.6, 1.2, (MID + 0.9, MID + 2.9));
        // small domes in a row on the parapet
        let (u, l) = unit(p, q);
        let m = (l / 1.5).floor() as usize;
        for j in 0..m {
            let s = (j as f64 + 0.5) * l / m as f64;
            let c = [p[0] + u[0] * s - u[1] * 0.15, p[1] + u[1] * s + u[0] * 0.15];
            dome(b.of(GOLD), c, 0.38, ROOF + 1.2, 1.3, 8, 0.0);
        }
    }
    // squared to its longest wall
    let k = (0..n).max_by(|&i, &j| {
        let l = |k: usize| unit(ring[k], ring[(k + 1) % n]).1;
        l(i).total_cmp(&l(j))
    })?;
    let (u, _) = unit(ring[k], ring[(k + 1) % n]);
    let v = [-u[1], u[0]];
    let (c, room) = roof::deepest_point(ring, &[])?;
    let spot = |a: f64, d: f64| [c[0] + u[0] * a + v[0] * d, c[1] + u[1] * a + v[1] * d];
    let half = (room - 1.6).clamp(2.0, 5.2);
    for (sa, sd) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = spot(sa * half, sd * half);
        for (a, d) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let post = [
                p[0] + (u[0] * a + v[0] * d) * 0.75,
                p[1] + (u[1] * a + v[1] * d) * 0.75,
            ];
            slab(b.of(GOLD), post, u, 0.28, 0.28, ROOF, ROOF + 2.5);
        }
        slab(b.of(GOLD), p, u, 2.3, 2.3, ROOF + 2.5, ROOF + 2.75);
        dome(b.of(GOLD), p, 0.98, ROOF + 2.75, 1.15, 12, 0.06);
    }
    // the room on the roof and the great dome
    slab(b.of(GOLD), c, u, 6.0, 6.0, ROOF, ROOF + 3.0);
    slab(b.of(GOLD), c, u, 6.8, 6.8, ROOF + 3.0, ROOF + 3.3);
    let corner = |a: f64, d: f64| spot(a * 3.0, d * 3.0);
    let square = [
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
    ];
    for k in 0..4 {
        let (p, q) = (square[k], square[(k + 1) % 4]);
        panels(b.of(DARK), p, q, 2.0, 1.0, (ROOF + 0.5, ROOF + 2.4));
    }
    let lotus = [(2.7, ROOF + 3.3), (3.3, ROOF + 3.6), (2.9, ROOF + 4.0)];
    lathe(b.of(GOLD), c, &lotus, 24, 0.12);
    dome(b.of(GOLD), c, 3.0, ROOF + 3.9, 1.0, 24, 0.07);
    Some(b)
}

/// The İshak Paşa palace at Doğubayazıt: one storey of sandstone round two courts, a mosque of
/// 8.95 m square twice as high as the rest, its dome between four small domed towers, a
/// minaret of two colours of stone at its north-west corner (nomadicniko.com,
/// turkeytourorganizer.com); the great gate is 10.6 m wide, 11.8 m high and 4.8 m deep
/// (dergipark.org.tr, article 28718). No source found gives the heights of the walls and the
/// minaret: those are from the look of it.
fn ishak_pasha(site: &Site) -> Option<Built> {
    const STONE: Skin = ("landmark_sandstone", [0.79, 0.66, 0.47], 0.9);
    const DARKER: Skin = ("landmark_darkstone", [0.52, 0.38, 0.28], 0.9);
    const ROOFS: Skin = ("landmark_roof", [0.68, 0.60, 0.48], 0.95);
    const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
    const WALL: f64 = 7.5;
    let ring = site.outer;
    if site.holes.len() < 2 || mesh::signed_area(ring).abs() < 2500.0 {
        return None;
    }
    let mut b = Built::default();
    let n = ring.len();
    walls(b.of(STONE), ring, 0.0, WALL);
    roof::parapet(ring, WALL, 0.7, 0.5, b.of(STONE));
    for h in site.holes {
        // (from the court one looks at the other side of these walls)
        let mut court = h.clone();
        if mesh::signed_area(&court) > 0.0 {
            court.reverse();
        }
        walls(b.of(STONE), &court, 0.0, WALL);
        for k in 0..court.len() {
            let (p, q) = (court[k], court[(k + 1) % court.len()]);
            panels(b.of(DARK), p, q, 5.0, 1.1, (1.2, 3.0));
        }
    }
    roof::flat_top(ring, site.holes, WALL, b.of(ROOFS));
    // the rooms look out through a row of small windows high in the wall
    for k in 0..n {
        let (p, q) = (ring[k], ring[(k + 1) % n]);
        panels(b.of(DARK), p, q, 4.5, 0.9, (4.2, 5.8));
    }
    // a gate: a tall block before the wall with a deep pointed niche in it
    let gate = |b: &mut Built, p: P2, u: P2, wide: f64, high: f64, deep: f64| {
        let side = wide * 0.28;
        for s in [-1.0, 1.0] {
            let c = [
                p[0] + u[0] * s * (wide - side) / 2.0,
                p[1] + u[1] * s * (wide - side) / 2.0,
            ];
            slab(b.of(STONE), c, u, side, deep, 0.0, high);
        }
        let (inner, spring) = (wide - 2.0 * side, high * 0.55);
        slab(b.of(STONE), p, u, inner, deep, spring + inner * 0.55, high);
        // the pointed arch, in steps
        for k in 0..5 {
            let t = (k as f64 + 0.5) / 5.0;
            let gap = inner * (1.0 - t * t);
            let w = (inner - gap) / 2.0;
            let z = spring + inner * 0.55 * k as f64 / 5.0;
            for s in [-1.0, 1.0] {
                let c = [
                    p[0] + u[0] * s * (gap + w) / 2.0,
                    p[1] + u[1] * s * (gap + w) / 2.0,
                ];
                slab(b.of(STONE), c, u, w, deep, z, z + inner * 0.11);
            }
        }
        slab(b.of(DARK), p, u, inner, deep * 0.5, 0.0, spring);
        slab(
            b.of(DARKER),
            p,
            u,
            wide + 0.4,
            deep + 0.4,
            high,
            high + 0.35,
        );
    };
    // the great gate in the east wall, by the entrance the map has there
    let nearest = |rings: &[&[P2]], p: P2| -> (P2, P2) {
        let mut best = (f64::MAX, p, [1.0, 0.0]);
        for r in rings {
            for k in 0..r.len() {
                let (a, c) = (r[k], r[(k + 1) % r.len()]);
                let (u, l) = unit(a, c);
                let s = ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]).clamp(0.0, l);
                let q = [a[0] + u[0] * s, a[1] + u[1] * s];
                let d = unit(p, q).1;
                if d < best.0 {
                    best = (d, q, u);
                }
            }
        }
        (best.1, best.2)
    };
    let (p, u) = nearest(&[ring], (site.xy)(39.520141, 44.129738));
    gate(&mut b, p, u, 10.6, 11.8, 4.8);
    // the second gate between the courts, the harem's at the far end of the second
    let courts: Vec<&[P2]> = site.holes.iter().map(|h| &h[..]).collect();
    let (p, u) = nearest(&courts, (site.xy)(39.520330, 44.129360));
    gate(&mut b, p, u, 7.0, 10.0, 3.0);
    let (p, u) = nearest(&courts, (site.xy)(39.520403, 44.128868));
    gate(&mut b, p, u, 6.0, 9.5, 2.4);
    // the mosque, where the map has it
    let mosque = site
        .inside
        .iter()
        .find(|(t, _)| t.get("religion").is_some_and(|r| r == "muslim"))
        .map(|(_, r)| r.clone())
        .filter(|r| r.len() == 4);
    let c = mosque
        .as_ref()
        .map_or_else(|| (site.xy)(39.520536, 44.129017), |r| roof::centroid(r));
    let u = mosque.as_ref().map_or(u, |r| unit(r[0], r[1]).0);
    let v = [-u[1], u[0]];
    let spot = |a: f64, d: f64| [c[0] + u[0] * a + v[0] * d, c[1] + u[1] * a + v[1] * d];
    const SIDE: f64 = 8.95;
    const HIGH: f64 = 2.0 * WALL;
    slab(b.of(STONE), c, u, SIDE, SIDE, 0.0, HIGH);
    slab(b.of(DARKER), c, u, SIDE + 0.5, SIDE + 0.5, HIGH - 0.3, HIGH);
    let h = SIDE / 2.0;
    let square = [spot(-h, -h), spot(h, -h), spot(h, h), spot(-h, h)];
    for k in 0..4 {
        let (p, q) = (square[k], square[(k + 1) % 4]);
        panels(b.of(DARK), p, q, 4.0, 1.0, (WALL + 2.2, WALL + 4.6));
    }
    let r = h * 0.86;
    lathe(b.of(STONE), c, &[(r, HIGH), (r, HIGH + 2.6)], 24, 0.0);
    lathe(
        b.of(DARKER),
        c,
        &[(r + 0.25, HIGH + 2.4), (r + 0.25, HIGH + 2.7)],
        24,
        0.0,
    );
    dome(b.of(ROOFS), c, r, HIGH + 2.7, 1.12, 24, 0.0);
    for p in [
        spot(1.0 - h, 1.0 - h),
        spot(h - 1.0, 1.0 - h),
        spot(h - 1.0, h - 1.0),
        spot(1.0 - h, h - 1.0),
    ] {
        lathe(b.of(STONE), p, &[(0.75, HIGH), (0.75, HIGH + 2.4)], 10, 0.0);
        dome(b.of(ROOFS), p, 0.85, HIGH + 2.4, 1.2, 10, 0.0);
    }
    // the minaret: rings of light and dark stone, one balcony, a stone cap
    let west = [spot(-h, -h), spot(h, -h), spot(h, h), spot(-h, h)]
        .into_iter()
        .max_by(|p, q| (p[1] - p[0]).total_cmp(&(q[1] - q[0])))?;
    let (o, _) = unit(c, west);
    let foot = [west[0] + o[0] * 0.9, west[1] + o[1] * 0.9];
    const RING: f64 = 1.1;
    let (balcony, shaft) = (24.0, 29.5);
    let mut z = 0.0;
    let mut dark = false;
    while z < shaft - 0.01 {
        let next = (z + RING).min(shaft);
        let r = if z < balcony { 1.35 } else { 1.05 };
        let skin = if dark { DARKER } else { STONE };
        lathe(b.of(skin), foot, &[(r, z), (r, next)], 16, 0.0);
        dark = !dark;
        z = next;
    }
    let gallery = [
        (1.35, balcony - 1.0),
        (2.15, balcony),
        (2.15, balcony + 1.0),
        (2.0, balcony + 1.0),
        (2.0, balcony + 0.1),
        (1.0, balcony + 0.1),
    ];
    lathe(b.of(STONE), foot, &gallery, 16, 0.0);
    lathe(
        b.of(ROOFS),
        foot,
        &[(1.05, shaft), (1.3, shaft), (0.0, shaft + 3.6)],
        16,
        0.0,
    );
    // the tomb before the mosque's south wall: eight sides and a pointed roof
    let south = [c[0] + 1.5, c[1] - h - 5.0];
    if site.holes.iter().any(|x| roof::contains(x, south)) {
        lathe(b.of(STONE), south, &[(2.3, 0.0), (2.3, 4.6)], 8, 0.0);
        lathe(
            b.of(ROOFS),
            south,
            &[(2.6, 4.5), (2.6, 4.8), (0.0, 8.0)],
            8,
            0.0,
        );
    }
    Some(b)
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn along(a: V3, d: V3, t: f64) -> V3 {
    std::array::from_fn(|k| a[k] + d[k] * t)
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The point `t` of the way from `a` to `b` on the circle round `c` that both lie on.
fn arc(c: V3, a: V3, b: V3, t: f64) -> V3 {
    let (u, v) = (sub(a, c), sub(b, c));
    let cos = (dot(u, u) * dot(v, v)).sqrt();
    let angle = (dot(u, v) / cos.max(1e-9)).clamp(-1.0, 1.0).acos();
    if angle < 1e-6 {
        return along(a, sub(b, a), t);
    }
    let (p, q) = (((1.0 - t) * angle).sin(), (t * angle).sin());
    std::array::from_fn(|k| c[k] + (u[k] * p + v[k] * q) / angle.sin())
}

/// The middle of the ball of radius `r` through three points, on the side away from `out`.
fn ball(a: V3, b: V3, c: V3, r: f64, out: V3) -> Option<V3> {
    let (u, v) = (sub(b, a), sub(c, a));
    let n = cross(u, v);
    let n2 = dot(n, n);
    if n2 < 1e-6 {
        return None;
    }
    // the middle of the circle through them
    let w = sub(
        std::array::from_fn(|k| v[k] * dot(u, u)),
        std::array::from_fn(|k| u[k] * dot(v, v)),
    );
    let m = along(a, cross(w, n), 1.0 / (2.0 * n2));
    let left = r * r - dot(sub(a, m), sub(a, m));
    if left < 0.0 {
        return None;
    }
    let s = if dot(n, out) > 0.0 { -1.0 } else { 1.0 };
    Some(along(m, n, s * (left / n2).sqrt()))
}

/// A shell of the opera house: two halves of one ball each, that meet in the ridge from
/// `tail` to `peak`; the ribs of each fan out from its foot.
struct Shell {
    tail: V3,
    peak: V3,
    feet: [V3; 2],
}

/// The Sydney Opera House. Every shell is cut from a ball of 75.2 m radius (structurae.net),
/// the highest point is 67 m above the sea and the base 12 m (wikipedia.org; Utzon's Design
/// Principles, 2002). Where the shells' feet and tips stand is from the map's own plan
/// (OpenStreetMap contributors); the heights of all but the highest are from the look of it.
fn sydney_opera(site: &Site) -> Option<Built> {
    const TILES: Skin = ("landmark_tiles", [0.95, 0.94, 0.90], 0.35);
    const RIBS: Skin = ("landmark_ribs", [0.72, 0.68, 0.61], 0.8);
    const GLASS: Skin = ("landmark_glass_bronze", [0.33, 0.27, 0.22], 0.15);
    const GRANITE: Skin = ("landmark_granite", [0.70, 0.58, 0.51], 0.9);
    const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
    const BALL: f64 = 75.2;
    /// The base's top, over ground 4 m above the sea.
    const BASE: f64 = 8.0;
    if !(9000.0..30_000.0).contains(&mesh::signed_area(site.outer).abs()) {
        return None;
    }
    let mut b = Built::default();
    walls(b.of(GRANITE), site.outer, 0.0, BASE);
    roof::flat_top(site.outer, site.holes, BASE, b.of(GRANITE));
    let n = site.outer.len();
    for k in 0..n {
        let (p, q) = (site.outer[k], site.outer[(k + 1) % n]);
        let (u, l) = unit(p, q);
        if l > 6.0 {
            slab(b.of(DARK), lerp(p, q, 0.5), u, l - 3.0, 0.2, 4.6, 6.2);
        }
    }
    // metres east and north of 33.8570 S, 151.2151 E; the last is the height
    let o = (site.xy)(-33.8570, 151.2151);
    let v = |x: f64, y: f64, z: f64| [o[0] + x, o[1] + y, z];
    let shell = |t: [f64; 3], p: [f64; 3], f: [[f64; 2]; 2]| Shell {
        tail: v(t[0], t[1], t[2]),
        peak: v(p[0], p[1], p[2]),
        feet: f.map(|f| v(f[0], f[1], BASE)),
    };
    let shells = [
        // the concert hall, from the harbour to the forecourt
        shell(
            [-10.0, 40.0, 13.0],
            [-9.5, 74.0, 39.0],
            [[-34.0, 53.0], [14.5, 52.0]],
        ),
        shell(
            [-11.0, 17.0, 14.0],
            [-10.5, 50.0, 50.0],
            [[-37.0, 35.0], [17.0, 34.0]],
        ),
        shell(
            [-12.0, -12.0, 23.0],
            [-10.8, 32.0, 63.0],
            [[-36.0, 14.0], [14.0, 13.0]],
        ),
        shell(
            [-12.0, -12.0, 23.0],
            [-13.5, -50.0, 43.0],
            [[-28.5, -32.0], [2.5, -33.0]],
        ),
        // the opera theatre
        shell(
            [47.0, 27.0, 12.0],
            [57.5, 50.0, 33.0],
            [[33.5, 43.0], [68.5, 27.0]],
        ),
        shell(
            [38.0, 6.0, 12.5],
            [49.5, 33.0, 42.0],
            [[26.0, 30.0], [64.0, 13.0]],
        ),
        shell(
            [28.8, -13.0, 20.0],
            [42.5, 20.0, 53.0],
            [[21.0, 15.0], [56.0, -1.0]],
        ),
        shell(
            [28.8, -13.0, 20.0],
            [17.0, -39.5, 36.0],
            [[12.0, -24.0], [33.0, -31.0]],
        ),
        // the restaurant
        shell(
            [-37.5, -53.5, 14.0],
            [-34.8, -38.5, 22.0],
            [[-46.5, -46.5], [-26.0, -50.5]],
        ),
        shell(
            [-37.5, -53.5, 14.0],
            [-43.5, -80.0, 27.0],
            [[-52.5, -60.0], [-26.0, -65.5]],
        ),
    ];
    // a sheet over a grid of points, seen from both sides: tiles outside, ribs within
    let sheet = |b: &mut Built, grid: &[Vec<V3>], c: V3| {
        for thick in [0.0, 1.0] {
            let at = |i: usize, j: usize| -> [f32; 3] {
                let p = grid[i][j];
                along(p, sub(c, p), thick / BALL).map(|v| v as f32)
            };
            let m = b.of(if thick > 0.0 { RIBS } else { TILES });
            let (rows, columns) = (grid.len() - 1, grid[0].len() - 1);
            for (i, j) in (0..rows).flat_map(|i| (0..columns).map(move |j| (i, j))) {
                let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                let n = mesh::normal(q[0], q[2], q[3]);
                let out = sub(grid[i][j], c);
                let faces_out = (0..3).map(|k| n[k] as f64 * out[k]).sum::<f64>() > 0.0;
                if faces_out == (thick == 0.0) {
                    m.quad(q[0], q[1], q[2], q[3]);
                } else {
                    m.quad(q[3], q[2], q[1], q[0]);
                }
            }
        }
    };
    const ALONG: usize = 10;
    const RIB: usize = 8;
    for s in &shells {
        let axis = sub(s.peak, s.tail);
        let level = [axis[0], axis[1], 0.0];
        let mut mouth: Vec<V3> = Vec::new();
        for (k, foot) in s.feet.iter().enumerate() {
            // outwards: away from the axis, and up
            let side = cross(level, [0.0, 0.0, 1.0]);
            let sign = dot(side, sub(*foot, s.tail)).signum();
            let l = dot(level, level).sqrt();
            let out = [side[0] * sign / l, side[1] * sign / l, 0.6];
            let c = ball(s.tail, s.peak, *foot, BALL, out)?;
            // the ridge lies in the upright plane through the axis
            let flat = [side[0] / l, side[1] / l, 0.0];
            let mid = along(c, flat, -dot(sub(c, s.tail), flat));
            let grid: Vec<Vec<V3>> = (0..=ALONG)
                .map(|i| {
                    let top = arc(mid, s.tail, s.peak, i as f64 / ALONG as f64);
                    (0..=RIB)
                        .map(|j| arc(c, *foot, top, 0.02 + 0.98 * j as f64 / RIB as f64))
                        .collect()
                })
                .collect();
            sheet(&mut b, &grid, c);
            // the rim of the mouth, from the foot to the peak
            for w in grid[ALONG].windows(2) {
                beam(b.of(TILES), w[0], w[1], 0.7);
            }
            // glass hangs in the mouth, a little way in
            let back = [-level[0] / l * 3.0, -level[1] / l * 3.0, -1.2];
            let rim = grid[ALONG].iter().map(|p| along(*p, back, 1.0));
            if k == 0 {
                mouth.extend(rim);
            } else {
                mouth.extend(rim.rev().skip(1));
            }
        }
        for w in mouth.windows(2) {
            let down = |p: V3| [p[0], p[1], BASE];
            let q = [down(w[0]), down(w[1]), w[1], w[0]].map(|p| p.map(|v| v as f32));
            let m = b.of(GLASS);
            m.quad(q[0], q[1], q[2], q[3]);
            m.quad(q[3], q[2], q[1], q[0]);
        }
    }
    // the low shells that close the sides between the two that stand back to back
    for (top, corners) in [
        (
            [-12.0, -12.0, 23.0],
            [[-35.5, 12.0], [-31.0, -20.0], [13.5, 11.0], [5.0, -22.0]],
        ),
        (
            [28.8, -13.0, 20.0],
            [[21.0, 13.0], [13.0, -18.0], [55.0, -3.0], [38.0, -26.0]],
        ),
        (
            [-37.5, -53.5, 14.0],
            [
                [-46.5, -47.0],
                [-51.5, -58.0],
                [-26.0, -51.0],
                [-26.5, -63.0],
            ],
        ),
    ] {
        let top = v(top[0], top[1], top[2]);
        for pair in corners.chunks(2) {
            let (p, q) = (
                v(pair[0][0], pair[0][1], BASE),
                v(pair[1][0], pair[1][1], BASE),
            );
            let mid = along(p, sub(q, p), 0.5);
            let out = [mid[0] - top[0], mid[1] - top[1], 12.0];
            let c = ball(top, p, q, BALL, out)?;
            let grid: Vec<Vec<V3>> = (0..=4)
                .map(|i| {
                    let low = along(p, sub(q, p), i as f64 / 4.0);
                    (0..=6)
                        .map(|j| {
                            let x = along(low, sub(top, low), j as f64 / 6.0);
                            let d = sub(x, c);
                            along(c, d, BALL / dot(d, d).sqrt())
                        })
                        .collect()
                })
                .collect();
            sheet(&mut b, &grid, c);
        }
    }
    Some(b)
}

/// A pointed arch on the wall whose foot is `c` (the wall runs along `u`, outside on its
/// right), `off` before it, from `z0`: straight to the spring, then two arcs to the point.
fn arch(m: &mut Mesh, c: P2, u: P2, wide: f64, (z0, top): (f64, f64), off: f64) {
    let out = [u[1], -u[0]];
    let half = wide / 2.0;
    let spring = top - half * 1.25;
    let mut line: Vec<(f64, f64)> = vec![(-half, z0), (half, z0), (half, spring)];
    for k in 1..=5 {
        let t = k as f64 / 5.0;
        line.push((
            half * (1.0 - t.powf(1.7)),
            spring + (top - spring) * t.powf(0.85),
        ));
    }
    for k in (0..5).rev() {
        let (s, z) = line[2 + k];
        line.push((-s, z));
    }
    let at = |(s, z): (f64, f64)| {
        p3(
            [
                c[0] + u[0] * s + out[0] * off,
                c[1] + u[1] * s + out[1] * off,
            ],
            z,
        )
    };
    let mid = at((0.0, (z0 + spring) / 2.0));
    for k in 0..line.len() {
        m.tri(mid, at(line[k]), at(line[(k + 1) % line.len()]));
    }
}

/// What the map's Taj Mahal lacks: on each side a great arch in a frame 33 m high with two
/// arches one over the other beside it and on the cut corners, slender pinnacles, the domes of
/// the four kiosks, and the dome as a bulb on its drum, not a half ball, to 73 m with the
/// finial (wikipedia.org; pbs.org). Widths of the arches are from the look of it.
fn taj_mahal(site: &Site) -> Option<Built> {
    const MARBLE: Skin = ("landmark_marble", [0.94, 0.93, 0.90], 0.5);
    const SHADE: Skin = ("landmark_niche", [0.70, 0.69, 0.68], 0.7);
    const DARK: Skin = ("landmark_opening_grey", [0.36, 0.35, 0.36], 0.7);
    const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
    // the platform the tomb stands on, its own roof, and the frames of the great arches
    const FOOT: f64 = 5.0;
    const ROOF: f64 = 30.0;
    const FRAME: f64 = 33.0;
    // the tomb itself: the map's part of 30 m
    let (_, body) = site.inside.iter().find(|(t, r)| {
        t.get("height").is_some_and(|h| h == "30")
            && (2500.0..3600.0).contains(&mesh::signed_area(r).abs())
    })?;
    let mut ring = roof::simplify(body);
    if mesh::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    let c = roof::centroid(&ring);
    let mut b = Built::default();
    let mut turned = [1.0, 0.0];
    for k in 0..n {
        let (p, q) = (ring[k], ring[(k + 1) % n]);
        let (u, l) = unit(p, q);
        let out = [u[1], -u[0]];
        let spot = |s: f64| [p[0] + u[0] * s, p[1] + u[1] * s];
        // two niches, one over the other
        let pair = |b: &mut Built, s: f64, wide: f64| {
            for (z0, z1) in [(FOOT + 0.8, 15.6), (17.6, 28.0)] {
                arch(b.of(SHADE), spot(s), u, wide, (z0, z1), 0.06);
                arch(b.of(DARK), spot(s), u, wide * 0.42, (z0, z0 + 5.2), 0.12);
            }
        };
        if l < 25.0 {
            if l > 6.0 {
                pair(&mut b, l / 2.0, 5.2);
            }
            continue;
        }
        turned = u;
        let m = l / 2.0;
        // the frame stands a little before the wall and over the roof
        const WIDE: f64 = 19.0;
        let before = [spot(m)[0] + out[0] * 0.2, spot(m)[1] + out[1] * 0.2];
        slab(b.of(MARBLE), before, u, WIDE, 2.0, FOOT, FRAME);
        let face = [spot(m)[0] + out[0] * 1.2, spot(m)[1] + out[1] * 1.2];
        arch(b.of(SHADE), face, u, 12.4, (FOOT + 0.4, 28.6), 0.06);
        arch(b.of(DARK), face, u, 4.4, (FOOT + 0.4, 14.5), 0.12);
        arch(b.of(DARK), face, u, 3.2, (16.5, 23.0), 0.12);
        let side = (l - WIDE) / 4.0;
        for s in [side, l - side] {
            pair(&mut b, s, 5.6);
        }
        for s in [m - WIDE / 2.0, m + WIDE / 2.0] {
            let p = [spot(s)[0] + out[0] * 0.6, spot(s)[1] + out[1] * 0.6];
            let pinnacle = [
                (0.55, FOOT),
                (0.55, FRAME + 3.4),
                (0.85, FRAME + 3.9),
                (0.4, FRAME + 4.4),
                (0.0, FRAME + 6.2),
            ];
            lathe(b.of(MARBLE), p, &pinnacle, 8, 0.0);
        }
    }
    for p in &ring {
        let corner = [
            (0.45, FOOT),
            (0.45, ROOF + 3.0),
            (0.7, ROOF + 3.4),
            (0.0, ROOF + 5.2),
        ];
        lathe(b.of(MARBLE), *p, &corner, 8, 0.0);
    }
    // the kiosks' domes, over the map's own octagons
    let v = [-turned[1], turned[0]];
    for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = [
            c[0] + (turned[0] * s + v[0] * t) * 16.3,
            c[1] + (turned[1] * s + v[1] * t) * 16.3,
        ];
        lathe(
            b.of(MARBLE),
            p,
            &[(5.6, 34.8), (5.6, 35.3), (4.2, 35.6)],
            16,
            0.0,
        );
        dome(b.of(MARBLE), p, 4.1, 35.4, 1.25, 16, 0.0);
    }
    // the drum and the bulb
    let bulb = [
        (14.6, 40.5),
        (14.6, 45.0),
        (15.1, 45.3),
        (15.1, 45.9),
        (14.7, 46.2),
        (15.9, 48.6),
        (16.3, 51.2),
        (15.7, 54.2),
        (13.9, 57.4),
        (10.9, 60.2),
        (7.2, 62.4),
        (3.8, 63.9),
        (2.6, 64.6),
        (1.0, 65.0),
    ];
    lathe(b.of(MARBLE), c, &bulb, 32, 0.0);
    let finial = [
        (0.5, 64.9),
        (0.5, 66.2),
        (1.1, 67.0),
        (0.4, 67.8),
        (0.8, 69.0),
        (0.25, 69.8),
        (0.0, 73.0),
    ];
    lathe(b.of(GOLD), c, &finial, 10, 0.0);
    Some(b)
}

/// The Galata Tower: 62.59 m to the tip of its cone, 16.45 m across, its top floor at 40.04 m
/// (wikipedia.org); two bands of brick at 13.2 and 17.17 m from the repairs after 1509
/// (islamansiklopedisi.org.tr). An arcaded storey, the gallery round a narrower one, and the
/// cone over it: their sizes are from the look of it.
fn galata_tower(site: &Site) -> Option<Built> {
    const STONE: Skin = ("landmark_rubble", [0.66, 0.60, 0.51], 0.95);
    const BRICK: Skin = ("landmark_brick", [0.60, 0.39, 0.30], 0.9);
    const LEAD: Skin = ("landmark_lead", [0.40, 0.44, 0.48], 0.6);
    const DARK: Skin = ("landmark_opening", [0.16, 0.13, 0.11], 0.7);
    const IRON: Skin = ("landmark_railing", [0.20, 0.20, 0.21], 0.6);
    const GOLD: Skin = ("landmark_gold", [0.88, 0.66, 0.17], 0.25);
    let area = mesh::signed_area(site.outer).abs();
    if !(150.0..320.0).contains(&area) {
        return None;
    }
    const R: f64 = 8.22;
    let c = roof::centroid(site.outer);
    let mut b = Built::default();
    let shaft = [
        (R + 0.5, 0.0),
        (R + 0.3, 6.0),
        (R, 6.4),
        (R, 36.0),
        (R + 0.35, 36.3),
        (R + 0.35, 36.8),
        (R, 37.0),
        (R, 41.6),
        (R + 1.3, 42.4),
        (R + 1.3, 42.8),
        (6.7, 42.8),
        (6.7, 47.6),
        (7.7, 48.0),
    ];
    lathe(b.of(STONE), c, &shaft, 32, 0.0);
    for z in [13.2, 17.17] {
        let band = [
            (R, z - 0.4),
            (R + 0.06, z - 0.4),
            (R + 0.06, z + 0.4),
            (R, z + 0.4),
        ];
        lathe(b.of(BRICK), c, &band, 32, 0.0);
    }
    // openings round the tower: how many, half a step on or not, width, from, to, radius
    let mut ring = |n: usize, half: f64, wide: f64, z: (f64, f64), r: f64| {
        for k in 0..n {
            let a = (k as f64 + half) / n as f64 * std::f64::consts::TAU;
            let p = [c[0] + r * a.cos(), c[1] + r * a.sin()];
            arch(b.of(DARK), p, [-a.sin(), a.cos()], wide, z, 0.1);
        }
    };
    ring(4, 0.5, 0.9, (9.5, 11.6), R);
    ring(4, 0.0, 0.9, (20.0, 22.1), R);
    ring(6, 0.5, 0.9, (25.0, 27.2), R);
    ring(8, 0.0, 1.1, (30.5, 33.2), R);
    ring(14, 0.0, 1.9, (37.3, 41.0), R);
    ring(14, 0.5, 1.7, (43.0, 46.8), 6.7);
    ring(1, 0.75, 2.0, (0.0, 3.6), R + 0.45);
    // the gallery's railing
    for k in 0..28 {
        let at = |k: usize| {
            let a = k as f64 / 28.0 * std::f64::consts::TAU;
            [c[0] + (R + 1.2) * a.cos(), c[1] + (R + 1.2) * a.sin()]
        };
        let (p, q) = (at(k), at(k + 1));
        for z in [43.3, 43.9] {
            beam(b.of(IRON), [p[0], p[1], z], [q[0], q[1], z], 0.05);
        }
        beam(b.of(IRON), [p[0], p[1], 42.8], [p[0], p[1], 43.95], 0.05);
    }
    let cone = [(7.7, 47.9), (7.9, 48.1), (0.35, 62.2), (0.0, 62.6)];
    lathe(b.of(LEAD), c, &cone, 32, 0.0);
    let tip = [
        (0.2, 62.0),
        (0.2, 63.2),
        (0.55, 63.9),
        (0.15, 64.6),
        (0.0, 66.9),
    ];
    lathe(b.of(GOLD), c, &tip, 8, 0.0);
    Some(b)
}

/// `unmarked`, but with an outline that its builder does not take.
pub fn unknown_shape(t: &Tags, outer: &[P2]) -> bool {
    let site = Site {
        outer,
        holes: &[],
        inside: &[],
        xy: &|_, _| [0.0, 0.0],
        ground: &|_| 0.0,
        height: None,
    };
    unmarked(t) && of(t).is_none_or(|w| build(w, &site).is_none())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_fountain_of_another_size_is_no_house() {
        let t: Tags = [("name", "Mihrişah Sultan Çeşmesi"), ("amenity", "fountain")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        let square = |a: f64| [[0.0, 0.0], [a, 0.0], [a, a], [0.0, a]];
        assert!(unmarked(&t));
        assert!(!unknown_shape(&t, &square(5.5)));
        assert!(unknown_shape(&t, &square(12.0)));
    }

    use super::*;

    fn site<'a>(outer: &'a [P2], holes: &'a [Vec<P2>]) -> Site<'a> {
        Site {
            outer,
            holes,
            inside: &[],
            xy: &|la, lo| [(lo - 44.129) * 85_880.0, (la - 39.5204) * 111_195.0],
            ground: &|_| 0.0,
            height: None,
        }
    }

    fn top(b: &Built) -> f32 {
        b.0.iter()
            .filter_map(|(_, m)| m.bounds())
            .fold(0.0, |a, b| a.max(b.1[2]))
    }

    fn reach(b: &Built, z: (f32, f32), skin: &str) -> f32 {
        b.0.iter()
            .filter(|(s, _)| s.0 == skin)
            .flat_map(|(_, m)| &m.positions)
            .filter(|p| p[2] > z.0 && p[2] < z.1)
            .fold(0.0, |a, p| a.max(p[0].hypot(p[1])))
    }

    #[test]
    fn the_burj_is_a_sail() {
        // the mast at the origin, a V to the east
        let ring = [
            [0.0, 0.0],
            [90.0, -40.0],
            [97.0, -20.0],
            [100.0, 0.0],
            [97.0, 20.0],
            [90.0, 40.0],
        ];
        let b = build(Landmark::BurjAlArab, &site(&ring, &[])).unwrap();
        assert!((top(&b) - 321.5).abs() < 0.1);
        let (low, high) = (
            reach(&b, (-1.0, 1.0), "landmark_fabric"),
            reach(&b, (205.0, 207.0), "landmark_fabric"),
        );
        assert!((low - 100.0).abs() < 0.1);
        assert!((55.0..75.0).contains(&high), "{high}");
        // an outline that is no V is left alone
        let small = ring.map(|p| [p[0] / 4.0, p[1] / 4.0]);
        assert!(build(Landmark::BurjAlArab, &site(&small, &[])).is_none());
    }

    #[test]
    fn the_golden_temple_is_gold_over_marble() {
        let ring = [[-8.0, -7.0], [8.0, -7.0], [8.0, 7.0], [-8.0, 7.0]];
        let b = build(Landmark::GoldenTemple, &site(&ring, &[])).unwrap();
        let z = |skin: &str| {
            let m = &b.0.iter().find(|(s, _)| s.0 == skin).unwrap().1;
            let (lo, hi) = m.bounds().unwrap();
            (lo[2], hi[2])
        };
        assert_eq!(z("landmark_marble"), (0.0, 8.15));
        assert!(z("landmark_gold").0 > 4.0 && z("landmark_gold").1 > 15.0);
    }

    #[test]
    fn ishak_pasha_has_a_mosque_and_a_minaret() {
        let ring = [[-56.0, -30.0], [66.0, -30.0], [66.0, 30.0], [-56.0, 30.0]];
        let holes = [
            vec![[25.0, -20.0], [60.0, -20.0], [60.0, 10.0], [25.0, 10.0]],
            vec![[-10.0, -12.0], [20.0, -12.0], [20.0, 6.0], [-10.0, 6.0]],
        ];
        let b = build(Landmark::IshakPasha, &site(&ring, &holes)).unwrap();
        assert!((top(&b) - 33.1).abs() < 0.1);
        assert!(b.0.iter().any(|(s, _)| s.0 == "landmark_darkstone"));
        assert!(build(Landmark::IshakPasha, &site(&ring, &[])).is_none());
    }

    /// The scene keys its parts by name: one name, one look, whichever building uses it.
    #[test]
    fn a_skin_of_one_name_looks_the_same_everywhere() {
        let mut seen: std::collections::HashMap<&str, &str> = Default::default();
        let start = concat!("Skin = (\"", "landmark_");
        for skin in include_str!("landmarks.rs").split(start).skip(1) {
            let (name, rest) = skin.split_once('"').unwrap();
            let look = rest.split_once(';').unwrap().0;
            assert_eq!(*seen.entry(name).or_insert(look), look, "{name}");
        }
        assert!(seen.len() > 15);
    }

    #[test]
    fn the_opera_house_is_cut_from_balls() {
        // the middle of the ball is as far from the three points as it should be
        let (a, b, c) = ([0.0, 0.0, 20.0], [0.0, 40.0, 60.0], [25.0, 25.0, 8.0]);
        let m = ball(a, b, c, 75.2, [1.0, 0.0, 0.5]).unwrap();
        for p in [a, b, c, arc(m, a, c, 0.4)] {
            let d = sub(p, m);
            assert!((dot(d, d).sqrt() - 75.2).abs() < 1e-6);
        }
        assert!(m[0] < 0.0);
        let ring = [[-65.0, -90.0], [80.0, -90.0], [80.0, 80.0], [-65.0, 80.0]];
        let at = Site {
            outer: &ring,
            holes: &[],
            inside: &[],
            xy: &|la, lo| [(lo - 151.2151) * 92_400.0, (la + 33.8570) * 111_195.0],
            ground: &|_| 0.0,
            height: None,
        };
        let b = build(Landmark::SydneyOpera, &at).unwrap();
        // 63 m over ground that is 4 m above the sea
        assert!((62.0..66.0).contains(&top(&b)), "{}", top(&b));
        let small = ring.map(|p| [p[0] / 3.0, p[1] / 3.0]);
        assert!(build(Landmark::SydneyOpera, &site(&small, &[])).is_none());
    }

    #[test]
    fn the_taj_mahal_and_the_galata_tower_have_their_heights() {
        let h: Tags = [("height".to_string(), "30".to_string())].into();
        let body = vec![[-28.0, -28.0], [28.0, -28.0], [28.0, 28.0], [-28.0, 28.0]];
        let inside = [(&h, body.clone())];
        let at = Site {
            inside: &inside,
            ..site(&body, &[])
        };
        let b = build(Landmark::TajMahal, &at).unwrap();
        assert!((top(&b) - 73.0).abs() < 0.1);
        // without the map's own tomb there is nothing to add to
        assert!(build(Landmark::TajMahal, &site(&body, &[])).is_none());
        let ring = roof::circle([0.0, 0.0], 8.5, 20);
        let b = build(Landmark::GalataTower, &site(&ring, &[])).unwrap();
        assert!((top(&b) - 66.9).abs() < 0.1);
        assert!((reach(&b, (20.0, 40.0), "landmark_rubble") - 8.57).abs() < 0.1);
    }

    #[test]
    fn curved_galleries_are_titanium_and_square_ones_stone() {
        let mut t = Tags::new();
        skin(&roof::circle([0.0, 0.0], 12.0, 20), 1.0, &mut t);
        assert_eq!(t["roof:shape"], "skillion");
        assert_eq!(t["roof:direction"], "57");
        let mut t: Tags = [("building:colour".to_string(), "red".to_string())].into();
        let square = [[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0]];
        skin(&square, 1.0, &mut t);
        assert!(!t.contains_key("roof:shape"));
        // a petal traced with six corners is still curved, a hall with eight still square
        assert!(!is_square(&roof::circle([0.0, 0.0], 12.0, 6)));
        let hall = [
            [0.0, 0.0],
            [6.0, 0.0],
            [6.0, 1.0],
            [12.0, 1.0],
            [12.0, 9.0],
            [5.0, 9.0],
            [5.0, 7.0],
            [0.0, 7.0],
        ];
        assert!(is_square(&hall));
        // what the map says stays
        assert_eq!(t["building:colour"], "red");
    }

    #[test]
    fn a_famous_building_with_a_few_parts_still_stands() {
        let map = |parts: usize| {
            let (mut xml, mut id) = (String::from("<osm>"), 0);
            let mut square = |x: f64, y: f64, half: f64, tags: &str| {
                let first = id + 1;
                for (a, b) in [(-half, -half), (half, -half), (half, half), (-half, half)] {
                    id += 1;
                    xml += &format!(
                        r#"<node id="{id}" lat="{:.8}" lon="{:.8}"/>"#,
                        31.62 + (y + b) / 111_195.0,
                        74.8765 + (x + a) / 94_690.0
                    );
                }
                let refs: String = (first..=id)
                    .chain([first])
                    .map(|r| format!(r#"<nd ref="{r}"/>"#))
                    .collect();
                xml += &format!(r#"<way id="{}">{refs}{tags}</way>"#, 1000 + id);
            };
            let shrine = r#"<tag k="building" v="gurdwara"/><tag k="wikidata" v="Q180422"/>"#;
            square(0.0, 0.0, 8.0, shrine);
            for k in 0..parts {
                let part = r#"<tag k="building:part" v="yes"/><tag k="height" v="9"/>"#;
                // (they cover the outline, so it is hidden by them)
                square(k as f64 % 2.0 * 6.0 - 3.0, 0.0, 5.0, part);
            }
            xml + "</osm>"
        };
        let drawn = |parts: usize, on: bool| {
            let o = crate::BuildOptions {
                known_landmarks: on,
                ..Default::default()
            };
            let (scene, st) = crate::build_from_osm(&map(parts), &o).unwrap();
            let gold = scene.parts.iter().any(|p| p.name == "landmark_gold");
            assert_eq!(gold, st.features.contains_key(COUNT));
            (gold, st.buildings + st.building_parts)
        };
        assert_eq!(drawn(0, true), (true, 1));
        assert_eq!(drawn(2, true), (true, 1));
        // drawn by its parts, as the map has it
        assert_eq!(drawn(5, true), drawn(5, false));
        assert!(!drawn(2, false).0);
    }
}
