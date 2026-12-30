//! Runtime-only kinematic motion for actors reacting to an observed danger.
//!
//! The domain owns the `fleeing` state.  This adapter only turns that state
//! into a governed destination after rechecking source/range/line of sight.
//! Landmass plans the route; only the existing Rapier KCC resolves movement.
//! Authored patrol destinations use the same generic route/physical adapter.

use super::{GameplayRuntime, engine};
use crate::navigation::NavigationRuntime;
use crate::{DomainEntityId, PlayerSimulationReady};
use bevy::{ecs::system::SystemParam, prelude::*};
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

/// Current ephemeral intent of an authored follower.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FollowStatus {
    #[default]
    Idle,
    Following,
    Waiting,
}

/// Kinematic state kept outside the authored/game-save model.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DangerMotionState {
    /// Next permitted physical attack, measured by the authoritative clock.
    pub next_tactical_attack_ns: u64,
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
    /// Transient follower state for player-facing explanations.
    pub follow_status: FollowStatus,
    pub follow_blocked_seconds: f32,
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

/// Installed only for a native observation run. The actuator populates the
/// batch from the actual raycasts and goals, without a second physics query.
#[derive(Resource, Default)]
pub(crate) struct PursuitSamples {
    pub(crate) tick: u64,
    pub(crate) step_ns: u128,
    pub(crate) actors: Vec<PursuitSample>,
}

impl PursuitSamples {
    fn begin(&mut self, tick: u64, step: std::time::Duration) -> &mut Vec<PursuitSample> {
        self.tick = tick;
        self.step_ns = step.as_nanos();
        self.actors.clear();
        &mut self.actors
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum NpcIntent {
    Escape,
    Pursue,
    Follow,
    Patrol,
    Idle,
}

#[derive(serde::Serialize)]
pub(crate) struct PursuitSample {
    pub(crate) actor: forge_core::EntityId,
    subject: Option<forge_core::EntityId>,
    cause: Option<forge_core::CommandId>,
    visible: bool,
    target: Option<forge_core::Vec3>,
    remaining_ms: Option<u128>,
    intent: NpcIntent,
    goal: Option<forge_core::Vec3>,
    position: forge_core::Vec3,
}

#[derive(SystemParam)]
pub(super) struct FollowContext<'w> {
    timing: Option<ResMut<'w, crate::playtest_timing::PlaytestTiming>>,
    samples: Option<ResMut<'w, PursuitSamples>>,
    player_motion: Option<Res<'w, crate::amphibious_player::AmphibiousPlayerState>>,
}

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
    mut runtime: ResMut<GameplayRuntime>,
    mut navigation: ResMut<NavigationRuntime>,
    rapier: ReadRapierContext,
    mut actors: DangerActors,
    mut context_inputs: FollowContext,
) {
    let _timing_scope = crate::playtest_timing::TimingScope::new(
        context_inputs.timing.as_deref_mut(),
        crate::playtest_timing::TimingPhase::NpcDrive,
    );
    let valid_simulation = runtime.is_ready() && ready.is_none_or(|ready| ready.0);
    let context = valid_simulation.then(|| rapier.single().ok()).flatten();
    let delta_seconds = time.timestep().as_secs_f32();
    let follows_player = runtime
        .session
        .document()
        .simulation
        .as_ref()
        .is_some_and(|simulation| !simulation.player_followers.is_empty());
    let mut follow = FollowInput {
        samples: context_inputs
            .samples
            .as_deref_mut()
            .map(|batch| batch.begin(runtime.session.state().tick, time.timestep())),
        blocked_routes: if follows_player {
            blocked_follow_routes(&navigation)
        } else {
            std::collections::BTreeSet::default()
        },
        player_feet: follows_player
            .then(|| following_player_feet(&runtime, context_inputs.player_motion.as_deref()))
            .flatten(),
        step: time.timestep(),
        escapes: Vec::new(),
    };

    let mut tactical_attacks = Vec::new();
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

        if let (Some(context), Some(forge_gameplay::TacticalOrder::Attack { target }), Some(now)) = (
            context.as_ref(),
            runtime.session.tactical_order(domain.0),
            runtime
                .session
                .state()
                .simulation
                .as_ref()
                .map(|simulation| simulation.elapsed_ns),
        ) && now >= motion.next_tactical_attack_ns
            && let (Some(target_entity), Some(target_state)) = (
                runtime.entities.get(&target),
                runtime.session.state().actors.get(&target),
            )
        {
            let observation = super::observe_character_target(
                context,
                entity,
                *target_entity,
                engine(target_state.position),
                &controller,
                None,
            );
            if observation.line_of_sight && observation.confirmed_contact {
                tactical_attacks.push((domain.0, target, now, observation));
                motion.next_tactical_attack_ns = now.saturating_add(1_000_000_000);
            }
        }

        let (target, advance_patrol) = actor_goal(
            &runtime,
            &navigation,
            context.as_ref(),
            (entity, domain.0, transform.translation),
            &mut motion,
            &mut follow,
        );
        if let Some(count) = advance_patrol {
            navigation.advance_patrol(domain.0, count);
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
    execute_tactical_attacks(&mut runtime, context.as_ref(), tactical_attacks);
    finish_drive(
        &runtime,
        &mut navigation,
        &mut actors,
        context.as_ref(),
        follow.escapes,
        valid_simulation,
        delta_seconds,
    );
}

fn execute_tactical_attacks(
    runtime: &mut GameplayRuntime,
    context: Option<&RapierContext>,
    tactical_attacks: Vec<(
        forge_core::EntityId,
        forge_core::EntityId,
        u64,
        forge_gameplay::ActionObservation,
    )>,
) {
    for (actor, target, now, observation) in tactical_attacks {
        let request = forge_gameplay::GameRequest {
            command_id: forge_core::CommandId::deterministic(format!(
                "tactical-attack/{actor}/{target}/{now}"
            )),
            expected_sequence: runtime.session.state().sequence,
            actor,
            action: forge_gameplay::GameAction::Attack { target },
        };
        let previous = runtime.session.state().sequence;
        let witnesses = context
            .and_then(|context| {
                runtime
                    .entities
                    .get(&runtime.session.document().player)
                    .map(|&player| {
                        super::simulation::faction_witnesses::collect(
                            runtime, context, player, &request,
                        )
                    })
            })
            .unwrap_or_default();
        if let Ok(receipt) =
            runtime
                .session
                .execute_with_witnesses(&request, observation, &witnesses)
            && receipt.sequence > previous
        {
            runtime.effects.extend(receipt.events);
        }
    }
}

struct FollowInput<'a> {
    samples: Option<&'a mut Vec<PursuitSample>>,
    blocked_routes: std::collections::BTreeSet<forge_core::EntityId>,
    player_feet: Option<Vec3>,
    step: std::time::Duration,
    escapes: Vec<EscapeRequest>,
}

fn follower_policy(
    runtime: &GameplayRuntime,
    id: forge_core::EntityId,
) -> Option<&forge_gameplay::PlayerFollowPolicy> {
    runtime
        .session
        .document()
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.player_followers.get(&id))
        .filter(|_| runtime.session.companion_recruited(id))
}

fn actor_goal(
    runtime: &GameplayRuntime,
    navigation: &NavigationRuntime,
    context: Option<&RapierContext>,
    actor: (Entity, forge_core::EntityId, Vec3),
    motion: &mut DangerMotionState,
    input: &mut FollowInput<'_>,
) -> (Option<Vec3>, Option<usize>) {
    let (entity, id, position) = actor;
    let direction = context
        .and_then(|context| flee_direction(runtime, context, entity, id, position))
        .unwrap_or(Vec3::ZERO);
    let patrol = runtime
        .session
        .document()
        .actor(id)
        .map(|actor| &actor.patrol);
    let candidate = runtime.session.pursuit_candidate(id);
    let seen = candidate
        .as_ref()
        .is_some_and(|candidate| pursuit_visible(runtime, context, entity, position, candidate));
    let sighting = motion.pursuit_memory.update(candidate, seen, input.step);
    let pursuit = sighting.map(engine);
    let follower = follower_policy(runtime, id);
    let order = runtime.session.tactical_order(id);
    let available = direction == Vec3::ZERO && pursuit.is_none();
    let patrolling = available && follower.is_none();
    let holding = matches!(order, Some(forge_gameplay::TacticalOrder::Hold));
    motion.follow_status = if available && follower.is_some() && !holding {
        FollowStatus::Following
    } else {
        FollowStatus::Idle
    };
    let follow_target = follower.and_then(|policy| {
        if holding {
            return None;
        }
        if let Some(forge_gameplay::TacticalOrder::Attack { target }) = order {
            return runtime
                .session
                .state()
                .actors
                .get(&target)
                .filter(|target| target.active && target.vitality > 0)
                .map(|target| engine(target.position));
        }
        input.player_feet.and_then(|feet| {
            follower_target(position, feet, navigation.profile(), policy.stop_distance_m)
        })
    });
    let target = if direction == Vec3::ZERO {
        motion.escape_target = None;
        pursuit.or_else(|| {
            if follower.is_some() {
                follow_target
            } else {
                patrol
                    .filter(|points| !points.is_empty())
                    .map(|points| engine(points[navigation.patrol_index(id) % points.len()]))
            }
        })
    } else {
        context.and_then(|context| {
            let distance = runtime.session.document().profile.flee_distance_m();
            input.escapes.push(EscapeRequest {
                actor: id,
                entity,
                center: position,
                direction,
                distance,
            });
            flee_goal(
                context,
                entity,
                motion,
                position,
                direction,
                distance,
                navigation.profile().height_m,
            )
        })
    };
    if let Some(samples) = &mut input.samples {
        samples.push(PursuitSample {
            actor: id,
            subject: candidate.map(|value| value.subject),
            cause: candidate.map(|value| value.cause),
            visible: seen,
            target: sighting,
            remaining_ms: motion
                .pursuit_memory
                .remaining()
                .map(|time| time.as_millis()),
            intent: npc_intent(direction, pursuit, follower.is_some(), target),
            goal: target.map(super::neutral),
            position: super::neutral(position),
        });
    }
    update_follow_wait(
        motion,
        target.is_some(),
        input.blocked_routes.contains(&id),
        input.step.as_secs_f32(),
    );
    let advance = (patrolling && target.is_some_and(|target| position.distance(target) < 0.25))
        .then(|| patrol.map_or(0, Vec::len));
    (target, advance)
}

fn npc_intent(
    direction: Vec3,
    pursuit: Option<Vec3>,
    following: bool,
    target: Option<Vec3>,
) -> NpcIntent {
    if direction != Vec3::ZERO {
        NpcIntent::Escape
    } else if pursuit.is_some() {
        NpcIntent::Pursue
    } else if following {
        NpcIntent::Follow
    } else if target.is_some() {
        NpcIntent::Patrol
    } else {
        NpcIntent::Idle
    }
}

fn blocked_follow_routes(
    navigation: &NavigationRuntime,
) -> std::collections::BTreeSet<forge_core::EntityId> {
    navigation
        .actors()
        .into_iter()
        .filter(|actor| {
            matches!(
                actor.status,
                crate::navigation::NavigationStatus::NoPath
                    | crate::navigation::NavigationStatus::OutsideMesh
            )
        })
        .map(|actor| actor.actor)
        .collect()
}

fn following_player_feet(
    runtime: &GameplayRuntime,
    motion: Option<&crate::amphibious_player::AmphibiousPlayerState>,
) -> Option<Vec3> {
    let player = runtime
        .session
        .state()
        .actors
        .get(&runtime.session.document().player)?;
    if !player.active || player.vitality == 0 {
        return None;
    }
    Some(motion.map_or_else(
        || {
            engine(player.position)
                - Vec3::Y * runtime.session.document().player_standing_height_m() * 0.5
        },
        |motion| motion.motion.position,
    ))
}

fn follower_target(
    actor_center: Vec3,
    player_feet: Vec3,
    profile: crate::navigation::AgentProfile,
    stop_distance_m: f32,
) -> Option<Vec3> {
    if !actor_center.is_finite() || !player_feet.is_finite() {
        return None;
    }
    let feet = actor_center - Vec3::Y * (profile.height_m * 0.5);
    // Leave enough room for both the NPC and the historical player capsule.
    let distance = stop_distance_m.max(profile.radius_m + 0.5);
    let delta = player_feet - feet;
    if delta.xz().length() <= distance && delta.y.abs() <= profile.step_m + 0.25 {
        None
    } else {
        Some(player_feet + Vec3::Y * (profile.height_m * 0.5))
    }
}

fn update_follow_wait(motion: &mut DangerMotionState, has_target: bool, no_route: bool, dt: f32) {
    let physically_blocked = motion.feedback_current
        && motion.collision_count > 0
        && motion.requested_translation.is_some_and(|requested| {
            let desired = requested.xz();
            desired.length_squared() > 1.0e-8
                && motion.effective_translation.xz().dot(desired) < desired.length_squared() * 0.1
        });
    if motion.follow_status != FollowStatus::Idle
        && has_target
        && (no_route || physically_blocked)
        && dt.is_finite()
        && dt > 0.0
    {
        motion.follow_blocked_seconds = (motion.follow_blocked_seconds + dt).min(60.0);
    } else {
        motion.follow_blocked_seconds = 0.0;
    }
    if motion.follow_status != FollowStatus::Idle {
        motion.follow_status = if motion.follow_blocked_seconds >= 1.0 {
            FollowStatus::Waiting
        } else {
            FollowStatus::Following
        };
    }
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
    motion.follow_status = FollowStatus::Idle;
    motion.follow_blocked_seconds = 0.0;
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

#[cfg(test)]
mod follow_tests {
    use super::*;

    #[test]
    fn pursuit_trace_keeps_escape_priority_and_drops_the_previous_step() {
        let mut batch = PursuitSamples::default();
        let delta = std::time::Duration::from_millis(20);
        let target = Some(Vec3::X);
        let destination = Some(Vec3::NEG_X);
        batch.begin(8, delta).push(PursuitSample {
            actor: forge_core::EntityId::deterministic("observer"),
            subject: Some(forge_core::EntityId::deterministic("aggressor")),
            cause: Some(forge_core::CommandId::deterministic("incident")),
            visible: false,
            target: target.map(super::super::neutral),
            remaining_ms: Some(480),
            intent: npc_intent(Vec3::NEG_X, target, true, destination),
            goal: destination.map(super::super::neutral),
            position: forge_core::Vec3::ZERO,
        });
        let sample = serde_json::to_value(&batch.actors[0]).unwrap();
        assert_eq!(sample["intent"], "escape");
        assert_ne!(sample["goal"], sample["target"]);
        assert_eq!(sample["remaining_ms"], 480);
        assert!(batch.begin(9, delta).is_empty());
        assert_eq!((batch.tick, batch.step_ns), (9, 20_000_000));
        assert!(matches!(
            npc_intent(Vec3::ZERO, target, true, target),
            NpcIntent::Pursue
        ));
        assert!(matches!(
            npc_intent(Vec3::ZERO, None, false, target),
            NpcIntent::Patrol
        ));
        assert!(matches!(
            npc_intent(Vec3::ZERO, None, false, None),
            NpcIntent::Idle
        ));
    }

    #[test]
    fn follower_uses_feet_height_and_respects_stop_distance() {
        let profile = crate::navigation::AgentProfile::default();
        let center = Vec3::new(0.0, profile.height_m * 0.5, 0.0);
        assert!(follower_target(center, Vec3::new(1.0, 0.0, 0.0), profile, 1.5).is_none());
        let target = follower_target(center, Vec3::new(4.0, 0.4, 0.0), profile, 1.5).unwrap();
        assert!((target.y - (0.4 + profile.height_m * 0.5)).abs() < 1.0e-6);
        assert!(follower_target(center, Vec3::new(1.0, 2.0, 0.0), profile, 1.5).is_some());
        assert!(follower_target(center, Vec3::splat(f32::NAN), profile, 1.5).is_none());
    }

    #[test]
    fn blocked_follow_waits_then_clears_after_motion_or_disabling() {
        let mut motion = DangerMotionState {
            follow_status: FollowStatus::Following,
            feedback_current: true,
            collision_count: 1,
            requested_translation: Some(Vec3::X * 0.02),
            ..default()
        };
        for _ in 0..4 {
            update_follow_wait(&mut motion, true, false, 0.25);
        }
        assert_eq!(motion.follow_status, FollowStatus::Waiting);
        motion.effective_translation = Vec3::X * 0.02;
        update_follow_wait(&mut motion, true, false, 0.25);
        assert_eq!(motion.follow_status, FollowStatus::Following);
        for _ in 0..4 {
            update_follow_wait(&mut motion, true, true, 0.25);
        }
        assert_eq!(motion.follow_status, FollowStatus::Waiting);
        motion.follow_status = FollowStatus::Idle;
        update_follow_wait(&mut motion, true, true, 0.25);
        assert_eq!(motion.follow_status, FollowStatus::Idle);
    }
}
