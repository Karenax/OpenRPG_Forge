//! Imported terrain projection in the existing Studio canvas.
use crate::authoring_assets::imported_buildings;
use bevy::render::error_handler::RenderErrorHandler;
use bevy::{ecs as bevy_ecs, prelude::*};
use forge_engine::sampled_terrain_physics;
use forge_engine::sampled_terrain_physics::PreparedSampledTerrainPhysics;
use forge_engine::sampled_terrain_physics::SampledTerrainPhysicsState;
use forge_engine::source_environment::scene::ResidentEnvironment;
use forge_engine::source_shadows::casters::graph as shadows;
use forge_engine::source_shadows::heightfield as hill;
use forge_engine::source_terrain::TerrainSettings;
use forge_engine::source_terrain::lod::ViewGeometry;
use forge_engine::source_terrain::scene;
use forge_engine::source_terrain::scene::Bindings;
use forge_engine::source_terrain::scene::PreparedTerrain;
use forge_engine::source_terrain::scene::ResidentTerrain;
use forge_project::TerrainDocument;
use forge_world::sampled_terrain::SampledTerrainPlan;
use std::sync::Arc;

#[derive(Resource)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Source lifecycle flags and independent renderer switches are tracked separately."
)]
struct ProjectionState {
    document: TerrainDocument,
    camera: Entity,
    view: Vec<u32>,
    pending: bool,
    acknowledged: bool,
    failed: bool,
    library: u64,
    environment: Option<AssetId<Image>>,
    flat_water: Option<Entity>,
    clear_cloud_shadow: Option<Handle<Image>>,
    geometry: Option<ViewGeometry>,
    geometry_nodes: Option<Vec<forge_world::terrain_lod::CdlodNode>>,
}

#[allow(
    clippy::too_many_lines,
    reason = "Scene initialization keeps plugin installation, source validation, and collision setup ordered."
)]
pub(crate) fn launch(document: TerrainDocument) -> Result<(), String> {
    imported_buildings::verify_terrain_projection(&document)?;
    // This legacy path accepts the verified reference library. Its content
    // adapter supplies the retained acquisition explicitly to both consumers.
    let (clocks, frame) = forge_tidewater_assets::tidewater_environment::animation_reference()?;
    let acquired = forge_engine::source_wind::AcquiredFrame::from_json(&clocks, frame)?;
    let bytes = crate::authoring_raster::source_bytes(&document)?;
    SampledTerrainPlan::from_document(&document, &bytes).map_err(|error| error.to_string())?;
    if imported_buildings::terrain_package().is_none() || !imported_buildings::has_environment() {
        return Err(
            "Le terrain importé requiert le paquet terrain v2 et son environnement.".into(),
        );
    }
    wasm_bindgen_futures::spawn_local(async move {
        let mut app = App::new();
        crate::authoring_assets::preview::register(&mut app);
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Forge · terrain importé".into(),
                canvas: Some("#forge-authoring-canvas".into()),
                fit_canvas_to_parent: true,
                prevent_default_event_handling: false,
                ..default()
            }),
            ..default()
        }))
        // Source fragments use the same Scene(0) world-asset route as ordinary
        // GLBs, but must be registered after Bevy's GltfPlugin so its loader
        // and material extension are selected for this viewport too.
        .add_plugins(forge_engine::source_fragment::SourceFragmentPlugin);
        crate::authoring_render::install(&mut app);
        app.insert_resource(RenderErrorHandler(|error, main_world, render_world| {
            crate::authoring_viewport::imported_failure(&error.description);
            // Retain Bevy's AppExit::error and StopRendering policy.
            (RenderErrorHandler::default().0)(error, main_world, render_world)
        }));
        app.add_plugins(forge_engine::source_graph::SourceGraphPlugin);
        crate::authoring_camera_diagnostic::install(&mut app);
        crate::authoring_assets::preview::register_rendering(&mut app);
        sampled_terrain_physics::register(&mut app);
        // Authored rooms use their explicit world pose and the same generic
        // building projection as procedural zones. Imported plants stay intact;
        // clearing their footprint remains an explicit authoring operation.
        crate::authoring_building_projection::install(&mut app);
        let result = crate::authoring_imported_shadows::install(&mut app, false, &acquired)
            .and_then(|()| crate::authoring_imported_plants::install(&mut app))
            .and_then(|()| scene::register(&mut app))
            .and_then(|()| shadows::register(&mut app))
            .and_then(|()| {
                crate::authoring_assets::imported_environment::install(&mut app, &acquired)
            });
        if let Err(error) = result {
            crate::authoring_viewport::imported_failure(&error);
            return;
        }
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Camera::default(),
                Msaa::Off,
                Transform::from_xyz(42.0, 14.0, -90.0).with_rotation(Quat::from_xyzw(
                    0.0,
                    0.995_004_2,
                    0.099_833_414,
                    0.0,
                )),
                Projection::Perspective(PerspectiveProjection {
                    fov: 62.0_f32.to_radians(),
                    near: 0.06,
                    far: 60_000.0,
                    ..default()
                }),
            ))
            .id();
        app.insert_resource(ProjectionState {
            document,
            camera,
            view: Vec::new(),
            pending: true,
            acknowledged: false,
            failed: false,
            library: 0,
            environment: None,
            flat_water: None,
            clear_cloud_shadow: None,
            geometry: None,
            geometry_nodes: None,
        })
        .init_resource::<forge_engine::TerrainBrushCursor>()
        .add_systems(Update, crate::authoring_camera::navigate)
        .add_systems(
            PostUpdate,
            (
                project,
                crate::authoring_brush_pointer::input,
                clear_unready_cursor,
                forge_engine::update_terrain_brush_cursor.run_if(picking_ready),
                crate::authoring_brush_pointer::picked,
            )
                .chain()
                .after(bevy::transform::TransformSystems::Propagate),
        );
        crate::authoring_viewport::report(
            "Préparation du terrain, des bâtiments et de l’environnement importés.".into(),
        );
        app.run();
    });
    Ok(())
}

fn picking_ready(world: &World) -> bool {
    crate::authoring_viewport::can_project_sources()
        && world
            .get_resource::<ProjectionState>()
            .is_some_and(|s| s.acknowledged && !s.pending && !s.failed)
}

fn clear_unready_cursor(world: &mut World) {
    if !picking_ready(world) {
        let mut cursor = world.resource_mut::<forge_engine::TerrainBrushCursor>();
        cursor.hit = None;
        cursor.path_hits = vec![None; cursor.pending_positions.len().min(1024)];
        cursor.pending_positions.clear();
    }
}

pub(crate) fn project(world: &mut World) {
    if !crate::authoring_viewport::can_project_sources() {
        return;
    }
    world.resource_scope(|world, mut state: Mut<ProjectionState>| {
        if let Some(document) = crate::authoring_viewport::latest_imported_update() {
            state.document = document;
            state.pending = true;
            state.acknowledged = false;
            state.failed = false;
        }
        if state.failed {
            return;
        }
        let Some(environment) = world.get_resource::<ResidentEnvironment>() else {
            return;
        };
        if state.library != imported_buildings::published_generation()
            || state.environment != Some(environment.environment.id())
        {
            state.pending = true;
            state.acknowledged = false;
        }
        if let Err(error) = crate::authoring_raster::source_bytes(&state.document) {
            if !crate::authoring_raster::loading() {
                state.failed = true;
                crate::authoring_viewport::imported_failure(&error);
            }
            return;
        }
        let result = stage_unshadowed_clouds(world, &mut state)
            .and_then(|()| project_ready(world, &mut state));
        if let Err(error) = result {
            state.failed = true;
            crate::authoring_viewport::imported_failure(&error);
        }
    });
}

fn project_ready(world: &mut World, state: &mut ProjectionState) -> Result<(), String> {
    let transform = *world
        .get::<Transform>(state.camera)
        .ok_or("Caméra absente")?;
    let Some(Projection::Perspective(projection)) = world.get::<Projection>(state.camera) else {
        return Err("Perspective absente".into());
    };
    let key: Vec<_> = transform
        .to_matrix()
        .to_cols_array()
        .into_iter()
        .chain([
            projection.fov,
            projection.aspect_ratio,
            projection.near,
            projection.far,
        ])
        .map(f32::to_bits)
        .collect();
    let view = forge_engine::scene_camera::source_view(&transform, projection)?;
    if state.pending {
        rebuild(world, state, view)?;
        state.view = key;
    } else if state.view != key {
        let nodes = state
            .geometry
            .as_ref()
            .ok_or("Bornes du terrain absentes")?
            .nodes(view)?;
        // Preserve the exact source order, including distance sorting. Only a
        // different selection needs packing, extraction and a fresh GPU mesh.
        if !state
            .geometry_nodes
            .as_deref()
            .is_some_and(|previous| forge_world::terrain_lod::same_node_geometry(previous, &nodes))
        {
            let resident = world.resource::<ResidentTerrain>().clone();
            if let Some(entity) = resident.entity {
                if let Some((mesh, _)) = ViewGeometry::mesh_from_nodes(&nodes) {
                    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
                    world
                        .entity_mut(entity)
                        .insert((Mesh3d(mesh), Visibility::Inherited));
                } else {
                    world.entity_mut(entity).insert(Visibility::Hidden);
                }
            } else if !nodes.is_empty() {
                // A prior view outside the terrain had no material/entity to reuse.
                state.pending = true;
            }
            state.geometry_nodes = Some(nodes);
        }
        state.view = key;
    }
    if !state.acknowledged && !state.pending {
        let hash = state.document.content_hash().map_err(|e| e.to_string())?;
        let physics = world.resource::<SampledTerrainPhysicsState>();
        if physics.is_synchronized(world, hash) {
            state.acknowledged = true;
            crate::authoring_viewport::report(format!(
                "Terrain importé {hash} : collisions synchronisées. Rendu GPU et édition complète encore à qualifier."
            ));
        }
    }
    if state.acknowledged
        && crate::authoring_loading::pending()
        && crate::authoring_assets::placements::proposal_ready() == Ok(true)
        && (crate::authoring_imported_population::current_head().is_none()
            || crate::authoring_imported_population::ready_head_hash()
                .is_some_and(|hash| crate::authoring_imported_plants::ready(world, hash)))
    {
        crate::authoring_loading::finish();
    }
    Ok(())
}

#[allow(
    clippy::too_many_lines,
    reason = "GPU geometry replacement retains ordered staging, readiness, and error handling."
)]
fn rebuild(
    world: &mut World,
    state: &mut ProjectionState,
    view: forge_world::terrain_lod::CdlodView,
) -> Result<(), String> {
    if !imported_buildings::has_environment() {
        return Err("La bibliothèque courante ne fournit pas d'environnement".into());
    }
    let bytes = crate::authoring_raster::source_bytes(&state.document)?;
    let plan = Arc::new(
        SampledTerrainPlan::from_document(&state.document, &bytes).map_err(|e| e.to_string())?,
    );
    let package = imported_buildings::terrain_package().ok_or("Paquet terrain absent")?;
    let terrain = PreparedTerrain::new(&plan, &bytes, &package, view)?;
    let physics = PreparedSampledTerrainPhysics::new(plan.clone())?;
    let geometry = ViewGeometry::new(&plan)?;
    let environment = world.resource::<ResidentEnvironment>();
    let sun = environment.scene_lighting.sun_direction;
    let environment_map = environment.environment.clone();
    let cloud_view = environment.cloud_view;
    let cloud_shadow = environment.clouds.images[2].clone();
    let environment_id = environment.environment.id();
    let hill = stage_unshadowed_hill(world);
    let shadow = shadows::stage(
        world,
        shadows::Input {
            settings: default(),
            draws: Vec::new(),
            matrices: Vec::new(),
            terrain: None,
            plants: None,
            eyes: Vec::new(),
        },
    )?;
    let shore_placeholder = world.resource_mut::<Assets<Image>>().add(Image::default());
    world.insert_resource(crate::authoring_imported_shadows::Receiver(shadow.clone()));
    let caustics = world
        .get_resource::<forge_engine::source_surface::underwater::CausticMaterialInputs>()
        .cloned();
    terrain.stage(
        world,
        Bindings {
            environment: environment_map,
            hill_shadow: hill.output,
            object_shadow: shadow.image,
            object_settings: shadow.settings,
            clouds: cloud_view,
            cloud_shadow: Some(cloud_shadow),
            shore_state: shore_placeholder.clone(),
            shore_lace: shore_placeholder,
            shore_params: [UVec4::ZERO; 3],
            caustics,
            settings: TerrainSettings {
                wind: Vec4::new(1.0, 0.0, 6.0, 2.0),
                sun,
                domain: Vec4::new(-1024.0, 2048.0, 2048.0, 0.58),
                flags: Vec4::ZERO,
            },
        },
    )?;
    physics.stage(world);
    state.acknowledged = false;
    if state
        .flat_water
        .is_none_or(|entity| world.get_entity(entity).is_err())
    {
        state.flat_water = Some(spawn_flat_water(world));
    }
    state.pending = false;
    state.geometry_nodes = Some(geometry.nodes(view)?);
    state.geometry = Some(geometry);
    state.library = imported_buildings::published_generation();
    state.environment = Some(environment_id);
    Ok(())
}

/// Derived editor texture keeps every terrain/building/plant binding available.
/// Two texels per axis satisfy the shaders' four manual bilinear texture loads;
/// binary16 (-65504, 0, 0, 1) puts the occluder below the valid terrain domain.
fn stage_unshadowed_hill(world: &mut World) -> hill::Images {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    if let Some(images) = world.get_resource::<hill::Images>() {
        return images.clone();
    }
    let size = Extent3d {
        width: 2,
        height: 2,
        depth_or_array_layers: 1,
    };
    let input = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0, 0],
        TextureFormat::R16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    let image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0xff, 0xfb, 0, 0, 0, 0, 0, 0x3c],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut assets = world.resource_mut::<Assets<Image>>();
    let images = hill::Images {
        input: assets.add(input),
        output: assets.add(image),
        ready: Arc::new(std::sync::atomic::AtomicBool::new(true)),
    };
    world.insert_resource(images.clone());
    world.insert_resource(hill::Ready(true));
    images
}

/// A clear, same-format cloud-shadow binding retains every material's readiness.
/// The acquired producer is left intact and never advanced by the edit renderer.
fn stage_unshadowed_clouds(world: &mut World, state: &mut ProjectionState) -> Result<(), String> {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let current = world
        .resource::<ResidentEnvironment>()
        .clouds
        .images
        .get(2)
        .ok_or("L'environnement ne fournit pas de texture d'ombre des nuages.")?
        .id();
    if state
        .clear_cloud_shadow
        .as_ref()
        .is_some_and(|image| image.id() == current)
    {
        return Ok(());
    }
    let image = state.clear_cloud_shadow.get_or_insert_with(|| {
        let image = Image::new_fill(
            Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &1.0_f32.to_le_bytes(),
            TextureFormat::R32Float,
            RenderAssetUsages::RENDER_WORLD,
        );
        world.resource_mut::<Assets<Image>>().add(image)
    });
    world.resource_mut::<ResidentEnvironment>().clouds.images[2] = image.clone();
    Ok(())
}

/// Transient two-triangle editor water, at the source ocean's sea-level zero.
/// It has no placement identity, collider, animation, or persisted document entry.
fn spawn_flat_water(world: &mut World) -> Entity {
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Plane3d::default().mesh().size(120_000.0, 120_000.0));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.12, 0.32, 0.48),
            unlit: true,
            alpha_mode: AlphaMode::Opaque,
            ..default()
        });
    world
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_xyz(0.0, 0.0, 0.0),
            bevy::light::NotShadowCaster,
        ))
        .id()
}

/// Only expose the terrain generation already installed and synchronized.
pub(crate) fn shadow_source(world: &World) -> Option<(&TerrainDocument, Entity)> {
    let state = world.get_resource::<ProjectionState>()?;
    (state.acknowledged && !state.pending && !state.failed)
        .then_some((&state.document, state.camera))
}
