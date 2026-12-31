//! Imported height maps use the Studio cell renderer, never the 512 m generator.
use super::*;
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::cell_streaming::{self, SampledCellStreamingPlugin};
use forge_project::zone_authoring::ZoneAuthoringHead;
use forge_world::sampled_terrain::SampledTerrainPlan;
use std::sync::Arc;

pub(super) fn module(head: Option<&ZoneAuthoringHead>) -> ProbeResult<Option<LoadedModuleZone>> {
    let Some(path) = std::env::var_os("FORGE_VULKAN_MODULE").map(PathBuf::from) else {
        return Ok(None);
    };
    let document = &head.ok_or("Zone absente")?.base.terrain;
    let descriptor: forge_delivery::manifest::Descriptor =
        forge_delivery::read_json(&path.join("package-manifest.json"))?;
    if forge_delivery::hash(&forge_delivery::json(&descriptor)?)
        != std::env::var("FORGE_VULKAN_PIN")?
    {
        return Err("Le cache de la carte ne correspond plus au module importé.".into());
    }
    let mut loaded = forge_delivery::module_runtime::load(&path, document.area_id, None)?;
    if loaded.zone.head().base.terrain.project_id != document.project_id {
        return Err("Projet du module différent de la carte ouverte.".into());
    }
    // The installed module supplies immutable resources only. Use the actual Studio revision.
    let src = PathBuf::from(std::env::var_os("FORGE_VULKAN_SNAPSHOT").ok_or("Carte absente")?);
    loaded.archive = std::fs::read(&src)?;
    loaded.zone = forge_project::zone_authoring::session::ZoneEditSession::from_archive_bytes(
        &loaded.archive,
    )?;
    if let Some(source) = &document.sampled_source
        && !loaded.source_blobs.contains_key(&source.samples_sha256)
    {
        loaded.source_blobs.insert(
            source.samples_sha256,
            std::fs::read(src.with_extension("samples"))?,
        );
    }
    Ok(Some(loaded))
}

type View = (SampledCellStreamingPlugin, Transform, [f64; 2]);

pub(super) fn prepare(
    head: Option<&ZoneAuthoringHead>,
    shots: &mut [Shot],
) -> ProbeResult<Option<View>> {
    let Some(head) = head.filter(|h| h.base.terrain.sampled_source.is_some()) else {
        return Ok(None);
    };
    let document = forge_world::river_projection::project(head)?.terrain;
    let src = PathBuf::from(std::env::var_os("FORGE_VULKAN_SNAPSHOT").ok_or("Carte absente")?);
    let bytes = std::fs::read(src.with_extension("samples"))?;
    let plan = Arc::new(SampledTerrainPlan::from_document(&document, &bytes)?);
    let source = plan.raster().source();
    let policy = cell_streaming::sampled_policy(source)?;
    let center = head
        .corrections
        .start
        .as_ref()
        .map(|p| [f64::from(p.x_m), f64::from(p.z_m)])
        .unwrap_or([
            source.origin_xz_m[0] + f64::from(document.extent_m.size_x_m) * 0.5,
            source.origin_xz_m[1] + f64::from(document.extent_m.size_z_m) * 0.5,
        ]);
    let pivot = Vec3::new(
        center[0] as f32,
        plan.height_at(center[0], center[1])? as f32,
        center[1] as f32,
    );
    let scale =
        (document.extent_m.size_x_m.max(document.extent_m.size_z_m) / 512.).clamp(0.125, 1.);
    for s in shots.iter_mut() {
        s.focus = pivot;
        s.eye = pivot + Vec3::new(70., 60., 90.) * scale;
        s.near = 0.06;
        s.far = 20000.;
        s.fov = 62.0_f32.to_radians();
    }
    let camera = Transform::from_translation(shots[0].eye).looking_at(pivot, Vec3::Y);
    let cells = SampledCellStreamingPlugin::new(
        plan,
        policy,
        forge_core::EntityId::deterministic(format!(
            "authoring-raster:{}:{}",
            document.project_id, document.area_id
        )),
        StandardMaterial {
            base_color: Color::WHITE,
            ..default()
        },
        center,
    )?
    .with_authored_material_layers()
    .with_terrain_hlod();
    Ok(Some((cells, camera, center)))
}

pub(super) fn install(
    app: &mut App,
    cells: SampledCellStreamingPlugin,
    camera: Transform,
    center: [f64; 2],
    module: Option<&LoadedModuleZone>,
) -> ProbeResult<()> {
    forge_engine::sampled_terrain_physics::register(app);
    app.add_plugins((
        cells,
        forge_engine::TerrainLightingPlugin,
        forge_engine::CaptureReadinessPlugin,
        forge_engine::finite_perspective::FinitePerspectivePlugin,
    ))
    .init_resource::<light::Preview>()
    .init_resource::<forge_engine::TerrainBrushCursor>()
    .add_systems(
        PostUpdate,
        forge_engine::update_terrain_brush_cursor
            .after(bevy::transform::TransformSystems::Propagate),
    )
    .add_systems(PostUpdate, editor::outline)
    .add_systems(Last, editor::tick.before(feedback))
    .add_systems(Startup, attach)
    .add_systems(Update, (input, follow_pivot).chain())
    .add_systems(Last, feedback);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            camera,
            Projection::Perspective(default()),
        ))
        .id();
    if let Some(module) = module {
        let resolve = app.world().non_send::<Tools>().editor.vault_resolver();
        forge_runtime::module_game::studio::install(app, module, center, camera, resolve)?;
        app.add_systems(Last, display_status.after(feedback));
    }
    Ok(())
}

fn follow_pivot(
    orbit: Res<Orbit>,
    mut observer: ResMut<cell_streaming::CellStreamingObserver>,
    terrain: Res<cell_streaming::ResidentSampledTerrain>,
) {
    if !orbit.dirty {
        return;
    }
    let pivot = orbit.shots[orbit.selected].focus + orbit.offset;

    let point = [f64::from(pivot.x), f64::from(pivot.z)];
    if terrain.plan().height_at(point[0], point[1]).is_ok() {
        observer.position_xz_m = point;
    }
}

pub(super) fn hierarchy(web: &WebView, head: &ZoneAuthoringHead) -> bevy::prelude::Result {
    let labels: Vec<_> = head
        .corrections
        .placements
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|p| serde_json::json!({"name":p.name,"locked":p.locked,"at":[p.transform.translation_m.x,p.transform.translation_m.y,p.transform.translation_m.z]}))
        .collect();
    web.evaluate_script(&format!(
        "scene28({},{},{})",
        serde_json::to_string(crate::map_label(head))?,
        serde_json::to_string(&labels)?,
        std::env::var_os("FORGE_VULKAN_MODULE").is_some()
    ))?;
    Ok(())
}

pub(super) fn target(head: &ZoneAuthoringHead, msg: &str) -> Option<Vec3> {
    let index: usize = msg.strip_prefix("frame28 ")?.parse().ok()?;
    let t = head
        .corrections
        .placements
        .as_ref()?
        .get(index)?
        .transform
        .translation_m;
    Some(Vec3::new(t.x, t.y, t.z))
}

fn display_status(
    world: &mut World,
    mut reported: Local<bool>,
    mut last: Local<Option<(usize, bool)>>,
) -> bevy::prelude::Result {
    let tools = world.non_send::<Tools>();
    if !tools.verified {
        return Ok(());
    }
    let Some(web) = tools.browser.as_ref() else {
        return Ok(());
    };
    let Some((plants, objects, water)) = forge_runtime::module_game::studio::rendering(world)?
    else {
        return Ok(());
    };
    if std::env::var_os("FORGE_VERIFY_RADEON").is_some()
        && let Some(src) = std::env::var_os("FORGE_VULKAN_SNAPSHOT")
        && let Some(status) = forge_engine::source_lighting::surfaces::live::observe(world, None)
        && *last != Some((status.opaque_casters, status.active))
    {
        use std::io::Write;
        let mut proof = std::fs::OpenOptions::new()
            .append(true)
            .open(PathBuf::from(src).with_extension("ready"))?;
        writeln!(proof, "\nOmbres · {status:?}")?;
        *last = Some((status.opaque_casters, status.active));
    }
    if !*reported {
        web.evaluate_script("$('status').textContent='Carte du Studio'")?;
        if std::env::var_os("FORGE_VERIFY_RADEON").is_some()
            && let Some(src) = std::env::var_os("FORGE_VULKAN_SNAPSHOT")
        {
            use std::io::Write;
            let mut proof = std::fs::OpenOptions::new()
                .append(true)
                .open(PathBuf::from(src).with_extension("ready"))?;
            writeln!(
                proof,
                "\nVulkan · végétation {plants}, objets de surface {objects}, eau {water}"
            )?;
        }
        *reported = true;
    }
    Ok(())
}
