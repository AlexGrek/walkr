//! The open zones: streets and plazas.

use bevy::prelude::*;
use rand::{RngExt, seq::IndexedRandom};

use super::{
    building::{Area, CORNERS, Floor, Site, facing},
    furniture::Kind,
};
use crate::world::map::{DIRECTIONS, Ground, WallMaterial};

/// Half the width of a road, without its middle tile.
const ROAD: i32 = 2;
/// Of the pavement on either side of a road.
const PAVEMENT: i32 = 2;

enum Lot {
    Shop,
    Parking,
    Garden,
}

pub fn street(site: &mut Site) {
    // All walls before any furniture, which has to leave ways around it.
    let mut lots = Vec::new();
    for floor in site.floors.clone() {
        for corner in CORNERS {
            let quarter = floor.quarter(corner);
            // Off the pavement.
            let off = (ROAD + PAVEMENT - 1) * corner;
            let area = Area {
                low: quarter.low + off.max(IVec2::ZERO),
                high: quarter.high + off.min(IVec2::ZERO),
            };
            let lot = match site.rng.random_range(0..10) {
                0..=5 if area.size().min_element() >= 5 => Lot::Shop,
                6..=7 => Lot::Parking,
                _ => Lot::Garden,
            };
            if let Lot::Shop = lot {
                shop(site, area, corner, floor.height);
            }
            lots.push((lot, area, corner, floor.height));
        }
    }
    for floor in site.floors.clone() {
        let centre = floor.centre();
        let middle = Area {
            low: centre - ROAD,
            high: centre + ROAD,
        };
        site.pave(middle, floor.height, Ground::Asphalt);
        for side in DIRECTIONS {
            if site.leads_on(&floor, side) {
                road(site, &floor, middle, side);
            }
        }
    }
    for (lot, area, corner, h) in lots {
        match lot {
            Lot::Shop => stock(site, area, corner, h),
            Lot::Parking => {
                site.pave(area, h, Ground::Asphalt);
                for x in [0, 3] {
                    if site.rng.random_bool(0.7) {
                        let turn = 2 * site.rng.random_range(0..2);
                        site.place(Kind::Car, area.low + IVec2::X * x, h, turn);
                    }
                }
                site.scatter(area, h, &[Kind::Dumpster], 2);
            }
            Lot::Garden => {
                site.scatter(area, h, &[Kind::Tree], 4);
                site.scatter(area, h, &[Kind::Bench, Kind::FlowerPlanter], 6);
            }
        }
        // The pavement next to it.
        let pavement = Area {
            low: area.low - PAVEMENT * corner.max(IVec2::ZERO),
            high: area.high - PAVEMENT * corner.min(IVec2::ZERO),
        };
        let kinds = [
            Kind::Bench,
            Kind::VendingMachine,
            Kind::Dumpster,
            Kind::FlowerPlanter,
        ];
        site.scatter(pavement, h, &kinds, 4);
    }
}

/// The road from the crossing to one side of the block, with a car now and then.
fn road(site: &mut Site, floor: &Floor, middle: Area, side: IVec2) {
    let reach = (floor.area.edge(side).low - middle.edge(side).low).dot(side);
    let lane = middle.edge(side);
    let arm = Area {
        low: lane.low + side + (reach - 1) * side.min(IVec2::ZERO),
        high: lane.high + side + (reach - 1) * side.max(IVec2::ZERO),
    };
    site.pave(arm, floor.height, Ground::Asphalt);
    // Parked at one kerb.
    let across = side.perp().abs();
    let kerb = if site.rng.random_bool(0.5) {
        0
    } else {
        2 * ROAD - 1
    };
    if site.rng.random_bool(0.4) {
        let at = arm.low + across * kerb + side.abs();
        let front = if site.rng.random_bool(0.5) {
            side
        } else {
            -side
        };
        site.place(Kind::Car, at, floor.height, facing(front));
    }
}

/// A small building with its door to the road along x.
fn shop(site: &mut Site, lot: Area, corner: IVec2, h: i32) {
    let materials = [
        WallMaterial::Brick,
        WallMaterial::Wood,
        WallMaterial::Concrete,
        WallMaterial::Glass,
    ];
    let material = *materials.choose(site.rng).expect("there are some");
    let models = ["door_glass", "door_planks", "door_porthole", "door_roller"];
    let model = *models.choose(site.rng).expect("there are some");
    site.pave(lot, h, Ground::Carpet);
    site.roof(lot, h);
    let out = IVec2::Y * -corner.y;
    for side in DIRECTIONS.into_iter().filter(|&side| side != out) {
        site.side(lot, h, side, material);
    }
    let middle = (lot.low.x + lot.high.x) / 2;
    let first = IVec2::new(middle, lot.edge(out).low.y);
    site.front(lot, h, out, material, first, Some(model));
}

fn stock(site: &mut Site, lot: Area, corner: IVec2, h: i32) {
    let out = IVec2::Y * -corner.y;
    // The counter, then goods along the walls.
    let counter = lot.low + lot.size() / 2 - 1;
    site.place(Kind::Desk, counter, h, facing(-out));
    let goods: &[Kind] = if site.rng.random_bool(0.5) {
        &[Kind::VendingMachine, Kind::PottedPlant, Kind::FilingCabinet]
    } else {
        &[Kind::Pallet, Kind::Barrels, Kind::FlowerPlanter]
    };
    site.line_walls(lot, h, goods, 14);
}

pub fn plaza(site: &mut Site) {
    for floor in site.floors.clone() {
        let (centre, h) = (floor.centre(), floor.height);
        // A frame of cobbles around the middle of each block.
        for at in floor.area.tiles() {
            if (at - centre).abs().max_element() == 8 {
                let tile = Area { low: at, high: at };
                site.pave(tile, h, Ground::Cobble);
            }
        }
        let fountain = site.is_centre(floor.plot);
        if fountain {
            site.place(Kind::Fountain, centre - 2, h, 0);
        } else if site.rng.random_bool(0.6) {
            let front = DIRECTIONS[site.rng.random_range(0..4)];
            site.place(Kind::Statue, centre - 1, h, facing(front));
        }
        for side in DIRECTIONS {
            // Two benches on each side that look at the middle.
            let along = side.perp().abs();
            for i in [-4, 2] {
                let at = centre + side * 5 + along * i;
                site.place(Kind::Bench, at, h, facing(-side));
            }
        }
        for corner in CORNERS {
            let area = floor.quarter(corner);
            site.place(Kind::Tree, centre + corner * 6, h, 0);
            site.scatter(area, h, &[Kind::Tree, Kind::FlowerPlanter], 5);
        }
    }
}
