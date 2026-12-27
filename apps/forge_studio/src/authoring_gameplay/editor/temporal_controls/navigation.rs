//! Common NPC envelope for the zone, edited through the gameplay preview.
use super::super::draft::{DraftNotice, Field, bind};
use super::{Edit, document, edit};
use forge_gameplay::NpcNavigationProfile;
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[component]
pub(super) fn NavigationControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let enabled = RwSignal::new(false);
    let radius = RwSignal::new("0.35".to_owned());
    let height = RwSignal::new("1.9".to_owned());
    let speed = RwSignal::new("2".to_owned());
    let step = RwSignal::new("0.4".to_owned());
    let snap = RwSignal::new("0.1".to_owned());
    let slope = RwSignal::new("45".to_owned());
    let notice = bind(
        "editor.temporal_controls.navigation.1",
        move || {
            (
                "navigation_profile".into(),
                serde_json::to_value(
                    document(state)
                        .and_then(|d| d.simulation)
                        .and_then(|s| s.navigation_profile),
                )
                .unwrap_or_default(),
            )
        },
        vec![
            Field::new(enabled),
            Field::new(radius),
            Field::new(height),
            Field::new(speed),
            Field::new(step),
            Field::new(snap),
            Field::new(slope),
        ],
        move || {
            let profile = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.navigation_profile);
            enabled.set(profile.is_some());
            radius.set(profile.map_or(0.35, |p| p.radius_m).to_string());
            height.set(profile.map_or(1.9, |p| p.height_m).to_string());
            speed.set(profile.map_or(2.0, |p| p.speed_mps).to_string());
            step.set(profile.map_or(0.4, |p| p.step_m).to_string());
            snap.set(profile.map_or(0.1, |p| p.snap_m).to_string());
            slope.set(
                profile
                    .map_or(45.0, |p| p.max_slope_radians.to_degrees())
                    .to_string(),
            );
        },
    );
    let submit = notice.submitter(send);
    view! {
        <DraftNotice notice=notice/>
        <label><input type="checkbox" prop:checked=move || enabled.get() on:change=move |e| enabled.set(event_target_checked(&e))/>"Personnaliser le gabarit commun de la zone"</label>
        <Show when=move || enabled.get()>
            <label>"Rayon (m)"<input type="number" step="0.01" prop:value=move ||radius.get() on:input=move |e|radius.set(event_target_value(&e))/></label>
            <label>"Hauteur (m)"<input type="number" step="0.01" prop:value=move ||height.get() on:input=move |e|height.set(event_target_value(&e))/></label>
            <label>"Vitesse (m/s)"<input type="number" step="0.1" prop:value=move ||speed.get() on:input=move |e|speed.set(event_target_value(&e))/></label>
            <label>"Marche maximale (m)"<input type="number" step="0.01" prop:value=move ||step.get() on:input=move |e|step.set(event_target_value(&e))/></label>
            <label>"Distance d’ancrage au sol (m)"<input type="number" step="0.01" prop:value=move ||snap.get() on:input=move |e|snap.set(event_target_value(&e))/></label>
            <label>"Pente maximale (degrés)"<input type="number" step="1" prop:value=move ||slope.get() on:input=move |e|slope.set(event_target_value(&e))/></label>
        </Show>
        <button on:click=move |_| submit.run(edit(state.get_untracked(), move |_, source| {
            let number = |value: String, name: &str| value.trim().replace(',', ".").parse::<f32>().map_err(|_|format!("{name} : saisir un nombre valide."));
            if !enabled.get_untracked() && source.simulation.is_none() {
                return Ok(());
            }
            let mut simulation = source.simulation.clone().unwrap_or_default();
            simulation.navigation_profile = if enabled.get_untracked() { Some(NpcNavigationProfile {
                version: 1,
                radius_m: number(radius.get_untracked(), "Rayon")?,
                height_m: number(height.get_untracked(), "Hauteur")?,
                speed_mps: number(speed.get_untracked(), "Vitesse")?,
                step_m: number(step.get_untracked(), "Marche maximale")?,
                snap_m: number(snap.get_untracked(), "Distance d’ancrage")?,
                max_slope_radians: number(slope.get_untracked(), "Pente maximale")?.to_radians(),
            }) } else { None };
            *source = source.with_simulation_definition(Some(simulation)).map_err(|e| e.to_string())?;
            Ok(())
        }))>"Examiner le gabarit"</button>
    }
}
