//! Edit the persisted starting point of the current zone.
use forge_project::authoring::{AuthoringRequest, AuthoringState, playtest::PlaytestStart};
use leptos::prelude::*;

#[component]
pub(super) fn ZoneStartControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Result<AuthoringRequest, String>>,
) -> impl IntoView {
    let x = RwSignal::new("0".to_owned());
    let z = RwSignal::new("0".to_owned());
    let facing = RwSignal::new("0".to_owned());
    let pick_message = RwSignal::new(String::new());
    let zone = Memo::new(move |_| {
        state.with(|s| {
            s.as_ref()
                .and_then(|s| s.document.as_ref())
                .map(|document| document.area_id)
        })
    });
    Effect::new(move |_| {
        let _ = zone.get();
        let start = state.with_untracked(|s| {
            s.as_ref()
                .and_then(|s| s.zone_head.as_ref())
                .and_then(|h| h.corrections.start.as_deref())
                .copied()
        });
        x.set(
            start
                .as_ref()
                .map_or_else(|| "0".into(), |p| p.x_m.to_string()),
        );
        z.set(
            start
                .as_ref()
                .map_or_else(|| "0".into(), |p| p.z_m.to_string()),
        );
        facing.set(
            start
                .and_then(|p| p.facing_degrees)
                .map_or_else(String::new, |angle| angle.to_string()),
        );
        pick_message.set(String::new());
    });
    let disabled = move || {
        busy.get()
            || state
                .get()
                .is_none_or(|s| s.document.is_none() || s.playtest_hash.is_some())
    };
    view! {
        <div class="authoring-playtest-settings">
            <details>
                <summary>"Départ de la zone"</summary>
                <output>{move || state.get().and_then(|s| s.zone_head).and_then(|h| h.corrections.start)
                    .map_or_else(|| "Aucun départ enregistré pour cette zone.".into(), |p| format!("Départ de zone accepté : {}", super::authoring_start_label::describe(Some(&p))))}</output>
                <label>"Départ X (m)"<input type="number" step="0.1" disabled=disabled prop:value=move || x.get() on:input=move |e| { x.set(event_target_value(&e)); super::authoring_shortcuts::cancel_preview(); }/></label>
                <label>"Départ Z (m)"<input type="number" step="0.1" disabled=disabled prop:value=move || z.get() on:input=move |e| { z.set(event_target_value(&e)); super::authoring_shortcuts::cancel_preview(); }/></label>
                <label>"Cap du départ enregistré (°)"<input type="number" step="1" disabled=disabled prop:value=move || facing.get() on:input=move |e| { facing.set(event_target_value(&e)); super::authoring_shortcuts::cancel_preview(); }/></label>
                <button disabled=disabled on:click=move |_| {
                    if let Err(error) = super::authoring_start_pick::arm(state, busy, x, z, facing, pick_message) {
                        pick_message.set(error);
                    }
                }>"Choisir le départ dans la vue"</button>
                <button disabled=disabled on:click=move |_| {
                    if let Some(start) = state.get_untracked().and_then(|s| s.zone_head).and_then(|h| h.corrections.start) {
                        x.set(start.x_m.to_string()); z.set(start.z_m.to_string());
                        facing.set(start.facing_degrees.map(|value| value.to_string()).unwrap_or_default());
                        super::authoring_shortcuts::cancel_preview();
                        pick_message.set("Valeurs acceptées recopiées dans le brouillon ; aucune mutation.".into());
                    } else { pick_message.set("Aucun départ de zone à reprendre.".into()); }
                }>"Reprendre les valeurs du départ accepté"</button>
                <output aria-live="polite">{move || pick_message.get()}</output>
                <button disabled=disabled on:click=move |_| send.run(prepare_saved(state.get_untracked(), Some((&x.get_untracked(), &z.get_untracked(), &facing.get_untracked()))))>"Examiner ce départ pour la zone"</button>
                <button disabled=disabled on:click=move |_| send.run(prepare_saved(state.get_untracked(), None))>"Examiner le retrait du départ enregistré"</button>
                <p>"Choisir un espace libre, hors des objets. Le point est projeté sur le terrain, pas sur un étage de bâtiment."</p>
                <p>"Examiner puis Appliquer modifie le départ de zone ; Sauvegarder le conserve après fermeture."</p>
            </details>
        </div>
    }
}

fn prepare_saved(
    state: Option<AuthoringState>,
    fields: Option<(&str, &str, &str)>,
) -> Result<AuthoringRequest, String> {
    let state = state.ok_or("Aucune zone")?;
    if state.playtest_hash.is_some() {
        return Err("Revenir en édition".into());
    }
    let head = state.zone_head.ok_or("Une zone agrégée est requise")?;
    let start = fields
        .map(|(x, z, facing)| -> Result<PlaytestStart, String> {
            Ok(PlaytestStart {
                x_m: x.trim().parse().map_err(|_| "Coordonnée X invalide")?,
                z_m: z.trim().parse().map_err(|_| "Coordonnée Z invalide")?,
                facing_degrees: if facing.trim().is_empty() {
                    None
                } else {
                    Some(facing.trim().parse().map_err(|_| "Cap invalide")?)
                },
            })
        })
        .transpose()?;
    let identity =
        serde_json::to_string(&(head.content_hash()?, start)).map_err(|e| e.to_string())?;
    head.prepare_start(start, forge_core::CommandId::deterministic(identity))
        .map(|request| AuthoringRequest::PreviewZone { request })
}
