//! Lays out the power grid. Poles stand along platform rims, transformers on poles or on open
//! paving, and boxes hang on walls. Every possible link between them (a cable, a wire along a
//! wall, a tap to a box) is checked against the map and the pipes first. Then a seeded spanning
//! forest grown out from the transformers picks the links that become wires, so each wire and
//! each fixture belongs to a tree with a transformer at its root.

use std::f32::consts::FRAC_PI_2;
use std::ops::{Range, RangeInclusive};

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use rand::{RngExt, SeedableRng, rngs::StdRng, seq::SliceRandom};

use super::{Fixture, Kind, POLE_ANCHORS, PowerMap, WIRE_RADIUS, Wire};
use super::{buildings, lights, trunks};
use crate::world::map::{
    DIRECTIONS, HyperMap, LAYER_HEIGHT, STAIRS_RISE, SUBHEIGHT_SIZE, SUBHEIGHTS, SUBTILE_SIZE,
    THICKNESS, TILE_SIZE, Tile, WALL_HEIGHT,
};
use crate::world::pipes::{Pipe, PipeMap};
use crate::world::props::near_wall;
use crate::world::structure::{GIANT_WALL, Structure};

/// Tiles between poles along a rim.
const POLE_SPACING: i32 = 5;
/// Chance that a pole in the pattern is left out, so rims are not perfectly regular.
const POLE_SKIP_CHANCE: f64 = 0.1;
/// How far a pole stands from its tile centre towards the rim: the middle of the outermost subtile.
const POLE_INSET: f32 = TILE_SIZE / 2.0 - SUBTILE_SIZE / 2.0;
/// Top of a pole and its crossarm above the surface, in subheights, rounded up.
const POLE_TOP: i32 = (POLE_ANCHORS[0].y / SUBHEIGHT_SIZE) as i32 + 2;
/// Gap between a wall or a pole shaft and the centre of a wire that hugs it.
pub(super) const HUG: f32 = 0.01 + WIRE_RADIUS;
/// Where a riser runs: beside the shaft, along the rim, clear of the transformer can.
const RISER_OFFSET: f32 = Kind::Pole.spec().size.x / 2.0 + HUG;
/// Transformer pads per eligible tile.
const PAD_CHANCE: f64 = 1.0 / 150.0;
/// How far a pad reaches a pole through its underground cable, in tiles.
const PAD_REACH: i32 = 8;
/// Chance of a box, per wall tile and face.
const BOX_CHANCE: f64 = 1.0 / 10.0;
/// Share of boxes that are the larger panel.
const PANEL_CHANCE: f64 = 1.0 / 3.0;
/// Bottom of a box above the surface, in subheights.
const BOX_BOTTOM: RangeInclusive<i32> = 8..=10;
/// Height of the wire along a wall, above the surface, in subheights. Above the lower hemisphere
/// of the player's capsule, so a wire only pushes the player 5 cm off the wall.
const WIRE_HEIGHTS: RangeInclusive<i32> = 10..=24;
/// Where free cables meet a wall, above its surface, in subheights: just below its top.
const NEAR_TOP: i32 = WALL_HEIGHT - 2;
/// Chance of a cable across to the facing wall, per wall tile and face.
const SPAN_CHANCE: f64 = 1.0 / 8.0;
/// Tiles such a cable may cross.
const SPAN_TILES: RangeInclusive<i32> = 2..=8;
/// How far a pole reaches a wall with a drop cable, in metres. Drops and spans also keep within a
/// layer of height, so no cable plunges down to another level.
const DROP_REACH: f32 = POLE_SPACING as f32 * TILE_SIZE;
/// Sag at the middle of a cable, per metre of its length.
const POLE_SAG: f32 = 0.04;
const SPAN_SAG: f32 = 0.06;
/// Space above a surface that free cables keep out of: the player's height, as pipes use.
pub(super) const HEADROOM: i32 = 2 * SUBHEIGHTS;
/// Tiles around spawn that stay free of fixtures.
const SPAWN_CLEARANCE: i32 = 2;

pub fn generate(map: &HyperMap, structure: &Structure, pipes: &PipeMap, seed: u64) -> PowerMap {
    let mut rng = StdRng::seed_from_u64(seed ^ 0xE1EC_0000);
    // The map is a hash map; sort so that the seed alone decides the result.
    let mut tiles: Vec<_> = map.tiles().collect();
    tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));

    // Trunks hug the supports, so they see only the pipes and the reserved space.
    let bare_pipes = &reserved(structure, pipes);
    let pipes = &obstacles(structure, bare_pipes, &tiles);
    let areas = lights::areas(map, &tiles);
    let mut poles = place_poles(&mut rng, map, pipes, &tiles);
    let pads = place_pads(&mut rng, map, pipes, &tiles, &poles);
    let mut faces = wall_faces(map, &tiles);
    let boxes = hang_boxes(&mut rng, pipes, &faces, &poles, &pads);
    choose_heights(&mut rng, pipes, &mut faces, &boxes);
    let nodes = Nodes {
        poles: poles.len(),
        faces: faces.len(),
        boxes: boxes.len(),
    };
    let edges = links(&mut rng, map, pipes, &poles, &faces, &boxes, &nodes);

    let mut fed: HashSet<usize> = pads.iter().map(|pad| pad.pole).collect();
    let trunks = trunks::lay(structure, bare_pipes, &poles, &fed, seed);
    fed.extend(&trunks.fed);
    promote(&mut rng, &mut poles, &fed, &nodes, &edges);
    let roots = (0..poles.len())
        .filter(|i| poles[*i].transformer || fed.contains(i))
        .collect();
    let mut chosen = forest(&mut rng, &nodes, &edges, roots);
    prune(&mut chosen, &edges, &nodes);

    let mut power = assemble(
        &poles, &pads, &fed, &faces, &boxes, &edges, &chosen, &nodes, &areas,
    );
    power.wires.extend(trunks.wires);
    power.feeds = trunks.feeds;
    lights::place(&mut power, map, pipes, &tiles, &areas, seed);
    let first = areas.values().max().map_or(0, |last| last + 1);
    buildings::place(&mut power, map, pipes, &tiles, first, seed);
    power
}

/// The pipes, plus everything else that is solid and not a plain tile, as if it were pipes: supports,
/// the giant wall where platforms touch it, and stairways that are solid down to the ground.
fn obstacles(structure: &Structure, pipes: &PipeMap, tiles: &[(IVec2, Tile)]) -> PipeMap {
    let mut cells: HashSet<IVec3> = HashSet::new();
    for member in &structure.members {
        for y in member.from.y..=member.to.y {
            fill(&mut cells, member.from.with_y(y), member.low, member.high);
        }
    }
    for &(at, tile) in tiles {
        let beyond = at - IVec2::Y;
        if at.y == GIANT_WALL && structure.fills(beyond, tile.height, tile.height + 1) {
            fill(&mut cells, beyond, tile.height, tile.height + WALL_HEIGHT);
        }
        // The ground itself is at 0; what reaches down to it from higher up is an obstacle.
        if tile.thickness > THICKNESS && (tile.height > 0 || tile.stairs.is_some()) {
            fill(&mut cells, at, 0, tile.height + STAIRS_RISE);
        }
    }
    with_solids(pipes, cells)
}

/// The pipes plus the space reserved for stations and that of furniture, as if it were pipes, so no fixture or wire goes
/// there.
fn reserved(structure: &Structure, pipes: &PipeMap) -> PipeMap {
    let mut cells = HashSet::new();
    for &(from, to, low, high) in structure.reserved.iter().chain(&structure.furnished) {
        for y in from.y..=to.y {
            for x in from.x..=to.x {
                fill(&mut cells, IVec2::new(x, y), low, high);
            }
        }
    }
    with_solids(pipes, cells)
}

/// Adds the pipe layers of a column that overlap `low..high` subheights.
fn fill(cells: &mut HashSet<IVec3>, at: IVec2, low: i32, high: i32) {
    let layers = low.div_euclid(SUBHEIGHTS)..=(high - 1).div_euclid(SUBHEIGHTS);
    cells.extend(layers.map(|layer| at.extend(layer)));
}

fn with_solids(pipes: &PipeMap, cells: HashSet<IVec3>) -> PipeMap {
    let solid = Pipe {
        ports: Vec::new(),
        stack: None,
    };
    let solids = cells.into_iter().map(|cell| (cell, solid.clone()));
    PipeMap(pipes.0.clone().into_iter().chain(solids).collect())
}

/// Graph nodes are numbered poles first, then wall faces, then boxes.
struct Nodes {
    poles: usize,
    faces: usize,
    boxes: usize,
}

impl Nodes {
    fn len(&self) -> usize {
        self.poles + self.faces + self.boxes
    }

    fn face(&self, i: usize) -> usize {
        self.poles + i
    }

    fn wall_box(&self, i: usize) -> usize {
        self.poles + self.faces + i
    }

    fn faces(&self) -> Range<usize> {
        self.poles..self.poles + self.faces
    }
}

/// A possible link in the grid and the wires it would take.
struct Edge {
    ends: [usize; 2],
    wires: Vec<Wire>,
    /// Faces whose wall wire this link joins, and where along it.
    taps: Vec<(usize, f32)>,
}

impl Edge {
    fn other(&self, node: usize) -> usize {
        if self.ends[0] == node {
            self.ends[1]
        } else {
            self.ends[0]
        }
    }
}

// Poles and pads.

#[derive(Clone, Copy)]
pub(super) struct Pole {
    pub at: IVec2,
    pub height: i32,
    /// The rim side: the platform ends that way.
    pub out: IVec2,
    transformer: bool,
}

impl Pole {
    fn transform(&self) -> Transform {
        let xz = centre(self.at) + self.out.as_vec2() * POLE_INSET;
        Transform::from_translation(world(xz, self.height)).with_rotation(facing(-self.out))
    }

    fn anchors(&self) -> [Vec3; 2] {
        let transform = self.transform();
        POLE_ANCHORS.map(|anchor| transform.transform_point(anchor))
    }

    /// The rim line the pole stands on.
    fn line(&self) -> (IVec2, i32, i32) {
        (self.out, self.height, self.at.dot(self.out))
    }

    fn along(&self) -> i32 {
        self.at.dot(self.out.perp())
    }

    /// A wire up the shaft from the ground to the crossarm, fed by a pad underground.
    pub fn riser(&self) -> Wire {
        let transform = self.transform();
        Wire {
            from: transform.transform_point(Vec3::X * RISER_OFFSET),
            to: transform.transform_point(Vec3::new(RISER_OFFSET, POLE_ANCHORS[0].y, 0.0)),
            sag: 0.0,
        }
    }
}

struct Pad {
    at: IVec2,
    height: i32,
    /// Quarter turns.
    turn: i32,
    /// The pole it feeds.
    pole: usize,
}

/// A flat tile with no wall on it or around it, outside spawn and not part of a building.
pub(super) fn open(map: &HyperMap, at: IVec2, tile: Tile) -> bool {
    tile.stairs.is_none()
        && !tile.ground.is_building()
        && !near_wall(map, at, tile.height)
        && at.abs().max_element() > SPAWN_CLEARANCE
}

/// Poles at a regular spacing along each rim line, with a seeded phase per line.
fn place_poles(
    rng: &mut StdRng,
    map: &HyperMap,
    pipes: &PipeMap,
    tiles: &[(IVec2, Tile)],
) -> Vec<Pole> {
    let mut rims: Vec<Pole> = tiles
        .iter()
        .filter(|&&(at, tile)| open(map, at, tile))
        .flat_map(|&(at, tile)| {
            DIRECTIONS
                .into_iter()
                .filter(move |&out| map.joined(at, tile, out).is_none())
                .map(move |out| Pole {
                    at,
                    height: tile.height,
                    out,
                    transformer: false,
                })
        })
        .collect();
    rims.sort_by_key(|pole| {
        let (out, height, line) = pole.line();
        (out.x, out.y, height, line, pole.along())
    });

    let mut poles = Vec::new();
    let mut taken = HashSet::new();
    for line in rims.chunk_by(|a, b| a.line() == b.line()) {
        let phase = rng.random_range(0..POLE_SPACING);
        for &pole in line {
            let (at, h) = (pole.at, pole.height);
            if pole.along().rem_euclid(POLE_SPACING) != phase
                || rng.random_bool(POLE_SKIP_CHANCE)
                || taken.contains(&at)
                // The crossarm reaches over the rim, into the next column.
                || pipe_in(pipes, at, h, h + POLE_TOP)
                || pipe_in(pipes, at + pole.out, h, h + POLE_TOP)
            {
                continue;
            }
            taken.insert(at);
            poles.push(pole);
        }
    }
    poles
}

/// Rare transformer pads in open spaces, each feeding the nearest free pole at its height.
fn place_pads(
    rng: &mut StdRng,
    map: &HyperMap,
    pipes: &PipeMap,
    tiles: &[(IVec2, Tile)],
    poles: &[Pole],
) -> Vec<Pad> {
    let mut pads: Vec<Pad> = Vec::new();
    for &(at, tile) in tiles {
        if !pad_fits(map, pipes, at, tile) || !rng.random_bool(PAD_CHANCE) {
            continue;
        }
        let near = |other: IVec2, reach: i32| (other - at).abs().max_element() <= reach;
        // No other fixture on the 3x3, and no two 3x3s overlap.
        if poles.iter().any(|pole| near(pole.at, 1)) || pads.iter().any(|pad| near(pad.at, 2)) {
            continue;
        }
        let Some(pole) = (0..poles.len())
            .filter(|&i| {
                poles[i].height == tile.height
                    && (poles[i].at - at).length_squared() <= PAD_REACH * PAD_REACH
                    && !pads.iter().any(|pad| pad.pole == i)
                    && hug_clear(pipes, &poles[i].riser())
            })
            .min_by_key(|&i| (poles[i].at - at).length_squared())
        else {
            continue;
        };
        let turn = rng.random_range(0..4);
        pads.push(Pad {
            at,
            height: tile.height,
            turn,
            pole,
        });
    }
    pads
}

/// An open tile whose 8 neighbours are flat and at its height, all free of pipes near the ground,
/// so a pad on it can always be walked around. `open` already keeps walls off the 3x3.
fn pad_fits(map: &HyperMap, pipes: &PipeMap, at: IVec2, tile: Tile) -> bool {
    let h = tile.height;
    open(map, at, tile)
        && ring(at).all(|next| {
            map.column(next)
                .iter()
                .any(|other| other.height == h && other.stairs.is_none())
                && !pipe_in(pipes, next, h - THICKNESS, h + HEADROOM)
        })
}

/// The tile and its 8 neighbours.
fn ring(at: IVec2) -> impl Iterator<Item = IVec2> {
    (-1..=1).flat_map(move |y| (-1..=1).map(move |x| at + IVec2::new(x, y)))
}

// Walls.

/// One face of a straight run of walls at one height, all on the same side of their tiles.
struct Face {
    side: IVec2,
    /// Which way the face looks: `-side` for the inner face, `side` for the outer one.
    normal: IVec2,
    /// Surface of the walls' tiles, in subheights.
    wall: i32,
    /// Surface in front of the face, in subheights.
    floor: i32,
    /// The wall tiles, in order along `side.perp()`.
    tiles: Vec<(IVec2, Tile)>,
    /// Height of the wire along the face above `floor`; `None` if pipes are in the way.
    height: Option<i32>,
}

impl Face {
    fn inner(&self) -> bool {
        self.normal != self.side
    }

    fn key(&self) -> (IVec2, IVec2, i32, i32, i32) {
        let line = self.tiles[0].0.dot(self.side);
        (self.side, self.normal, self.wall, self.floor, line)
    }

    fn along(&self, at: IVec2) -> f32 {
        centre(at).dot(self.side.perp().as_vec2())
    }

    /// The tile whose column holds the air in front of the face.
    fn front(&self, at: IVec2) -> IVec2 {
        if self.inner() { at } else { at + self.side }
    }

    /// A point `off` metres in front of the face, `along` its run, `y` subheights up.
    fn point(&self, along: f32, off: f32, y: i32) -> Vec3 {
        let inset = if self.inner() { SUBTILE_SIZE } else { 0.0 };
        let plane = centre(self.tiles[0].0) + self.side.as_vec2() * (TILE_SIZE / 2.0 - inset);
        let u = self.side.perp().as_vec2();
        world(
            plane + u * (along - plane.dot(u)) + self.normal.as_vec2() * off,
            y,
        )
    }

    /// A straight wire hugging the face.
    fn hug(&self, (a, ya): (f32, i32), (b, yb): (f32, i32)) -> Wire {
        Wire {
            from: self.point(a, HUG, ya),
            to: self.point(b, HUG, yb),
            sag: 0.0,
        }
    }

    /// Where the wire along the face starts and ends. It stops short of a wall across the end of
    /// the run, at a room's inside corner.
    fn extent(&self) -> (f32, f32) {
        let u = self.side.perp();
        let reach = |tile: &Tile, dir| {
            if self.inner() && tile.has_wall(dir) {
                TILE_SIZE / 2.0 - SUBTILE_SIZE - HUG
            } else {
                TILE_SIZE / 2.0
            }
        };
        let (first, last) = (&self.tiles[0], &self.tiles[self.tiles.len() - 1]);
        (
            self.along(first.0) - reach(&first.1, -u),
            self.along(last.0) + reach(&last.1, u),
        )
    }

    /// Whether the two runs come within a tile of each other.
    fn touches(&self, other: &Face) -> bool {
        self.tiles.iter().any(|(a, _)| {
            other
                .tiles
                .iter()
                .any(|(b, _)| (*a - *b).abs().max_element() <= 1)
        })
    }
}

/// Both faces of every wall run. A doorway splits a side into two runs.
fn wall_faces(map: &HyperMap, tiles: &[(IVec2, Tile)]) -> Vec<Face> {
    let mut segments = Vec::new();
    for &(at, tile) in tiles {
        for side in DIRECTIONS.into_iter().filter(|&side| tile.has_wall(side)) {
            let outer = outer_floor(map, at, tile, side).map(|floor| (side, floor));
            // Inside a building there is only light from the ceiling.
            let inner = (!tile.ground.is_building()).then_some((-side, tile.height));
            for (normal, floor) in inner.into_iter().chain(outer) {
                segments.push(Face {
                    side,
                    normal,
                    wall: tile.height,
                    floor,
                    tiles: vec![(at, tile)],
                    height: None,
                });
            }
        }
    }
    let order = |face: &Face| {
        let (side, normal, wall, floor, line) = face.key();
        let along = face.tiles[0].0.dot(side.perp());
        (side.x, side.y, normal.x, normal.y, wall, floor, line, along)
    };
    segments.sort_by_key(order);

    let mut faces: Vec<Face> = Vec::new();
    for segment in segments {
        if let Some(last) = faces.last_mut()
            && last.key() == segment.key()
            && last.tiles[last.tiles.len() - 1].0 + last.side.perp() == segment.tiles[0].0
        {
            last.tiles.extend(segment.tiles);
        } else {
            faces.push(segment);
        }
    }
    faces
}

/// The surface in front of a wall's outer face: a flat, wall-free tile next to it, close enough in
/// height that a box on the wall hangs over it.
fn outer_floor(map: &HyperMap, at: IVec2, tile: Tile, side: IVec2) -> Option<i32> {
    map.column(at + side)
        .iter()
        .filter(|other| other.stairs.is_none() && other.walls == [false; 4])
        .filter(|other| !other.ground.is_building())
        .map(|other| other.height)
        .filter(|h| (h - tile.height).abs() <= STAIRS_RISE)
        .min_by_key(|h| ((h - tile.height).abs(), *h))
}

struct WallBox {
    face: usize,
    /// The wall tile.
    at: IVec2,
    kind: Kind,
    /// Above the face's floor, in subheights.
    bottom: i32,
}

impl WallBox {
    fn top(&self) -> i32 {
        self.bottom + (self.kind.spec().size.y / SUBHEIGHT_SIZE).round() as i32
    }

    /// Back flush against the face, centred on the tile, front facing away from the wall.
    fn transform(&self, face: &Face) -> Transform {
        let centre = face.point(
            face.along(self.at),
            self.kind.spec().size.z / 2.0,
            face.floor + self.bottom,
        );
        Transform::from_translation(centre).with_rotation(facing(face.normal))
    }
}

/// One roll per wall tile and face; at most one box hangs over a tile.
fn hang_boxes(
    rng: &mut StdRng,
    pipes: &PipeMap,
    faces: &[Face],
    poles: &[Pole],
    pads: &[Pad],
) -> Vec<WallBox> {
    let mut taken: HashSet<IVec2> = poles.iter().map(|pole| pole.at).collect();
    taken.extend(pads.iter().flat_map(|pad| ring(pad.at)));
    let mut boxes = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        for &(at, _) in &face.tiles {
            if !rng.random_bool(BOX_CHANCE) {
                continue;
            }
            let kind = if rng.random_bool(PANEL_CHANCE) {
                Kind::Panel
            } else {
                Kind::Box
            };
            let wall_box = WallBox {
                face: i,
                at,
                kind,
                bottom: rng.random_range(BOX_BOTTOM),
            };
            let front = face.front(at);
            let (low, high) = (face.floor + wall_box.bottom, face.floor + wall_box.top());
            if [at, front]
                .iter()
                .all(|t| t.abs().max_element() > SPAWN_CLEARANCE)
                && !pipe_in(pipes, front, low, high)
                && taken.insert(front)
            {
                boxes.push(wall_box);
            }
        }
    }
    boxes
}

/// A seeded height for each face's wire: clear of its boxes and of pipes, and different from the
/// faces around it where it can be.
fn choose_heights(rng: &mut StdRng, pipes: &PipeMap, faces: &mut [Face], boxes: &[WallBox]) {
    for i in 0..faces.len() {
        let face = &faces[i];
        let mut heights: Vec<i32> = WIRE_HEIGHTS
            .filter(|&h| {
                boxes
                    .iter()
                    .filter(|b| b.face == i)
                    .all(|b| h < b.bottom || h > b.top())
            })
            .collect();
        heights.shuffle(rng);
        let taken: Vec<i32> = faces[..i]
            .iter()
            .filter(|other| other.floor == face.floor && other.touches(face))
            .filter_map(|other| other.height)
            .collect();
        let (a, b) = face.extent();
        // The first clear height in the shuffled order, preferring one no neighbour uses.
        faces[i].height = heights
            .into_iter()
            .filter(|&h| hug_clear(pipes, &face.hug((a, face.floor + h), (b, face.floor + h))))
            .min_by_key(|h| taken.contains(h));
    }
}

// Links.

/// Every possible link: pole to pole, face to box, pole to face and face to face.
fn links(
    rng: &mut StdRng,
    map: &HyperMap,
    pipes: &PipeMap,
    poles: &[Pole],
    faces: &[Face],
    boxes: &[WallBox],
    nodes: &Nodes,
) -> Vec<Edge> {
    let mut edges = Vec::new();

    // A pair of cables between neighbouring poles on one rim line.
    for (i, pair) in poles.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        if a.line() != b.line() || b.along() - a.along() > POLE_SPACING {
            continue;
        }
        let wires: Vec<Wire> = (a.anchors().into_iter().zip(b.anchors()))
            .map(|(from, to)| cable(from, to, POLE_SAG))
            .collect();
        if wires.iter().all(|wire| span_clear(map, pipes, wire)) {
            edges.push(Edge {
                ends: [i, i + 1],
                wires,
                taps: Vec::new(),
            });
        }
    }

    // A tap down or up the wall from the face's wire to each box.
    for (i, wall_box) in boxes.iter().enumerate() {
        let face = &faces[wall_box.face];
        let Some(height) = face.height else { continue };
        let along = face.along(wall_box.at);
        let end = if height > wall_box.top() {
            wall_box.top()
        } else {
            wall_box.bottom
        };
        let tap = face.hug((along, face.floor + height), (along, face.floor + end));
        if hug_clear(pipes, &tap) {
            edges.push(Edge {
                ends: [nodes.face(wall_box.face), nodes.wall_box(i)],
                wires: vec![tap],
                taps: vec![(wall_box.face, along)],
            });
        }
    }

    // Free cables meet a wall only where it is the tile's single wall and no box is in the way.
    let boxed: HashSet<(usize, IVec2)> = boxes.iter().map(|b| (b.face, b.at)).collect();
    let attachable = |f: usize, &(at, tile): &(IVec2, Tile)| {
        faces[f].height.is_some()
            && tile.walls.iter().filter(|&&wall| wall).count() == 1
            && !boxed.contains(&(f, at))
    };

    // A drop cable from each pole to the nearest clear point of every face in reach.
    for (p, pole) in poles.iter().enumerate() {
        let foot = pole.transform().translation.xz();
        for (f, face) in faces.iter().enumerate() {
            let run = face.tiles.len() as f32 * TILE_SIZE;
            if face.height.is_none()
                || (face.wall - pole.height).abs() > SUBHEIGHTS
                || foot.distance(centre(face.tiles[0].0)) > DROP_REACH + run
            {
                continue;
            }
            let mut drops: Vec<(f32, Edge)> = face
                .tiles
                .iter()
                .filter(|tile| attachable(f, tile))
                .filter_map(|&(at, _)| {
                    let wire = drop_cable(faces, f, at, poles, p, nodes)?;
                    let length = wire.wires[0].from.xz().distance(wire.wires[0].to.xz());
                    (length <= DROP_REACH).then_some((length, wire))
                })
                .collect();
            drops.sort_by(|a, b| a.0.total_cmp(&b.0));
            let clear = |edge: &Edge| {
                span_clear(map, pipes, &edge.wires[0])
                    && edge.wires[1..].iter().all(|wire| hug_clear(pipes, wire))
            };
            edges.extend(drops.into_iter().map(|(_, edge)| edge).find(clear));
        }
    }

    // Now and then a span across to the facing wall, over a room or a gap.
    let mut facing_tiles = HashMap::new();
    for (f, face) in faces.iter().enumerate() {
        for tile in face.tiles.iter().filter(|tile| attachable(f, tile)) {
            facing_tiles.insert((face.front(tile.0), face.normal), (f, tile.0));
        }
    }
    for (f, face) in faces.iter().enumerate() {
        for tile in &face.tiles {
            if !attachable(f, tile) || !rng.random_bool(SPAN_CHANCE) {
                continue;
            }
            let at = tile.0;
            let Some(&(g, other_at)) = SPAN_TILES
                .map(|j| face.front(at) + face.normal * j)
                .find_map(|front| facing_tiles.get(&(front, -face.normal)))
            else {
                continue;
            };
            let other = &faces[g];
            if (other.wall - face.wall).abs() > SUBHEIGHTS {
                continue;
            }
            let (a, b) = (face.along(at), other.along(other_at));
            let wires = [
                cable(
                    face.point(a, HUG, face.wall + NEAR_TOP),
                    other.point(b, HUG, other.wall + NEAR_TOP),
                    SPAN_SAG,
                ),
                down_the_wall(face, a),
                down_the_wall(other, b),
            ];
            if span_clear(map, pipes, &wires[0]) && wires[1..].iter().all(|w| hug_clear(pipes, w)) {
                edges.push(Edge {
                    ends: [nodes.face(f), nodes.face(g)],
                    wires: solid(wires),
                    taps: vec![(f, a), (g, b)],
                });
            }
        }
    }
    edges
}

/// A cable from the pole's nearest anchor to a face near its top, then down to the face's wire.
/// `None` if the pole is behind the face.
fn drop_cable(
    faces: &[Face],
    f: usize,
    at: IVec2,
    poles: &[Pole],
    p: usize,
    nodes: &Nodes,
) -> Option<Edge> {
    let (face, pole) = (&faces[f], &poles[p]);
    let along = face.along(at);
    let end = face.point(along, HUG, face.wall + NEAR_TOP);
    let from = pole
        .anchors()
        .into_iter()
        .min_by(|a, b| a.distance(end).total_cmp(&b.distance(end)))?;
    ((from - end).xz().dot(face.normal.as_vec2()) > 0.0).then(|| Edge {
        ends: [p, nodes.face(f)],
        wires: solid([cable(from, end, POLE_SAG), down_the_wall(face, along)]),
        taps: vec![(f, along)],
    })
}

/// A wire down the face from where free cables meet it to its own wire.
fn down_the_wall(face: &Face, along: f32) -> Wire {
    let height = face.height.expect("only faces with a wire take cables");
    face.hug((along, face.wall + NEAR_TOP), (along, face.floor + height))
}

/// The wires that have a length; a cable may meet a face right at its wire.
pub(super) fn solid(wires: impl IntoIterator<Item = Wire>) -> Vec<Wire> {
    wires
        .into_iter()
        .filter(|wire| wire.from.distance(wire.to) > 1e-3)
        .collect()
}

fn cable(from: Vec3, to: Vec3, sag: f32) -> Wire {
    Wire {
        from,
        to,
        sag: sag * from.distance(to),
    }
}

// The forest.

fn adjacency(nodes: &Nodes, edges: &[Edge]) -> Vec<Vec<usize>> {
    let mut adjacent = vec![Vec::new(); nodes.len()];
    for (e, edge) in edges.iter().enumerate() {
        for end in edge.ends {
            adjacent[end].push(e);
        }
    }
    adjacent
}

/// A label per node, the same for nodes that candidate links join. Labels follow node order.
fn components(nodes: &Nodes, edges: &[Edge]) -> Vec<usize> {
    let adjacent = adjacency(nodes, edges);
    let mut label = vec![usize::MAX; nodes.len()];
    for start in 0..nodes.len() {
        if label[start] != usize::MAX {
            continue;
        }
        label[start] = start;
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            for &e in &adjacent[node] {
                let other = edges[e].other(node);
                if label[other] == usize::MAX {
                    label[other] = start;
                    stack.push(other);
                }
            }
        }
    }
    label
}

/// Makes one pole a transformer in every group of linked poles that has no root yet.
fn promote(
    rng: &mut StdRng,
    poles: &mut [Pole],
    fed: &HashSet<usize>,
    nodes: &Nodes,
    edges: &[Edge],
) {
    let label = components(nodes, edges);
    let rooted: HashSet<usize> = (0..poles.len())
        .filter(|i| poles[*i].transformer || fed.contains(i))
        .map(|i| label[i])
        .collect();
    let mut groups = vec![Vec::new(); nodes.len()];
    for i in (0..poles.len()).filter(|&i| !rooted.contains(&label[i])) {
        groups[label[i]].push(i);
    }
    for group in groups.iter().filter(|group| !group.is_empty()) {
        poles[group[rng.random_range(0..group.len())]].transformer = true;
    }
}

/// Grows a seeded spanning forest out from the roots; returns which links it uses.
fn forest(rng: &mut StdRng, nodes: &Nodes, edges: &[Edge], roots: Vec<usize>) -> Vec<bool> {
    let adjacent = adjacency(nodes, edges);
    let mut reached = vec![false; nodes.len()];
    for &root in &roots {
        reached[root] = true;
    }
    let mut chosen = vec![false; edges.len()];
    let mut frontier = roots;
    while !frontier.is_empty() {
        let node = frontier.swap_remove(rng.random_range(0..frontier.len()));
        for &e in &adjacent[node] {
            let other = edges[e].other(node);
            if !reached[other] {
                reached[other] = true;
                chosen[e] = true;
                frontier.push(other);
            }
        }
    }
    chosen
}

/// Drops faces that feed nothing, leaf by leaf, so no wire dead-ends on a bare wall.
fn prune(chosen: &mut [bool], edges: &[Edge], nodes: &Nodes) {
    let mut degree = vec![0; nodes.len()];
    for (edge, _) in edges.iter().zip(&*chosen).filter(|(_, c)| **c) {
        for end in edge.ends {
            degree[end] += 1;
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for (edge, chosen) in edges.iter().zip(chosen.iter_mut()) {
            let leaf = |end: &usize| nodes.faces().contains(end) && degree[*end] == 1;
            if *chosen && edge.ends.iter().any(leaf) {
                *chosen = false;
                for end in edge.ends {
                    degree[end] -= 1;
                }
                changed = true;
            }
        }
    }
}

/// The fixtures, wires and claimed tiles of the chosen links.
#[allow(clippy::too_many_arguments)]
fn assemble(
    poles: &[Pole],
    pads: &[Pad],
    fed: &HashSet<usize>,
    faces: &[Face],
    boxes: &[WallBox],
    edges: &[Edge],
    chosen: &[bool],
    nodes: &Nodes,
    areas: &lights::Areas,
) -> PowerMap {
    let mut power = PowerMap::default();
    let mut used = vec![false; nodes.len()];
    let mut cuts = vec![Vec::new(); faces.len()];
    // The box end of each box's tap, the one link a box has.
    let mut taps = vec![None; boxes.len()];
    for (edge, _) in edges.iter().zip(chosen).filter(|(_, c)| **c) {
        power.wires.extend(&edge.wires);
        for end in edge.ends {
            used[end] = true;
        }
        if let Some(i) = edge.ends[1].checked_sub(nodes.wall_box(0)) {
            taps[i] = Some(edge.wires[0].to);
        }
        for &(face, along) in &edge.taps {
            cuts[face].push(along);
        }
    }

    for (i, pole) in poles.iter().enumerate() {
        // A pole that nothing feeds from below and no link uses is a lone transformer.
        if fed.contains(&i) {
            power.wires.push(pole.riser());
        } else if !used[i] {
            continue;
        }
        power.fixtures.push(Fixture {
            kind: if pole.transformer {
                Kind::TransformerPole
            } else {
                Kind::Pole
            },
            at: pole.at,
            height: pole.height,
            transform: pole.transform(),
            terminals: [pole.anchors().as_slice(), &[pole.riser().to]].concat(),
            area: None,
        });
        power.claimed.insert(pole.at);
    }
    for pad in pads {
        power.fixtures.push(Fixture {
            kind: Kind::TransformerPad,
            at: pad.at,
            height: pad.height,
            transform: Transform::from_translation(world(centre(pad.at), pad.height))
                .with_rotation(Quat::from_rotation_y(pad.turn as f32 * FRAC_PI_2)),
            // It feeds its pole's riser underground.
            terminals: vec![poles[pad.pole].riser().from],
            area: None,
        });
        power.claimed.extend(ring(pad.at));
    }
    for (i, wall_box) in boxes.iter().enumerate() {
        let Some(tap) = taps[i] else { continue };
        let face = &faces[wall_box.face];
        let front = face.front(wall_box.at);
        power.fixtures.push(Fixture {
            kind: wall_box.kind,
            at: wall_box.at,
            height: face.floor,
            transform: wall_box.transform(face),
            terminals: vec![tap],
            area: areas.get(&(front, face.floor)).copied(),
        });
        power.claimed.insert(front);
    }

    // Each face's wire runs the length of the wall, cut where the links join it, so that every
    // joint is a shared end.
    for (face, mut cuts) in faces.iter().zip(cuts) {
        let Some(height) = face.height.filter(|_| !cuts.is_empty()) else {
            continue;
        };
        let (a, b) = face.extent();
        cuts.extend([a, b]);
        cuts.sort_by(f32::total_cmp);
        cuts.dedup_by(|x, y| (*x - *y).abs() < 1e-3);
        let y = face.floor + height;
        power
            .wires
            .extend(cuts.windows(2).map(|w| face.hug((w[0], y), (w[1], y))));
    }
    power
}

// Geometry.

pub(super) fn centre(at: IVec2) -> Vec2 {
    (at.as_vec2() + 0.5) * TILE_SIZE
}

/// A world point over map coordinates `xz`, `height` subheights up.
pub(super) fn world(xz: Vec2, height: i32) -> Vec3 {
    Vec3::new(xz.x, height as f32 * SUBHEIGHT_SIZE, xz.y)
}

/// The turn that points a model's local +z along a map direction.
pub(super) fn facing(dir: IVec2) -> Quat {
    Quat::from_rotation_y((dir.x as f32).atan2(dir.y as f32))
}

pub(super) fn column(point: Vec3) -> IVec2 {
    (point.xz() / TILE_SIZE).floor().as_ivec2()
}

/// Whether a pipe cell in a column overlaps `low..high` subheights.
pub(super) fn pipe_in(pipes: &PipeMap, at: IVec2, low: i32, high: i32) -> bool {
    (low.div_euclid(SUBHEIGHTS)..=(high - 1).div_euclid(SUBHEIGHTS))
        .any(|layer| pipes.0.contains_key(&at.extend(layer)))
}

fn in_pipe(pipes: &PipeMap, point: Vec3) -> bool {
    [-WIRE_RADIUS, WIRE_RADIUS].into_iter().any(|dy| {
        let layer = ((point.y + dy) / LAYER_HEIGHT).floor() as i32;
        pipes.0.contains_key(&column(point).extend(layer))
    })
}

/// Points along a wire about every quarter tile, both ends included, plus both sides of every
/// column edge it crosses. Slabs, headroom and pipe cells are taller than a step, so a wire can
/// only slip past one between samples at a column edge.
fn samples(wire: &Wire) -> impl Iterator<Item = Vec3> {
    let steps = (wire.from.distance(wire.to) / (TILE_SIZE / 4.0))
        .ceil()
        .max(1.0) as usize;
    let regular = (0..=steps).map(move |i| i as f32 / steps as f32);
    let (from, to) = (wire.from.xz() / TILE_SIZE, wire.to.xz() / TILE_SIZE);
    let edges = (0..2).flat_map(move |axis| {
        let (a, b) = (from[axis].min(to[axis]), from[axis].max(to[axis]));
        (a.ceil() as i32..=b.floor() as i32)
            .map(move |edge| (edge as f32 - from[axis]) / (to[axis] - from[axis]))
            .flat_map(|t| [t - 1e-4, t + 1e-4])
    });
    regular
        .chain(edges)
        .filter(|t| (0.0..=1.0).contains(t))
        .map(move |t| wire.point(t))
}

/// Whether a wire hugging a wall or a pole stays out of the pipes.
pub(super) fn hug_clear(pipes: &PipeMap, wire: &Wire) -> bool {
    samples(wire).all(|point| !in_pipe(pipes, point))
}

/// Whether a free-hanging wire keeps out of pipes, slabs, walls and the space people walk in.
/// The columns it ends in are left out: the wire is fixed there.
fn span_clear(map: &HyperMap, pipes: &PipeMap, wire: &Wire) -> bool {
    let ends = [column(wire.from), column(wire.to)];
    let radius = WIRE_RADIUS / SUBHEIGHT_SIZE;
    samples(wire).all(|point| {
        let y = point.y / SUBHEIGHT_SIZE;
        let at = column(point);
        !in_pipe(pipes, point)
            && (ends.contains(&at)
                || map.column(at).iter().all(|tile| {
                    let top = tile.height + tile.stairs.map_or(0, |_| STAIRS_RISE);
                    let clear = if tile.walls.contains(&true) || map.is_doorway(at, tile.height) {
                        WALL_HEIGHT
                    } else {
                        HEADROOM
                    };
                    y + radius <= tile.bottom() as f32 || y - radius >= (top + clear) as f32
                }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Mode;
    use crate::world::map::LEVEL;

    const SEEDS: std::ops::Range<u64> = 0..20;

    fn mode(seed: u64) -> Mode {
        Mode::ALL[seed as usize % 3]
    }

    /// shortcut: stand-in pipes, one or two cells just above the headroom of every 20th tile, because
    /// the pipes generator is private to `pipes`. Switch to it once `pipes` exports it to tests.
    fn pipes(map: &HyperMap, structure: &Structure, seed: u64) -> PipeMap {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut tiles: Vec<_> = map.tiles().collect();
        tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
        let mut pipes = PipeMap::default();
        for (at, tile) in tiles {
            if rng.random_bool(0.05) {
                let layer = (tile.height + HEADROOM).div_euclid(SUBHEIGHTS);
                for z in layer..layer + rng.random_range(1..=2) {
                    if structure.fills(at, z * SUBHEIGHTS, (z + 1) * SUBHEIGHTS) {
                        continue;
                    }
                    let pipe = Pipe {
                        ports: Vec::new(),
                        stack: None,
                    };
                    pipes.0.insert(at.extend(z), pipe);
                }
            }
        }
        pipes
    }

    /// The seeds take turns through the modes.
    fn city(seed: u64) -> (HyperMap, PipeMap, PowerMap) {
        let (map, structure) = crate::world::build(seed, mode(seed));
        let pipes = pipes(&map, &structure, seed);
        let power = generate(&map, &structure, &pipes, seed);
        (map, pipes, power)
    }

    fn is_pole(fixture: &Fixture) -> bool {
        matches!(
            fixture.kind,
            Kind::Pole | Kind::TransformerPole | Kind::LampPost
        )
    }

    /// Lights without a wire draw from a box on their area. Main panels have a cable that is not
    /// drawn; `buildings` tests them.
    fn wired(fixture: &Fixture) -> bool {
        !is_light(fixture) && fixture.kind != Kind::MainPanel
    }

    fn is_light(fixture: &Fixture) -> bool {
        matches!(
            fixture.kind,
            Kind::ShortLight | Kind::CeilingLight | Kind::RoomLight | Kind::HallLight
        )
    }

    fn front(fixture: &Fixture) -> IVec2 {
        (fixture.transform.rotation * Vec3::Z)
            .xz()
            .round()
            .as_ivec2()
    }

    /// Whether a point is on the fixture: its box, or a pole's shaft and crossarm, plus a margin.
    fn touches(fixture: &Fixture, point: Vec3) -> bool {
        let local = fixture.transform.rotation.inverse() * (point - fixture.transform.translation);
        let size = fixture.kind.spec().size;
        let (half, top) = if is_pole(fixture) {
            (Vec3::new(0.15, 0.0, 0.35), POLE_ANCHORS[0].y + 0.01)
        } else {
            (size / 2.0 + 0.01, size.y + 0.01)
        };
        local.x.abs() <= half.x && local.z.abs() <= half.z && (-0.01..=top).contains(&local.y)
    }

    /// Disjoint sets with path halving.
    struct Sets(Vec<usize>);

    impl Sets {
        fn add(&mut self) -> usize {
            self.0.push(self.0.len());
            self.0.len() - 1
        }

        fn find(&mut self, mut i: usize) -> usize {
            while self.0[i] != i {
                self.0[i] = self.0[self.0[i]];
                i = self.0[i];
            }
            i
        }

        fn join(&mut self, a: usize, b: usize) {
            let (a, b) = (self.find(a), self.find(b));
            self.0[a] = b;
        }
    }

    #[test]
    fn the_seed_decides() {
        for mode in Mode::ALL {
            let (map, structure) = crate::world::build(1, mode);
            let pipes = pipes(&map, &structure, 1);
            let power = |seed| generate(&map, &structure, &pipes, seed);
            assert!(power(1) == power(1));
            assert!(power(1) != power(2));
        }
    }

    #[test]
    fn every_fixture_is_fed() {
        for seed in SEEDS {
            let (_, _, power) = city(seed);
            let (_, structure) = crate::world::build(seed, mode(seed));
            let fixtures = &power.fixtures;
            // Fixtures first, then wire ends, merged where they meet to the millimetre.
            let mut sets = Sets((0..fixtures.len()).collect());
            let mut ends = HashMap::new();
            let mut end = |point: Vec3, sets: &mut Sets| {
                *ends
                    .entry((point * 1000.0).round().as_ivec3())
                    .or_insert_with(|| sets.add())
            };
            let mut wire_ends = Vec::new();
            for wire in &power.wires {
                let (a, b) = (end(wire.from, &mut sets), end(wire.to, &mut sets));
                sets.join(a, b);
                wire_ends.push(a);
                for (i, fixture) in fixtures.iter().enumerate().filter(|(_, f)| wired(f)) {
                    for (node, point) in [(a, wire.from), (b, wire.to)] {
                        if touches(fixture, point) {
                            sets.join(i, node);
                        }
                    }
                }
            }
            // A pad feeds the pole underground whose riser starts at the ground.
            for (i, pad) in fixtures.iter().enumerate() {
                if pad.kind != Kind::TransformerPad {
                    continue;
                }
                let fed: Vec<usize> = (0..fixtures.len())
                    .filter(|&j| {
                        let pole = &fixtures[j];
                        is_pole(pole)
                            && pole.height == pad.height
                            && (pole.at - pad.at).length_squared() <= PAD_REACH * PAD_REACH
                            && power.wires.iter().any(|wire| {
                                wire.sag == 0.0
                                    && (wire.from.y - pole.transform.translation.y).abs() < 1e-3
                                    && wire.from.xz().distance(wire.to.xz()) < 1e-3
                                    && touches(pole, wire.from)
                            })
                    })
                    .collect();
                assert!(!fed.is_empty(), "seed {seed}: pad {} feeds nothing", pad.at);
                for pole in fed {
                    sets.join(i, pole);
                }
            }
            // Trunks are fed where they leave the giant wall, or the ground beside a column.
            let wall = GIANT_WALL as f32 * TILE_SIZE;
            let outside: Vec<usize> = (power.wires.iter().zip(&wire_ends))
                .filter(|(wire, _)| match mode(seed) {
                    Mode::Floating => false,
                    Mode::Wall => wire.from.z == wall,
                    Mode::Ground => {
                        wire.from.y == 0.0
                            && wire.to.y > SUBHEIGHTS as f32 * 3.0 * SUBHEIGHT_SIZE
                            && structure
                                .footprints()
                                .any(|(at, _)| centre(at).distance(wire.from.xz()) < TILE_SIZE)
                    }
                })
                .map(|(_, &end)| sets.find(end))
                .collect();
            assert_eq!(
                outside.is_empty(),
                mode(seed) == Mode::Floating,
                "seed {seed}"
            );
            let roots: HashSet<usize> = (0..fixtures.len())
                .filter(|&i| {
                    matches!(
                        fixtures[i].kind,
                        Kind::TransformerPole | Kind::TransformerPad
                    )
                })
                .map(|i| sets.find(i))
                .chain(outside)
                .collect();
            for (i, fixture) in fixtures.iter().enumerate().filter(|(_, f)| wired(f)) {
                let set = sets.find(i);
                assert!(roots.contains(&set), "seed {seed}: unfed {fixture:?}");
            }
            for (wire, end) in power.wires.iter().zip(wire_ends) {
                let set = sets.find(end);
                assert!(roots.contains(&set), "seed {seed}: loose {wire:?}");
            }
        }
    }

    #[test]
    fn boxes_hang_on_existing_walls() {
        for seed in SEEDS {
            let (map, _, power) = city(seed);
            for fixture in power.fixtures.iter() {
                if !matches!(fixture.kind, Kind::Box | Kind::Panel) {
                    continue;
                }
                let (at, front) = (fixture.at, front(fixture));
                let size = fixture.kind.spec().size;
                let origin = fixture.transform.translation;
                let back = (origin.xz() - front.as_vec2() * size.z / 2.0 - centre(at))
                    .dot(front.as_vec2());
                let walls = map.column(at);
                let inner = walls
                    .iter()
                    .any(|t| t.height == fixture.height && t.has_wall(-front))
                    && (back + TILE_SIZE / 2.0 - SUBTILE_SIZE).abs() < 1e-3;
                let outer = walls.iter().any(|t| t.has_wall(front))
                    && map
                        .column(at + front)
                        .iter()
                        .any(|t| t.height == fixture.height)
                    && (back - TILE_SIZE / 2.0).abs() < 1e-3;
                assert!(inner || outer, "seed {seed}: {fixture:?}");
                let sideways = (origin.xz() - centre(at)).dot(front.perp().as_vec2());
                assert!(sideways.abs() < 1e-3, "seed {seed}: {fixture:?}");
                let bottom = (origin.y / SUBHEIGHT_SIZE).round() as i32 - fixture.height;
                assert!(BOX_BOTTOM.contains(&bottom), "seed {seed}: {fixture:?}");
                for tile in [at, column(origin)] {
                    assert!(
                        tile.abs().max_element() > SPAWN_CLEARANCE,
                        "seed {seed}: {fixture:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn poles_stand_on_rims_away_from_walls() {
        for seed in SEEDS {
            let (map, _, power) = city(seed);
            for pole in power.fixtures.iter().filter(|f| is_pole(f)) {
                let tile = *map
                    .column(pole.at)
                    .iter()
                    .find(|t| t.height == pole.height)
                    .expect("a pole stands on a tile");
                let out = -front(pole);
                assert!(tile.stairs.is_none() && tile.walls == [false; 4]);
                assert!(
                    !near_wall(&map, pole.at, pole.height),
                    "seed {seed}: {pole:?}"
                );
                assert!(pole.at.abs().max_element() > SPAWN_CLEARANCE);
                assert!(
                    map.joined(pole.at, tile, out).is_none(),
                    "seed {seed}: {pole:?}"
                );
                let spot = centre(pole.at) + out.as_vec2() * POLE_INSET;
                assert!(pole.transform.translation.xz().distance(spot) < 1e-3);
            }
        }
    }

    #[test]
    fn pads_can_be_walked_around() {
        for seed in SEEDS {
            let (map, pipes, power) = city(seed);
            for pad in power.fixtures.iter() {
                if pad.kind != Kind::TransformerPad {
                    continue;
                }
                let h = pad.height;
                for next in ring(pad.at).filter(|&next| next != pad.at) {
                    let tile = map.column(next).iter().find(|t| t.height == h);
                    assert!(
                        tile.is_some_and(|t| t.stairs.is_none() && t.walls == [false; 4]),
                        "seed {seed}: {next} around {pad:?}"
                    );
                    assert!(!pipe_in(&pipes, next, h - THICKNESS, h + HEADROOM));
                    // A ceiling light hangs under the pad's slab, not beside the pad.
                    let here = |f: &&Fixture| {
                        (f.height - h).abs() < LEVEL && (wired(f) || f.kind == Kind::ShortLight)
                    };
                    assert!(
                        !power
                            .fixtures
                            .iter()
                            .filter(here)
                            .any(|f| f.at == next || column(f.transform.translation) == next),
                        "seed {seed}: fixture on {next} around {pad:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn free_wires_stay_out_of_headroom() {
        for seed in SEEDS {
            let (map, _, power) = city(seed);
            for wire in power.wires.iter().filter(|wire| wire.sag > 0.0) {
                let ends = [column(wire.from), column(wire.to)];
                let steps = (wire.from.distance(wire.to) / 0.05).ceil() as usize;
                for i in 0..=steps {
                    let point = wire.point(i as f32 / steps as f32);
                    let at = column(point);
                    if ends.contains(&at) {
                        continue;
                    }
                    let y = point.y / SUBHEIGHT_SIZE;
                    for tile in map.column(at) {
                        let surface = match tile.stairs {
                            Some(_) => tile.height + STAIRS_RISE,
                            None => tile.height,
                        };
                        let walled = tile.walls.iter().any(|&w| w);
                        let room = if walled { WALL_HEIGHT } else { HEADROOM };
                        let (bottom, top) = (
                            (tile.height - tile.thickness) as f32,
                            (surface + room) as f32,
                        );
                        let inside = bottom < y && y < top;
                        assert!(!inside, "seed {seed}: {wire:?} at {point} over {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn fixtures_never_touch_pipes() {
        for seed in SEEDS {
            let (_, pipes, power) = city(seed);
            for fixture in &power.fixtures {
                let size = fixture.kind.spec().size;
                let (half, top) = if is_pole(fixture) {
                    (Vec2::new(0.1, 0.35), POLE_TOP as f32 * SUBHEIGHT_SIZE)
                } else {
                    (size.xz() / 2.0, size.y)
                };
                // Quarter turns keep boxes axis-aligned.
                let corners = [half, -half].map(|c| {
                    let local = Vec3::new(c.x, 0.0, c.y);
                    fixture.transform.translation + fixture.transform.rotation * local
                });
                let (low, high) = (corners[0].min(corners[1]), corners[0].max(corners[1]));
                let (low, high) = (low + 1e-3, high.with_y(low.y + top) - 1e-3);
                for cell in pipes.0.keys() {
                    let cell = Vec3::new(cell.x as f32, cell.z as f32, cell.y as f32) * TILE_SIZE;
                    let apart = (0..3).any(|i| high[i] <= cell[i] || cell[i] + TILE_SIZE <= low[i]);
                    assert!(apart, "seed {seed}: {fixture:?} in a pipe at {cell}");
                }
            }
            for wire in &power.wires {
                for i in 0..=20 {
                    let point = wire.point(i as f32 / 20.0);
                    let cell = column(point).extend((point.y / LAYER_HEIGHT).floor() as i32);
                    assert!(!pipes.0.contains_key(&cell), "seed {seed}: {wire:?}");
                }
            }
        }
    }

    /// Wire ends, terminals and feeds that meet to the millimetre are one junction, as in `Grid`.
    fn junction(point: Vec3) -> IVec3 {
        (point * 1000.0).round().as_ivec3()
    }

    #[test]
    fn wires_and_terminals_meet() {
        for seed in SEEDS {
            let (_, _, power) = city(seed);
            let mut sets = Sets(Vec::new());
            let mut ids: HashMap<IVec3, usize> = HashMap::new();
            let mut id = |point: Vec3, sets: &mut Sets| {
                *ids.entry(junction(point)).or_insert_with(|| sets.add())
            };
            let mut ends = Vec::new();
            for wire in &power.wires {
                let (a, b) = (id(wire.from, &mut sets), id(wire.to, &mut sets));
                sets.join(a, b);
                ends.extend([a, b]);
            }
            let mut degree = vec![0; sets.0.len()];
            for &end in &ends {
                degree[end] += 1;
            }
            let mut fixed = HashSet::new();
            let mut live = Vec::new();
            for fixture in power.fixtures.iter().filter(|f| f.kind != Kind::MainPanel) {
                assert_eq!(
                    fixture.terminals.is_empty(),
                    !wired(fixture),
                    "seed {seed}: {fixture:?}"
                );
                let terminals: Vec<usize> = (fixture.terminals.iter())
                    .map(|&point| id(point, &mut sets))
                    .collect();
                for pair in terminals.windows(2) {
                    sets.join(pair[0], pair[1]);
                }
                if matches!(fixture.kind, Kind::TransformerPole | Kind::TransformerPad) {
                    live.extend(&terminals);
                }
                fixed.extend(terminals);
            }
            for &feed in &power.feeds {
                let feed = id(feed, &mut sets);
                live.push(feed);
                fixed.insert(feed);
            }

            let met = |end: usize| degree[end] > 1 || fixed.contains(&end);
            for (wire, pair) in power.wires.iter().zip(ends.chunks(2)) {
                for (point, end, other) in
                    [(wire.from, pair[0], pair[1]), (wire.to, pair[1], pair[0])]
                {
                    // A wall's wire runs on past its last joint to the end of the wall.
                    let stub = wire.from.y == wire.to.y && met(other);
                    assert!(
                        met(end) || stub,
                        "seed {seed}: loose end {point} of {wire:?}"
                    );
                }
            }
            let live: HashSet<usize> = live.into_iter().map(|i| sets.find(i)).collect();
            for (wire, pair) in power.wires.iter().zip(ends.chunks(2)) {
                let set = sets.find(pair[0]);
                assert!(live.contains(&set), "seed {seed}: dead {wire:?}");
            }
            for fixture in power.fixtures.iter().filter(|f| wired(f)) {
                let terminal = id(fixture.terminals[0], &mut sets);
                let set = sets.find(terminal);
                assert!(live.contains(&set), "seed {seed}: dead {fixture:?}");
            }
        }
    }

    #[test]
    fn lights_draw_from_a_box() {
        for seed in SEEDS {
            let (map, pipes, power) = city(seed);
            let (_, structure) = crate::world::build(seed, mode(seed));
            let mut tiles: Vec<_> = map.tiles().collect();
            tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
            let obstacles = obstacles(&structure, &pipes, &tiles);
            let areas = lights::areas(&map, &tiles);
            let fed: HashSet<u32> = (power.fixtures.iter())
                .filter(|f| matches!(f.kind, Kind::Box | Kind::Panel))
                .filter_map(|f| f.area)
                .collect();
            let outdoors: HashSet<u32> = areas.values().copied().collect();
            let outdoors = |f: &&Fixture| f.area.is_some_and(|area| outdoors.contains(&area));
            for light in power
                .fixtures
                .iter()
                .filter(|f| is_light(f))
                .filter(outdoors)
            {
                let (at, h) = (light.at, light.height);
                assert!(light.area.is_some_and(|area| fed.contains(&area)));
                assert_eq!(light.area, areas.get(&(at, h)).copied(), "seed {seed}");
                let tile = *map.column(at).iter().find(|t| t.height == h).unwrap();
                let origin = light.transform.translation;
                if light.kind == Kind::ShortLight {
                    assert!(open(&map, at, tile) && power.claimed.contains(&at));
                    assert!(origin.distance(world(centre(at), h)) < 1e-4);
                    assert!(
                        !pipe_in(&obstacles, at, h, h + 14),
                        "seed {seed}: {light:?}"
                    );
                    continue;
                }
                let under = tile.height - tile.thickness;
                let top = under as f32 * SUBHEIGHT_SIZE;
                assert!((origin.y + light.kind.spec().size.y - top).abs() < 1e-4);
                assert!(origin.xz().distance(centre(at)) < 1e-4);
                let lit = map
                    .column(at)
                    .iter()
                    .any(|t| t.height + t.stairs.map_or(0, |_| STAIRS_RISE) + HEADROOM < under);
                assert!(lit, "seed {seed}: {light:?}");
                assert!(
                    !pipe_in(&obstacles, at, under - 1, under),
                    "seed {seed}: {light:?}"
                );
            }
        }
    }

    #[test]
    fn areas_stay_within_a_block() {
        for seed in SEEDS {
            let (map, _, _) = city(seed);
            let mut tiles: Vec<_> = map.tiles().collect();
            tiles.sort_by_key(|(at, tile)| (at.x, at.y, tile.height));
            let mut blocks = HashMap::new();
            for (&(at, _), &area) in &lights::areas(&map, &tiles) {
                let block = crate::world::generator::block(at);
                assert_eq!(*blocks.entry(area).or_insert(block), block, "seed {seed}");
            }
        }
    }

    #[test]
    fn everything_turns_up() {
        let mut kinds = HashSet::new();
        let (mut sagging, mut heights) = (0, HashSet::new());
        for seed in SEEDS {
            let (map, _, power) = city(seed);
            kinds.extend(power.fixtures.iter().map(|f| f.kind));
            sagging += power.wires.iter().filter(|w| w.sag > 0.0).count();
            // Level, straight wires along walls, measured from the surface below them.
            for wire in power.wires.iter() {
                if wire.sag > 0.0 || (wire.from.y - wire.to.y).abs() > 1e-3 {
                    continue;
                }
                let y = (wire.from.y / SUBHEIGHT_SIZE).round() as i32;
                let middle = column(wire.point(0.5));
                let below = map
                    .column(middle)
                    .iter()
                    .map(|t| t.height)
                    .filter(|&h| h <= y)
                    .max();
                heights.extend(below.map(|h| y - h));
            }
        }
        for kind in Kind::ALL {
            assert!(kinds.contains(&kind), "{}", kind.spec().name);
        }
        assert!(sagging > 0);
        assert!(heights.len() >= 3, "{heights:?}");
    }
}
