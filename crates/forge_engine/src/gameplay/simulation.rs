use super::{GameplayBody, GameplayRuntime, engine, neutral};
use crate::player_motion_extension::PlayerMotionExtension;
use crate::{
    DomainEntityId, ForgePlayerCharacter, PlayerRuntimeBindings, PlayerRuntimeSnapshot,
    PlayerSimulationReady,
};
use bevy::prelude::*;
use bevy_rapier3d::prelude::{
    CharacterLength, Collider, CollisionEvent, KinematicCharacterController,
    KinematicCharacterControllerOutput, QueryFilter, RapierContext, ReadRapierContext, Sleeping,
    Velocity,
};
use forge_core::{CommandId, EntityId};
use forge_gameplay::{
    ActionObservation, ActorObservation, ContactObservation, DangerObservation, GameAction,
    GameRequest, HeatExposure, ObjectObservation, PhysicsFrame,
};
use std::collections::BTreeSet;

pub(super) mod faction_witnesses;

type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static DomainEntityId,
        &'static GameplayBody,
        &'static Transform,
        Option<&'static Velocity>,
        Option<&'static Sleeping>,
    ),
>;
type Player<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        &'static Collider,
        &'static KinematicCharacterController,
        Option<Ref<'static, KinematicCharacterControllerOutput>>,
    ),
    With<ForgePlayerCharacter>,
>;

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy owns the system parameter wrappers"
)]
pub(super) fn remember_velocity(
    runtime: Res<GameplayRuntime>,
    rapier: ReadRapierContext,
    mut bodies: Query<(Entity, &mut GameplayBody)>,
) {
    let context = rapier.single().ok();
    for (entity, mut body) in &mut bodies {
        body.previous_velocity = if runtime.enabled {
            context
                .as_ref()
                .and_then(|context| {
                    context
                        .entity2body()
                        .get(&entity)
                        .and_then(|handle| context.rigidbody_set.bodies.get(*handle))
                })
                .map_or(Vec3::ZERO, |body| {
                    let v = body.linvel();
                    Vec3::new(v.x, v.y, v.z)
                })
        } else {
            Vec3::ZERO
        };
    }
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "one fixed-step adapter reads the canonical post-writeback physics and player projection"
)]
pub(super) fn observe(
    mut runtime: ResMut<GameplayRuntime>,
    ready: Res<PlayerSimulationReady>,
    bindings: Res<PlayerRuntimeBindings>,
    player_snapshot: Res<PlayerRuntimeSnapshot>,
    fixed_time: Res<Time<Fixed>>,
    rapier: ReadRapierContext,
    bodies: Bodies,
    player: Player,
    mut collisions: MessageReader<CollisionEvent>,
    water: Option<Res<PlayerMotionExtension>>,
    mut timing: Option<ResMut<crate::playtest_timing::PlaytestTiming>>,
) {
    let mut timing_scope = crate::playtest_timing::TimingScope::new(
        timing.as_deref_mut(),
        crate::playtest_timing::TimingPhase::GameplayObserve,
    );
    runtime.player_settled = false;
    let Some(binding) = bindings.snapshot() else {
        collisions.clear();
        return;
    };
    let player_id = runtime.session.document().player;
    runtime.entities.insert(player_id, binding.player_entity);
    if !runtime.enabled || !ready.0 {
        collisions.clear();
        return;
    }
    let Ok(context) = rapier.single() else {
        runtime.error = Some("Gameplay physics context unavailable".into());
        return;
    };
    let Ok((transform, collider, controller, output)) = player.single() else {
        runtime.error = Some("Gameplay player collider unavailable".into());
        return;
    };
    let backend = current_player_collider(
        &context,
        binding.player_entity,
        transform,
        collider,
        water.as_deref(),
    );
    let current_output = output
        .as_ref()
        .filter(|output| {
            backend.is_some()
                && output.is_changed()
                && output
                    .desired_translation
                    .abs_diff_eq(player_snapshot.desired_translation, 1.0e-6)
        })
        .map(|output| &**output);
    // A save carries the player's pose, not KCC velocity. Observe support and
    // settled motion after writeback rather than discarding a jump or a walk.
    runtime.player_settled = backend.is_some() && player_is_settled(&player_snapshot);
    let Some(mut frame) = make_frame(&runtime, &bodies, player_snapshot.player_position) else {
        runtime.error = Some("Gameplay physics tick overflow".into());
        runtime.enabled = false;
        return;
    };
    frame.simulation_step_ns = runtime
        .session
        .document()
        .simulation
        .as_ref()
        .map(|_| u64::try_from(fixed_time.timestep().as_nanos()).unwrap_or(u64::MAX));
    // The motion integrator keeps requested velocity while a KCC is blocked.
    // Only its resolved displacement carries the player's collision energy.
    let player_velocity = current_output.map_or(Vec3::ZERO, |_| {
        player_snapshot.effective_translation / fixed_time.timestep().as_secs_f32()
    });
    frame.contacts = collect_contacts(
        &runtime,
        &mut collisions,
        &bodies,
        player_velocity,
        &context,
        backend.is_some(),
    );
    perceive(&runtime, &context, binding.player_entity, &mut frame);
    let mut events =
        match timing_scope.measure(crate::playtest_timing::TimingPhase::GameplayAdvance, || {
            advance_observed_frame(
                &mut runtime,
                &frame,
                &context,
                binding.player_entity,
                backend,
            )
        }) {
            Ok(events) => events,
            Err(error) => {
                runtime.error = Some(error);
                runtime.enabled = false;
                return;
            }
        };
    let wet = player_is_wet(water.as_deref(), transform.translation);
    if let Some(backend) = backend {
        events.extend(resolve_observed_actions(
            &mut runtime,
            &context,
            binding.player_entity,
            backend,
            controller,
            current_output,
            wet,
        ));
    }
    if !events.is_empty() {
        tracing::info!(target:"forge::gameplay", source_hash=%runtime.session.source_hash(), tick=runtime.session.state().tick,
            sequence=runtime.session.state().sequence, ?events, "authored gameplay consequences from canonical physics");
        runtime.last_events.clone_from(&events);
    }
    runtime.effects.extend(events);
}

fn advance_observed_frame(
    runtime: &mut GameplayRuntime,
    frame: &PhysicsFrame,
    context: &RapierContext,
    player_entity: Entity,
    backend: Option<&bevy_rapier3d::rapier::prelude::Collider>,
) -> Result<Vec<forge_gameplay::GameplayEvent>, String> {
    let mut events = Vec::new();
    if let Some(playback) = runtime.session.state().cinematic.clone()
        && runtime
            .session
            .document()
            .cinematics
            .as_ref()
            .is_some_and(|cinematics| {
                cinematics.sequences.iter().any(|sequence| {
                    sequence.id == playback.sequence && sequence.finish_script.is_some()
                })
            })
    {
        // Only a simulation with the same physics frame can tell whether a finale
        // changes a door. Commit the checked state once and keep its receipts.
        let mut candidate = runtime.session.clone();
        let receipt = candidate
            .advance_frame(frame)
            .map_err(|error| error.to_string())?;
        if super::door_closures_are_clear(&runtime.session, &candidate, |door| {
            backend.is_some_and(|backend| {
                door_closing_clear(runtime, context, player_entity, backend, door)
            })
        }) {
            runtime.session = candidate;
            let finale = runtime.session.finale_events(&receipt.events);
            events.extend(receipt.events);
            events.extend_from_slice(finale);
            return Ok(events);
        }
        let request = GameRequest {
            command_id: CommandId::deterministic(format!(
                "door-safety/cinematic/{}",
                playback.cause
            )),
            expected_sequence: runtime.session.state().sequence,
            actor: runtime.session.document().player,
            action: GameAction::InterruptCinematic,
        };
        let interrupted = runtime
            .session
            .execute(
                &request,
                ActionObservation {
                    line_of_sight: true,
                    ..default()
                },
            )
            .map_err(|error| error.to_string())?;
        events.extend(interrupted.events);
        runtime.report_interaction_error(
            "Séquence interrompue : un personnage occupe le passage.".into(),
        );
    }
    let receipt = runtime
        .session
        .advance_frame(frame)
        .map_err(|error| error.to_string())?;
    let finale = runtime.session.finale_events(&receipt.events);
    events.extend(receipt.events);
    events.extend_from_slice(finale);
    Ok(events)
}

fn resolve_observed_actions(
    runtime: &mut GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    backend: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
    current_output: Option<&KinematicCharacterControllerOutput>,
    wet: bool,
) -> Vec<forge_gameplay::GameplayEvent> {
    let mut events = Vec::new();
    events.extend(execute_pending_actions(
        runtime,
        context,
        player_entity,
        backend,
        controller,
        current_output,
        wet,
    ));
    // A frame that reaches an authored cast end only advances the clock.
    // Player requests queued for this tick keep their captured sequence;
    // the due completions then run after that frame and those requests.
    let actor = runtime.session.document().player;
    if runtime.session.long_rest_needs_interruption(actor) {
        let expected_sequence = runtime.session.state().sequence;
        let request = GameRequest {
            command_id: CommandId::deterministic(format!(
                "camp/interrupt/{actor}/{expected_sequence}"
            )),
            expected_sequence,
            actor,
            action: GameAction::InterruptLongRest,
        };
        match runtime.session.execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                ..default()
            },
        ) {
            Ok(receipt) => {
                events.extend(receipt.events);
                runtime.report_interaction_error("Le repos a été interrompu.".into());
            }
            Err(error) => runtime.report_interaction_error(error.to_string()),
        }
    }
    events.extend(resolve_defeated_players(runtime));
    events.extend(complete_due_casts(
        runtime,
        context,
        player_entity,
        backend,
        controller,
        current_output,
        wet,
    ));
    events.extend(complete_door_gesture(
        runtime,
        context,
        player_entity,
        backend,
        controller,
        current_output,
        wet,
    ));
    events
}

#[allow(clippy::too_many_arguments)]
fn complete_door_gesture(
    runtime: &mut GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    backend: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
    output: Option<&KinematicCharacterControllerOutput>,
    wet: bool,
) -> Vec<forge_gameplay::GameplayEvent> {
    let Some(simulation) = runtime.session.state().simulation.as_ref() else {
        return vec![];
    };
    let Some(gesture) = simulation.door_gesture.clone() else {
        return vec![];
    };
    if gesture.actor != runtime.session.document().player {
        return vec![];
    }
    let Some(definition) = runtime
        .session
        .document()
        .simulation
        .as_ref()
        .and_then(|d| d.door_gestures.get(&gesture.door))
    else {
        return vec![];
    };
    let elapsed = simulation.elapsed_ns.saturating_sub(gesture.started_at_ns);
    if elapsed < u64::from(definition.contact_ms) * 1_000_000 {
        return vec![];
    }
    let expired = elapsed > u64::from(definition.duration_ms) * 1_000_000;
    let action = if expired {
        GameAction::InterruptDoorGesture
    } else {
        GameAction::SetDoor {
            object: gesture.door,
            open: gesture.open,
        }
    };
    let request = GameRequest {
        command_id: forge_core::CommandId::deterministic(format!(
            "door-gesture/{}/{expired}",
            gesture.cause
        )),
        expected_sequence: runtime.session.state().sequence,
        actor: gesture.actor,
        action,
    };
    let observation = action_observation(
        runtime,
        &request,
        context,
        player_entity,
        backend,
        controller,
        output,
        wet,
    );
    if matches!(request.action, GameAction::SetDoor { object, open: false } if !door_closing_clear(runtime, context, player_entity, backend, object))
    {
        return vec![];
    }
    if !(expired || observation.line_of_sight && observation.confirmed_contact) {
        return vec![];
    }
    match runtime.session.execute(&request, observation) {
        Ok(receipt) => receipt.events,
        Err(error) => {
            runtime.report_interaction_error(error.to_string());
            vec![]
        }
    }
}

fn collect_contacts(
    runtime: &GameplayRuntime,
    collisions: &mut MessageReader<CollisionEvent>,
    bodies: &Bodies,
    player_velocity: Vec3,
    context: &RapierContext,
    player_contact_current: bool,
) -> Vec<ContactObservation> {
    let mut contacts = Vec::new();
    let mut observed_pairs = BTreeSet::new();
    for event in collisions.read() {
        if let CollisionEvent::Started(a, b, _) = *event
            && let Some(contact) = contact(
                runtime,
                a,
                b,
                bodies,
                player_velocity,
                context,
                player_contact_current,
            )
        {
            let pair = (
                contact.source.min(contact.target),
                contact.source.max(contact.target),
            );
            if observed_pairs.insert(pair) {
                contacts.push(contact);
            }
        }
    }
    // Impulses on already-touching objects do not always produce another Started event.
    for entity in runtime.entities.values() {
        for pair in context.contact_pairs_with(*entity) {
            if let (Some(a), Some(b)) = (pair.collider1(), pair.collider2())
                && let Some(contact) = contact(
                    runtime,
                    a,
                    b,
                    bodies,
                    player_velocity,
                    context,
                    player_contact_current,
                )
                && contact.normal_speed_m_s > 0.1
            {
                let pair = (
                    contact.source.min(contact.target),
                    contact.source.max(contact.target),
                );
                if observed_pairs.insert(pair) {
                    contacts.push(contact);
                }
            }
        }
    }
    contacts
}

/// Physics defeats enter the same receipt ledger as attack defeats.
fn resolve_defeated_players(runtime: &mut GameplayRuntime) -> Vec<forge_gameplay::GameplayEvent> {
    let mut events = Vec::new();
    let mut defeated = runtime.session.defeated_players_requiring_recovery();
    defeated.extend(runtime.session.environmental_defeats());
    for actor in defeated {
        let request = runtime.session.defeat_recovery_request(actor);
        match runtime.session.execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                ..default()
            },
        ) {
            Ok(receipt) => events.extend(receipt.events),
            Err(error) => runtime.report_interaction_error(error.to_string()),
        }
    }
    events
}

/// Due casts re-enter the ordinary transaction after a frame, using the
/// current physics observation of the target and the authored costs.
fn complete_due_casts(
    runtime: &mut GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    backend: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
    output: Option<&KinematicCharacterControllerOutput>,
    wet: bool,
) -> Vec<forge_gameplay::GameplayEvent> {
    let due = runtime.session.due_pending_casts();
    let mut events = Vec::new();
    for cast in due {
        // A solo document validates exactly one playable actor, so a pending
        // cast always belongs to the observed player.
        let request = runtime.session.pending_cast_completion_request(&cast);
        let observation = action_observation(
            runtime,
            &request,
            context,
            player_entity,
            backend,
            controller,
            output,
            wet,
        );
        let previous_sequence = runtime.session.state().sequence;
        match runtime.session.execute(&request, observation) {
            Ok(receipt) if receipt.sequence > previous_sequence => {
                tracing::info!(target:"forge::gameplay", source_hash=%runtime.session.source_hash(), tick=runtime.session.state().tick,
                    sequence=receipt.sequence, cast=%cast.id, "authored cast completion after frame");
                events.extend(receipt.events);
            }
            // A retained receipt is already in the ledger: never replay its
            // consequences into the world a second time.
            Ok(_) => (),
            // A transaction refusal leaves the pending cast intact. An invalid
            // current target is recorded as a confirmed interruption by the domain.
            Err(error) => runtime.report_interaction_error(error.to_string()),
        }
    }
    events
}

fn execute_pending_actions(
    runtime: &mut GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    backend: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
    output: Option<&KinematicCharacterControllerOutput>,
    wet: bool,
) -> Vec<forge_gameplay::GameplayEvent> {
    let mut events = Vec::new();
    while let Some(request) = runtime.pending.pop_front() {
        if matches!(request.action, GameAction::SetDoor { object, open: false } if !door_closing_clear(runtime, context, player_entity, backend, object))
        {
            runtime.report_interaction_error(
                "Impossible de fermer : un personnage occupe le passage.".into(),
            );
            continue;
        }
        let observation = action_observation(
            runtime,
            &request,
            context,
            player_entity,
            backend,
            controller,
            output,
            wet,
        );
        let witnesses = faction_witnesses::collect(runtime, context, player_entity, &request);
        // Preview the complete transaction, including dialogue/script effects,
        // before any reward, inventory or door change is committed.
        let mut candidate = runtime.session.clone();
        if candidate
            .execute_with_witnesses(&request, observation, &witnesses)
            .is_ok()
            && !super::door_closures_are_clear(&runtime.session, &candidate, |door| {
                door_closing_clear(runtime, context, player_entity, backend, door)
            })
        {
            runtime.report_interaction_error(
                "Action refusée : un personnage occupe le passage.".into(),
            );
            continue;
        }
        let previous_sequence = runtime.session.state().sequence;
        match runtime
            .session
            .execute_with_witnesses(&request, observation, &witnesses)
        {
            Ok(receipt) => {
                let applied = receipt.sequence > previous_sequence;
                runtime.acknowledge_action(receipt.sequence, applied);
                if applied {
                    let finale = runtime.session.finale_events(&receipt.events);
                    events.extend(receipt.events);
                    events.extend_from_slice(finale);
                }
            }
            Err(error) => runtime.report_interaction_error(error.to_string()),
        }
    }
    events
}

fn door_closing_clear(
    runtime: &GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    player: &bevy_rapier3d::rapier::prelude::Collider,
    door: EntityId,
) -> bool {
    let Some(state) = runtime.session.state().objects.get(&door) else {
        return false;
    };
    if !state.open {
        return true;
    }
    let Some(definition) = runtime.session.document().object(door) else {
        return false;
    };
    if !matches!(definition.kind, forge_gameplay::ObjectKind::Door { .. }) {
        return false;
    }
    let half = definition.physics.body_half_extents_m;
    let mut shape =
        bevy_rapier3d::rapier::prelude::ColliderBuilder::cuboid(half.x, half.y, half.z).build();
    shape.set_translation(engine(state.position));
    shape.set_rotation(Quat::from_array(state.rotation_xyzw));
    runtime
        .session
        .state()
        .actors
        .iter()
        .filter(|(_, actor)| actor.active && actor.vitality > 0)
        .all(|(id, _)| {
            let Some(entity) = runtime.entities.get(id).copied() else {
                return false;
            };
            let collider = if entity == player_entity {
                Some(player)
            } else {
                context
                    .colliders
                    .entity2collider()
                    .get(&entity)
                    .and_then(|handle| context.colliders.colliders.get(*handle))
            };
            collider.is_some_and(|collider| door_shape_is_clear(collider, &shape))
        })
}

/// A closing door may be projected only if the actor collider leaves a small clearance.
#[must_use]
pub fn door_shape_is_clear(
    actor: &bevy_rapier3d::rapier::prelude::Collider,
    door: &bevy_rapier3d::rapier::prelude::Collider,
) -> bool {
    if !actor.is_enabled() || !actor.position().is_finite() || !door.position().is_finite() {
        return false;
    }
    bevy_rapier3d::parry::query::contact(
        actor.position(),
        actor.shape(),
        door.position(),
        door.shape(),
        0.001,
    )
    .is_ok_and(|contact| contact.is_none())
}

fn current_player_collider<'a>(
    context: &'a RapierContext<'_>,
    entity: Entity,
    transform: &Transform,
    collider: &Collider,
    water: Option<&PlayerMotionExtension>,
) -> Option<&'a bevy_rapier3d::rapier::prelude::Collider> {
    let handle = context.colliders.entity2collider().get(&entity)?;
    let backend = context.colliders.colliders.get(*handle)?;
    // Motion providers may project supported feet after writeback. Capsule
    // transitions explicitly wait for backend synchronization; queries always
    // consume the installed capsule and pose, including the current height.
    let same_capsule = backend
        .shape()
        .as_capsule()
        .zip(collider.raw.as_capsule())
        .is_some_and(|(installed, projected)| {
            installed.radius.to_bits() == projected.radius.to_bits()
                && installed.segment.a == projected.segment.a
                && installed.segment.b == projected.segment.b
        });
    let pose = backend.position();
    let pose_current = pose
        .translation
        .xz()
        .abs_diff_eq(transform.translation.xz(), 1.0e-6)
        && pose.rotation.abs_diff_eq(transform.rotation, 1.0e-6)
        && (water.is_some_and(|state| state.projects_vertical_pose)
            || (pose.translation.y - transform.translation.y).abs() <= 1.0e-6);
    (same_capsule && pose_current && !water.is_some_and(|state| state.backend_sync_pending))
        .then_some(backend)
}

fn player_is_settled(snapshot: &PlayerRuntimeSnapshot) -> bool {
    snapshot.backend_identity_stable
        && snapshot.grounded
        && snapshot.horizontal_velocity.is_finite()
        && snapshot.vertical_velocity_mps.is_finite()
        && snapshot.desired_translation.is_finite()
        && snapshot.effective_translation.is_finite()
        && snapshot.horizontal_velocity.length_squared() <= 0.05_f32.powi(2)
        && snapshot.vertical_velocity_mps.abs() <= 0.05
        && snapshot.desired_translation.xz().length_squared() <= 0.001_f32.powi(2)
        && snapshot.effective_translation.length_squared() <= 0.001_f32.powi(2)
}

fn player_is_wet(water: Option<&PlayerMotionExtension>, position: Vec3) -> bool {
    water.is_some_and(|state| state.is_wet_at(position))
}

fn make_frame(
    runtime: &GameplayRuntime,
    bodies: &Bodies,
    player_position: Vec3,
) -> Option<PhysicsFrame> {
    let mut frame = PhysicsFrame {
        simulation_step_ns: None,
        source_hash: runtime.session.source_hash(),
        tick: runtime.session.state().tick.checked_add(1)?,
        actors: vec![ActorObservation {
            actor: runtime.session.document().player,
            position: neutral(player_position),
        }],
        objects: Vec::new(),
        contacts: Vec::new(),
        heat: Vec::new(),
        danger: Vec::new(),
    };
    for (_, id, _, transform, velocity, sleeping) in bodies {
        if runtime.session.state().actors.contains_key(&id.0) {
            frame.actors.push(ActorObservation {
                actor: id.0,
                position: neutral(transform.translation),
            });
        } else if runtime
            .session
            .state()
            .objects
            .get(&id.0)
            .is_some_and(|o| !o.consumed && !o.destroyed)
        {
            let moving = velocity.is_some_and(|v| {
                v.linear.length_squared() > 0.0025 || v.angular.length_squared() > 0.0025
            }) && sleeping.is_none_or(|s| !s.sleeping);
            frame.objects.push(ObjectObservation {
                object: id.0,
                position: neutral(transform.translation),
                rotation_xyzw: transform.rotation.to_array(),
                in_motion: moving,
            });
        }
    }
    Some(frame)
}

fn contact(
    runtime: &GameplayRuntime,
    a: Entity,
    b: Entity,
    bodies: &Bodies,
    player_velocity: Vec3,
    context: &RapierContext,
    player_contact_current: bool,
) -> Option<ContactObservation> {
    let find = |entity| {
        runtime
            .entities
            .iter()
            .find_map(|(id, bound)| (*bound == entity).then_some(*id))
    };
    let first = find(a)?;
    let second = find(b)?;
    let player = runtime.session.document().player;
    if !player_contact_current && (first == player || second == player) {
        return None;
    }
    let velocity = |entity, id| {
        bodies.get(entity).map_or_else(
            |_| {
                if id == runtime.session.document().player {
                    player_velocity
                } else {
                    Vec3::ZERO
                }
            },
            |(_, _, body, _, _, _)| body.previous_velocity,
        )
    };
    let va = velocity(a, first);
    let vb = velocity(b, second);
    let pair = context.contact_pair(a, b)?;
    if !pair.has_any_active_contact() {
        return None;
    }
    let normal = pair.manifolds().next()?.normal();
    let relative = if pair.collider1() == Some(a) {
        va - vb
    } else {
        vb - va
    };
    let speed = relative.dot(normal).max(0.0);
    let energy = |id| {
        runtime
            .session
            .document()
            .object(id)
            .map_or(-1.0, |o| o.physics.mass_kg * speed * speed)
    };
    let (source, target) = if energy(first) >= energy(second) {
        (first, second)
    } else {
        (second, first)
    };
    let definition = runtime.session.document().object(source)?;
    let state = runtime.session.state().objects.get(&source)?;
    if definition.physics.mass_kg <= 0.0 || state.consumed || state.destroyed {
        return None;
    }
    let key = format!(
        "physical-contact/{}/{}/{source}/{target}",
        runtime.session.source_hash(),
        runtime.session.state().tick + 1
    );
    Some(ContactObservation {
        command_id: CommandId::deterministic(key),
        source,
        target,
        initiator: state.initiator,
        normal_speed_m_s: speed.min(200.0),
    })
}

fn visible(
    context: &RapierContext,
    origin: Vec3,
    target: Vec3,
    exclude: Entity,
    expected: Option<Entity>,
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
        .is_none_or(|(hit, _)| Some(hit) == expected)
}

fn perceive(
    runtime: &GameplayRuntime,
    context: &RapierContext,
    player: Entity,
    frame: &mut PhysicsFrame,
) {
    let range = runtime.session.document().profile.interaction_range_m;
    for (object, current) in &runtime.session.state().objects {
        if current.consumed
            || current.destroyed
            || !(current.burning || (current.released && current.in_motion))
        {
            continue;
        }
        for actor in &frame.actors {
            if runtime
                .session
                .state()
                .actors
                .get(&actor.actor)
                .is_none_or(|actor| !actor.active)
            {
                continue;
            }
            let current_position = frame
                .objects
                .iter()
                .find(|o| o.object == *object)
                .map_or(current.position, |o| o.position);
            let delta = engine(actor.position) - engine(current_position);
            if delta.length_squared() > range * range {
                continue;
            }
            let Some(actor_entity) = runtime.entities.get(&actor.actor) else {
                continue;
            };
            let los = visible(
                context,
                engine(actor.position),
                engine(current_position),
                *actor_entity,
                runtime.entities.get(object).copied(),
            );
            if current.burning {
                frame.heat.push(HeatExposure {
                    object: *object,
                    actor: actor.actor,
                    line_of_sight: los,
                });
            }
            if *actor_entity != player {
                frame.danger.push(DangerObservation {
                    object: *object,
                    actor: actor.actor,
                    line_of_sight: los,
                });
            }
        }
    }
}

fn current_contact_offset(
    collider: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
) -> Option<f32> {
    // Match Rapier KCC's normalized up and compute_dims/CharacterLength::eval.
    // Its prediction band is offset + 0.05. Query contact between the canonical
    // backend shapes within that band: a directional sweep can miss resting,
    // nearly parallel capsules even when the separation lies inside the band.
    let up = controller.up.try_normalize()?;
    let extents = collider.shape().compute_local_aabb().extents();
    let up_extent = extents.x * up.x.abs() + extents.y * up.y.abs() + extents.z * up.z.abs();
    let offset = match controller.offset {
        CharacterLength::Absolute(value) => value,
        CharacterLength::Relative(factor) => up_extent * factor,
    };
    (up_extent.is_finite() && offset.is_finite() && offset >= 0.0).then_some(offset)
}

/// Compare an actor to an authored door shape without installing a collider.
#[must_use]
pub fn actor_near_door_shape(
    actor: &bevy_rapier3d::rapier::prelude::Collider,
    door: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
) -> bool {
    current_contact_offset(actor, controller)
        .is_some_and(|offset| backend_contact_band(actor, door, 0.05 + offset))
}

fn backend_contact_band(
    first: &bevy_rapier3d::rapier::prelude::Collider,
    second: &bevy_rapier3d::rapier::prelude::Collider,
    prediction: f32,
) -> bool {
    if !prediction.is_finite()
        || prediction < 0.0
        || !first.is_enabled()
        || !second.is_enabled()
        || !first.position().is_finite()
        || !second.position().is_finite()
    {
        return false;
    }
    bevy_rapier3d::parry::query::contact(
        first.position(),
        first.shape(),
        second.position(),
        second.shape(),
        prediction,
    )
    .ok()
    .flatten()
    .is_some_and(|contact| {
        contact.dist.is_finite()
            && contact.dist <= prediction
            && contact.point1.is_finite()
            && contact.point2.is_finite()
            && contact.normal1.is_finite()
            && contact.normal2.is_finite()
    })
}

fn current_target_collider<'a>(
    context: &'a RapierContext<'_>,
    player: &bevy_rapier3d::rapier::prelude::Collider,
    target: Entity,
) -> Option<&'a bevy_rapier3d::rapier::prelude::Collider> {
    let target = context
        .colliders
        .entity2collider()
        .get(&target)
        .and_then(|handle| context.colliders.colliders.get(*handle))?;
    // Admission is shared by every physical-contact proof, including a
    // previous narrow-phase pair or this tick's controller output.
    if [player, target].iter().any(|collider| {
        !collider.is_enabled()
            || collider.parent().is_some_and(|parent| {
                context
                    .rigidbody_set
                    .bodies
                    .get(parent)
                    .is_none_or(|body| !body.is_enabled())
            })
    }) {
        return None;
    }
    Some(target)
}

/// Observe a character's contact and line of sight using current Rapier colliders.
#[must_use]
pub fn observe_character_target(
    context: &RapierContext<'_>,
    attacker: Entity,
    target: Entity,
    target_position: Vec3,
    controller: &KinematicCharacterController,
    output: Option<&KinematicCharacterControllerOutput>,
) -> ActionObservation {
    let Some(body) = context
        .colliders
        .entity2collider()
        .get(&attacker)
        .and_then(|handle| context.colliders.colliders.get(*handle))
    else {
        return ActionObservation::default();
    };
    observe_target_from_body(
        context,
        (attacker, body),
        (target, target_position),
        controller,
        output,
    )
}

fn observe_target_from_body(
    context: &RapierContext<'_>,
    (attacker, body): (Entity, &bevy_rapier3d::rapier::prelude::Collider),
    (target, target_position): (Entity, Vec3),
    controller: &KinematicCharacterController,
    output: Option<&KinematicCharacterControllerOutput>,
) -> ActionObservation {
    let touching = current_target_collider(context, body, target).is_some_and(|target_collider| {
        context
            .contact_pair(attacker, target)
            .is_some_and(|pair| pair.has_any_active_contact())
            || output.is_some_and(|output| output.collisions.iter().any(|hit| hit.entity == target))
            || current_contact_offset(body, controller)
                .is_some_and(|offset| backend_contact_band(body, target_collider, 0.05 + offset))
    });
    ActionObservation {
        line_of_sight: visible(
            context,
            body.position().translation,
            target_position,
            attacker,
            Some(target),
        ),
        confirmed_contact: touching,
        ..default()
    }
}
fn observation_target(runtime: &GameplayRuntime, request: &GameRequest) -> forge_core::EntityId {
    match request.action {
        GameAction::ProposeTrade { recipient, .. } => recipient,
        GameAction::AcceptTrade { offer } => runtime
            .session()
            .trade_offer(offer)
            .ok()
            .flatten()
            .map_or(request.actor, |view| view.offer.sender),
        GameAction::CreatePlayerCharacter { .. }
        | GameAction::PrepareSpell { .. }
        | GameAction::BuyCharacterTalent { .. }
        | GameAction::RaiseCharacterAttribute { .. }
        | GameAction::ConsolidatePractice { .. }
        | GameAction::CancelWorkshop
        | GameAction::FinishWorkshop
        | GameAction::BeginLongRest { .. }
        | GameAction::FinishLongRest
        | GameAction::InterruptLongRest
        | GameAction::SetEquipment { .. }
        | GameAction::CancelEffect { .. }
        | GameAction::CancelTrade { .. }
        | GameAction::RecoverDefeated
        | GameAction::RunScript { .. }
        | GameAction::StartCinematic { .. }
        | GameAction::SkipCinematic
        | GameAction::InterruptCinematic
        | GameAction::InterruptDoorGesture => request.actor,
        GameAction::ChooseDialogue { speaker, .. } => speaker,
        GameAction::UseAbility { target, .. }
        | GameAction::Attack { target }
        | GameAction::Stabilize { target }
        | GameAction::Raise { target }
        | GameAction::SetTacticalOrder {
            order: Some(forge_gameplay::TacticalOrder::Attack { target }),
            ..
        } => target,
        GameAction::RecruitCompanion { companion }
        | GameAction::DismissCompanion { companion }
        | GameAction::SetTacticalOrder { companion, .. } => companion,
        GameAction::StartWorkshop { station, .. } => station,
        GameAction::BuyFromShop { vendor, .. } => vendor,
        GameAction::Pickup { object }
        | GameAction::TransferItem { object, .. }
        | GameAction::SetContainerLocked { object, .. }
        | GameAction::SetDoor { object, .. }
        | GameAction::Push { object, .. }
        | GameAction::Throw { object, .. }
        | GameAction::Ignite { object }
        | GameAction::Extinguish { object } => object,
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "the contact proof binds one request to its canonical player collider, target and water observation"
)]
fn action_observation(
    runtime: &GameplayRuntime,
    request: &GameRequest,
    context: &RapierContext,
    player_entity: Entity,
    player_collider: &bevy_rapier3d::rapier::prelude::Collider,
    controller: &KinematicCharacterController,
    output: Option<&KinematicCharacterControllerOutput>,
    wet: bool,
) -> ActionObservation {
    if matches!(
        request.action,
        GameAction::SetEquipment { .. }
            | GameAction::CreatePlayerCharacter { .. }
            | GameAction::PrepareSpell { .. }
            | GameAction::BuyCharacterTalent { .. }
            | GameAction::RaiseCharacterAttribute { .. }
            | GameAction::ConsolidatePractice { .. }
            | GameAction::CancelWorkshop
            | GameAction::FinishWorkshop
            | GameAction::BeginLongRest { .. }
            | GameAction::FinishLongRest
            | GameAction::InterruptLongRest
            | GameAction::CancelEffect { .. }
            | GameAction::CancelTrade { .. }
            | GameAction::RecoverDefeated
            | GameAction::RunScript { .. }
            | GameAction::StartCinematic { .. }
            | GameAction::SkipCinematic
            | GameAction::InterruptCinematic
            | GameAction::InterruptDoorGesture
    ) || matches!(request.action, GameAction::UseAbility { target, .. } if target == request.actor)
    {
        return ActionObservation {
            line_of_sight: true,
            confirmed_contact: false,
            water_contact: wet,
        };
    }
    let target = observation_target(runtime, request);
    let Some(entity) = runtime.entities.get(&target).copied() else {
        return ActionObservation::default();
    };
    let position = runtime
        .session
        .state()
        .objects
        .get(&target)
        .map(|o| o.position)
        .or_else(|| {
            runtime
                .session
                .state()
                .actors
                .get(&target)
                .map(|a| a.position)
        });
    let Some(position) = position else {
        return ActionObservation::default();
    };
    let mut observation = ActionObservation {
        water_contact: wet,
        ..observe_target_from_body(
            context,
            (player_entity, player_collider),
            (entity, engine(position)),
            controller,
            output,
        )
    };
    // An open door has no active collider. Compare the player's actual collider
    // to the same authored door shape without installing a new physics body.
    if matches!(request.action, GameAction::SetDoor { open: false, .. })
        && runtime
            .session
            .state()
            .objects
            .get(&target)
            .is_some_and(|object| object.open && !object.destroyed)
        && let (Some(definition), Some(current)) = (
            runtime.session.document().object(target),
            runtime.session.state().objects.get(&target),
        )
        && matches!(definition.kind, forge_gameplay::ObjectKind::Door { .. })
    {
        let half = definition.physics.body_half_extents_m;
        let mut shape =
            bevy_rapier3d::rapier::prelude::ColliderBuilder::cuboid(half.x, half.y, half.z).build();
        shape.set_translation(engine(current.position));
        shape.set_rotation(Quat::from_array(current.rotation_xyzw));
        observation.confirmed_contact = current_contact_offset(player_collider, controller)
            .is_some_and(|offset| backend_contact_band(player_collider, &shape, 0.05 + offset));
    }
    observation
}

#[cfg(test)]
mod contact_band_tests {
    use super::{backend_contact_band, door_shape_is_clear};
    use bevy::prelude::Vec3;
    use bevy_rapier3d::rapier::prelude::{Collider, ColliderBuilder, SharedShape};

    fn recorded_capsules() -> (Collider, Collider) {
        let player = ColliderBuilder::capsule_y(0.55, 0.35)
            .translation(Vec3::new(
                f32::from_bits(0x3fdf_8f6b),
                f32::from_bits(0x3f68_f5bb),
                f32::from_bits(0xc03f_f628),
            ))
            .build();
        let target = ColliderBuilder::capsule_y(0.6, 0.35)
            .translation(Vec3::new(2.5, f32::from_bits(0x3f66_6666), -3.0))
            .build();
        (player, target)
    }

    #[test]
    fn backend_contact_band_accepts_exact_recorded_capsule_pose() {
        // This f32 pose makes the previous 0.06 m directional sweep miss.
        // The physical shape-pair contact is inside the unchanged KCC band.
        let (player, target) = recorded_capsules();
        assert!(backend_contact_band(&player, &target, 0.05 + 0.01));
    }

    #[test]
    fn open_door_virtual_shape_keeps_the_same_proximity_boundary() {
        use bevy_rapier3d::rapier::prelude::ColliderBuilder;
        let player = ColliderBuilder::capsule_y(0.55, 0.35).build();
        let mut door = ColliderBuilder::cuboid(0.1, 1.0, 0.5)
            .translation(Vec3::new(0.5, 0.0, 0.0))
            .build();
        assert!(backend_contact_band(&player, &door, 0.06));
        door.set_translation(Vec3::new(1.0, 0.0, 0.0));
        assert!(!backend_contact_band(&player, &door, 0.06));
    }

    #[test]
    fn door_closing_refuses_a_character_inside_the_authored_opening() {
        let door = ColliderBuilder::cuboid(0.1, 1.0, 0.5).build();
        let mut actor = ColliderBuilder::capsule_y(0.55, 0.35).build();
        assert!(!door_shape_is_clear(&actor, &door));
        actor.set_translation(Vec3::new(0.5, 0.0, 0.0));
        assert!(door_shape_is_clear(&actor, &door));
        actor.set_enabled(false);
        assert!(!door_shape_is_clear(&actor, &door));
    }

    #[test]
    fn backend_contact_band_refuses_capsules_separated_by_more_than_prediction() {
        let (player, mut target) = recorded_capsules();
        target.set_translation(player.position().translation + Vec3::new(0.77, -0.01, 0.0));
        assert!(!backend_contact_band(&player, &target, 0.05 + 0.01));
    }

    #[test]
    fn backend_contact_band_refuses_disabled_or_nonfinite_inputs() {
        let (mut player, mut target) = recorded_capsules();
        player.set_enabled(false);
        assert!(!backend_contact_band(&player, &target, 0.06));
        player.set_enabled(true);
        target.set_enabled(false);
        assert!(!backend_contact_band(&player, &target, 0.06));
        target.set_enabled(true);
        for prediction in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01] {
            assert!(!backend_contact_band(&player, &target, prediction));
        }
        target.set_translation(Vec3::new(f32::NAN, 0.0, 0.0));
        assert!(!backend_contact_band(&player, &target, 0.06));
    }

    #[test]
    fn backend_contact_band_refuses_unsupported_shape_pairs() {
        let first = ColliderBuilder::new(SharedShape::halfspace(Vec3::Y)).build();
        let second = ColliderBuilder::new(SharedShape::halfspace(Vec3::Y)).build();
        assert!(
            bevy_rapier3d::parry::query::contact(
                first.position(),
                first.shape(),
                second.position(),
                second.shape(),
                0.06,
            )
            .is_err()
        );
        assert!(!backend_contact_band(&first, &second, 0.06));
    }
}
