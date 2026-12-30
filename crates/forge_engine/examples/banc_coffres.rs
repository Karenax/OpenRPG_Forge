use bevy::{
    asset::LoadState,
    camera::RenderTarget,
    gltf::{Gltf, GltfAssetLabel},
    prelude::*,
    render::{
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::{TextureFormat, TextureUsages},
        renderer::{RenderAdapterInfo, RenderDevice},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::ExitCondition,
    winit::WinitPlugin,
    world_serialization::WorldAssetRoot,
};
use forge_engine::source_fragment::SourceFragmentPlugin;
use std::path::PathBuf;
use std::time::{Duration, Instant};
const NAMES: [&str; 3] = ["three", "blender", "relief"];
const TRI: [usize; 3] = [13312, 46156, 160868];

fn tick(app: &mut App, device: &RenderDevice) {
    app.update();
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU fence");
}
fn main() {
    let mut args = std::env::args().skip(1);
    let width: u32 = args.next().unwrap().parse().unwrap();
    assert!(matches!(width, 1920 | 2560 | 3840));
    let height = width * 9 / 16;
    let frames: usize = args.next().unwrap().parse().unwrap();
    assert!(frames > 0);
    let output = PathBuf::from(args.next().unwrap());
    let mode = args.next();
    let confirm = mode.as_deref() == Some("confirmation");
    let player = mode.as_deref() == Some("joueur");
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: output.to_string_lossy().to_string(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .insert_resource(ClearColor(Color::srgb(0.18, 0.22, 0.26)));
    if std::env::var_os("FORGE_BANC_BEVY_SEUL").is_none() {
        app.add_plugins(SourceFragmentPlugin);
    }
    while app.plugins_state() == bevy::app::PluginsState::Adding {
        std::thread::sleep(Duration::from_millis(5));
    }
    app.finish();
    app.cleanup();
    let adapter = app.world().resource::<RenderAdapterInfo>();
    println!(
        "GPU {:?} {} {}",
        adapter.backend, adapter.name, adapter.driver_info
    );
    assert!(
        adapter.name.contains("RX 7800 XT")
            && adapter.vendor == 0x1002
            && adapter.backend == wgpu::Backend::Vulkan
    );
    let device = app.world().resource::<RenderDevice>().clone();
    let mut image = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let world = app.world_mut();
    let camera = world
        .spawn((
            Camera3d::default(),
            RenderTarget::Image(target.clone().into()),
            Msaa::Off,
            Transform::from_xyz(0., 58., 25.).looking_at(Vec3::ZERO, Vec3::Y),
        ))
        .id();
    let plane = world
        .resource_mut::<Assets<Mesh>>()
        .add(Plane3d::default().mesh().size(100., 100.));
    let floor = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(Color::srgb(0.36, 0.35, 0.33));
    world.spawn((Mesh3d(plane), MeshMaterial3d(floor)));
    world.spawn((
        DirectionalLight {
            illuminance: 12000.,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(8., 16., 6.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let server = world.resource::<AssetServer>().clone();
    let handles: Vec<Handle<Gltf>> = NAMES
        .iter()
        .map(|name| server.load(format!("{name}.glb")))
        .collect();
    let scenes: Vec<Handle<WorldAsset>> = NAMES
        .iter()
        .map(|name| server.load(GltfAssetLabel::Scene(0).from_asset(format!("{name}.glb"))))
        .collect();
    let start = Instant::now();
    loop {
        tick(&mut app, &device);
        for h in &handles {
            if let Some(LoadState::Failed(e)) = server.get_load_state(h.id()) {
                panic!("{e}")
            }
        }
        if handles
            .iter()
            .all(|h| server.is_loaded_with_dependencies(h.id()))
        {
            break;
        }
        assert!(start.elapsed().as_secs() < 90, "load timeout");
    }
    let mut roots: Vec<Entity> = Vec::new();
    let mut cases = std::collections::VecDeque::from([(0, 0)]);
    for model in 0..4 {
        for count in [16, 64, 144, 256, 400, 576, 784, 1024, 1296, 1600] {
            cases.push_back((model, count));
        }
    }
    if confirm {
        cases.clear();
        if width == 2560 {
            for count in [400, 444, 488] {
                cases.push_back((0, count));
                cases.push_back((0, count));
            }
        }
        if width == 2560 {
            for count in [100, 120, 144] {
                cases.push_back((2, count));
                cases.push_back((2, count));
            }
        }
        for count in [50, 64, 100, 144, 192, 224, 240] {
            cases.push_back((3, count));
            cases.push_back((3, count));
        }
        cases.push_back((3, 64));
    } else {
        cases.push_back((0, 0));
    }
    if player {
        cases.clear();
        for count in [8, 16, 24, 32, 40, 48, 56, 64] {
            cases.push_back((3, count));
            cases.push_back((3, count));
        }
    }
    let mut index = 0;
    let mut last_ok = [0; 4];
    let mut upper = [0; 4];
    let mut repeats = [false; 4];
    while let Some((model, count)) = cases.pop_front() {
        let close = player || confirm && cases.is_empty();
        let name = if close {
            "joueur"
        } else if count == 0 {
            "vide"
        } else if model == 3 {
            "mixte"
        } else {
            NAMES[model]
        };
        let world = app.world_mut();
        for e in roots.drain(..) {
            world.despawn(e);
        }
        let mut triangles = 0;
        let side = (count as f32).sqrt().ceil() as usize;
        for i in 0..count {
            let which = if model == 3 { i % 3 } else { model };
            triangles += TRI[which];
            let x = (i % side) as f32 - (side as f32 - 1.) / 2.;
            let z = (i / side) as f32 - (side as f32 - 1.) / 2.;
            roots.push(
                world
                    .spawn((
                        WorldAssetRoot(scenes[which].clone()),
                        Transform::from_xyz(x * 1.25, 0., z * 1.15),
                    ))
                    .id(),
            );
        }
        let mut times = Vec::with_capacity(frames);
        let mut meshes = 0;
        for frame in 0..frames + 30 {
            let pos = if close {
                Vec3::new(1.2 * (frame as f32 * 0.04).sin(), 1.7, 7.)
            } else {
                Vec3::new(1.5 * (frame as f32 * 0.04).sin(), 58., 25.)
            };
            *app.world_mut().get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y);
            if frame == 29 {
                let w = app.world_mut();
                meshes = w.query::<&Mesh3d>().iter(w).count() - 1;
                let expected = if model == 3 {
                    (0..count).map(|i| [7, 8, 11][i % 3]).sum()
                } else {
                    count * [7, 8, 11][model]
                };
                assert_eq!(meshes, expected);
            }
            let t = Instant::now();
            tick(&mut app, &device);
            if frame >= 30 {
                times.push(t.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / frames as f64;
        let tail = frames.div_ceil(100);
        let low = 1000. * tail as f64 / times[frames - tail..].iter().sum::<f64>();
        println!(
            "RESULT {width} {index} {name} {count} {triangles} {meshes} {frames} {mean:.3} {:.3} {:.3} {:.3} {:.3} {low:.2}",
            times[frames / 2],
            times[(frames * 95).div_ceil(100) - 1],
            times[(frames * 99).div_ceil(100) - 1],
            times[frames - 1]
        );
        index += 1;
        let passed = times[(frames * 95).div_ceil(100) - 1] <= 1000. / 60. && low >= 50.;
        if !confirm && !player && count > 0 && !repeats[model] {
            if passed {
                last_ok[model] = count;
            } else {
                upper[model] = count;
                cases.retain(|(m, n)| *m != model || *n == 0);
            }
            if upper[model] > 0 && upper[model] - last_ok[model] > 8 {
                cases.push_front((model, (last_ok[model] + upper[model]) / 2));
            } else if upper[model] > 0 || count == 1600 {
                repeats[model] = true;
                if last_ok[model] > 0 {
                    cases.push_front((model, last_ok[model]));
                }
            }
        }
        if count > 0
            && (close && (count == 32 || count == 64)
                || count == 576
                || repeats[model] && count == last_ok[model]
                || count == 64 && model == 0)
        {
            let path = output.join(format!("{width}-{name}-{count}.png"));
            app.world_mut()
                .spawn(Screenshot::image(target.clone()))
                .observe(save_to_disk(path));
            for _ in 0..8 {
                tick(&mut app, &device);
            }
        }
    }
}
