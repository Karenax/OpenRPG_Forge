//! Essai local et facultatif sur une copie de la zone. Aucun résultat n’est appliqué.
use super::{Form, State, document, id, optional};
use forge_core::{ContentHash, EntityId};
use forge_gameplay::{GameSession, StoryAdvice, VillageProposal, VillageSuggestion};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Pending {
    actor: EntityId,
    source: ContentHash,
    advice: StoryAdvice,
    visible: bool,
}

fn simulate(state: State, form: Form, visible: bool) -> Result<(GameSession, EntityId), String> {
    let source = document(state).ok_or("Choisissez une zone.")?;
    let actor = id(&form.selected.get_untracked())?;
    let doc = form.candidate(&source, false)?;
    let village = doc
        .village()
        .ok_or("Choisissez le coffre et la ressource.")?;
    let chest = doc
        .container_definition(village.container)
        .ok_or("Choisissez un coffre.")?;
    if chest.key.is_some() {
        return Err("Le coffre est verrouillé. L’essai commence sans clé.".into());
    }
    if !chest.initial_items.contains_key(&village.resource) {
        return Err("Ajoutez au coffre une unité de la ressource surveillée.".into());
    }
    let trial = doc.rehearse_village(actor, visible).map_err(
        |_| "Échange impossible. Vérifiez le stock, la capacité et les limites d’actions.",
    )?;
    Ok((trial, actor))
}

fn describe(game: &GameSession, actor: EntityId) -> String {
    if let Some(line) = game.village_reply(actor, None) {
        format!("Réponse après le second retrait · « {} »", line.text)
    } else if game.villager_memory(actor).is_empty() {
        "Aucun souvenir. Vérifiez la visibilité, la distance et les droits de l’habitant.".into()
    } else {
        "Les souvenirs de l’habitant sont privés. Il ne révèle rien.".into()
    }
}

#[component]
pub(super) fn Rehearsal(state: State, form: Form) -> impl IntoView {
    let quest = RwSignal::new(String::new());
    let comparison = RwSignal::new(String::from("local"));
    let visible = RwSignal::new(true);
    let response = RwSignal::new(String::new());
    let advice = RwSignal::new(None::<Pending>);
    let start = move || -> Result<String, String> {
        advice.set(None);
        let seen = visible.get_untracked();
        let (game, actor) = simulate(state, form, seen)?;
        let mut line = describe(&game, actor);
        let selected = comparison.get_untracked();
        if selected != "local" {
            if let Some(choice) = game.village_choices(actor).first() {
                let suggestion = if selected == "intent" {
                    VillageSuggestion::Intent(choice.intent)
                } else {
                    VillageSuggestion::Wording(&choice.text)
                };
                let response = game.village_reply(
                    actor,
                    Some(VillageProposal {
                        resident: actor,
                        sequence: game.state().sequence,
                        cause: choice.cause,
                        latency_ms: 0,
                        suggestion,
                    }),
                );
                if let Some(reply) = response {
                    line = format!("Simulation locale · réponse autorisée : « {} »", reply.text);
                }
            } else {
                line.push_str(" Aucune proposition autorisée. La réponse locale est conservée.");
            }
        }
        if let Some(key) = optional(quest)? {
            if let Some(hint) = game.story_advice(key) {
                advice.set(Some(Pending {
                    actor,
                    source: game.source_hash(),
                    advice: hint,
                    visible: seen,
                }));
                line.push_str(" Un conseil de narration est disponible.");
            } else {
                line.push_str(" Aucun conseil pour cette quête.");
            }
        }
        Ok(line)
    };
    let review = move |accept: bool| -> Result<String, String> {
        let old = advice.get_untracked().ok_or("Rejouez la scène.")?;
        advice.set(None);
        if !accept {
            return Ok("Conseil écarté. La quête reste inchangée.".into());
        }
        let (game, actor) = simulate(state, form, old.visible)?;
        if actor != old.actor
            || game.source_hash() != old.source
            || optional(quest)? != Some(old.advice.quest)
        {
            return Err("La scène a changé. Rejouez-la avant de lire le conseil.".into());
        }
        game.review_story_advice(old.advice, true)
            .map(String::from)
            .ok_or_else(|| "Ce conseil ne correspond plus à la scène. Rejouez-la.".into())
    };
    let reset = move || {
        advice.set(None);
        response.set(String::new());
    };
    Effect::new(move |_| {
        form.selected.track();
        state.track();
        reset();
    });
    view! {
        <details on:input=move |_|reset()>
            <summary>"Essayer une scène sans faire avancer la quête"</summary>
            <p>"Dans une copie, le joueur prend une unité du coffre, la rend et la reprend. Les habitants restent à leur place."</p>
            <label><input type="checkbox" prop:checked=move ||visible.get()
                on:change=move |e|visible.set(event_target_checked(&e))/>
                "L’habitant peut voir le coffre s’il est à portée"</label>
            <label>"Comparaison des réponses"
                <select prop:value=move ||comparison.get() on:change=move |e|comparison.set(event_target_value(&e))>
                    <option value="local">"Sans service"</option>
                    <option value="intent">"Choix autorisé · simulation locale"</option>
                    <option value="wording">"Formulation autorisée · simulation locale"</option>
                </select>
            </label>
            <label>"Quête laissée de côté"
                <select prop:value=move ||quest.get() on:change=move |e|quest.set(event_target_value(&e))>
                    <option value="">"Sans conseil de narration"</option>
                    {move ||document(state).into_iter().flat_map(|d|d.quests).map(|q| {
                        view!{<option value=q.id.to_string()>{q.name}</option>}
                    }).collect_view()}
                </select>
            </label>
            <button type="button" on:click=move |_|response.set(start().unwrap_or_else(|e|e))>"Jouer les trois échanges"</button>
            <p role="status">{move ||response.get()}</p>
            <Show when=move ||advice.get().is_some()>
                <button type="button" on:click=move |_|response.set(review(true).unwrap_or_else(|e|e))>"Lire le conseil"</button>
                <button type="button" on:click=move |_|response.set(review(false).unwrap_or_else(|e|e))>"Écarter le conseil"</button>
            </Show>
        </details>
    }
}
