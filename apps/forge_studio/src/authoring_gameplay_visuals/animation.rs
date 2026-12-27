//! Reviewed clip association on an already pinned gameplay visual.
use super::{Edit, GameplayVisualBinding};
use forge_core::{CommandId, EntityId};
use forge_project::{
    authoring::{AuthoringRequest, AuthoringState},
    module_gameplay_visuals::GameplayAnimationProfile,
};
use leptos::prelude::*;

#[derive(Clone, Default)]
struct Draft {
    skin: String,
    idle: String,
    walk: String,
    run: String,
    turn: String,
    interact: String,
}

#[component]
pub(super) fn AnimationControls(
    state: RwSignal<Option<AuthoringState>>,
    selected: RwSignal<String>,
    current: Memo<Option<GameplayVisualBinding>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let draft = RwSignal::new(Draft::default());
    Effect::new(move |_| {
        let value = current.get().and_then(|binding| binding.animation);
        draft.set(value.map_or_else(Draft::default, |value| Draft {
            skin: value.skin_index.to_string(),
            idle: value.idle.unwrap_or_default(),
            walk: value.walk.unwrap_or_default(),
            run: value.run.unwrap_or_default(),
            turn: value.turn.unwrap_or_default(),
            interact: value.interact.unwrap_or_default(),
        }));
    });
    view! {
        <details><summary>"Animations du personnage"</summary>
            <p>"Indiquez le numéro du squelette et les noms exacts des animations du modèle. La compatibilité et le rendu restent à vérifier en jeu."</p>
            <label>"Squelette (numéro, à partir de 0)"<input type="number" min="0" max="255" prop:value=move || draft.get().skin on:input=move |event| draft.update(|d| d.skin=event_target_value(&event))/></label>
            <label>"Repos"<input maxlength="128" prop:value=move || draft.get().idle on:input=move |event| draft.update(|d| d.idle=event_target_value(&event))/></label>
            <label>"Marche"<input maxlength="128" prop:value=move || draft.get().walk on:input=move |event| draft.update(|d| d.walk=event_target_value(&event))/></label>
            <label>"Course"<input maxlength="128" prop:value=move || draft.get().run on:input=move |event| draft.update(|d| d.run=event_target_value(&event))/></label>
            <label>"Rotation"<input maxlength="128" prop:value=move || draft.get().turn on:input=move |event| draft.update(|d| d.turn=event_target_value(&event))/></label>
            <label>"Geste de porte"<input maxlength="128" prop:value=move || draft.get().interact on:input=move |event| draft.update(|d| d.interact=event_target_value(&event))/></label>
            <button type="button" on:click=move |_| send.run(prepare(state.get_untracked(), &selected.get_untracked(), Some(draft.get_untracked())))>"Examiner ces animations"</button>
            <button type="button" on:click=move |_| send.run(prepare(state.get_untracked(), &selected.get_untracked(), None))>"Examiner le retrait des animations"</button>
        </details>
    }
}

fn prepare(state: Option<AuthoringState>, entity: &str, draft: Option<Draft>) -> Edit {
    let state = state.ok_or("Ouvrir une zone.")?;
    if state.playtest_hash.is_some() {
        return Err("Revenir à l’édition avant de changer une animation.".into());
    }
    let head = state.zone_head.ok_or("Ouvrir une zone agrégée.")?;
    let entity = entity
        .parse::<EntityId>()
        .map_err(|_| "Choisir un personnage.")?;
    let mut bindings = head
        .corrections
        .gameplay_visuals
        .clone()
        .ok_or("Attribuer d’abord un modèle au personnage.")?;
    let binding = bindings
        .iter_mut()
        .find(|binding| binding.entity_id == entity)
        .ok_or("Attribuer d’abord un modèle au personnage.")?;
    binding.animation = draft
        .map(|draft| -> Result<_, String> {
            let clip = |value: String| if value.is_empty() { None } else { Some(value) };
            let profile = GameplayAnimationProfile {
                version: 1,
                skin_index: draft
                    .skin
                    .parse()
                    .map_err(|_| "Indiquer le numéro du squelette.")?,
                idle: clip(draft.idle),
                walk: clip(draft.walk),
                run: clip(draft.run),
                turn: clip(draft.turn),
                interact: clip(draft.interact),
            };
            profile.validate()?;
            Ok(profile)
        })
        .transpose()?;
    let key = serde_json::to_string(&(head.content_hash()?, entity, &binding.animation))
        .map_err(|error| error.to_string())?;
    let pins = bindings
        .iter()
        .map(|binding| binding.asset)
        .collect::<Vec<_>>();
    Ok(AuthoringRequest::PreviewZone {
        request: head.prepare_gameplay_visuals(
            Some(bindings),
            &pins,
            CommandId::deterministic(format!("gameplay-animation/{key}")),
        )?,
    })
}
