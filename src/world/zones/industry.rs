//! The tall halls: warehouse, factory and power plant.

use bevy::prelude::*;
use rand::{RngExt, seq::IndexedRandom};

use super::{
    Zone,
    building::{Area, CORNERS, Site},
    furniture::Kind,
    office,
};
use crate::world::{crates::CRATES, map::WallMaterial};

pub fn warehouse(site: &mut Site) {
    site.enclose(WallMaterial::Metal, &["door_roller", "door_garage"]);
    for floor in site.floors.clone() {
        for corner in CORNERS {
            let (area, h) = (floor.quarter(corner), floor.height);
            match site.rng.random_range(0..10) {
                0..=5 => racks(site, area, h),
                6..=7 => {
                    let turn = site.rng.random_range(0..2);
                    for i in [1, 5] {
                        let off = if turn == 0 {
                            IVec2::new(i, 1)
                        } else {
                            IVec2::new(1, i)
                        };
                        site.place(Kind::Container, area.low + off, h, turn);
                    }
                    site.scatter(area, h, &[Kind::Pallet], 6);
                }
                _ => {
                    site.scatter(area, h, &[Kind::Forklift], 2);
                    site.scatter(area, h, &[Kind::Pallet, Kind::Pallet, Kind::Barrels], 25);
                }
            }
        }
    }
}

/// Pairs of racks back to back, with aisles two tiles wide.
fn racks(site: &mut Site, area: Area, h: i32) {
    for y in area.low.y + 1..area.high.y {
        let turn = match (y - area.low.y - 1) % 4 {
            0 => 2,
            1 => 0,
            _ => continue,
        };
        for x in (area.low.x..=area.high.x - 2).step_by(3) {
            if site.rng.random_bool(0.9) {
                site.place(Kind::StorageRack, IVec2::new(x, y), h, turn);
            }
        }
    }
    site.scatter(area, h, &[Kind::Pallet], 4);
}

pub fn factory(site: &mut Site) {
    site.enclose(
        WallMaterial::Brick,
        &["door_steel", "door_grille", "door_garage"],
    );
    for floor in site.floors.clone() {
        for corner in CORNERS {
            let (area, h) = (floor.quarter(corner), floor.height);
            if site.rng.random_bool(0.25) {
                tanks(site, area, h);
            } else {
                line(site, area, floor.centre().y + 6 * corner.y, corner.y, h);
            }
            site.scatter(area, h, &[Kind::Barrels, Kind::Pallet], 6);
        }
    }
}

/// A conveyor belt along x, with robots on the side of the way and presses on the other.
fn line(site: &mut Site, area: Area, y: i32, out: i32, h: i32) {
    // Between blocks one tile stays free, as a way through the line.
    let belt: Vec<i32> = (area.high.x - 8..=area.high.x - 2).step_by(3).collect();
    for &x in &belt {
        site.place(Kind::Conveyor, IVec2::new(x, y), h, 1);
    }
    // The lowest row of a machine two tiles deep, before or behind the belt.
    let row = |side: i32| if side > 0 { y + 1 } else { y - 2 };
    for x in [belt[0] + 1, belt[0] + 5] {
        let turn = if out > 0 { 2 } else { 0 };
        if site.rng.random_bool(0.8) {
            site.place(Kind::RobotArm, IVec2::new(x, row(-out)), h, 2 - turn);
        }
        if site.rng.random_bool(0.8) {
            site.place(Kind::Press, IVec2::new(x, row(out)), h, turn);
        }
    }
}

fn tanks(site: &mut Site, area: Area, h: i32) {
    for y in (area.low.y + 1..area.high.y).step_by(3) {
        for x in (area.low.x + 1..area.high.x).step_by(3) {
            if site.rng.random_bool(0.7) {
                site.place(Kind::Vat, IVec2::new(x, y), h, 0);
            }
        }
    }
    site.scatter(area, h, &[Kind::ControlConsole], 3);
}

pub fn powerplant(site: &mut Site) {
    site.core(WallMaterial::Concrete);
    site.enclose(WallMaterial::Concrete, &["door_blast", "door_steel"]);
    let control = IVec2::new(-1, 1);
    for floor in site.floors.clone() {
        if site.is_centre(floor.plot) {
            office::enclose(site, floor.quarter(control), control, floor.height);
        }
    }
    site.hoist(control);
    for floor in site.floors.clone() {
        let index = site.index(floor.plot);
        for corner in CORNERS {
            let (area, h) = (floor.quarter(corner), floor.height);
            match index {
                0 if corner == control => control_room(site, area, h),
                0 => site.line_walls(area, h, &[Kind::ControlConsole, Kind::FilingCabinet], 8),
                // Reactors in two corners of the first hall, turbines in the second.
                1 if corner.x == corner.y => {
                    site.place(Kind::Reactor, area.low + 2, h, 0);
                    site.line_walls(area, h, &[Kind::ControlConsole], 4);
                }
                1 => tanks(site, area, h),
                2 => {
                    for x in [1, 5] {
                        site.place(Kind::Turbine, area.low + IVec2::new(x, 1), h, 0);
                    }
                }
                _ if site.rng.random_bool(0.4) => {
                    site.place(Kind::CoolingTower, area.low + 1, h, 0);
                }
                _ => {
                    let kinds = [Kind::Vat, Kind::Container, Kind::Barrels, Kind::Pallet];
                    site.scatter(area, h, &kinds, 8);
                }
            }
        }
    }
}

/// Loose crates in halls and yards, wherever there is still room.
pub fn crates(site: &mut Site, zone: Zone) {
    let tries = match zone {
        Zone::Warehouse => 12,
        Zone::Factory => 6,
        Zone::Powerplant => 4,
        _ => return,
    };
    let kinds = CRATES.map(|(kind, _)| kind);
    for floor in site.floors.clone() {
        // Inside, a power plant is tidy.
        if zone == Zone::Powerplant && !floor.is_outdoors() {
            continue;
        }
        for corner in CORNERS {
            site.scatter(floor.quarter(corner), floor.height, &kinds, tries);
        }
    }
}

fn control_room(site: &mut Site, area: Area, h: i32) {
    for y in (area.low.y + 2..area.high.y - 1).step_by(3) {
        for x in (area.low.x + 1..area.high.x - 1).step_by(2) {
            let at = IVec2::new(x, y);
            if site.place(Kind::ControlConsole, at, h, 0) && site.rng.random_bool(0.5) {
                site.place(Kind::OfficeChair, at + IVec2::Y, h, 2);
            }
        }
    }
    let kinds = [Kind::FilingCabinet, Kind::ControlConsole];
    let kind = *kinds.choose(site.rng).expect("there are some");
    site.line_walls(area, h, &[kind], 8);
}
