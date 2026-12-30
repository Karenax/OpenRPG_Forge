//! At most sixteen nearby candidates receive physical line-of-sight queries.
use super::{GameplayRuntime, RapierContext, engine, visible};
use bevy::prelude::Entity;
use forge_core::EntityId;
use forge_gameplay::{FactionWitnessObservation, GameAction, GameRequest, MAX_FACTION_WITNESSES};

pub(in crate::gameplay) fn collect(
    runtime: &GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    request: &GameRequest,
) -> Vec<FactionWitnessObservation> {
    if let Some(village) = runtime.session.document().village()
        && let Some(direction) = village.observed_transfer(&request.action)
    {
        return observe_transfer(runtime, context, player_entity, request, village, direction);
    }
    let GameAction::Attack { target } = request.action else {
        return Vec::new();
    };
    let document = runtime.session.document();
    let Some(definitions) = &document.factions else {
        return Vec::new();
    };
    let state = runtime.session.state();
    let (Some(aggressor), Some(victim), Some(victim_faction)) = (
        state.actors.get(&request.actor),
        state.actors.get(&target),
        definitions.memberships.get(&target),
    ) else {
        return Vec::new();
    };
    let entity = |id: EntityId| {
        if id == document.player {
            Some(player_entity)
        } else {
            runtime.entities.get(&id).copied()
        }
    };
    let mut candidates: Vec<_> = definitions
        .memberships
        .keys()
        .filter_map(|id| {
            if *id == request.actor {
                return None;
            }
            let observer = state.actors.get(id)?;
            let faction = definitions.actor_faction(*id)?;
            let origin = engine(observer.position);
            let distance = origin.distance_squared(engine(aggressor.position));
            if !observer.active
                || observer.vitality == 0
                || !faction.protects_factions.contains(victim_faction)
                || !faction.positions_in_perception_range(
                    observer.position,
                    aggressor.position,
                    victim.position,
                )
            {
                return None;
            }
            Some((*id, origin, distance, entity(*id)?))
        })
        .collect();
    // Stable distance/identity ordering bounds raycasts independently of scene population.
    candidates.sort_unstable_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
    candidates
        .into_iter()
        .take(MAX_FACTION_WITNESSES)
        .map(|(observer, origin, _, exclude)| FactionWitnessObservation {
            observer,
            line_of_sight: visible(
                context,
                origin,
                engine(aggressor.position),
                exclude,
                entity(request.actor),
            ) && visible(
                context,
                origin,
                engine(victim.position),
                exclude,
                entity(target),
            ),
        })
        .collect()
}

fn observe_transfer(
    runtime: &GameplayRuntime,
    context: &RapierContext,
    player_entity: Entity,
    request: &GameRequest,
    village: &forge_gameplay::VillageDefinition,
    direction: forge_gameplay::TransferDirection,
) -> Vec<FactionWitnessObservation> {
    let state = runtime.session.state();
    let (Some(actor), Some(container)) = (
        state.actors.get(&request.actor),
        state.objects.get(&village.container),
    ) else {
        return Vec::new();
    };
    let actor_entity = if request.actor == runtime.session.document().player {
        Some(player_entity)
    } else {
        runtime.entities.get(&request.actor).copied()
    };
    village
        .residents
        .iter()
        .filter_map(|(&observer, profile)| {
            let resident = state.actors.get(&observer)?;
            let exclude = *runtime.entities.get(&observer)?;
            if !resident.active
                || resident.vitality == 0
                || profile.access(direction) == forge_gameplay::FactAccess::Forbidden
                || !profile.sees_transfer(resident.position, actor.position, container.position)
            {
                return None;
            }
            let origin = engine(resident.position);
            Some(FactionWitnessObservation {
                observer,
                line_of_sight: visible(
                    context,
                    origin,
                    engine(actor.position),
                    exclude,
                    actor_entity,
                ) && visible(
                    context,
                    origin,
                    engine(container.position),
                    exclude,
                    runtime.entities.get(&village.container).copied(),
                ),
            })
        })
        .collect()
}
