// Bevy owns the window and the entire scene. Wry hosts the transparent tools.
extern crate forge_engine;
#[allow(unsafe_code)]
mod composition;
#[cfg(studio24)]
#[path = "../../src/native_vulkan/dock.rs"]
#[allow(unsafe_code)]
mod dock;
#[cfg(edit)]
#[path = "../N3/editor.rs"]
mod editor;
#[cfg(studio24)]
#[path = "../N24/light.rs"]
mod light;
#[cfg(studio24)]
mod sampled;
#[cfg(scene)]
#[path = "../N6/workspace.rs"]
mod workspace;
use bevy::{
    prelude::*,
    render::{
        RenderPlugin,
        renderer::RenderAdapterInfo,
        settings::{Backends, RenderCreation, WgpuSettings},
    },
    window::{PrimaryWindow, WindowPosition, WindowResolution},
    winit::WINIT_WINDOWS,
};
use forge_engine::{
    DiagnosticsOverlaySettings, VegetationProjectionStats, VisualValleyEnvironmentPlugin,
    VisualValleyPlugin, VisualValleyStats, VisualValleyVegetationPlugin, VisualValleyWaterPlugin,
    VisualValleyWeatherPlugin, WaterProjectionStats, WorldSketchBridgeDeck,
    WorldSketchBridgePlugin, WorldSketchBridgeStats,
};
use forge_world::{
    RoadSurfaceProjection, WorldSketchDocument, WorldSketchSplineKind, compile_world_sketch,
    water_from_carved_spline,
};
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, channel},
    time::Instant,
};
use wry::{WebContext, WebView, WebViewBuilder};

type ProbeResult<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy)]
struct Shot {
    eye: Vec3,
    focus: Vec3,
    fov: f32,
    near: f32,
    far: f32,
}
#[derive(Resource)]
struct Orbit {
    #[cfg(scene)]
    navigation: workspace::Navigation,
    offset: Vec3,
    shots: [Shot; 4],
    selected: usize,
    yaw: f32,
    tilt: f32,
    zoom: f32,
    dirty: bool,
}
impl Orbit {
    fn select(&mut self, n: usize) {
        let s = self.shots[n];
        self.selected = n;
        #[cfg(scene)]
        {
            self.navigation = workspace::Navigation::new(s.eye.distance(s.focus));
        }
        self.offset = Vec3::ZERO;
        let dir = (s.eye - s.focus).normalize();
        self.yaw = dir.x.atan2(dir.z);
        self.tilt = dir.y.asin();
        self.zoom = 1.;
        self.dirty = true;
    }
    fn pose(&self) -> Transform {
        let s = self.shots[self.selected];
        let (x, z) = self.yaw.sin_cos();
        let (y, d) = self.tilt.sin_cos();
        #[cfg(scene)]
        let distance = self.navigation.distance;
        #[cfg(not(scene))]
        let distance = s.eye.distance(s.focus);
        let eye = s.focus + Vec3::new(x * d, y, z * d) * distance;
        Transform::from_translation(eye + self.offset).looking_at(s.focus + self.offset, Vec3::Y)
    }
}
#[cfg(edit)]
fn map_label(head: &forge_project::zone_authoring::ZoneAuthoringHead) -> &str {
    match head
        .corrections
        .name
        .as_deref()
        .unwrap_or(&head.base.terrain.name)
    {
        "Visual Valley terrain - WorldSketch carved candidate" => "Visual Valley",
        name => name,
    }
}

struct Tools {
    #[cfg(studio24)]
    sampled: bool,
    #[cfg(studio24)]
    dock: Option<dock::Dock>,
    #[cfg(scene)]
    prefs: workspace::Preferences,
    #[cfg(edit)]
    editor: editor::Editor,
    browser: Option<WebView>,
    context: WebContext,
    inbox: Option<Receiver<String>>,
    verified: bool,
    check: bool,
    started: Instant,
    stable: u32,
    stage: u8,
    work: PathBuf,
}
#[cfg(catalog)]
fn html() -> String {
    let page =
        include_str!("../N3/editor.html").replace("</html>", include_str!("../N4/catalog.html"));
    #[cfg(atelier)]
    let page = page.replace("</html>", include_str!("../N5/atelier.html"));
    #[cfg(scene)]
    let page = page.replace("</html>", include_str!("../N6/workspace.html"));
    #[cfg(batch)]
    let page = page.replace("</html>", include_str!("../N7/batch.html"));
    #[cfg(land)]
    let page = page.replace("</html>", include_str!("../N8/land.html"));
    #[cfg(works)]
    let page = page.replace("</html>", include_str!("../N9/works.html"));
    #[cfg(curves)]
    let page = page.replace("</html>", include_str!("../N10/curves.html"));
    #[cfg(simulation)]
    let page = page.replace("</html>", include_str!("../N11/preview.html"));
    #[cfg(flood)]
    let page = page.replace("</html>", include_str!("../N12/flood.html"));
    #[cfg(current)]
    let page = page.replace("</html>", include_str!("../N13/flow.html"));
    #[cfg(swim)]
    let page = page.replace("</html>", include_str!("../N14/swim.html"));
    #[cfg(dry)]
    let page = page.replace("</html>", include_str!("../N15/exit.html"));
    #[cfg(detour)]
    let page = page.replace("</html>", include_str!("../N16/route.html"));
    #[cfg(studio24)]
    let page = page.replace("</html>", include_str!("../N24/light.html"));
    #[cfg(studio24)]
    let page = if std::env::var_os("FORGE_VULKAN_SNAPSHOT").is_some() {
        page.replace(
            "</html>",
            include_str!("../../src/native_vulkan/return.html"),
        )
    } else {
        page
    };
    page
}
#[cfg(all(edit, not(catalog)))]
fn html() -> String {
    include_str!("../N3/editor.html").to_owned()
}
#[cfg(not(edit))]
fn html() -> String {
    include_str!("../../../../Preuves-et-analyses/gate10/N1/studio.html")
        .replace("Île des Veilleurs", "Visual Valley")
        .replace("Étude de cadrage", "Vallée du sud")
        .replace("Île entière", "Vue d’ensemble")
        .replace("Phare des Veilleurs", "Pont du sud")
        .replace("Phare", "Pont du sud")
        .replace("Hameau", "Rivière")
        .replace("Ponton", "Crête")
        .replace("Repères de la carte", "Points de vue")
        .replace("Inclinaison", "Plongée")
        .replace("Vallée du sud", "WorldSketch · 512 m × 512 m")
        .replace("x<24||x>76", "x<6||x>94")
        .replace(
            "M8 21 10 9h4l2 12M7 9h10M9 9V5l3-2 3 2v4M2 5l3 1M22 5l-3 1M5 21h14",
            "M2 9h20M3 19V6M21 19V6M3 18q9-14 18 0M9 6v3m6-3v3",
        )
        .replace(
            "M2 11 12 3l10 8M5 10v11h14V10M10 21v-7h4v7",
            "M2 8q3-4 6 0t6 0t6 0M2 14q3-4 6 0t6 0t6 0M2 20q3-4 6 0t6 0t6 0",
        )
        .replace("#boat", "#isle")
}
fn attach(
    mut tools: NonSendMut<Tools>,
    info: Res<RenderAdapterInfo>,
    window: Single<Entity, With<PrimaryWindow>>,
) -> bevy::prelude::Result {
    println!(
        "N2 Bevy {:?} {} {:04x}:{:04x}",
        info.backend, info.name, info.vendor, info.device
    );
    if ((std::env::var_os("FORGE_VULKAN_DATA").is_none()
        || std::env::var_os("FORGE_VERIFY_RADEON").is_some())
        && (info.vendor != 0x1002 || info.device != 0x747e || !info.name.contains("7800 XT")))
        || format!("{:?}", info.backend) != "Vulkan"
    {
        return Err("Adaptateur Vulkan inattendu".into());
    }
    let (tx, rx) = channel();
    let interactive = !tools.check;
    let page = html();
    #[cfg(studio24)]
    let page = if tools.sampled {
        include_str!("../N3/editor.html")
            .replace("</html>", include_str!("../N4/catalog.html"))
            .replace("</html>", include_str!("../N9/works.html"))
            .replace("</html>", include_str!("../N10/curves.html"))
            .replace(
                "</html>",
                include_str!("../../src/native_vulkan/return.html"),
            )
    } else {
        page
    };
    #[cfg(edit)]
    let page = {
        // Substitute only text nodes after assembling all optional tools.
        let name = map_label(tools.editor.session.head())
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        page.replace("{{map_label}}", &name)
    };
    let browser = WINIT_WINDOWS.with(|windows| -> bevy::prelude::Result<WebView> {
        let windows = windows.borrow();
        let parent = windows
            .get_window(*window)
            .ok_or("Fenêtre Bevy indisponible")?;
        composition::allow_underlay(&**parent)?;
        #[cfg(studio24)]
        if let Some(dock) = &mut tools.dock {
            dock.poll(&**parent)?;
        }
        Ok(WebViewBuilder::new_with_web_context(&mut tools.context)
            .with_focused(interactive)
            .with_transparent(true)
            // Wry starts NavigateToString before registering the handler.
            // Permit that one local bootstrap and reject subsequent navigations.
            .with_navigation_handler({
                let first = std::cell::Cell::new(true);
                move |url| {
                    first.replace(false)
                        && !url.starts_with("http:")
                        && !url.starts_with("https:")
                        && !url.starts_with("file:")
                }
            })
            .with_html(page)
            .with_ipc_handler(move |request| {
                let _ = tx.send(request.body().clone());
            })
            .build(&**parent)?)
    })?;
    tools.browser = Some(browser);
    tools.inbox = Some(rx);
    Ok(())
}
fn input(
    #[cfg(scene)] time: Res<Time<Real>>,
    mut tools: NonSendMut<Tools>,
    #[cfg(studio24)] mut preview: ResMut<light::Preview>,
    mut orbit: ResMut<Orbit>,
    mut camera: Single<
        (&mut Transform, &mut Projection),
        (
            With<Camera3d>,
            Without<forge_engine::scene_camera::OffscreenSceneCamera>,
        ),
    >,
    mut window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) -> bevy::prelude::Result {
    #[cfg(studio24)]
    if let Some(dock) = &mut tools.dock {
        let close = WINIT_WINDOWS.with(|wins| -> bevy::prelude::Result<bool> {
            let wins = wins.borrow();
            dock.poll(&**wins.get_window(window.0).ok_or("Surface Vulkan absente.")?)
        })?;
        if close && let Some(web) = &tools.browser {
            web.evaluate_script("guard('close')")?;
        }
    }
    if tools.started.elapsed().as_secs()
        > if tools.verified {
            if cfg!(works) { 200 } else { 90 }
        } else {
            30
        }
        && (!tools.verified || tools.check)
    {
        return Err("Délai N2 dépassé".into());
    }
    while let Some(msg) = tools.inbox.as_ref().and_then(|rx| rx.try_recv().ok()) {
        let mut args = msg.split_whitespace();
        let kind = args.next();
        let mut num = || {
            args.next()
                .and_then(|x| x.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or_default()
                .clamp(-500., 500.)
        };
        if kind == Some("gpu") {
            println!("N2 WebView2 {msg}");
            if (std::env::var_os("FORGE_VULKAN_DATA").is_none()
                || std::env::var_os("FORGE_VERIFY_RADEON").is_some())
                && !msg.contains("7800 XT")
            {
                return Err("WebView2 hors Radeon".into());
            }
            #[cfg(studio24)]
            if tools.sampled
                && let Some(web) = &tools.browser
            {
                sampled::hierarchy(web, tools.editor.session.head())?;
            }
            tools.verified = true;
            window.1.visible = true;
            #[cfg(studio24)]
            if !tools.check
                && tools.dock.is_some()
                && let Some(src) = std::env::var_os("FORGE_VULKAN_SNAPSHOT")
            {
                std::io::Write::write_all(
                    &mut std::fs::File::create_new(PathBuf::from(src).with_extension("ready"))?,
                    msg.as_bytes(),
                )?;
            }
            orbit.dirty = true;
            continue;
        }
        #[cfg(studio24)]
        if tools.verified && tools.sampled && kind == Some("frame28") {
            if let Some(position) = sampled::target(tools.editor.session.head(), &msg) {
                orbit.frame(position, 9.0);
            }
            continue;
        }
        if !tools.verified {
            continue;
        }
        #[cfg(scene)]
        if tools.preference_message(&msg)? {
            continue;
        }
        #[cfg(scene)]
        if orbit.navigate(&msg) {
            #[cfg(studio24)]
            if tools.sampled {
                orbit.tilt = orbit.tilt.max(0.18);
            }
            continue;
        }
        match kind {
            #[cfg(studio24)]
            Some("day24") => {
                preview.cycle(&msg);
                continue;
            }
            #[cfg(edit)]
            Some("edit") => {
                tools.editor.push(&msg[5..]);
                continue;
            }
            #[cfg(edit)]
            Some("pan") => {
                let (x, z) = orbit.yaw.sin_cos();
                let s = orbit.shots[orbit.selected];
                orbit.offset = orbit.offset
                    + (Vec3::new(-z, 0., x) * num() + Vec3::new(x, 0., z) * num())
                        * s.eye.distance(s.focus)
                        / orbit.zoom
                        * 0.001;
            }
            Some("close") => {
                tools.browser.take();
                exit.write(AppExit::Success);
                return Ok(());
            }
            Some("expand") => WINIT_WINDOWS.with(|wins| {
                if let Some(w) = wins.borrow().get_window(window.0) {
                    w.set_maximized(!w.is_maximized());
                }
            }),
            Some("move") => {
                WINIT_WINDOWS.with(|wins| {
                    if let Some(w) = wins.borrow().get_window(window.0) {
                        let _ = w.drag_window();
                    }
                });
            }
            Some("home") => orbit.select(0),
            Some("go") => orbit.select(num().clamp(0., 3.) as usize),
            Some("drag") => {
                orbit.yaw -= num() * 0.006;
                orbit.tilt = (orbit.tilt + num() * 0.004).clamp(-0.2, 1.53);
            }
            Some("zoom") => {
                orbit.zoom = (orbit.zoom * (1. - num().clamp(-1., 1.) * 0.12)).clamp(0.7, 3.)
            }
            Some("top") => {
                orbit.tilt = 1.53;
                orbit.yaw = 0.;
            }
            _ => continue,
        }
        orbit.dirty = true;
        tools.stable = 0;
    }
    #[cfg(scene)]
    orbit.fly(time.delta_secs());
    if orbit.dirty {
        let s = orbit.shots[orbit.selected];
        *camera.0 = orbit.pose();
        let Projection::Perspective(lens) = &mut *camera.1 else {
            return Err("Projection incompatible".into());
        };
        lens.fov = s.fov / orbit.zoom;
        lens.near = s.near;
        lens.far = s.far;
        #[cfg(not(scene))]
        println!(
            "N2 pose {} {:?} zoom {:.2}",
            orbit.selected, camera.0.translation, orbit.zoom
        );
    }
    Ok(())
}

#[derive(bevy::ecs::system::SystemParam)]
struct Facts<'w> {
    terrain: Option<Res<'w, VisualValleyStats>>,
    water: Option<Res<'w, WaterProjectionStats>>,
    vegetation: Option<Res<'w, VegetationProjectionStats>>,
    bridge: Option<Res<'w, WorldSketchBridgeStats>>,
}
fn feedback(
    mut tools: NonSendMut<Tools>,
    mut orbit: ResMut<Orbit>,
    camera: Single<
        (&Camera, &GlobalTransform),
        (
            With<Camera3d>,
            Without<forge_engine::scene_camera::OffscreenSceneCamera>,
        ),
    >,
    decks: Query<&GlobalTransform, With<WorldSketchBridgeDeck>>,
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    primary: Single<Entity, With<PrimaryWindow>>,
    facts: Facts,
) -> bevy::prelude::Result {
    if !tools.verified {
        return Ok(());
    }
    tools.stable += 1;
    if tools.stable == 5 || window.is_changed() {
        WINIT_WINDOWS.with(|wins| -> bevy::prelude::Result {
            let wins = wins.borrow();
            let parent = wins.get_window(*primary).ok_or("Fenêtre absente")?;
            composition::allow_underlay(&**parent)
        })?;
    }
    let Some(web) = tools.browser.as_ref() else {
        return Ok(());
    };
    if orbit.dirty || tools.stable == 4 || window.is_changed() {
        let anchor = decks
            .iter()
            .next()
            .map_or(Vec3::ZERO, |deck| deck.translation() + Vec3::Y * 2.0);
        let point = camera
            .0
            .world_to_viewport(camera.1, anchor)
            .ok()
            .map_or(Vec2::splat(-1.), |p| p / window.size());
        if tools.stable == 4 {
            println!("N2 pont {anchor:?} écran {point:?}");
        }
        web.evaluate_script(&format!(
            "paint({},{},{},{},{},{})",
            orbit.selected,
            orbit.yaw.to_degrees(),
            orbit.tilt.to_degrees(),
            16. / orbit.zoom,
            point.x * 100.,
            point.y * 100.
        ))?;
        #[cfg(scene)]
        web.evaluate_script(&format!(
            "window.compass6?.({},{},{})",
            orbit.yaw.to_degrees(),
            orbit.tilt.to_degrees(),
            orbit.navigation.distance
        ))?;
        orbit.dirty = false;
    }
    if !cfg!(edit) && tools.check && tools.stable > if tools.stage == 0 { 105 } else { 32 } {
        let web = tools.browser.as_ref().ok_or("WebView absente")?;
        match tools.stage {
            0 => {
                let terrain = facts.terrain.as_ref().ok_or("Terrain absent.")?;
                let water = facts.water.as_ref().ok_or("Eau absente.")?;
                let bridge = facts.bridge.as_ref().ok_or("Pont absent.")?;
                let vegetation = facts.vegetation.as_ref().ok_or("Végétation absente.")?;
                println!(
                    "N2 carte {} chunks={} triangles={} végétation={} eau={} ponts={} maillages_pont={}",
                    terrain.source_hash,
                    terrain.chunks,
                    terrain.triangles,
                    vegetation.placements.accepted_placements,
                    water.vertices,
                    bridge.placements,
                    bridge.visual_mesh_instances
                );
                if terrain.chunks == 0
                    || water.vertices == 0
                    || bridge.visual_mesh_instances == 0
                    || vegetation.placements.accepted_placements == 0
                {
                    return Err("Projection incomplète".into());
                }
                println!("N2 ready 0");
                tools.stage = 1;
            }
            1 if tools.work.join("ack0").exists() => {
                web.evaluate_script("document.querySelectorAll('#places button')[1].click()")?;
                tools.stage = 2;
                tools.stable = 0;
            }
            2 if orbit.selected == 1 => {
                println!("N2 ready 1");
                tools.stage = 3;
            }
            3 if tools.work.join("ack1").exists() => {
                web.evaluate_script("document.getElementById('close').click()")?;
                tools.stage = 4;
            }
            _ => {}
        }
    }
    Ok(())
}

fn main() -> ProbeResult<()> {
    #[cfg(studio24)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-review")) {
        // The archive stores canonical JSON, whereas the transport uses
        // typed serde JSON. Compare exactly after decoding each Forge format.
        let path =
            PathBuf::from(std::env::var_os("FORGE_VULKAN_SNAPSHOT").ok_or("Archive absente.")?);
        use forge_project::zone_authoring::{ZoneAuthoringHead, session::ZoneEditSession};
        let original = ZoneEditSession::from_archive_bytes(&std::fs::read(&path)?)?;
        let edited = ZoneAuthoringHead::from_bytes(&std::fs::read(path.with_extension("review"))?)?;
        if original.head() != &edited || original.head().content_hash()? != edited.content_hash()? {
            return Err("La simulation a changé la carte renvoyée.".into());
        }
        println!("Studio · retour vérifié {}", edited.content_hash()?);
        return Ok(());
    }
    #[cfg(studio24)]
    let incoming = editor::studio_zone()?;
    let sketch = WorldSketchDocument::from_json(include_str!(
        "../../../../examples/visual_valley/world-sketch.v1.json"
    ))?;
    let compiled = compile_world_sketch(&sketch)?;
    let road = RoadSurfaceProjection::from_compiled(&compiled)?;
    let river = compiled
        .spline_carving
        .splines
        .iter()
        .find(|r| r.kind == WorldSketchSplineKind::River)
        .ok_or("Rivière manquante")?;
    #[cfg(dry)]
    let base_channel = BaseChannel(
        river
            .centerline_samples
            .iter()
            .map(|p| Vec2::new(p.x_m, p.z_m))
            .collect(),
        river.authored_width_m * 0.5,
    );
    let mut env = forge_world::embedded_visual_valley_environment_profile()?;
    let mut water = forge_world::embedded_visual_valley_water_document()?;
    let mut weather = forge_world::embedded_visual_valley_weather_profile()?;
    env.revision = sketch.revision;
    water.revision = sketch.revision;
    weather.revision = sketch.revision;
    let terrain = compiled.carved_terrain;
    #[cfg(studio24)]
    let valley_hash = terrain.content_hash()?;
    #[cfg(studio24)]
    let custom = incoming
        .as_ref()
        .map(|(zone, _)| &zone.head().base)
        .filter(|base| {
            base.generator.name != "WorldSketch-relative"
                || base.generator.inputs_hash != valley_hash
        });
    #[cfg(studio24)]
    let valley = custom.is_none();
    #[cfg(not(studio24))]
    let valley = true;
    let water =
        VisualValleyWaterPlugin::new(terrain.clone(), water_from_carved_spline(water, river)?)
            .with_road_surface(road.clone())?;
    let bridge = WorldSketchBridgePlugin::new(&terrain, compiled.bridge_placements)?
        .with_preview_camera(false);
    #[cfg(land)]
    let recipe = compiled.vegetation.clone();
    #[cfg(land)]
    let road_line = compiled
        .spline_carving
        .splines
        .iter()
        .find(|s| s.kind == WorldSketchSplineKind::Road)
        .ok_or("Route absente.")?
        .centerline_samples
        .iter()
        .map(|p| Vec2::new(p.x_m, p.z_m))
        .collect::<Vec<_>>();
    #[cfg(studio24)]
    let terrain = custom.map_or(terrain, |base| base.terrain.clone());
    #[cfg(studio24)]
    let vegetation = match custom {
        Some(base) => base
            .vegetation
            .clone()
            .map(|plants| VisualValleyVegetationPlugin::new(terrain.clone(), plants)),
        None => Some(VisualValleyVegetationPlugin::new(
            terrain.clone(),
            compiled.vegetation,
        )),
    };
    #[cfg(not(studio24))]
    let vegetation = Some(VisualValleyVegetationPlugin::new(
        terrain.clone(),
        compiled.vegetation,
    ));
    // These are derived render settings, never edits to the source map.
    env.project_id = terrain.project_id;
    env.area_id = terrain.area_id;
    env.revision = terrain.revision;
    weather.project_id = terrain.project_id;
    weather.area_id = terrain.area_id;
    weather.revision = terrain.revision;
    let mut shots = Vec::new();
    for id in [
        "valley_overview",
        "human_bridge",
        "hero_reference_match",
        "keep_landmark",
    ] {
        let c = sketch
            .validation_cameras
            .iter()
            .find(|c| c.id == id)
            .ok_or("Caméra absente")?;
        shots.push(Shot {
            eye: c.position_m.into(),
            focus: c.target_m.into(),
            fov: c.vertical_fov_degrees.to_radians(),
            near: c.near_m,
            far: c.far_m,
        });
    }
    #[cfg(edit)]
    {
        shots[1].eye = Vec3::new(-35., 17., -217.);
        shots[1].focus = Vec3::new(-35., 1., -184.);
        shots[1].fov = 0.93;
    }
    #[cfg(studio24)]
    let raster = sampled::prepare(incoming.as_ref().map(|(zone, _)| zone.head()), &mut shots)?;
    #[cfg(studio24)]
    let sampled = raster.is_some();
    #[cfg(studio24)]
    let module = sampled::module(incoming.as_ref().map(|(zone, _)| zone.head()))?;
    #[cfg(not(studio24))]
    let sampled = false;
    let mut orbit = Orbit {
        #[cfg(scene)]
        navigation: workspace::Navigation::new(1.),
        offset: Vec3::ZERO,
        shots: shots.try_into().map_err(|_| "Quatre caméras requises")?,
        selected: 0,
        yaw: 0.,
        tilt: 0.,
        zoom: 1.,
        dirty: true,
    };
    orbit.select(usize::from(cfg!(edit) && valley));
    let check = std::env::var_os("N2_CHECK").is_some();
    let profile = PathBuf::from(std::env::var("N2_PROFILE")?);
    let work = profile.parent().ok_or("Profil sans parent")?.to_owned();
    let mut app = App::new();
    #[cfg(dry)]
    app.insert_resource(if valley {
        base_channel
    } else {
        BaseChannel(Vec::new(), 0.)
    });
    #[cfg(land)]
    {
        let mut policy = forge_project::VisualValleyQualityProfileDocument::from_json(
            include_str!("../../../../examples/visual_valley/quality-profile.v1.json"),
        )?;
        policy.project_id = terrain.project_id;
        policy.area_id = terrain.area_id;
        policy.revision = terrain.revision;
        #[cfg(studio24)]
        app.insert_resource(light::Policy(policy.clone()));
        app.insert_resource(forge_engine::VegetationQualityRequest::new(
            &terrain,
            policy,
            forge_project::VisualQualityTier::High,
        )?);
        app.insert_resource(editor::ValleyRoad(if valley { road_line } else { vec![] }));
    }
    #[cfg(edit)]
    let editor = editor::Editor::new(
        &terrain,
        #[cfg(land)]
        recipe,
        if check {
            work.join("zone")
        } else if let Some(root) = std::env::var_os("FORGE_VULKAN_DATA").filter(|_| cfg!(studio24))
        {
            PathBuf::from(root).join("travail")
        } else {
            PathBuf::from(if cfg!(studio24) {
                "Preuves-et-analyses/gate10/N24/travail"
            } else if cfg!(detour) {
                "Preuves-et-analyses/gate10/N16/travail"
            } else if cfg!(dry) {
                "Preuves-et-analyses/gate10/N15/travail"
            } else if cfg!(swim) {
                "Preuves-et-analyses/gate10/N14/travail"
            } else if cfg!(current) {
                "Preuves-et-analyses/gate10/N13/travail"
            } else if cfg!(flood) {
                "Preuves-et-analyses/gate10/N12/travail"
            } else if cfg!(simulation) {
                "Preuves-et-analyses/gate10/N11/travail"
            } else if cfg!(curves) {
                "Preuves-et-analyses/gate10/N10/travail"
            } else if cfg!(works) {
                "Preuves-et-analyses/gate10/N9/travail"
            } else if cfg!(land) {
                "Preuves-et-analyses/gate10/N8/travail"
            } else if cfg!(batch) {
                "Preuves-et-analyses/gate10/N7/travail"
            } else if cfg!(scene) {
                "Preuves-et-analyses/gate10/N6/travail"
            } else if cfg!(atelier) {
                "Preuves-et-analyses/gate10/N5/travail"
            } else if cfg!(catalog) {
                "Preuves-et-analyses/gate10/N4/travail"
            } else {
                "Preuves-et-analyses/gate10/N3/travail"
            })
        },
        #[cfg(studio24)]
        incoming,
    )?;
    #[cfg(edit)]
    if !sampled {
        editor::install(&mut app);
    }
    #[cfg(catalog)]
    editor.register(&mut app);
    #[cfg(edit)]
    let window_title = format!("Forge · {} · Atelier", map_label(editor.session.head()));
    #[cfg(not(edit))]
    let window_title = "Forge · Visual Valley · N2".to_owned();
    app.insert_non_send(Tools {
        #[cfg(studio24)]
        sampled,
        #[cfg(studio24)]
        dock: dock::Dock::from_env().map_err(|e| e.to_string())?,
        #[cfg(scene)]
        prefs: workspace::Preferences::open(if check {
            work.join("preferences")
        } else if let Some(root) = std::env::var_os("FORGE_VULKAN_DATA").filter(|_| cfg!(studio24))
        {
            PathBuf::from(root).join("preferences")
        } else {
            PathBuf::from(if cfg!(studio24) {
                "Preuves-et-analyses/gate10/N24/preferences"
            } else if cfg!(detour) {
                "Preuves-et-analyses/gate10/N16/preferences"
            } else if cfg!(dry) {
                "Preuves-et-analyses/gate10/N15/preferences"
            } else if cfg!(swim) {
                "Preuves-et-analyses/gate10/N14/preferences"
            } else if cfg!(current) {
                "Preuves-et-analyses/gate10/N13/preferences"
            } else if cfg!(flood) {
                "Preuves-et-analyses/gate10/N12/preferences"
            } else if cfg!(simulation) {
                "Preuves-et-analyses/gate10/N11/preferences"
            } else if cfg!(curves) {
                "Preuves-et-analyses/gate10/N10/preferences"
            } else if cfg!(works) {
                "Preuves-et-analyses/gate10/N9/preferences"
            } else if cfg!(land) {
                "Preuves-et-analyses/gate10/N8/preferences"
            } else if cfg!(batch) {
                "Preuves-et-analyses/gate10/N7/preferences"
            } else {
                "Preuves-et-analyses/gate10/N6/preferences"
            })
        })?,
        #[cfg(edit)]
        editor,
        browser: None,
        context: WebContext::new(Some(profile)),
        inbox: None,
        verified: false,
        check,
        started: Instant::now(),
        stable: 0,
        stage: 0,
        work,
    })
    .insert_resource(orbit)
    .insert_resource(DiagnosticsOverlaySettings { visible: false })
    .add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: if cfg!(edit) && !cfg!(catalog) {
                    std::env::current_dir()?
                        .join("OpenRPG_AssetVault/normalized/kenney/nature-kit/Models/GLTF format")
                        .to_string_lossy()
                        .into_owned()
                } else {
                    #[cfg(studio24)]
                    let root = module
                        .as_ref()
                        .map(|loaded| loaded.package_root.to_string_lossy().into_owned());
                    #[cfg(not(studio24))]
                    let root: Option<String> = None;
                    root.unwrap_or_else(|| "assets".into())
                },
                ..default()
            })
            .set(WindowPlugin {
                close_when_requested: !cfg!(edit),
                primary_window: Some(Window {
                    title: window_title,
                    decorations: false,
                    focused: !check,
                    visible: false,
                    resolution: WindowResolution::new(
                        if check { 1920 } else { 1600 },
                        if check { 1080 } else { 900 },
                    )
                    .with_scale_factor_override(1.),
                    position: if check {
                        WindowPosition::At(IVec2::new(-1920, 182))
                    } else {
                        WindowPosition::Automatic
                    },
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: Some(Backends::VULKAN),
                    adapter_name: std::env::var("WGPU_ADAPTER_NAME").ok(),
                    force_fallback_adapter: false,
                    ..default()
                })),
                ..default()
            }),
    );
    #[cfg(studio24)]
    if let Some((cells, camera, center)) = raster {
        sampled::install(&mut app, cells, camera, center, module.as_ref())?;
        drop(module);
        app.world_mut().non_send_mut::<Tools>().started = Instant::now();
        if !app.run().is_success() {
            return Err("Échec du rendu du relief importé".into());
        }
        return Ok(());
    }
    #[cfg(studio24)]
    light::prepare(&mut app, &terrain)?;
    let scene = VisualValleyPlugin::new(terrain);
    app.add_plugins(if valley {
        scene.with_road_surface(road)?
    } else {
        scene
    })
    .add_plugins(VisualValleyEnvironmentPlugin::new(env));
    if let Some(vegetation) = vegetation {
        app.add_plugins(vegetation);
    }
    if valley {
        app.add_plugins(water).add_plugins(bridge);
    }
    app.add_plugins(VisualValleyWeatherPlugin::new(weather))
        .add_systems(Startup, attach)
        .add_systems(Update, input)
        .add_systems(Last, feedback);
    #[cfg(works)]
    app.add_plugins(forge_engine::authoring_water::AuthoringWaterPlugin);
    #[cfg(atelier)]
    editor::install_atelier(&mut app);
    #[cfg(studio24)]
    light::install(&mut app)?;
    if !app.run().is_success() {
        return Err("Échec du moteur Bevy".into());
    }
    Ok(())
}

#[cfg(dry)]
#[derive(Resource)]
struct BaseChannel(Vec<Vec2>, f32);
