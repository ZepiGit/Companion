//! Summoner's Rift minimap registry and walkable jungler graph.
//!
//! Faithful port of Scoutr's `coach_core.map` (61 named locations, minimap
//! fractions, absolute regions) and `coach_core.jungler_graph` (88 undirected
//! edges, per-edge travel seconds, all-pairs Dijkstra). Node order is part of the
//! contract: the estimator sums masses and neighbour weights in index order, so
//! reordering anything here changes the posterior in the last bits.
//!
//! Source: `scoutr-backend.exe` (SHA-256 `ec264d9f8a50bbae611b2544b71396934e71c20e4cdeb1f69f2bee5e625b6e56`),
//! constants copied from the pyc `LOAD_CONST` values; edge seconds are the
//! `round(max(hypot * 15000/370 * detour, 1.0), 2)` results of `_edge_travel_s`.
//! Coordinates: `(0, 0)` is the top-left of the minimap, blue base bottom-left,
//! red base top-right.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::OnceLock;

/// Number of named map locations (nodes of the graph / posterior length).
pub(crate) const LOCATION_COUNT: usize = 61;
/// Index of `Dragon Pit` in [`LOCATIONS`].
pub(crate) const DRAGON_PIT: usize = 0;
/// Index of `Baron Pit` in [`LOCATIONS`] (also the Herald/Grubs pit node).
pub(crate) const BARON_PIT: usize = 1;
/// Index of `Blue Nexus` (blue fountain anchor).
pub(crate) const BLUE_NEXUS: usize = 59;
/// Index of `Red Nexus` (red fountain anchor).
pub(crate) const RED_NEXUS: usize = 60;

/// Team colour of a base, camp or turret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Blue,
    Red,
}

impl Side {
    /// `0` for blue, `1` for red; used to index per-side tables.
    pub const fn index(self) -> usize {
        match self {
            Side::Blue => 0,
            Side::Red => 1,
        }
    }

    pub const fn opposite(self) -> Side {
        match self {
            Side::Blue => Side::Red,
            Side::Red => Side::Blue,
        }
    }

    /// Accepts the colour (`blue`/`red`) or Riot team (`ORDER`/`CHAOS`)
    /// vocabulary, case-insensitive, whitespace trimmed. `None` for anything else.
    pub fn parse(raw: &str) -> Option<Side> {
        let value = raw.trim();
        if value.eq_ignore_ascii_case("blue") || value.eq_ignore_ascii_case("order") {
            Some(Side::Blue)
        } else if value.eq_ignore_ascii_case("red") || value.eq_ignore_ascii_case("chaos") {
            Some(Side::Red)
        } else {
            None
        }
    }
}

/// One named map location. `x`/`y` are minimap fractions; `region` is the
/// coarse absolute region (`TOP_LANE`, `BLUE_JUNGLE_BOT`, `RED_BASE`, ...);
/// `side` is the owning side for owned objects and `None` when neutral.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Location {
    pub name: &'static str,
    pub region: &'static str,
    pub side: Option<Side>,
    pub x: f64,
    pub y: f64,
}

pub(crate) static LOCATIONS: [Location; LOCATION_COUNT] = [
    Location {
        name: "Dragon Pit",
        region: "BOT_RIVER",
        side: None,
        x: 0.68,
        y: 0.693,
    },
    Location {
        name: "Baron Pit",
        region: "TOP_RIVER",
        side: None,
        x: 0.35,
        y: 0.32,
    },
    Location {
        name: "Blue Red Buff",
        region: "BLUE_JUNGLE_BOT",
        side: Some(Side::Blue),
        x: 0.541,
        y: 0.718,
    },
    Location {
        name: "Blue Blue Buff",
        region: "BLUE_JUNGLE_TOP",
        side: Some(Side::Blue),
        x: 0.271,
        y: 0.478,
    },
    Location {
        name: "Red Red Buff",
        region: "RED_JUNGLE_TOP",
        side: Some(Side::Red),
        x: 0.489,
        y: 0.282,
    },
    Location {
        name: "Red Blue Buff",
        region: "RED_JUNGLE_BOT",
        side: Some(Side::Red),
        x: 0.756,
        y: 0.54,
    },
    Location {
        name: "Blue Raptors",
        region: "BLUE_JUNGLE_BOT",
        side: Some(Side::Blue),
        x: 0.487,
        y: 0.636,
    },
    Location {
        name: "Blue Wolves",
        region: "BLUE_JUNGLE_TOP",
        side: Some(Side::Blue),
        x: 0.284,
        y: 0.567,
    },
    Location {
        name: "Blue Gromp",
        region: "BLUE_JUNGLE_TOP",
        side: Some(Side::Blue),
        x: 0.179,
        y: 0.44,
    },
    Location {
        name: "Blue Krugs",
        region: "BLUE_JUNGLE_BOT",
        side: Some(Side::Blue),
        x: 0.577,
        y: 0.811,
    },
    Location {
        name: "Red Raptors",
        region: "RED_JUNGLE_TOP",
        side: Some(Side::Red),
        x: 0.539,
        y: 0.373,
    },
    Location {
        name: "Red Wolves",
        region: "RED_JUNGLE_BOT",
        side: Some(Side::Red),
        x: 0.752,
        y: 0.447,
    },
    Location {
        name: "Red Gromp",
        region: "RED_JUNGLE_BOT",
        side: Some(Side::Red),
        x: 0.855,
        y: 0.56,
    },
    Location {
        name: "Red Krugs",
        region: "RED_JUNGLE_TOP",
        side: Some(Side::Red),
        x: 0.444,
        y: 0.204,
    },
    Location {
        name: "Top Scuttler",
        region: "TOP_RIVER",
        side: None,
        x: 0.312,
        y: 0.358,
    },
    Location {
        name: "Bot Scuttler",
        region: "BOT_RIVER",
        side: None,
        x: 0.714,
        y: 0.642,
    },
    Location {
        name: "Top River",
        region: "TOP_RIVER",
        side: None,
        x: 0.246,
        y: 0.258,
    },
    Location {
        name: "Bot River",
        region: "BOT_RIVER",
        side: None,
        x: 0.784,
        y: 0.727,
    },
    Location {
        name: "Top Tri-bush",
        region: "TOP_RIVER",
        side: None,
        x: 0.31,
        y: 0.225,
    },
    Location {
        name: "Bot Tri-bush",
        region: "BOT_RIVER",
        side: None,
        x: 0.714,
        y: 0.782,
    },
    Location {
        name: "Top Lane Bush",
        region: "TOP_LANE",
        side: None,
        x: 0.141,
        y: 0.164,
    },
    Location {
        name: "Mid Top Bush",
        region: "MID_LANE",
        side: None,
        x: 0.447,
        y: 0.455,
    },
    Location {
        name: "Mid Bot Bush",
        region: "MID_LANE",
        side: None,
        x: 0.585,
        y: 0.567,
    },
    Location {
        name: "Bot Lane Bush",
        region: "BOT_LANE",
        side: None,
        x: 0.88,
        y: 0.842,
    },
    Location {
        name: "Top Alcove",
        region: "TOP_LANE",
        side: None,
        x: 0.118,
        y: 0.144,
    },
    Location {
        name: "Bot Alcove",
        region: "BOT_LANE",
        side: None,
        x: 0.917,
        y: 0.876,
    },
    Location {
        name: "Blue Top Outer Turret",
        region: "TOP_LANE",
        side: Some(Side::Blue),
        x: 0.094,
        y: 0.293,
    },
    Location {
        name: "Blue Top Inner Turret",
        region: "TOP_LANE",
        side: Some(Side::Blue),
        x: 0.132,
        y: 0.549,
    },
    Location {
        name: "Blue Mid Outer Turret",
        region: "MID_LANE",
        side: Some(Side::Blue),
        x: 0.41,
        y: 0.573,
    },
    Location {
        name: "Blue Mid Inner Turret",
        region: "MID_LANE",
        side: Some(Side::Blue),
        x: 0.357,
        y: 0.682,
    },
    Location {
        name: "Blue Bot Outer Turret",
        region: "BOT_LANE",
        side: Some(Side::Blue),
        x: 0.72,
        y: 0.911,
    },
    Location {
        name: "Blue Bot Inner Turret",
        region: "BOT_LANE",
        side: Some(Side::Blue),
        x: 0.481,
        y: 0.887,
    },
    Location {
        name: "Red Top Outer Turret",
        region: "TOP_LANE",
        side: Some(Side::Red),
        x: 0.308,
        y: 0.111,
    },
    Location {
        name: "Red Top Inner Turret",
        region: "TOP_LANE",
        side: Some(Side::Red),
        x: 0.551,
        y: 0.136,
    },
    Location {
        name: "Red Mid Outer Turret",
        region: "MID_LANE",
        side: Some(Side::Red),
        x: 0.615,
        y: 0.442,
    },
    Location {
        name: "Red Mid Inner Turret",
        region: "MID_LANE",
        side: Some(Side::Red),
        x: 0.662,
        y: 0.336,
    },
    Location {
        name: "Red Bot Outer Turret",
        region: "BOT_LANE",
        side: Some(Side::Red),
        x: 0.938,
        y: 0.702,
    },
    Location {
        name: "Red Bot Inner Turret",
        region: "BOT_LANE",
        side: Some(Side::Red),
        x: 0.893,
        y: 0.462,
    },
    Location {
        name: "Blue Top Lane (outer-inner)",
        region: "TOP_LANE",
        side: Some(Side::Blue),
        x: 0.107,
        y: 0.418,
    },
    Location {
        name: "Blue Mid Lane (outer-inner)",
        region: "MID_LANE",
        side: Some(Side::Blue),
        x: 0.376,
        y: 0.624,
    },
    Location {
        name: "Blue Bot Lane (outer-inner)",
        region: "BOT_LANE",
        side: Some(Side::Blue),
        x: 0.59,
        y: 0.902,
    },
    Location {
        name: "Red Top Lane (outer-inner)",
        region: "TOP_LANE",
        side: Some(Side::Red),
        x: 0.434,
        y: 0.115,
    },
    Location {
        name: "Red Mid Lane (outer-inner)",
        region: "MID_LANE",
        side: Some(Side::Red),
        x: 0.639,
        y: 0.391,
    },
    Location {
        name: "Red Bot Lane (outer-inner)",
        region: "BOT_LANE",
        side: Some(Side::Red),
        x: 0.915,
        y: 0.585,
    },
    Location {
        name: "Blue Top Lane (inner-inhib)",
        region: "TOP_LANE",
        side: Some(Side::Blue),
        x: 0.117,
        y: 0.631,
    },
    Location {
        name: "Blue Mid Lane (inner-inhib)",
        region: "MID_LANE",
        side: Some(Side::Blue),
        x: 0.306,
        y: 0.7,
    },
    Location {
        name: "Blue Bot Lane (inner-inhib)",
        region: "BOT_LANE",
        side: Some(Side::Blue),
        x: 0.408,
        y: 0.889,
    },
    Location {
        name: "Red Top Lane (inner-inhib)",
        region: "TOP_LANE",
        side: Some(Side::Red),
        x: 0.622,
        y: 0.109,
    },
    Location {
        name: "Red Mid Lane (inner-inhib)",
        region: "MID_LANE",
        side: Some(Side::Red),
        x: 0.714,
        y: 0.311,
    },
    Location {
        name: "Red Bot Lane (inner-inhib)",
        region: "BOT_LANE",
        side: Some(Side::Red),
        x: 0.917,
        y: 0.387,
    },
    Location {
        name: "Blue Top Inhibitor",
        region: "BLUE_BASE",
        side: Some(Side::Blue),
        x: 0.103,
        y: 0.749,
    },
    Location {
        name: "Blue Mid Inhibitor",
        region: "BLUE_BASE",
        side: Some(Side::Blue),
        x: 0.237,
        y: 0.771,
    },
    Location {
        name: "Blue Bot Inhibitor",
        region: "BLUE_BASE",
        side: Some(Side::Blue),
        x: 0.254,
        y: 0.896,
    },
    Location {
        name: "Red Top Inhibitor",
        region: "RED_BASE",
        side: Some(Side::Red),
        x: 0.763,
        y: 0.116,
    },
    Location {
        name: "Red Mid Inhibitor",
        region: "RED_BASE",
        side: Some(Side::Red),
        x: 0.782,
        y: 0.24,
    },
    Location {
        name: "Red Bot Inhibitor",
        region: "RED_BASE",
        side: Some(Side::Red),
        x: 0.915,
        y: 0.253,
    },
    Location {
        name: "Top Lane Center",
        region: "TOP_LANE",
        side: None,
        x: 0.1,
        y: 0.14,
    },
    Location {
        name: "Mid Lane Center",
        region: "MID_LANE",
        side: None,
        x: 0.5,
        y: 0.5,
    },
    Location {
        name: "Bot Lane Center",
        region: "BOT_LANE",
        side: None,
        x: 0.9,
        y: 0.86,
    },
    Location {
        name: "Blue Nexus",
        region: "BLUE_BASE",
        side: Some(Side::Blue),
        x: 0.132,
        y: 0.865,
    },
    Location {
        name: "Red Nexus",
        region: "RED_BASE",
        side: Some(Side::Red),
        x: 0.895,
        y: 0.136,
    },
];

/// Undirected edges as `(node a, node b, travel seconds)` in the original
/// `_EDGE_SPECS` order. Neighbour lists are built from this order, which fixes
/// the floating-point summation order of the estimator's transition step.
const EDGES: [(usize, usize, f64); 88] = [
    (59, 50, 4.85),
    (50, 44, 4.82),
    (44, 27, 3.38),
    (27, 38, 5.41),
    (38, 26, 5.09),
    (26, 56, 6.21),
    (56, 24, 1.0),
    (56, 20, 1.93),
    (24, 20, 1.24),
    (20, 32, 7.1),
    (32, 41, 5.11),
    (41, 33, 4.82),
    (33, 47, 3.08),
    (47, 53, 5.72),
    (53, 60, 5.41),
    (59, 51, 5.71),
    (51, 45, 4.01),
    (45, 29, 2.19),
    (29, 39, 2.47),
    (39, 28, 2.48),
    (28, 57, 4.7),
    (57, 21, 2.82),
    (57, 22, 4.39),
    (57, 34, 5.22),
    (34, 42, 2.29),
    (42, 35, 2.42),
    (35, 48, 2.34),
    (48, 54, 3.99),
    (54, 60, 6.23),
    (59, 52, 5.1),
    (52, 46, 6.25),
    (46, 31, 2.96),
    (31, 40, 4.46),
    (40, 30, 5.28),
    (30, 58, 7.58),
    (58, 25, 1.0),
    (58, 23, 1.09),
    (25, 23, 2.04),
    (23, 36, 6.14),
    (36, 43, 4.83),
    (43, 37, 5.07),
    (37, 49, 3.19),
    (49, 55, 5.43),
    (55, 60, 4.81),
    (50, 51, 6.06),
    (51, 52, 5.63),
    (53, 54, 5.59),
    (54, 55, 5.96),
    (38, 8, 3.51),
    (8, 3, 4.04),
    (3, 7, 3.65),
    (7, 28, 5.88),
    (50, 7, 12.49),
    (8, 16, 9.43),
    (28, 6, 4.64),
    (6, 22, 5.83),
    (6, 2, 3.98),
    (2, 9, 4.04),
    (2, 0, 6.58),
    (9, 40, 4.29),
    (9, 19, 6.81),
    (41, 13, 4.18),
    (13, 4, 3.65),
    (13, 18, 6.6),
    (4, 10, 4.21),
    (4, 1, 6.72),
    (10, 34, 4.79),
    (10, 21, 6.0),
    (11, 34, 6.39),
    (55, 11, 12.33),
    (11, 5, 3.77),
    (5, 12, 4.09),
    (12, 43, 3.03),
    (12, 17, 8.83),
    (16, 26, 7.27),
    (16, 18, 2.92),
    (18, 32, 5.32),
    (16, 14, 4.86),
    (16, 1, 5.4),
    (14, 1, 2.18),
    (1, 21, 8.42),
    (17, 36, 7.27),
    (17, 19, 3.61),
    (19, 30, 6.02),
    (17, 15, 4.46),
    (17, 0, 4.88),
    (15, 0, 2.48),
    (0, 22, 8.0),
];

/// Index of the location nearest to a minimap fraction. Brute force with a
/// strict `<` on squared distance, so the lowest index wins exact ties.
pub(crate) fn nearest_index(x: f64, y: f64) -> usize {
    let mut best = 0;
    let mut best_dist = f64::INFINITY;
    for (index, location) in LOCATIONS.iter().enumerate() {
        let dx = location.x - x;
        let dy = location.y - y;
        let dist = dx * dx + dy * dy;
        if dist < best_dist {
            best = index;
            best_dist = dist;
        }
    }
    best
}

/// The location nearest to a minimap fraction.
pub(crate) fn nearest(x: f64, y: f64) -> &'static Location {
    &LOCATIONS[nearest_index(x, y)]
}

/// Index of a location by exact name.
#[cfg(test)]
fn index_by_name(name: &str) -> Option<usize> {
    LOCATIONS.iter().position(|location| location.name == name)
}

/// Static facts about a node, precomputed once from [`LOCATIONS`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct NodeInfo {
    /// Owning side of a base/camp/turret (`location.side`).
    pub side: Option<Side>,
    /// Region is `BLUE_BASE` or `RED_BASE`.
    pub is_base: bool,
    /// One of the twelve jungle camps (scuttlers excluded).
    pub is_camp: bool,
    /// `Top Scuttler` / `Bot Scuttler`.
    pub is_scuttle: bool,
    /// Region is `TOP_RIVER` or `BOT_RIVER`.
    pub is_river: bool,
    /// `Some(side)` when the region is one of the four side jungles.
    pub jungle_side: Option<Side>,
    /// The location name contains `Turret`.
    pub is_turret: bool,
}

/// Immutable graph and classification tables, built exactly once.
pub(crate) struct Graph {
    /// Adjacency in edge insertion order: `(neighbour, travel seconds)`.
    pub neighbors: Vec<Vec<(usize, f64)>>,
    /// Cheapest incident edge per node (`MIN_EDGE_TRAVEL_S_BY_INDEX`).
    pub min_edge_travel_s: [f64; LOCATION_COUNT],
    /// All-pairs shortest travel seconds (Dijkstra).
    pub travel_times: [[f64; LOCATION_COUNT]; LOCATION_COUNT],
    /// `max(travel_times[i])`, the budget at which an anchor is fully released.
    pub row_max: [f64; LOCATION_COUNT],
    pub nodes: [NodeInfo; LOCATION_COUNT],
    /// Indices of lane-region nodes, ascending.
    pub lane_indices: Vec<usize>,
    /// Indices of the twelve jungle camps, ascending.
    pub camp_indices: Vec<usize>,
    /// Base-region node indices per side (inhibitors + nexus), ascending.
    pub base_indices: [Vec<usize>; 2],
    /// Fountain (own nexus) node per side.
    pub fountain: [usize; 2],
}

#[derive(PartialEq)]
struct Entry(f64, usize);

impl Eq for Entry {}

impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Entry {
    /// Reversed so `BinaryHeap` pops the smallest `(distance, node)` first,
    /// matching `heapq`'s tuple ordering in the original.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .0
            .partial_cmp(&self.0)
            .unwrap_or(Ordering::Equal)
            .then_with(|| other.1.cmp(&self.1))
    }
}

fn dijkstra(neighbors: &[Vec<(usize, f64)>], source: usize) -> [f64; LOCATION_COUNT] {
    let mut dist = [f64::INFINITY; LOCATION_COUNT];
    dist[source] = 0.0;
    let mut heap = BinaryHeap::new();
    heap.push(Entry(0.0, source));
    while let Some(Entry(d, u)) = heap.pop() {
        if d > dist[u] {
            continue;
        }
        for &(v, w) in &neighbors[u] {
            let nd = d + w;
            if nd < dist[v] {
                dist[v] = nd;
                heap.push(Entry(nd, v));
            }
        }
    }
    dist
}

fn build_graph() -> Graph {
    let mut neighbors: Vec<Vec<(usize, f64)>> = vec![Vec::new(); LOCATION_COUNT];
    for &(a, b, travel) in &EDGES {
        neighbors[a].push((b, travel));
        neighbors[b].push((a, travel));
    }
    let mut min_edge_travel_s = [f64::INFINITY; LOCATION_COUNT];
    for (index, row) in neighbors.iter().enumerate() {
        // `min(t for _, t in row, default=inf)`.
        for &(_, travel) in row {
            if travel < min_edge_travel_s[index] {
                min_edge_travel_s[index] = travel;
            }
        }
    }
    let mut travel_times = [[0.0; LOCATION_COUNT]; LOCATION_COUNT];
    let mut row_max = [0.0; LOCATION_COUNT];
    for source in 0..LOCATION_COUNT {
        travel_times[source] = dijkstra(&neighbors, source);
        let mut max = travel_times[source][0];
        for &value in &travel_times[source][1..] {
            if value > max {
                max = value;
            }
        }
        row_max[source] = max;
    }
    let mut nodes = [NodeInfo {
        side: None,
        is_base: false,
        is_camp: false,
        is_scuttle: false,
        is_river: false,
        jungle_side: None,
        is_turret: false,
    }; LOCATION_COUNT];
    let mut lane_indices = Vec::new();
    let mut camp_indices = Vec::new();
    let mut base_indices = [Vec::new(), Vec::new()];
    for (index, location) in LOCATIONS.iter().enumerate() {
        let region = location.region;
        let is_lane = matches!(region, "TOP_LANE" | "MID_LANE" | "BOT_LANE");
        let jungle_side = match region {
            "BLUE_JUNGLE_TOP" | "BLUE_JUNGLE_BOT" => Some(Side::Blue),
            "RED_JUNGLE_TOP" | "RED_JUNGLE_BOT" => Some(Side::Red),
            _ => None,
        };
        let node = NodeInfo {
            side: location.side,
            is_base: matches!(region, "BLUE_BASE" | "RED_BASE"),
            is_camp: jungle_side.is_some(),
            is_scuttle: matches!(location.name, "Top Scuttler" | "Bot Scuttler"),
            is_river: matches!(region, "TOP_RIVER" | "BOT_RIVER"),
            jungle_side,
            is_turret: location.name.contains("Turret"),
        };
        if is_lane {
            lane_indices.push(index);
        }
        if node.is_camp {
            camp_indices.push(index);
        }
        if node.is_base {
            if let Some(side) = node.side {
                base_indices[side.index()].push(index);
            }
        }
        nodes[index] = node;
    }
    Graph {
        neighbors,
        min_edge_travel_s,
        travel_times,
        row_max,
        nodes,
        lane_indices,
        camp_indices,
        base_indices,
        fountain: [BLUE_NEXUS, RED_NEXUS],
    }
}

/// The shared graph; the first call builds it (one Dijkstra per node), later
/// calls are a pointer read.
pub(crate) fn graph() -> &'static Graph {
    static GRAPH: OnceLock<Graph> = OnceLock::new();
    GRAPH.get_or_init(build_graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_the_original_sixty_one_nodes_in_order() {
        assert_eq!(LOCATIONS.len(), 61);
        assert_eq!(LOCATIONS[DRAGON_PIT].name, "Dragon Pit");
        assert_eq!(LOCATIONS[BARON_PIT].name, "Baron Pit");
        assert_eq!(LOCATIONS[BLUE_NEXUS].name, "Blue Nexus");
        assert_eq!(LOCATIONS[RED_NEXUS].name, "Red Nexus");
        let mut names: Vec<&str> = LOCATIONS.iter().map(|l| l.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 61, "names are unique");
        for location in &LOCATIONS {
            if let Some(side) = location.side {
                let prefix = if side == Side::Blue { "Blue " } else { "Red " };
                assert!(location.name.starts_with(prefix), "{}", location.name);
            }
        }
    }

    /// The callout speaks a place by looking its name up in core's table and
    /// falls back to the raw key when the name is unknown. Every name this
    /// map produces must be one core knows.
    #[test]
    fn every_location_name_is_known_to_the_core_callouts() {
        for location in &LOCATIONS {
            for lang in ["en", "es", "fr"] {
                let spoken = companion_core::overlay::callouts::speech_text(location.name, lang);
                assert!(
                    !spoken.contains(location.name),
                    "{} is spoken raw in {lang}: {spoken}",
                    location.name
                );
            }
        }
    }

    #[test]
    fn nearest_resolves_every_point_and_ties_to_lowest_index() {
        assert_eq!(nearest(0.5, 0.5).name, "Mid Lane Center");
        assert_eq!(nearest(0.0, 1.0).name, "Blue Nexus");
        assert_eq!(nearest(1.0, 0.0).name, "Red Nexus");
        // Exactly on a node returns that node.
        for (index, location) in LOCATIONS.iter().enumerate() {
            assert_eq!(nearest_index(location.x, location.y), index);
        }
    }

    #[test]
    fn graph_matches_the_original_all_pairs_checks() {
        let g = graph();
        let edge_count: usize = g.neighbors.iter().map(Vec::len).sum::<usize>() / 2;
        assert_eq!(edge_count, 88);
        let mut max = 0.0f64;
        for i in 0..LOCATION_COUNT {
            assert_eq!(g.travel_times[i][i], 0.0);
            for j in 0..LOCATION_COUNT {
                assert!(g.travel_times[i][j].is_finite(), "connected graph");
                assert!(
                    (g.travel_times[i][j] - g.travel_times[j][i]).abs() < 1e-12,
                    "symmetric shortest-path distance for nodes {i} and {j}"
                );
                max = max.max(g.travel_times[i][j]);
            }
        }
        assert!((max - 60.19).abs() < 1e-9);
        assert!((g.travel_times[RED_NEXUS][BARON_PIT] - 32.99).abs() < 1e-9);
        assert!((g.travel_times[BLUE_NEXUS][DRAGON_PIT] - 32.06).abs() < 1e-9);
        let blue_buff = index_by_name("Blue Blue Buff").unwrap();
        let red_buff = index_by_name("Red Red Buff").unwrap();
        assert!((g.travel_times[blue_buff][red_buff] - 25.59).abs() < 1e-9);
    }

    #[test]
    fn classification_tables_match_the_original_sets() {
        let g = graph();
        assert_eq!(g.base_indices[0], vec![50, 51, 52, 59]);
        assert_eq!(g.base_indices[1], vec![53, 54, 55, 60]);
        assert_eq!(g.camp_indices, (2..=13).collect::<Vec<_>>());
        assert_eq!(g.lane_indices.len(), 33);
        assert_eq!(g.fountain, [BLUE_NEXUS, RED_NEXUS]);
        assert!(g.nodes[index_by_name("Top Scuttler").unwrap()].is_scuttle);
        assert!(!g.nodes[index_by_name("Top Scuttler").unwrap()].is_camp);
    }

    #[test]
    fn side_parse_accepts_colour_and_team_vocabulary() {
        assert_eq!(Side::parse(" Order "), Some(Side::Blue));
        assert_eq!(Side::parse("CHAOS"), Some(Side::Red));
        assert_eq!(Side::parse("red"), Some(Side::Red));
        assert_eq!(Side::parse("spectator"), None);
        assert_eq!(Side::Blue.opposite(), Side::Red);
    }
}
