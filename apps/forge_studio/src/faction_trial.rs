use forge_core::{CommandId, EntityId, canonical_json_sha256};
use forge_gameplay::{
    ActionObservation, FactionWitnessObservation, GameAction, GameRequest, GameSession,
    GameplayDocument, GameplayError,
};

pub(crate) fn trial(
    source: GameplayDocument,
    target: EntityId,
    observer: EntityId,
    visible: bool,
) -> Result<String, String> {
    if source.factions.is_none() {
        return Err("Créer une faction et y rattacher la cible et le témoin.".into());
    }
    let player = source.player;
    if target == player || observer == player || target == observer {
        return Err("Choisir deux personnages distincts du joueur.".into());
    }
    let actor_name = |id| {
        source
            .actor(id)
            .map(|actor| actor.name.clone())
            .ok_or("Personnage absent de la carte.")
    };
    let (player_name, target_name, observer_name) = (
        actor_name(player)?,
        actor_name(target)?,
        actor_name(observer)?,
    );
    let hash = canonical_json_sha256(&source).map_err(|_| "Impossible de lire la carte.")?;
    let mut game =
        GameSession::new(source, hash).map_err(|_| "Vérifier la configuration de la carte.")?;
    let choices = |game: &GameSession| match game.dialogue_view(player, observer) {
        Ok(view) if view.choices.is_empty() => "aucun choix proposé".to_owned(),
        Ok(view) => view
            .choices
            .into_iter()
            .map(|choice| choice.text)
            .collect::<Vec<_>>()
            .join(" / "),
        Err(_) => "dialogue indisponible".to_owned(),
    };
    let before = choices(&game);
    let initial_tick = game.state().tick;
    let receipt = game
        .execute_with_witnesses(
            &GameRequest {
                command_id: CommandId::deterministic(format!(
                    "faction/preview/{hash}/{target}/{observer}/{visible}"
                )),
                expected_sequence: game.state().sequence,
                actor: player,
                action: GameAction::Attack { target },
            },
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: true,
                water_contact: false,
            },
            &[FactionWitnessObservation {
                observer,
                line_of_sight: visible,
            }],
        )
        .map_err(|error| match error {
            GameplayError::ActionRefused(reason) if reason == "target out of range" => {
                "La cible est hors de portée du joueur."
            }
            GameplayError::ActionRefused(reason) if reason == "insufficient stamina" => {
                "Le joueur manque d’endurance."
            }
            GameplayError::ActionRefused(reason) if reason == "target cannot be attacked" => {
                "La cible est absente ou déjà vaincue."
            }
            _ => "Attaque refusée. Vérifier les règles de combat et la position des personnages.",
        })?;
    if receipt.tick != initial_tick || game.state().tick != initial_tick {
        return Err("Le temps a avancé pendant l’essai. Relancer la simulation.".into());
    }
    let after = choices(&game);
    let reaction = match game.faction_reaction_explanations().next() {
        Some((action, change, witness))
            if witness.observer == observer && change.subject == player =>
        {
            format!(
                "Action {}. {} a vu l’attaque de {} contre {}. Son opinion du joueur passe de {} à {}.",
                action.sequence,
                observer_name,
                player_name,
                target_name,
                change.previous,
                change.current
            )
        }
        _ if receipt.faction_witnesses.is_empty() => {
            "Aucun témoin retenu. Vérifier la visibilité, la portée et les factions protégées."
                .into()
        }
        _ => "Attaque observée. L’opinion du témoin reste stable.".into(),
    };
    Ok(format!(
        "Choix de {observer_name} avant l’attaque — {before}. {reaction} Choix après l’attaque — {after}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{AreaId, ModuleId};
    use serde_json::json;

    #[test]
    fn trial_replays_only_seen_assaults() {
        let id = |name| EntityId::deterministic(format!("trial/{name}"));
        let actors = ["player", "target", "observer"].map(|name| {
            json!({
                "id":id(name),"name":name,"role":if name=="player" {"player"} else {"friendly"},
                "position":{"x":0.0,"y":0.85,"z":0.0},"max_vitality":100,"protection":0,
                "inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false
            })
        });
        let source: GameplayDocument = serde_json::from_value(json!({
            "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("trial"),"area_id":AreaId::deterministic("trial"),
            "profile":{"id":"trial.minimal","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
                "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
            "player":id("player"),"actors":actors,"items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
        })).unwrap();
        let source = source
            .with_factions_definition(Some(forge_gameplay::FactionsDefinition {
                pursuit: std::collections::BTreeMap::new(),
                version: 1,
                factions: vec![forge_gameplay::FactionDefinition {
                    id: id("group"),
                    name: "Gardes".into(),
                    perception_range_m: 10.0,
                    protects_factions: vec![id("group")],
                    assault_delta: -30,
                }],
                memberships: [(id("observer"), id("group")), (id("target"), id("group"))].into(),
                relations: vec![],
            }))
            .unwrap();
        let run = |visible| trial(source.clone(), id("target"), id("observer"), visible).unwrap();
        let seen = run(true);
        assert!(seen.contains("passe de 0 à -30"), "{seen}");
        assert_eq!(seen, run(true));
        assert!(run(false).contains("Aucun témoin retenu"));
        assert!(trial(source.clone(), id("target"), id("target"), true).is_err());
        let mut distant = source;
        distant
            .actors
            .iter_mut()
            .find(|actor| actor.id == id("target"))
            .unwrap()
            .position
            .x = 5.0;
        assert_eq!(
            trial(distant, id("target"), id("observer"), true).unwrap_err(),
            "La cible est hors de portée du joueur."
        );
    }
}
