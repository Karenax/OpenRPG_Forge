//! Bind the admitted Knight skin and clips to the existing Rapier capsule.
use super::*;
use bevy::{app::AnimationSystems, world_serialization::WorldInstanceReady};
#[derive(Resource, Default)]
struct Evidence {
    idle: bool,
    walk: bool,
    swim: bool,
}
#[derive(Component)]
struct Knight;
#[derive(Component)]
struct Joint {
    rest: Quat,
    side: f32,
    arm: bool,
}
#[derive(Component)]
struct Driver {
    walk: AnimationNodeIndex,
    idle: AnimationNodeIndex,
    walking: Option<bool>,
}
#[derive(Resource)]
struct Library {
    root: Handle<WorldAsset>,
    graph: Handle<AnimationGraph>,
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
}
fn load(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let label = "vault://knight24.glb";
    let (graph, ids) = AnimationGraph::from_clips(
        [36, 72].map(|i| server.load(GltfAssetLabel::Animation(i).from_asset(label))),
    );
    commands.insert_resource(Library {
        root: server.load(GltfAssetLabel::Scene(0).from_asset(label)),
        graph: graphs.add(graph),
        idle: ids[0],
        walk: ids[1],
    });
}
pub(super) fn install(app: &mut App) {
    app.init_resource::<Evidence>()
        .add_systems(Startup, load)
        .add_systems(Update, drive)
        .add_systems(
            PostUpdate,
            stroke
                .after(AnimationSystems)
                .before(bevy::transform::TransformSystems::Propagate),
        );
}
pub(super) fn spawn(w: &mut World, actor: Entity) -> bool {
    let lib = w.resource::<Library>();
    if !w
        .resource::<AssetServer>()
        .is_loaded_with_dependencies(&lib.root)
    {
        eprintln!("N23 Chevalier indisponible · mannequin de secours");
        return false;
    }
    let root = lib.root.clone();
    w.spawn((
        Knight,
        ChildOf(actor),
        WorldAssetRoot(root),
        Transform::from_xyz(0., -0.9, 0.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
    ))
    .observe(bind);
    true
}
fn bind(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    tree: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    players: Query<(), With<AnimationPlayer>>,
    lib: Res<Library>,
) {
    for child in tree.iter_descendants(ready.entity) {
        if players.contains(child) {
            commands.entity(child).insert((
                AnimationGraphHandle(lib.graph.clone()),
                Driver {
                    walk: lib.walk,
                    idle: lib.idle,
                    walking: None,
                },
            ));
        }
        let Ok((name, tf)) = nodes.get(child) else {
            continue;
        };
        let n = name.as_str();
        if n.contains("Sword") || n.contains("Shield") || n == "Knight_Cape" {
            commands.entity(child).insert(Visibility::Hidden);
        }
        if n.starts_with("upperarm.") || n.starts_with("upperleg.") {
            commands.entity(child).insert(Joint {
                rest: tf.rotation,
                side: if n.ends_with(".l") { 1. } else { -1. },
                arm: n.starts_with("upperarm."),
            });
        }
    }
}
fn drive(
    trip: Res<walk::Trip>,
    mut players: Query<(&mut Driver, &mut AnimationPlayer)>,
    mut log: ResMut<Evidence>,
) {
    let s = &trip.water.swimmer;
    let walking = trip.active()
        && trip.grounded_start
        && !s.afloat
        && !s.paused
        && (!trip.water.standing || s.heading != Vec2::ZERO);
    for (mut driver, mut player) in &mut players {
        if driver.walking != Some(walking) {
            player.stop_all();
            player
                .play(if walking { driver.walk } else { driver.idle })
                .repeat();
            driver.walking = Some(walking);
        }
        if s.paused {
            player.pause_all();
        } else {
            player.resume_all();
        }
        if player.playing_animations().any(|(_, a)| a.elapsed() > 0.05) {
            if walking {
                log.walk = true
            } else {
                log.idle = true
            }
        }
    }
}
fn stroke(
    trip: Res<walk::Trip>,
    mut joints: Query<(&Joint, &mut Transform)>,
    mut log: ResMut<Evidence>,
) {
    let s = &trip.water.swimmer;
    if !s.afloat {
        return;
    }
    let mut arms = 0;
    for (j, mut t) in &mut joints {
        let phase = s.elapsed * if s.heading == Vec2::ZERO { 1.45 } else { 4.7 };
        t.rotation = j.rest
            * if j.arm {
                arms += 1;
                Quat::from_rotation_x(j.side * (0.5 + 0.65 * phase.sin()))
                    * Quat::from_rotation_z(j.side * (0.4 + 0.65 * phase.cos()))
            } else {
                Quat::from_rotation_x(j.side * 0.34 * (phase * 1.9).sin())
            };
    }
    log.swim |= arms == 2 && s.heading != Vec2::ZERO;
}
pub(super) fn verify(w: &World) -> Answer<()> {
    let log = w.resource::<Evidence>();
    println!(
        "N23 squelette · repos {} · marche {} · nage {}",
        log.idle, log.walk, log.swim
    );
    if !log.walk || !log.swim || !log.idle {
        return Err("Animation du chevalier incomplète.".into());
    }
    Ok(())
}
