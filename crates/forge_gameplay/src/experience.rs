//! Encounter experience sharing and campaign progression handover.
use crate::{ActorRole, GameSession, GameState, GameplayError, GameplayEvent};
use forge_core::{AreaId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Runtime-observed players of one zone, in the authoritative seat order.
/// The runtime supplies presence only; prices and rewards stay authored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncounterPresence {
    seats: Vec<EntityId>,
}

impl EncounterPresence {
    #[must_use]
    pub fn from_seats(seats: Vec<EntityId>) -> Self {
        Self { seats }
    }

    /// Solo sessions start with exactly the authored player.
    #[must_use]
    pub fn authored(document: &crate::GameplayDocument) -> Self {
        document
            .actor(document.player)
            .filter(|actor| actor.role == ActorRole::Player)
            .map_or_else(Self::default, |actor| Self::from_seats(vec![actor.id]))
    }

    #[must_use]
    pub fn seats(&self) -> &[EntityId] {
        &self.seats
    }
}

/// Equal shares with the remainder assigned to the first seats in order.
pub(crate) fn share_experience(reward: u32, seat_count: usize) -> Vec<u32> {
    let Ok(count) = u32::try_from(seat_count) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let base = reward / count;
    let remainder = reward % count;
    (0..count)
        .map(|index| base + u32::from(index < remainder))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignProgressionTransfer {
    pub sequence: u64,
    pub origin: AreaId,
    pub destination: AreaId,
    pub departing_actor: EntityId,
    pub arriving_actor: EntityId,
    pub experience: u32,
}

impl GameSession {
    /// Replace the runtime-observed presence on join, leave, reconnect or passage.
    /// Never call this on a fixed tick: a disconnect after an award keeps its gain.
    pub fn declare_zone_presence(
        &mut self,
        presence: EncounterPresence,
    ) -> Result<(), GameplayError> {
        let mut seats = BTreeSet::new();
        for seat in presence.seats() {
            if !seats.insert(*seat) {
                return Err(GameplayError::ActionRefused(
                    "zone presence repeats a seat".into(),
                ));
            }
            if self
                .document
                .actor(*seat)
                .is_none_or(|actor| actor.role != ActorRole::Player)
            {
                return Err(GameplayError::MissingReference(seat.to_string()));
            }
        }
        self.zone_presence = presence;
        Ok(())
    }

    #[must_use]
    pub fn zone_presence(&self) -> &EncounterPresence {
        &self.zone_presence
    }

    #[must_use]
    pub fn actor_experience(&self, actor: EntityId) -> Option<u32> {
        self.state.actors.get(&actor).map(|state| state.experience)
    }

    /// Rank is derived from experience; it never alters damage or another rule.
    #[must_use]
    pub fn actor_rank(&self, actor: EntityId) -> Option<u32> {
        let experience = self.actor_experience(actor)?;
        Some(
            self.document
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.progression.as_ref())
                .map_or(1, |progression| progression.rank_for(experience)),
        )
    }

    /// Settle every activated cycle whose last participant is defeated.
    pub(crate) fn settle_encounter_experience(
        &self,
        state: &mut GameState,
        events: &mut Vec<GameplayEvent>,
    ) -> Result<(), GameplayError> {
        let Some(definitions) = &self.document.simulation else {
            return Ok(());
        };
        let (activations, mut seen) = {
            let Some(simulation) = state.simulation.as_ref() else {
                return Ok(());
            };
            (
                simulation.activations.clone(),
                simulation
                    .awards
                    .iter()
                    .map(|award| (award.encounter, award.cycle))
                    .collect::<BTreeSet<_>>(),
            )
        };
        let mut awards = Vec::new();
        for activation in activations {
            if !seen.insert((activation.encounter, activation.cycle)) {
                continue;
            }
            let encounter = definitions
                .encounter(activation.encounter)
                .ok_or_else(|| GameplayError::MissingReference(activation.encounter.to_string()))?;
            let reward = definitions
                .encounter_experience
                .get(&activation.encounter)
                .copied()
                .unwrap_or(0);
            if reward == 0 {
                continue;
            }
            if !encounter.participants.iter().all(|participant| {
                state
                    .actors
                    .get(participant)
                    .is_some_and(|actor| actor.vitality == 0)
            }) {
                continue;
            }
            let eligible: Vec<_> =
                self.zone_presence
                    .seats
                    .iter()
                    .copied()
                    .filter(|actor| {
                        self.document
                            .actor(*actor)
                            .is_some_and(|definition| definition.role == ActorRole::Player)
                            && state.actors.get(actor).is_some_and(|definition| {
                                definition.active && definition.vitality > 0
                            })
                    })
                    .collect();
            let split = share_experience(reward, eligible.len());
            let (recipients, shares): (Vec<_>, Vec<_>) = eligible
                .into_iter()
                .zip(split)
                .filter(|(_, share)| *share > 0)
                .unzip();
            for (recipient, share) in recipients.iter().zip(&shares) {
                let actor = state
                    .actors
                    .get_mut(recipient)
                    .ok_or_else(|| GameplayError::MissingReference(recipient.to_string()))?;
                actor.experience = actor.experience.checked_add(*share).ok_or_else(|| {
                    GameplayError::ActionRefused("experience total overflow".into())
                })?;
            }
            awards.push(crate::ExperienceAward {
                encounter: activation.encounter,
                cycle: activation.cycle,
                reward,
                recipients,
                shares,
            });
        }
        if awards.is_empty() {
            return Ok(());
        }
        state
            .simulation
            .as_mut()
            .ok_or_else(|| GameplayError::ActionRefused("simulation state is absent".into()))?
            .awards
            .extend(awards.iter().cloned());
        events.extend(
            awards
                .into_iter()
                .map(|award| GameplayEvent::ExperienceAwarded { award }),
        );
        Ok(())
    }

    #[must_use]
    pub fn campaign_progression_transfers(
        &self,
    ) -> impl DoubleEndedIterator<Item = &CampaignProgressionTransfer> {
        self.state.progression_transfers.iter()
    }

    /// The residence zone owns the total. Moving it resets the origin so a
    /// later return cannot double the same experience. A passage without any
    /// gained experience stays a no-op even when neither zone has simulation
    /// rules, and a gained total still transfers to a zone without them.
    pub fn carry_campaign_progression_to(
        &mut self,
        destination: &mut Self,
        departing_actor: EntityId,
        arriving_actor: EntityId,
        sequence: u64,
    ) -> Result<Option<CampaignProgressionTransfer>, GameplayError> {
        if self.document.module_id != destination.document.module_id
            || self.document.area_id == destination.document.area_id
            || sequence == 0
            || self
                .document
                .actor(departing_actor)
                .is_none_or(|actor| actor.role != ActorRole::Player)
            || destination
                .document
                .actor(arriving_actor)
                .is_none_or(|actor| actor.role != ActorRole::Player)
            || self
                .campaign_progression_transfers()
                .next_back()
                .is_some_and(|prior| prior.sequence >= sequence)
            || destination
                .campaign_progression_transfers()
                .next_back()
                .is_some_and(|prior| prior.sequence >= sequence)
        {
            return Err(GameplayError::ActionRefused(
                "invalid campaign progression route or sequence".into(),
            ));
        }
        let experience = self
            .state
            .actors
            .get(&departing_actor)
            .ok_or_else(|| GameplayError::MissingReference(departing_actor.to_string()))?
            .experience;
        if experience == 0 {
            return Ok(None);
        }
        let arriving_experience = destination
            .actor_experience(arriving_actor)
            .ok_or_else(|| GameplayError::MissingReference(arriving_actor.to_string()))?;
        if arriving_experience != 0 {
            return Err(GameplayError::ActionRefused(
                "destination already owns this player's experience".into(),
            ));
        }
        let transfer = CampaignProgressionTransfer {
            sequence,
            origin: self.document.area_id,
            destination: destination.document.area_id,
            departing_actor,
            arriving_actor,
            experience,
        };
        self.state
            .actors
            .get_mut(&departing_actor)
            .ok_or_else(|| GameplayError::MissingReference(departing_actor.to_string()))?
            .experience = 0;
        destination
            .state
            .actors
            .get_mut(&arriving_actor)
            .ok_or_else(|| GameplayError::MissingReference(arriving_actor.to_string()))?
            .experience = experience;
        for session in [self, destination] {
            session.state.progression_transfers.push(transfer.clone());
        }
        Ok(Some(transfer))
    }
}
