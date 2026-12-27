//! Placement properties and revision-bound transform proposals.
use super::{ManualPlacement, PlacementEdit, SendCommand, edit, head, number};
use crate::authoring_scene::terrain as projected_terrain;
use forge_core::{EntityId, Vec3};
use forge_project::authoring::{AuthoringRequest, AuthoringState};
use leptos::prelude::*;

fn snap_settings(
    grid_enabled: RwSignal<bool>,
    grid_step: RwSignal<String>,
    surface_enabled: RwSignal<bool>,
    surface_offset: RwSignal<String>,
) -> Result<forge_world::placement_snap::PlacementSnap, String> {
    Ok(forge_world::placement_snap::PlacementSnap {
        grid_step_m: grid_enabled
            .get_untracked()
            .then(|| number(&grid_step.get_untracked(), "Pas de grille"))
            .transpose()?,
        surface_offset_m: surface_enabled
            .get_untracked()
            .then(|| {
                number(
                    &surface_offset.get_untracked(),
                    "Hauteur au-dessus du terrain",
                )
            })
            .transpose()?,
    })
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "Basic and advanced views retain the same protected transform draft"
)]
pub(super) fn PlacedObjectControls(
    state: RwSignal<Option<AuthoringState>>,
    placement: ManualPlacement,
    path_array: super::path_array::Draft,
    catalog: RwSignal<Option<forge_assets::asset_browser::AssetBrowser>>,
    selected: RwSignal<String>,
    busy: RwSignal<bool>,
    on_command: SendCommand,
) -> impl IntoView {
    let (id, locked, name) = (placement.id, placement.locked, placement.name);
    let has_effect = placement.particles.is_some();
    let physical_reference = placement.physics.map(|pin| view! {
        <super::super::vault::SavedPhysicsDetails asset_id=placement.asset_id model_sha256=placement.asset_hash pin=*pin/>
    });
    let on_command = crate::authoring_draft_scope::protect(state, on_command);
    let translation = placement.transform.translation_m;
    let coordinates =
        [translation.x, translation.y, translation.z].map(|value| RwSignal::new(value.to_string()));
    let transform = placement.transform;
    let pivot = super::pivot::PivotSettings::new(transform.translation_m);
    let grid_enabled = RwSignal::new(false);
    let grid_step = RwSignal::new("1".to_owned());
    let surface_enabled = RwSignal::new(false);
    let surface_offset = RwSignal::new("0".to_owned());
    let snap = move || snap_settings(grid_enabled, grid_step, surface_enabled, surface_offset);
    let revision = Memo::new(move |_| {
        state.with(|current| current.as_ref()?.zone_head.as_ref()?.content_hash().ok())
    });
    let derived_pin = Memo::new(move |_| {
        state.with(|current| {
            current
                .as_ref()
                .and_then(|current| current.zone_head.as_ref())
                .and_then(|head| super::super::placements::derived_pin(head, id))
        })
    });
    let dimensions = move || {
        super::super::map_shelf::dimensions_for(revision.get()?, id)
            .map(super::super::dimensions_label)
    };
    let prepare = move |duplicate| -> Result<AuthoringRequest, String> {
        let [x, y, z] = coordinates;
        let mut target = transform;
        target.translation_m = Vec3::new(
            number(&x.get_untracked(), "Position X")?,
            number(&y.get_untracked(), "Altitude Y")?,
            number(&z.get_untracked(), "Position Z")?,
        );
        target.validate().map_err(|e| e.to_string())?;
        if grid_enabled.get_untracked() || surface_enabled.get_untracked() {
            let current = head(state.get_untracked())?;
            target =
                crate::authoring_raster::align(&projected_terrain(&current)?, snap()?, target)?;
        }
        let action = if duplicate {
            let head = head(state.get_untracked())?;
            let key = serde_json::to_string(&(head.content_hash()?, id, target))
                .map_err(|e| e.to_string())?;
            PlacementEdit::Duplicate {
                source_id: id,
                id: EntityId::deterministic(format!("manual-placement-copy:{key}")),
                transform: target,
            }
        } else {
            PlacementEdit::Transform {
                id,
                transform: target,
            }
        };
        edit(state.get_untracked(), action)
    };
    view! {
        <section class="gold-placement-inspector" aria-label="Propriétés de l’instance"
            on:input=move |_| crate::authoring_shortcuts::cancel_preview()
            on:change=move |_| crate::authoring_shortcuts::cancel_preview()>
            <header>
                <h3>{name}</h3><span>{if locked { "Instance verrouillée" } else { "Cette instance" }}</span>
                {move || dimensions().map(|value| view! {
                    <span title="Enveloppe des parties visibles sur les axes de la zone">{format!("Encombrement X × Y × Z · {value}")}</span>
                })}
            </header>
            <div class="gold-placement-actions">
                <button on:click=move |_| super::super::placements::focus(id)>"Cadrer l’objet"</button>
                <button on:click=move |_| on_command.run(edit(state.get_untracked(), PlacementEdit::SetLocked { id, locked: !locked }))>{if locked { "Déverrouiller…" } else { "Verrouiller…" }}</button>
            </div>
            <details><summary>"Poignées sur la carte"</summary>
                <super::gizmo::GizmoControls state=state id=id locked=locked pivot=pivot alignment=Callback::new(move |()| snap()) on_command=on_command/>
                <button disabled=locked on:click=move |_| {
                    if let Err(error) = snap().and_then(|snap| super::drag::arm(state, id, snap, on_command)) {
                        on_command.run(Err(error));
                    }
                }>"Déplacer sur le terrain"</button>
                <p class="authoring-hint">"Glisser, relâcher pour prévisualiser. Échap annule le geste."</p>
            </details>
            <div class="gold-placement-fields" role="group" aria-label="Position dans la zone">
                {coordinates.into_iter().zip(["X (m)", "Altitude Y (m)", "Z (m)"]).map(|(value, label)| view! {
                    <label>{label}<input type="number" step="0.01" prop:value=move || value.get()
                        on:input=move |ev| value.set(event_target_value(&ev))/></label>
                }).collect_view()}
            </div>
            <details>
                <summary>"Magnétisme et terrain"</summary>
                <label><input type="checkbox" prop:checked=move || grid_enabled.get() on:change=move |ev| grid_enabled.set(event_target_checked(&ev))/>
                    "Aligner X/Z sur la grille"</label>
                <label hidden=move || !grid_enabled.get()>"Pas de grille (m)"<input type="number" min="0.01" max="128" step="0.01"
                    disabled=move || !grid_enabled.get() prop:value=move || grid_step.get()
                    on:input=move |ev| grid_step.set(event_target_value(&ev))/></label>
                <label><input type="checkbox" prop:checked=move || surface_enabled.get()
                    on:change=move |ev| surface_enabled.set(event_target_checked(&ev))/>
                    "Suivre l’altitude du terrain"</label>
                <label hidden=move || !surface_enabled.get()>"Hauteur au-dessus du terrain (m)"<input type="number" step="0.01"
                    disabled=move || !surface_enabled.get() prop:value=move || surface_offset.get()
                    on:input=move |ev| surface_offset.set(event_target_value(&ev))/></label>
                <p class="authoring-hint" hidden=move || !surface_enabled.get()>"L’altitude du terrain remplace la valeur Y saisie."</p>
            </details>
            <button class="authoring-primary" disabled=locked on:click=move |_| on_command.run(prepare(false))>"Prévisualiser le déplacement"</button>
            <super::orientation::OrientationControls state=state id=id transform=transform locked=locked pivot=pivot on_command=on_command/>
            <div class="gold-placement-actions">
                <button on:click=move |_| on_command.run(prepare(true))>"Dupliquer à ces coordonnées…"</button>
                <button disabled=locked on:click=move |_| on_command.run(edit(state.get_untracked(), PlacementEdit::Remove { id }))>"Supprimer…"</button>
            </div>
            <details><summary>"Options de l’instance"</summary>
                <super::pivot::PivotControls settings=pivot/>
                <super::replacement::ReplacementControls state=state id=id locked=locked catalog=catalog selected=selected busy=busy on_command=on_command/>
                <super::path_array::PathArrayControls state=state source_id=id draft=path_array on_command=on_command/>
                <super::local_translation::LocalTranslationControls state=state id=id locked=locked alignment=Callback::new(move |()| snap()) on_command=on_command/>
                {physical_reference}
                <Show when=move || has_effect>
                    <super::super::source_graph_particles::SourceParticleControls
                        target=super::super::source_graph_particles::ControlTarget::Placement(id)/>
                </Show>
                <details><summary>"Référence du modèle"</summary>
                    <p class="forge-wrap-content">{format!("Modèle {} · SHA-256 {}", placement.asset_id, placement.asset_hash)}</p>
                    {move || derived_pin.get().map(|pin| view! {
                        <p class="forge-wrap-content">{super::super::vault::derived_pin_summary(&pin)}</p>
                        <p class="forge-wrap-content">{format!("Catalogue {} · contrat {}", pin.reference.catalog_revision, pin.reference.contract_revision)}</p>
                    })}
                </details>
            </details>
        </section>
    }
}
