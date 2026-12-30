#![cfg(all(not(target_arch = "wasm32"), feature = "physics-rapier"))]
use bevy::{prelude::*, time::TimeUpdateStrategy};
use bevy_rapier3d::prelude::{
    Collider, ColliderDisabled, GravityScale, NoUserData, RapierPhysicsPlugin, RigidBody,
    TimestepMode, Velocity,
};
use forge_core::{AreaId, ContentHash, EntityId, ModuleId, Vec3 as CoreVec3};
use forge_engine::{
    DomainEntityId, PlayerControllerPlugin, PlayerSimulationReady,
    gameplay::{DangerMotionState, FollowStatus, GameplayPlugin, GameplayRuntime},
    navigation::{
        NavigationRuntime, NavigationSet, NavigationStatus, NavigationTileObservation, TileKey,
    },
};
use forge_gameplay::{
    ActorDefinition, ActorRole, GAMEPLAY_SCHEMA, GAMEPLAY_VERSION, GameplayDocument, RulesProfile,
};
use forge_world::VisualValleyPlayerControllerRecipe;
use std::time::{Duration, Instant};

fn id(name: &str) -> EntityId {
    EntityId::deterministic(format!("navigation-product/{name}"))
}

#[derive(Resource, Default)]
struct InvalidationWitness(Option<NavigationTileObservation>);

fn install_invalidation_witness(app: &mut App, affected: TileKey) {
    app.init_resource::<InvalidationWitness>().add_systems(
        FixedUpdate,
        (move |nav: Res<NavigationRuntime>, mut witness: ResMut<InvalidationWitness>| {
            if witness.0.is_none() {
                witness.0 = nav.tiles().into_iter().find(|tile| tile.key == affected);
            }
        })
        .after(NavigationSet::Guard)
        .before(bevy_rapier3d::prelude::PhysicsSet::SyncBackend),
    );
}

fn log_patrol_speed_witness(app: &App, actor: Entity, speed: f32) {
    let motion = app.world().get::<DangerMotionState>(actor).unwrap();
    let fixed_time = app.world().resource::<Time<Fixed>>();
    let output = app
        .world()
        .get::<bevy_rapier3d::prelude::KinematicCharacterControllerOutput>(actor)
        .unwrap();
    let normals: Vec<_> = output
        .collisions
        .iter()
        .filter_map(|hit| hit.hit.details.as_ref().map(|details| details.normal1))
        .collect();
    eprintln!(
        "speed witness: speed={speed}, delta={}, timestep={}, pose={:?}, requested={:?}, effective={:?}, output_desired={:?}, grounded={}, collisions={}, normals={normals:?}",
        fixed_time.delta_secs(),
        fixed_time.timestep().as_secs_f32(),
        app.world().get::<Transform>(actor).unwrap().translation,
        motion.requested_translation,
        motion.effective_translation,
        output.desired_translation,
        motion.grounded,
        motion.collision_count,
    );
}

#[test]
fn changing_source_while_a_real_job_is_in_flight_rejects_its_old_result() {
    let (mut app, door, _npc) = app();
    let affected = TileKey { x: 0, z: -1 };
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .tiles()
            .iter()
            .any(|tile| tile.key == affected && tile.status == NavigationStatus::Generating)
    });
    let (previous, rejected_before) = {
        let nav = app.world().resource::<NavigationRuntime>();
        let previous = nav
            .tiles()
            .into_iter()
            .find(|tile| tile.key == affected)
            .unwrap();
        eprintln!(
            "inflight before mutation: rejected={}, active={}, pending={}, affected={:?}, tiles={:?}",
            nav.rejected_stale_results(),
            nav.active_jobs(),
            nav.pending_jobs(),
            nav.tiles().into_iter().find(|tile| tile.key == affected),
            nav.tiles(),
        );
        (previous, nav.rejected_stale_results())
    };
    install_invalidation_witness(&mut app, affected);
    let mutation_started = Instant::now();
    app.world_mut().entity_mut(door).insert(ColliderDisabled);
    app.update();
    let withdrawn = app
        .world()
        .resource::<InvalidationWitness>()
        .0
        .as_ref()
        .unwrap();
    assert_eq!(withdrawn.status, NavigationStatus::Stale);
    assert_eq!(withdrawn.token, previous.token);
    assert_eq!(withdrawn.revision, previous.revision);
    assert_eq!(withdrawn.source_hash, previous.source_hash);
    assert_eq!(withdrawn.retained_bytes, 0);
    eprintln!("inflight immediate withdrawal: {withdrawn:?}");
    let mut replacement = None;
    step_until(
        &mut app,
        Duration::from_secs(30).saturating_sub(mutation_started.elapsed()),
        |app| {
            let nav = app.world().resource::<NavigationRuntime>();
            let Some(tile) = nav.tiles().into_iter().find(|tile| tile.key == affected) else {
                return false;
            };
            if replacement.is_none()
                && tile.token > previous.token
                && tile.revision > previous.revision
                && tile.source_hash != previous.source_hash
            {
                eprintln!("inflight replacement receipt: {tile:?}");
                replacement = Some(tile.clone());
            }
            replacement.as_ref().is_some_and(|receipt| {
                tile.token == receipt.token
                    && tile.revision == receipt.revision
                    && tile.source_hash == receipt.source_hash
                    && tile.status == NavigationStatus::Ready
                    && tile.polygons > 0
                    && nav.rejected_stale_results() > rejected_before
            })
        },
    );
    let nav = app.world().resource::<NavigationRuntime>();
    eprintln!(
        "inflight after mutation: rejected={}, active={}, pending={}, affected={:?}, tiles={:?}",
        nav.rejected_stale_results(),
        nav.active_jobs(),
        nav.pending_jobs(),
        nav.tiles().into_iter().find(|tile| tile.key == affected),
        nav.tiles(),
    );
    assert!(
        nav.tiles()
            .iter()
            .any(|tile| tile.key == affected && tile.revision >= 2)
    );
    let current = nav
        .tiles()
        .into_iter()
        .find(|tile| tile.key == affected)
        .unwrap();
    let replacement = replacement.unwrap();
    assert_eq!(current.token, replacement.token);
    assert_eq!(current.revision, replacement.revision);
    assert_eq!(current.source_hash, replacement.source_hash);
    assert_eq!(current.status, NavigationStatus::Ready);
    assert!(nav.rejected_stale_results() > rejected_before);
}

#[test]
fn disconnected_destination_never_falls_back_to_a_straight_kcc_command() {
    let (mut app, door, npc) = app();
    app.world_mut()
        .entity_mut(door)
        .insert(Collider::cuboid(0.2, 2.0, 40.0));
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .iter()
            .any(|actor| actor.actor == npc && actor.status == NavigationStatus::NoPath)
    });
    let actor = entity(&mut app, npc);
    let before = app.world().get::<Transform>(actor).unwrap().translation;
    for _ in 0..180 {
        app.update();
    }
    let after = app.world().get::<Transform>(actor).unwrap().translation;
    assert!((after - before).with_y(0.0).length() < 0.01);
    let observation = app
        .world()
        .resource::<NavigationRuntime>()
        .actors()
        .into_iter()
        .find(|actor| actor.actor == npc)
        .unwrap();
    assert_eq!(observation.status, NavigationStatus::NoPath);
    assert_eq!(observation.provider_state.as_deref(), Some("NoPath"));
    let diagnostic = observation.route_diagnostic.as_ref().unwrap();
    assert!(diagnostic.start_sample.is_some() && diagnostic.goal_sample.is_some());
    assert!(diagnostic.start_error.is_none() && diagnostic.goal_error.is_none());
    assert_eq!(
        diagnostic.path_error.as_deref(),
        Some("No path was found between the start and end points.")
    );
    assert!(diagnostic.path_steps.is_none());
    assert_eq!(diagnostic.animation_links, 0);
    assert!(Vec3::from_array(observation.desired_velocity).length() < f32::EPSILON);
    assert!(observation.grounded && observation.collision_count > 0);
}

#[test]
fn moving_dynamic_body_keeps_static_tile_receipts_current() {
    let (mut app, _door, _npc) = app();
    let moving = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::ball(0.5),
            GravityScale(0.0),
            Velocity::linear(Vec3::X),
            Transform::from_xyz(8.0, 1.0, 15.0),
        ))
        .id();
    step_until(&mut app, Duration::from_secs(30), |app| {
        let nav = app.world().resource::<NavigationRuntime>();
        !nav.tiles().is_empty()
            && nav.active_jobs() == 0
            && nav.pending_jobs() == 0
            && nav.tiles().iter().all(|tile| {
                matches!(
                    tile.status,
                    NavigationStatus::Ready | NavigationStatus::EmptySource
                )
            })
    });
    let before = app.world().resource::<NavigationRuntime>().tiles();
    let body_before = app.world().get::<Transform>(moving).unwrap().translation;
    for _ in 0..30 {
        app.update();
    }
    let body_after = app.world().get::<Transform>(moving).unwrap().translation;
    assert!(body_after.x - body_before.x > 0.4);
    let after = app.world().resource::<NavigationRuntime>().tiles();
    for old in &before {
        if let Some(tile) = after.iter().find(|tile| tile.key == old.key) {
            assert_eq!(
                tile.token, old.token,
                "moving dynamics must not rebuild a static raster"
            );
            assert_eq!(tile.source_hash, old.source_hash);
        }
    }
}
fn actor(
    name: &str,
    role: ActorRole,
    position: CoreVec3,
    patrol: Vec<CoreVec3>,
) -> ActorDefinition {
    ActorDefinition {
        id: id(name),
        name: name.into(),
        role,
        position,
        max_vitality: 100,
        protection: 0,
        inventory_capacity: 8,
        dialogue: None,
        patrol,
        flees_danger: false,
    }
}
fn app() -> (App, Entity, EntityId) {
    app_with_group(false)
}

fn app_with_group(group: bool) -> (App, Entity, EntityId) {
    app_with_terrain(group, None)
}

fn navigation_document(group: bool) -> GameplayDocument {
    let mut document = GameplayDocument {
        narrative: None,
        factions: None,
        simulation: None,
        scripting: None,
        cinematics: None,
        audio: None,
        creator: None,
        schema: GAMEPLAY_SCHEMA.into(),
        version: GAMEPLAY_VERSION,
        module_id: ModuleId::deterministic("navigation-product/module"),
        area_id: AreaId::deterministic("navigation-product/area"),
        profile: RulesProfile {
            id: "navigation-product".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 20,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 512,
            max_events_per_tick: 128,
            environment: None,
        },
        player: id("player"),
        actors: vec![
            actor(
                "player",
                ActorRole::Player,
                CoreVec3::new(-10.0, 0.95, -12.0),
                vec![],
            ),
            actor(
                "patrol",
                ActorRole::Friendly,
                CoreVec3::new(-8.0, 0.95, -6.0),
                vec![CoreVec3::new(42.0, 0.95, -6.0)],
            ),
        ],
        items: vec![],
        objects: vec![],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    };
    if group {
        for (name, x) in [("patrol-second", -13.0), ("patrol-third", -18.0)] {
            document.actors.push(actor(
                name,
                ActorRole::Friendly,
                CoreVec3::new(x, 0.95, -6.0),
                vec![CoreVec3::new(42.0, 0.95, -6.0)],
            ));
        }
    }
    document
}

fn app_with_terrain(
    group: bool,
    terrain: Option<forge_project::TerrainDocument>,
) -> (App, Entity, EntityId) {
    app_with_document(navigation_document(group), terrain)
}

fn app_with_document(
    document: GameplayDocument,
    terrain: Option<forge_project::TerrainDocument>,
) -> (App, Entity, EntityId) {
    let npc = id("patrol");
    let spawn = document.actor(document.player).unwrap().position;
    let player_spawn = Vec3::new(spawn.x, spawn.y, spawn.z);
    let runtime =
        GameplayRuntime::new(document, ContentHash::from_bytes([0x97; 32]), None, false).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(TransformPlugin)
        .register_required_components::<Mesh3d, Visibility>()
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(TimestepMode::Fixed {
            dt: 1.0 / 60.0,
            substeps: 1,
        });
    let has_terrain = terrain.is_some();
    if let Some(terrain) = terrain {
        app.init_resource::<forge_engine::TerrainRuntimeBindings>();
        app.add_plugins(forge_engine::TerrainPhysicsPlugin::new(terrain));
    } else {
        app.add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule());
    }
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_plugins(
            PlayerControllerPlugin::new(
                VisualValleyPlayerControllerRecipe.build().unwrap(),
                player_spawn,
            )
            .with_interactive_input(false),
        )
        .insert_resource(runtime)
        .insert_resource(PlayerSimulationReady(true))
        .add_plugins(GameplayPlugin);
    if !has_terrain {
        app.world_mut().spawn((
            RigidBody::Fixed,
            Collider::cuboid(70.0, 0.1, 30.0),
            Transform::from_xyz(10.0, -0.1, -6.0),
        ));
    }
    let door = app
        .world_mut()
        .spawn((
            RigidBody::Fixed,
            Collider::cuboid(0.2, 2.0, 4.0),
            Transform::from_xyz(0.0, 2.0, -6.0),
        ))
        .id();
    app.world_mut()
        .resource_mut::<GameplayRuntime>()
        .set_enabled(true);
    (app, door, npc)
}
fn entity(app: &mut App, id: EntityId) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &DomainEntityId)>()
        .iter(world)
        .find_map(|(entity, domain)| (domain.0 == id).then_some(entity))
        .unwrap()
}

#[test]
fn removed_authored_actor_releases_its_routes_and_tile_demand() {
    let (mut app, _door, npc) = app();
    step_until(&mut app, Duration::from_secs(30), |app| {
        !app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .is_empty()
    });
    let projected = entity(&mut app, npc);
    let mut document = app
        .world()
        .resource::<GameplayRuntime>()
        .session()
        .document()
        .clone();
    document.actors.retain(|actor| actor.id != npc);
    let mut replacement =
        GameplayRuntime::new(document, ContentHash::from_bytes([0x98; 32]), None, false).unwrap();
    replacement.set_enabled(true);
    app.insert_resource(replacement);
    app.world_mut().despawn(projected);
    app.update();
    let navigation = app.world().resource::<NavigationRuntime>();
    assert!(navigation.actors().is_empty());
    assert!(navigation.tiles().is_empty());
    assert_eq!(navigation.pending_jobs(), 0);
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world().resource::<NavigationRuntime>().active_jobs() == 0
    });
}
fn step_until(app: &mut App, timeout: Duration, mut done: impl FnMut(&mut App) -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        app.update();
        std::thread::yield_now();
        if done(app) {
            return;
        }
    }
    panic!(
        "navigation condition timed out: tiles={:?}, actors={:?}",
        app.world().resource::<NavigationRuntime>().tiles(),
        app.world().resource::<NavigationRuntime>().actors()
    );
}

// The heat fixtures run real asynchronous navmesh jobs. ManualDuration advances
// 1/60 s per app.update, so a tight pump would consume the actor's 100 heat ticks
// while only milliseconds pass for the worker. Keep every production fixed-step
// system active, but do not simulate faster than the authored 60 Hz frame cadence.
fn step_until_paced(app: &mut App, timeout: Duration, mut done: impl FnMut(&mut App) -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let frame_started = Instant::now();
        app.update();
        std::thread::yield_now();
        if done(app) {
            return;
        }
        std::thread::sleep(
            app.world()
                .resource::<Time<Fixed>>()
                .timestep()
                .saturating_sub(frame_started.elapsed()),
        );
    }
    panic!(
        "navigation condition timed out: tiles={:?}, actors={:?}",
        app.world().resource::<NavigationRuntime>().tiles(),
        app.world().resource::<NavigationRuntime>().actors()
    );
}

#[test]
fn authored_patrol_uses_real_kcc_ground_detour_and_connected_tile_seams() {
    let (mut app, _door, npc) = app();
    let mut seen_ground = false;
    let mut detour = 0.0_f32;
    let mut maximum_speed = 0.0_f32;
    let mut maximum_requested_horizontal_speed = 0.0_f32;
    let mut maximum_requested_speed = 0.0_f32;
    let mut current_mobile_feedback_count = 0;
    let mut pending_feedback_count = 0;
    step_until(&mut app, Duration::from_secs(30), |app| {
        let actor = entity(app, npc);
        let motion = app.world().get::<DangerMotionState>(actor).unwrap();
        seen_ground |= motion.grounded && motion.collision_count > 0;
        let fixed_time = app.world().resource::<Time<Fixed>>();
        let dt = fixed_time.timestep().as_secs_f32();
        if let Some(requested) = motion.requested_translation {
            let requested_horizontal_speed = requested.with_y(0.0).length() / dt;
            assert!(
                requested_horizontal_speed <= 2.001,
                "horizontal command exceeds the 2 m/s profile: requested={requested:?}, dt={dt}"
            );
            if motion.feedback_current {
                let requested_speed = requested.length() / dt;
                let speed = motion.effective_translation.with_y(0.0).length() / dt;
                // Gravity is part of the 3D request. Rapier projects it onto the contact
                // tangent, so resolved XZ can exceed the horizontal command without
                // exceeding the length of the physical request (plus numerical error).
                assert!(
                    speed <= requested_speed + 0.001,
                    "resolved XZ exceeds the same-step 3D request: actual={speed}, requested_3d={requested_speed}, requested={requested:?}, effective={:?}, dt={dt}",
                    motion.effective_translation,
                );
                if speed > maximum_speed && speed > 2.001 {
                    log_patrol_speed_witness(app, actor, speed);
                }
                maximum_speed = maximum_speed.max(speed);
                maximum_requested_speed = maximum_requested_speed.max(requested_speed);
                if requested_horizontal_speed > 1.9 && speed > 1.9 {
                    current_mobile_feedback_count += 1;
                }
            } else {
                assert_eq!(motion.effective_translation, Vec3::ZERO);
                assert!(!motion.grounded);
                assert_eq!(motion.collision_count, 0);
                if pending_feedback_count == 0 {
                    eprintln!(
                        "initial pending KCC feedback: requested={requested:?}, pose={:?}, effective={:?}, grounded={}, collisions={}",
                        app.world().get::<Transform>(actor).unwrap().translation,
                        motion.effective_translation,
                        motion.grounded,
                        motion.collision_count,
                    );
                }
                pending_feedback_count += 1;
            }
            maximum_requested_horizontal_speed =
                maximum_requested_horizontal_speed.max(requested_horizontal_speed);
        }
        let transform = app.world().get::<Transform>(actor).unwrap();
        detour = detour.max((transform.translation.z + 6.0).abs());
        transform.translation.distance(Vec3::new(42.0, 0.95, -6.0)) < 0.4
    });
    assert!(
        seen_ground,
        "initial and ongoing ground support must be real KCC contact"
    );
    assert!(detour > 3.5, "planner must route around the installed wall");
    assert!(maximum_requested_horizontal_speed > 1.9);
    assert!(current_mobile_feedback_count > 0);
    eprintln!(
        "patrol speed maxima: requested_xz={maximum_requested_horizontal_speed}, current_requested_3d={maximum_requested_speed}, current_resolved_xz={maximum_speed}, current_mobile_feedback_count={current_mobile_feedback_count}, pending_feedback_count={pending_feedback_count}"
    );
    let runtime = app.world().resource::<NavigationRuntime>();
    assert!(
        runtime
            .tiles()
            .iter()
            .filter(|tile| tile.status == NavigationStatus::Ready)
            .count()
            >= 3
    );
    assert!(runtime.active_jobs() <= 2 && runtime.pending_jobs() <= 8);
}

#[test]
fn exact_curved_rapier_obstacle_blocks_navigation_without_a_walkable_tessellation() {
    let (mut app, obstacle, npc) = app();
    app.world_mut()
        .entity_mut(obstacle)
        .insert(Collider::cylinder(2.0, 4.0));
    let mut detour = 0.0_f32;
    let mut minimum_distance = f32::INFINITY;
    step_until(&mut app, Duration::from_secs(30), |app| {
        let actor = entity(app, npc);
        let center = app.world().get::<Transform>(actor).unwrap().translation;
        detour = detour.max((center.z + 6.0).abs());
        minimum_distance = minimum_distance.min(Vec2::new(center.x, center.z + 6.0).length());
        center.distance(Vec3::new(42.0, 0.95, -6.0)) < 0.4
    });
    assert!(detour > 4.3);
    assert!(minimum_distance > 4.34);
    assert!(
        app.world()
            .get::<Collider>(obstacle)
            .unwrap()
            .raw
            .as_cylinder()
            .is_some(),
        "KCC must keep the exact installed cylinder"
    );
}

#[test]
fn generation_profile_matches_the_current_projected_capsule_and_kcc() {
    use bevy_rapier3d::control::{CharacterLength, KinematicCharacterController};
    let (mut app, _door, npc) = app();
    app.update();
    let actor = entity(&mut app, npc);
    let profile = app.world().resource::<NavigationRuntime>().profile();
    let collider = app.world().get::<Collider>(actor).unwrap();
    let capsule = collider.raw.as_capsule().unwrap();
    let height = capsule.segment.a.distance(capsule.segment.b) + 2.0 * capsule.radius;
    assert!((height - profile.height_m).abs() < 1.0e-5);
    assert!((capsule.radius - profile.radius_m).abs() < 1.0e-5);
    let controller = app
        .world()
        .get::<KinematicCharacterController>(actor)
        .unwrap();
    let CharacterLength::Absolute(step) = controller.autostep.unwrap().max_height else {
        panic!("expected absolute step height");
    };
    let Some(CharacterLength::Absolute(snap)) = controller.snap_to_ground else {
        panic!("expected absolute ground snap");
    };
    assert!((step - profile.step_m).abs() < f32::EPSILON);
    assert!((snap - profile.snap_m).abs() < f32::EPSILON);
    assert!((controller.max_slope_climb_angle - profile.max_slope_radians).abs() < f32::EPSILON);
}

#[test]
fn zone_profiles_configure_both_navigation_and_real_npc_capsule() {
    use bevy_rapier3d::control::{CharacterLength, KinematicCharacterController};
    use forge_gameplay::NpcNavigationProfile;
    for (radius, height, step, slope) in [(0.25, 1.5, 0.3, 35.0_f32), (0.55, 2.2, 0.5, 40.0_f32)] {
        let (mut app, _, npc) = app();
        let mut document = app
            .world()
            .resource::<GameplayRuntime>()
            .session()
            .document()
            .clone();
        let mut simulation = document.simulation.clone().unwrap_or_default();
        simulation.navigation_profile = Some(NpcNavigationProfile {
            version: 1,
            radius_m: radius,
            height_m: height,
            speed_mps: 1.5,
            step_m: step,
            snap_m: 0.1,
            max_slope_radians: slope.to_radians(),
        });
        document = document
            .with_simulation_definition(Some(simulation))
            .unwrap();
        let json = serde_json::to_string(&document).unwrap();
        assert_eq!(
            serde_json::from_str::<GameplayDocument>(&json).unwrap(),
            document
        );
        let mut invalid = document.simulation.clone().unwrap();
        invalid.navigation_profile.as_mut().unwrap().height_m = radius;
        assert!(document.with_simulation_definition(Some(invalid)).is_err());
        let mut runtime =
            GameplayRuntime::new(document, ContentHash::from_bytes([0x42; 32]), None, false)
                .unwrap();
        runtime.set_enabled(true);
        app.insert_resource(runtime);
        app.update();
        let actor = entity(&mut app, npc);
        let profile = app.world().resource::<NavigationRuntime>().profile();
        let mut inspection = NavigationRuntime::default();
        inspection.set_inspection_profile(profile).unwrap();
        assert_eq!(inspection.profile(), profile);
        let mut invalid_profile = profile;
        invalid_profile.radius_m = f32::NAN;
        assert!(inspection.set_inspection_profile(invalid_profile).is_err());
        assert_eq!(inspection.profile(), profile);
        assert_eq!(
            (profile.radius_m, profile.height_m, profile.step_m),
            (radius, height, step)
        );
        let collider = app.world().get::<Collider>(actor).unwrap();
        let capsule = collider.raw.as_capsule().unwrap();
        assert!((capsule.radius - radius).abs() < 1e-5);
        assert!(
            (capsule.segment.a.distance(capsule.segment.b) + 2.0 * capsule.radius - height).abs()
                < 1e-5
        );
        let controller = app
            .world()
            .get::<KinematicCharacterController>(actor)
            .unwrap();
        assert!(
            matches!(controller.autostep.unwrap().max_height, CharacterLength::Absolute(value) if value.to_bits() == step.to_bits())
        );
        assert_eq!(
            controller.max_slope_climb_angle.to_bits(),
            slope.to_radians().to_bits()
        );
    }
}

#[test]
fn zone_profiles_choose_the_same_low_passage_by_actual_clearance() {
    use forge_gameplay::NpcNavigationProfile;
    for (height, passes) in [(1.5_f32, true), (1.9_f32, false)] {
        let (mut app, door, npc) = app();
        let mut document = app
            .world()
            .resource::<GameplayRuntime>()
            .session()
            .document()
            .clone();
        let mut simulation = document.simulation.clone().unwrap_or_default();
        simulation.navigation_profile = Some(NpcNavigationProfile {
            version: 1,
            radius_m: 0.35,
            height_m: height,
            speed_mps: 2.0,
            step_m: 0.4,
            snap_m: 0.1,
            max_slope_radians: 45.0_f32.to_radians(),
        });
        let definition = document
            .actors
            .iter_mut()
            .find(|actor| actor.id == npc)
            .unwrap();
        definition.position.y = height * 0.5;
        for point in &mut definition.patrol {
            point.y = height * 0.5;
        }
        document = document
            .with_simulation_definition(Some(simulation))
            .unwrap();
        let mut runtime =
            GameplayRuntime::new(document, ContentHash::from_bytes([0x43; 32]), None, false)
                .unwrap();
        runtime.set_enabled(true);
        app.insert_resource(runtime);
        app.world_mut().entity_mut(door).insert(ColliderDisabled);
        app.world_mut().spawn((
            RigidBody::Fixed,
            Collider::compound(vec![
                (
                    Vec3::new(0.0, 0.0, -20.4),
                    Quat::IDENTITY,
                    Collider::cuboid(0.2, 2.0, 19.6),
                ),
                (
                    Vec3::new(0.0, 0.0, 20.4),
                    Quat::IDENTITY,
                    Collider::cuboid(0.2, 2.0, 19.6),
                ),
            ]),
            Transform::from_xyz(0.0, 2.0, -6.0),
        ));
        app.world_mut().spawn((
            RigidBody::Fixed,
            Collider::cuboid(0.2, 1.125, 0.8),
            Transform::from_xyz(0.0, 2.875, -6.0),
        ));
        step_until(&mut app, Duration::from_secs(30), |app| {
            if passes {
                let projected = entity(app, npc);
                app.world()
                    .get::<Transform>(projected)
                    .unwrap()
                    .translation
                    .x
                    > 1.0
            } else {
                app.world()
                    .resource::<NavigationRuntime>()
                    .actors()
                    .iter()
                    .any(|actor| actor.actor == npc && actor.status == NavigationStatus::NoPath)
            }
        });
        let projected = entity(&mut app, npc);
        let x = app
            .world()
            .get::<Transform>(projected)
            .unwrap()
            .translation
            .x;
        assert!(
            if passes { x > 1.0 } else { x < -1.0 },
            "height={height}, x={x}"
        );
    }
}

#[test]
fn invalid_policy_cost_does_not_mutate_accepted_policy() {
    use forge_engine::navigation::NavigationPolicy;
    let mut policy = NavigationPolicy::default();
    let source = "ab".repeat(32);
    policy
        .replace(
            source.clone(),
            vec![],
            std::collections::BTreeMap::from([(2, 3.0)]),
        )
        .unwrap();
    let before = policy.revision();
    assert!(
        policy
            .replace(
                "cd".repeat(32),
                vec![],
                std::collections::BTreeMap::from([(2, f32::NAN)])
            )
            .is_err()
    );
    assert_eq!(policy.source_hash(), source);
    assert_eq!(policy.revision(), before);
}

#[test]
fn room_door_and_low_overhead_clearance_use_the_current_190cm_kcc_profile() {
    let (mut app, door, npc) = app();
    app.world_mut()
        .entity_mut(door)
        .insert(Collider::cuboid(0.2, 2.0, 0.8));
    app.world_mut().spawn((
        RigidBody::Fixed,
        Collider::compound(vec![
            (
                Vec3::new(0.0, 0.0, -20.4),
                Quat::IDENTITY,
                Collider::cuboid(0.2, 2.0, 19.6),
            ),
            (
                Vec3::new(0.0, 0.0, 20.4),
                Quat::IDENTITY,
                Collider::cuboid(0.2, 2.0, 19.6),
            ),
        ]),
        Transform::from_xyz(0.0, 2.0, -6.0),
    ));
    let ceiling = app
        .world_mut()
        .spawn((
            RigidBody::Fixed,
            Collider::cuboid(0.2, 1.125, 0.8),
            Transform::from_xyz(0.0, 2.875, -6.0),
        ))
        .id();
    let no_path = |app: &mut App| {
        app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .iter()
            .any(|actor| actor.actor == npc && actor.status == NavigationStatus::NoPath)
    };
    step_until(&mut app, Duration::from_secs(30), no_path);
    app.world_mut().entity_mut(door).insert(ColliderDisabled);
    // Opening the door cannot make a 1.75 m overhead passage fit this NPC.
    step_until(&mut app, Duration::from_secs(30), |app| {
        let nav = app.world().resource::<NavigationRuntime>();
        nav.active_jobs() == 0
            && nav.pending_jobs() == 0
            && nav.tiles().iter().all(|tile| {
                matches!(
                    tile.status,
                    NavigationStatus::Ready | NavigationStatus::EmptySource
                )
            })
            && no_path(app)
    });
    for _ in 0..60 {
        app.update();
    }
    let actor = entity(&mut app, npc);
    assert!(app.world().get::<Transform>(actor).unwrap().translation.x < -7.5);
    app.world_mut().entity_mut(ceiling).insert((
        Collider::cuboid(0.2, 0.9, 0.8),
        Transform::from_xyz(0.0, 3.1, -6.0),
    ));
    step_until(&mut app, Duration::from_secs(30), |app| {
        let actor = entity(app, npc);
        app.world()
            .get::<Transform>(actor)
            .unwrap()
            .translation
            .distance(Vec3::new(42.0, 0.95, -6.0))
            < 0.4
    });
    let observation = app
        .world()
        .resource::<NavigationRuntime>()
        .actors()
        .into_iter()
        .find(|actor| actor.actor == npc)
        .unwrap();
    assert!(observation.grounded && observation.collision_count > 0);
    assert!(
        (app.world()
            .resource::<NavigationRuntime>()
            .profile()
            .height_m
            - 1.9)
            .abs()
            < f32::EPSILON
    );
}

#[test]
fn three_patrols_wait_at_a_closed_door_and_resume_after_reopening() {
    let (mut app, door, _) = app_with_group(true);
    let ids = [id("patrol"), id("patrol-second"), id("patrol-third")];
    app.world_mut()
        .entity_mut(door)
        .insert(Collider::cuboid(0.2, 2.0, 0.8));
    app.world_mut().spawn((
        RigidBody::Fixed,
        Collider::compound(vec![
            (
                Vec3::new(0.0, 0.0, -20.4),
                Quat::IDENTITY,
                Collider::cuboid(0.2, 2.0, 19.6),
            ),
            (
                Vec3::new(0.0, 0.0, 20.4),
                Quat::IDENTITY,
                Collider::cuboid(0.2, 2.0, 19.6),
            ),
        ]),
        Transform::from_xyz(0.0, 2.0, -6.0),
    ));
    step_until(&mut app, Duration::from_secs(30), |app| {
        let observations = app.world().resource::<NavigationRuntime>().actors();
        ids.iter().all(|id| {
            observations
                .iter()
                .any(|actor| actor.actor == *id && actor.status == NavigationStatus::NoPath)
        })
    });
    app.world_mut().entity_mut(door).insert(ColliderDisabled);
    let positions = |app: &mut App| {
        ids.map(|id| {
            let actor = entity(app, id);
            app.world().get::<Transform>(actor).unwrap().translation
        })
    };
    let mut steps = 0;
    step_until(&mut app, Duration::from_secs(30), |app| {
        steps += 1;
        let poses = positions(app);
        for pose in poses {
            if pose.x.abs() < 0.7 {
                assert!((pose.z + 6.0).abs() < 0.8, "actor crossed wall: {pose:?}");
            }
        }
        poses.iter().any(|pose| pose.x > 1.0)
    });
    let first = positions(&mut app);
    assert_eq!(first.iter().filter(|pose| pose.x > 1.0).count(), 1);
    app.world_mut()
        .entity_mut(door)
        .remove::<ColliderDisabled>();
    for _ in 0..60 {
        app.update();
        let poses = positions(&mut app);
        for (index, pose) in poses.iter().enumerate() {
            if first[index].x <= 1.0 {
                assert!(pose.x < 0.0, "waiting actor crossed closed door: {pose:?}");
            }
        }
        let nav = app.world().resource::<NavigationRuntime>();
        assert!(nav.active_jobs() <= 2 && nav.pending_jobs() <= 8);
    }
    app.world_mut().entity_mut(door).insert(ColliderDisabled);
    step_until(&mut app, Duration::from_secs(30), |app| {
        steps += 1;
        let poses = positions(app);
        for pose in poses {
            if pose.x.abs() < 0.7 {
                assert!((pose.z + 6.0).abs() < 0.8, "actor crossed wall: {pose:?}");
            }
        }
        poses.iter().all(|pose| pose.x > 1.0)
    });
    eprintln!("three patrols crossed after reopening, movement steps={steps}");
}

#[test]
fn changing_installed_door_state_invalidates_only_affected_tiles() {
    let (mut app, door, _npc) = app();
    step_until(&mut app, Duration::from_secs(30), |app| {
        let nav = app.world().resource::<NavigationRuntime>();
        !nav.tiles().is_empty()
            && nav.active_jobs() == 0
            && nav.pending_jobs() == 0
            && nav.tiles().iter().all(|tile| {
                matches!(
                    tile.status,
                    NavigationStatus::Ready | NavigationStatus::EmptySource
                )
            })
    });
    let before = app.world().resource::<NavigationRuntime>().tiles();
    app.world_mut().entity_mut(door).insert(ColliderDisabled);
    app.update();
    let after = app.world().resource::<NavigationRuntime>().tiles();
    assert!(
        after.iter().any(|tile| matches!(
            tile.status,
            NavigationStatus::WaitingForSource
                | NavigationStatus::Stale
                | NavigationStatus::Queued
                | NavigationStatus::Generating
        )),
        "changed source must withdraw its live old route"
    );
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .tiles()
            .iter()
            .all(|tile| {
                matches!(
                    tile.status,
                    NavigationStatus::Ready | NavigationStatus::EmptySource
                )
            })
    });
    let restored = app.world().resource::<NavigationRuntime>().tiles();
    assert!(restored.iter().any(|tile| {
        before
            .iter()
            .any(|old| tile.key == old.key && tile.source_hash != old.source_hash)
    }));
    assert!(
        restored
            .iter()
            .any(|tile| before.iter().any(|old| tile.key == old.key
                && tile.source_hash == old.source_hash
                && tile.token == old.token)),
        "unaffected tile receipts must remain unchanged"
    );
}

#[test]
fn moving_a_fixed_obstacle_rebuilds_both_positions_and_restores_the_original_tiles() {
    let (mut app, obstacle, _npc) = app();
    app.world_mut()
        .get_mut::<Transform>(obstacle)
        .unwrap()
        .translation
        .x = 10.0;
    let old_key = TileKey { x: 0, z: -1 };
    let new_key = TileKey { x: 1, z: -1 };
    let settled = |app: &mut App| {
        let nav = app.world().resource::<NavigationRuntime>();
        let tiles = nav.tiles();
        nav.active_jobs() == 0
            && nav.pending_jobs() == 0
            && [old_key, new_key].into_iter().all(|key| {
                tiles
                    .iter()
                    .any(|tile| tile.key == key && tile.status == NavigationStatus::Ready)
            })
    };
    step_until(&mut app, Duration::from_secs(30), settled);
    let before = app.world().resource::<NavigationRuntime>().tiles();
    let original = *app.world().get::<Transform>(obstacle).unwrap();

    app.world_mut()
        .get_mut::<Transform>(obstacle)
        .unwrap()
        .translation
        .x = 40.0;
    app.update();
    step_until(&mut app, Duration::from_secs(30), |app| {
        settled(app)
            && [old_key, new_key].into_iter().all(|key| {
                let tiles = app.world().resource::<NavigationRuntime>().tiles();
                let previous = before.iter().find(|tile| tile.key == key).unwrap();
                tiles
                    .iter()
                    .any(|tile| tile.key == key && tile.revision > previous.revision)
            })
    });
    let moved = app.world().resource::<NavigationRuntime>().tiles();
    for key in [old_key, new_key] {
        let previous = before.iter().find(|tile| tile.key == key).unwrap();
        let current = moved.iter().find(|tile| tile.key == key).unwrap();
        assert_ne!(current.source_hash, previous.source_hash);
        assert!(current.revision > previous.revision);
    }

    app.world_mut().entity_mut(obstacle).insert(original);
    app.update();
    step_until(&mut app, Duration::from_secs(30), |app| {
        settled(app)
            && [old_key, new_key].into_iter().all(|key| {
                let tiles = app.world().resource::<NavigationRuntime>().tiles();
                let previous = moved.iter().find(|tile| tile.key == key).unwrap();
                tiles
                    .iter()
                    .any(|tile| tile.key == key && tile.revision > previous.revision)
            })
    });
    let restored = app.world().resource::<NavigationRuntime>().tiles();
    for key in [old_key, new_key] {
        let previous = before.iter().find(|tile| tile.key == key).unwrap();
        let current = restored.iter().find(|tile| tile.key == key).unwrap();
        assert_eq!(current.source_hash, previous.source_hash);
        assert!(current.revision > moved.iter().find(|tile| tile.key == key).unwrap().revision);
    }
    assert!(before.iter().any(|previous| {
        previous.key != old_key
            && previous.key != new_key
            && moved
                .iter()
                .any(|tile| tile.key == previous.key && tile.token == previous.token)
            && restored.iter().any(|tile| {
                tile.key == previous.key
                    && tile.token == previous.token
                    && tile.source_hash == previous.source_hash
            })
    }));
}

#[test]
fn living_idle_actor_prewarms_then_physically_escapes_an_authored_heat_danger() {
    let (mut app, npc, fire) = heat_escape_fixture(false, false);
    let projected = entity(&mut app, npc);
    let before = app.world().get::<Transform>(projected).unwrap().translation;
    let mut saw_fleeing = false;
    let mut saw_ground = false;
    step_until(&mut app, Duration::from_secs(30), |app| {
        let runtime = app.world().resource::<GameplayRuntime>();
        let state = &runtime.session().state().actors[&npc];
        saw_fleeing |= state.fleeing;
        let feedback = app.world().get::<DangerMotionState>(projected).unwrap();
        saw_ground |= feedback.grounded && feedback.collision_count > 0;
        let center = app.world().get::<Transform>(projected).unwrap().translation;
        center.distance(Vec3::new(-8.0, 0.5, -11.5)) > 3.0 && state.vitality > 0
    });
    let runtime = app.world().resource::<GameplayRuntime>();
    assert!(
        runtime.session().state().objects[&fire].burning,
        "public action must really ignite the authored source"
    );
    let state = &runtime.session().state().actors[&npc];
    assert!(
        state.vitality > 0 && state.vitality < 100,
        "NPC must survive actual measured heat exposure"
    );
    assert!(saw_fleeing && saw_ground);
    let after = app.world().get::<Transform>(projected).unwrap().translation;
    assert!(
        (after - before).with_y(0.0).length() > 1.4,
        "a fleeing flag alone does not prove escape"
    );
}

#[test]
fn curved_obstacle_vertical_volume_preserves_high_clearance_and_blocks_low_clearance() {
    for (height, high_passage) in [(3.0, true), (1.7, false)] {
        let (mut app, obstacle, npc) = app();
        app.world_mut().entity_mut(obstacle).insert((
            Collider::cylinder(0.2, 4.0),
            Transform::from_xyz(0.0, height, -6.0),
        ));
        let mut detour = 0.0_f32;
        let mut saw_ground = false;
        step_until(&mut app, Duration::from_secs(30), |app| {
            let projected = entity(app, npc);
            let center = app.world().get::<Transform>(projected).unwrap().translation;
            let feedback = app.world().get::<DangerMotionState>(projected).unwrap();
            saw_ground |= feedback.grounded && feedback.collision_count > 0;
            detour = detour.max((center.z + 6.0).abs());
            center.distance(Vec3::new(42.0, 0.95, -6.0)) < 0.4
        });
        assert!(saw_ground);
        if high_passage {
            assert!(
                detour < 1.0,
                "the 2.8 m underside must leave this 1.9 m NPC passage open"
            );
        } else {
            assert!(
                detour > 4.3,
                "the 1.5 m underside must block this 1.9 m NPC route"
            );
        }
        assert!(
            app.world()
                .resource::<NavigationRuntime>()
                .tiles()
                .iter()
                .any(|tile| tile.curved_obstacles > 0)
        );
    }
}

#[derive(Resource, Default)]
struct PendingScaleGuardReceipt {
    armed: bool,
    tiles: Option<Vec<forge_engine::navigation::NavigationTileObservation>>,
}

#[test]
fn enlarged_pending_shape_withdraws_boundary_tile_before_sync_and_rejects_old_job() {
    use bevy_rapier3d::prelude::PhysicsSet;
    use forge_engine::navigation::NavigationSet;
    let (mut app, obstacle, _npc) = app();
    app.world_mut()
        .entity_mut(obstacle)
        .insert(Transform::from_xyz(31.8, 2.0, -6.0));
    app.init_resource::<PendingScaleGuardReceipt>().add_systems(
        FixedUpdate,
        (|navigation: Res<NavigationRuntime>, mut receipt: ResMut<PendingScaleGuardReceipt>| {
            if receipt.armed && receipt.tiles.is_none() {
                receipt.tiles = Some(navigation.tiles());
            }
        })
        .after(NavigationSet::Guard)
        .before(PhysicsSet::SyncBackend),
    );
    let affected = TileKey { x: 1, z: -1 };
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .tiles()
            .iter()
            .any(|tile| tile.key == affected && tile.status == NavigationStatus::Generating)
    });
    let original = app
        .world()
        .resource::<NavigationRuntime>()
        .tiles()
        .into_iter()
        .find(|tile| tile.key == affected)
        .unwrap();
    app.world_mut().entity_mut(obstacle).insert(Transform {
        translation: Vec3::new(31.8, 2.0, -6.0),
        scale: Vec3::new(12.0, 1.0, 1.0),
        ..default()
    });
    app.world_mut()
        .resource_mut::<PendingScaleGuardReceipt>()
        .armed = true;
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .rejected_stale_results()
            > 0
    });
    let observed = app
        .world()
        .resource::<PendingScaleGuardReceipt>()
        .tiles
        .as_ref()
        .unwrap();
    assert!(
        observed
            .iter()
            .any(|tile| tile.key == affected && tile.status == NavigationStatus::Stale),
        "new extent must withdraw an old boundary tile before Rapier prepares the new scale"
    );
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .tiles()
            .iter()
            .any(|tile| {
                tile.key == affected
                    && tile.status == NavigationStatus::Ready
                    && tile.revision > original.revision
            })
    });
    let current = app
        .world()
        .resource::<NavigationRuntime>()
        .tiles()
        .into_iter()
        .find(|tile| tile.key == affected)
        .unwrap();
    assert_ne!(current.source_hash, original.source_hash);
    assert!(
        current.source_triangles > original.source_triangles,
        "only the newly installed exact shape may supply the additional tile triangles"
    );
    assert!(
        app.world()
            .get::<Collider>(obstacle)
            .unwrap()
            .scale()
            .abs_diff_eq(Vec3::new(12.0, 1.0, 1.0), 1.0e-5)
    );
}

#[test]
fn public_navigation_feedback_is_the_completed_current_kcc_step_and_clears_when_paused() {
    use bevy_rapier3d::prelude::KinematicCharacterControllerOutput;
    let (mut app, _door, npc) = app();
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .iter()
            .any(|actor| {
                actor.actor == npc
                    && actor.feedback_tick.is_some()
                    && actor.status == NavigationStatus::Moving
            })
    });
    let projected = entity(&mut app, npc);
    for _ in 0..8 {
        app.update();
        let tick = app
            .world()
            .resource::<GameplayRuntime>()
            .session()
            .state()
            .tick;
        let observation = app
            .world()
            .resource::<NavigationRuntime>()
            .actors()
            .into_iter()
            .find(|actor| actor.actor == npc)
            .unwrap();
        let output = app
            .world()
            .get::<KinematicCharacterControllerOutput>(projected)
            .unwrap();
        let center = app.world().get::<Transform>(projected).unwrap().translation;
        let profile = app.world().resource::<NavigationRuntime>().profile();
        assert_eq!(observation.feedback_tick, Some(tick));
        assert!(
            Vec3::from_array(observation.feet)
                .abs_diff_eq(center - Vec3::Y * (profile.height_m * 0.5), 1.0e-5)
        );
        assert!(
            Vec3::from_array(observation.actual_velocity)
                .abs_diff_eq(output.effective_translation * 60.0, 1.0e-4)
        );
        assert!(
            Vec3::from_array(observation.requested_translation.unwrap())
                .abs_diff_eq(output.desired_translation, 1.0e-6)
        );
        assert_eq!(observation.grounded, output.grounded);
        assert_eq!(observation.collision_count, output.collisions.len());
    }
    app.world_mut()
        .resource_mut::<GameplayRuntime>()
        .set_enabled(false);
    app.update();
    let observation = app
        .world()
        .resource::<NavigationRuntime>()
        .actors()
        .into_iter()
        .find(|actor| actor.actor == npc)
        .unwrap();
    assert_eq!(observation.status, NavigationStatus::Disabled);
    assert!(observation.requested_translation.is_none() && observation.feedback_tick.is_none());
}

fn assert_cancelled_navigation_budget(app: &App) {
    let navigation = app.world().resource::<NavigationRuntime>();
    assert!(navigation.rejected_stale_results() > 0);
    assert!(navigation.actors().iter().all(|actor| {
        actor
            .desired_velocity
            .iter()
            .all(|component| component.classify() == std::num::FpCategory::Zero)
    }));
    assert!(navigation.tiles().len() <= 64);
}

// Proposal only: real bounded runtime overflow drains jobs and can recover.
#[test]
fn over_budget_corridors_cancel_generation_and_recover_after_authored_removal() {
    let (mut app, _door, npc) = app();
    app.world_mut().spawn((
        RigidBody::Fixed,
        Collider::cuboid(600.0, 0.1, 600.0),
        Transform::from_xyz(0.0, -0.1, 0.0),
    ));
    // Install all authored actors before the production Startup projector runs.
    // Initially their idle tiles overlap, so actual generation can begin.
    let mut document = app
        .world()
        .resource::<GameplayRuntime>()
        .session()
        .document()
        .clone();
    let mut additional = Vec::new();
    for index in 0..7_u16 {
        let name = format!("overflow-{index}");
        let actor = actor(
            &name,
            ActorRole::Friendly,
            CoreVec3::new(-8.0 + f32::from(index) * 0.8, 0.95, -15.0),
            vec![],
        );
        additional.push(actor.id);
        document.actors.push(actor);
    }
    let mut replacement =
        GameplayRuntime::new(document, ContentHash::from_bytes([0xa0; 32]), None, false).unwrap();
    replacement.set_enabled(true);
    app.insert_resource(replacement);
    step_until(&mut app, Duration::from_secs(30), |app| {
        app.world().resource::<NavigationRuntime>().active_jobs() > 0
    });
    let mut document = app
        .world()
        .resource::<GameplayRuntime>()
        .session()
        .document()
        .clone();
    for (index, id) in additional.iter().enumerate() {
        let index = f32::from(u16::try_from(index).unwrap());
        let position = CoreVec3::new(-300.0 + index * 100.0, 0.95, 100.0);
        document
            .actors
            .iter_mut()
            .find(|actor| actor.id == *id)
            .unwrap()
            .position = position;
        // An authored pose revision changes the physical input before SyncBackend.
        // Never modify KCC outputs, navigation statuses or generated receipts.
        let projected = entity(&mut app, *id);
        app.world_mut()
            .entity_mut(projected)
            .insert(Transform::from_xyz(position.x, position.y, position.z));
    }
    let mut replacement =
        GameplayRuntime::new(document, ContentHash::from_bytes([0xa1; 32]), None, false).unwrap();
    replacement.set_enabled(true);
    app.insert_resource(replacement);
    step_until(&mut app, Duration::from_secs(30), |app| {
        let navigation = app.world().resource::<NavigationRuntime>();
        navigation
            .actors()
            .iter()
            .any(|actor| actor.status == NavigationStatus::BudgetExceeded)
            && navigation.pending_jobs() == 0
            && navigation.active_jobs() == 0
    });
    assert_cancelled_navigation_budget(&app);
    let mut document = app
        .world()
        .resource::<GameplayRuntime>()
        .session()
        .document()
        .clone();
    document
        .actors
        .retain(|actor| !additional.contains(&actor.id));
    let projected: Vec<_> = additional
        .into_iter()
        .map(|id| entity(&mut app, id))
        .collect();
    let mut replacement =
        GameplayRuntime::new(document, ContentHash::from_bytes([0xa2; 32]), None, false).unwrap();
    replacement.set_enabled(true);
    app.insert_resource(replacement);
    for projected in projected {
        app.world_mut().despawn(projected);
    }
    step_until(&mut app, Duration::from_secs(30), |app| {
        let navigation = app.world().resource::<NavigationRuntime>();
        navigation
            .actors()
            .iter()
            .any(|actor| actor.actor == npc && actor.status == NavigationStatus::Moving)
    });
    assert_eq!(
        app.world().resource::<NavigationRuntime>().actors().len(),
        1
    );
}

fn heat_escape_fixture(blocked: bool, enclosed: bool) -> (App, EntityId, EntityId) {
    use forge_core::CommandId;
    use forge_gameplay::{GameAction, GameRequest, ObjectDefinition, ObjectKind, ObjectPhysics};
    let (mut app, _door, npc) = app();
    let mut document = app
        .world()
        .resource::<GameplayRuntime>()
        .session()
        .document()
        .clone();
    let definition = document
        .actors
        .iter_mut()
        .find(|actor| actor.id == npc)
        .unwrap();
    definition.position = CoreVec3::new(-8.0, 0.95, -10.0);
    definition.patrol.clear();
    definition.flees_danger = true;
    let fire = id("idle-flee-fire");
    document.objects.push(ObjectDefinition {
        id: fire,
        name: "Authored heat source".into(),
        position: CoreVec3::new(-8.0, 0.5, -11.5),
        kind: ObjectKind::Prop,
        physics: ObjectPhysics {
            body_half_extents_m: CoreVec3::new(0.3, 0.5, 0.3),
            flammable: true,
            heat_damage_per_tick: 1,
            ..ObjectPhysics::default()
        },
    });
    let mut runtime =
        GameplayRuntime::new(document, ContentHash::from_bytes([0x99; 32]), None, false).unwrap();
    runtime.set_enabled(true);
    app.insert_resource(runtime);
    if blocked {
        app.world_mut().spawn((
            RigidBody::Fixed,
            Collider::cuboid(100.0, 2.0, 0.2),
            Transform::from_xyz(-8.0, 2.0, -7.0),
        ));
    }
    if enclosed {
        for (center, half) in [
            (Vec3::new(-8.0, 2.0, -8.0), Vec3::new(4.0, 2.0, 0.2)),
            (Vec3::new(-8.0, 2.0, -13.5), Vec3::new(4.0, 2.0, 0.2)),
            (Vec3::new(-11.0, 2.0, -10.75), Vec3::new(0.2, 2.0, 3.0)),
            (Vec3::new(-5.0, 2.0, -10.75), Vec3::new(0.2, 2.0, 3.0)),
        ] {
            app.world_mut().spawn((
                RigidBody::Fixed,
                Collider::cuboid(half.x, half.y, half.z),
                Transform::from_translation(center),
            ));
        }
    }
    step_until_paced(&mut app, Duration::from_secs(30), |app| {
        let nav = app.world().resource::<NavigationRuntime>();
        nav.actors().iter().any(|actor| {
            actor.actor == npc && actor.target.is_none() && !actor.required_tiles.is_empty()
        }) && nav.active_jobs() == 0
            && nav.pending_jobs() == 0
            && !nav.tiles().is_empty()
            && nav.tiles().iter().all(|tile| {
                matches!(
                    tile.status,
                    NavigationStatus::Ready | NavigationStatus::EmptySource
                )
            })
    });
    let (player, sequence) = {
        let runtime = app.world().resource::<GameplayRuntime>();
        (
            runtime.session().document().player,
            runtime.session().state().sequence,
        )
    };
    app.world_mut()
        .resource_mut::<GameplayRuntime>()
        .queue(GameRequest {
            command_id: CommandId::deterministic("navigation-product/ignite-idle-danger"),
            expected_sequence: sequence,
            actor: player,
            action: GameAction::Ignite { object: fire },
        })
        .unwrap();
    (app, npc, fire)
}

#[test]
fn blocked_primary_heat_escape_selects_a_reachable_goal_and_moves_through_real_kcc() {
    let (mut app, npc, _fire) = heat_escape_fixture(true, false);
    let projected = entity(&mut app, npc);
    let before = app.world().get::<Transform>(projected).unwrap().translation;
    let mut saw_no_path = false;
    let mut saw_selection = false;
    step_until_paced(&mut app, Duration::from_secs(30), |app| {
        let nav = app.world().resource::<NavigationRuntime>();
        let observation = nav
            .actors()
            .into_iter()
            .find(|actor| actor.actor == npc)
            .unwrap();
        saw_no_path |= observation.provider_state.as_deref() == Some("NoPath");
        saw_selection |= app
            .world()
            .get::<DangerMotionState>(projected)
            .unwrap()
            .escape_target
            .is_some();
        let center = app.world().get::<Transform>(projected).unwrap().translation;
        let vitality = app
            .world()
            .resource::<GameplayRuntime>()
            .session()
            .state()
            .actors[&npc]
            .vitality;
        center.distance(Vec3::new(-8.0, 0.5, -11.5)) > 3.0 && vitality > 0
    });
    let after = app.world().get::<Transform>(projected).unwrap().translation;
    assert!(
        saw_no_path && saw_selection,
        "must exercise actual disconnected primary and alternate selection"
    );
    assert!((after - before).with_y(0.0).length() > 1.4);
    assert!(
        after.z < -7.6,
        "KCC must not cross the full-width blocking wall"
    );
    assert!(
        app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .iter()
            .any(|actor| actor.actor == npc && actor.reachable_goal_queries > 0)
    );
}

#[test]
fn enclosed_heat_escape_caches_failed_queries_and_never_requests_horizontal_fallback() {
    let (mut app, npc, _fire) = heat_escape_fixture(false, true);
    let projected = entity(&mut app, npc);
    step_until_paced(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .iter()
            .any(|actor| actor.actor == npc && actor.reachable_goal_queries > 0)
    });
    let before = app.world().get::<Transform>(projected).unwrap().translation;
    let count = app
        .world()
        .resource::<NavigationRuntime>()
        .actors()
        .into_iter()
        .find(|actor| actor.actor == npc)
        .unwrap()
        .reachable_goal_queries;
    assert!(count <= 8);
    for _ in 0..30 {
        app.update();
        let motion = app.world().get::<DangerMotionState>(projected).unwrap();
        assert!(motion.escape_target.is_none());
        assert!(
            motion
                .requested_translation
                .is_none_or(|request| request.with_y(0.0).length() < 0.0001)
        );
        let observation = app
            .world()
            .resource::<NavigationRuntime>()
            .actors()
            .into_iter()
            .find(|actor| actor.actor == npc)
            .unwrap();
        assert_eq!(
            observation.reachable_goal_queries, count,
            "unchanged failed route must not repeat A* searches"
        );
    }
    let after = app.world().get::<Transform>(projected).unwrap().translation;
    assert!((after - before).with_y(0.0).length() < 0.001);
    // An unrelated wall edit must invalidate the negative cache, even though
    // the actor is still enclosed and none of the destinations become valid.
    let wall = app
        .world_mut()
        .query::<(Entity, &Transform)>()
        .iter(app.world())
        .find_map(|(entity, transform)| {
            (transform.translation == Vec3::new(-8.0, 2.0, -13.5)).then_some(entity)
        })
        .unwrap();
    let affected = TileKey { x: -1, z: -1 };
    install_invalidation_witness(&mut app, affected);
    app.world_mut()
        .get_mut::<Transform>(wall)
        .unwrap()
        .translation
        .z -= 0.1;
    app.update();
    assert_eq!(
        app.world()
            .resource::<InvalidationWitness>()
            .0
            .as_ref()
            .unwrap()
            .status,
        NavigationStatus::Stale
    );
    assert!(
        app.world()
            .get::<DangerMotionState>(projected)
            .unwrap()
            .requested_translation
            .is_none_or(|request| request.with_y(0.0).length() < 0.0001)
    );
    step_until_paced(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .resource::<NavigationRuntime>()
            .actors()
            .iter()
            .any(|actor| actor.actor == npc && actor.reachable_goal_queries > count)
    });
    assert!(
        app.world()
            .get::<DangerMotionState>(projected)
            .unwrap()
            .escape_target
            .is_none()
    );
}

#[test]
fn selected_escape_goal_survives_source_warmup_without_actuating_a_stale_route() {
    let (mut app, npc, _fire) = heat_escape_fixture(true, false);
    let projected = entity(&mut app, npc);
    step_until_paced(&mut app, Duration::from_secs(30), |app| {
        app.world()
            .get::<DangerMotionState>(projected)
            .unwrap()
            .escape_target
            .is_some()
    });
    let target = app
        .world()
        .get::<DangerMotionState>(projected)
        .unwrap()
        .escape_target
        .unwrap();
    let before = app.world().get::<Transform>(projected).unwrap().translation;
    let builds = app
        .world()
        .resource::<NavigationRuntime>()
        .completed_builds();
    app.world_mut()
        .resource_mut::<forge_engine::navigation::NavigationPolicy>()
        .replace("ac".repeat(32), vec![], std::collections::BTreeMap::new())
        .unwrap();
    app.update();
    let motion = app.world().get::<DangerMotionState>(projected).unwrap();
    assert_eq!(motion.escape_target, Some(target));
    assert!(
        motion
            .requested_translation
            .is_none_or(|request| request.with_y(0.0).length() < 0.0001)
    );
    let expected_feet = target - Vec3::Y * 0.95;
    let observation = app
        .world()
        .resource::<NavigationRuntime>()
        .actors()
        .into_iter()
        .find(|actor| actor.actor == npc)
        .unwrap();
    assert!(Vec3::from_array(observation.target.unwrap()).abs_diff_eq(expected_feet, 0.0001));
    step_until_paced(&mut app, Duration::from_secs(30), |app| {
        let center = app.world().get::<Transform>(projected).unwrap().translation;
        let nav = app.world().resource::<NavigationRuntime>();
        nav.completed_builds() > builds && (center - before).with_y(0.0).length() > 0.05
    });
    assert_eq!(
        app.world()
            .get::<DangerMotionState>(projected)
            .unwrap()
            .escape_target,
        Some(target)
    );
}

#[test]
fn patrol_crosses_reopened_ford_after_moving_a_river_control_point() {
    let (session, river) = ford_fixture();
    let (reopened, old, regenerated_plan) = edit_and_reopen_ford(session, river);
    let (terrain, plan) = check_reopened_ford(&reopened, &old, &regenerated_plan);
    assert_patrol_crosses_ford(terrain, &plan);
}

fn ford_fixture() -> (
    forge_project::zone_authoring::session::ZoneEditSession,
    forge_project::zone_authoring::rivers::AuthoredRiver,
) {
    use forge_core::CommandId;
    use forge_project::{
        RiverControlPoint, RiverElevationPolicy, RiverPathAlgorithm,
        zone_authoring::{
            paths::{AuthoredPath, PathEdit, PathPoint},
            rivers::{AuthoredRiver, RiverEdit},
            session::ZoneEditSession,
        },
    };
    use forge_world::river_projection;
    let terrain = forge_project::authoring::new_terrain("river", "carving", "River").unwrap();
    let mut water = forge_world::embedded_visual_valley_water_document().unwrap();
    water.project_id = terrain.project_id;
    water.area_id = terrain.area_id;
    water.river.algorithm = RiverPathAlgorithm::PiecewiseLinearV1;
    water.river.elevation_policy = RiverElevationPolicy::AuthoredSurfaceV1;
    water.river.control_points = [-30.0, -6.0, 10.0, 30.0]
        .map(|z| RiverControlPoint {
            center_m: CoreVec3::new(6.0, 0.1, z),
            surface_width_m: 8.0,
            bed_depth_m: 0.4,
        })
        .to_vec();
    if let forge_project::WaterRefractionProfile::ScreenSpace { max_depth_m, .. } =
        &mut water.optics.refraction
    {
        *max_depth_m = 0.4;
    }
    water.banks.shoulder_width_m = 4.0;
    water.banks.blend_width_m = 4.0;
    water.banks.wet_margin_m = 1.0;
    let river = AuthoredRiver {
        id: id("river"),
        water,
        maximum_cut_m: 8.0,
        locked: false,
    };
    let mut session = ZoneEditSession::from_initial_terrain(terrain).unwrap();
    let path = AuthoredPath {
        id: id("ford"),
        name: "Gue".into(),
        width_m: 3.0,
        shoulder_m: 1.0,
        profile: None,
        locked: false,
        points: [-8.0, 42.0]
            .map(|x_m| PathPoint { x_m, z_m: -6.0 })
            .to_vec(),
    };
    let request = session
        .head()
        .prepare_path(
            CommandId::deterministic("ford-path"),
            PathEdit::Insert { path },
        )
        .unwrap();
    session.execute(&request).unwrap();
    let request = river_projection::prepare_edit(
        session.head(),
        CommandId::deterministic("ford-insert"),
        RiverEdit::Insert {
            river: river.clone(),
        },
    )
    .unwrap();
    session.execute(&request).unwrap();
    (session, river)
}

fn edit_and_reopen_ford(
    mut session: forge_project::zone_authoring::session::ZoneEditSession,
    mut river: forge_project::zone_authoring::rivers::AuthoredRiver,
) -> (
    forge_project::zone_authoring::session::ZoneEditSession,
    forge_project::TerrainDocument,
    forge_world::TerrainGenerationPlan,
) {
    use forge_core::CommandId;
    use forge_project::zone_authoring::{
        rivers::RiverEdit,
        session::{ZoneAction, ZoneEditSession, ZoneRequest},
    };
    use forge_world::{TerrainGenerationPlan, river_projection};
    let before = session.head().corrections.clone();
    let old = river_projection::project(session.head()).unwrap().terrain;
    river.water.river.control_points[1].center_m.x = 8.0;
    let request = river_projection::prepare_edit(
        session.head(),
        CommandId::deterministic("ford-move"),
        RiverEdit::Replace {
            river: river.clone(),
        },
    )
    .unwrap();
    session.execute(&request).unwrap();
    let moved = session.head().corrections.clone();
    let history = |s: &ZoneEditSession, action, name: &str| ZoneRequest {
        command_id: CommandId::deterministic(name),
        expected_revision: s.head().revision,
        expected_hash: s.head().content_hash().unwrap(),
        action,
    };
    session
        .execute(&history(&session, ZoneAction::Undo, "ford-undo"))
        .unwrap();
    assert_eq!(session.head().corrections, before);
    session
        .execute(&history(&session, ZoneAction::Redo, "ford-redo"))
        .unwrap();
    assert_eq!(session.head().corrections, moved);
    let initial_base = session.head().base.clone();
    let mut regenerated = initial_base.clone();
    regenerated.terrain.seed += 1;
    regenerated.terrain.height_sampling.amplitude_m = 0.15;
    regenerated.generator.inputs_hash = regenerated.terrain.content_hash().unwrap();
    let regeneration = session
        .head()
        .prepare_regeneration(
            regenerated.clone(),
            CommandId::deterministic("ford-regenerate"),
        )
        .unwrap();
    session.execute(&regeneration).unwrap();
    assert_eq!(session.head().corrections, moved);
    session
        .execute(&history(&session, ZoneAction::Undo, "ford-regen-undo"))
        .unwrap();
    assert_eq!(session.head().base, initial_base);
    session
        .execute(&history(&session, ZoneAction::Redo, "ford-regen-redo"))
        .unwrap();
    assert_eq!(session.head().base, regenerated);
    let regenerated_terrain = river_projection::project(session.head()).unwrap().terrain;
    let regenerated_plan = TerrainGenerationPlan::from_document(&regenerated_terrain).unwrap();
    session
        .execute(&history(&session, ZoneAction::Undo, "ford-regen-restore"))
        .unwrap();
    let reopened = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    assert_eq!(reopened.head().corrections, moved);
    assert_eq!(reopened.head().base, initial_base);
    let mut invalid = river.clone();
    invalid.water.river.control_points[1] = invalid.water.river.control_points[0];
    assert!(
        river_projection::prepare_edit(
            reopened.head(),
            CommandId::deterministic("ford-invalid"),
            RiverEdit::Replace { river: invalid }
        )
        .is_err()
    );
    (reopened, old, regenerated_plan)
}

fn check_reopened_ford(
    reopened: &forge_project::zone_authoring::session::ZoneEditSession,
    old: &forge_project::TerrainDocument,
    regenerated_plan: &forge_world::TerrainGenerationPlan,
) -> (
    forge_project::TerrainDocument,
    forge_world::TerrainGenerationPlan,
) {
    use forge_world::{TerrainGenerationPlan, river_projection};
    let terrain = river_projection::effective_terrain(reopened.head())
        .unwrap()
        .0;
    assert_eq!(
        terrain,
        river_projection::project(reopened.head()).unwrap().terrain
    );
    let old_plan = TerrainGenerationPlan::from_document(old).unwrap();
    let plan = TerrainGenerationPlan::from_document(&terrain).unwrap();
    assert!(
        [(-8.0, -6.0), (0.0, 0.0), (8.0, -6.0), (35.0, 15.0)]
            .into_iter()
            .any(|(x, z)| (regenerated_plan.height_at(x, z).unwrap()
                - plan.height_at(x, z).unwrap())
            .abs()
                > 0.00001)
    );
    assert_ne!(
        old_plan.height_at(8.0, -6.0).unwrap().to_bits(),
        plan.height_at(8.0, -6.0).unwrap().to_bits()
    );
    assert_eq!(
        old_plan.height_at(-8.0, -6.0).unwrap().to_bits(),
        plan.height_at(-8.0, -6.0).unwrap().to_bits()
    );
    assert!(plan.height_at(8.0, -6.0).unwrap() < 0.0);
    let paths = forge_world::path_surface::project(reopened.head()).unwrap();
    assert_eq!(paths.terrain_hash, terrain.content_hash().unwrap());
    (terrain, plan)
}

fn assert_patrol_crosses_ford(
    terrain: forge_project::TerrainDocument,
    plan: &forge_world::TerrainGenerationPlan,
) {
    let (mut app, obstacle, npc) = app_with_terrain(false, Some(terrain));
    app.world_mut().despawn(obstacle);
    let mut document = app
        .world()
        .resource::<GameplayRuntime>()
        .session()
        .document()
        .clone();
    document
        .actors
        .iter_mut()
        .find(|actor| actor.id == npc)
        .unwrap()
        .patrol = vec![
        CoreVec3::new(42.0, 0.95, -6.0),
        CoreVec3::new(-8.0, 0.95, -6.0),
    ];
    let mut runtime =
        GameplayRuntime::new(document, ContentHash::from_bytes([0x97; 32]), None, false).unwrap();
    runtime.set_enabled(true);
    app.insert_resource(runtime);
    let mut grounded_in_bed = false;
    let mut started = false;
    step_until(&mut app, Duration::from_secs(30), |app| {
        let actor = entity(app, npc);
        let pos = app.world().get::<Transform>(actor).unwrap().translation;
        started |= pos.x < -5.0;
        if (pos.x - 8.0).abs() < 1.0 && (pos.z + 6.0).abs() < 1.5 {
            let contact = app
                .world()
                .get::<bevy_rapier3d::prelude::KinematicCharacterControllerOutput>(actor);
            let surface = plan.surface_height_at(pos.x, pos.z).unwrap();
            grounded_in_bed |= contact.is_some_and(|c| {
                c.grounded
                    && c.collisions.iter().any(|hit| {
                        app.world()
                            .get::<forge_engine::TerrainHeightfieldCollider>(hit.entity)
                            .is_some()
                    })
            }) && surface < -0.1
                && (pos.y - 0.95 - surface).abs() < 0.15;
        }
        pos.x > 15.0 && (pos.z + 6.0).abs() < 1.5
    });
    assert!(started && grounded_in_bed);
    let mut reached_far_side = false;
    let mut grounded_on_return = false;
    step_until(&mut app, Duration::from_secs(30), |app| {
        let actor = entity(app, npc);
        let pos = app.world().get::<Transform>(actor).unwrap().translation;
        reached_far_side |= pos.x > 40.0;
        if reached_far_side && (pos.x - 8.0).abs() < 1.0 && (pos.z + 6.0).abs() < 1.5 {
            let surface = plan.surface_height_at(pos.x, pos.z).unwrap();
            grounded_on_return |= app
                .world()
                .get::<bevy_rapier3d::prelude::KinematicCharacterControllerOutput>(actor)
                .is_some_and(|c| {
                    c.grounded
                        && c.collisions.iter().any(|hit| {
                            app.world()
                                .get::<forge_engine::TerrainHeightfieldCollider>(hit.entity)
                                .is_some()
                        })
                })
                && surface < -0.1
                && (pos.y - 0.95 - surface).abs() < 0.15;
        }
        reached_far_side && pos.x < -5.0
    });
    assert!(
        grounded_on_return,
        "the return must cross the actual riverbed with physical support"
    );
}

#[test]
fn moving_an_authored_wall_undo_reopens_the_patrol_and_redo_rebuilds_both_tiles() {
    use forge_core::CommandId;
    use forge_engine::physics::{
        ManualPlacementCollision, ManualPlacementCollisionExpected, ManualPlacementProjection,
        manual_placements_ready, placement_transform,
    };
    use forge_project::zone_authoring::{placements::PlacementEdit, session::ZoneEditSession};

    let terrain = forge_project::authoring::new_terrain("wall", "sim", "Wall").unwrap();
    let mut session = ZoneEditSession::from_initial_terrain(terrain).unwrap();
    let placement = wall_placement();
    let request = session
        .head()
        .prepare_placement(
            CommandId::deterministic("wall-insert"),
            PlacementEdit::Insert {
                placement: placement.clone(),
            },
        )
        .unwrap();
    session.execute(&request).unwrap();

    let (mut app, obstacle, npc) = app();
    app.world_mut().despawn(obstacle);
    let root = app
        .world_mut()
        .spawn((
            ManualPlacementProjection(placement.clone()),
            placement_transform(&placement),
        ))
        .id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(root),
            Transform::IDENTITY,
            Collider::cuboid(0.2, 2.0, 4.0),
            ManualPlacementCollision(placement.id),
        ))
        .id();
    app.world_mut()
        .entity_mut(root)
        .insert(ManualPlacementCollisionExpected {
            placement: placement.id,
            primitives: vec![child],
        });
    let old = TileKey { x: 1, z: -1 };
    let new = TileKey { x: 0, z: -1 };
    step_until(&mut app, Duration::from_secs(30), |app| {
        wall_settled(app, npc, old, new)
    });
    assert!(manual_placements_ready(
        app.world_mut(),
        std::slice::from_ref(&placement)
    ));
    let initial = app.world().resource::<NavigationRuntime>().tiles();
    let previous = initial.clone();
    let moved = forge_core::Transform::from_translation(CoreVec3::new(10.0, 2.0, -6.0));
    let change = session
        .head()
        .prepare_placement(
            CommandId::deterministic("wall-move"),
            PlacementEdit::Transform {
                id: placement.id,
                transform: moved,
            },
        )
        .unwrap();
    let moved_tiles = Vec::new();
    let actor = entity(&mut app, npc);
    let mut replay = WallReplay {
        app,
        session,
        placement,
        root,
        npc,
        old,
        new,
        initial,
        previous,
        moved_tiles,
        actor,
        moved,
        change,
    };
    for phase in 0..3 {
        wall_phase(&mut replay, phase);
    }
}

fn wall_placement() -> forge_project::zone_authoring::placements::ManualPlacement {
    use forge_core::AssetId;
    use forge_project::zone_authoring::placements::ManualPlacement;
    ManualPlacement {
        id: id("movable-wall"),
        name: "Wall".into(),
        asset_id: AssetId::deterministic("navigation-product/wall"),
        asset_hash: ContentHash::from_bytes([3; 32]),
        physics: None,
        particles: None,
        local_lights: None,
        transform: forge_core::Transform::from_translation(CoreVec3::new(50.0, 2.0, -6.0)),
        locked: false,
    }
}

fn wall_settled(app: &mut App, npc: EntityId, old: TileKey, new: TileKey) -> bool {
    let nav = app.world().resource::<NavigationRuntime>();
    let tiles = nav.tiles();
    nav.active_jobs() == 0
        && nav.pending_jobs() == 0
        && [old, new].iter().all(|key| {
            tiles
                .iter()
                .any(|tile| tile.key == *key && tile.status == NavigationStatus::Ready)
        })
        && nav
            .actors()
            .iter()
            .any(|a| a.actor == npc && a.status == NavigationStatus::Moving)
}

struct WallReplay {
    app: App,
    session: forge_project::zone_authoring::session::ZoneEditSession,
    placement: forge_project::zone_authoring::placements::ManualPlacement,
    root: Entity,
    npc: EntityId,
    old: TileKey,
    new: TileKey,
    initial: Vec<NavigationTileObservation>,
    previous: Vec<NavigationTileObservation>,
    moved_tiles: Vec<NavigationTileObservation>,
    actor: Entity,
    moved: forge_core::Transform,
    change: forge_project::zone_authoring::session::ZoneRequest,
}

fn wall_phase(state: &mut WallReplay, phase: u32) {
    use forge_core::CommandId;
    use forge_engine::physics::{
        ManualPlacementProjection, manual_placements_ready, placement_transform,
    };
    use forge_project::zone_authoring::session::{ZoneAction, ZoneEditSession, ZoneRequest};
    let app = &mut state.app;
    let session = &mut state.session;
    let placement = &state.placement;
    let initial = &state.initial;
    let previous = &mut state.previous;
    let moved_tiles = &mut state.moved_tiles;
    let (root, npc, old, new, actor, moved) = (
        state.root,
        state.npc,
        state.old,
        state.new,
        state.actor,
        state.moved,
    );
    let change = &state.change;
    let history = |s: &ZoneEditSession, action, name: &str| ZoneRequest {
        command_id: CommandId::deterministic(name),
        expected_revision: s.head().revision,
        expected_hash: s.head().content_hash().unwrap(),
        action,
    };
    let request = match phase {
        0 => change.clone(),
        1 => history(session, ZoneAction::Undo, "wall-undo"),
        _ => history(session, ZoneAction::Redo, "wall-redo"),
    };
    session.execute(&request).unwrap();
    let accepted = session.head().corrections.placements.as_ref().unwrap();
    let next = accepted[0].clone();
    assert_eq!(
        next.transform,
        if phase == 1 {
            placement.transform
        } else {
            moved
        }
    );
    assert!(!manual_placements_ready(app.world_mut(), accepted));
    app.world_mut().entity_mut(root).insert((
        ManualPlacementProjection(next.clone()),
        placement_transform(&next),
    ));
    assert!(
        !manual_placements_ready(app.world_mut(), accepted),
        "backend still at old pose"
    );
    let started = Instant::now();
    app.update();
    let withdrawn = app.world().resource::<NavigationRuntime>().tiles();
    assert!([old, new].iter().all(|key| {
        withdrawn
            .iter()
            .any(|tile| tile.key == *key && tile.status != NavigationStatus::Ready)
    }));
    step_until(app, Duration::from_secs(30), |app| {
        wall_settled(app, npc, old, new)
            && [old, new].iter().all(|key| {
                let prior = previous.iter().find(|t| t.key == *key).unwrap();
                app.world()
                    .resource::<NavigationRuntime>()
                    .tiles()
                    .iter()
                    .any(|t| t.key == *key && t.revision > prior.revision && t.token > prior.token)
            })
    });
    assert!(manual_placements_ready(app.world_mut(), accepted));
    let current = app.world().resource::<NavigationRuntime>().tiles();
    eprintln!(
        "wall phase {phase}, revision {:?}, rebuild {:?}",
        session.head().revision,
        started.elapsed()
    );
    verify_wall_tiles(&current, previous, initial, moved_tiles, old, new, phase);
    if phase == 0 {
        moved_tiles.clone_from(&current);
    }
    if phase == 1 {
        assert_wall_crossing(app, actor);
    }
    *previous = current;
}

fn verify_wall_tiles(
    current: &[NavigationTileObservation],
    previous: &[NavigationTileObservation],
    initial: &[NavigationTileObservation],
    moved_tiles: &[NavigationTileObservation],
    old: TileKey,
    new: TileKey,
    phase: u32,
) {
    for key in [old, new] {
        let prior = previous.iter().find(|t| t.key == key).unwrap();
        let tile = current.iter().find(|t| t.key == key).unwrap();
        assert_ne!(tile.source_hash, prior.source_hash);
        if phase > 0 {
            let target = if phase == 1 { initial } else { moved_tiles };
            let expected = target.iter().find(|t| t.key == key).unwrap();
            assert_eq!(tile.source_hash, expected.source_hash);
        }
    }
    let neighbor = TileKey { x: 0, z: 0 };
    let before = initial.iter().find(|t| t.key == neighbor).unwrap();
    let after = current.iter().find(|t| t.key == neighbor).unwrap();
    assert_eq!(
        (after.revision, after.token, &after.source_hash),
        (before.revision, before.token, &before.source_hash)
    );
}

fn assert_wall_crossing(app: &mut App, actor: Entity) {
    assert!(app.world().get::<Transform>(actor).unwrap().translation.x < 9.0);
    let mut crossed = false;
    step_until(app, Duration::from_secs(30), |app| {
        let pose = app.world().get::<Transform>(actor).unwrap().translation;
        let feedback = app.world().get::<DangerMotionState>(actor).unwrap();
        if (pose.x - 10.0).abs() < 0.3 {
            assert!((pose.z + 6.0).abs() < 1.0, "unexpected detour: {pose:?}");
            crossed |= feedback.grounded && feedback.effective_translation.x > 0.0;
        }
        pose.x > 11.0
    });
    assert!(crossed, "grounded KCC did not cross the reopened passage");
}

#[test]
fn authored_follower_waits_and_resumes_with_two_successive_npc_profiles() {
    use forge_gameplay::{NpcNavigationProfile, PlayerFollowPolicy, SimulationDefinition};
    for (height, initially_blocked) in [(1.6_f32, false), (1.9, true)] {
        let mut document = navigation_document(false);
        document
            .actors
            .iter_mut()
            .find(|actor| actor.id == id("player"))
            .unwrap()
            .position = CoreVec3::new(8.0, 0.95, -6.0);
        let mut simulation = SimulationDefinition::default();
        simulation.player_followers.insert(
            id("patrol"),
            PlayerFollowPolicy {
                version: 1,
                stop_distance_m: 1.5,
            },
        );
        simulation.navigation_profile = Some(NpcNavigationProfile {
            version: 1,
            radius_m: 0.3,
            height_m: height,
            speed_mps: 2.0,
            step_m: 0.4,
            snap_m: 0.1,
            max_slope_radians: 45.0_f32.to_radians(),
        });
        document = document
            .with_simulation_definition(Some(simulation))
            .unwrap();
        let (mut app, door, npc) = app_with_document(document, None);
        app.world_mut().entity_mut(door).insert(ColliderDisabled);
        app.world_mut().spawn((
            RigidBody::Fixed,
            Collider::compound(vec![
                (
                    Vec3::new(0.0, 0.0, -20.4),
                    Quat::IDENTITY,
                    Collider::cuboid(0.2, 2.0, 19.6),
                ),
                (
                    Vec3::new(0.0, 0.0, 20.4),
                    Quat::IDENTITY,
                    Collider::cuboid(0.2, 2.0, 19.6),
                ),
            ]),
            Transform::from_xyz(0.0, 2.0, -6.0),
        ));
        let lintel = app
            .world_mut()
            .spawn((
                RigidBody::Fixed,
                Collider::cuboid(0.2, 1.125, 0.8),
                Transform::from_xyz(0.0, 2.875, -6.0),
            ))
            .id();
        if initially_blocked {
            step_until(&mut app, Duration::from_secs(30), |app| {
                let actor = entity(app, npc);
                app.world()
                    .get::<DangerMotionState>(actor)
                    .is_some_and(|motion| motion.follow_status == FollowStatus::Waiting)
            });
            let actor = entity(&mut app, npc);
            assert!(app.world().get::<Transform>(actor).unwrap().translation.x < 0.0);
            app.world_mut().entity_mut(lintel).insert((
                Collider::cuboid(0.2, 0.9, 0.8),
                Transform::from_xyz(0.0, 3.1, -6.0),
            ));
        }
        step_until(&mut app, Duration::from_secs(30), |app| {
            let actor = entity(app, npc);
            let position = app.world().get::<Transform>(actor).unwrap().translation;
            let motion = app.world().get::<DangerMotionState>(actor).unwrap();
            position.x > 6.35 && motion.follow_status == FollowStatus::Following
        });
        let actor = entity(&mut app, npc);
        for _ in 0..60 {
            app.update();
        }
        let position = app.world().get::<Transform>(actor).unwrap().translation;
        assert!(
            (1.35..=1.75).contains(&(8.0 - position.x)),
            "the follower must settle at the configured distance: {position:?}"
        );
    }
}
