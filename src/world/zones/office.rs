//! The office: floors of rooms and open desks on both sides of crossing corridors.

use bevy::prelude::*;
use rand::{RngExt, seq::IndexedRandom};

use super::{
    building::{Area, CORNERS, Site},
    furniture::Kind,
};
use crate::world::map::WallMaterial;

pub fn build(site: &mut Site) {
    let outside = *[
        WallMaterial::Glass,
        WallMaterial::Concrete,
        WallMaterial::Brick,
    ]
    .choose(site.rng)
    .expect("there are some");
    site.core(WallMaterial::Concrete);
    site.enclose(outside, &["door_glass", "door_lift"]);
    // All walls before any furniture, which has to leave ways around it.
    let mut rooms = Vec::new();
    for floor in site.floors.clone() {
        for corner in CORNERS {
            let (area, h) = (floor.quarter(corner), floor.height);
            // The lobby around the stairs and the lift.
            let lobby = site.is_centre(floor.plot) && corner != IVec2::new(-1, 1);
            let room = (!lobby).then(|| site.rng.random_range(0..6));
            if room.is_some_and(|room| room > 1) {
                enclose(site, area, corner, h);
            }
            rooms.push((area, h, room));
        }
    }
    for (area, h, room) in rooms {
        match room {
            None => {
                site.line_walls(area, h, &[Kind::PottedPlant, Kind::WaterCooler], 8);
                site.scatter(area, h, &[Kind::PottedPlant, Kind::Bench], 4);
            }
            Some(0..=2) => desks(site, area, h),
            Some(3) => meeting(site, area, h),
            Some(4) => archive(site, area, h),
            Some(_) => kitchen(site, area, h),
        }
    }
}

/// Walls around a quarter of a floor, with a door to the corridor along x.
pub fn enclose(site: &mut Site, area: Area, corner: IVec2, h: i32) {
    let material = *[WallMaterial::Glass, WallMaterial::Wood]
        .choose(site.rng)
        .expect("there are some");
    let model = *["door_office", "door_glass", "door_panelled"]
        .choose(site.rng)
        .expect("there are some");
    let (x, y) = (IVec2::X * corner.x, IVec2::Y * corner.y);
    for side in [x, -x, y] {
        site.side(area, h, side, material);
    }
    let middle = (area.low.x + area.high.x) / 2;
    let first = IVec2::new(middle, area.edge(-y).low.y);
    site.front(area, h, -y, material, first, Some(model));
}

fn desks(site: &mut Site, area: Area, h: i32) {
    for y in (area.low.y..area.high.y).step_by(3) {
        for x in (area.low.x + 1..area.high.x).step_by(3) {
            let at = IVec2::new(x, y);
            if site.rng.random_bool(0.85) && site.place(Kind::Desk, at, h, 0) {
                // In front of the desk, looking at it.
                let seat = at + IVec2::new(site.rng.random_range(0..2), 1);
                site.place(Kind::OfficeChair, seat, h, 2);
            }
        }
    }
    let extras = [
        Kind::PottedPlant,
        Kind::FilingCabinet,
        Kind::Copier,
        Kind::WaterCooler,
    ];
    site.line_walls(area, h, &extras, 8);
}

fn meeting(site: &mut Site, area: Area, h: i32) {
    let at = area.low + (area.size() - IVec2::new(3, 2)) / 2;
    site.place(Kind::MeetingTable, at, h, 0);
    for x in 0..3 {
        site.place(Kind::OfficeChair, at + IVec2::new(x, -1), h, 0);
        site.place(Kind::OfficeChair, at + IVec2::new(x, 2), h, 2);
    }
    site.line_walls(area, h, &[Kind::PottedPlant, Kind::FilingCabinet], 10);
}

fn archive(site: &mut Site, area: Area, h: i32) {
    for y in (area.low.y + 2..area.high.y - 1).step_by(3) {
        for x in area.low.x + 1..area.high.x {
            site.place(Kind::FilingCabinet, IVec2::new(x, y), h, 0);
        }
    }
    site.line_walls(area, h, &[Kind::FilingCabinet, Kind::Copier], 12);
}

fn kitchen(site: &mut Site, area: Area, h: i32) {
    let at = area.low + (area.size() - IVec2::new(3, 2)) / 2;
    site.place(Kind::MeetingTable, at, h, 0);
    site.place(Kind::Bench, at - IVec2::Y, h, 0);
    site.place(Kind::Bench, at + IVec2::Y * 2, h, 2);
    let extras = [Kind::VendingMachine, Kind::WaterCooler, Kind::PottedPlant];
    site.line_walls(area, h, &extras, 12);
}
