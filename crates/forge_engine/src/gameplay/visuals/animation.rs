//! Runtime animation for an admitted model. The physical parent is never animated.
use super::GameplayVisualStatus;
use crate::{
    locomotion_animation::{LocomotionBlend, available_weights},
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
        let joints: HashSet<_> = entities
            .iter()
            .filter_map(|entity| meshes.get(*entity).ok())
            .filter(|mesh| mesh.inverse_bindposes == skin.inverse_bind_matrices)
            .flat_map(|mesh| mesh.joints.iter().copied())
            .collect();
        let joint_targets: HashMap<_, _> = joints
            .iter()
            .filter_map(|joint| targets.get(*joint).ok())
            .map(|(_, target, player)| (*target, player.0))
            .collect();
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
        commands.entity(root).remove::<Pending>();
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
        let turning =
            if playback.clips[3].is_some() && delta > 0.0 && delta.is_finite() && speed < 0.1 {
                playback.previous_rotation.map_or(0.0, |previous| {
                    (previous.angle_between(rotation) / delta / 2.0).clamp(0.0, 1.0)
                })
            } else {
                0.0
            };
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
            .and_then(|runtime| gesture_fraction(runtime.session(), playback.target));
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

/// Recover the phase from the simulation journal, including after reload and
/// after contact was confirmed; rendering visibility never controls time.
fn gesture_fraction(
    session: &forge_gameplay::GameSession,
    actor: forge_core::EntityId,
) -> Option<f32> {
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
                    std::time::Duration::from_nanos(elapsed).as_secs_f32()
                        / std::time::Duration::from_nanos(duration).as_secs_f32()
                });
            }
            _ => (),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
