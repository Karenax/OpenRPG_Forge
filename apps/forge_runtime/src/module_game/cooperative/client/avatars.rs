//! Session seats select animated models from the admitted module inventory.
use bevy::{
    gltf::Gltf,
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use forge_delivery::module_runtime::LoadedModuleZone;

const CLIPS: [&str; 3] = ["Idle", "Walking_A", "Running_A"];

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
    speed: f32,
}

impl Motion {
    pub(super) fn update(&mut self, displacement: Vec3, dt: f32) {
        if dt > 0.0 {
            let speed = displacement.xz().length() / dt;
            self.speed += (speed - self.speed) * (1.0 - (-12.0 * dt).exp());
        }
    }

    fn clip(&self) -> usize {
        if self.speed >= 4.0 {
            2
        } else if self.speed >= 0.2 {
            1
        } else {
            0
        }
    }
}

#[derive(Component)]
struct Playback {
    graph: Handle<AnimationGraph>,
    nodes: [AnimationNodeIndex; 3],
}

#[derive(Component)]
struct Actor {
    root: Entity,
    nodes: [AnimationNodeIndex; 3],
}

pub(super) fn spawn(commands: &mut Commands, root: Entity, assets: &AssetServer, path: &str) {
    commands.entity(root).insert(Motion::default());
    commands
        .spawn((
            Pending(assets.load::<Gltf>(path.to_owned())),
            ChildOf(root),
            Transform::from_xyz(0.0, -0.90, 0.0)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            Visibility::Inherited,
            forge_engine::source_shadows::casters::scene::NativeSkinnedShadowRoot,
        ))
        .observe(start);
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, (load, animate).chain().after(super::project_remote));
}

fn load(
    mut commands: Commands,
    pending: Query<(Entity, &Pending)>,
    gltfs: Res<Assets<Gltf>>,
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
        let clips = CLIPS.map(|name| gltf.named_animations.get(name).cloned());
        let (Some(scene), [Some(idle), Some(walk), Some(run)]) = (scene, clips) else {
            warn!("Cooperative avatar requires a scene and all locomotion clips");
            continue;
        };
        let (graph, nodes) = AnimationGraph::from_clips([idle, walk, run]);
        let nodes = [nodes[0], nodes[1], nodes[2]];
        commands.entity(entity).insert((
            WorldAssetRoot(scene.clone()),
            Playback {
                graph: graphs.add(graph),
                nodes,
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
            player.play(playback.nodes[0]).repeat();
            commands.entity(child).insert((
                AnimationGraphHandle(playback.graph.clone()),
                Actor {
                    root: parent.parent(),
                    nodes: playback.nodes,
                },
            ));
            assigned = true;
        }
    }
    if assigned {
        commands
            .entity(parent.parent())
            .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
    } else {
        warn!("Cooperative avatar scene has no animation player");
    }
}

fn animate(mut players: Query<(&Actor, &mut AnimationPlayer)>, motion: Query<&Motion>) {
    for (actor, mut player) in &mut players {
        let Ok(motion) = motion.get(actor.root) else {
            continue;
        };
        let node = actor.nodes[motion.clip()];
        if !player.is_playing_animation(node) {
            player.stop_all().play(node).repeat();
        }
    }
}
