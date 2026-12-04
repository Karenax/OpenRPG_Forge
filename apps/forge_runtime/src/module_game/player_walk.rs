//! Qualification-only scripted walk through the ordinary player controller.
//!
//! The probe never teleports or edits the player pose: it submits the same
//! [`PlayerControlCommand`](forge_engine::PlayerControlCommand) samples the
//! keyboard adapter submits, waits for the real KCC contacts, and records the
//! observed effective translation. Contacts are read from the last Rapier
//! `KinematicCharacterControllerOutput`. Source-graph contacts retain ancestor
//! attribution; ordinary world assets require the exact `ManualPlacementCollision`
//! ID and placement-root ancestry. It does not qualify native Unity simulation.
use super::manual::ModuleSourceGraph;
use bevy::{ecs::schedule::IntoScheduleConfigs, prelude::*, world_serialization::WorldAssetRoot};
use bevy_rapier3d::prelude::{
    Collider, QueryFilter, RapierColliderHandle, RapierContext, ReadRapierContext,
};
use forge_core::EntityId;
use forge_engine::{
    ManualPlacementCollision, ManualPlacementCollisionExpected, ManualPlacementCollisionStatus,
    ManualPlacementProjection, PendingPlayerControlCommand, PlayerControlCommand,
    PlayerControllerSet, PlayerRuntimeSnapshot, amphibious_player::AmphibiousPlayerState,
    player_controller::PlayerRuntimeProfile,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::PI,
    fs,
    path::PathBuf,
};

const MAX_APPROACH_TICKS: u16 = 480;
const MAX_RETURN_TICKS: u32 = 480;
const RETURN_RADIUS_M: f32 = 1.5;
const TURN_TICKS: u32 = 18;
const SETTLE_TICKS: u32 = 24;
const WARMUP_TICKS: u32 = 120;
const CONTACT_MIN_PROGRESS_M: f32 = 0.001;
const CONTACT_BEFORE_CENTER_MARGIN_M: f32 = 0.05;
const CONSTRAINED_REDUCTION: f32 = 0.1;
const AIM_TOLERANCE_RADIANS: f32 = 0.02;
const RAYCAST_AIM_SAMPLE_STEP_M: f32 = 0.5;
const MAX_TARGET_RAYCASTS: usize = 512;
const OPPOSITE_FACE_RAY_REACH_FRACTION: f32 = 0.98;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
enum WalkTargetKind {
    SourceGraph,
    WorldAsset,
}

#[derive(Clone)]
struct WalkTarget {
    entity: Entity,
    placement_id: EntityId,
    kind: WalkTargetKind,
    id: String,
    name: String,
    position: [f32; 3],
    collider_count: usize,
    collider_center: Option<[f32; 3]>,
    collider_bounds_min: Option<[f32; 3]>,
    collider_bounds_max: Option<[f32; 3]>,
    collider_entities: Vec<Entity>,
    raycast_count: usize,
    expected_collider_count: Option<usize>,
    raycast_attempted: bool,
    raycast_aim: Option<[f32; 3]>,
    aim_hit_entity: Option<String>,
}

#[derive(Clone, Debug)]
struct ColliderBounds {
    mins: Vec3,
    maxs: Vec3,
    collider_count: usize,
    collider_entities: Vec<Entity>,
}

impl ColliderBounds {
    fn include(&mut self, mins: Vec3, maxs: Vec3) {
        self.mins = self.mins.min(mins);
        self.maxs = self.maxs.max(maxs);
        self.collider_count += 1;
    }

    fn center(&self) -> Vec3 {
        (self.mins + self.maxs) * 0.5
    }
}

#[derive(Default, Clone, Serialize)]
struct WalkRecord {
    id: String,
    name: String,
    placement_origin: [f32; 3],
    aim: [f32; 3],
    collider_count: usize,
    collider_center: Option<[f32; 3]>,
    collider_bounds_min: Option<[f32; 3]>,
    collider_bounds_max: Option<[f32; 3]>,
    aim_hit_entity: Option<String>,
    raycast_count: usize,
    placement_entity: String,
    approach_start: [f32; 3],
    final_position: [f32; 3],
    contact: bool,
    contact_ticks: u32,
    first_contact_distance_m: Option<f32>,
    contact_before_center: bool,
    max_forward_reduction: f32,
    approach_ticks: u32,
    final_center_distance_m: f32,
    deepest_contact_m: Option<f32>,
    grounded_at_rest: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Warmup,
    Turn,
    Approach,
    Return,
    Settle,
}

#[derive(Resource)]
struct WalkRun {
    report: PathBuf,
    targets: Vec<WalkTarget>,
    records: Vec<WalkRecord>,
    seen_contacts: BTreeSet<String>,
    index: usize,
    phase: Phase,
    phase_ticks: u32,
    warmup_ticks: u32,
    start: Vec3,
    contact_ticks: u32,
    first_contact_distance: Option<f32>,
    max_forward_reduction: f32,
    approach_ticks: u32,
    finished: bool,
}

impl WalkRun {
    fn new(report: PathBuf) -> Self {
        Self {
            report,
            targets: Vec::new(),
            records: Vec::new(),
            seen_contacts: BTreeSet::new(),
            index: 0,
            phase: Phase::Warmup,
            phase_ticks: 0,
            warmup_ticks: 0,
            start: Vec3::ZERO,
            contact_ticks: 0,
            first_contact_distance: None,
            max_forward_reduction: 0.0,
            approach_ticks: 0,
            finished: false,
        }
    }

    fn reset_target(&mut self) {
        self.phase_ticks = 0;
        self.contact_ticks = 0;
        self.first_contact_distance = None;
        self.max_forward_reduction = 0.0;
        self.approach_ticks = 0;
    }
}

pub(super) fn install(app: &mut App, report: PathBuf) {
    app.insert_resource(WalkRun::new(report))
        .add_systems(FixedUpdate, drive.before(PlayerControllerSet::Drive));
}

fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

fn horizontal(value: Vec3) -> Vec3 {
    Vec3::new(value.x, 0.0, value.z)
}

fn root_of(
    parents: &Query<&ChildOf>,
    roots: &Query<&ModuleSourceGraph>,
    entity: Entity,
) -> Option<Entity> {
    let mut current = entity;
    for _ in 0..64 {
        if roots.get(current).is_ok() {
            return Some(current);
        }
        current = parents.get(current).ok()?.parent();
    }
    None
}

fn world_asset_root_of(
    parents: &Query<&ChildOf>,
    roots: &Query<&ManualPlacementProjection, (With<WorldAssetRoot>, Without<ModuleSourceGraph>)>,
    entity: Entity,
    collision: Option<&ManualPlacementCollision>,
) -> Option<(Entity, EntityId)> {
    let collision = collision?;
    let mut current = entity;
    for _ in 0..64 {
        if let Ok(placement) = roots.get(current) {
            return (placement.0.id == collision.0).then_some((current, placement.0.id));
        }
        current = parents.get(current).ok()?.parent();
    }
    None
}

fn ordinary_collision_count(
    placement_id: EntityId,
    expected: Option<&ManualPlacementCollisionExpected>,
    status: Option<&ManualPlacementCollisionStatus>,
) -> Option<usize> {
    let expected = expected?;
    if expected.placement != placement_id || expected.primitives.is_empty() {
        return None;
    }
    match status {
        Some(ManualPlacementCollisionStatus::Registered { primitives })
            if *primitives == expected.primitives.len() =>
        {
            Some(*primitives)
        }
        _ => None,
    }
}

fn ordinary_collision_matches_target(
    target: &WalkTarget,
    collision: Option<&ManualPlacementCollision>,
    root: Option<(Entity, EntityId)>,
) -> bool {
    target.kind == WalkTargetKind::WorldAsset
        && collision.is_some_and(|collision| collision.0 == target.placement_id)
        && root == Some((target.entity, target.placement_id))
}

fn attributed_collider_root(
    parents: &Query<&ChildOf>,
    source_graph_roots: &Query<&ModuleSourceGraph>,
    world_asset_roots: &Query<
        &ManualPlacementProjection,
        (With<WorldAssetRoot>, Without<ModuleSourceGraph>),
    >,
    entity: Entity,
    collision: Option<&ManualPlacementCollision>,
) -> Option<Entity> {
    root_of(parents, source_graph_roots, entity).or_else(|| {
        world_asset_root_of(parents, world_asset_roots, entity, collision).map(|(root, _)| root)
    })
}

fn include_collider_bounds(
    bounds_by_root: &mut BTreeMap<Entity, ColliderBounds>,
    root: Entity,
    entity: Entity,
    collider: &bevy_rapier3d::rapier::geometry::Collider,
) {
    // Rapier's live collider already carries the synced world pose and the
    // shape after Bevy's GlobalTransform/ColliderScale scaling. Applying either
    // again here would double-transform the bounds.
    let aabb = collider.compute_aabb();
    let mins = Vec3::new(aabb.mins.x, aabb.mins.y, aabb.mins.z);
    let maxs = Vec3::new(aabb.maxs.x, aabb.maxs.y, aabb.maxs.z);
    if !mins.is_finite() || !maxs.is_finite() {
        return;
    }
    let entry = bounds_by_root.entry(root).or_insert(ColliderBounds {
        mins,
        maxs,
        collider_count: 0,
        collider_entities: Vec::new(),
    });
    entry.include(mins, maxs);
    entry.collider_entities.push(entity);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "The stepped ray sweep rounds its sample count down and reconstructs offsets in f32 world coordinates."
)]
#[expect(
    clippy::too_many_lines,
    reason = "The bounds checks, ray budget and nearest-hit search share the same target collider set."
)]
fn raycast_target_impact(
    context: &RapierContext,
    target: &WalkTarget,
    start: Vec3,
    max_travel_distance_m: f32,
) -> (Option<(Vec3, Entity)>, usize) {
    if target.kind != WalkTargetKind::WorldAsset
        || target.collider_entities.is_empty()
        || !max_travel_distance_m.is_finite()
        || max_travel_distance_m <= 0.0
    {
        return (None, 0);
    }
    let Some(center) = target.collider_center.map(Vec3::from_array) else {
        return (None, 0);
    };
    let Some(bounds_min) = target.collider_bounds_min.map(Vec3::from_array) else {
        return (None, 0);
    };
    let Some(bounds_max) = target.collider_bounds_max.map(Vec3::from_array) else {
        return (None, 0);
    };
    if !start.is_finite()
        || !center.is_finite()
        || !bounds_min.is_finite()
        || !bounds_max.is_finite()
    {
        return (None, 0);
    }

    let exact_colliders = target.collider_entities.as_slice();
    let only_target_instance = |candidate| exact_colliders.contains(&candidate);
    let depth = bounds_max.x - bounds_min.x;
    let face_inset = depth.min(4.0) * 0.025;
    let opposite_face = if start.x >= center.x {
        bounds_min.x + face_inset
    } else {
        bounds_max.x - face_inset
    };
    // Keep the far-side sample inside the existing travel budget while
    // reserving lateral range for height-matched Z samples.
    let opposite_reach = max_travel_distance_m * OPPOSITE_FACE_RAY_REACH_FRACTION;
    let opposite_plane = if start.x >= center.x {
        opposite_face.max(start.x - opposite_reach)
    } else {
        opposite_face.min(start.x + opposite_reach)
    };
    let mut x_planes = vec![
        bounds_max.x - depth.min(4.0) * 0.025,
        bounds_max.x - depth.min(4.0) * 0.25,
        center.x,
        opposite_plane,
    ];
    x_planes.retain(|x| x.is_finite() && *x >= bounds_min.x && *x <= bounds_max.x);
    x_planes.dedup_by(|left, right| (*left - *right).abs() < 1.0e-4);

    let mut best_hit: Option<(f32, Vec3, Entity)> = None;
    let mut ray_count = 0;
    'planes: for x in x_planes {
        let distance_x = x - start.x;
        let remaining_lateral_distance =
            max_travel_distance_m.mul_add(max_travel_distance_m, -(distance_x * distance_x));
        if remaining_lateral_distance < 0.0 {
            continue;
        }
        let lateral_limit = remaining_lateral_distance.sqrt();
        let max_steps = (lateral_limit / RAYCAST_AIM_SAMPLE_STEP_M).floor() as i32;
        for step in 0..=max_steps {
            let offset = step as f32 * RAYCAST_AIM_SAMPLE_STEP_M;
            for lateral_offset in if step == 0 {
                [0.0, 0.0]
            } else {
                [offset, -offset]
            } {
                let candidate_z = start.z + lateral_offset;
                if candidate_z < bounds_min.z || candidate_z > bounds_max.z {
                    continue;
                }
                let endpoint = Vec3::new(x, start.y, candidate_z);
                if !endpoint.is_finite() {
                    continue;
                }
                let ray = horizontal(endpoint - start);
                let distance = ray.length();
                if !distance.is_finite() || distance <= f32::EPSILON {
                    continue;
                }
                let direction = ray / distance;
                let hit = context.cast_ray(
                    start,
                    direction,
                    distance,
                    true,
                    QueryFilter::default().predicate(&only_target_instance),
                );
                ray_count += 1;
                if let Some((entity, distance_to_hit)) = hit
                    && target.collider_entities.contains(&entity)
                    && distance_to_hit.is_finite()
                    && distance_to_hit >= 0.0
                {
                    let point = start + direction * distance_to_hit;
                    let traveled = horizontal(point - start).length();
                    if point.is_finite()
                        && traveled <= max_travel_distance_m
                        && best_hit.is_none_or(|(best_distance, _, _)| traveled < best_distance)
                    {
                        best_hit = Some((traveled, point, entity));
                    }
                }
                if ray_count >= MAX_TARGET_RAYCASTS {
                    break 'planes;
                }
            }
        }
    }
    (
        best_hit.map(|(_, point, entity)| (point, entity)),
        ray_count,
    )
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::type_complexity,
    reason = "One ordered qualification driver over the shared controller"
)]
fn drive(
    mut run: ResMut<WalkRun>,
    player: Res<PlayerRuntimeSnapshot>,
    state: Res<AmphibiousPlayerState>,
    fixed_time: Res<Time<Fixed>>,
    profile: Option<Res<PlayerRuntimeProfile>>,
    mut pending: ResMut<PendingPlayerControlCommand>,
    roots_query: Query<(Entity, &ManualPlacementProjection, &Visibility), With<ModuleSourceGraph>>,
    world_asset_roots: Query<
        (
            Entity,
            &ManualPlacementProjection,
            &Visibility,
            Option<&ManualPlacementCollisionExpected>,
            Option<&ManualPlacementCollisionStatus>,
        ),
        (With<WorldAssetRoot>, Without<ModuleSourceGraph>),
    >,
    root_marker: Query<&ModuleSourceGraph>,
    world_asset_root_marker: Query<
        &ManualPlacementProjection,
        (With<WorldAssetRoot>, Without<ModuleSourceGraph>),
    >,
    parents: Query<&ChildOf>,
    players: Query<Entity, With<forge_engine::ForgePlayerCharacter>>,
    colliders: Query<(
        Entity,
        &Collider,
        Option<&RapierColliderHandle>,
        Option<&ManualPlacementCollision>,
    )>,
    manual_collisions: Query<&ManualPlacementCollision>,
    rapier: ReadRapierContext,
    mut exit: MessageWriter<AppExit>,
) {
    if run.finished {
        return;
    }
    let sensitivity = profile
        .as_ref()
        .map(|profile| {
            profile
                .0
                .camera
                .look_sensitivity_degrees_per_unit
                .to_radians()
        })
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or_else(|| 88.0_f32.to_radians());
    let contacts = state.kcc_contacts().to_vec();
    let now = player.player_position;
    let graph_roots = roots_query.iter().collect::<Vec<_>>();
    let ordinary_roots = world_asset_roots.iter().collect::<Vec<_>>();
    let graph_targets = roots_query
        .iter()
        .filter(|(_, _, visibility)| **visibility != Visibility::Hidden)
        .map(|(entity, placement, _)| WalkTarget {
            entity,
            placement_id: placement.0.id,
            kind: WalkTargetKind::SourceGraph,
            id: placement.0.id.to_string(),
            name: placement.0.name.clone(),
            position: {
                let translation = placement.0.transform.translation_m;
                [translation.x, translation.y, translation.z]
            },
            collider_count: 0,
            collider_center: None,
            collider_bounds_min: None,
            collider_bounds_max: None,
            collider_entities: Vec::new(),
            raycast_count: 0,
            expected_collider_count: None,
            raycast_attempted: false,
            raycast_aim: None,
            aim_hit_entity: None,
        })
        .collect::<Vec<_>>();
    let ordinary_visible = ordinary_roots
        .iter()
        .copied()
        .filter(|(_, _, visibility, _, _)| **visibility != Visibility::Hidden)
        .collect::<Vec<_>>();
    let ordinary_targets = ordinary_visible
        .iter()
        .copied()
        .filter_map(|(entity, placement, _, expected, status)| {
            let expected_collider_count =
                ordinary_collision_count(placement.0.id, expected, status)?;
            Some(WalkTarget {
                entity,
                placement_id: placement.0.id,
                kind: WalkTargetKind::WorldAsset,
                id: placement.0.id.to_string(),
                name: placement.0.name.clone(),
                position: {
                    let translation = placement.0.transform.translation_m;
                    [translation.x, translation.y, translation.z]
                },
                collider_count: 0,
                collider_center: None,
                collider_bounds_min: None,
                collider_bounds_max: None,
                collider_entities: Vec::new(),
                raycast_count: 0,
                expected_collider_count: Some(expected_collider_count),
                raycast_attempted: false,
                raycast_aim: None,
                aim_hit_entity: None,
            })
        })
        .collect::<Vec<_>>();

    if run.targets.is_empty() {
        let roots = graph_roots.len() + ordinary_roots.len();
        if roots == 0
            || graph_targets.len() + ordinary_visible.len() != roots
            || ordinary_targets.len() != ordinary_visible.len()
            || !player.grounded
        {
            run.warmup_ticks = 0;
            pending.cancel_input();
            return;
        }
        let collider_set = rapier
            .single()
            .ok()
            .map(|context| &context.colliders.colliders);
        let mut by_root: BTreeMap<Entity, ColliderBounds> = BTreeMap::new();
        let mut missing_bounds = BTreeSet::new();
        for (entity, _, collider_handle, collision) in colliders.iter() {
            let Some(root) = attributed_collider_root(
                &parents,
                &root_marker,
                &world_asset_root_marker,
                entity,
                collision,
            ) else {
                continue;
            };
            let Some(collider_handle) = collider_handle else {
                missing_bounds.insert(root);
                continue;
            };
            let Some(collider) = collider_set.and_then(|set| set.get(collider_handle.0)) else {
                missing_bounds.insert(root);
                continue;
            };
            include_collider_bounds(&mut by_root, root, entity, collider);
        }
        let graph_bounds_complete = graph_targets
            .iter()
            .all(|target| !missing_bounds.contains(&target.entity));
        let ordinary_bounds_complete = ordinary_targets.iter().all(|target| {
            target.expected_collider_count.is_some_and(|expected| {
                !missing_bounds.contains(&target.entity)
                    && by_root
                        .get(&target.entity)
                        .is_some_and(|bounds| bounds.collider_count == expected)
            })
        });
        if !graph_bounds_complete || !ordinary_bounds_complete {
            // Registered placement colliders can briefly exist before Rapier
            // assigns their handles. Retry so the aim never falls back to a
            // pivot or a partial collider set.
            run.warmup_ticks = 0;
            pending.cancel_input();
            return;
        }
        let mut admitted = graph_targets;
        admitted.extend(ordinary_targets.iter().cloned());
        run.targets = admitted
            .into_iter()
            .map(|mut target| {
                if let Some(bounds) = by_root.get(&target.entity) {
                    target.collider_count = bounds.collider_count;
                    let center = bounds.center();
                    target.collider_center = Some([center.x, center.y, center.z]);
                    target.collider_bounds_min = Some(bounds.mins.to_array());
                    target.collider_bounds_max = Some(bounds.maxs.to_array());
                    target
                        .collider_entities
                        .clone_from(&bounds.collider_entities);
                }
                target
            })
            .collect();
        run.targets.sort_by(|left, right| left.id.cmp(&right.id));
        tracing::info!(
            placements = run.targets.len(),
            colliders = run
                .targets
                .iter()
                .map(|target| target.collider_count)
                .sum::<usize>(),
            "Placement walk probe admitted every collidable manual placement"
        );
    }
    if run.phase == Phase::Warmup {
        if !player.grounded {
            run.warmup_ticks = 0;
            return;
        }
        run.warmup_ticks += 1;
        if run.warmup_ticks < WARMUP_TICKS {
            return;
        }
        run.start = now;
        run.reset_target();
        run.phase = Phase::Turn;
        tracing::info!(targets = run.targets.len(), ?now, "Placement walk started");
    }

    if run.phase == Phase::Turn {
        let target_for_raycast = run
            .targets
            .get(run.index)
            .filter(|target| target.kind == WalkTargetKind::WorldAsset && !target.raycast_attempted)
            .cloned();
        if let Some(target) = target_for_raycast {
            let Ok(context) = rapier.single() else {
                return;
            };
            let max_travel_distance_m = profile
                .as_ref()
                .map(|profile| profile.0.controller.walk_speed_mps)
                .filter(|speed| speed.is_finite() && *speed > 0.0)
                .map_or(0.0, |speed| {
                    speed * fixed_time.delta_secs() * f32::from(MAX_APPROACH_TICKS)
                });
            let (impact, raycast_count) =
                raycast_target_impact(&context, &target, now, max_travel_distance_m);
            let target_index = run.index;
            if let Some(target) = run.targets.get_mut(target_index) {
                target.raycast_attempted = true;
                target.raycast_count = raycast_count;
                if let Some((point, collider)) = impact {
                    target.raycast_aim = Some(point.to_array());
                    target.aim_hit_entity = Some(format!("{collider:?}"));
                } else {
                    tracing::warn!(
                        target = %target.name,
                        ?now,
                        raycast_count,
                        "No exact-instance Rapier ray hit found at player height; using AABB center"
                    );
                }
            }
        }
    }

    let Some(target) = run.targets.get(run.index).cloned() else {
        run.finished = true;
        let report = WalkReport {
            schema: "forge.module-game.placement-walk.v1",
            scope: concat!(
                "real AmphibiousPlayerController KCC driven by PlayerControlCommand; contacts from ",
                "KinematicCharacterControllerOutput; SourceGraph contacts by root ancestry, ",
                "ordinary WorldAssetRoot contacts by exact ManualPlacementCollision ID and root ancestry; ",
                "ordinary world-asset aim uses a height-matched exact-instance Rapier ray hit when found, ",
                "otherwise the union AABB center; no teleport, no pose edit; native Unity simulation unqualified"
            ),
            placements: run.records.clone(),
            seen_contacts: run.seen_contacts.iter().cloned().collect(),
            summary: summarize(&run.records),
        };
        let summary = report.summary.clone();
        let written = serde_json::to_vec_pretty(&report)
            .map_err(|error| error.to_string())
            .and_then(|bytes| fs::write(&run.report, bytes).map_err(|error| error.to_string()));
        match written {
            Ok(()) => tracing::info!(
                report = %run.report.display(),
                ?summary,
                "Placement walk report written"
            ),
            Err(error) => {
                tracing::error!(%error, "Placement walk report write failed");
                exit.write(AppExit::error());
                return;
            }
        }
        if summary.passed {
            exit.write(AppExit::Success);
        } else {
            exit.write(AppExit::error());
        }
        return;
    };

    run.phase_ticks += 1;
    let aim = target
        .raycast_aim
        .or(target.collider_center)
        .map_or_else(|| Vec3::from_array(target.position), Vec3::from_array);
    let delta = horizontal(aim - now);
    let distance = delta.length();

    let face = |pending: &mut PendingPlayerControlCommand, delta: Vec3, yaw: f32| -> bool {
        let desired_yaw = (-delta.x).atan2(-delta.z);
        let error = wrap_angle(desired_yaw - yaw);
        if error.abs() > AIM_TOLERANCE_RADIANS {
            let _ = pending.submit(PlayerControlCommand {
                look_delta: Vec2::new(-error / sensitivity, 0.0),
                ..default()
            });
            return false;
        }
        true
    };

    match run.phase {
        Phase::Warmup => {}
        Phase::Turn => {
            let aimed = face(&mut pending, delta, player.camera_yaw_radians);
            if aimed || run.phase_ticks >= TURN_TICKS {
                run.reset_target();
                run.phase = Phase::Approach;
                run.start = now;
                if let Err(error) = pending.submit(PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..default()
                }) {
                    tracing::error!(%error, "placement walk command refused");
                }
            }
        }
        Phase::Approach => {
            run.approach_ticks += 1;
            let desired_h = horizontal(player.desired_translation);
            let effective_h = horizontal(player.effective_translation);
            let direction = horizontal(aim - now).normalize_or_zero();
            for (entity, _) in &contacts {
                let attributed = match target.kind {
                    WalkTargetKind::SourceGraph => {
                        root_of(&parents, &root_marker, *entity) == Some(target.entity)
                    }
                    WalkTargetKind::WorldAsset => {
                        let collision = manual_collisions.get(*entity).ok();
                        let root = world_asset_root_of(
                            &parents,
                            &world_asset_root_marker,
                            *entity,
                            collision,
                        );
                        ordinary_collision_matches_target(&target, collision, root)
                    }
                };
                if attributed {
                    if run.first_contact_distance.is_none() {
                        run.first_contact_distance = Some(distance);
                    }
                    run.contact_ticks += 1;
                    run.seen_contacts.insert(target.name.clone());
                    let desired_progress = desired_h.dot(direction);
                    if desired_progress >= CONTACT_MIN_PROGRESS_M {
                        let effective_progress = effective_h.dot(direction);
                        let reduction = ((desired_progress - effective_progress)
                            / desired_progress)
                            .clamp(0.0, 1.0);
                        run.max_forward_reduction = run.max_forward_reduction.max(reduction);
                    }
                    break;
                }
            }
            if run.approach_ticks >= u32::from(MAX_APPROACH_TICKS) {
                let deepest = deepest_contact(&rapier, &players);
                let approach_start = run.start.to_array();
                let contact = run.contact_ticks > 0;
                let contact_before_center = run
                    .first_contact_distance
                    .is_some_and(|value| value > CONTACT_BEFORE_CENTER_MARGIN_M);
                let record = WalkRecord {
                    id: target.id.clone(),
                    name: target.name.clone(),
                    placement_origin: target.position,
                    aim: aim.to_array(),
                    collider_count: target.collider_count,
                    collider_center: target.collider_center,
                    collider_bounds_min: target.collider_bounds_min,
                    collider_bounds_max: target.collider_bounds_max,
                    aim_hit_entity: target.aim_hit_entity.clone(),
                    raycast_count: target.raycast_count,
                    placement_entity: format!("{:?}", target.entity),
                    approach_start,
                    final_position: now.to_array(),
                    contact,
                    contact_ticks: run.contact_ticks,
                    first_contact_distance_m: run.first_contact_distance,
                    contact_before_center,
                    max_forward_reduction: run.max_forward_reduction,
                    approach_ticks: run.approach_ticks,
                    final_center_distance_m: distance,
                    deepest_contact_m: deepest,
                    grounded_at_rest: player.grounded,
                };
                run.records.push(record);
                tracing::info!(
                    name = %target.name,
                    contact,
                    contact_before_center,
                    reduction = run.max_forward_reduction,
                    ticks = run.approach_ticks,
                    "Placement walk target settled"
                );
                run.reset_target();
                run.phase = Phase::Return;
                if let Err(error) = pending.submit(PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..default()
                }) {
                    tracing::error!(%error, "placement walk return refused");
                }
                return;
            }
            if let Err(error) = pending.submit(PlayerControlCommand {
                move_axis: Vec2::new(0.0, 1.0),
                ..default()
            }) {
                tracing::error!(%error, "placement walk command refused");
            }
        }
        Phase::Return => {
            let center = Vec3::new(0.0, now.y, 0.0);
            let to_center = horizontal(center - now);
            let arrived =
                to_center.length() <= RETURN_RADIUS_M || run.phase_ticks >= MAX_RETURN_TICKS;
            if arrived {
                run.reset_target();
                run.phase = Phase::Settle;
                run.index += 1;
                if let Err(error) = pending.submit(PlayerControlCommand::default()) {
                    tracing::error!(%error, "placement walk idle refused");
                }
                return;
            }
            let aimed = face(&mut pending, to_center, player.camera_yaw_radians);
            if aimed
                && let Err(error) = pending.submit(PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..default()
                })
            {
                tracing::error!(%error, "placement walk return refused");
            }
        }
        Phase::Settle => {
            if run.phase_ticks >= SETTLE_TICKS {
                run.reset_target();
                run.phase = Phase::Turn;
            }
            if let Err(error) = pending.submit(PlayerControlCommand::default()) {
                tracing::error!(%error, "placement walk idle refused");
            }
        }
    }
}

/// Deepest signed contact on the player collider; negative means interpenetration.
fn deepest_contact(
    rapier: &ReadRapierContext,
    player: &Query<Entity, With<forge_engine::ForgePlayerCharacter>>,
) -> Option<f32> {
    let player = player.iter().next()?;
    let context: RapierContext = rapier.single().ok()?;
    context
        .contact_pairs_with(player)
        .filter_map(|pair| {
            pair.find_deepest_contact()
                .map(|(_, contact)| contact.dist())
        })
        .fold(None, |deepest: Option<f32>, distance| {
            Some(deepest.map_or(distance, |current| current.min(distance)))
        })
}

#[derive(Default, Clone, Debug, Serialize)]
struct WalkSummary {
    requested: usize,
    contacted: usize,
    constrained: usize,
    contact_before_center: usize,
    penetrated: usize,
    missed: Vec<String>,
    unconstrained: Vec<String>,
    tunneled: Vec<String>,
    passed: bool,
}

fn summarize(records: &[WalkRecord]) -> WalkSummary {
    let contacted = records.iter().filter(|record| record.contact).count();
    let constrained = records
        .iter()
        .filter(|record| record.max_forward_reduction >= CONSTRAINED_REDUCTION)
        .count();
    let contact_before_center = records
        .iter()
        .filter(|record| record.contact_before_center)
        .count();
    let penetrated = records
        .iter()
        .filter(|record| record.deepest_contact_m.is_some_and(|depth| depth < -0.001))
        .count();
    WalkSummary {
        requested: records.len(),
        contacted,
        constrained,
        contact_before_center,
        penetrated,
        missed: records
            .iter()
            .filter(|record| !record.contact)
            .map(|record| record.name.clone())
            .collect(),
        unconstrained: records
            .iter()
            .filter(|record| record.max_forward_reduction < CONSTRAINED_REDUCTION)
            .map(|record| record.name.clone())
            .collect(),
        tunneled: records
            .iter()
            .filter(|record| !record.contact_before_center)
            .map(|record| record.name.clone())
            .collect(),
        passed: !records.is_empty()
            && contacted == records.len()
            && constrained == records.len()
            && contact_before_center == records.len()
            && penetrated == 0,
    }
}

#[derive(Serialize)]
struct WalkReport {
    schema: &'static str,
    scope: &'static str,
    placements: Vec<WalkRecord>,
    seen_contacts: Vec<String>,
    summary: WalkSummary,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::world_serialization::WorldAsset;
    use forge_project::zone_authoring::placements::ManualPlacement;

    fn manual_projection(id: EntityId, name: &str) -> ManualPlacementProjection {
        ManualPlacementProjection(ManualPlacement {
            id,
            name: name.to_owned(),
            asset_id: forge_core::AssetId::deterministic(name),
            asset_hash: forge_core::bytes_sha256(name.as_bytes()),
            physics: None,
            particles: None,
            local_lights: None,
            transform: forge_core::Transform::IDENTITY,
            locked: false,
        })
    }

    fn world_asset_root(world: &mut World, placement: ManualPlacementProjection) -> Entity {
        world
            .spawn((
                WorldAssetRoot(Handle::<WorldAsset>::default()),
                placement,
                Visibility::Inherited,
            ))
            .id()
    }

    #[test]
    fn source_graph_contact_keeps_ancestor_attribution() {
        let mut world = World::new();
        let target_root = world.spawn(ModuleSourceGraph).id();
        let other_root = world.spawn(ModuleSourceGraph).id();
        let target_collider = world.spawn(ChildOf(target_root)).id();
        let other_collider = world.spawn(ChildOf(other_root)).id();
        let ground = world.spawn_empty().id();

        let mut parents_state = world.query::<&ChildOf>();
        let mut roots_state = world.query::<&ModuleSourceGraph>();
        let parents = parents_state.query(&world);
        let roots = roots_state.query(&world);

        assert_eq!(
            root_of(&parents, &roots, target_collider),
            Some(target_root)
        );
        assert_eq!(root_of(&parents, &roots, other_collider), Some(other_root));
        assert_eq!(root_of(&parents, &roots, ground), None);
    }

    #[test]
    fn target_center_uses_the_scaled_mesh_aabb_in_world_space() {
        use bevy_rapier3d::rapier::{
            geometry::{ColliderBuilder, ColliderSet},
            math::Pose,
        };

        let mut mesh = Collider::trimesh(
            vec![
                Vec3::new(8.0, -1.0, 20.0),
                Vec3::new(12.0, 3.0, 20.0),
                Vec3::new(8.0, 3.0, 24.0),
            ],
            vec![[0, 1, 2]],
        )
        .expect("valid offset triangle mesh");
        let scale = Vec3::new(2.0, 1.0, 0.5);
        mesh.set_scale(scale, 32);
        let pivot = Vec3::new(3.0, 2.0, -4.0);
        let pose = Pose::from_parts(pivot, Quat::from_rotation_y(PI * 0.5));
        let mut collider_set = ColliderSet::new();
        let handle = collider_set.insert(
            ColliderBuilder::new(mesh.raw.clone())
                .position(pose)
                .build(),
        );
        let second_handle = collider_set.insert(
            ColliderBuilder::new(Collider::cuboid(1.0, 1.0, 1.0).raw)
                .position(Pose::from_parts(Vec3::new(-60.0, 0.0, 0.0), Quat::IDENTITY))
                .build(),
        );
        let rapier_collider = collider_set.get(handle).expect("inserted collider");
        let second_collider = collider_set
            .get(second_handle)
            .expect("inserted second collider");
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let mesh_entity = world.spawn_empty().id();
        let second_entity = world.spawn_empty().id();
        let mut bounds_by_root = BTreeMap::new();

        include_collider_bounds(&mut bounds_by_root, root, mesh_entity, rapier_collider);
        include_collider_bounds(&mut bounds_by_root, root, second_entity, second_collider);

        let bounds = bounds_by_root
            .get(&root)
            .expect("attributed collider bounds");
        let center = bounds.center();
        assert_eq!(bounds.collider_count, 2);
        assert!((center.x + 23.0).abs() < 1.0e-4);
        assert!((center.y - 2.0).abs() < 1.0e-4);
        assert!((center.z + 13.5).abs() < 1.0e-4);
        assert!(center.distance(pivot) > 25.0);
        assert_ne!(center, pivot);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Constructs the colliders for one scene and compares the resulting ray hits."
    )]
    fn ordinary_target_raycast_skips_arch_opening_and_other_instances() {
        use bevy::{ecs::system::SystemState, time::TimeUpdateStrategy};
        use bevy_rapier3d::prelude::{NoUserData, RapierPhysicsPlugin};
        use std::time::Duration;

        let target_id = EntityId::deterministic("placement-walk/raycast-target");
        let other_id = EntityId::deterministic("placement-walk/raycast-other");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule(),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));

        let target_root = world_asset_root(app.world_mut(), manual_projection(target_id, "target"));
        let other_root = world_asset_root(app.world_mut(), manual_projection(other_id, "other"));
        let duplicate_id_root = world_asset_root(
            app.world_mut(),
            manual_projection(target_id, "duplicate target id"),
        );
        let left_post = app
            .world_mut()
            .spawn((
                ChildOf(target_root),
                Collider::cuboid(0.5, 2.0, 0.75),
                Transform::from_xyz(0.0, 1.0, -2.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        let right_post = app
            .world_mut()
            .spawn((
                ChildOf(target_root),
                Collider::cuboid(0.5, 2.0, 0.75),
                Transform::from_xyz(0.0, 1.0, 2.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        let other_placement = app
            .world_mut()
            .spawn((
                ChildOf(other_root),
                Collider::cuboid(0.4, 0.4, 0.4),
                Transform::from_xyz(0.0, 1.0, 0.0),
                ManualPlacementCollision(other_id),
            ))
            .id();
        let duplicate_instance = app
            .world_mut()
            .spawn((
                ChildOf(duplicate_id_root),
                Collider::cuboid(0.4, 0.4, 0.4),
                Transform::from_xyz(0.0, 1.0, 0.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        let ground = app
            .world_mut()
            .spawn((
                Collider::cuboid(10.0, 0.5, 10.0),
                Transform::from_xyz(0.0, -0.5, 0.0),
            ))
            .id();
        for _ in 0..3 {
            app.update();
        }

        let target_collider_entities = {
            let world = app.world_mut();
            let mut parents_state = world.query::<&ChildOf>();
            let mut graph_roots_state = world.query::<&ModuleSourceGraph>();
            let mut world_roots_state = world.query_filtered::<
                &ManualPlacementProjection,
                (With<WorldAssetRoot>, Without<ModuleSourceGraph>),
            >();
            let mut collider_state =
                world.query::<(Entity, &Collider, Option<&ManualPlacementCollision>)>();
            let parents = parents_state.query(world);
            let graph_roots = graph_roots_state.query(world);
            let world_roots = world_roots_state.query(world);
            let colliders = collider_state.query(world);
            colliders
                .iter()
                .filter_map(|(entity, _, collision)| {
                    (attributed_collider_root(
                        &parents,
                        &graph_roots,
                        &world_roots,
                        entity,
                        collision,
                    ) == Some(target_root))
                    .then_some(entity)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(target_collider_entities.len(), 2);
        assert!(target_collider_entities.contains(&left_post));
        assert!(target_collider_entities.contains(&right_post));
        assert!(!target_collider_entities.contains(&other_placement));
        assert!(!target_collider_entities.contains(&duplicate_instance));
        assert!(!target_collider_entities.contains(&ground));

        let target = WalkTarget {
            entity: target_root,
            placement_id: target_id,
            kind: WalkTargetKind::WorldAsset,
            id: target_id.to_string(),
            name: "arch".to_owned(),
            position: [0.0; 3],
            collider_count: target_collider_entities.len(),
            collider_center: Some([0.0, 1.0, 0.0]),
            collider_bounds_min: Some([-0.5, -1.0, -2.75]),
            collider_bounds_max: Some([0.5, 3.0, 2.75]),
            collider_entities: target_collider_entities,
            raycast_count: 0,
            expected_collider_count: Some(2),
            raycast_attempted: false,
            raycast_aim: None,
            aim_hit_entity: None,
        };
        let start = Vec3::new(10.0, 1.0, 0.0);
        let mut state = SystemState::<ReadRapierContext>::new(app.world_mut());
        let contexts = state.get(app.world_mut()).expect("Rapier context");
        let context = contexts.single().expect("single Rapier context");
        let only_target_instance = |candidate| target.collider_entities.contains(&candidate);
        assert!(
            context
                .cast_ray(
                    start,
                    Vec3::NEG_X,
                    10.0,
                    true,
                    QueryFilter::default().predicate(&only_target_instance),
                )
                .is_none()
        );

        let (impact, raycast_count) = raycast_target_impact(&context, &target, start, 20.0);
        assert!(raycast_count > 0);
        assert!(raycast_count <= MAX_TARGET_RAYCASTS);
        let (impact, collider) =
            impact.expect("side post is reachable by a height-matched target ray");
        assert!(target.collider_entities.contains(&collider));
        assert!(impact.x.abs() <= 0.50001, "impact: {impact:?}");
        assert!(impact.z.abs() >= 1.25);
        assert!((impact.y - start.y).abs() < 1.0e-5);
    }

    #[test]
    fn ordinary_target_raycast_reaches_surface_beyond_bounds_center() {
        use bevy::{ecs::system::SystemState, time::TimeUpdateStrategy};
        use bevy_rapier3d::prelude::{NoUserData, RapierPhysicsPlugin};
        use std::time::Duration;

        let target_id = EntityId::deterministic("placement-walk/raycast-far-side");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule(),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));

        let target_root =
            world_asset_root(app.world_mut(), manual_projection(target_id, "far side"));
        let far_wall = app
            .world_mut()
            .spawn((
                ChildOf(target_root),
                Collider::cuboid(0.2, 0.5, 2.0),
                Transform::from_xyz(-3.8, 1.0, 0.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        let distant_bounds_witness = app
            .world_mut()
            .spawn((
                ChildOf(target_root),
                Collider::cuboid(0.2, 0.5, 1.0),
                Transform::from_xyz(4.0, 1.0, 30.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        for _ in 0..3 {
            app.update();
        }

        let target = WalkTarget {
            entity: target_root,
            placement_id: target_id,
            kind: WalkTargetKind::WorldAsset,
            id: target_id.to_string(),
            name: "far-side wall".to_owned(),
            position: [0.0; 3],
            collider_count: 2,
            collider_center: Some([0.1, 1.0, 14.5]),
            collider_bounds_min: Some([-4.0, 0.5, -2.0]),
            collider_bounds_max: Some([4.2, 1.5, 31.0]),
            collider_entities: vec![far_wall, distant_bounds_witness],
            raycast_count: 0,
            expected_collider_count: Some(2),
            raycast_attempted: false,
            raycast_aim: None,
            aim_hit_entity: None,
        };
        let start = Vec3::new(10.0, 1.0, 0.0);
        let mut state = SystemState::<ReadRapierContext>::new(app.world_mut());
        let contexts = state.get(app.world_mut()).expect("Rapier context");
        let context = contexts.single().expect("single Rapier context");
        let only_target_instance = |candidate| target.collider_entities.contains(&candidate);

        assert!(
            context
                .cast_ray(
                    start,
                    Vec3::NEG_X,
                    10.0,
                    true,
                    QueryFilter::default().predicate(&only_target_instance),
                )
                .is_none()
        );

        let (impact, raycast_count) = raycast_target_impact(&context, &target, start, 20.0);
        assert!(raycast_count <= MAX_TARGET_RAYCASTS);
        let (impact, collider) = impact.expect("the far-side surface is within the same range");
        assert_eq!(collider, far_wall);
        assert!(
            impact.x < target.collider_center.unwrap()[0],
            "impact: {impact:?}"
        );
        assert!((impact.x + 3.6).abs() < 0.01, "impact: {impact:?}");
        assert!(impact.z.abs() < 1.0e-5, "impact: {impact:?}");
        assert!((impact.y - start.y).abs() < 1.0e-5);
        assert!(raycast_count < MAX_TARGET_RAYCASTS);
    }

    fn record(
        name: &str,
        contact: bool,
        reduction: f32,
        before: bool,
        deepest: Option<f32>,
    ) -> WalkRecord {
        WalkRecord {
            id: name.into(),
            name: name.into(),
            contact,
            contact_ticks: u32::from(contact),
            max_forward_reduction: reduction,
            contact_before_center: before,
            deepest_contact_m: deepest,
            ..default()
        }
    }

    #[test]
    fn summary_requires_contact_constraint_and_no_tunneling() {
        let passed = summarize(&[
            record("a", true, 0.4, true, Some(0.0)),
            record("b", true, 0.1, true, None),
        ]);
        assert!(passed.passed);
        assert_eq!((passed.contacted, passed.constrained), (2, 2));

        let tunneled = summarize(&[
            record("a", true, 0.4, true, None),
            record("b", true, 0.4, false, None),
        ]);
        assert!(!tunneled.passed);
        assert_eq!(tunneled.tunneled, vec!["b".to_owned()]);

        let penetration = summarize(&[record("a", true, 0.4, true, Some(-0.002))]);
        assert!(!penetration.passed);
        assert_eq!(penetration.penetrated, 1);

        let missed = summarize(&[record("a", false, 0.0, false, None)]);
        assert!(!missed.passed);
        assert_eq!(missed.missed, vec!["a".to_owned()]);
    }

    #[test]
    fn angles_wrap_to_the_short_way_round() {
        assert!((wrap_angle(3.0 * PI) + PI).abs() < 1.0e-6);
        assert!((wrap_angle(-3.0 * PI) + PI).abs() < 1.0e-6);
        assert!((wrap_angle(0.25) - 0.25).abs() < 1.0e-6);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Compares matching and nonmatching placement identities within one contact scene."
    )]
    fn ordinary_contact_requires_the_exact_collision_placement_and_instance() {
        let target_id = EntityId::deterministic("placement-walk/target");
        let other_id = EntityId::deterministic("placement-walk/other");
        let mut world = World::new();
        let target_root = world_asset_root(&mut world, manual_projection(target_id, "target"));
        let other_root = world_asset_root(&mut world, manual_projection(other_id, "other"));
        let duplicate_id_root = world_asset_root(
            &mut world,
            manual_projection(target_id, "duplicate target id"),
        );
        let target_collider = world
            .spawn((
                ChildOf(target_root),
                Collider::cuboid(1.0, 1.0, 1.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        let other_collider = world
            .spawn((
                ChildOf(other_root),
                Collider::cuboid(1.0, 1.0, 1.0),
                ManualPlacementCollision(other_id),
            ))
            .id();
        let duplicate_id_collider = world
            .spawn((
                ChildOf(duplicate_id_root),
                Collider::cuboid(1.0, 1.0, 1.0),
                ManualPlacementCollision(target_id),
            ))
            .id();
        let ground = world.spawn(Collider::cuboid(8.0, 0.5, 8.0)).id();
        let target = WalkTarget {
            entity: target_root,
            placement_id: target_id,
            kind: WalkTargetKind::WorldAsset,
            id: target_id.to_string(),
            name: "target".to_owned(),
            position: [0.0; 3],
            collider_count: 1,
            collider_center: None,
            collider_bounds_min: None,
            collider_bounds_max: None,
            collider_entities: vec![target_collider],
            raycast_count: 0,
            expected_collider_count: Some(1),
            raycast_attempted: false,
            raycast_aim: None,
            aim_hit_entity: None,
        };

        let mut parents_state = world.query::<&ChildOf>();
        let mut root_state = world.query_filtered::<
            &ManualPlacementProjection,
            (With<WorldAssetRoot>, Without<ModuleSourceGraph>),
        >();
        let mut source_graph_state = world.query::<&ModuleSourceGraph>();
        let parents = parents_state.query(&world);
        let roots = root_state.query(&world);
        let source_graph_roots = source_graph_state.query(&world);

        let target_marker = world.get::<ManualPlacementCollision>(target_collider);
        assert_eq!(
            attributed_collider_root(
                &parents,
                &source_graph_roots,
                &roots,
                target_collider,
                target_marker,
            ),
            Some(target_root)
        );
        let target_owner = world_asset_root_of(&parents, &roots, target_collider, target_marker);
        assert!(ordinary_collision_matches_target(
            &target,
            target_marker,
            target_owner
        ));

        let other_marker = world.get::<ManualPlacementCollision>(other_collider);
        assert_eq!(
            attributed_collider_root(
                &parents,
                &source_graph_roots,
                &roots,
                other_collider,
                other_marker,
            ),
            Some(other_root)
        );
        let other_owner = world_asset_root_of(&parents, &roots, other_collider, other_marker);
        assert!(!ordinary_collision_matches_target(
            &target,
            other_marker,
            other_owner
        ));

        let duplicate_marker = world.get::<ManualPlacementCollision>(duplicate_id_collider);
        assert_eq!(
            attributed_collider_root(
                &parents,
                &source_graph_roots,
                &roots,
                duplicate_id_collider,
                duplicate_marker,
            ),
            Some(duplicate_id_root)
        );
        let duplicate_owner =
            world_asset_root_of(&parents, &roots, duplicate_id_collider, duplicate_marker);
        assert_eq!(duplicate_owner, Some((duplicate_id_root, target_id)));
        assert!(!ordinary_collision_matches_target(
            &target,
            duplicate_marker,
            duplicate_owner
        ));

        let ground_owner = world_asset_root_of(&parents, &roots, ground, None);
        assert_eq!(
            attributed_collider_root(&parents, &source_graph_roots, &roots, ground, None,),
            None
        );
        assert_eq!(ground_owner, None);
        assert!(!ordinary_collision_matches_target(
            &target,
            None,
            ground_owner
        ));
    }
}
