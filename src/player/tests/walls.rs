//! Walks the real player into walls.

use std::f32::consts::FRAC_PI_4;

use super::{super::RADIUS, *};
use crate::world::{
    collider,
    map::{Ground, HyperMap, SUBTILE_SIZE, TILE_SIZE, Tile},
};

#[test]
fn walls_stop_the_player_who_slides_along_without_catching() {
    // The same line of walls, owned by the tiles on the player's side and by those behind it.
    let border = -2.0 * TILE_SIZE;
    for (row, side, face) in [
        (-2, IVec2::NEG_Y, border + SUBTILE_SIZE),
        (-3, IVec2::Y, border),
    ] {
        let mut map = HyperMap::default();
        for x in -20..20 {
            for y in -10..10 {
                let tile = Tile::flat(Ground::Paving, 0);
                let tile = if y == row { tile.walled(side) } else { tile };
                map.set(IVec2::new(x, y), tile);
            }
        }
        let mut app = empty_app();
        app.world_mut()
            .spawn((RigidBody::Static, collider(&map), Transform::default()));
        app.finish();
        run(&mut app, 64);

        walk(&mut app, 1.0);
        run(&mut app, 64);
        let stopped = position(&mut app);
        let expected = face + RADIUS;
        assert!((stopped.z - expected).abs() < 0.03, "{stopped} {expected}");

        // Half right, into the wall.
        let mut angles = app.world_mut().query::<&mut LookAngles>();
        angles.single_mut(app.world_mut()).unwrap().yaw = -FRAC_PI_4;
        run(&mut app, 32);
        for _ in 0..96 {
            let before = position(&mut app);
            app.update();
            let now = position(&mut app);
            assert!(now.x - before.x > 0.05, "caught at {now}");
            assert!((now.z - expected).abs() < 0.03, "{now} {expected}");
            assert!((now.y - HEIGHT / 2.0).abs() < 0.03, "{now}");
        }
    }
}

#[test]
fn slides_past_the_corners_of_a_room_without_catching() {
    // Rooms on either side, so that both hands of the corner are tried.
    for hand in [1, -1] {
        let mut map = HyperMap::default();
        for x in -20..20 {
            for y in -10..10 {
                map.set(IVec2::new(x, y), Tile::flat(Ground::Paving, 0));
            }
        }
        let (low, high) = if hand > 0 { (2, 5) } else { (-6, -3) };
        for x in low..=high {
            for y in -6..=-3 {
                let mut tile = Tile::flat(Ground::Paving, 0);
                for (edge, side) in [
                    (x == low, IVec2::NEG_X),
                    (x == high, IVec2::X),
                    (y == -6, IVec2::NEG_Y),
                    (y == -3, IVec2::Y),
                ] {
                    if edge {
                        tile = tile.walled(side);
                    }
                }
                map.set(IVec2::new(x, y), tile);
            }
        }
        let mut app = empty_app();
        app.world_mut()
            .spawn((RigidBody::Static, collider(&map), Transform::default()));
        app.finish();
        run(&mut app, 64);

        // Just steep enough to meet the wall at its first corner instead of running into the corner.
        let mut angles = app.world_mut().query::<&mut LookAngles>();
        angles.single_mut(app.world_mut()).unwrap().yaw = -53_f32.to_radians() * hand as f32;
        walk(&mut app, 1.0);
        let expected = -2.0 * TILE_SIZE + RADIUS;
        let mut slid = 0;
        for _ in 0..90 {
            let before = position(&mut app);
            app.update();
            let now = position(&mut app);
            // Alongside the wall, from its first corner to its last.
            if (2.1 * TILE_SIZE..6.0 * TILE_SIZE).contains(&now.x.abs()) {
                slid += 1;
                assert!((now.x - before.x).abs() > 0.05, "caught at {now}");
                assert!((now.z - expected).abs() < 0.03, "{now} {expected}");
            }
        }
        assert!(slid > 40, "{slid}");
    }
}
