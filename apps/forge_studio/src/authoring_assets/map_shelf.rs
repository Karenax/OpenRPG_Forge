//! Cached pictures of resident objects, rendered once on the existing GPU.
//! No additional renderer, asset loading, source mutation or animated preview.
use bevy::prelude::With;
use bevy::{
    camera::{RenderTarget, primitives::Aabb, visibility::RenderLayers},
    diagnostic::FrameCount,
    ecs as bevy_ecs,
    prelude::*,
    render::{
        gpu_readback::{Readback, ReadbackComplete},
        render_resource::{TextureFormat, TextureUsages},
    },
};
use forge_core::{AssetId, ContentHash, EntityId};
use forge_engine::source_graph::SourceGraphMaterial;
use leptos::prelude::Update;
use leptos::prelude::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};
use wasm_bindgen::JsCast;

type Key = (AssetId, ContentHash);
type PartBounds = (Entity, Vec3, Vec3);
const SIZE: u32 = 192;
const LAYER: usize = 30;
const CAPTURE_SECONDS_PER_ANGLE: f64 = 12.0;
#[derive(Clone, PartialEq)]
struct Row {
    id: EntityId,
    key: Key,
    name: String,
    dimensions: Vec3,
}
#[derive(Default)]
struct Cache {
    head: Option<ContentHash>,
    rows: Vec<Row>,
    measured_selection: Option<(ContentHash, EntityId, Vec3)>,
    images: BTreeMap<Key, String>,
    requested: BTreeSet<Key>,
    failed: BTreeSet<Key>,
    revision: Option<RwSignal<u64>>,
}
thread_local! { static CACHE: RefCell<Cache> = RefCell::new(Cache::default()); }
fn changed(cache: &Cache) {
    if let Some(revision) = cache.revision {
        revision.update(|n| *n = n.wrapping_add(1));
    }
}
pub(super) fn image(key: Key) -> String {
    CACHE.with(|cache| {
        let cache = cache.borrow();
        if let Some(revision) = cache.revision {
            let _ = revision.get();
        }
        cache.images.get(&key).cloned().unwrap_or_default()
    })
}
pub(super) fn dimensions_for(head: ContentHash, id: EntityId) -> Option<[f32; 3]> {
    CACHE.with(|cache| {
        let cache = cache.borrow();
        if let Some(revision) = cache.revision {
            let _ = revision.get();
        }
        let dimensions = cache
            .measured_selection
            .filter(|(hash, measured, _)| *hash == head && *measured == id)
            .map(|(_, _, dimensions)| dimensions)
            .or_else(|| {
                (cache.head == Some(head))
                    .then(|| cache.rows.iter().find(|row| row.id == id))
                    .flatten()
                    .map(|row| row.dimensions)
            })?;
        (dimensions.is_finite() && dimensions.min_element() >= 0.0).then(|| dimensions.to_array())
    })
}
fn pending_label(key: Key) -> &'static str {
    CACHE.with(|cache| {
        let cache = cache.borrow();
        if let Some(revision) = cache.revision {
            let _ = revision.get();
        }
        if cache.failed.contains(&key) {
            "Aperçu indisponible"
        } else {
            "Aperçu en préparation…"
        }
    })
}
#[component]
pub(super) fn MapShelf(
    state: RwSignal<Option<forge_project::authoring::AuthoringState>>,
    inspected: RwSignal<Option<EntityId>>,
    query: RwSignal<String>,
) -> impl IntoView {
    let revision = RwSignal::new(0);
    CACHE.with(|c| c.borrow_mut().revision = Some(revision));
    on_cleanup(move || {
        CACHE.with(|c| {
            if c.borrow().revision == Some(revision) {
                c.borrow_mut().revision = None;
            }
        });
    });
    let rows = move || {
        let _ = revision.get();
        let query = super::catalog::search_terms(&query.get());
        CACHE.with(|c| {
            c.borrow()
                .rows
                .iter()
                .filter(|row| {
                    let name = super::catalog::search_terms(&row.name);
                    query.split_whitespace().all(|word| name.contains(word))
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    view! {
        <div id="forge-map-object-shelf" class="gold-asset-cards map-object-cards">
            <For each=rows key=|row| (row.id, row.name.clone(), row.dimensions.to_array().map(f32::to_bits)) children=move |row| {
                let id = row.id; let key = row.key;
                view! {
                    <button data-map-object-id=id.to_string() title=row.name.clone()
                        aria-pressed=move ||(inspected.get()==Some(id)).to_string()
                        on:click=move |_| {
                            super::placements::selection::choose(Some(id));
                            super::placements::focus(id);
                        }>
                        <Show when=move ||!image(key).is_empty() fallback=move ||view!{<small class="map-thumbnail-loading">{move ||pending_label(key)}</small>}>
                            <img src=move ||image(key) alt="Aperçu du modèle présent dans la carte"/>
                        </Show>
                        <span>{row.name.clone()}</span>
                        <small title="Largeur × hauteur × profondeur">{super::dimensions_label(row.dimensions.to_array())}</small>
                    </button>
                }
            }/>
        </div>
        <Show when=move ||rows().is_empty()><p role="status">{move || {
            let _ = revision.get();
            let session = state.get();
            if session.as_ref().is_none_or(|state|state.document.is_none()) {return "Ouvrez une carte pour voir ses objets.";}
            let expected = session.and_then(|state|state.zone_head).and_then(|head|super::objects::list(&head).ok()).map_or(0,|objects|objects.len());
            CACHE.with(|cache| {
                let cache = cache.borrow();
                if expected==0 { "Cette carte ne contient aucun modèle placé. Choisissez un modèle dans la bibliothèque pour commencer." }
                else if cache.head.is_none() { "Les modèles de cette carte ne sont pas encore affichés. Consultez le chargement et le journal des actions." }
                else if cache.rows.is_empty() { "Aucun modèle visible dans cette carte. Vérifiez les couches affichées et le journal des actions." }
                else { "Aucun objet ne correspond à cette recherche. Effacez ou modifiez les mots recherchés." }
            })
        }}</p></Show>
    }
}

#[derive(Resource)]
struct Capture {
    key: Key,
    head: ContentHash,
    camera: Entity,
    reader: Entity,
    target: Handle<Image>,
    layers: Vec<(Entity, Option<RenderLayers>)>,
    copies: Vec<Entity>,
    started: u32,
    started_at: f64,
    center: Vec3,
    radius: f32,
    opposite: bool,
    done: bool,
    previous: Vec<u8>,
    stable: u8,
}
pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        update
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
    );
}

fn retire(world: &mut World) {
    if let Some(capture) = world.remove_resource::<Capture>() {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.head == Some(capture.head) && !cache.images.contains_key(&capture.key) {
                if capture.done {
                    cache.failed.insert(capture.key);
                } else {
                    cache.requested.remove(&capture.key);
                }
                changed(&cache);
            }
        });
        for (entity, original) in capture.layers {
            if let Ok(mut entity) = world.get_entity_mut(entity) {
                if let Some(layers) = original {
                    entity.insert(layers);
                } else {
                    entity.remove::<RenderLayers>();
                }
            }
        }
        for entity in capture.copies {
            world.despawn(entity);
        }
        world.despawn(capture.camera);
        world.despawn(capture.reader);
        world
            .resource_mut::<Assets<Image>>()
            .remove(capture.target.id());
    }
}

fn update(world: &mut World) {
    let frame = world.resource::<FrameCount>().0;
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    let hash = super::placements::accepted_hash();
    advance_capture(world, hash, frame, now);
    let shelf_visible = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("forge-map-object-shelf"))
        .is_some_and(|e| e.get_bounding_client_rect().height() > 0.0);
    if !crate::authoring_viewport::can_preview_asset()
        || super::placements::preview_active()
        || super::placements::gizmo::active()
    {
        retire(world);
        return;
    }
    let Some(hash) = hash else {
        retire(world);
        return;
    };
    if !shelf_visible {
        retire(world);
    }
    // Reconcile only at a bounded frequency, and never while a picture is active.
    if world.contains_resource::<Capture>() || !frame.is_multiple_of(15) {
        return;
    }
    let selected_only = if shelf_visible {
        None
    } else {
        let Some(id) = super::placements::selection::selected() else {
            return;
        };
        if untrack(|| dimensions_for(hash, id)).is_some() {
            return;
        }
        Some(id)
    };
    let grouped = collect_part_bounds(world, selected_only);
    if let Some(id) = selected_only {
        if super::placements::gizmo::can_arm()
            && let Some(parts) = grouped.get(&id)
        {
            let size = dimensions(parts);
            CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                cache.measured_selection = Some((hash, id, size));
                changed(&cache);
            });
        }
        return;
    }
    let Some(head) = super::placements::accepted_head() else {
        return;
    };
    let Ok(objects) = super::objects::list(&head) else {
        return;
    };
    let rows: Vec<_> = objects
        .iter()
        .filter_map(|object| {
            let parts = grouped.get(&object.id)?;
            Some(Row {
                id: object.id,
                key: (object.asset_id, object.asset_hash),
                name: object.name.clone(),
                dimensions: dimensions(parts),
            })
        })
        .collect();
    let Some(row) = update_shelf(hash, rows) else {
        return;
    };
    let Some(parts) = grouped.get(&row.id) else {
        return;
    };
    start_capture(world, hash, &row, parts, frame);
}

fn update_shelf(hash: ContentHash, rows: Vec<Row>) -> Option<Row> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.head != Some(hash) {
            cache.head = Some(hash);
            cache.requested.clear();
            cache.failed.clear();
            let keys: BTreeSet<_> = rows.iter().map(|row| row.key).collect();
            cache.images.retain(|key, _| keys.contains(key));
        }
        if cache.rows != rows {
            cache.rows = rows;
            changed(&cache);
        }
        let next = cache
            .rows
            .iter()
            .find(|row| !cache.images.contains_key(&row.key) && !cache.requested.contains(&row.key))
            .cloned();
        if let Some(row) = &next {
            cache.requested.insert(row.key);
        }
        next
    })
}

fn collect_part_bounds(
    world: &mut World,
    selected_only: Option<EntityId>,
) -> BTreeMap<EntityId, Vec<PartBounds>> {
    let mut parts = world.query::<(
        Entity,
        &forge_engine::ManualPlacementPart,
        &Mesh3d,
        &GlobalTransform,
        &Aabb,
        Option<&InheritedVisibility>,
    )>();
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for (entity, part, _, transform, aabb, visible) in parts.iter(world) {
        if selected_only.is_some_and(|id| id != part.0)
            || visible.is_some_and(|visible| !visible.get())
        {
            continue;
        }
        let affine = transform.affine();
        let center = affine.transform_point3a(aabb.center);
        let extent = affine.matrix3.abs() * aabb.half_extents;
        grouped.entry(part.0).or_default().push((
            entity,
            (center - extent).into(),
            (center + extent).into(),
        ));
    }
    grouped
}

fn dimensions(parts: &[PartBounds]) -> Vec3 {
    let (min, max) = parts.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(min, max), (_, lo, hi)| (min.min(*lo), max.max(*hi)),
    );
    max - min
}

fn advance_capture(world: &mut World, hash: Option<ContentHash>, frame: u32, now: f64) {
    let retire_capture = world
        .get_resource::<Capture>()
        .is_some_and(|c| c.done || hash != Some(c.head));
    if retire_capture {
        retire(world);
    }
    if world.get_resource::<Capture>().is_some_and(|c| {
        frame.saturating_sub(c.started) >= 90 && now - c.started_at >= CAPTURE_SECONDS_PER_ANGLE
    }) && let Some(mut capture) = world.remove_resource::<Capture>()
    {
        if capture.opposite {
            capture.done = true;
            world.insert_resource(capture);
            retire(world);
        } else {
            capture.opposite = true;
            world.entity_mut(capture.camera).insert(camera_pose(
                capture.center,
                capture.radius,
                true,
            ));
            world.despawn(capture.reader);
            capture.reader = world
                .spawn(Readback::texture(capture.target.clone()))
                .observe(receive)
                .id();
            capture.started = frame;
            capture.started_at = now;
            capture.stable = 0;
            capture.previous.clear();
            world.insert_resource(capture);
        }
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy observer parameters")]
fn receive(event: On<ReadbackComplete>, capture: Option<ResMut<Capture>>, frame: Res<FrameCount>) {
    let Some(mut capture) = capture else {
        return;
    };
    if event.entity != capture.reader
        || capture.done
        || frame.0.saturating_sub(capture.started) < 12
    {
        return;
    }
    // 192 RGBA pixels occupy 768 bytes, an exact multiple of GPU row alignment.
    if event.data.len() != (SIZE * SIZE * 4) as usize {
        capture.done = true;
        return;
    }
    let nonuniform = event
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel != &event.data[..4]);
    capture.stable = if nonuniform && capture.previous == event.data {
        capture.stable + 1
    } else {
        0
    };
    capture.previous.clone_from(&event.data);
    if capture.stable < 2 {
        return;
    }
    if nonuniform && let Ok(url) = encode(&event.data, SIZE) {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.head == Some(capture.head) {
                cache.images.insert(capture.key, url);
                changed(&cache);
            }
        });
    }
    capture.done = true;
}
/// A source placement already rendered these exact bytes in its qualification
/// view. Reuse that proof instead of capturing a second camera/material path.
pub(super) fn record_verified_pixels(key: Key, bytes: &[u8], size: u32) {
    if let Ok(url) = encode(bytes, size) {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.failed.remove(&key);
            cache.images.insert(key, url);
            changed(&cache);
        });
    }
}

fn encode(bytes: &[u8], size: u32) -> Result<String, String> {
    if !(1..=512).contains(&size) || bytes.len() != (size * size * 4) as usize {
        return Err("Dimensions d’aperçu invalides".into());
    }
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("Document absent")?
        .create_element("canvas")
        .map_err(|_| "Canvas absent")?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .map_err(|_| "Canvas invalide")?;
    canvas.set_width(size);
    canvas.set_height(size);
    let context = canvas
        .get_context("2d")
        .map_err(|_| "Contexte absent")?
        .ok_or("Contexte absent")?
        .dyn_into::<web_sys::CanvasRenderingContext2d>()
        .map_err(|_| "Contexte invalide")?;
    let pixels = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
        wasm_bindgen::Clamped(bytes),
        size,
        size,
    )
    .map_err(|_| "Pixels invalides")?;
    context
        .put_image_data(&pixels, 0.0, 0.0)
        .map_err(|_| "Image invalide")?;
    canvas
        .to_data_url()
        .map_err(|_| "Encodage impossible".into())
}

fn start_capture(
    world: &mut World,
    hash: ContentHash,
    row: &Row,
    parts: &[(Entity, Vec3, Vec3)],
    frame: u32,
) {
    let pinned_copies = parts
        .iter()
        .filter_map(|(entity, _, _)| {
            world
                .get::<MeshMaterial3d<SourceGraphMaterial>>(*entity)
                .map(|_| super::source_graph_draw_probe::DrawCopy::prepare(world, *entity))
        })
        .collect::<Result<Vec<_>, _>>();
    let Ok(pinned_copies) = pinned_copies else {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.failed.insert(row.key);
            changed(&cache);
        });
        return;
    };
    let copies = pinned_copies
        .into_iter()
        .map(|copy| copy.spawn(world, LAYER))
        .collect();
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut layers = Vec::new();
    for (entity, lo, hi) in parts {
        min = min.min(*lo);
        max = max.max(*hi);
        if world
            .get::<MeshMaterial3d<SourceGraphMaterial>>(*entity)
            .is_some()
        {
            // A source graph's original layer belongs to the shadow route.
            continue;
        }
        let original = world.get::<RenderLayers>(*entity).cloned();
        let extended = original.clone().unwrap_or_default().with(LAYER);
        world.entity_mut(*entity).insert(extended);
        layers.push((*entity, original));
    }
    let lights: Vec<_> = world
        .query_filtered::<Entity, With<DirectionalLight>>()
        .iter(world)
        .collect();
    for entity in lights {
        let original = world.get::<RenderLayers>(entity).cloned();
        world
            .entity_mut(entity)
            .insert(original.clone().unwrap_or_default().with(LAYER));
        layers.push((entity, original));
    }
    let center = (min + max) * 0.5;
    let radius = ((max - min).length() * 0.5).max(0.1);
    let mut texture = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    texture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(texture);
    let camera = world
        .spawn((
            forge_engine::scene_camera::OffscreenSceneCamera,
            Camera3d::default(),
            Camera {
                order: -30,
                clear_color: ClearColorConfig::Custom(Color::srgb(0.91, 0.89, 0.84)),
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            Msaa::Off,
            RenderLayers::layer(LAYER),
            camera_pose(center, radius, false),
            Projection::Perspective(PerspectiveProjection {
                fov: 45_f32.to_radians(),
                near: 0.01,
                far: radius * 10.0,
                ..default()
            }),
        ))
        .id();
    let reader = world
        .spawn(Readback::texture(target.clone()))
        .observe(receive)
        .id();
    world.insert_resource(Capture {
        key: row.key,
        head: hash,
        camera,
        reader,
        target,
        layers,
        copies,
        started: frame,
        started_at: world.resource::<Time<Real>>().elapsed_secs_f64(),
        center,
        radius,
        opposite: false,
        done: false,
        previous: Vec::new(),
        stable: 0,
    });
}

fn camera_pose(center: Vec3, radius: f32, opposite: bool) -> Transform {
    let side = if opposite { -1.0 } else { 1.0 };
    Transform::from_translation(center + Vec3::new(side, 0.45, side).normalize() * radius * 3.4)
        .looking_at(center, Vec3::Y)
}
