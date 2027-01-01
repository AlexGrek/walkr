//! A* over the surface of the map: floors and the stairs between them. Pure data.

use std::{cmp::Reverse, collections::BinaryHeap};

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};

use crate::world::map::{DIRECTIONS, HyperMap, STAIRS_RISE, Tile};

const STRAIGHT: i32 = 10;
const DIAGONAL: i32 = 14;

/// A tile with its column: one spot on the surface of the map.
pub(super) type Place = (IVec2, Tile);

/// The shortest way from `from` to `to` over floors and stairs, both included.
/// `open` says whether a tile can be entered; `to` always counts as open, so a target standing on a
/// blocked tile can still be approached. Doors count as open, and the leaves of those that swing as
/// in the way beside them. Gives up after looking at about `limit` tiles.
pub(super) fn find(
    map: &HyperMap,
    open: impl Fn(Place) -> bool,
    from: Place,
    to: Place,
    limit: usize,
) -> Option<Vec<Place>> {
    let key = |(at, tile): Place| (at, tile.height);
    let leaves: HashSet<_> = map
        .doors
        .iter()
        .filter(|door| door.swings())
        .flat_map(|door| door.leaf_steps().map(|(at, step)| (at, door.height, step)))
        .collect();
    // `open` is costly, so each tile is asked about once.
    let mut asked = HashMap::new();
    let mut enterable = |place: Place| {
        key(place) == key(to) || *asked.entry(key(place)).or_insert_with(|| open(place))
    };
    // Place, parent and cost.
    let mut nodes = vec![(from, None::<usize>, 0)];
    let mut best = HashMap::new();
    best.insert(key(from), 0);
    let mut frontier = BinaryHeap::from([Reverse((estimate(from, to), 0))]);

    while let Some(Reverse((_, index))) = frontier.pop() {
        let (place, _, cost) = nodes[index];
        if cost > best[&key(place)] {
            continue;
        }
        if nodes.len() > limit {
            return None;
        }
        if key(place) == key(to) {
            let mut path: Vec<_> = std::iter::successors(Some(index), |&i| nodes[i].1)
                .map(|i| nodes[i].0)
                .collect();
            path.reverse();
            return Some(path);
        }
        let tile = place.1;
        let walk = |(at, tile): Place, step: IVec2| -> Option<Place> {
            let next = map.walkable(at, tile, step)?;
            (!leaves.contains(&(at, tile.height, step))).then_some((at + step, next))
        };
        let straight = DIRECTIONS
            .into_iter()
            .filter_map(|step| Some((walk(place, step)?, None, STRAIGHT)));
        let diagonal = [IVec2::X, IVec2::NEG_X]
            .into_iter()
            .flat_map(|x| [(x, IVec2::Y), (x, IVec2::NEG_Y)])
            .filter_map(|(x, y)| {
                let (side_x, side_y) = (walk(place, x)?, walk(place, y)?);
                let next = walk(side_x, y)?;
                let flat = [tile, side_x.1, side_y.1, next.1]
                    .iter()
                    .all(|tile| tile.stairs.is_none());
                (flat && walk(side_y, x) == Some(next)).then_some((
                    next,
                    Some([side_x, side_y]),
                    DIAGONAL,
                ))
            });
        for (next, sides, length) in straight.chain(diagonal) {
            let cost = cost + length;
            if best.get(&key(next)).is_some_and(|&known| known <= cost)
                || !enterable(next)
                || !sides.into_iter().flatten().all(&mut enterable)
            {
                continue;
            }
            best.insert(key(next), cost);
            frontier.push(Reverse((cost + estimate(next, to), nodes.len())));
            nodes.push((next, Some(index), cost));
        }
    }
    None
}

/// Never more than the real cost: one straight step climbs at most one stairs tile.
fn estimate((at, tile): Place, (to, target): Place) -> i32 {
    let apart = (to - at).abs();
    let flat = STRAIGHT * apart.max_element() + (DIAGONAL - STRAIGHT) * apart.min_element();
    flat.max(STRAIGHT * (target.height - tile.height).abs() / STAIRS_RISE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        doors::MODELS,
        map::{Doorway, Ground, LEVEL},
    };

    const FLOOR: Tile = Tile::flat(Ground::Paving, 0);

    fn floor(side: i32) -> HyperMap {
        let mut map = HyperMap::default();
        for x in 0..side {
            for y in 0..side {
                map.set(IVec2::new(x, y), FLOOR);
            }
        }
        map
    }

    fn spot(x: i32, y: i32) -> Place {
        (IVec2::new(x, y), FLOOR)
    }

    /// Every step of the path is walkable; a diagonal one both ways round.
    fn assert_joined(map: &HyperMap, path: &[Place]) {
        for pair in path.windows(2) {
            let ((a, from), (b, to)) = (pair[0], pair[1]);
            let (x, y) = ((b - a) * IVec2::X, (b - a) * IVec2::Y);
            for [first, second] in [[x, y], [y, x]] {
                let mut here = (a, from);
                for step in [first, second] {
                    if step != IVec2::ZERO {
                        let next = map.walkable(here.0, here.1, step);
                        here = (here.0 + step, next.expect("a gap or a wall in the path"));
                    }
                }
                assert_eq!(here, (b, to));
            }
        }
    }

    #[test]
    fn goes_around_a_wall() {
        let mut map = floor(3);
        map.set(IVec2::new(0, 1), FLOOR.walled(IVec2::X));
        let from = (IVec2::new(0, 1), FLOOR.walled(IVec2::X));
        let path = find(&map, |_| true, from, spot(2, 1), usize::MAX).unwrap();
        assert_eq!((path[0], path[path.len() - 1]), (from, spot(2, 1)));
        assert!(path.len() > 3);
        assert_joined(&map, &path);
    }

    #[test]
    fn climbs_to_the_platform_above() {
        let mut map = HyperMap::default();
        map.set(IVec2::ZERO, FLOOR);
        map.set(IVec2::X, FLOOR);
        let steps = LEVEL / STAIRS_RISE;
        for i in 0..steps {
            let stairs = Tile {
                stairs: Some(IVec2::X),
                ..Tile::flat(Ground::Paving, i * STAIRS_RISE)
            };
            map.set(IVec2::new(2 + i, 0), stairs);
        }
        let upper = Tile::flat(Ground::Paving, LEVEL);
        let end = 2 + steps;
        map.set(IVec2::new(end, 0), upper);
        for x in 0..=end {
            map.set(IVec2::new(x, 1), upper);
        }
        map.set(IVec2::ZERO, upper);
        let path = find(&map, |_| true, spot(0, 0), (IVec2::ZERO, upper), usize::MAX).unwrap();
        assert_eq!(path.last(), Some(&(IVec2::ZERO, upper)));
        let climbed = path.iter().filter(|(_, tile)| tile.stairs.is_some());
        assert_eq!(climbed.count() as i32, steps);
        assert_joined(&map, &path);
    }

    #[test]
    fn never_cuts_a_corner() {
        let around = |from| Some(vec![from, spot(0, 1), spot(1, 1)]);

        let mut map = floor(2);
        let walled = (IVec2::ZERO, FLOOR.walled(IVec2::X));
        map.set(walled.0, walled.1);
        assert_eq!(
            find(&map, |_| true, walled, spot(1, 1), usize::MAX),
            around(walled)
        );

        let open = |(at, _): Place| at != IVec2::X;
        assert_eq!(
            find(&floor(2), open, spot(0, 0), spot(1, 1), usize::MAX),
            around(spot(0, 0))
        );
    }

    #[test]
    fn goes_around_the_leaves_of_a_swinging_door() {
        let mut map = floor(4);
        let swinging = (0..MODELS.len()).map(|model| Doorway {
            at: IVec2::new(1, 0),
            height: 0,
            side: IVec2::NEG_Y,
            model,
        });
        for door in swinging {
            map.doors = vec![door];
            let path = find(&map, |_| true, spot(1, 0), spot(0, 0), usize::MAX).unwrap();
            assert_eq!(path.len() > 2, door.swings());
        }
    }

    #[test]
    fn avoids_closed_tiles_but_reaches_a_closed_target() {
        let open = |(at, _): Place| at != IVec2::new(1, 1) && at != IVec2::new(2, 1);
        let path = find(&floor(3), open, spot(0, 1), spot(2, 1), usize::MAX).unwrap();
        assert_eq!(path.last(), Some(&spot(2, 1)));
        assert!(path.iter().all(|&(at, _)| at != IVec2::ONE));
    }

    #[test]
    fn gives_up_when_unreachable() {
        let mut map = floor(2);
        map.set(IVec2::new(3, 0), FLOOR);
        assert_eq!(
            find(&map, |_| true, spot(0, 0), spot(3, 0), usize::MAX),
            None
        );
        assert_eq!(
            find(&floor(20), |_| true, spot(0, 0), spot(19, 19), 10),
            None
        );
    }
}
