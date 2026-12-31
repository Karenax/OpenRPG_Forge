//! Install the installed module's visual hosts on the editor's existing terrain and camera.
use bevy::prelude::*;
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::cell_streaming::{self, ResidentSampledTerrain};

pub fn install(
    app: &mut App,
    loaded: &LoadedModuleZone,
    center: [f64; 2],
    camera: Entity,
    mut resolve: impl FnMut(
        &forge_project::zone_authoring::placements::ManualPlacement,
    ) -> Result<String, String>,
) -> Result<(), String> {
    let plan = app
        .world()
        .resource::<ResidentSampledTerrain>()
        .plan()
        .clone();
    let sampled = super::streamed::Prepared {
        policy: cell_streaming::sampled_policy(plan.raster().source())?,
        plan: plan.clone(),
    };
    let environment = super::environment::prepare(loaded)?;
    let manual = super::manual::prepare_with_library(loaded, false, Some(&mut resolve))?;
    let lights = super::lights::prepare(loaded, &manual.accepted())?;
    let imported = super::imported::prepare(loaded)?;
    let species = super::species::prepare(loaded)?;
    let surfaces =
        super::environment::surfaces(environment.is_some(), imported.is_some(), Some(&sampled))?;
    let terrain = super::source_terrain::prepare(loaded, Some(&sampled), environment.is_some())?;
    let water = super::water::prepare(
        loaded,
        Some(&sampled),
        environment.is_some(),
        terrain.is_some(),
    )?;
    let level = water
        .as_ref()
        .map(forge_engine::source_water_host::PreparedHost::water_level_m)
        .transpose()?;
    let water = water
        .map(|w| w.prepare_resident_scene(plan, center))
        .transpose()?;
    let has_water = water.is_some();
    let head = loaded.zone.head();
    forge_engine::source_wind::SceneWind::publish(app.world_mut(), head.corrections.wind)?;
    app.insert_resource(forge_engine::scene_look::SceneMood::from_head(head)?);
    app.add_plugins((
        forge_engine::model_nodes::ModelNodeIdentityPlugin,
        forge_engine::source_fragment::SourceFragmentPlugin,
    ));
    if has_water {
        app.world_mut().entity_mut(camera).insert((
            bevy::camera::Hdr,
            Msaa::Off,
            bevy::core_pipeline::tonemapping::Tonemapping::AcesFitted,
        ));
        forge_engine::source_water_host::prepare_camera(app.world_mut(), camera)?;
    }
    if let Some(host) = surfaces {
        host.install(app)?;
    }
    if let Some(host) = imported {
        app.add_plugins(forge_engine::VegetationPrototypeLoaderPlugin);
        host.install(app)?;
    }
    if let Some(host) = species {
        host.install(app, manual.accepted(), true);
    }
    let exposure = environment.is_some();
    if let Some(host) = environment {
        host.install(app)?;
    }
    if let Some(host) = terrain {
        let host = if level.is_some() || host.requires_water_context() {
            host.with_water_level(level)?
        } else {
            host
        };
        host.with_source_local_lights(lights.is_some())
            .install(app)?;
    }
    if let Some(host) = water {
        host.install(app, true)?;
    }
    super::manual::install(app, manual, has_water)?;
    if let Some(host) = lights {
        super::lights::install(app, host)?;
    }
    if exposure {
        forge_engine::source_graphics::install_preview_exposure(app, camera)?;
    }
    Ok(())
}

/// Report failures even when Bevy itself can keep drawing the terrain.
pub fn rendering(world: &World) -> Result<Option<(usize, usize, bool)>, String> {
    use forge_engine::{
        source_environment, source_surface, source_terrain, source_vegetation, source_water_host,
    };
    let plants = world.get_resource::<source_vegetation::scene::streamed::host::HostStatus>();
    let objects = world.get_resource::<source_surface::package::host::Status>();
    let water = world.get_resource::<source_water_host::Status>();
    let environment = world.get_resource::<source_environment::host::Status>();
    let terrain = world.get_resource::<source_terrain::host::Status>();
    if let Some(reason) = [
        world
            .get_resource::<super::manual::ModuleAssetFailure>()
            .and_then(super::manual::ModuleAssetFailure::reason),
        plants.and_then(|r| r.error.as_deref()),
        objects.and_then(|r| r.error.as_deref()),
        water.and_then(|r| r.error.as_deref()),
        environment.and_then(|r| r.error.as_deref()),
        terrain.and_then(|r| r.error.as_deref()),
    ]
    .into_iter()
    .flatten()
    .next()
    {
        return Err(reason.to_owned());
    }
    if plants.is_some_and(|s| !s.ready)
        || objects.is_some_and(|s| !s.synchronized)
        || water.is_some_and(|s| !s.staged)
        || environment.is_some_and(|s| !s.ready)
        || terrain.is_some_and(|s| s.active_tiles == 0 || !s.normals_ready)
    {
        return Ok(None);
    }
    Ok(Some((
        plants.map_or(0, |s| s.entities),
        objects.map_or(0, |s| s.placements),
        water.is_some(),
    )))
}
