// SPDX-License-Identifier: MIT OR Apache-2.0
//! What roof a house has where the map does not say, by where it stands: up to how many
//! storeys buildings are pitched there, how large they may be, and what covers them.
//!
//! Coarse on purpose: boxes of latitude and longitude, first match wins. A guess, part of the
//! roof guess (`guess_roofs`), and only for a building with no `roof:shape` or `roof:colour`.

/// What lies round a detached house.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Garden {
    /// Nothing we could guess: walled yards, fields, bare ground.
    None,
    /// Lawns behind hedges, some fences.
    Hedges,
    /// Lawns behind board fences.
    Boards,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Habit {
    /// Pitched up to this many storeys, and this footprint (m²).
    pub storeys: f64,
    pub area: f64,
    /// Blocks of flats are pitched too.
    pub flats: bool,
    /// What the roofs are covered with; which one a house has is drawn by its place.
    pub covers: &'static [[f32; 3]],
    pub garden: Garden,
}

impl Habit {
    const fn with(mut self, garden: Garden) -> Habit {
        self.garden = garden;
        self
    }
}

const TILE: [f32; 3] = [0.66, 0.33, 0.22];
const OLD_TILE: [f32; 3] = [0.62, 0.40, 0.29];
const PALE_TILE: [f32; 3] = [0.70, 0.47, 0.34];
const BROWN: [f32; 3] = [0.42, 0.31, 0.25];
const SLATE: [f32; 3] = [0.34, 0.36, 0.40];
const DARK: [f32; 3] = [0.29, 0.29, 0.31];
const ZINC: [f32; 3] = [0.50, 0.54, 0.58];
const SHINGLE: [f32; 3] = [0.44, 0.41, 0.38];
const WARM_SHINGLE: [f32; 3] = [0.50, 0.42, 0.34];

const TILES: &[[f32; 3]] = &[TILE];
const OLD_TILES: &[[f32; 3]] = &[TILE, OLD_TILE, PALE_TILE];

/// A building with a point further in from its walls than this (m) has a flat roof, unless the
/// map says otherwise: stations, halls and malls, not houses with rooms and windows.
pub const DEEPEST: f64 = 13.0;

const fn habit(storeys: f64, area: f64, flats: bool, covers: &'static [[f32; 3]]) -> Habit {
    Habit {
        storeys,
        area,
        flats,
        covers,
        garden: Garden::None,
    }
}

/// Everywhere not listed: small low houses.
const ELSEWHERE: Habit = habit(3.0, 300.0, false, TILES);

/// South, west, north, east.
const LANDS: &[([f64; 4], Habit)] = &[
    // Ireland and Britain: slate and brown tile
    (
        [49.8, -11.0, 51.15, 1.5],
        habit(4.0, 600.0, false, &[SLATE, BROWN, OLD_TILE]).with(Garden::Hedges),
    ),
    (
        [51.15, -11.0, 61.0, 1.9],
        habit(4.0, 600.0, false, &[SLATE, SLATE, BROWN, OLD_TILE]).with(Garden::Hedges),
    ),
    // the Low Countries: orange and black pantiles
    (
        [50.7, 2.5, 53.7, 7.1],
        habit(4.0, 700.0, false, &[TILE, TILE, DARK, BROWN]).with(Garden::Hedges),
    ),
    // France north of the Loire and the Massif: slate and zinc; south of it canal tiles
    (
        [46.0, -5.2, 51.15, 7.5],
        habit(7.0, 1200.0, true, &[ZINC, SLATE, ZINC, BROWN]).with(Garden::Hedges),
    ),
    ([42.4, -1.8, 46.0, 7.4], habit(5.0, 1200.0, true, OLD_TILES)),
    // Italy down to Rome; further south old houses have terraces
    (
        [41.3, 6.6, 46.0, 14.2],
        habit(7.0, 2500.0, false, OLD_TILES),
    ),
    // Germany, the Alps, Bohemia, Poland
    (
        [45.8, 5.9, 55.0, 24.0],
        habit(6.0, 1200.0, true, &[TILE, OLD_TILE, TILE, BROWN, DARK]).with(Garden::Hedges),
    ),
    // the Balkans
    (
        [41.9, 13.4, 48.5, 28.5],
        habit(6.0, 1200.0, false, OLD_TILES),
    ),
    // Scandinavia and Finland
    (
        [54.5, 4.5, 71.5, 31.0],
        habit(5.0, 1000.0, true, &[TILE, DARK, BROWN, DARK]).with(Garden::Hedges),
    ),
    // Iberia inland and north; its town blocks are flat
    ([36.0, -9.6, 43.9, 3.4], habit(3.0, 500.0, false, OLD_TILES)),
    // the United States and Canada: asphalt shingles
    (
        [32.5, -125.0, 60.0, -52.0],
        habit(3.0, 550.0, false, &[SHINGLE, WARM_SHINGLE, DARK, BROWN]).with(Garden::Boards),
    ),
    (
        [25.0, -98.0, 32.5, -79.0],
        habit(3.0, 550.0, false, &[SHINGLE, WARM_SHINGLE, BROWN]).with(Garden::Boards),
    ),
    // Japan: dark glazed tiles
    (
        [30.0, 129.0, 46.0, 146.5],
        habit(3.0, 300.0, false, &[SLATE, DARK, BROWN, SLATE]),
    ),
    // Australia and New Zealand
    (
        [-47.5, 112.0, -27.0, 179.0],
        habit(3.0, 550.0, false, &[TILE, BROWN, SHINGLE, DARK]).with(Garden::Boards),
    ),
    // Turkey
    ([35.8, 25.6, 42.2, 44.9], ELSEWHERE),
    // from the Sahara to the Gulf and the Indus, roofs are terraces
    ([12.0, -17.5, 35.8, 73.0], habit(0.0, 0.0, false, TILES)),
];

pub fn at(lat: f64, lon: f64) -> Habit {
    LANDS
        .iter()
        .find(|(b, _)| lat >= b[0] && lon >= b[1] && lat < b[2] && lon < b[3])
        .map_or(ELSEWHERE, |l| l.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_land_has_its_roofs() {
        let tiled = |h: Habit| h.covers[0] == TILE;
        assert!(tiled(at(43.47, 11.04)) && at(43.47, 11.04).storeys == 7.0); // San Gimignano
        assert!(!tiled(at(33.67, -117.78))); // Irvine, California
        assert_eq!(at(48.86, 2.29).covers[0], ZINC); // Paris
        assert_eq!(at(51.5, -0.12).covers[0], SLATE); // London
        assert!(tiled(at(52.63, 4.66))); // Holland
        assert!(at(48.14, 11.57).flats); // Munich
        assert_eq!(at(25.2, 55.27).storeys, 0.0); // Dubai
        assert_eq!(at(41.01, 28.98), ELSEWHERE); // Istanbul
        assert_eq!(at(40.85, 14.27), ELSEWHERE); // Naples
    }
}
