//! Calibrated plan coordinates enter the normal terrain preview and edit flow.
use super::prepare_edit;
use forge_project::{
    authoring::{AuthoringRequest, AuthoringState},
    terrain_edit::TerrainAction,
};
use forge_world::{CalibratedReliefSample, WorldSketchCalibration};
use leptos::prelude::*;

fn calibration(
    scale: &str,
    u: &str,
    v: &str,
    north: &str,
) -> Result<WorldSketchCalibration, String> {
    let number = |value: &str| {
        value
            .trim()
            .parse::<f32>()
            .map_err(|_| "Calibration invalide".to_owned())
    };
    Ok(WorldSketchCalibration {
        top_down_source_id: "studio_plan".into(),
        metres_per_pixel: number(scale)?,
        origin_pixel: [number(u)?, number(v)?],
        north_degrees_clockwise: number(north)?,
        confidence: 1.0,
    })
}

fn parse_samples(input: &str) -> Result<Vec<CalibratedReliefSample>, String> {
    if input.len() > 262_144 {
        return Err("Liste de repères trop longue".into());
    }
    let mut samples = Vec::new();
    for (line, row) in input.lines().enumerate() {
        if row.trim().is_empty() {
            continue;
        }
        let values = row
            .split(',')
            .map(|value| value.trim().parse::<f32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| format!("Ligne {} invalide", line + 1))?;
        let [u, v, elevation_m] = values.as_slice() else {
            return Err(format!("Ligne {} : saisir u, v, altitude", line + 1));
        };
        samples.push(CalibratedReliefSample {
            pixel: [*u, *v],
            elevation_m: *elevation_m,
        });
        if samples.len() > 4096 {
            return Err("Maximum de 4096 repères".into());
        }
    }
    Ok(samples)
}

#[component]
pub(super) fn CalibratedReliefControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Result<AuthoringRequest, String>>,
) -> impl IntoView {
    let scale = RwSignal::new("1".to_owned());
    let u = RwSignal::new("0".to_owned());
    let v = RwSignal::new("0".to_owned());
    let north = RwSignal::new("0".to_owned());
    let rows = RwSignal::new(String::new());
    let prepare = move || {
        let state = state.get_untracked().ok_or("Ouvrir une zone")?;
        let visible = match state.zone_head.as_ref() {
            Some(head) => super::super::authoring_scene::terrain(head)?,
            None => state.document.clone().ok_or("Ouvrir une zone")?,
        };
        let calibration = calibration(
            &scale.get_untracked(),
            &u.get_untracked(),
            &v.get_untracked(),
            &north.get_untracked(),
        )?;
        let samples = parse_samples(&rows.get_untracked())?;
        let edit = calibration.prepare_relief(&visible, &samples)?;
        prepare_edit(Some(state), TerrainAction::Edit(edit))
    };
    view! {
        <details class="authoring-relief">
            <summary>"Relief depuis un croquis"</summary>
            <div class="authoring-field-grid">
                <label>"Échelle (m/pixel)"<input type="number" step="any" min="0" prop:value=move || scale.get() on:input=move |ev| scale.set(event_target_value(&ev))/></label>
                <label>"Origine U (pixel)"<input type="number" step="any" min="0" prop:value=move || u.get() on:input=move |ev| u.set(event_target_value(&ev))/></label>
                <label>"Origine V (pixel)"<input type="number" step="any" min="0" prop:value=move || v.get() on:input=move |ev| v.set(event_target_value(&ev))/></label>
                <label>"Nord depuis le haut, horaire (°)"<input type="number" step="any" min="0" max="359.999" prop:value=move || north.get() on:input=move |ev| north.set(event_target_value(&ev))/></label>
            </div>
            <label>"Repères u, v, altitude en mètres"
                <textarea rows="4" placeholder="10, 20, 35" prop:value=move || rows.get() on:input=move |ev| rows.set(event_target_value(&ev))></textarea>
            </label>
            <p class="authoring-hint">"Un repère par ligne. Chaque altitude cible le sommet de terrain le plus proche."</p>
            <button class="authoring-primary" on:click=move |_| send.run(prepare())>"Prévisualiser le relief"</button>
        </details>
    }
}
