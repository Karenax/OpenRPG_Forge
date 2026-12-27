//! Session seats select animated models from the admitted module inventory.
use bevy::{
    gltf::Gltf,
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::{
    PlayerRuntimeSnapshot,
    locomotion_animation::{LocomotionBlend, available_weights},
    player_controller::{ForgePlayerCharacter, PlayerRuntimeProfile},
};

const CLIPS: [&str; 3] = ["Idle", "Walking_A", "Running_A"];
const MODEL_YAW: f32 = std::f32::consts::PI;

pub(super) fn models(module: &LoadedModuleZone) -> Vec<String> {
    (1..=forge_gameplay::MAX_COOPERATIVE_PLAYERS)
        .map(|seat| format!("avatars/party-{seat:02}.glb"))
        .take_while(|path| {
            module
                .manifest
                .assets
                .iter()
                .any(|asset| asset.file_path == *path)
        })
        .collect()
}

#[derive(Component)]
struct Pending(Handle<Gltf>);

#[derive(Component, Default)]
pub(super) struct Motion {
    blend: LocomotionBlend,
}

impl Motion {
    pub(super) fn update(&mut self, displacement: Vec3, dt: f32) {
        if dt > 0.0 {
            self.update_speed(displacement.xz().length() / dt, dt);
        }
    }

    fn update_speed(&mut self, speed: f32, dt: f32) {
        self.blend.update(speed, dt);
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
    clips: [Option<ClipBinding>; 3],
}

#[derive(Component)]
struct Actor {
    root: Entity,
    clips: [Option<ClipBinding>; 3],
}

#[derive(Component)]
struct LocalAvatar;

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    assets: &AssetServer,
    path: &str,
) -> Entity {
    commands.entity(root).insert(Motion::default());
    commands
        .spawn((
            Pending(assets.load::<Gltf>(path.to_owned())),
            ChildOf(root),
            Transform::from_xyz(0.0, -0.90, 0.0).with_rotation(Quat::from_rotation_y(MODEL_YAW)),
            Visibility::Inherited,
            forge_engine::source_shadows::casters::scene::NativeSkinnedShadowRoot,
        ))
        .observe(start)
        .id()
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (attach_local, load, project_local, animate)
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
    if let Ok(root) = player.single()
        && let Some(model) = client.avatar_models.get(client.config.seat)
    {
        let avatar = spawn(&mut commands, root, &assets, model);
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
        let Some(gltf) = gltfs.get(&pending.0) else {
            if server.load_state(pending.0.id()).is_failed() {
                warn!("Cooperative avatar could not be loaded");
                commands.entity(entity).remove::<Pending>();
            }
            continue;
        };
        commands.entity(entity).remove::<Pending>();
        let scene = gltf.default_scene.as_ref().or_else(|| gltf.scenes.first());
        let Some(scene) = scene else {
            warn!("Cooperative avatar requires a scene");
            continue;
        };
        let mut graph = AnimationGraph::new();
        let clips = CLIPS.map(|name| {
            let clip = gltf.named_animations.get(name)?.clone();
            let duration = animations.get(&clip)?.duration();
            if !duration.is_finite() || duration <= 0.0 {
                return None;
            }
            Some(ClipBinding {
                node: graph.add_clip(clip, 1.0, graph.root),
                duration,
            })
        });
        if clips.iter().any(Option::is_none) {
            warn!("Cooperative avatar has missing locomotion clips; using available poses");
        }
        commands.entity(entity).insert((
            WorldAssetRoot(scene.clone()),
            Playback {
                graph: graphs.add(graph),
                clips,
            },
        ));
    }
}

fn start(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    roots: Query<(&Playback, &ChildOf)>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let Ok((playback, parent)) = roots.get(ready.entity) else {
        return;
    };
    let mut assigned = false;
    for child in children.iter_descendants(ready.entity) {
        if let Ok(mut player) = players.get_mut(child) {
            for (index, clip) in playback.clips.iter().enumerate() {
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
                    clips: playback.clips,
                },
            ));
            assigned = true;
        }
    }
    commands
        .entity(parent.parent())
        .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
    if !assigned {
        warn!("Cooperative avatar scene has no animation player");
    }
}

fn animate(
    mut players: Query<(&Actor, &mut AnimationPlayer)>,
    motion: Query<&Motion>,
    profile: Res<PlayerRuntimeProfile>,
) {
    for (actor, mut player) in &mut players {
        let Ok(motion) = motion.get(actor.root) else {
            continue;
        };
        let weights = available_weights(
            motion.blend.weights(&profile.0.controller),
            actor.clips.map(|clip| clip.is_some()),
        );
        let frequency = motion.blend.gait_frequency(&profile.0.controller);
        for (index, clip) in actor.clips.iter().enumerate() {
            let Some(clip) = clip else { continue };
            // Walking and running start together and advance at the same gait phase.
            let speed = if index == 0 {
                1.0
            } else {
                clip.duration * frequency
            };
            player
                .play(clip.node)
                .repeat()
                .set_weight(weights[index])
                .set_speed(speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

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
        let clips = [1.0, 0.8, 0.5].map(|duration| {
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
                    Actor { root, clips },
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
}
