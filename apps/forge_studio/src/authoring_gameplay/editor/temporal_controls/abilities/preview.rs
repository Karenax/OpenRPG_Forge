//! Read-only ability trial on the authored initial state.
use super::{Fields, document, id, identity};
use forge_core::{CommandId, canonical_json_sha256};
use forge_gameplay::{
    ActionObservation, GameAction, GameRequest, GameSession, GameplayError, GameplayEvent,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

fn reason(error: &GameplayError) -> String {
    if matches!(error, GameplayError::ActionRefused(message) if message == "target out of range") {
        return "La cible est hors de portée.".into();
    }
    if let GameplayError::ActionRefused(message) = error {
        return match message.as_str() {
            "ability: actor has not acquired this ability" => {
                "Ce personnage n’a pas acquis la capacité."
            }
            "ability: this ability targets its user" => {
                "Cette capacité cible uniquement son utilisateur."
            }
            "ability: target is absent" | "ability: target must be present and living" => {
                "La cible doit être présente et vivante."
            }
            "ability: ability condition is not met" => {
                "La condition de la capacité n’est pas remplie."
            }
            "ability: insufficient stamina" => "Endurance insuffisante.",
            "ability: insufficient items" => "Objets requis insuffisants.",
            "ability: ability would have no effect" => {
                "La capacité n’aurait aucun effet sur cette cible."
            }
            _ => return error.to_string(),
        }
        .into();
    }
    error.to_string()
}

fn trial(
    fields: Fields,
    state: RwSignal<Option<AuthoringState>>,
    actor: &str,
    target: &str,
) -> Result<String, String> {
    let source = document(state).ok_or("Ouvrir une carte.")?;
    let selected = fields.selected.get_untracked();
    let create = selected.is_empty();
    let ability = identity(&source, "ability", &selected, create)?;
    let candidate = fields.candidate(&source, create)?;
    let simulation = candidate.simulation.as_ref().ok_or("Capacités absentes.")?;
    let definition = simulation.ability(ability).ok_or("Capacité absente.")?;
    let costs = definition
        .item_costs
        .iter()
        .map(|cost| {
            let name = candidate
                .item(cost.item)
                .map_or("Objet absent", |item| item.name.as_str());
            format!("{name} × {}", cost.quantity)
        })
        .collect::<Vec<_>>();
    let delay = simulation
        .party_combat
        .as_ref()
        .map_or(0, |rules| rules.cast_time_ms(ability));
    let details = format!(
        "Portée : {} m. Coût : {} points d’endurance, {}. Incantation : {delay} ms.",
        definition.range_m.to_string().replace('.', ","),
        definition.stamina_cost,
        if costs.is_empty() {
            "aucun objet".into()
        } else {
            costs.join(", ")
        }
    );
    let hash = canonical_json_sha256(&candidate).map_err(|error| error.to_string())?;
    let actor = id(actor)?;
    let target = id(target)?;
    let mut game = GameSession::new(candidate, hash).map_err(|error| reason(&error))?;
    let before = game
        .state()
        .actors
        .get(&actor)
        .ok_or("Personnage absent.")?
        .clone();
    let request = GameRequest {
        command_id: CommandId::deterministic(format!("ability-trial/{hash}/{actor}/{target}")),
        expected_sequence: 0,
        actor,
        action: GameAction::UseAbility { ability, target },
    };
    let receipt = game
        .execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                ..ActionObservation::default()
            },
        )
        .map_err(|error| format!("{details} {}", reason(&error)))?;
    if !receipt
        .events
        .iter()
        .any(|event| matches!(event, GameplayEvent::AbilityUsed { .. }))
    {
        return Ok(format!(
            "{details} Incantation commencée. Le coût sera engagé à son terme si les conditions restent satisfaites."
        ));
    }
    let after = game
        .state()
        .actors
        .get(&actor)
        .ok_or("Personnage absent.")?;
    let consumed = before
        .inventory
        .iter()
        .filter_map(|(item, quantity)| {
            let delta = quantity.saturating_sub(after.inventory.get(item).copied().unwrap_or(0));
            if delta == 0 {
                return None;
            }
            let name = game
                .document()
                .item(*item)
                .map_or("Objet absent", |entry| entry.name.as_str());
            Some(format!("{name} × {delta}"))
        })
        .collect::<Vec<_>>();
    Ok(format!(
        "{details} Capacité utilisée. Endurance dépensée {}. Objets consommés {}.",
        before.stamina.saturating_sub(after.stamina),
        if consumed.is_empty() {
            "aucun".into()
        } else {
            consumed.join(", ")
        }
    ))
}

#[component]
pub(super) fn AbilityTrial(
    fields: Fields,
    state: RwSignal<Option<AuthoringState>>,
) -> impl IntoView {
    let actor = RwSignal::new(String::new());
    let target = RwSignal::new(String::new());
    let result = RwSignal::new(None::<String>);
    Effect::new(move |_: Option<()>| {
        fields.track_trial_inputs();
        let _ = (actor.get(), target.get());
        state.with(|_| ());
        result.set(None);
    });
    view! {
        <h4>"Essai de la capacité"</h4>
        <p>"Vérifiez le brouillon sur l’état initial de la carte. La visibilité est supposée libre. La partie jouée reste inchangée."</p>
        <label>"Utilisateur de la capacité"<select prop:value=move ||actor.get() on:change=move |e|{actor.set(event_target_value(&e));result.set(None);}>
            <option value="">"Choisir un personnage"</option>
            {move ||document(state).map(|d|d.actors.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}
        </select></label>
        <label>"Cible de l’essai"<select prop:value=move ||target.get() on:change=move |e|{target.set(event_target_value(&e));result.set(None);}>
            <option value="">"Choisir une cible"</option>
            {move ||document(state).map(|d|d.actors.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}
        </select></label>
        <button type="button" disabled=move ||actor.get().is_empty()||target.get().is_empty() on:click=move |_| {
            result.set(Some(trial(fields,state,&actor.get_untracked(),&target.get_untracked()).unwrap_or_else(|error|error)));
        }>"Vérifier sur une partie temporaire"</button>
        <p role="status">{move ||result.get()}</p>
    }
}
