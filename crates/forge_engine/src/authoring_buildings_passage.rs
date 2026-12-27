//! CPU integration: production room projection and production capsule controller.
use super::{BuildingPartIdentity, BuildingProjection, tests::head};
use crate::{
    PendingPlayerControlCommand, PlayerControlCommand, PlayerControllerPlugin,
    PlayerRuntimeSnapshot,
};
use bevy::{prelude::*, time::TimeUpdateStrategy};
use bevy_rapier3d::prelude::{Collider, NoUserData, RapierPhysicsPlugin, TimestepMode};
use std::time::Duration;

#[test]
fn capsule_enters_and_leaves_rotated_door_but_cannot_cross_adjacent_wall() {
    for yaw in [0.0_f32, 90.0, 180.0, -90.0] {
        for through_door in [true, false] {
            let mut source = head();
            source.corrections.buildings.as_mut().unwrap()[0].yaw_degrees = yaw;
            let original_hash = source.content_hash().unwrap();
            let profile = forge_world::VisualValleyPlayerControllerRecipe
                .build()
                .unwrap();
            let half_height =
                profile.controller.capsule_radius_m + profile.controller.capsule_half_segment_m;
            let rotation = Quat::from_rotation_y(yaw.to_radians());
            let origin = Vec3::new(10.0, 2.0, 20.0);
            let lane = if through_door { 1.5 } else { -1.5 };
            let spawn = origin + rotation * Vec3::new(lane, half_height + 0.02, -5.0);
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, TransformPlugin))
                .insert_resource(Time::<Fixed>::from_hz(60.0))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                    1.0 / 60.0,
                )))
                .insert_resource(TimestepMode::Fixed {
                    dt: 1.0 / 60.0,
                    substeps: 1,
                })
                .add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule())
                .add_plugins(
                    PlayerControllerPlugin::new(profile, spawn)
                        .with_initial_camera_target(spawn + rotation * Vec3::Z)
                        .with_interactive_input(false),
                );
            app.init_resource::<Assets<Mesh>>();
            app.init_resource::<Assets<StandardMaterial>>();
            // Synthetic flat ground at the authored finished-floor level.
            app.world_mut().spawn((
                Collider::cuboid(30.0, 0.1, 30.0),
                Transform::from_translation(origin - Vec3::Y * 0.1),
            ));
            let mut projection = BuildingProjection::default();
            projection.replace(app.world_mut(), &source, false).unwrap();
            for _ in 0..6 {
                app.update();
            }
            assert!(projection.ready(app.world(), original_hash, 1));
            assert!(app.world().resource::<PlayerRuntimeSnapshot>().grounded);
            drive(&mut app, Vec2::Y, 60);
            let state = app.world().resource::<PlayerRuntimeSnapshot>();
            let local = rotation.inverse() * (state.player_position - origin);
            assert!((local.x - lane).abs() < 0.15, "lateral drift: {local:?}");
            assert!(state.grounded, "lost floor at {yaw}: {local:?}");
            if through_door {
                assert!(
                    local.z > -2.0 && local.z < 2.5,
                    "entry failed at {yaw}: {local:?}"
                );
                // Reversing must first brake the forward velocity. Give the
                // return leg 1.5 s; retain the clearance assertion unchanged.
                drive(&mut app, Vec2::NEG_Y, 90);
                let local = rotation.inverse()
                    * (app
                        .world()
                        .resource::<PlayerRuntimeSnapshot>()
                        .player_position
                        - origin);
                assert!(local.z < -4.0, "exit failed at {yaw}: {local:?}");
            } else {
                assert!(
                    local.z < -3.0 && local.z > -4.0,
                    "wall did not block at {yaw}: {local:?}"
                );
            }
            assert_eq!(source.content_hash().unwrap(), original_hash);
            projection.clear(app.world_mut());
        }
    }
}

fn drive(app: &mut App, move_axis: Vec2, ticks: usize) {
    app.world_mut()
        .resource_mut::<PendingPlayerControlCommand>()
        .submit(PlayerControlCommand {
            move_axis,
            ..default()
        })
        .unwrap();
    for _ in 0..ticks {
        let before = app.world().resource::<PlayerRuntimeSnapshot>().fixed_tick;
        app.update();
        assert_eq!(
            app.world().resource::<PlayerRuntimeSnapshot>().fixed_tick,
            before + 1
        );
    }
}

#[test]
fn lowered_lintel_blocks_the_player_and_reports_the_building_part() {
    check_lintel(1.8, 1.8, false);
    check_lintel(1.8, 2.2, true);
}

#[test]
fn same_lintel_distinguishes_two_capsule_heights() {
    check_lintel(1.8, 1.85, true);
    check_lintel(1.9, 1.85, false);
    check_lintel(1.9, 2.2, true);
}

fn check_lintel(height: f32, lintel: f32, pass: bool) {
    let report = measure_passage(height, lintel, Route::Clear);
    assert_eq!(report, measure_passage(height, lintel, Route::Clear));
    println!("height={height} door={lintel} {report:?}");
    if pass {
        assert!(
            report.position.z > -2.0 && report.lintel.is_none(),
            "clearance {lintel}, height {height}, {report:?}"
        );
    } else {
        assert!(
            report.position.z < -3.0 && report.lintel.is_some() && report.first_block.is_some(),
            "clearance {lintel}, height {height}, {report:?}"
        );
    }
}

#[test]
fn both_capsules_climb_three_physical_steps_beyond_the_threshold() {
    for height in [1.8, 1.9] {
        let report = measure_passage(height, 2.2, Route::Stairs);
        assert_eq!(report, measure_passage(height, 2.2, Route::Stairs));
        println!("height={height} {report:?}");
        assert!(
            report.lintel.is_none() && report.position.z > 0.1,
            "blocked at the door or stairs: {report:?}"
        );
        assert!(
            (report.position.y - height * 0.5 - 0.45).abs() < 0.06,
            "landing height: {report:?}"
        );
        assert!(
            report.steps.iter().all(Option::is_some),
            "missing step: {report:?}"
        );
    }
}

#[test]
fn stair_failure_isolates_floor_overlap_and_distance_to_lintel() {
    for height in [1.8, 1.9] {
        for overlap in [false, true] {
            for near in [false, true] {
                for lintel in [2.2, 2.8] {
                    let report =
                        measure_passage_variant(height, lintel, Route::Stairs, overlap, near);
                    assert_eq!(
                        report,
                        measure_passage_variant(height, lintel, Route::Stairs, overlap, near)
                    );
                    println!(
                        "height={height} overlap={overlap} near={near} lintel={lintel} {report:?}"
                    );
                    if !near && !overlap {
                        assert!(
                            report.position.z > 0.1 && report.steps.iter().all(Option::is_some)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn wide_door_reports_an_invisible_blocker_without_blame_on_the_lintel() {
    for height in [1.8, 1.9] {
        let blocked = measure_passage(height, 2.2, Route::Obstructed);
        let clear = measure_passage(height, 2.2, Route::Clear);
        println!("height={height} blocked={blocked:?} clear={clear:?}");
        assert_eq!(blocked, measure_passage(height, 2.2, Route::Obstructed));
        let (contact, _) = blocked.obstacle.unwrap();
        let (stopped, _) = blocked.first_block.unwrap();
        assert!(contact <= stopped && blocked.position.z < -3.0);
        assert!(blocked.lintel.is_none());
        assert!(clear.obstacle.is_none() && clear.lintel.is_none());
        assert!(clear.position.z > -2.0);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Route {
    Clear,
    Stairs,
    Obstructed,
}

#[derive(Debug, PartialEq)]
struct Passage {
    position: Vec3,
    lintel: Option<(u64, Vec3, BuildingPartIdentity)>,
    steps: [Option<Vec3>; 3],
    first_block: Option<(u64, Vec3)>,
    obstacle: Option<(u64, Vec3)>,
    blocked_contacts: Vec<&'static str>,
}

fn measure_passage(height: f32, lintel: f32, route: Route) -> Passage {
    measure_passage_variant(height, lintel, route, false, false)
}

fn measure_passage_variant(
    height: f32,
    lintel: f32,
    route: Route,
    overlap: bool,
    near: bool,
) -> Passage {
    let mut source = head();
    let building = &mut source.corrections.buildings.as_mut().unwrap()[0];
    building.yaw_degrees = 0.0;
    building.dimensions.door_height_m = lintel;
    let original_hash = source.content_hash().unwrap();
    let mut profile = forge_world::VisualValleyPlayerControllerRecipe
        .build()
        .unwrap();
    profile.controller.capsule_half_segment_m = height * 0.5 - profile.controller.capsule_radius_m;
    profile.validate().unwrap();
    let origin = Vec3::new(10.0, 2.0, 20.0);
    let spawn = origin + Vec3::new(1.5, height * 0.5 + 0.02, -5.0);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(TimestepMode::Fixed {
            dt: 1.0 / 60.0,
            substeps: 1,
        })
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule())
        .add_plugins(
            PlayerControllerPlugin::new(profile, spawn)
                .with_initial_camera_target(spawn + Vec3::Z)
                .with_interactive_input(false),
        );
    app.init_resource::<Assets<Mesh>>();
    app.init_resource::<Assets<StandardMaterial>>();
    // The projected room already supplies the floor from z = -3 m onward.
    let ground = if overlap {
        app.world_mut()
            .spawn((
                Collider::cuboid(30.0, 0.1, 30.0),
                Transform::from_translation(origin - Vec3::Y * 0.1),
            ))
            .id()
    } else {
        app.world_mut()
            .spawn((
                Collider::cuboid(30.0, 0.1, 3.0),
                Transform::from_translation(origin + Vec3::new(0.0, -0.1, -6.0)),
            ))
            .id()
    };
    let mut projection = BuildingProjection::default();
    projection.replace(app.world_mut(), &source, false).unwrap();
    // Same visible geometry. Only this fixture adds a collider across the opening.
    let blocker = (route == Route::Obstructed).then(|| {
        app.world_mut()
            .spawn((
                Collider::cuboid(0.7, 1.0, 0.05),
                Transform::from_translation(origin + Vec3::new(1.5, 1.0, -3.0)),
            ))
            .id()
    });
    let stairs = route == Route::Stairs;
    let mut stair_entities = Vec::new();
    if stairs {
        let geometry = if near {
            [(-2.3, -1.5, 0.15), (-1.5, -0.7, 0.30), (-0.7, 2.6, 0.45)]
        } else {
            [(-1.7, -0.9, 0.15), (-0.9, -0.1, 0.30), (-0.1, 2.6, 0.45)]
        };
        for (start, end, rise) in geometry {
            let entity = app
                .world_mut()
                .spawn((
                    Collider::cuboid(0.7, rise * 0.5, (end - start) * 0.5),
                    Transform::from_translation(
                        origin + Vec3::new(1.5, rise * 0.5, f32::midpoint(start, end)),
                    ),
                ))
                .id();
            stair_entities.push(entity);
        }
    }
    let passage = observe_passage(&mut app, origin, height, ground, blocker, &stair_entities);
    assert_eq!(source.content_hash().unwrap(), original_hash);
    projection.clear(app.world_mut());
    passage
}

fn observe_passage(
    app: &mut App,
    origin: Vec3,
    height: f32,
    ground: Entity,
    blocker: Option<Entity>,
    stair_entities: &[Entity],
) -> Passage {
    use bevy_rapier3d::prelude::KinematicCharacterControllerOutput;
    use forge_world::building_layout::PartRole;
    let stairs = !stair_entities.is_empty();
    for _ in 0..6 {
        app.update();
    }
    app.world_mut()
        .resource_mut::<PendingPlayerControlCommand>()
        .submit(PlayerControlCommand {
            move_axis: Vec2::Y,
            ..default()
        })
        .unwrap();
    let mut first_hit = None;
    let mut steps = [None; 3];
    let mut first_block = None;
    let mut obstacle = None;
    let mut blocked_contacts = Vec::new();
    for _ in 0..if stairs { 85 } else { 60 } {
        app.update();
        let world = app.world_mut();
        let state = world.resource::<PlayerRuntimeSnapshot>();
        let local = state.player_position - origin;
        let tick = state.fixed_tick;
        if first_block.is_none()
            && state.desired_translation.z > 0.01
            && state.effective_translation.z < 0.001
        {
            first_block = Some((tick, local));
        }
        if stairs && state.grounded {
            for (index, rise) in [0.15, 0.30, 0.45].into_iter().enumerate() {
                if steps[index].is_none() && (local.y - height * 0.5 - rise).abs() < 0.04 {
                    steps[index] = Some(local);
                }
            }
        }
        if first_hit.is_none()
            || (blocker.is_some() && obstacle.is_none())
            || first_block.is_some_and(|(blocked_tick, _)| blocked_tick == tick)
        {
            let hits: Vec<_> = world
                .query::<&KinematicCharacterControllerOutput>()
                .iter(world)
                .flat_map(|output| output.collisions.iter().map(|hit| hit.entity))
                .collect();
            if first_block.is_some_and(|(blocked_tick, _)| blocked_tick == tick) {
                for &hit in &hits {
                    let kind = if hit == ground {
                        "ground"
                    } else if stair_entities.contains(&hit) {
                        "stair"
                    } else if let Some(part) = world.get::<BuildingPartIdentity>(hit) {
                        match part.role {
                            PartRole::Floor => "room-floor",
                            PartRole::EntranceLintel => "lintel",
                            _ => "room-other",
                        }
                    } else {
                        "other"
                    };
                    if !blocked_contacts.contains(&kind) {
                        blocked_contacts.push(kind);
                    }
                }
                blocked_contacts.sort_unstable();
            }
            if obstacle.is_none() && blocker.is_some_and(|entity| hits.contains(&entity)) {
                obstacle = Some((tick, local));
            }
            first_hit = first_hit.or_else(|| {
                hits.into_iter()
                    .filter_map(|entity| world.get::<BuildingPartIdentity>(entity))
                    .find(|part| part.role == PartRole::EntranceLintel)
                    .map(|part| (tick, local, *part))
            });
        }
    }
    let position = app
        .world()
        .resource::<PlayerRuntimeSnapshot>()
        .player_position
        - origin;
    Passage {
        position,
        lintel: first_hit,
        steps,
        first_block,
        obstacle,
        blocked_contacts,
    }
}
