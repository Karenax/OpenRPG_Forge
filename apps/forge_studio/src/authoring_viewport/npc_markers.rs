//! Map-only presentation of authored NPC instances through the live editor camera.
use crate::authoring_documents::{DocumentKind, DocumentNavigation};
use bevy::{
    camera::CameraUpdateSystems,
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings},
    prelude::*,
};
use forge_core::EntityId;
use forge_gameplay::{CreatorSurface, GameplayDocument};
use leptos::prelude::With;
use leptos::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};
use wasm_bindgen::JsCast;

const LABEL_SIZE: Vec2 = Vec2::new(144.0, 36.0);
const LABEL_GAP: f32 = 6.0;
const VIEW_MARGIN: f32 = 8.0;
const ANCHOR_HEIGHT_M: f32 = 0.25;
const OCCLUSION_TOLERANCE_M: f32 = 0.15;
const OCCLUSION_INTERVAL_S: f64 = 0.1;

type EditorCameraFilter = (
    forge_engine::source_sky::preview::SceneCameraFilter,
    Without<forge_engine::ForgePlayerCamera>,
);

#[derive(PartialEq)]
struct Npc {
    name: String,
    position: Vec3,
}

#[derive(PartialEq)]
struct Marker {
    name: String,
    anchor: Vec2,
    label: Vec2,
}

#[derive(Default, PartialEq)]
struct Frame {
    interactive: bool,
    bounds: Option<Rect>,
    markers: BTreeMap<EntityId, Marker>,
}

#[derive(Clone, Copy)]
struct Overlay {
    frame: RwSignal<Frame>,
    layer: NodeRef<leptos::html::Div>,
    hovered: RwSignal<Option<EntityId>>,
    visible: RwSignal<bool>,
    on_open: Callback<String>,
    documents: DocumentNavigation,
}

thread_local! {
    static SOURCE: RefCell<BTreeMap<EntityId, Npc>> = const { RefCell::new(BTreeMap::new()) };
    static OVERLAY: Cell<Option<Overlay>> = const { Cell::new(None) };
    static PRESSED: Cell<Option<EntityId>> = const { Cell::new(None) };
}

pub(crate) fn observe(source: Option<&GameplayDocument>) {
    let entries = source
        .filter(|source| source.surface_visible(CreatorSurface::Actors))
        .into_iter()
        .flat_map(|source| {
            let labels: BTreeMap<_, _> =
                crate::authoring_gameplay::GameplayNavigation::actor_labels(source)
                    .into_iter()
                    .collect();
            source
                .actors
                .iter()
                .filter(|actor| actor.id != source.player)
                .map(move |actor| {
                    (
                        actor,
                        labels
                            .get(&actor.id)
                            .cloned()
                            .unwrap_or_else(|| actor.name.clone()),
                    )
                })
        })
        .map(|(actor, name)| {
            (
                actor.id,
                Npc {
                    name,
                    position: Vec3::new(actor.position.x, actor.position.y, actor.position.z),
                },
            )
        })
        .collect();
    let changed = SOURCE.with(|source| {
        let mut source = source.borrow_mut();
        if *source == entries {
            return false;
        }
        *source = entries;
        true
    });
    if changed {
        PRESSED.with(Cell::take);
        if let Some(overlay) = OVERLAY.with(Cell::get) {
            publish(overlay.frame, Frame::default());
        }
    }
}

#[component]
pub(super) fn MapNpcMarkers(
    visible: RwSignal<bool>,
    on_open: Callback<String>,
    documents: DocumentNavigation,
) -> impl IntoView {
    let selected = crate::authoring_gameplay::GameplayNavigation::context().selected;
    let frame = RwSignal::new(Frame::default());
    let overlay = Overlay {
        frame,
        layer: NodeRef::new(),
        hovered: RwSignal::new(None),
        visible,
        on_open,
        documents,
    };
    OVERLAY.with(|slot| slot.set(Some(overlay)));
    on_cleanup(move || {
        OVERLAY.with(|slot| {
            if slot.get().is_some_and(|overlay| overlay.frame == frame) {
                slot.set(None);
                PRESSED.with(Cell::take);
            }
        });
    });
    view! {
        <div class="map-npc-markers" role="group" aria-label="Personnages sur la carte"
            node_ref=overlay.layer style=move || frame.with(|frame| layer_css(frame.bounds))
            hidden=move || !visible.get() || crate::authoring_native_game::paused()>
            <For each=move || frame.with(|frame| frame.markers.keys().copied().collect::<Vec<_>>())
                key=|id| *id
                children=move |id| view! {
                    <span class="map-npc-marker-line" aria-hidden="true"
                        style=move || frame.with(|frame| frame.markers.get(&id).map_or_else(String::new, |marker| {
                            let delta = marker.label - marker.anchor;
                            format!("{}width:{}px;transform:rotate({}rad)", position_css(marker.anchor), delta.length(), delta.y.atan2(delta.x))
                        }))></span>
                    <span class="map-npc-marker-anchor" aria-hidden="true"
                        style=move || frame.with(|frame| frame.markers.get(&id).map_or_else(String::new, |marker| position_css(marker.anchor)))></span>
                    <button class="map-npc-marker" type="button" id=marker_id(id)
                        data-hovered=move || (overlay.hovered.get() == Some(id)).to_string()
                        aria-pressed=move || (selected.get() == id.to_string()).to_string()
                        title=move || marker_name(frame, id)
                        aria-label=move || format!("Ouvrir la fiche de {}", marker_name(frame, id))
                        disabled=move || !frame.with(|frame| frame.interactive)
                        style=move || frame.with(|frame| frame.markers.get(&id).map_or_else(String::new, |marker| position_css(marker.label)))
                        on:click=move |_| open(overlay, id)>
                        {move || marker_name(frame, id)}
                    </button>
                }/>
        </div>
    }
}

fn marker_name(frame: RwSignal<Frame>, id: EntityId) -> String {
    frame.with(|frame| {
        frame
            .markers
            .get(&id)
            .map_or_else(String::new, |marker| marker.name.clone())
    })
}

pub(crate) fn marker_id(id: EntityId) -> String {
    format!("forge-map-npc-{id}")
}

fn position_css(position: Vec2) -> String {
    // Keep all labels in CSS pixels so a resize cannot compress their spacing.
    format!("left:{}px;top:{}px;", position.x, position.y)
}

fn layer_css(bounds: Option<Rect>) -> String {
    let Some(bounds) = bounds else {
        return String::new();
    };
    // Move the whole frame together while the viewport is shrinking.
    format!(
        "left:max({}px,min(0px,calc(100% - {}px)));top:max({}px,min(0px,calc(100% - {}px)));",
        -bounds.min.x, bounds.max.x, -bounds.min.y, bounds.max.y,
    )
}

fn layer_offset(bounds: Rect, size: Vec2) -> Vec2 {
    (size - bounds.max).min(Vec2::ZERO).max(-bounds.min)
}

fn click_available(overlay: Overlay) -> bool {
    use crate::{
        authoring_assets, authoring_brush_pointer, authoring_building_projection,
        authoring_imported_plants, authoring_path_guides, authoring_species,
    };
    overlay.visible.get_untracked()
        && overlay.documents.active.get_untracked() == DocumentKind::Map
        && super::can_preview_asset()
        && !authoring_brush_pointer::owns_primary_click()
        && !authoring_assets::placements::gizmo::owns_primary_click()
        && !authoring_assets::catalog_drop::dragging()
        && !authoring_path_guides::is_dragging()
        && !authoring_building_projection::selection::is_armed()
        && !authoring_imported_plants::selection::is_armed()
        && !authoring_species::selection::is_armed()
}

fn open(overlay: Overlay, id: EntityId) {
    if click_available(overlay)
        && overlay
            .frame
            .with_untracked(|frame| frame.markers.contains_key(&id))
    {
        overlay.on_open.run(id.to_string());
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "browser coordinate dimensions fit f32 precision"
)]
fn hit(overlay: Overlay, event: &web_sys::MouseEvent) -> Option<EntityId> {
    if event.button() != 0 || !click_available(overlay) {
        return None;
    }
    let point = Vec2::new(event.offset_x() as f32, event.offset_y() as f32);
    let size = canvas_size(overlay.layer)?;
    overlay.frame.with_untracked(|frame| {
        marker_at(&frame.markers, point - layer_offset(frame.bounds?, size))
    })
}

fn marker_at(markers: &BTreeMap<EntityId, Marker>, point: Vec2) -> Option<EntityId> {
    markers
        .iter()
        .find(|(_, marker)| (point - marker.label).abs().cmple(LABEL_SIZE * 0.5).all())
        .map(|(id, _)| *id)
}

pub(super) fn begin_click(event: &web_sys::MouseEvent) {
    PRESSED.with(|pressed| {
        pressed.set(
            OVERLAY
                .with(Cell::get)
                .and_then(|overlay| hit(overlay, event)),
        );
    });
}

pub(super) fn hover(event: &web_sys::MouseEvent) {
    let id = (event.buttons() == 0)
        .then(|| {
            OVERLAY
                .with(Cell::get)
                .and_then(|overlay| hit(overlay, event))
        })
        .flatten();
    set_hover(event, id);
}

pub(super) fn leave(event: &web_sys::MouseEvent) {
    PRESSED.with(Cell::take);
    set_hover(event, None);
}

fn set_hover(event: &web_sys::MouseEvent, id: Option<EntityId>) {
    let Some(overlay) = OVERLAY.with(Cell::get) else {
        return;
    };
    if overlay.hovered.get_untracked() == id {
        return;
    }
    overlay.hovered.set(id);
    if let Some(canvas) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    {
        let _ = canvas.set_attribute(
            "data-map-npc-hover",
            if id.is_some() { "true" } else { "false" },
        );
    }
}

pub(super) fn open_at(event: &web_sys::MouseEvent) -> bool {
    let Some((id, overlay)) = PRESSED.with(Cell::take).zip(OVERLAY.with(Cell::get)) else {
        return false;
    };
    if hit(overlay, event) != Some(id) {
        return false;
    }
    open(overlay, id);
    true
}

pub(crate) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        project
            .after(bevy::transform::TransformSystems::Propagate)
            .after(CameraUpdateSystems),
    );
}

#[derive(Default)]
struct Occlusion {
    refresh_after: f64,
    entries: BTreeMap<EntityId, (Vec3, bool)>,
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn project(
    cameras: Query<(&Camera, &GlobalTransform), EditorCameraFilter>,
    time: Res<Time<Real>>,
    mut raycast: MeshRayCast,
    mut occlusion: Local<Occlusion>,
) {
    let Some(overlay) = OVERLAY.with(Cell::get) else {
        return;
    };
    if !overlay.visible.get_untracked() || !super::can_preview_asset() {
        publish(overlay.frame, Frame::default());
        return;
    }
    // Keep the focus target mounted while an authored document covers the map.
    if overlay.documents.active.get_untracked() != DocumentKind::Map {
        return;
    }
    let mut active = cameras.iter().filter(|(camera, _)| camera.is_active);
    let Some((camera, transform)) = active.next().filter(|_| active.next().is_none()) else {
        publish(overlay.frame, Frame::default());
        return;
    };
    let Some((target_size, viewport, canvas_size)) = camera
        .logical_target_size()
        .filter(|size| size.is_finite() && size.min_element() > 0.0)
        .zip(camera.logical_viewport_rect())
        .zip(canvas_size(overlay.layer))
        .map(|((target, viewport), canvas)| (target, viewport, canvas))
    else {
        return;
    };
    let css_scale = canvas_size / target_size;
    let now = time.elapsed_secs_f64();
    if now >= occlusion.refresh_after {
        occlusion.entries.clear();
        occlusion.refresh_after = now + OCCLUSION_INTERVAL_S;
    }
    let markers = SOURCE.with(|source| {
        layout(&source.borrow(), canvas_size, |id, npc| {
            let position = npc.position + Vec3::Y * ANCHOR_HEIGHT_M;
            let anchor = camera.world_to_viewport(transform, position).ok()?;
            if !anchor.is_finite() || !viewport.contains(anchor) {
                return None;
            }
            let visible = match occlusion.entries.get(&id) {
                Some((previous, visible)) if *previous == position => *visible,
                _ => {
                    let visible = camera
                        .viewport_to_world(transform, anchor)
                        .is_ok_and(|ray| {
                            let distance = ray.origin.distance(position);
                            raycast
                                .cast_ray(ray, &MeshRayCastSettings::default())
                                .first()
                                .is_none_or(|(_, hit)| {
                                    hit.distance >= distance - OCCLUSION_TOLERANCE_M
                                })
                        });
                    occlusion.entries.insert(id, (position, visible));
                    visible
                }
            };
            visible.then_some((anchor * css_scale).round())
        })
    });
    publish(
        overlay.frame,
        Frame {
            interactive: click_available(overlay),
            bounds: marker_bounds(&markers),
            markers,
        },
    );
}

#[allow(
    clippy::cast_precision_loss,
    reason = "browser coordinate dimensions fit f32 precision"
)]
fn canvas_size(layer: NodeRef<leptos::html::Div>) -> Option<Vec2> {
    let wrapper = layer.get_untracked()?.parent_element()?;
    let size = Vec2::new(
        wrapper.client_width() as f32,
        wrapper.client_height() as f32,
    );
    (size.min_element() > 0.0).then_some(size)
}

fn marker_bounds(markers: &BTreeMap<EntityId, Marker>) -> Option<Rect> {
    let padding = LABEL_SIZE * 0.5 + Vec2::splat(VIEW_MARGIN);
    markers
        .values()
        .map(|marker| Rect {
            min: marker.label - padding,
            max: marker.label + padding,
        })
        .reduce(|a, b| a.union(b))
}

fn publish(output: RwSignal<Frame>, frame: Frame) {
    if output.try_with_untracked(|previous| *previous != frame) == Some(true) {
        output.set(frame);
    }
}

fn layout(
    source: &BTreeMap<EntityId, Npc>,
    size: Vec2,
    mut project: impl FnMut(EntityId, &Npc) -> Option<Vec2>,
) -> BTreeMap<EntityId, Marker> {
    let padding = LABEL_SIZE * 0.5 + Vec2::splat(VIEW_MARGIN);
    let extent = size - padding;
    let spacing = LABEL_SIZE + Vec2::splat(LABEL_GAP);
    let mut markers = BTreeMap::<EntityId, Marker>::new();
    if !size.is_finite() || extent.cmplt(padding).any() {
        return markers;
    }
    for (id, npc) in source {
        let Some(anchor) = project(*id, npc) else {
            continue;
        };
        let origin = (anchor - Vec2::Y * 24.0).clamp(padding, extent);
        // Prefer short leaders. Try both sides of the anchor and nearby rows at the canvas edges.
        let label = [0.0, -1.0, 1.0, -2.0, 2.0]
            .into_iter()
            .flat_map(|row| {
                [0.0, -1.0, 1.0]
                    .into_iter()
                    .map(move |column| Vec2::new(column, row))
            })
            .map(|offset| (origin + offset * spacing).clamp(padding, extent))
            .find(|candidate| {
                markers
                    .values()
                    .all(|other| (other.label - *candidate).abs().cmpge(spacing).any())
            });
        if let Some(label) = label {
            markers.insert(
                *id,
                Marker {
                    name: npc.name.clone(),
                    anchor,
                    label,
                },
            );
        }
    }
    markers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_keeps_published_labels_and_hit_areas_in_css_pixels() {
        let npcs = ["guide", "fisher", "guard"]
            .into_iter()
            .map(|name| {
                (
                    EntityId::deterministic(name),
                    Npc {
                        name: name.into(),
                        position: Vec3::ZERO,
                    },
                )
            })
            .collect();
        let original = Vec2::new(3840.0, 2160.0);
        let resized = Vec2::new(1280.0, 720.0);
        let anchor = Vec2::new(3200.0, 1700.0);
        let published = layout(&npcs, original, |_, _| Some(anchor));
        let refreshed = layout(&npcs, resized, |_, _| Some(anchor * resized / original));

        // Verify both the frame held during a resize and its replacement.
        // Relative CSS lengths would shrink the first frame's label spacing here.
        for (frame, markers) in [published, refreshed].into_iter().enumerate() {
            assert_eq!(markers.len(), 3);
            let bounds = marker_bounds(&markers).unwrap();
            let offset = layer_offset(bounds, resized);
            assert_eq!(offset == Vec2::ZERO, frame == 1);
            assert_eq!(
                layer_css(Some(bounds)),
                format!(
                    "left:max({}px,min(0px,calc(100% - {}px)));top:max({}px,min(0px,calc(100% - {}px)));",
                    -bounds.min.x, bounds.max.x, -bounds.min.y, bounds.max.y,
                )
            );
            for (id, marker) in &markers {
                let style = position_css(marker.label);
                let (left, top) = style
                    .trim_end_matches("px;")
                    .strip_prefix("left:")
                    .and_then(|style| style.split_once("px;top:"))
                    .expect("layout publishes absolute CSS pixel coordinates");
                let center = Vec2::new(left.parse().unwrap(), top.parse().unwrap());
                let drawn = center + offset;
                assert_eq!(marker_at(&markers, drawn - offset), Some(*id));
                assert!((drawn - LABEL_SIZE * 0.5).cmpge(Vec2::ZERO).all());
                assert!((drawn + LABEL_SIZE * 0.5).cmple(resized).all());
                assert!(markers.iter().all(|(other_id, other)| id == other_id
                    || (center - other.label).abs().cmpge(LABEL_SIZE).any()));
            }
        }
    }

    #[test]
    fn coincident_npcs_have_separate_targets_at_the_center_and_canvas_edges() {
        let npcs = ["guide", "fisher", "guard"]
            .into_iter()
            .map(|name| {
                (
                    EntityId::deterministic(name),
                    Npc {
                        name: name.into(),
                        position: Vec3::ZERO,
                    },
                )
            })
            .collect();
        let size = Vec2::new(464.0, 260.0);
        for anchor in [size * 0.5, Vec2::ZERO, size] {
            let markers = layout(&npcs, size, |_, _| Some(anchor));
            assert_eq!(markers.len(), 3);
            let padding = LABEL_SIZE * 0.5 + Vec2::splat(VIEW_MARGIN);
            for (id, marker) in &markers {
                assert_eq!(marker.anchor, anchor);
                assert!(marker.label.cmpge(padding).all());
                assert!(marker.label.cmple(size - padding).all());
                assert!(markers.iter().all(|(other_id, other)| id == other_id
                    || (marker.label - other.label).abs().cmpge(LABEL_SIZE).any()));
            }
        }
    }
}
