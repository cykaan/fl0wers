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
    /// Of ten detached houses, how many have two storeys rather than one.
    pub two: f64,
    /// Of ten houses, how many have a chimney; whether it is of brick, and has pots.
    pub chimneys: f64,
    pub stack: Stack,
    /// Of ten town buildings with a pitched roof, how many have dormers.
    pub dormers: f64,
    /// Small buildings of no kind given are houses of one storey, however close they stand.
    pub low: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stack {
    Plaster,
    Brick,
    Pots,
}

/// Houses given the storeys usual for them.
pub const STOREYS: &str = "houses with no height, given one to three storeys as usual in their country, guessed (--no-guessed-styles)";

/// Whether `building=<kind>` is a home for a family or two.
pub fn is_house(kind: &str) -> bool {
    matches!(
        kind,
        "house"
            | "detached"
            | "semidetached_house"
            | "terrace"
            | "bungalow"
            | "villa"
            | "farm"
            | "cabin"
            | "hut"
    )
}

/// How many storeys a building the map calls a house has where it does not say. In a sample of
/// suburbs on three continents nearly all have one or two, a loft not among them; which of the
/// two is more common depends on the country. `u` is the house's own draw, 0..1.
pub fn storeys_of_house(h: &Habit, kind: &str, area: f64, attached: bool, u: f64) -> f64 {
    match kind {
        "bungalow" | "cabin" | "hut" => 1.0,
        // a row of houses keeps one height
        "terrace" | "semidetached_house" => 2.0,
        _ if attached => 2.0,
        _ => {
            // a wide house is more often low, a narrow one goes up
            let two = h.two / 10.0 + ((140.0 - area) / 400.0).clamp(-0.2, 0.2);
            if u < two {
                2.0
            } else {
                1.0
            }
        }
    }
}

impl Habit {
    const fn chimneys(mut self, of_ten: f64, stack: Stack) -> Habit {
        self.chimneys = of_ten;
        self.stack = stack;
        self
    }

    const fn two(mut self, two: f64) -> Habit {
        self.two = two;
        self
    }

    const fn low(mut self) -> Habit {
        self.low = true;
        self
    }

    const fn dormers(mut self, of_ten: f64) -> Habit {
        self.dormers = of_ten;
        self
    }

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

const IRON: [f32; 3] = [0.61, 0.62, 0.61];
const RUSTY: [f32; 3] = [0.49, 0.36, 0.29];
const OLD_IRON: [f32; 3] = [0.54, 0.50, 0.46];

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
        two: 6.5,
        chimneys: 5.0,
        stack: Stack::Plaster,
        dormers: 0.0,
        low: false,
    }
}

/// Everywhere not listed: small low houses.
const ELSEWHERE: Habit = habit(3.0, 300.0, false, TILES);

/// South, west, north, east.
const LANDS: &[([f64; 4], Habit)] = &[
    // Ireland and Britain: slate and brown tile
    (
        [49.8, -11.0, 51.15, 1.5],
        habit(4.0, 600.0, false, &[SLATE, BROWN, OLD_TILE])
            .dormers(4.0)
            .chimneys(9.0, Stack::Pots)
            .two(10.0)
            .with(Garden::Hedges),
    ),
    (
        [51.15, -11.0, 61.0, 1.9],
        habit(4.0, 600.0, false, &[SLATE, SLATE, BROWN, OLD_TILE])
            .dormers(4.0)
            .chimneys(9.0, Stack::Pots)
            .two(10.0)
            .with(Garden::Hedges),
    ),
    // the Low Countries: orange and black pantiles
    (
        [50.7, 2.5, 53.7, 7.1],
        habit(5.0, 700.0, false, &[TILE, TILE, DARK, BROWN])
            .dormers(7.0)
            .chimneys(8.0, Stack::Brick)
            .two(9.0)
            .with(Garden::Hedges),
    ),
    // France north of the Loire and the Massif: slate and zinc; south of it canal tiles
    (
        [46.0, -5.2, 51.15, 7.5],
        habit(7.0, 1200.0, true, &[ZINC, SLATE, ZINC, BROWN])
            .dormers(9.0)
            .chimneys(9.0, Stack::Brick)
            .two(4.0)
            .with(Garden::Hedges),
    ),
    (
        [42.4, -1.8, 46.0, 7.4],
        habit(5.0, 1200.0, true, OLD_TILES)
            .dormers(4.0)
            .chimneys(8.0, Stack::Plaster)
            .two(4.0),
    ),
    // Italy down to Rome; further south old houses have terraces
    (
        [41.3, 6.6, 46.0, 14.2],
        habit(7.0, 2500.0, false, OLD_TILES).dormers(2.0),
    ),
    // Germany, the Alps, Bohemia, Poland
    (
        [45.8, 5.9, 55.0, 24.0],
        habit(6.0, 1200.0, true, &[TILE, OLD_TILE, TILE, BROWN, DARK])
            .dormers(8.0)
            .chimneys(8.0, Stack::Brick)
            .two(5.0)
            .with(Garden::Hedges),
    ),
    // the Balkans
    (
        [41.9, 13.4, 48.5, 28.5],
        habit(6.0, 1200.0, false, OLD_TILES).dormers(4.0),
    ),
    // Scandinavia and Finland
    (
        [54.5, 4.5, 71.5, 31.0],
        habit(5.0, 1000.0, true, &[TILE, DARK, BROWN, DARK])
            .dormers(7.0)
            .chimneys(9.0, Stack::Brick)
            .two(6.0)
            .with(Garden::Hedges),
    ),
    // Iberia inland and north; its town blocks are flat
    (
        [36.0, -9.6, 43.9, 3.4],
        habit(3.0, 500.0, false, OLD_TILES)
            .dormers(4.0)
            .chimneys(6.0, Stack::Plaster)
            .two(5.0),
    ),
    // the United States and Canada: asphalt shingles
    (
        [32.5, -125.0, 60.0, -52.0],
        habit(3.0, 550.0, false, &[SHINGLE, WARM_SHINGLE, DARK, BROWN])
            .chimneys(5.0, Stack::Brick)
            .two(3.5)
            .with(Garden::Boards),
    ),
    (
        [25.0, -98.0, 32.5, -79.0],
        habit(3.0, 550.0, false, &[SHINGLE, WARM_SHINGLE, BROWN])
            .chimneys(2.0, Stack::Brick)
            .two(3.5)
            .with(Garden::Boards),
    ),
    // Japan: dark glazed tiles
    (
        [30.0, 129.0, 46.0, 146.5],
        habit(3.0, 300.0, false, &[SLATE, DARK, BROWN, SLATE])
            .chimneys(0.0, Stack::Plaster)
            .two(10.0),
    ),
    // Australia and New Zealand
    (
        [-47.5, 112.0, -27.0, 179.0],
        habit(3.0, 550.0, false, &[TILE, BROWN, SHINGLE, DARK])
            .chimneys(3.0, Stack::Brick)
            .two(3.0)
            .with(Garden::Boards),
    ),
    // the Cyclades: terraces
    (
        [36.3, 24.3, 37.75, 26.05],
        habit(0.0, 0.0, false, TILES).chimneys(0.0, Stack::Plaster),
    ),
    // the south-east of Turkey, Mardin, Midyat, Şanlıurfa: flat roofs of stone and earth
    (
        [36.6, 38.0, 37.75, 42.6],
        habit(0.0, 0.0, false, TILES).chimneys(0.0, Stack::Plaster),
    ),
    // Turkey
    ([35.8, 25.6, 42.2, 44.9], ELSEWHERE),
    // Africa south of the Sahara: low houses under corrugated iron
    (
        [-22.0, -17.5, 12.0, 51.5],
        habit(2.0, 400.0, false, &[IRON, OLD_IRON, RUSTY, IRON])
            .two(1.0)
            .chimneys(0.0, Stack::Plaster)
            .low(),
    ),
    // India and its neighbours, the south coast of China: terraces
    (
        [5.0, 73.0, 30.5, 92.5],
        habit(0.0, 0.0, false, TILES).chimneys(0.0, Stack::Plaster),
    ),
    (
        [18.0, 105.0, 26.5, 122.5],
        habit(0.0, 0.0, false, TILES).chimneys(0.0, Stack::Plaster),
    ),
    // from the Sahara to the Gulf and the Indus, roofs are terraces
    (
        [12.0, -17.5, 35.8, 73.0],
        habit(0.0, 0.0, false, TILES).chimneys(0.0, Stack::Plaster),
    ),
];

pub fn at(lat: f64, lon: f64) -> Habit {
    let mut land = LANDS
        .iter()
        .find(|(b, _)| lat >= b[0] && lon >= b[1] && lat < b[2] && lon < b[3])
        .map_or(ELSEWHERE, |l| l.1);
    if lat.abs() < 23.5 {
        land.chimneys = 0.0; // no winter
    }
    land
}

/// The Cyclades, Santorini and Mykonos: whitewashed houses of one or two storeys.
pub fn white_isles(lat: f64, lon: f64) -> bool {
    (36.3..37.75).contains(&lat) && (24.3..26.05).contains(&lon)
}

/// Whether the open ground there is sand and gravel, not grass and soil: Egypt and the Sahara,
/// Arabia, the Syrian desert. Coarse, as the rest: boxes without the Nile's delta and the coast.
pub fn desert(lat: f64, lon: f64) -> bool {
    [
        [15.0, -16.0, 30.1, 60.0],
        [30.1, 36.2, 34.5, 48.0],
        [30.1, -2.0, 32.5, 24.0],
    ]
    .iter()
    .any(|b| lat >= b[0] && lon >= b[1] && lat < b[2] && lon < b[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_houses_and_terraces() {
        assert!(at(-1.313, 36.788).low && at(-1.313, 36.788).storeys > 0.0);
        assert!(!at(41.0, 29.0).low);
        // Hong Kong, Jaipur, Mardin: flat; Istanbul pitched
        for (a, b) in [(22.3, 114.2), (26.9, 75.8), (37.31, 40.73)] {
            assert_eq!(at(a, b).storeys, 0.0);
        }
        assert!(at(41.0, 29.0).storeys > 0.0);
    }

    #[test]
    fn deserts() {
        // Giza, Mecca, Abu Dhabi, Riyadh; not Istanbul, Şanlıurfa, Jerusalem, Alexandria, Delhi
        for (a, b) in [(29.98, 31.13), (21.42, 39.83), (24.41, 54.47), (24.7, 46.7)] {
            assert!(desert(a, b));
        }
        for (a, b) in [
            (41.0, 29.0),
            (37.2, 38.9),
            (31.78, 35.23),
            (31.2, 29.9),
            (28.6, 77.2),
        ] {
            assert!(!desert(a, b));
        }
    }

    #[test]
    fn houses_are_low_and_how_low_depends_on_the_country() {
        let mean = |lat: f64, lon: f64, area: f64| {
            let h = at(lat, lon);
            (0..100)
                .map(|k| storeys_of_house(&h, "house", area, false, k as f64 / 100.0))
                .sum::<f64>()
                / 100.0
        };
        let (perth, leeds, seattle) = (
            mean(-32.0, 115.8, 140.0),
            mean(53.8, -1.6, 140.0),
            mean(47.7, -122.4, 140.0),
        );
        assert!(perth < 1.5 && seattle < 1.5 && leeds > 1.9);
        assert!(mean(47.7, -122.4, 250.0) < seattle);
        let h = at(47.7, -122.4);
        assert_eq!(storeys_of_house(&h, "bungalow", 90.0, false, 0.0), 1.0);
        assert_eq!(storeys_of_house(&h, "terrace", 90.0, false, 0.99), 2.0);
        assert_eq!(storeys_of_house(&h, "house", 90.0, true, 0.99), 2.0);
    }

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
