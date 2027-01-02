//! The live electrical state: which fixtures are switched on, which wires are intact, and what
//! that leaves powered. Recomputed with one search whenever a switch or wire changes, never per
//! frame.

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;

use super::{Kind, PowerMap};

/// Wire ends closer than this are one junction.
const JOIN_DISTANCE: f32 = 0.001;

#[derive(Resource)]
pub struct Grid {
    on: Vec<bool>,
    intact: Vec<bool>,
    energized: Vec<bool>,
    /// The areas that a live box or panel feeds.
    live_areas: HashSet<u32>,
    kinds: Vec<Kind>,
    areas: Vec<Option<u32>>,
    /// Each fixture's junctions; all are joined inside the fixture.
    fixture_junctions: Vec<Vec<usize>>,
    /// Fixtures touching each junction.
    junction_fixtures: Vec<Vec<usize>>,
    /// (wire, far junction) per junction.
    wire_edges: Vec<Vec<(usize, usize)>>,
    feeds: Vec<usize>,
}

/// Merges points within [`JOIN_DISTANCE`]. Points are hashed on rounded millimetres and looked up
/// in the 27 neighbouring cells, so two points straddling a rounding boundary still meet.
#[derive(Default)]
struct Junctions {
    points: Vec<Vec3>,
    cells: HashMap<IVec3, Vec<usize>>,
}

impl Junctions {
    fn id(&mut self, p: Vec3) -> usize {
        let cell = (p / JOIN_DISTANCE).round().as_ivec3();
        for offset in (-1..=1)
            .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| IVec3::new(x, y, z))))
        {
            let found = self
                .cells
                .get(&(cell + offset))
                .into_iter()
                .flatten()
                .find(|&&j| self.points[j].distance(p) <= JOIN_DISTANCE);
            if let Some(&j) = found {
                return j;
            }
        }
        self.points.push(p);
        self.cells
            .entry(cell)
            .or_default()
            .push(self.points.len() - 1);
        self.points.len() - 1
    }
}

impl Grid {
    pub fn new(power: &PowerMap) -> Self {
        let mut junctions = Junctions::default();
        let fixture_junctions: Vec<Vec<usize>> = power
            .fixtures
            .iter()
            .map(|f| f.terminals.iter().map(|&p| junctions.id(p)).collect())
            .collect();
        let ends: Vec<(usize, usize)> = power
            .wires
            .iter()
            .map(|w| (junctions.id(w.from), junctions.id(w.to)))
            .collect();
        let feeds = power.feeds.iter().map(|&p| junctions.id(p)).collect();
        let n = junctions.points.len();
        let mut junction_fixtures = vec![Vec::new(); n];
        for (f, js) in fixture_junctions.iter().enumerate() {
            for &j in js {
                junction_fixtures[j].push(f);
            }
        }
        let mut wire_edges = vec![Vec::new(); n];
        for (w, &(a, b)) in ends.iter().enumerate() {
            wire_edges[a].push((w, b));
            wire_edges[b].push((w, a));
        }
        let count = power.fixtures.len();
        let mut grid = Self {
            on: vec![true; count],
            intact: vec![true; power.wires.len()],
            energized: vec![false; count],
            live_areas: HashSet::new(),
            kinds: power.fixtures.iter().map(|f| f.kind).collect(),
            areas: power.fixtures.iter().map(|f| f.area).collect(),
            fixture_junctions,
            junction_fixtures,
            wire_edges,
            feeds,
        };
        grid.recompute();
        grid
    }

    pub fn kind(&self, fixture: usize) -> Kind {
        self.kinds[fixture]
    }

    pub fn is_on(&self, fixture: usize) -> bool {
        self.on[fixture]
    }

    pub fn energized(&self, fixture: usize) -> bool {
        self.energized[fixture]
    }

    /// Powered and switched on: a lamp glows, a box feeds its area.
    pub fn live(&self, fixture: usize) -> bool {
        self.energized[fixture] && self.on[fixture]
    }

    /// Whether something live feeds this area.
    pub fn area_live(&self, area: u32) -> bool {
        self.live_areas.contains(&area)
    }

    pub fn set_on(&mut self, fixture: usize, on: bool) {
        self.on[fixture] = on;
        self.recompute();
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "destruction will cut wires"))]
    pub fn cut(&mut self, wire: usize) {
        self.intact[wire] = false;
        self.recompute();
    }

    fn recompute(&mut self) {
        let mut seen = vec![false; self.junction_fixtures.len()];
        let mut stack = Vec::new();
        let sources = self.feeds.iter().copied().chain(
            (0..self.kinds.len())
                .filter(|&f| self.is_transformer(f) && self.on[f])
                .flat_map(|f| self.fixture_junctions[f].iter().copied()),
        );
        for j in sources {
            if !std::mem::replace(&mut seen[j], true) {
                stack.push(j);
            }
        }
        while let Some(j) = stack.pop() {
            let through_wires = self.wire_edges[j]
                .iter()
                .filter(|&&(w, _)| self.intact[w])
                .map(|&(_, far)| far);
            let through_fixtures = self.junction_fixtures[j]
                .iter()
                .flat_map(|&f| self.fixture_junctions[f].iter().copied());
            for next in through_wires.chain(through_fixtures).collect::<Vec<_>>() {
                if !std::mem::replace(&mut seen[next], true) {
                    stack.push(next);
                }
            }
        }
        for f in 0..self.kinds.len() {
            self.energized[f] =
                self.is_transformer(f) || self.fixture_junctions[f].iter().any(|&j| seen[j]);
        }
        self.live_areas = (0..self.kinds.len())
            .filter(|&f| matches!(self.kinds[f], Kind::Box | Kind::Panel | Kind::MainPanel))
            .filter(|&f| self.live(f))
            .filter_map(|f| self.areas[f])
            .collect();
        for f in 0..self.kinds.len() {
            if matches!(
                self.kinds[f],
                Kind::ShortLight | Kind::CeilingLight | Kind::RoomLight | Kind::HallLight
            ) {
                self.energized[f] = self.areas[f].is_some_and(|a| self.area_live(a));
            }
        }
    }

    fn is_transformer(&self, f: usize) -> bool {
        matches!(self.kinds[f], Kind::TransformerPole | Kind::TransformerPad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::power::{Fixture, Wire};

    fn fixture(kind: Kind, terminals: &[Vec3], area: Option<u32>) -> Fixture {
        Fixture {
            kind,
            at: IVec2::ZERO,
            height: 0,
            transform: Transform::default(),
            terminals: terminals.to_vec(),
            area,
        }
    }

    fn wire(from: Vec3, to: Vec3) -> Wire {
        Wire { from, to, sag: 0.0 }
    }

    /// 0 transformer -> wire 0 -> 1 pole -> wire 1 -> 2 box (area 7) -> 4 ceiling light (area 7);
    /// pole -> wire 2 -> 3 box (area 8) -> 5 ceiling light (area 8).
    fn network() -> Grid {
        let p = |x: f32| Vec3::new(x, 0.0, 0.0);
        Grid::new(&PowerMap {
            fixtures: vec![
                fixture(Kind::TransformerPole, &[p(0.0)], None),
                fixture(Kind::Pole, &[p(1.0), p(2.0), p(10.0)], None),
                fixture(Kind::Box, &[p(3.0)], Some(7)),
                fixture(Kind::Box, &[p(11.0)], Some(8)),
                fixture(Kind::CeilingLight, &[], Some(7)),
                fixture(Kind::CeilingLight, &[], Some(8)),
            ],
            wires: vec![
                wire(p(0.0), p(1.0)),
                wire(p(2.0), p(3.0)),
                wire(p(10.0), p(11.0)),
            ],
            ..default()
        })
    }

    #[test]
    fn power_reaches_the_lights() {
        let grid = network();
        assert!((0..6).all(|f| grid.live(f)));
    }

    #[test]
    fn switching_the_transformer_off_blacks_out_everything() {
        let mut grid = network();
        grid.set_on(0, false);
        assert!(grid.energized(0) && !grid.live(0));
        assert!((1..6).all(|f| !grid.energized(f)));
    }

    #[test]
    fn a_cut_wire_darkens_only_downstream() {
        let mut grid = network();
        grid.cut(1);
        assert!(!grid.energized(2) && !grid.live(4));
        assert!(grid.live(1) && grid.live(3) && grid.live(5));
    }

    #[test]
    fn a_box_switched_off_darkens_only_its_area() {
        let mut grid = network();
        grid.set_on(2, false);
        assert!(grid.energized(2) && !grid.live(2));
        assert!(!grid.live(4) && grid.live(5));
        grid.set_on(2, true);
        assert!(grid.live(4));
    }

    #[test]
    fn feeds_are_always_live() {
        let at = Vec3::new(5.0, 1.0, 5.0);
        let grid = Grid::new(&PowerMap {
            fixtures: vec![fixture(Kind::Pole, &[at], None)],
            feeds: vec![at],
            ..default()
        });
        assert!(grid.live(0));
    }

    #[test]
    fn nearby_ends_join_across_a_rounding_boundary() {
        // 0.4 mm and 1.0 mm round to different millimetres, 0.6 mm apart.
        let (a, b) = (Vec3::new(0.0004, 0.0, 0.0), Vec3::new(0.001, 0.0, 0.0));
        let grid = Grid::new(&PowerMap {
            fixtures: vec![
                fixture(Kind::TransformerPad, &[a], None),
                fixture(Kind::Pole, &[b], None),
            ],
            ..default()
        });
        assert!(grid.energized(1));
    }
}
