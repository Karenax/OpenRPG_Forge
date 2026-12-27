//! Les préférences du rendu de travail restent distinctes du style livré.
use super::authoring_scene_look_request::{self, LookForm};
use forge_project::authoring::{AuthoringRequest, AuthoringState};
use leptos::prelude::*;

fn change(form: RwSignal<LookForm>, edit: impl FnOnce(&mut LookForm)) {
    form.update(edit);
    super::authoring_shortcuts::cancel_preview();
}

#[component]
fn SurfaceFields(form: RwSignal<LookForm>, lintel: bool) -> impl IntoView {
    let title = if lintel {
        "Linteau de la porte"
    } else {
        "Murs et dalles"
    };
    view! {
        <fieldset>
            <legend>{title}</legend>
            <label>"Matière"
                <select prop:value=move || form.with(|f| (if lintel { &f.lintel } else { &f.walls }).material.clone())
                    on:change=move |e| change(form, |f| {
                        let surface = if lintel { &mut f.lintel } else { &mut f.walls };
                        surface.material = event_target_value(&e);
                    })>
                    <option value="stone">"Pierre"</option>
                    <option value="timber">"Bois"</option>
                    <option value="metal">"Métal"</option>
                    <option value="plaster">"Enduit"</option>
                </select>
            </label>
            <label>"Teinte"
                <input type="color" prop:value=move || form.with(|f| (if lintel { &f.lintel } else { &f.walls }).color.clone())
                    on:input=move |e| change(form, |f| {
                        let surface = if lintel { &mut f.lintel } else { &mut f.walls };
                        surface.color = event_target_value(&e);
                    })/>
            </label>
        </fieldset>
    }
}

#[component]
fn AtmosphereFields(form: RwSignal<LookForm>) -> impl IntoView {
    view! {
        <label>"Heure fixe"
            <input type="time" required step="60" prop:value=move || form.with(|f| f.time.clone())
                on:input=move |e| change(form, |f| f.time = event_target_value(&e))/>
        </label>
        <label>"Temps"
            <select prop:value=move || form.with(|f| f.weather.clone())
                on:change=move |e| change(form, |f| f.weather = event_target_value(&e))>
                <option value="clear">"Dégagé"</option>
                <option value="overcast">"Couvert"</option>
                <option value="mist">"Brumeux"</option>
            </select>
        </label>
        <label>"Exposition "
            {move || form.with(|f| {
                let v = f.exposure.parse::<i16>().unwrap_or_default();
                format!("{:+.1} IL", f32::from(v) / 10.0).replace('.', ",")
            })}
            <input type="range" min="-30" max="30" step="1"
                prop:value=move || form.with(|f| f.exposure.clone())
                on:input=move |e| change(form, |f| f.exposure = event_target_value(&e))/>
        </label>
        <label>"Lumière intérieure (0 à 2 000)"
            <input type="number" min="0" max="2000" step="1" required
                prop:value=move || form.with(|f| f.indoor.clone())
                on:input=move |e| change(form, |f| f.indoor = event_target_value(&e))/>
        </label>
    }
}

#[component]
pub(super) fn SceneLookControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    on_command: Callback<Result<AuthoringRequest, String>>,
) -> impl IntoView {
    let form = RwSignal::new(LookForm::from_look(None));
    let accepted = Memo::new(move |_| {
        state.with(|data| {
            data.as_ref()
                .and_then(|s| s.zone_head.as_ref())
                .map(|head| {
                    (
                        head.base.terrain.project_id,
                        head.base.terrain.area_id,
                        head.corrections.scene_look.clone(),
                    )
                })
        })
    });
    Effect::new(move |_| {
        form.set(LookForm::from_look(
            accepted.get().and_then(|(_, _, look)| look).as_ref(),
        ));
    });
    let disabled = move || {
        busy.get()
            || state.with(|data| {
                data.as_ref()
                    .is_none_or(|s| s.zone_head.is_none() || s.playtest_hash.is_some())
            })
    };
    let prepare = move |clear: bool| {
        let result = state.with_untracked(|data| {
            let current = data.as_ref().ok_or("Choisissez une zone.")?;
            if current.playtest_hash.is_some() {
                return Err("Revenez en édition pour modifier le style.".into());
            }
            let head = current.zone_head.as_ref().ok_or("Choisissez une zone.")?;
            form.with_untracked(|v| {
                authoring_scene_look_request::preview(head, (!clear).then_some(v))
            })
        });
        on_command.run(result);
    };
    view! {
        <details class="authoring-wind-settings">
            <summary>"Matières et lumière"</summary>
            <output aria-live="polite">{move || accepted.with(|value| {
                let look = value.as_ref().and_then(|(_, _, look)| look.as_ref());
                let name = look.and_then(|v| v.palette.as_ref()).map(|p| p.name.as_str()).unwrap_or("Matières d’origine");
                look.and_then(|v| v.atmosphere).map_or_else(
                    || format!("{name} · lumière d’origine"),
                    |v| format!("{name} · {:02} h {:02}", v.minute / 60, v.minute % 60)
                )
            })}</output>
            <fieldset disabled=disabled>
                <legend>"Style de la zone"</legend>
                <label><input type="checkbox" prop:checked=move || form.with(|f| f.use_palette)
                    on:change=move |e| change(form, |f| f.use_palette = event_target_checked(&e))/>
                    "Personnaliser les bâtiments"</label>
                <Show when=move || form.with(|f| f.use_palette)>
                    <label>"Nom de la palette"
                        <input maxlength="64" required prop:value=move || form.with(|f| f.name.clone())
                            on:input=move |e| change(form, |f| f.name = event_target_value(&e))/>
                    </label>
                    <SurfaceFields form=form lintel=false/>
                    <SurfaceFields form=form lintel=true/>
                </Show>
                <label><input type="checkbox" prop:checked=move || form.with(|f| f.use_atmosphere)
                    on:change=move |e| change(form, |f| f.use_atmosphere = event_target_checked(&e))/>
                    "Fixer l’heure et la lumière"</label>
                <Show when=move || form.with(|f| f.use_atmosphere)>
                    <AtmosphereFields form=form/>
                </Show>
                <button type="button" disabled=move || form.with(|f| !f.use_palette && !f.use_atmosphere)
                    on:click=move |_| prepare(false)>"Examiner le style"</button>
                <button type="button" disabled=move || accepted.with(|v| v.as_ref().is_none_or(|(_, _, look)| look.is_none()))
                    on:click=move |_| prepare(true)>"Rétablir le style d’origine"</button>
            </fieldset>
        </details>
    }
}
