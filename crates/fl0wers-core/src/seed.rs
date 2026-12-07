// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stable random seeds, one per stage and object.
//!
//! Every random choice (style draws, tree shapes, ruin damage) takes its seed from
//! `of(object key, stage name, user seed)`. The object key comes from the OSM id or from
//! the object's real position on Earth (not from the scene centre), so:
//! - the same building gets the same draw whichever area or tile it is built in;
//! - changing one stage's seed (say the ruin) leaves every other stage alone;
//! - adding or removing one object does not shift the random numbers of the others.

use std::cell::Cell;

thread_local! {
    /// The scene's projection (lat0, lon0, kx, ky) while a build runs.
    static ANCHOR: Cell<Option<[f64; 4]>> = const { Cell::new(None) };
}

/// Set while a build runs; restores the previous anchor when dropped.
pub struct AnchorGuard(Option<[f64; 4]>);
impl Drop for AnchorGuard {
    fn drop(&mut self) {
        ANCHOR.with(|a| a.set(self.0));
    }
}

/// Anchor local metres (x east, y north) to Earth for this thread's build.
pub fn anchor(lat0: f64, lon0: f64, kx: f64, ky: f64) -> AnchorGuard {
    AnchorGuard(ANCHOR.with(|a| a.replace(Some([lat0, lon0, kx, ky]))))
}

/// A key for a point: its real position rounded to 10 cm (local metres without an anchor).
pub fn key_xy(x: f64, y: f64) -> u64 {
    let (a, b) = ANCHOR.with(|a| match a.get() {
        Some([lat0, lon0, kx, ky]) => {
            let (lat, lon) = (lat0 + y / ky, lon0 + x / kx);
            ((lon * 1e6).round() as i64, (lat * 1e6).round() as i64)
        }
        None => ((x * 10.0).round() as i64, (y * 10.0).round() as i64),
    });
    mix(a as u64 ^ mix(b as u64))
}

/// A key for an OSM object: its id when it has one, else its first point.
pub fn key_osm(id: i64, first: [f64; 2]) -> u64 {
    if id != 0 {
        mix(id as u64 ^ 0x05_u64.rotate_left(60))
    } else {
        key_xy(first[0], first[1])
    }
}

/// The seed for one object in one stage.
pub fn of(key: u64, stage: &str, seed: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in stage.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    mix(key ^ mix(h ^ mix(seed)))
}

/// A number in 0..1 for (key, stage).
pub fn unit(key: u64, stage: &str) -> f64 {
    (of(key, stage, 0) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_place_same_key_whatever_the_centre() {
        // the same point seen from two scene centres 400 m apart
        let k = 111_195.0;
        let (lat, lon) = (39.92, 32.85);
        let key_from = |lat0: f64, lon0: f64| {
            let kx = k * lat0.to_radians().cos();
            let _g = anchor(lat0, lon0, kx, k);
            key_xy((lon - lon0) * kx, (lat - lat0) * k)
        };
        assert_eq!(key_from(39.92, 32.85), key_from(39.9236, 32.8547));
        assert_ne!(of(1, "ruin", 0), of(1, "trees", 0));
        assert_ne!(of(1, "ruin", 0), of(1, "ruin", 1));
    }
}
