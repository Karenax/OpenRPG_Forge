//! Picking prepares a regular, revision-bound zone proposal; never writes sources.
use forge_assets::asset_browser::AssetBrowser;
use forge_core::{CommandId, Transform, UnitQuaternion, Vec3};
use forge_project::{
    authoring::{AuthoringRequest, AuthoringState},
    zone_authoring::{
        ZoneAuthoringHead,
        placements::{ManualPlacement, PlacementEdit},
    },
};
use forge_world::placement_snap::PlacementSnap;
use leptos::prelude::*;

type SendCommand = Callback<Result<AuthoringRequest, String>>;
pub(super) const PREVIEW_PENDING: &str =
    "Appliquer ou abandonner l’aperçu en cours avant de placer un modèle.";
mod drag;
mod gizmo;
pub(super) mod insertion;
mod inspector;
mod local_translation;
mod orientation;
mod path_array;
mod pivot;
mod replacement;

#[derive(Clone, Copy)]
pub(super) struct InsertionDraft {
    scale: RwSignal<String>,
    yaw: RwSignal<String>,
    offset: RwSignal<String>,
    grid_enabled: RwSignal<bool>,
    grid_step: RwSignal<String>,
    coordinates: [RwSignal<String>; 2],
    open: RwSignal<bool>,
    pub(super) preview_pending: Signal<bool>,
}

impl InsertionDraft {
    pub(super) fn new(preview_pending: Signal<bool>) -> Self {
        Self {
            scale: RwSignal::new("1".to_owned()),
            yaw: RwSignal::new("0".to_owned()),
            offset: RwSignal::new("0".to_owned()),
            grid_enabled: RwSignal::new(false),
            grid_step: RwSignal::new("1".to_owned()),
            coordinates: [(); 2].map(|()| RwSignal::new(String::new())),
            open: RwSignal::new(false),
            preview_pending,
        }
    }

    pub(super) fn start(
        self,
        state: RwSignal<Option<AuthoringState>>,
        catalog: RwSignal<Option<AssetBrowser>>,
        selected: RwSignal<String>,
        busy: RwSignal<bool>,
        on_command: SendCommand,
    ) {
        self.configure();
        self.prepare(state, catalog, selected, busy, false, on_command);
    }

    pub(super) fn configure(self) {
        self.open.set(true);
    }

    pub(super) fn settings(self) -> Result<(Transform, PlacementSnap), String> {
        let grid = self
            .grid_enabled
            .get_untracked()
            .then(|| self.grid_step.get_untracked());
        settings(
            &self.scale.get_untracked(),
            &self.yaw.get_untracked(),
            &self.offset.get_untracked(),
            grid.as_deref(),
        )
    }

    fn prepare(
        self,
        state: RwSignal<Option<AuthoringState>>,
        catalog: RwSignal<Option<AssetBrowser>>,
        selected: RwSignal<String>,
        busy: RwSignal<bool>,
        precise: bool,
        on_command: SendCommand,
    ) {
        if self.preview_pending.get_untracked() {
            on_command.run(Err(PREVIEW_PENDING.into()));
            return;
        }
        let point: Result<Option<[f32; 2]>, String> = precise
            .then(|| {
                let [x, z] = self.coordinates;
                Ok([
                    number(&x.get_untracked(), "X")?,
                    number(&z.get_untracked(), "Z")?,
                ])
            })
            .transpose();
        let setup = point.and_then(|point| self.settings().map(|settings| (settings, point)));
        match setup {
            Ok((settings, point)) => {
                arm(state, catalog, selected, busy, settings, point, on_command);
            }
            Err(error) => on_command.run(Err(error)),
        }
    }
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "The Leptos placement view keeps its controls in one ownership scope"
)]
pub(super) fn PlacementControls(
    state: RwSignal<Option<AuthoringState>>,
    catalog: RwSignal<Option<AssetBrowser>>,
    selected: RwSignal<String>,
    inspected: RwSignal<Option<forge_core::EntityId>>,
    busy: RwSignal<bool>,
    host_busy: RwSignal<bool>,
    draft: InsertionDraft,
    on_command: SendCommand,
) -> impl IntoView {
    let source_revision = super::placements::bind_sources();
    gizmo::bind_selection(state, on_command);
    // Availability can change without changing the inspected object or its draft.
    let inspected_placement = Memo::new(move |_| {
        let _ = source_revision.get();
        let head = state.get()?.zone_head?;
        let id = inspected.get()?;
        super::objects::lookup(&head, id)
            .ok()
            .map(|placement| (head.base.terrain.area_id, placement))
    });
    let InsertionDraft {
        scale,
        yaw,
        offset,
        grid_enabled,
        grid_step,
        coordinates,
        open,
        preview_pending,
    } = draft;
    let path_array = path_array::Draft::bind(state, inspected);
    view! {
        <fieldset class="atelier-placement-tools" disabled=move || busy.get() || host_busy.get() || state.get().is_none_or(|s| s.zone_head.is_none() || s.playtest_hash.is_some())>
            <legend>"Objets de la zone"</legend>
            <label>"Objet placé"
                <select prop:value=move || inspected.get().map_or_else(String::new, |id| id.to_string())
                    on:change=move |ev| {
                        let value = event_target_value(&ev);
                        if value.is_empty() {
                            super::placements::selection::choose(None);
                        } else {
                            let id = state.get_untracked().and_then(|s| s.zone_head).and_then(|h| super::objects::choices(&h,inspected.get_untracked()).ok()).and_then(|ps| ps.into_iter().find(|p| p.id.to_string() == value)).map(|p| p.id);
                            if let Some(id) = id { super::placements::selection::choose(Some(id)); }
                            else { on_command.run(Err("L’objet a quitté la zone. Sélectionnez un autre objet.".into())); }
                        }
                    }>
                    <option value="">"Choisir un objet…"</option>
                    {move || { let _ = source_revision.get(); state.get().and_then(|s| s.zone_head).and_then(|h| super::objects::choices(&h,inspected.get()).ok()).unwrap_or_default().into_iter().map(|p| view! {
                            <option value=p.id.to_string()>{p.name}</option>
                        }).collect_view()}}
                </select>
            </label>
            <p class="authoring-hint" hidden=move || inspected.get().is_some()>"Choisir un objet dans la liste ou sur la carte."</p>
            {move || inspected_placement.get().into_iter().map(|(_, placement)| {
                view! { <inspector::PlacedObjectControls state=state placement=placement path_array=path_array catalog=catalog selected=selected busy=busy on_command=on_command/> }
            }).collect_view()}
            <details class="gold-placement-insertion" prop:open=move || open.get()
                on:toggle=move |event| {
                    use wasm_bindgen::JsCast;
                    if let Some(element) = event.current_target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) {
                        open.set(element.has_attribute("open"));
                    }
                }>
                <summary>"Réglages de pose"</summary>
                <p class="authoring-hint" hidden=move || !preview_pending.get()>{PREVIEW_PENDING}</p>
                <p class="authoring-hint">{move || {
                    let model = selected.get();
                    super::catalog::entries(catalog.get().as_ref()).into_iter()
                        .find(|entry| entry.id == model).map_or_else(
                        || "Choisir un modèle dans la palette.".to_owned(), |entry| entry.label)
                }}</p>
                <div class="gold-placement-fields" role="group" aria-label="Transformation à la pose"
                    on:input=move |_| invalidate_pose()>
                    <label>"Hauteur au-dessus du terrain (m)"<input type="number" step="0.1" disabled=move || preview_pending.get() prop:value=move || offset.get()
                        on:input=move |ev| offset.set(event_target_value(&ev))/></label>
                    <label>"Rotation Y (°)"<input type="number" step="15" disabled=move || preview_pending.get() prop:value=move || yaw.get()
                        on:input=move |ev| yaw.set(event_target_value(&ev))/></label>
                    <label>"Échelle uniforme (×)"<input type="number" step="0.1" disabled=move || preview_pending.get() prop:value=move || scale.get()
                        on:input=move |ev| scale.set(event_target_value(&ev))/></label>
                </div>
                <div class="gold-placement-snap" on:input=move |_| invalidate_pose()>
                    <label><input type="checkbox" disabled=move || preview_pending.get() prop:checked=move || grid_enabled.get()
                        on:change=move |ev| grid_enabled.set(event_target_checked(&ev))/>"Magnétisme sur la grille X/Z"</label>
                    <label hidden=move || !grid_enabled.get()>"Pas de grille (m)"<input type="number" min="0.01" max="128" step="0.01"
                        disabled=move || preview_pending.get() || !grid_enabled.get() prop:value=move || grid_step.get()
                        on:input=move |ev| grid_step.set(event_target_value(&ev))/></label>
                </div>
                <button class="authoring-primary" disabled=move || preview_pending.get() || selected.get().is_empty()
                    on:click=move |_| draft.start(state, catalog, selected, busy, on_command)>"Choisir la position sur la carte"</button>
                <div class="gold-placement-fields" role="group" aria-label="Préciser la position en mètres">
                    {coordinates.into_iter().zip([("forge-placement-x", "X (m)"), ("forge-placement-z", "Z (m)")]).map(|(value, (id, label))| view! {
                        <label>{label}<input id=id type="number" step="0.01" disabled=move || preview_pending.get() prop:value=move || value.get() on:input=move |ev| {
                            value.set(event_target_value(&ev));
                            invalidate_pose();
                        }/></label>
                    }).collect_view()}
                </div>
                <button disabled=move || preview_pending.get() || selected.get().is_empty() on:click=move |_| {
                    draft.prepare(state, catalog, selected, busy, true, on_command);
                }>"Prévisualiser à ces coordonnées"</button>
            </details>
            <super::placements::ProjectionStatus/>
        </fieldset>
    }
}

fn invalidate_pose() {
    super::cancel_preview();
    super::placements::report(
        "Réglages mis à jour. Choisir la position ou prévisualiser aux coordonnées saisies.",
    );
}

fn number(value: &str, name: &str) -> Result<f32, String> {
    value
        .trim()
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("{name} : saisir un nombre fini."))
}

fn settings(
    scale: &str,
    yaw: &str,
    offset: &str,
    grid: Option<&str>,
) -> Result<(Transform, PlacementSnap), String> {
    let scale = number(scale, "Échelle uniforme")?;
    let yaw = number(yaw, "Rotation Y")?;
    let offset = number(offset, "Hauteur")?;
    let half = (yaw % 360.0).to_radians() * 0.5;
    let transform = Transform {
        rotation: UnitQuaternion::new(0.0, half.sin(), 0.0, half.cos()),
        scale: Vec3::new(scale, scale, scale),
        ..Transform::IDENTITY
    };
    transform.validate().map_err(|e| e.to_string())?;
    let snap = PlacementSnap {
        grid_step_m: grid
            .map(|value| number(value, "Pas de grille"))
            .transpose()?,
        surface_offset_m: Some(offset),
    };
    snap.validate()?;
    Ok((transform, snap))
}

pub(super) fn head(state: Option<AuthoringState>) -> Result<ZoneAuthoringHead, String> {
    let state = state.ok_or("Ouvrir une zone")?;
    if state.playtest_hash.is_some() {
        return Err("Revenir à l’édition".into());
    }
    state
        .zone_head
        .ok_or_else(|| "Convertir la zone avant de placer des objets".into())
}

fn edit(state: Option<AuthoringState>, edit: PlacementEdit) -> Result<AuthoringRequest, String> {
    let head = head(state)?;
    let key = serde_json::to_string(&(head.content_hash()?, &edit)).map_err(|e| e.to_string())?;
    super::objects::edit(&head, edit, CommandId::deterministic(key))
        .map(|request| AuthoringRequest::PreviewZone { request })
}

fn arm(
    state: RwSignal<Option<AuthoringState>>,
    catalog: RwSignal<Option<AssetBrowser>>,
    selected: RwSignal<String>,
    busy: RwSignal<bool>,
    settings: (Transform, PlacementSnap),
    point: Option<[f32; 2]>,
    on_command: SendCommand,
) {
    if busy.get_untracked() {
        return;
    }
    let setup = (|| {
        let expected = head(state.get_untracked())?.content_hash()?;
        let name = selected.get_untracked();
        let catalog = super::catalog::resolve(catalog.get_untracked().as_ref(), &name)?;
        let reference = catalog.reference();
        Ok::<_, String>((expected, catalog, name, reference))
    })();
    let (expected, catalog, name, reference) = match setup {
        Ok(value) => value,
        Err(e) => {
            on_command.run(Err(e));
            return;
        }
    };
    super::cancel_preview();
    let ticket = super::preview::ticket();
    let submit = move |point: Result<[f32; 2], String>| {
        let point = match point {
            Ok(point) => point,
            Err(error) => {
                on_command.run(Err(error));
                return;
            }
        };
        let catalog = catalog.clone();
        let name = name.clone();
        busy.set(true);
        super::placements::report("Vérification du modèle avant placement…");
        wasm_bindgen_futures::spawn_local(async move {
            let checked = catalog.check().await;
            busy.set(false);
            if !super::preview::is_current(ticket) || selected.get_untracked() != name {
                return;
            }
            let request = (|| {
                checked?;
                catalog.still_available()?;
                let current = self::head(state.get_untracked())?;
                if current.content_hash()? != expected {
                    return Err("Zone modifiée depuis la demande ; recommencer le placement".into());
                }
                insertion::prepare(&current, &catalog.label(&name), reference, settings, point)
            })();
            if let Err(reason) = &request {
                super::placements::report(format!("Placement refusé : {reason}"));
            }
            on_command.run(request);
        });
    };
    if let Some(point) = point {
        submit(Ok(point));
    } else {
        let callback = Callback::new(move |points: Result<Vec<[f32; 2]>, String>| {
            submit(points.and_then(|points| {
                points
                    .first()
                    .copied()
                    .ok_or("Cliquer un point du terrain".into())
            }));
        });
        match crate::authoring_brush_pointer::arm_placement(callback) {
            Ok(()) => {
                super::placements::report("Cliquer le terrain ou saisir X et Z. Échap annule.");
            }
            Err(error) => on_command.run(Err(error)),
        }
    }
}
