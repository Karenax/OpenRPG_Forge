//! Door gesture timings use the ordinary gameplay preview and history.
use super::super::draft::{DraftNotice, Field, bind};
use super::{Edit, document, edit, id, integer};
use forge_gameplay::{DoorGestureDefinition, ObjectKind};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[component]
pub(super) fn DoorGestureControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let selected = RwSignal::new(String::new());
    let enabled = RwSignal::new(false);
    let duration = RwSignal::new("1000".to_owned());
    let contact = RwSignal::new("500".to_owned());
    let notice = bind(
        "editor.temporal_controls.door_gestures.1",
        move || {
            let key = selected.get();
            let value = document(state).and_then(|d| d.simulation).and_then(|s| {
                id(&key)
                    .ok()
                    .and_then(|door| s.door_gestures.get(&door).copied())
            });
            (key, serde_json::to_value(value).unwrap_or_default())
        },
        vec![
            Field::new(enabled),
            Field::new(duration),
            Field::new(contact),
        ],
        move || {
            let value = document(state).and_then(|d| d.simulation).and_then(|s| {
                id(&selected.get())
                    .ok()
                    .and_then(|door| s.door_gestures.get(&door).copied())
            });
            enabled.set(value.is_some());
            duration.set(value.map_or(1000, |v| v.duration_ms).to_string());
            contact.set(value.map_or(500, |v| v.contact_ms).to_string());
        },
    );
    let submit = notice.submitter(send);
    view! {
        <DraftNotice notice=notice/>
        <label>"Porte"<select prop:value=move ||selected.get() on:change=move |event|selected.set(event_target_value(&event))>
            <option value="">"Choisir une porte"</option>
            {move ||document(state).map(|d|d.objects.into_iter().filter(|o|matches!(o.kind, ObjectKind::Door { .. })).map(|o|view!{<option value=o.id.to_string()>{o.name}</option>}).collect_view())}
        </select></label>
        <label><input type="checkbox" prop:checked=move ||enabled.get() on:change=move |event|enabled.set(event_target_checked(&event))/>"Demander un contact avant de changer l’état"</label>
        <Show when=move ||enabled.get()>
            <label>"Durée du geste (ms)"<input type="number" min="1" max="60000" prop:value=move ||duration.get() on:input=move |event|duration.set(event_target_value(&event))/></label>
            <label>"Contact à partir de (ms)"<input type="number" min="1" max="60000" prop:value=move ||contact.get() on:input=move |event|contact.set(event_target_value(&event))/></label>
        </Show>
        <p>"Le contact utilise la proximité physique du personnage ; la position de la main doit être vérifiée en jeu."</p>
        <button type="button" on:click=move |_|submit.run(edit(state.get_untracked(), move |_, source| {
            let door = id(&selected.get_untracked())?;
            if !enabled.get_untracked() && source.simulation.is_none() { return Ok(()); }
            let mut simulation = source.simulation.clone().unwrap_or_default();
            if enabled.get_untracked() {
                simulation.door_gestures.insert(door, DoorGestureDefinition { version: 1, duration_ms: integer(&duration.get_untracked(), "Durée")?, contact_ms: integer(&contact.get_untracked(), "Contact")? });
            } else { simulation.door_gestures.remove(&door); }
            *source = source.with_simulation_definition(Some(simulation)).map_err(|error| error.to_string())?;
            Ok(())
        }))>"Examiner le contact"</button>
    }
}
