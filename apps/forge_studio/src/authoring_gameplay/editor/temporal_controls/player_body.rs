//! Optional player height through the common authoring command boundary.
use super::super::draft::{DraftNotice, Field, bind};
use super::{Edit, document, edit};
use forge_gameplay::PlayerBodyProfile;
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[component]
pub(super) fn PlayerBodyControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let enabled = RwSignal::new(false);
    let height = RwSignal::new("1.75".to_owned());
    let notice = bind(
        "editor.temporal_controls.player_body.1",
        move || {
            (
                "player_body".into(),
                serde_json::to_value(
                    document(state)
                        .and_then(|d| d.simulation)
                        .and_then(|s| s.player_body),
                )
                .unwrap_or_default(),
            )
        },
        vec![Field::new(enabled), Field::new(height)],
        move || {
            let profile = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.player_body);
            enabled.set(profile.is_some());
            height.set(profile.map_or(1.75, |p| p.standing_height_m).to_string());
        },
    );
    let submit = notice.submitter(send);
    view! {
        <DraftNotice notice=notice/>
        <label><input type="checkbox" prop:checked=move || enabled.get() on:change=move |e| enabled.set(event_target_checked(&e))/>"Personnaliser la hauteur du joueur"</label>
        <Show when=move || enabled.get()>
            <label>"Hauteur du joueur (m)"<input type="number" min="1.2" max="2.2" step="0.01" prop:value=move ||height.get() on:input=move |e|height.set(event_target_value(&e))/></label>
            <p>"Cette hauteur détermine les passages accessibles au joueur."</p>
        </Show>
        <button on:click=move |_| submit.run(edit(state.get_untracked(), move |_, source| {
            if !enabled.get_untracked() && source.simulation.is_none() { return Ok(()); }
            let mut simulation = source.simulation.clone().unwrap_or_default();
            simulation.player_body = if enabled.get_untracked() {
                let standing_height_m = height.get_untracked().trim().replace(',', ".").parse::<f32>()
                    .map_err(|_| "Hauteur du joueur : saisir un nombre entre 1,2 et 2,2 m.".to_owned())?;
                Some(PlayerBodyProfile { version: 1, standing_height_m })
            } else { None };
            *source = source.with_simulation_definition(Some(simulation)).map_err(|e| e.to_string())?;
            Ok(())
        }))>"Examiner la hauteur"</button>
    }
}
