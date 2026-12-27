//! Runtime-only kinematic motion for actors reacting to an observed danger.
//!
//! The domain owns the `fleeing` state.  This adapter only turns that state
//! into a governed destination after rechecking source/range/line of sight.
//! Landmass plans the route; only the existing Rapier KCC resolves movement.
//! Authored patrol destinations use the same generic route/physical adapter.

use super::{GameplayRuntime, engine};
use crate::navigation::NavigationRuntime;
use crate::{DomainEntityId, PlayerSimulationReady};
use bevy::prelude::*;
use bevy_rapier3d::{
    control::{CharacterAutostep, CharacterLength, KinematicCharacterController},
    prelude::{
        KinematicCharacterControllerOutput, QueryFilter, QueryFilterFlags, RapierContext,
        ReadRapierContext,
    },
};

/// The authored NPC mesh and collider share a 0.35 m radius and 0.60 m
/// half-segment: the resulting capsule is 1.90 m high and is centred on the
/// authored actor position (the Studio actor form supplies its ground offset).
pub(crate) const NPC_CAPSULE_RADIUS_M: f32 = 0.35;
pub(crate) const NPC_CAPSULE_HALF_SEGMENT_M: f32 = 0.60;

const NPC_GRAVITY_MPS2: f32 = -9.81;

/// Runtime-only marker for an authored non-player actor projected with the
/// generic danger-motion adapter.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DangerMotionActor;

/// Kinematic state kept outside the authored/game-save model.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DangerMotionState {
    pub vertical_velocity_mps: f32,
    pub grounded: bool,
    pub effective_translation: Vec3,
    pub collision_count: usize,
    /// Request captured before Rapier consumes controller.translation.
    pub requested_translation: Option<Vec3>,
    /// Set only after a `KCCOutput` changed in the completed physical step.
    pub feedback_current: bool,
    /// A provider-verified escape destination, used as next tick's intent.
    pub escape_target: Option<Vec3>,
    /// Ephemeral last physically observed hostile position; never serialized.
    pub pursuit_memory: forge_gameplay::PursuitMemory,
}

type DangerActors<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static DomainEntityId,
        &'static Transform,
        &'static mut KinematicCharacterController,
        &'static mut DangerMotionState,
    ),
    With<DangerMotionActor>,
>;

struct EscapeRequest {
    actor: forge_core::EntityId,
    entity: Entity,
    center: Vec3,
    direction: Vec3,
    distance: f32,
}

/// A neutral, human-scale KCC profile.  Gravity is supplied by `drive`, so
/// the Rapier body remains kinematic and obstacle collisions remain visible in
/// `KinematicCharacterControllerOutput`.
pub(crate) fn npc_controller_for(
    profile: crate::navigation::AgentProfile,
) -> KinematicCharacterController {
    KinematicCharacterController {
        up: Vec3::Y,
        offset: CharacterLength::Absolute(0.01),
        slide: true,
        autostep: Some(CharacterAutostep {
            max_height: CharacterLength::Absolute(profile.step_m),
            min_width: CharacterLength::Absolute(profile.radius_m),
            include_dynamic_bodies: false,
        }),
        max_slope_climb_angle: profile.max_slope_radians,
        min_slope_slide_angle: (profile.max_slope_radians + 5.0_f32.to_radians())
            .min(std::f32::consts::FRAC_PI_2),
        snap_to_ground: Some(CharacterLength::Absolute(profile.snap_m)),
        filter_flags: QueryFilterFlags::EXCLUDE_SENSORS,
        ..default()
    }
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::type_complexity,
    reason = "the actuator reads the runtime state and writes one KCC request per projected actor"
)]
pub(super) fn drive(
    time: Res<Time<Fixed>>,
    ready: Option<Res<PlayerSimulationReady>>,
    runtime: Res<GameplayRuntime>,
    mut navigation: ResMut<NavigationRuntime>,
    rapier: ReadRapierContext,
    mut actors: DangerActors,
    mut timing: Option<ResMut<crate::playtest_timing::PlaytestTiming>>,
) {
    let _timing_scope = crate::playtest_timing::TimingScope::new(
        timing.as_deref_mut(),
        crate::playtest_timing::TimingPhase::NpcDrive,
    );
    let valid_simulation = runtime.is_ready() && ready.is_none_or(|ready| ready.0);
    let context = valid_simulation.then(|| rapier.single().ok()).flatten();
    let delta_seconds = time.timestep().as_secs_f32();
    let mut blocked_escape_candidates = Vec::new();

    for (entity, domain, transform, mut controller, mut motion) in &mut actors {
        let Some(actor) = runtime.session.state().actors.get(&domain.0) else {
            stop(&mut controller, &mut motion);
            continue;
        };
        if !valid_simulation || !actor.active || actor.vitality == 0 {
            navigation.disable_actor(domain.0, transform.translation);
            stop(&mut controller, &mut motion);
            continue;
        }

        let direction = context
            .as_ref()
            .and_then(|context| {
                flee_direction(&runtime, context, entity, domain.0, transform.translation)
            })
            .unwrap_or(Vec3::ZERO);
        let patrol = runtime
            .session
            .document()
            .actor(domain.0)
            .map(|actor| &actor.patrol);
        let candidate = runtime.session.pursuit_candidate(domain.0);
        let seen = candidate.as_ref().is_some_and(|candidate| {
            pursuit_visible(
                &runtime,
                context.as_ref(),
                entity,
                transform.translation,
                candidate,
            )
        });
        let pursuit = motion
            .pursuit_memory
            .update(candidate, seen, time.timestep())
            .map(engine);
        let patrolling = direction == Vec3::ZERO && pursuit.is_none();
        let target = if direction == Vec3::ZERO {
            motion.escape_target = None;
            pursuit.or_else(|| {
                patrol
                    .filter(|points| !points.is_empty())
                    .map(|points| engine(points[navigation.patrol_index(domain.0) % points.len()]))
            })
        } else {
            context.as_ref().and_then(|context| {
                let distance = runtime.session.document().profile.flee_distance_m();
                blocked_escape_candidates.push(EscapeRequest {
                    actor: domain.0,
                    entity,
                    center: transform.translation,
                    direction,
                    distance,
                });
                flee_goal(
                    context,
                    entity,
                    &mut motion,
                    transform.translation,
                    direction,
                    distance,
                    navigation.profile().height_m,
                )
            })
        };
        if patrolling
            && let Some(target) = target
            && transform.translation.distance(target) < 0.25
        {
            navigation.advance_patrol(domain.0, patrol.map_or(0, Vec::len));
        }
        record_navigation_intent(
            &mut navigation,
            domain.0,
            transform.translation,
            &mut motion,
            &mut controller,
            target,
            delta_seconds,
        );
    }
    finish_drive(
        &runtime,
        &mut navigation,
        &mut actors,
        context.as_ref(),
        blocked_escape_candidates,
        valid_simulation,
        delta_seconds,
    );
}

fn finish_drive(
    runtime: &GameplayRuntime,
    navigation: &mut NavigationRuntime,
    actors: &mut DangerActors,
    context: Option<&RapierContext>,
    blocked_escape_candidates: Vec<EscapeRequest>,
    valid_simulation: bool,
    delta_seconds: f32,
) {
    navigation.tick(delta_seconds);
    select_escape_targets(navigation, actors, context, blocked_escape_candidates);
    apply_navigation_motion(runtime, navigation, actors, valid_simulation, delta_seconds);
}

fn record_navigation_intent(
    navigation: &mut NavigationRuntime,
    actor: forge_core::EntityId,
    position: Vec3,
    motion: &mut DangerMotionState,
    controller: &mut KinematicCharacterController,
    target: Option<Vec3>,
    delta_seconds: f32,
) {
    let actual = if delta_seconds > 0.0 {
        motion.effective_translation / delta_seconds
    } else {
        Vec3::ZERO
    };
    navigation.intent(
        actor,
        position,
        actual,
        target,
        (motion.grounded, motion.collision_count),
        true,
    );
    controller.translation = None;
    motion.requested_translation = None;
    motion.feedback_current = false;
}

fn pursuit_visible(
    runtime: &GameplayRuntime,
    context: Option<&RapierContext>,
    observer: Entity,
    position: Vec3,
    candidate: &forge_gameplay::PursuitCandidate,
) -> bool {
    let target = engine(candidate.position);
    target.is_finite()
        && candidate.range_m.is_finite()
        && candidate.range_m >= 0.0
        && position.distance(target) <= candidate.range_m
        && context.is_some_and(|context| {
            runtime
                .entities
                .get(&candidate.subject)
                .is_some_and(|target_entity| {
                    visible_pursuit_target(context, position, target, observer, *target_entity)
                })
        })
}

fn apply_navigation_motion(
    runtime: &GameplayRuntime,
    navigation: &NavigationRuntime,
    actors: &mut DangerActors,
    valid_simulation: bool,
    delta_seconds: f32,
) {
    for (_, domain, _, mut controller, mut motion) in actors {
        let available = valid_simulation
            && runtime
                .session
                .state()
                .actors
                .get(&domain.0)
                .is_some_and(|actor| actor.active && actor.vitality > 0);
        if !available {
            stop(&mut controller, &mut motion);
            continue;
        }
        apply_motion(
            &mut controller,
            &mut motion,
            navigation.desired(domain.0),
            delta_seconds,
            navigation.profile().speed_mps,
        );
    }
}

fn select_escape_targets(
    navigation: &mut NavigationRuntime,
    actors: &mut DangerActors,
    context: Option<&RapierContext>,
    requests: Vec<EscapeRequest>,
) {
    let Some(context) = context else {
        return;
    };
    for request in requests {
        if navigation.needs_escape_search(request.actor)
            && let Some(target) = navigation.reachable_escape_goal(
                request.actor,
                &escape_candidates(
                    context,
                    request.entity,
                    request.center,
                    request.direction,
                    request.distance,
                    navigation.profile().height_m,
                ),
            )
            && let Some((_, _, _, _, mut motion)) = actors
                .iter_mut()
                .find(|(_, domain, _, _, _)| domain.0 == request.actor)
        {
            motion.escape_target = Some(target);
        }
    }
}

fn flee_goal(
    context: &RapierContext,
    actor: Entity,
    motion: &mut DangerMotionState,
    center: Vec3,
    direction: Vec3,
    distance: f32,
    height_m: f32,
) -> Option<Vec3> {
    let away = motion
        .escape_target
        .map(|target| (target - center).with_y(0.0));
    if away
        .is_some_and(|away| away.length() < 0.25 || away.normalize_or_zero().dot(direction) < 0.2)
    {
        motion.escape_target = None;
    }
    motion
        .escape_target
        .or_else(|| flee_target(context, actor, center + direction * distance, height_m))
}

fn apply_motion(
    controller: &mut KinematicCharacterController,
    motion: &mut DangerMotionState,
    desired: Vec3,
    delta_seconds: f32,
    speed_mps: f32,
) {
    let horizontal = desired.clamp_length_max(speed_mps);
    if motion.grounded && motion.vertical_velocity_mps < 0.0 {
        motion.vertical_velocity_mps = 0.0;
    }
    motion.vertical_velocity_mps += NPC_GRAVITY_MPS2 * delta_seconds;
    if !motion.vertical_velocity_mps.is_finite() {
        stop(controller, motion);
        return;
    }
    controller.slide =
        horizontal != Vec3::ZERO || !motion.grounded || motion.vertical_velocity_mps > 0.0;
    controller.translation =
        Some(horizontal * delta_seconds + Vec3::Y * motion.vertical_velocity_mps * delta_seconds);
    motion.requested_translation = controller.translation;
}

fn escape_candidates(
    context: &RapierContext,
    actor: Entity,
    center: Vec3,
    away: Vec3,
    distance: f32,
    height_m: f32,
) -> Vec<Vec3> {
    [0.0_f32, 30.0, -30.0, 60.0, -60.0, 75.0, -75.0]
        .into_iter()
        .map(|angle| center + Quat::from_rotation_y(angle.to_radians()) * away * distance)
        .chain(std::iter::once(center + away * distance * 0.5))
        .filter_map(|candidate| flee_target(context, actor, candidate, height_m))
        .collect()
}

fn flee_target(
    context: &RapierContext,
    actor: Entity,
    candidate: Vec3,
    height_m: f32,
) -> Option<Vec3> {
    let origin = candidate + Vec3::Y * 4.0;
    let filter = QueryFilter {
        flags: QueryFilterFlags::EXCLUDE_SENSORS
            | QueryFilterFlags::EXCLUDE_DYNAMIC
            | QueryFilterFlags::EXCLUDE_KINEMATIC,
        ..default()
    }
    .exclude_collider(actor);
    let (_, distance) = context.cast_ray(origin, Vec3::NEG_Y, 8.0, true, filter)?;
    Some(origin - Vec3::Y * distance + Vec3::Y * (height_m * 0.5))
}

fn stop(controller: &mut KinematicCharacterController, motion: &mut DangerMotionState) {
    controller.translation = None;
    motion.vertical_velocity_mps = 0.0;
    motion.grounded = false;
    motion.effective_translation = Vec3::ZERO;
    motion.collision_count = 0;
    motion.requested_translation = None;
    motion.feedback_current = false;
    motion.escape_target = None;
    motion.pursuit_memory = forge_gameplay::PursuitMemory::default();
}

/// Update grounded/collision evidence after Rapier writeback.  The next
/// drive step then applies gravity from the observed support state.
pub(super) fn observe(
    mut actors: Query<
        (
            &mut DangerMotionState,
            Option<Ref<KinematicCharacterControllerOutput>>,
        ),
        With<DangerMotionActor>,
    >,
) {
    for (mut motion, output) in &mut actors {
        motion.feedback_current = false;
        let Some(output) = output.filter(|output| {
            output.is_changed()
                && motion
                    .requested_translation
                    .is_some_and(|request| request.abs_diff_eq(output.desired_translation, 1.0e-6))
        }) else {
            motion.grounded = false;
            motion.effective_translation = Vec3::ZERO;
            motion.collision_count = 0;
            continue;
        };
        motion.feedback_current = true;
        motion.grounded = output.grounded;
        motion.effective_translation = output.effective_translation;
        motion.collision_count = output.collisions.len();
        if motion.grounded && motion.vertical_velocity_mps < 0.0 {
            motion.vertical_velocity_mps = 0.0;
        }
    }
}

fn flee_direction(
    runtime: &GameplayRuntime,
    context: &RapierContext,
    actor_entity: Entity,
    actor_id: forge_core::EntityId,
    actor_position: Vec3,
) -> Option<Vec3> {
    if !actor_position.is_finite() {
        return Some(Vec3::ZERO);
    }
    let actor_state = runtime.session.state().actors.get(&actor_id)?;
    if !actor_state.fleeing {
        return Some(Vec3::ZERO);
    }
    let actor_definition = runtime.session.document().actor(actor_id)?;
    if !actor_definition.flees_danger {
        return Some(Vec3::ZERO);
    }
    let range = runtime.session.document().profile.interaction_range_m;
    if !range.is_finite() || range < 0.0 {
        return Some(Vec3::ZERO);
    }
    let range_squared = range * range;
    let mut direction = Vec3::ZERO;
    for (object_id, object_state) in &runtime.session.state().objects {
        if object_state.destroyed
            || object_state.consumed
            || !(object_state.burning || (object_state.released && object_state.in_motion))
        {
            continue;
        }
        let source_position = engine(object_state.position);
        let delta = actor_position - source_position;
        if !delta.is_finite() || delta.length_squared() > range_squared {
            continue;
        }
        let Some(source_entity) = runtime.entities.get(object_id).copied() else {
            continue;
        };
        if !visible(
            context,
            actor_position,
            source_position,
            actor_entity,
            source_entity,
        ) {
            continue;
        }
        direction += delta.with_y(0.0).normalize_or_zero();
    }
    Some(direction.normalize_or_zero())
}

fn visible(
    context: &RapierContext,
    origin: Vec3,
    target: Vec3,
    exclude: Entity,
    expected: Entity,
) -> bool {
    let delta = target - origin;
    let distance = delta.length();
    if distance <= 0.001 {
        return true;
    }
    context
        .cast_ray(
            origin,
            delta / distance,
            distance,
            true,
            QueryFilter::default().exclude_collider(exclude),
        )
        .is_none_or(|(hit, _)| hit == expected)
}

/// A missing or stale projected target is not a sighting. Require the ray to
/// hit the target collider rather than treating an empty ray as visibility.
fn visible_pursuit_target(
    context: &RapierContext,
    origin: Vec3,
    target: Vec3,
    observer: Entity,
    expected: Entity,
) -> bool {
    let delta = target - origin;
    let distance = delta.length();
    if !distance.is_finite() || distance <= 0.001 {
        return false;
    }
    context
        .cast_ray(
            origin,
            delta / distance,
            distance,
            true,
            QueryFilter::default().exclude_collider(observer),
        )
        .is_some_and(|(hit, _)| hit == expected)
}
