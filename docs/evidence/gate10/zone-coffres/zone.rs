use bevy::{
    asset::io::AssetSourceBuilder,
    camera::visibility::VisibleEntities,
    diagnostic::DiagnosticsStore,
    gltf::{Gltf, GltfAssetLabel},
    prelude::*,
    render::{
        diagnostic::RenderDiagnosticsPlugin,
        renderer::{RenderAdapterInfo, RenderDevice},
    },
    world_serialization::WorldAssetRoot,
};
use bevy_rapier3d::prelude::{Collider, QueryFilter, ReadRapierContext, RigidBody};
use forge_engine::native_gameplay::NativeScenarioProjection;
use std::{any::TypeId, collections::HashMap, fs::File, io::Write, path::PathBuf};
const MODELS: [&str; 3] = ["three", "blender", "relief"];
const TRIANGLES: [usize; 3] = [13312, 46156, 160868];
#[derive(Resource)]
struct Bench {
    dir: PathBuf,
    file: File,
    levels: Vec<usize>,
    loaded: Vec<Handle<Gltf>>,
    scenes: Vec<Handle<WorldAsset>>,
    chests: Vec<Entity>,
    count: usize,
    start: u32,
    last: u32,
    ready: usize,
    cached: HashMap<AssetId<Mesh>, usize>,
    output: bool,
    model: Option<usize>,
    settle: u32,
}
pub fn register(app: &mut App) {
    if let Ok(path) = std::env::var("ZONE_ASSETS") {
        app.register_asset_source("bench", AssetSourceBuilder::platform_default(&path, None));
    }
}
pub fn install(app: &mut App) {
    let Ok(path) = std::env::var("ZONE_BENCH") else {
        return;
    };
    let dir = PathBuf::from(path);
    let mut file = File::create(dir.join("bench.csv")).unwrap();
    writeln!(
        file,
        "frame,step,age,count,placed,ready,simulation,colliders,mesh_count,triangles,unknown,gpu"
    )
    .unwrap();
    let levels = std::env::var("ZONE_LEVELS")
        .unwrap_or_else(|_| "0,8,16,24,32,48,64,96,128,0".into())
        .split(',')
        .map(|x| x.parse().unwrap())
        .collect();
    let model = std::env::var("ZONE_MODEL")
        .ok()
        .and_then(|v| MODELS.iter().position(|m| *m == v));
    app.insert_resource(Bench {
        dir,
        file,
        levels,
        loaded: vec![],
        scenes: vec![],
        chests: vec![],
        count: 0,
        start: 0,
        last: 0,
        ready: 0,
        cached: HashMap::new(),
        output: false,
        model,
        settle: std::env::var("ZONE_PERIOD")
            .ok()
            .and_then(|x| x.parse().ok())
            .unwrap_or(140),
    });
    app.add_plugins(RenderDiagnosticsPlugin)
        .add_systems(Startup, load)
        .add_systems(
            Last,
            observe
                .after(forge_engine::native_gameplay::NativeScenarioEvidenceSet)
                .before(bevy::diagnostic::update_frame_count),
        );
}
fn load(
    mut b: ResMut<Bench>,
    server: Res<AssetServer>,
    adapter: Res<RenderAdapterInfo>,
    device: Res<RenderDevice>,
) {
    assert!(
        adapter.name.contains("RX 7800 XT")
            && adapter.vendor == 0x1002
            && format!("{:?}", adapter.backend) == "Vulkan"
    );
    println!("ZONE DEVICE {} {:?}", adapter.name, device.features());
    for name in MODELS {
        let path = format!("bench://{name}.glb");
        b.loaded.push(server.load(path.clone()));
        b.scenes
            .push(server.load(GltfAssetLabel::Scene(0).from_asset(path)));
    }
}
fn observe(
    mut b: ResMut<Bench>,
    mut commands: Commands,
    server: Res<AssetServer>,
    state: Res<NativeScenarioProjection>,
    simulation: Option<Res<forge_engine::PlayerSimulationReady>>,
    physics: ReadRapierContext,
    colliders: Query<&Collider>,
    cameras: Query<(&Camera, &VisibleEntities), With<Camera3d>>,
    meshes: Res<Assets<Mesh>>,
    parts: Query<&Mesh3d>,
    diagnostics: Res<DiagnosticsStore>,
) {
    let frame = state.frame;
    if frame == 0 || b.last == frame {
        return;
    }
    b.last = frame;
    let sim = simulation.as_ref().is_some_and(|s| s.0);
    if b.start == 0 {
        if state.ready
            && sim
            && b.loaded
                .iter()
                .all(|h| server.is_loaded_with_dependencies(h.id()))
        {
            b.ready += 1;
        }
        if b.ready < 45 {
            return;
        }
        b.start = frame;
    }
    let step = ((frame - b.start) / b.settle) as usize;
    if step >= b.levels.len() {
        return;
    }
    let age = (frame - b.start) % b.settle;
    if age == 20
        && matches!(b.count, 0 | 16 | 32 | 64 | 128)
        && std::env::var_os("ZONE_CAPTURE").is_some()
    {
        use bevy::render::view::screenshot::{Screenshot, save_to_disk};
        let path = b.dir.join(format!("zone-{step}-{}.png", b.count));
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if age == 0 {
        let n = b.levels[step];
        while b.chests.len() > n {
            if let Some(e) = b.chests.pop() {
                commands.entity(e).despawn();
            }
        }
        let rapier = physics.single().expect("Rapier actif");
        let mut missed = 0;
        for i in b.chests.len()..n {
            let model = b.model.unwrap_or(i % 3);
            let x = 40. + ((i % 8) as f32 - 3.5) * 1.24;
            let z = -117.5 - (i / 8) as f32 * 1.35;
            let origin = Vec3::new(x, 18., z);
            let hit = rapier.cast_ray(origin, Vec3::NEG_Y, 30., true, QueryFilter::only_fixed());
            let y = hit.map(|(_, d)| 18. - d).unwrap_or_else(|| {
                missed += 1;
                4.62
            });
            let e = commands
                .spawn((
                    WorldAssetRoot(b.scenes[model].clone()),
                    Transform::from_xyz(x, y, z),
                    RigidBody::Fixed,
                ))
                .id();
            commands.entity(e).with_children(|c| {
                c.spawn((
                    Collider::cuboid(0.45, 0.32, 0.25),
                    Transform::from_xyz(0., 0.32, 0.),
                ));
            });
            b.chests.push(e);
        }
        b.count = n;
        println!(
            "ZONE STEP {frame} {n} missed={missed} colliders={}",
            colliders.iter().count()
        );
    }
    let mut tri = 0;
    let mut mesh_count = 0;
    let mut unknown = 0;
    if age % 10 == 0 || age == b.settle - 1 {
        for (camera, visible) in &cameras {
            if !camera.is_active {
                continue;
            }
            for entity in visible.iter(TypeId::of::<Mesh3d>()) {
                let Ok(m) = parts.get(*entity) else { continue };
                mesh_count += 1;
                if let Some(v) = b.cached.get(&m.id()) {
                    tri += *v;
                    continue;
                }
                if let Some(mesh) = meshes.get(m) {
                    let count = mesh
                        .indices()
                        .map_or_else(|| mesh.count_vertices(), |i| i.len())
                        / 3;
                    b.cached.insert(m.id(), count);
                    tri += count;
                } else {
                    unknown += 1;
                }
            }
        }
    }
    let mut gpu = String::new();
    for d in diagnostics.iter() {
        let path = d.path().to_string();
        if path.ends_with("clipper_invocations")
            || path.ends_with("clipper_primitives_out")
            || path.ends_with("elapsed_gpu")
        {
            if let Some(v) = d.value() {
                gpu.push_str(&format!("{path}={v:.3};"))
            }
        }
    }
    if !b.output && !gpu.is_empty() {
        std::fs::write(b.dir.join("gpu.txt"), &gpu).unwrap();
        b.output = true;
    }
    let placed: usize = (0..b.count)
        .map(|i| TRIANGLES[b.model.unwrap_or(i % 3)])
        .sum();
    let count = b.count;
    writeln!(
        b.file,
        "{frame},{step},{age},{count},{placed},{},{},{},{mesh_count},{tri},{unknown},{gpu}",
        state.ready,
        sim,
        colliders.iter().count()
    )
    .unwrap();
}
