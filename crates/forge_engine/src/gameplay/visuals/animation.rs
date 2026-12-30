//! Runtime animation for an admitted model. The physical parent is never animated.
use super::GameplayVisualStatus;
use crate::{
    locomotion_animation::{LocomotionBlend, available_weights, turn_weight},
    player_controller::PlayerRuntimeProfile,
};
use bevy::{
    animation::{AnimatedBy, AnimationTargetId},
    asset::RecursiveDependencyLoadState,
    gltf::{Gltf, GltfSkin},
    mesh::skinning::SkinnedMesh,
    prelude::*,
    world_serialization::{WorldInstance, WorldInstanceSpawner},
};
use forge_project::module_gameplay_visuals::GameplayAnimationProfile;
use std::collections::{HashMap, HashSet};

#[derive(Component)]
pub(super) struct Pending {
    pub gltf: Handle<Gltf>,
    pub profile: GameplayAnimationProfile,
    pub body: Entity,
    pub target: forge_core::EntityId,
    pub contact_anchor: Option<forge_project::module_gameplay_visuals::VisualContactAnchor>,
}

#[derive(Clone, Copy)]
struct Clip {
    node: AnimationNodeIndex,
    duration: f32,
}

#[derive(Component)]
pub(super) struct Playback {
    body: Entity,
    target: forge_core::EntityId,
    clips: [Option<Clip>; 5],
    blend: LocomotionBlend,
    previous: Option<Vec3>,
    previous_rotation: Option<Quat>,
}

fn compatible_targets(
    targets: impl Iterator<Item = AnimationTargetId>,
    joints: &HashMap<AnimationTargetId, Entity>,
) -> Option<Entity> {
    let mut player = None;
    for target in targets {
        let current = *joints.get(&target)?;
        if player.is_some_and(|previous| previous != current) {
            return None;
        }
        player = Some(current);
    }
    player
}

/// Maps each unambiguous animation target in one skin to its player.
/// Pass each physical joint once. Duplicate paths are excluded even when
/// the joints use the same player.
pub fn unique_joint_owners(
    targets: impl Iterator<Item = (AnimationTargetId, Entity)>,
) -> HashMap<AnimationTargetId, Entity> {
    let mut owners = HashMap::new();
    let mut ambiguous = HashSet::new();
    for (target, owner) in targets {
        if !ambiguous.contains(&target) && owners.insert(target, owner).is_some() {
            owners.remove(&target);
            ambiguous.insert(target);
        }
    }
    owners
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy injects system parameters by value"
)]
pub(super) fn bind(
    mut commands: Commands,
    pending: Query<(Entity, &Pending, Option<&WorldInstance>)>,
    gltfs: Res<Assets<Gltf>>,
    skins: Res<Assets<GltfSkin>>,
    clips: Res<Assets<AnimationClip>>,
    server: Res<AssetServer>,
    spawner: Res<WorldInstanceSpawner>,
    meshes: Query<&SkinnedMesh>,
    targets: Query<(Entity, &AnimationTargetId, &AnimatedBy)>,
    mut players: Query<&mut AnimationPlayer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut status: ResMut<GameplayVisualStatus>,
) {
    for (root, pending, instance) in &pending {
        let fail = |commands: &mut Commands, status: &mut GameplayVisualStatus, reason: &str| {
            status.animation_issues.push(reason.to_owned());
            commands.entity(root).remove::<Pending>();
        };
        if server.load_state(pending.gltf.id()).is_failed()
            || matches!(
                server.get_recursive_dependency_load_state(pending.gltf.id()),
                Some(RecursiveDependencyLoadState::Failed(_))
            )
        {
            fail(
                &mut commands,
                &mut status,
                "Animation model failed to load; static pose retained",
            );
            continue;
        }
        let (Some(gltf), Some(instance)) = (gltfs.get(&pending.gltf), instance) else {
            continue;
        };
        if !server.is_loaded_with_dependencies(pending.gltf.id())
            || !spawner.instance_is_ready(**instance)
        {
            continue;
        }
        let Some(skin) = gltf
            .skins
            .get(pending.profile.skin_index as usize)
            .and_then(|handle| skins.get(handle))
        else {
            fail(
                &mut commands,
                &mut status,
                "Selected skeleton is unavailable; static pose retained",
            );
            continue;
        };
        let entities: Vec<_> = spawner.iter_instance_entities(**instance).collect();
        let (joints, joint_targets) = skin_targets(&entities, skin, &meshes, &targets);
        let Some((player_entity, graph, bindings)) = build_graph(
            pending,
            gltf,
            &clips,
            &targets,
            &joints,
            &joint_targets,
            &mut status,
        ) else {
            fail(
                &mut commands,
                &mut status,
                "No compatible locomotion clip for selected skeleton; static pose retained",
            );
            continue;
        };
        let Ok(mut player) = players.get_mut(player_entity) else {
            fail(
                &mut commands,
                &mut status,
                "Selected skeleton has no animation player; static pose retained",
            );
            continue;
        };
        for clip in bindings.iter().flatten() {
            player.play(clip.node).repeat().set_weight(0.0);
        }
        commands.entity(player_entity).insert((
            AnimationGraphHandle(graphs.add(graph)),
            Playback {
                body: pending.body,
                target: pending.target,
                clips: bindings,
                blend: LocomotionBlend::default(),
                previous: None,
                previous_rotation: None,
            },
        ));
        attach_resolved_hand(
            &mut commands,
            &mut status,
            pending,
            &joints,
            &targets,
            player_entity,
        );
        commands.entity(root).remove::<Pending>();
    }
}

fn skin_targets(
    entities: &[Entity],
    skin: &GltfSkin,
    meshes: &Query<&SkinnedMesh>,
    targets: &Query<(Entity, &AnimationTargetId, &AnimatedBy)>,
) -> (HashSet<Entity>, HashMap<AnimationTargetId, Entity>) {
    let joints: HashSet<_> = entities
        .iter()
        .filter_map(|entity| meshes.get(*entity).ok())
        .filter(|mesh| mesh.inverse_bindposes == skin.inverse_bind_matrices)
        .flat_map(|mesh| mesh.joints.iter().copied())
        .collect();
    let joint_targets = unique_joint_owners(
        joints
            .iter()
            .filter_map(|joint| targets.get(*joint).ok())
            .map(|(_, target, player)| (*target, player.0)),
    );
    (joints, joint_targets)
}

fn attach_resolved_hand(
    commands: &mut Commands,
    status: &mut GameplayVisualStatus,
    pending: &Pending,
    joints: &HashSet<Entity>,
    targets: &Query<(Entity, &AnimationTargetId, &AnimatedBy)>,
    player_entity: Entity,
) {
    if let Some(forge_project::module_gameplay_visuals::VisualContactAnchor {
        anchor:
            forge_project::module_gameplay_visuals::VisualContactAnchorKind::Hand {
                joint_path,
                local_offset_m,
            },
        ..
    }) = &pending.contact_anchor
    {
        let names: Vec<_> = joint_path.iter().cloned().map(Name::new).collect();
        let target = AnimationTargetId::from_names(names.iter());
        let joint = unique_hand(
            joints
                .iter()
                .filter_map(|entity| targets.get(*entity).ok())
                .map(|(entity, id, owner)| (entity, *id, owner.0)),
            target,
            player_entity,
        );
        if joint.is_none() {
            status
                .animation_issues
                .push("Joint de main absent ou ambigu ; contact visuel indisponible".into());
        }
        commands.entity(player_entity).insert(ResolvedHand {
            joint,
            offset: Vec3::new(local_offset_m.x, local_offset_m.y, local_offset_m.z),
        });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn build_graph(
    pending: &Pending,
    gltf: &Gltf,
    clips: &Assets<AnimationClip>,
    targets: &Query<(Entity, &AnimationTargetId, &AnimatedBy)>,
    joints: &HashSet<Entity>,
    joint_targets: &HashMap<AnimationTargetId, Entity>,
    status: &mut GameplayVisualStatus,
) -> Option<(Entity, AnimationGraph, [Option<Clip>; 5])> {
    let names = [
        &pending.profile.idle,
        &pending.profile.walk,
        &pending.profile.run,
        &pending.profile.turn,
        &pending.profile.interact,
    ];
    let mut graph = AnimationGraph::new();
    let mut bindings = [None; 5];
    let mut selected_player = None;
    for (index, name) in names.into_iter().enumerate() {
        let Some(name) = name else { continue };
        let Some(handle) = gltf.named_animations.get(name.as_str()) else {
            status.animation_issues.push(format!(
                "Animation {name} is absent on {}; available clips are used",
                pending.target
            ));
            continue;
        };
        let Some(clip) = clips.get(handle) else {
            status.animation_issues.push(format!(
                "Animation {name} is unavailable on {}; available clips are used",
                pending.target
            ));
            continue;
        };
        let duration = clip.duration();
        let player = compatible_targets(clip.curves().keys().copied(), joint_targets)?;
        // A shared target outside the selected skin would animate another entity.
        let external = targets.iter().any(|(entity, id, owner)| {
            owner.0 == player && clip.curves().contains_key(id) && !joints.contains(&entity)
        });
        if !duration.is_finite()
            || duration <= 0.0
            || external
            || selected_player.is_some_and(|previous| previous != player)
        {
            return None;
        }
        selected_player = Some(player);
        bindings[index] = Some(Clip {
            node: graph.add_clip(handle.clone(), 1.0, graph.root),
            duration,
        });
    }
    Some((selected_player?, graph, bindings))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy injects system parameters by value"
)]
pub(super) fn drive(
    time: Res<Time>,
    profile: Option<Res<PlayerRuntimeProfile>>,
    runtime: Option<Res<crate::gameplay::GameplayRuntime>>,
    replica: Option<Res<super::ReplicaGesturePhases>>,
    bodies: Query<&GlobalTransform>,
    mut players: Query<(&mut Playback, &mut AnimationPlayer)>,
) {
    let Some(profile) = profile else { return };
    let delta = time.delta_secs();
    for (mut playback, mut player) in &mut players {
        let Ok(body) = bodies.get(playback.body) else {
            continue;
        };
        let position = body.translation();
        let rotation = body.to_scale_rotation_translation().1;
        let mut speed = 0.0;
        if let Some(previous) = playback.previous
            && delta > 0.0
            && delta.is_finite()
        {
            speed = (position - previous).xz().length() / delta;
            playback.blend.update(speed, delta);
        }
        let turning = playback.previous_rotation.map_or(0.0, |previous| {
            turn_weight(
                speed,
                previous.angle_between(rotation),
                delta,
                playback.clips[3].is_some(),
            )
        });
        playback.previous = Some(position);
        playback.previous_rotation = Some(rotation);
        let locomotion = available_weights(
            playback.blend.weights(&profile.0.controller),
            [
                playback.clips[0].is_some(),
                playback.clips[1].is_some(),
                playback.clips[2].is_some(),
            ],
        );
        let weights = [
            locomotion[0] * (1.0 - turning),
            locomotion[1] * (1.0 - turning),
            locomotion[2] * (1.0 - turning),
            turning,
        ];
        let frequency = playback.blend.gait_frequency(&profile.0.controller);
        let gesture = runtime
            .as_deref()
            .and_then(|runtime| gesture_fraction(runtime.session(), playback.target))
            .or_else(|| replica_gesture(replica.as_deref(), playback.target));
        for (index, clip) in playback.clips.iter().enumerate() {
            if let Some(clip) = clip {
                if index == 4 {
                    let active = player
                        .play(clip.node)
                        .set_weight(if gesture.is_some() { 1.0 } else { 0.0 })
                        .set_speed(0.0);
                    if let Some(fraction) = gesture {
                        active.seek_to(clip.duration * fraction);
                    }
                    continue;
                }
                player
                    .play(clip.node)
                    .repeat()
                    .set_weight(if gesture.is_some() && playback.clips[4].is_some() {
                        0.0
                    } else {
                        weights[index]
                    })
                    .set_speed(if index == 0 || index == 3 {
                        1.0
                    } else {
                        clip.duration * frequency
                    });
            }
        }
    }
}

fn replica_gesture(
    phases: Option<&super::ReplicaGesturePhases>,
    target: forge_core::EntityId,
) -> Option<f32> {
    phases?
        .0
        .get(&target)
        .copied()
        .filter(|phase| phase.is_finite() && (0.0..=1.0).contains(phase))
}

/// Recover the phase from the simulation journal, including after reload and
/// after contact was confirmed; rendering visibility never controls time.
fn gesture_fraction(
    session: &forge_gameplay::GameSession,
    actor: forge_core::EntityId,
) -> Option<f32> {
    gesture_details(session, actor).map(|(_, fraction)| fraction)
}

fn gesture_details(
    session: &forge_gameplay::GameSession,
    actor: forge_core::EntityId,
) -> Option<(forge_core::EntityId, f32)> {
    let simulation = session.state().simulation.as_ref()?;
    let definitions = &session.document().simulation.as_ref()?.door_gestures;
    let mut confirmed = None;
    for receipt in session
        .state()
        .receipts
        .iter()
        .rev()
        .filter(|receipt| receipt.request.actor == actor)
    {
        match receipt.request.action {
            forge_gameplay::GameAction::InterruptDoorGesture => return None,
            forge_gameplay::GameAction::SetDoor { object, open }
                if definitions.contains_key(&object) =>
            {
                if receipt
                    .events
                    .iter()
                    .any(|event| matches!(event, forge_gameplay::GameplayEvent::DoorChanged { .. }))
                {
                    confirmed = Some((object, open));
                    continue;
                }
                if confirmed.is_some_and(|pair| pair != (object, open)) {
                    return None;
                }
                let elapsed = simulation
                    .elapsed_ns
                    .checked_sub(receipt.simulation_time_ns?)?;
                let duration = u64::from(definitions.get(&object)?.duration_ms) * 1_000_000;
                return (elapsed < duration).then(|| {
                    (
                        object,
                        std::time::Duration::from_nanos(elapsed).as_secs_f32()
                            / std::time::Duration::from_nanos(duration).as_secs_f32(),
                    )
                });
            }
            _ => (),
        }
    }
    None
}

/// Optional bounded samples shared only with an explicitly enabled qualifier.
#[derive(Resource, Clone, Default)]
pub struct VisualContactSamples(std::sync::Arc<std::sync::Mutex<VisualContactBuffer>>);
#[derive(Default)]
struct VisualContactBuffer {
    values: Vec<serde_json::Value>,
    lost: bool,
    frame: u64,
}
impl VisualContactSamples {
    fn buffer(&self) -> std::sync::MutexGuard<'_, VisualContactBuffer> {
        self.0.lock().unwrap_or_else(|error| {
            let mut value = error.into_inner();
            value.lost = true;
            value
        })
    }
    /// Drain all recorded samples and the explicit overflow indicator.
    #[must_use]
    pub fn take(&self) -> serde_json::Value {
        let mut state = self.buffer();
        let values = std::mem::take(&mut state.values);
        let lost = std::mem::take(&mut state.lost);
        let status = if lost {
            "incomplet"
        } else if values.is_empty() {
            "aucune_pose_observee"
        } else {
            "observe"
        };
        serde_json::json!({"samples": values, "lost": lost, "status": status})
    }
    fn next_frame(&self) -> u64 {
        let mut state = self.buffer();
        state.frame = state.frame.saturating_add(1);
        state.frame
    }
    fn push(&self, value: serde_json::Value) {
        let mut state = self.buffer();
        if state.values.len() < 1024 {
            state.values.push(value);
        } else {
            state.lost = true;
        }
    }
}

/// Visual gesture target supplied by an already admitted replica adapter.
#[derive(Resource, Default)]
pub struct ReplicaGestureTargets(
    pub std::collections::BTreeMap<forge_core::EntityId, forge_core::EntityId>,
);

#[derive(Component)]
struct ResolvedHand {
    joint: Option<Entity>,
    offset: Vec3,
}

/// Runtime-only replica observation; the ECS joint is never serialized.
#[derive(Component)]
pub struct ReplicaVisualHand {
    pub actor: forge_core::EntityId,
    pub seat: usize,
    pub joint: Option<Entity>,
    pub offset: Vec3,
    pub gesture: Option<(forge_core::EntityId, f32, Option<bool>)>,
    pub animation_available: bool,
}

#[derive(Component)]
pub(super) struct VisualHandle {
    pub target: forge_core::EntityId,
    pub offset: Vec3,
}

fn unique_hand(
    candidates: impl Iterator<Item = (Entity, AnimationTargetId, Entity)>,
    target: AnimationTargetId,
    player: Entity,
) -> Option<Entity> {
    let mut matching = candidates.filter(|(_, id, owner)| *id == target && *owner == player);
    let first = matching.next()?.0;
    if matching.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// Resources and queries sampled only during explicit visual qualification.
#[derive(bevy::ecs::system::SystemParam)]
pub struct VisualContactObservation<'w, 's> {
    trace: Res<'w, VisualContactSamples>,
    time: Res<'w, Time>,
    runtime: Option<Res<'w, crate::gameplay::GameplayRuntime>>,
    replica: Option<Res<'w, super::ReplicaGesturePhases>>,
    replica_targets: Option<Res<'w, ReplicaGestureTargets>>,
    players: Query<'w, 's, (&'static Playback, Option<&'static ResolvedHand>)>,
    remote_hands: Query<'w, 's, &'static ReplicaVisualHand>,
    globals: Query<'w, 's, &'static GlobalTransform>,
    handles: Query<'w, 's, (&'static VisualHandle, &'static GlobalTransform)>,
}

fn emit_remote_contacts(
    remote_hands: &Query<&ReplicaVisualHand>,
    emit: &impl Fn(
        forge_core::EntityId,
        Option<usize>,
        forge_core::EntityId,
        f32,
        Option<Entity>,
        Vec3,
        bool,
        Option<bool>,
    ),
) {
    for hand in remote_hands {
        if let Some((door, phase, door_open)) = hand.gesture {
            emit(
                hand.actor,
                Some(hand.seat),
                door,
                phase,
                hand.joint,
                hand.offset,
                hand.animation_available,
                door_open,
            );
        }
    }
}

/// Measure final visual transforms after animation and transform propagation.
pub fn collect_visual_contacts(observation: VisualContactObservation) {
    let VisualContactObservation {
        trace,
        time,
        runtime,
        replica,
        replica_targets,
        players,
        remote_hands,
        globals,
        handles,
    } = observation;
    let frame = trace.next_frame();
    let elapsed = time.elapsed_secs_f64();
    let tick = runtime.as_deref().map(|value| value.session().state().tick);
    let emit = |actor,
                seat,
                door,
                phase,
                joint: Option<Entity>,
                offset: Vec3,
                animation_available: bool,
                door_open: Option<bool>| {
        let mut matches = handles
            .iter()
            .filter(|(candidate, _)| candidate.target == door);
        let handle = matches.next();
        let ambiguous = matches.next().is_some();
        let hand_world =
            joint.and_then(|joint| globals.get(joint).ok().map(|g| g.transform_point(offset)));
        let door_world = handle
            .filter(|_| !ambiguous)
            .map(|(marker, global)| global.transform_point(marker.offset));
        let status = match (hand_world, door_world) {
            _ if !animation_available => "animation_indisponible",
            (None, _) => "main_indisponible",
            (_, None) if ambiguous => "poignee_ambigue",
            (_, None) => "poignee_indisponible",
            (Some(hand), Some(handle)) if !hand.is_finite() || !handle.is_finite() => {
                "pose_non_finie"
            }
            (Some(hand), Some(handle)) if !hand.distance(handle).is_finite() => {
                "distance_non_finie"
            }
            _ => "mesure",
        };
        let mut sample = serde_json::json!({"actor":actor,"seat":seat,"door":door,"phase":phase,"sample_tick":tick,"sample_frame":frame,"sample_time_s":elapsed,"door_open":door_open,"status":status});
        if status == "mesure"
            && let (Some(hand), Some(handle)) = (hand_world, door_world)
        {
            sample["hand_m"] = serde_json::json!(hand.to_array());
            sample["handle_m"] = serde_json::json!(handle.to_array());
            sample["distance_m"] = serde_json::json!(hand.distance(handle));
        }
        trace.push(sample);
    };
    let mut found = false;
    for (playback, hand) in &players {
        let local = runtime
            .as_deref()
            .and_then(|value| gesture_details(value.session(), playback.target));
        let remote = replica_gesture(replica.as_deref(), playback.target).and_then(|phase| {
            replica_targets
                .as_deref()?
                .0
                .get(&playback.target)
                .copied()
                .map(|door| (door, phase))
        });
        let Some((door, phase)) = local.or(remote) else {
            continue;
        };
        found = true;
        emit(
            playback.target,
            None::<usize>,
            door,
            phase,
            hand.and_then(|value| value.joint),
            hand.map_or(Vec3::ZERO, |value| value.offset),
            playback.clips[4].is_some(),
            runtime.as_deref().and_then(|value| {
                value
                    .session()
                    .state()
                    .objects
                    .get(&door)
                    .map(|state| state.open)
            }),
        );
    }
    emit_remote_contacts(&remote_hands, &emit);
    if !found && let Some(runtime) = runtime.as_deref() {
        let actor = runtime.session().document().player;
        if let Some((door, phase)) = gesture_details(runtime.session(), actor) {
            trace.push(serde_json::json!({"actor":actor,"door":door,"phase":phase,"sample_tick":tick,"sample_frame":frame,"sample_time_s":elapsed,"status":"animation_indisponible"}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_marker_requires_one_joint_and_reports_bounded_loss() {
        let owner = Entity::from_bits(1);
        let foreign = Entity::from_bits(2);
        let one = Entity::from_bits(3);
        let two = Entity::from_bits(4);
        let target = AnimationTargetId::from_name(&Name::new("hand"));
        assert_eq!(
            unique_hand([(one, target, owner)].into_iter(), target, owner),
            Some(one)
        );
        assert_eq!(
            unique_hand(
                [(one, target, owner), (two, target, owner)].into_iter(),
                target,
                owner
            ),
            None
        );
        assert_eq!(
            unique_hand([(one, target, foreign)].into_iter(), target, owner),
            None
        );
        let trace = VisualContactSamples::default();
        for value in 0..1026 {
            trace.push(serde_json::json!(value));
        }
        let sample = trace.take();
        assert_eq!(sample["samples"].as_array().unwrap().len(), 1024);
        assert_eq!(sample["lost"], true);
        assert_eq!(trace.take()["lost"], false);
    }

    #[test]
    fn absent_replica_preserves_solo_and_invalid_replica_phase_is_ignored() {
        let target = forge_core::EntityId::deterministic("gesture/replica");
        assert_eq!(replica_gesture(None, target), None);
        let mut phases = super::super::ReplicaGesturePhases::default();
        phases.0.insert(target, f32::NAN);
        assert_eq!(replica_gesture(Some(&phases), target), None);
        phases.0.insert(target, 0.5);
        assert_eq!(
            replica_gesture(Some(&phases), target).map(f32::to_bits),
            Some(0.5_f32.to_bits())
        );
        assert_eq!(
            replica_gesture(Some(&phases), forge_core::EntityId::deterministic("other")),
            None
        );
    }

    #[test]
    fn gesture_phase_follows_simulation_after_contact_and_resume() {
        use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId};
        use forge_gameplay::{
            ActionObservation, ActorObservation, DoorGestureDefinition, GameAction, GameRequest,
            GameSession, GameplayDocument, ObjectPhysics, PhysicsFrame, SimulationDefinition,
        };
        let player = EntityId::deterministic("gesture/player");
        let door = EntityId::deterministic("gesture/door");
        let source: GameplayDocument = serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1, "module_id":ModuleId::deterministic("gesture"), "area_id":AreaId::deterministic("gesture"), "player":player,
            "profile":{"id":"gesture.test", "version":1, "interaction_range_m":3.0, "attack_range_m":2.0, "attack_damage":20, "attack_stamina_cost":5, "max_stamina":100, "max_action_receipts":64, "max_events_per_tick":64},
            "actors":[{"id":player,"name":"Player","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":8,"dialogue":null,"patrol":[],"flees_danger":false}],
            "items":[],"objects":[{"id":door,"name":"Door","position":{"x":1,"y":0,"z":0},"kind":{"kind":"door","initially_open":false},"physics":ObjectPhysics::default()}],
            "places":[],"dialogues":[],"quests":[]
        })).unwrap();
        let mut simulation = SimulationDefinition::default();
        simulation.door_gestures.insert(
            door,
            DoorGestureDefinition {
                version: 1,
                duration_ms: 1000,
                contact_ms: 200,
            },
        );
        let source = source.with_simulation_definition(Some(simulation)).unwrap();
        let hash = ContentHash::from_bytes([31; 32]);
        let mut game = GameSession::new(source.clone(), hash).unwrap();
        let request = GameRequest {
            command_id: CommandId::deterministic("gesture/start"),
            expected_sequence: 0,
            actor: player,
            action: GameAction::SetDoor {
                object: door,
                open: true,
            },
        };
        game.execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                ..default()
            },
        )
        .unwrap();
        let frame = PhysicsFrame {
            source_hash: hash,
            tick: 1,
            simulation_step_ns: Some(200_000_000),
            actors: vec![ActorObservation {
                actor: player,
                position: forge_core::Vec3::ZERO,
            }],
            objects: vec![],
            contacts: vec![],
            heat: vec![],
            danger: vec![],
        };
        game.advance_frame(&frame).unwrap();
        assert_eq!(gesture_fraction(&game, player), Some(0.2));
        let confirmation = GameRequest {
            command_id: CommandId::deterministic("gesture/contact"),
            expected_sequence: 1,
            ..request
        };
        game.execute(
            &confirmation,
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: true,
                water_contact: false,
            },
        )
        .unwrap();
        let saved = game.save_bytes().unwrap();
        let resumed = GameSession::resume(source, hash, &saved, false).unwrap();
        assert_eq!(gesture_fraction(&resumed, player), Some(0.2));
        assert!(resumed.state().objects[&door].open);
    }

    #[test]
    fn clip_targets_must_belong_to_one_selected_skeleton_player() {
        let hip = AnimationTargetId::from_name(&Name::new("hip"));
        let foot = AnimationTargetId::from_name(&Name::new("foot"));
        let other = AnimationTargetId::from_name(&Name::new("other"));
        let player = Entity::from_bits(1);
        let foreign = Entity::from_bits(2);
        let joints = HashMap::from([(hip, player), (foot, player), (other, foreign)]);
        assert_eq!(
            compatible_targets([hip, foot].into_iter(), &joints),
            Some(player)
        );
        assert_eq!(compatible_targets([hip, other].into_iter(), &joints), None);
        assert_eq!(compatible_targets(std::iter::empty(), &joints), None);
        assert_eq!(
            compatible_targets(
                [AnimationTargetId::from_name(&Name::new("missing"))].into_iter(),
                &joints
            ),
            None
        );
    }

    #[test]
    fn locomotion_duplicate_animated_joint_ids_refuse_ambiguous_clip() {
        let hip = AnimationTargetId::from_name(&Name::new("hip"));
        let foot = AnimationTargetId::from_name(&Name::new("foot"));
        let player = Entity::from_bits(1);
        let other = Entity::from_bits(2);
        let joints = unique_joint_owners(
            [(hip, player), (foot, player), (foot, player), (foot, other)].into_iter(),
        );
        assert_eq!(compatible_targets([hip].into_iter(), &joints), Some(player));
        assert_eq!(compatible_targets([foot].into_iter(), &joints), None);
        assert_eq!(compatible_targets([hip, foot].into_iter(), &joints), None);
    }

    fn spawn_gesturing_actor(
        world: &mut World,
        node: AnimationNodeIndex,
        graph: &Handle<AnimationGraph>,
        target: AnimationTargetId,
        actor: forge_core::EntityId,
    ) -> (Entity, Entity, Entity) {
        let root = world
            .spawn((
                Transform::from_xyz(3.0, 0.0, 4.0),
                GlobalTransform::default(),
                Visibility::Visible,
            ))
            .id();
        let mut player = AnimationPlayer::default();
        player.play(node).set_speed(0.0);
        let player = world
            .spawn((
                ChildOf(root),
                player,
                AnimationGraphHandle(graph.clone()),
                Transform::default(),
                GlobalTransform::default(),
                Playback {
                    body: root,
                    target: actor,
                    clips: [
                        None,
                        None,
                        None,
                        None,
                        Some(Clip {
                            node,
                            duration: 1.0,
                        }),
                    ],
                    blend: LocomotionBlend::default(),
                    previous: None,
                    previous_rotation: None,
                },
            ))
            .id();
        let hand = world
            .spawn((
                ChildOf(player),
                target,
                AnimatedBy(player),
                Transform::default(),
                GlobalTransform::default(),
            ))
            .id();
        (root, player, hand)
    }

    struct ContactScene {
        app: App,
        actor: forge_core::EntityId,
        door: forge_core::EntityId,
        hidden: (Entity, Entity, Entity),
        visible: (Entity, Entity, Entity),
        handle: Entity,
    }

    fn contact_scene() -> ContactScene {
        use bevy::{
            animation::{
                animated_field,
                prelude::{AnimatableCurve, AnimatableKeyframeCurve, AnimationPlugin},
            },
            asset::AssetPlugin,
            time::TimeUpdateStrategy,
        };

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            AnimationPlugin,
            bevy::transform::TransformPlugin,
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(100),
        ))
        .init_resource::<super::super::ReplicaGesturePhases>()
        .init_resource::<ReplicaGestureTargets>()
        .init_resource::<VisualContactSamples>()
        .add_systems(Update, drive)
        .add_systems(
            PostUpdate,
            collect_visual_contacts.after(bevy::transform::TransformSystems::Propagate),
        );
        app.insert_resource(PlayerRuntimeProfile(
            forge_world::embedded_visual_valley_player_controller_profile().unwrap(),
        ));
        let actor = forge_core::EntityId::deterministic("visual/contact/actor");
        let target = AnimationTargetId::from_name(&Name::new("hand"));
        let mut clip = AnimationClip::default();
        clip.add_curve_to_target(
            target,
            AnimatableCurve::new(
                animated_field!(Transform::translation),
                AnimatableKeyframeCurve::new([(0.0, Vec3::ZERO), (0.4, Vec3::X), (1.0, Vec3::X)])
                    .unwrap(),
            ),
        );
        let handle = app
            .world_mut()
            .resource_mut::<Assets<AnimationClip>>()
            .add(clip);
        let mut graph = AnimationGraph::new();
        let node = graph.add_clip(handle, 1.0, graph.root);
        let graph = app
            .world_mut()
            .resource_mut::<Assets<AnimationGraph>>()
            .add(graph);
        let create = |world: &mut World| spawn_gesturing_actor(world, node, &graph, target, actor);
        let hidden = create(app.world_mut());
        let visible = create(app.world_mut());
        let door = forge_core::EntityId::deterministic("visual/contact/door");
        app.world_mut()
            .resource_mut::<ReplicaGestureTargets>()
            .0
            .insert(actor, door);
        app.world_mut().entity_mut(hidden.1).insert(ResolvedHand {
            joint: Some(hidden.2),
            offset: Vec3::ZERO,
        });
        app.world_mut().entity_mut(visible.1).insert(ResolvedHand {
            joint: Some(visible.2),
            offset: Vec3::ZERO,
        });
        app.world_mut()
            .entity_mut(hidden.1)
            .insert(ReplicaVisualHand {
                actor,
                seat: 1,
                joint: Some(hidden.2),
                offset: Vec3::ZERO,
                gesture: None,
                animation_available: true,
            });
        let handle = app
            .world_mut()
            .spawn((
                Transform::from_xyz(4.0, 0.0, 4.0),
                GlobalTransform::default(),
                VisualHandle {
                    target: door,
                    offset: Vec3::ZERO,
                },
            ))
            .id();
        ContactScene {
            app,
            actor,
            door,
            hidden,
            visible,
            handle,
        }
    }

    #[test]
    fn replica_gesture_seeks_actual_hand_to_contact_and_keeps_body_fixed() {
        let ContactScene {
            mut app,
            actor,
            door,
            hidden,
            visible,
            handle,
        } = contact_scene();
        for (index, phase) in [0.0, 0.1, 0.2, 0.4, 0.7, 0.9].into_iter().enumerate() {
            if index == 1 {
                *app.world_mut().get_mut::<Visibility>(hidden.0).unwrap() = Visibility::Hidden;
            }
            if index == 4 {
                *app.world_mut().get_mut::<Visibility>(hidden.0).unwrap() = Visibility::Visible;
            }
            app.world_mut()
                .resource_mut::<super::super::ReplicaGesturePhases>()
                .0
                .insert(actor, phase);
            app.world_mut()
                .get_mut::<ReplicaVisualHand>(hidden.1)
                .unwrap()
                .gesture = Some((door, phase, None));
            app.update();
            let a = app
                .world()
                .get::<GlobalTransform>(hidden.2)
                .unwrap()
                .translation();
            let b = app
                .world()
                .get::<GlobalTransform>(visible.2)
                .unwrap()
                .translation();
            assert!(a.distance(b) < 1e-5, "hand pose differs at phase {phase}");
            let handle = app
                .world()
                .get::<GlobalTransform>(handle)
                .unwrap()
                .translation();
            if index == 2 {
                assert!(a.distance(handle) > 0.4, "premature contact");
            }
            if index == 3 {
                assert!(
                    a.distance(handle) < 1e-5,
                    "contact missed: {a:?} {handle:?}"
                );
            }
            let trace = app
                .world_mut()
                .resource_mut::<VisualContactSamples>()
                .take();
            assert_eq!(trace["lost"], false);
            let samples = trace["samples"].as_array().unwrap();
            assert_eq!(samples.len(), 3);
            assert!(
                samples.iter().all(
                    |sample| sample["status"] == "mesure" && sample["door"] == door.to_string()
                )
            );
            assert_eq!(
                samples.iter().filter(|sample| sample["seat"] == 1).count(),
                1
            );
            if index == 2 {
                assert!(
                    samples
                        .iter()
                        .all(|sample| sample["distance_m"].as_f64().unwrap() > 0.4)
                );
            }
            if index == 3 {
                assert!(
                    samples
                        .iter()
                        .all(|sample| sample["distance_m"].as_f64().unwrap() < 1e-5)
                );
            }
            assert_eq!(
                app.world().get::<Transform>(hidden.0).unwrap().translation,
                Vec3::new(3.0, 0.0, 4.0)
            );
        }
    }
}
