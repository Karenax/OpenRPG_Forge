//! Session seats select animated models from the admitted module inventory.
use bevy::{
    animation::{AnimatedBy, AnimationTargetId},
    asset::RecursiveDependencyLoadState,
    ecs::system::SystemParam,
    gltf::{Gltf, GltfSkin},
    mesh::skinning::SkinnedMesh,
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use forge_engine::gameplay::visuals::unique_joint_owners;
use forge_engine::{
    PlayerRuntimeSnapshot,
    locomotion_animation::{LocomotionBlend, available_weights, turn_weight},
    player_controller::{ForgePlayerCharacter, PlayerRuntimeProfile},
};
use forge_project::module_gameplay_visuals::GameplayAnimationProfile;
use std::collections::{HashMap, HashSet};

const CLIPS: [&str; 3] = ["Idle", "Walking_A", "Running_A"];
const MODEL_YAW: f32 = std::f32::consts::PI;

#[derive(Component)]
struct Pending {
    gltf: Handle<Gltf>,
    governed: bool,
    gesture: Option<GameplayAnimationProfile>,
    contact: Option<(
        forge_core::EntityId,
        forge_project::module_gameplay_visuals::VisualContactAnchor,
    )>,
}

#[derive(Component)]
struct GestureSeat(usize);

#[derive(Component, Default)]
pub(super) struct Motion {
    blend: LocomotionBlend,
    speed_mps: f32,
    previous_heading: Option<Quat>,
    turning: f32,
}

impl Motion {
    pub(super) fn update(&mut self, displacement: Vec3, dt: f32) {
        if dt > 0.0 {
            self.update_speed(displacement.xz().length() / dt, dt);
        }
    }

    fn update_speed(&mut self, speed: f32, dt: f32) {
        if speed.is_finite() && dt.is_finite() && dt > 0.0 {
            self.speed_mps = speed.max(0.0);
        }
        self.blend.update(speed, dt);
    }

    fn observe_heading(&mut self, heading: Quat, dt: f32) {
        if !heading.is_finite() {
            return;
        }
        self.turning = self.previous_heading.map_or(0.0, |previous| {
            turn_weight(self.speed_mps, previous.angle_between(heading), dt, true)
        });
        self.previous_heading = Some(heading);
    }
}

#[derive(Clone, Copy)]
struct ClipBinding {
    node: AnimationNodeIndex,
    duration: f32,
}

#[derive(Component)]
struct Playback {
    graph: Handle<AnimationGraph>,
    clips: [Option<ClipBinding>; 4],
    gesture: Option<GestureBinding>,
    authored: Option<AuthoredTargets>,
    contact: Option<(
        forge_core::EntityId,
        forge_project::module_gameplay_visuals::VisualContactAnchor,
    )>,
}

#[derive(Clone)]
struct AuthoredTargets {
    skin: Option<Handle<GltfSkin>>,
    clips: [Option<Handle<AnimationClip>>; 4],
    legacy_locomotion: bool,
}

#[derive(Clone)]
struct GestureBinding {
    clip: Handle<AnimationClip>,
    playback: ClipBinding,
}

#[derive(Component)]
struct Actor {
    root: Entity,
    clips: [Option<ClipBinding>; 4],
    gesture: Option<ClipBinding>,
}

#[derive(Component)]
struct LocalAvatar;

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    assets: &AssetServer,
    model: &super::super::gesture_profile::AvatarModel,
    seat: usize,
    gesture: Option<GameplayAnimationProfile>,
    contact: Option<(
        forge_core::EntityId,
        forge_project::module_gameplay_visuals::VisualContactAnchor,
    )>,
) -> Entity {
    commands
        .entity(root)
        .insert((Motion::default(), GestureSeat(seat)));
    commands
        .spawn((
            Pending {
                gltf: assets.load::<Gltf>(model.path.clone()),
                governed: model.local.is_some(),
                gesture,
                contact,
            },
            ChildOf(root),
            model.local.map_or_else(
                || {
                    Transform::from_xyz(0.0, -0.90, 0.0)
                        .with_rotation(Quat::from_rotation_y(MODEL_YAW))
                },
                |local| {
                    let t = local.translation_m;
                    let r = local.rotation;
                    let s = local.scale;
                    Transform {
                        translation: Vec3::new(t.x, t.y, t.z),
                        rotation: Quat::from_xyzw(r.x, r.y, r.z, r.w),
                        scale: Vec3::new(s.x, s.y, s.z),
                    }
                },
            ),
            Visibility::Inherited,
            forge_engine::source_shadows::casters::scene::NativeSkinnedShadowRoot,
        ))
        .observe(start)
        .id()
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (
            attach_local,
            load,
            project_local,
            project_remote_heading,
            animate,
            trace_missing_avatar,
        )
            .chain()
            .after(super::project_remote),
    );
}

fn attach_local(
    mut commands: Commands,
    player: Query<Entity, Added<ForgePlayerCharacter>>,
    client: Res<super::Client>,
    assets: Res<AssetServer>,
) {
    // The governed visual is already attached to this body by project_replicas.
    if client.governed_player.is_some() {
        return;
    }
    if let Ok(root) = player.single()
        && let Some(Some(model)) = client.avatar_models.get(client.config.seat)
    {
        let avatar = spawn(
            &mut commands,
            root,
            &assets,
            model,
            client.config.seat,
            client
                .avatar_gestures
                .get(client.config.seat)
                .cloned()
                .flatten(),
            client
                .avatar_hands
                .get(client.config.seat)
                .cloned()
                .flatten(),
        );
        commands.entity(avatar).insert(LocalAvatar);
    }
}

fn project_local(
    client: Res<super::Client>,
    player: Res<PlayerRuntimeSnapshot>,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    mut avatar: Query<(&mut Transform, &ChildOf), With<LocalAvatar>>,
    mut motion: Query<&mut Motion, With<ForgePlayerCharacter>>,
) {
    let Ok((mut transform, parent)) = avatar.single_mut() else {
        return;
    };
    let facing = Quat::from_rotation_y(player.camera_yaw_radians + MODEL_YAW);
    if transform.rotation != facing {
        transform.rotation = facing;
    }
    if let Ok(mut motion) = motion.get_mut(parent.parent()) {
        let speed = if client.is_admitted() {
            player.effective_translation.xz().length() / fixed.timestep().as_secs_f32()
        } else {
            0.0
        };
        motion.update_speed(speed, time.delta_secs());
        motion.observe_heading(facing, time.delta_secs());
    }
}

fn project_remote_heading(
    time: Res<Time>,
    mut actors: Query<(&Transform, &Visibility, &mut Motion), Without<ForgePlayerCharacter>>,
) {
    for (transform, visibility, mut motion) in &mut actors {
        if *visibility == Visibility::Hidden {
            *motion = Motion::default();
        } else {
            motion.observe_heading(transform.rotation, time.delta_secs());
        }
    }
}

fn uses_legacy_locomotion(profile: Option<&GameplayAnimationProfile>) -> bool {
    profile.is_none_or(|profile| {
        profile.idle.is_none() && profile.walk.is_none() && profile.run.is_none()
    })
}

fn clip_names(profile: Option<&GameplayAnimationProfile>) -> [Option<&str>; 4] {
    let turn = profile.and_then(|profile| profile.turn.as_deref());
    match profile {
        Some(p) if !uses_legacy_locomotion(Some(p)) => {
            [p.idle.as_deref(), p.walk.as_deref(), p.run.as_deref(), turn]
        }
        _ => [Some(CLIPS[0]), Some(CLIPS[1]), Some(CLIPS[2]), turn],
    }
}

fn load(
    mut commands: Commands,
    pending: Query<(Entity, &Pending)>,
    gltfs: Res<Assets<Gltf>>,
    animations: Res<Assets<AnimationClip>>,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    for (entity, pending) in &pending {
        let Some(gltf) = gltfs.get(&pending.gltf) else {
            if server.load_state(pending.gltf.id()).is_failed() {
                warn!("Cooperative avatar could not be loaded");
                commands.entity(entity).remove::<Pending>();
            }
            continue;
        };
        let dependencies_ready = server.is_loaded_with_dependencies(pending.gltf.id());
        let dependencies_failed = matches!(
            server.get_recursive_dependency_load_state(pending.gltf.id()),
            Some(RecursiveDependencyLoadState::Failed(_))
        );
        if pending.gesture.is_some() && !dependencies_ready && !dependencies_failed {
            continue;
        }
        commands.entity(entity).remove::<Pending>();
        let scene = if pending.governed {
            // The authored visual on the local body uses GltfAssetLabel::Scene(0).
            gltf.scenes.first()
        } else {
            gltf.default_scene.as_ref().or_else(|| gltf.scenes.first())
        };
        let Some(scene) = scene else {
            warn!("Cooperative avatar requires a scene");
            continue;
        };
        let mut graph = AnimationGraph::new();
        let names = clip_names(pending.gesture.as_ref());
        let legacy_locomotion = uses_legacy_locomotion(pending.gesture.as_ref());
        let mut handles: [Option<Handle<AnimationClip>>; 4] = default();
        let clips = std::array::from_fn(|index| {
            let name = names[index]?;
            let clip = gltf.named_animations.get(name)?.clone();
            let duration = animations.get(&clip)?.duration();
            if !duration.is_finite() || duration <= 0.0 {
                return None;
            }
            if !legacy_locomotion || index == 3 {
                handles[index] = Some(clip.clone());
            }
            Some(ClipBinding {
                node: graph.add_clip(clip, 1.0, graph.root),
                duration,
            })
        });
        if names
            .iter()
            .zip(clips.iter())
            .any(|(name, clip)| name.is_some() && clip.is_none())
        {
            warn!("Cooperative avatar has missing locomotion clips; using available poses");
        }
        let authored = pending.gesture.as_ref().map(|profile| AuthoredTargets {
            skin: gltf.skins.get(profile.skin_index as usize).cloned(),
            clips: handles,
            legacy_locomotion,
        });
        let gesture = pending
            .gesture
            .as_ref()
            .filter(|_| dependencies_ready)
            .and_then(|profile| {
                let name = profile.interact.as_ref()?;
                let handle = gltf.named_animations.get(name.as_str())?.clone();
                let duration = animations.get(&handle)?.duration();
                if !duration.is_finite() || duration <= 0.0 {
                    return None;
                }
                Some(GestureBinding {
                    playback: ClipBinding {
                        node: graph.add_clip(handle.clone(), 1.0, graph.root),
                        duration,
                    },
                    clip: handle,
                })
            });
        if pending
            .gesture
            .as_ref()
            .is_some_and(|profile| profile.interact.is_some())
            && gesture.is_none()
        {
            warn!("Cooperative interaction clip unavailable");
        }
        commands.entity(entity).insert((
            WorldAssetRoot(scene.clone()),
            Playback {
                graph: graphs.add(graph),
                clips,
                gesture,
                authored,
                contact: pending.contact.clone(),
            },
        ));
    }
}

#[derive(SystemParam)]
struct GestureAssets<'w, 's> {
    skins: Res<'w, Assets<GltfSkin>>,
    animations: Res<'w, Assets<AnimationClip>>,
    meshes: Query<'w, 's, &'static SkinnedMesh>,
    targets: Query<'w, 's, (Entity, &'static AnimationTargetId, &'static AnimatedBy)>,
    seats: Query<'w, 's, &'static GestureSeat>,
    trace: Option<Res<'w, forge_engine::gameplay::visuals::VisualContactSamples>>,
}

fn select_avatar_player(
    playback: &Playback,
    entities: &[Entity],
    assets: &GestureAssets,
) -> Option<Entity> {
    playback.authored.as_ref().and_then(|authored| {
        let skin = assets.skins.get(authored.skin.as_ref()?)?;
        let joints: HashSet<_> = entities
            .iter()
            .filter_map(|entity| assets.meshes.get(*entity).ok())
            .filter(|mesh| mesh.inverse_bindposes == skin.inverse_bind_matrices)
            .flat_map(|mesh| mesh.joints.iter().copied())
            .collect();
        let map = unique_joint_owners(
            joints
                .iter()
                .filter_map(|joint| assets.targets.get(*joint).ok())
                .map(|(_, target, owner)| (*target, owner.0)),
        );
        let mut selected = None;
        for handle in authored
            .clips
            .iter()
            .flatten()
            .chain(playback.gesture.iter().map(|gesture| &gesture.clip))
        {
            let clip = assets.animations.get(handle)?;
            let owner = compatible_gesture_targets(clip.curves().keys().copied(), &map)?;
            if selected.is_some_and(|previous| previous != owner)
                || assets.targets.iter().any(|(entity, id, player)| {
                    player.0 == owner && clip.curves().contains_key(id) && !joints.contains(&entity)
                })
            {
                return None;
            }
            selected = Some(owner);
        }
        selected
    })
}

fn resolve_avatar_hand(
    playback: &Playback,
    root: Entity,
    selected: Option<Entity>,
    entities: &[Entity],
    assets: &GestureAssets,
) -> Option<(forge_core::EntityId, usize, Option<Entity>, Vec3)> {
    assets.trace.as_ref().and_then(|_| {
        let (actor, anchor) = playback.contact.as_ref()?;
        let forge_project::module_gameplay_visuals::VisualContactAnchorKind::Hand {
            joint_path,
            local_offset_m,
        } = &anchor.anchor
        else {
            return None;
        };
        let seat = assets.seats.get(root).ok()?.0;
        let joint = selected.and_then(|owner| {
            let skin = assets
                .skins
                .get(playback.authored.as_ref()?.skin.as_ref()?)?;
            let joints: HashSet<_> = entities
                .iter()
                .filter_map(|entity| assets.meshes.get(*entity).ok())
                .filter(|mesh| mesh.inverse_bindposes == skin.inverse_bind_matrices)
                .flat_map(|mesh| mesh.joints.iter().copied())
                .collect();
            let names: Vec<_> = joint_path.iter().cloned().map(Name::new).collect();
            let wanted = AnimationTargetId::from_names(names.iter());
            let mut matching = joints
                .iter()
                .filter_map(|entity| assets.targets.get(*entity).ok())
                .filter(|(_, target, player)| **target == wanted && player.0 == owner);
            let first = matching.next()?.0;
            if matching.next().is_some() {
                None
            } else {
                Some(first)
            }
        });
        Some((
            *actor,
            seat,
            joint,
            Vec3::new(local_offset_m.x, local_offset_m.y, local_offset_m.z),
        ))
    })
}

fn start(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    roots: Query<(&Playback, &ChildOf)>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
    assets: GestureAssets,
) {
    let Ok((playback, parent)) = roots.get(ready.entity) else {
        return;
    };
    let mut assigned = false;
    let entities: Vec<_> = children.iter_descendants(ready.entity).collect();
    let selected = select_avatar_player(playback, &entities, &assets);
    if let Some(authored) = playback.authored.as_ref().filter(|_| selected.is_none()) {
        if authored.legacy_locomotion {
            warn!("Cooperative authored gesture or turn unavailable; legacy locomotion retained");
        } else {
            warn!("Cooperative authored skeleton or clips incompatible; static pose retained");
        }
    }
    let marker = resolve_avatar_hand(playback, parent.parent(), selected, &entities, &assets);
    for child in entities {
        if playback
            .authored
            .as_ref()
            .is_some_and(|authored| !authored.legacy_locomotion)
            && selected != Some(child)
        {
            continue;
        }
        if let Ok(mut player) = players.get_mut(child) {
            let mut clips = playback.clips;
            if selected != Some(child) {
                clips[3] = None;
            }
            for (index, clip) in clips.iter().enumerate() {
                if let Some(clip) = clip {
                    player
                        .play(clip.node)
                        .repeat()
                        .set_weight(0.0)
                        .set_speed(if index == 0 { 1.0 } else { 0.0 });
                }
            }
            commands.entity(child).insert((
                AnimationGraphHandle(playback.graph.clone()),
                Actor {
                    root: parent.parent(),
                    clips,
                    gesture: (selected == Some(child))
                        .then(|| playback.gesture.as_ref().map(|g| g.playback))
                        .flatten(),
                },
            ));
            if let Some((actor, seat, joint, offset)) = marker
                && (selected == Some(child) || selected.is_none() && !assigned)
            {
                commands
                    .entity(child)
                    .insert(forge_engine::gameplay::visuals::ReplicaVisualHand {
                        actor,
                        seat,
                        joint,
                        offset,
                        gesture: None,
                        animation_available: selected == Some(child) && playback.gesture.is_some(),
                    });
            }
            assigned = true;
        }
    }
    commands
        .entity(parent.parent())
        .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
    if !assigned {
        if let Some((actor, seat, _, offset)) = marker {
            commands.entity(ready.entity).insert(
                forge_engine::gameplay::visuals::ReplicaVisualHand {
                    actor,
                    seat,
                    joint: None,
                    offset,
                    gesture: None,
                    animation_available: false,
                },
            );
        }
        warn!("Cooperative avatar scene has no animation player");
    }
}

fn trace_missing_avatar(
    mut hands: Query<&mut forge_engine::gameplay::visuals::ReplicaVisualHand, Without<Actor>>,
    mut client: Option<ResMut<super::Client>>,
) {
    let Some(client) = client.as_deref_mut() else {
        return;
    };
    let now = client.started.elapsed();
    for mut hand in &mut hands {
        let projection = client
            .gestures
            .get_mut(hand.seat)
            .and_then(|tracker| tracker.project(now));
        hand.gesture = projection.and_then(|projection| {
            let index = client
                .doors
                .iter()
                .position(|door| door.id == projection.target)?;
            Some((
                projection.target,
                projection.fraction,
                client.door_states.get(index).copied(),
            ))
        });
    }
}

fn animate(
    mut players: Query<(
        &Actor,
        &mut AnimationPlayer,
        Option<&mut forge_engine::gameplay::visuals::ReplicaVisualHand>,
    )>,
    motion: Query<(&Motion, Option<&GestureSeat>)>,
    profile: Res<PlayerRuntimeProfile>,
    mut client: Option<ResMut<super::Client>>,
) {
    let now = client.as_ref().map(|client| client.started.elapsed());
    for (actor, mut player, mut marker) in &mut players {
        let Ok((motion, seat)) = motion.get(actor.root) else {
            continue;
        };
        let projection = if actor.gesture.is_some() || marker.is_some() {
            seat.and_then(|seat| {
                let client = client.as_deref_mut()?;
                let projection = client.gestures.get_mut(seat.0)?.project(now?)?;
                let index = client
                    .doors
                    .iter()
                    .position(|door| door.id == projection.target)?;
                Some((projection, client.door_states.get(index).copied()))
            })
        } else {
            None
        };
        if let Some(marker) = marker.as_deref_mut() {
            marker.gesture = projection.map(|(value, open)| (value.target, value.fraction, open));
        }
        let gesture = actor
            .gesture
            .zip(projection.map(|(value, _)| value.fraction));
        let weights = available_weights(
            motion.blend.weights(&profile.0.controller),
            [
                actor.clips[0].is_some(),
                actor.clips[1].is_some(),
                actor.clips[2].is_some(),
            ],
        );
        let turning = if actor.clips[3].is_some() {
            motion.turning
        } else {
            0.0
        };
        let weights = [
            weights[0] * (1.0 - turning),
            weights[1] * (1.0 - turning),
            weights[2] * (1.0 - turning),
            turning,
        ];
        let frequency = motion.blend.gait_frequency(&profile.0.controller);
        for (index, clip) in actor.clips.iter().enumerate() {
            let Some(clip) = clip else { continue };
            // Walking and running start together and advance at the same gait phase.
            let speed = if index == 0 || index == 3 {
                1.0
            } else {
                clip.duration * frequency
            };
            player
                .play(clip.node)
                .repeat()
                .set_weight(if gesture.is_some() {
                    0.0
                } else {
                    weights[index]
                })
                .set_speed(speed);
        }
        if let Some(clip) = actor.gesture {
            let active = player
                .play(clip.node)
                .set_speed(0.0)
                .set_weight(if gesture.is_some() { 1.0 } else { 0.0 });
            if let Some((_, fraction)) = gesture {
                active.seek_to(clip.duration * fraction);
            }
        }
    }
}

fn compatible_gesture_targets(
    targets: impl Iterator<Item = AnimationTargetId>,
    joints: &HashMap<AnimationTargetId, Entity>,
) -> Option<Entity> {
    let mut selected = None;
    for target in targets {
        let owner = *joints.get(&target)?;
        if selected.is_some_and(|previous| previous != owner) {
            return None;
        }
        selected = Some(owner);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

    #[test]
    fn locomotion_duplicate_animated_joint_ids_refuse_ambiguous_clip() {
        let hip = AnimationTargetId::from_name(&Name::new("hip"));
        let foot = AnimationTargetId::from_name(&Name::new("foot"));
        let player = Entity::from_bits(1);
        let other = Entity::from_bits(2);
        let joints = unique_joint_owners(
            [(hip, player), (foot, player), (foot, player), (foot, other)].into_iter(),
        );
        assert_eq!(
            compatible_gesture_targets([hip].into_iter(), &joints),
            Some(player)
        );
        assert_eq!(
            compatible_gesture_targets([foot].into_iter(), &joints),
            None
        );
        assert_eq!(
            compatible_gesture_targets([hip, foot].into_iter(), &joints),
            None
        );
    }

    #[test]
    fn authored_names_override_legacy_without_a_gesture_and_turn_is_local() {
        let profile = GameplayAnimationProfile {
            version: 1,
            skin_index: 0,
            idle: Some("Rest".into()),
            walk: Some("Walk".into()),
            run: None,
            turn: Some("Turn".into()),
            interact: None,
        };
        assert_eq!(
            clip_names(Some(&profile)),
            [Some("Rest"), Some("Walk"), None, Some("Turn")]
        );
        assert_eq!(
            clip_names(None),
            [Some("Idle"), Some("Walking_A"), Some("Running_A"), None]
        );
        let gesture_only = GameplayAnimationProfile {
            version: 1,
            skin_index: 0,
            idle: None,
            walk: None,
            run: None,
            turn: None,
            interact: Some("Reach".into()),
        };
        assert!(uses_legacy_locomotion(Some(&gesture_only)));
        assert_eq!(clip_names(Some(&gesture_only)), clip_names(None));
        let mut motion = Motion::default();
        motion.observe_heading(Quat::IDENTITY, 0.1);
        motion.observe_heading(Quat::from_rotation_y(0.2), 0.1);
        assert!(motion.turning > 0.9);
        motion.update_speed(1.0, 0.1);
        motion.observe_heading(Quat::from_rotation_y(0.4), 0.1);
        assert_eq!(motion.turning.to_bits(), 0.0_f32.to_bits());
    }

    #[test]
    fn disconnected_remote_reenters_without_a_turn_from_the_old_heading() {
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        let root = world
            .spawn((Transform::default(), Visibility::Visible, Motion::default()))
            .id();
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(100));
        world.run_system_once(project_remote_heading).unwrap();
        world.get_mut::<Transform>(root).unwrap().rotation = Quat::from_rotation_y(0.2);
        world.run_system_once(project_remote_heading).unwrap();
        assert!(world.get::<Motion>(root).unwrap().turning > 0.9);
        *world.get_mut::<Visibility>(root).unwrap() = Visibility::Hidden;
        world.run_system_once(project_remote_heading).unwrap();
        world.get_mut::<Transform>(root).unwrap().rotation =
            Quat::from_rotation_y(std::f32::consts::PI);
        *world.get_mut::<Visibility>(root).unwrap() = Visibility::Visible;
        world.run_system_once(project_remote_heading).unwrap();
        assert_eq!(
            world.get::<Motion>(root).unwrap().turning.to_bits(),
            0.0_f32.to_bits()
        );
    }

    #[test]
    fn gesture_targets_require_one_selected_skeleton_player() {
        let mut world = World::new();
        let first = world.spawn_empty().id();
        let second = world.spawn_empty().id();
        let hand = AnimationTargetId::from_name(&Name::new("hand"));
        let arm = AnimationTargetId::from_name(&Name::new("arm"));
        let missing = AnimationTargetId::from_name(&Name::new("missing"));
        let mut map = HashMap::from([(hand, first), (arm, first)]);
        assert_eq!(
            compatible_gesture_targets([hand, arm].into_iter(), &map),
            Some(first)
        );
        assert_eq!(
            compatible_gesture_targets([hand, missing].into_iter(), &map),
            None
        );
        map.insert(arm, second);
        assert_eq!(
            compatible_gesture_targets([hand, arm].into_iter(), &map),
            None
        );
        assert_eq!(compatible_gesture_targets(std::iter::empty(), &map), None);
    }

    #[test]
    fn hidden_avatar_keeps_its_gait_phase_after_visibility_returns() {
        bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut world = World::new();
        let profile = forge_world::embedded_visual_valley_player_controller_profile().unwrap();
        let speed =
            profile.controller.walk_speed_mps * (1.0 + profile.controller.sprint_multiplier) * 0.5;
        world.insert_resource(PlayerRuntimeProfile(profile));
        world.insert_resource(Time::<()>::default());
        let mut assets = Assets::<AnimationClip>::default();
        let mut graph = AnimationGraph::new();
        let clips = [1.0, 0.8, 0.5, 0.7].map(|duration| {
            let mut clip = AnimationClip::default();
            clip.set_duration(duration);
            Some(ClipBinding {
                node: graph.add_clip(assets.add(clip), 1.0, graph.root),
                duration,
            })
        });
        let mut graphs = Assets::<AnimationGraph>::default();
        let graph = graphs.add(graph);
        world.insert_resource(assets);
        world.insert_resource(graphs);

        let mut meshes = Assets::<Mesh>::default();
        let mesh = meshes.add(Cuboid::default());
        world.insert_resource(meshes);
        let [subject, control] = [0, 1].map(|_| {
            let mut motion = Motion::default();
            motion.update_speed(speed, 1.0);
            let root = world.spawn((motion, Visibility::Visible)).id();
            let player = world
                .spawn((
                    ChildOf(root),
                    Actor {
                        root,
                        clips,
                        gesture: None,
                    },
                    AnimationGraphHandle(graph.clone()),
                    AnimationPlayer::default(),
                    Mesh3d(mesh.clone()),
                ))
                .id();
            (root, player)
        });

        let dt = Duration::from_millis(125);
        for frame in 1..=12 {
            if frame == 3 {
                world.entity_mut(subject.0).insert(Visibility::Hidden);
                world.entity_mut(subject.1).remove::<Mesh3d>();
            } else if frame == 9 {
                world.entity_mut(subject.0).insert(Visibility::Visible);
                world.entity_mut(subject.1).insert(Mesh3d(mesh.clone()));
            }
            world.resource_mut::<Time>().advance_by(dt);
            world.run_system_once(animate).unwrap();
            world
                .run_system_once(bevy::animation::advance_animations)
                .unwrap();
            let hidden = (3..9).contains(&frame);
            assert_eq!(world.get::<Mesh3d>(subject.1).is_none(), hidden);
            assert_eq!(
                world.get::<Visibility>(subject.0) == Some(&Visibility::Hidden),
                hidden
            );
            let actual = world.get::<AnimationPlayer>(subject.1).unwrap();
            let reference = world.get::<AnimationPlayer>(control.1).unwrap();
            let phases = [1, 2].map(|index| {
                let clip = clips[index].unwrap();
                let active = actual.animation(clip.node).unwrap();
                let expected = reference.animation(clip.node).unwrap();
                assert!(active.weight() > 0.0);
                assert!((active.weight() - expected.weight()).abs() < 1e-6);
                assert_eq!(active.completions(), expected.completions());
                assert!(
                    (active.elapsed()
                        - f32::from(u16::try_from(frame).unwrap()) * dt.as_secs_f32())
                    .abs()
                        < 1e-6
                );
                assert!((active.seek_time() - expected.seek_time()).abs() < 1e-6);
                active.seek_time() / clip.duration
            });
            assert!(
                (phases[0] - phases[1]).abs() < 1e-5,
                "phase drift on frame {frame}"
            );
        }
        assert_eq!(
            world.get::<Visibility>(subject.0),
            Some(&Visibility::Visible)
        );
        assert!(world.get::<Mesh3d>(subject.1).is_some());
    }

    fn spawn_walking_actor(
        world: &mut World,
        node: AnimationNodeIndex,
        graph: &Handle<AnimationGraph>,
        target: AnimationTargetId,
        speed: f32,
    ) -> (Entity, Entity) {
        let mut motion = Motion::default();
        motion.update_speed(speed, 1.0);
        let root = world
            .spawn((
                motion,
                Transform::from_xyz(3.0, 0.0, 4.0),
                Visibility::Visible,
            ))
            .id();
        let mut player = AnimationPlayer::default();
        player.play(node).repeat();
        let player = world
            .spawn((
                ChildOf(root),
                Actor {
                    root,
                    clips: [
                        None,
                        Some(ClipBinding {
                            node,
                            duration: 1.0,
                        }),
                        None,
                        None,
                    ],
                    gesture: None,
                },
                player,
                AnimationGraphHandle(graph.clone()),
            ))
            .id();
        let foot = world
            .spawn((
                ChildOf(player),
                target,
                AnimatedBy(player),
                Transform::default(),
            ))
            .id();
        (root, foot)
    }

    #[test]
    fn cooperative_actor_foot_pose_survives_visibility_and_body_remains_fixed() {
        use bevy::{
            animation::{
                animated_field,
                prelude::{AnimatableCurve, AnimatableKeyframeCurve, AnimationPlugin},
            },
            asset::AssetPlugin,
            time::TimeUpdateStrategy,
        };

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), AnimationPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )))
            .add_systems(Update, animate);
        let profile = forge_world::embedded_visual_valley_player_controller_profile().unwrap();
        let speed = profile.controller.walk_speed_mps;
        app.insert_resource(PlayerRuntimeProfile(profile));
        let target = AnimationTargetId::from_name(&Name::new("foot"));
        let mut clip = AnimationClip::default();
        clip.add_curve_to_target(
            target,
            AnimatableCurve::new(
                animated_field!(Transform::translation),
                AnimatableKeyframeCurve::new([
                    (0.0, Vec3::ZERO),
                    (0.5, Vec3::new(0.2, 0.1, 0.0)),
                    (1.0, Vec3::ZERO),
                ])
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
        let create = |world: &mut World| spawn_walking_actor(world, node, &graph, target, speed);
        let hidden = create(app.world_mut());
        let visible = create(app.world_mut());
        let mut moved = false;
        for frame in 0..15 {
            if frame == 3 {
                *app.world_mut().get_mut::<Visibility>(hidden.0).unwrap() = Visibility::Hidden;
            }
            if frame == 9 {
                *app.world_mut().get_mut::<Visibility>(hidden.0).unwrap() = Visibility::Visible;
            }
            app.update();
            let first = app.world().get::<Transform>(hidden.1).unwrap().translation;
            let second = app.world().get::<Transform>(visible.1).unwrap().translation;
            assert!(
                first.distance(second) < 1e-5,
                "foot poses diverged at {frame}: {first:?}, {second:?}"
            );
            moved |= first.length() > 0.01;
            assert_eq!(
                app.world().get::<Transform>(hidden.0).unwrap().translation,
                Vec3::new(3.0, 0.0, 4.0)
            );
        }
        assert!(moved, "the Bevy animation must really move the joint");
    }
}
