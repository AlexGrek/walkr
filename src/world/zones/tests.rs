use rand::SeedableRng;

use super::*;
use crate::world::{build, map::SUBHEIGHTS};

const SEEDS: std::ops::Range<u64> = 0..40;

#[test]
fn cities_have_three_to_five_zones_around_their_centres() {
    let mut seen = HashSet::new();
    for mode in Mode::ALL {
        let (first, last) = mode.blocks();
        for seed in 0..200 {
            let (zones, districts) = draw(&mut StdRng::seed_from_u64(seed), mode);
            assert!((3..=5).contains(&zones.len()), "{seed} {mode:?}");
            let built = zones.iter().filter(|&&zone| zone != Zone::Chaotic);
            assert_eq!(built.count(), districts.len(), "{seed} {mode:?}");
            seen.extend(zones);
            let mut taken = HashSet::from([IVec2::ZERO]);
            for District { zone, base, plots } in &districts {
                let (fewest, _) = zone.size();
                assert!(plots.len() * 2 >= fewest, "{seed} {mode:?}: {zone:?}");
                for (i, plot) in plots.iter().enumerate() {
                    assert!(taken.insert(plot.at), "{seed} {mode:?}: {plot:?} twice");
                    let node = plot.at.extend(base + plot.floors - 1);
                    assert_eq!(node, node.clamp(first, last), "{seed} {mode:?}");
                    // In one piece, grown out from the centre.
                    let before = &plots[..i];
                    let touches = |p: &Plot| (p.at - plot.at).abs().element_sum() == 1;
                    assert!(i == 0 || before.iter().any(touches), "{seed} {mode:?}");
                }
            }
        }
    }
    assert_eq!(seen.len(), Zone::ALL.len());
}

#[test]
fn every_zone_gets_its_own_furniture() {
    let mut seen: HashMap<Zone, HashSet<Kind>> = HashMap::default();
    for seed in SEEDS {
        let (map, _) = build(seed, Mode::ALL[seed as usize % 3]);
        for furniture in &map.furniture {
            let zone = super::super::generator::zone(&map, furniture.tiles().0);
            assert_ne!(zone, Zone::Chaotic, "seed {seed}: {furniture:?}");
            seen.entry(zone).or_default().insert(furniture.kind);
        }
    }
    for (zone, kinds) in [
        (
            Zone::Office,
            [Kind::Desk, Kind::MeetingTable, Kind::FilingCabinet],
        ),
        (
            Zone::Warehouse,
            [Kind::StorageRack, Kind::Container, Kind::Forklift],
        ),
        (Zone::Factory, [Kind::Conveyor, Kind::Press, Kind::RobotArm]),
        (
            Zone::Powerplant,
            [Kind::Reactor, Kind::Turbine, Kind::CoolingTower],
        ),
        (Zone::Street, [Kind::Car, Kind::Dumpster, Kind::Tree]),
        (Zone::Plaza, [Kind::Fountain, Kind::Statue, Kind::Bench]),
    ] {
        for kind in kinds {
            assert!(seen[&zone].contains(&kind), "no {kind:?} in any {zone:?}");
        }
    }
    let all: HashSet<Kind> = seen.into_values().flatten().collect();
    assert_eq!(all.len(), Kind::ALL.len());
}

#[test]
fn furniture_overlaps_nothing() {
    for seed in SEEDS {
        let (map, _) = build(seed, Mode::ALL[seed as usize % 3]);
        let mut taken = HashSet::new();
        for furniture in &map.furniture {
            let (low, high) = furniture.tiles();
            let top = furniture.height + furniture.kind.voxels().z;
            for at in (building::Area { low, high }).tiles() {
                assert!(
                    taken.insert((at, furniture.height)),
                    "{seed}: {furniture:?}"
                );
                for tile in map.column(at) {
                    let free = tile.height <= furniture.height || tile.bottom() >= top;
                    assert!(free, "seed {seed}: {furniture:?} in {tile:?}");
                }
            }
        }
    }
}

#[test]
fn furniture_stands_off_walls_and_other_furniture() {
    let (mut pieces, mut pushed) = (0, 0);
    for seed in SEEDS {
        let (map, _) = build(seed, Mode::ALL[seed as usize % 3]);
        let apart =
            |(a, b): (IVec2, IVec2), (c, d): (IVec2, IVec2)| a.cmpge(d).any() || c.cmpge(b).any();
        let boxes: Vec<_> = (map.furniture.iter())
            .map(|it| (it, it.bounds(&map)))
            .collect();
        for (i, &(it, (from, to))) in boxes.iter().enumerate() {
            pieces += 1;
            pushed += usize::from(it.walls(&map).next().is_some());
            // A tile is 20 half voxels wide.
            let tiles = building::Area {
                low: from.div_euclid(IVec2::splat(20)),
                high: (to - 1).div_euclid(IVec2::splat(20)),
            };
            for at in tiles.tiles() {
                let tile = map.tile(at, it.height).expect("a floor below it");
                for side in DIRECTIONS.into_iter().filter(|&side| tile.has_wall(side)) {
                    let (low, high) = (at * 20, at * 20 + 20);
                    let wall = (low.max(low + side * 16), high.min(high + side * 16));
                    assert!(apart((from, to), wall), "seed {seed}: {it:?} in a wall");
                }
            }
            for &(other, bounds) in &boxes[..i] {
                let clear = other.height != it.height || apart((from, to), bounds);
                assert!(clear, "seed {seed}: {it:?} in {other:?}");
            }
        }
    }
    println!("{pieces} pieces, {pushed} at a wall");
    assert!(pushed > 1000, "{pushed}");
}

#[test]
fn models_draw_no_back_faces() {
    // They would flicker through the walls and floors that they touch.
    for entry in std::fs::read_dir("assets/models").unwrap() {
        let path = entry.unwrap().path();
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        assert!(!text.contains("\"doubleSided\":true"), "{}", path.display());
    }
}

#[test]
fn buildings_are_closed_up_to_the_roof() {
    for seed in SEEDS {
        let (map, _) = build(seed, Mode::ALL[seed as usize % 3]);
        for (at, tile) in map.tiles() {
            if !tile.ground.is_building() || tile.ground == Ground::Roof || tile.stairs.is_some() {
                continue;
            }
            let above = map.column(at).iter().filter(|t| t.height > tile.height);
            let ceiling = above.min_by_key(|t| t.height);
            // Under the sky only where a stairway or a lift takes the floor above.
            let Some(ceiling) = ceiling else {
                panic!("seed {seed}: no roof over {at} {tile:?}");
            };
            for (i, side) in DIRECTIONS.into_iter().enumerate() {
                if tile.has_wall(side) {
                    let gap = ceiling.height - ceiling.thickness - ceiling.drops[i] - tile.height;
                    assert_eq!(gap, 3 * SUBHEIGHTS, "seed {seed}: {at} {tile:?}");
                }
            }
        }
    }
}

#[test]
fn lifts_reach_every_floor_of_offices_and_power_plants() {
    let mut lifts = 0;
    for seed in SEEDS {
        let (map, _) = build(seed, Mode::ALL[seed as usize % 3]);
        for lift in &map.lifts {
            let front = IVec2::from(lift.front);
            assert!(lift.floors.len() > 1);
            for &floor in &lift.floors {
                let tile = map.tile(front, floor).expect("a floor at the lift");
                assert!(!tile.has_wall(IVec2::Y));
                for y in 1..=2 {
                    for x in -1..=1 {
                        assert_eq!(map.tile(front + IVec2::new(x, y), floor), None);
                    }
                }
            }
            lifts += 1;
        }
    }
    assert!(lifts > 10, "{lifts}");
}

#[test]
fn every_power_plant_has_a_hoist_from_its_hall_to_the_tower() {
    let (mut plants, mut reactors) = (0, [0, 0, 0]);
    for seed in SEEDS {
        for mode in Mode::ALL {
            let (map, structure) = build(seed, mode);
            let Some(block) = (map.zones.iter())
                .find(|(_, zone)| **zone == Zone::Powerplant)
                .map(|(at, _)| *at)
            else {
                assert!(map.hoists.is_empty());
                continue;
            };
            plants += 1;
            let placed = map.furniture.iter().filter(|it| it.kind == Kind::Reactor);
            reactors[placed.count()] += 1;
            assert_eq!(map.hoists.len(), 1, "seed {seed} {mode:?} at {block}");
            let hoist = map.hoists[0];
            let (at, h) = (IVec2::from(hoist.at), hoist.height);
            // Towards the hall, as `facing` has it.
            let front = [IVec2::Y, IVec2::X, IVec2::NEG_Y, IVec2::NEG_X][hoist.turn as usize];
            let deck = building::Area {
                low: at,
                high: at + 1,
            };
            for tile in deck.edge(front).tiles() {
                let floor = map.tile(tile + front, h).expect("a way onto the deck");
                assert!(!floor.has_wall(-front));
                assert!(!structure.fills(tile + front, h, h + 30), "seed {seed}");
            }
            for tile in deck.edge(-front).tiles() {
                let (tile, top) = (tile - front, h + LEVEL);
                let floor = map.tile(tile, top).expect("a floor at the top");
                assert!(!floor.has_wall(front));
                assert!(!structure.fills(tile, top, top + 30), "seed {seed}");
                // And on from there.
                assert!(map.walkable(tile, floor, -front).is_some(), "seed {seed}");
            }
            for tile in deck.tiles() {
                for other in map.column(tile) {
                    let clear = other.height < h || other.bottom() >= h + LEVEL + 30;
                    assert!(clear, "seed {seed} {mode:?}: {other:?}");
                }
            }
        }
    }
    println!("{plants} plants, with 0, 1 and 2 reactors: {reactors:?}");
    assert!(plants > 20 && reactors[0] == 0);
}
