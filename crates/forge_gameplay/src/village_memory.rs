//! Derived memory. Only the original accepted physical observation is persisted.
use crate::{
    FactAccess, FactionWitnessObservation, GameAction, GameReceipt, GameRequest, GameSession,
    GameplayError, MAX_VILLAGE_MEMORIES, MAX_VILLAGERS, TransferDirection, VillageDefinition,
    Villager,
};
use forge_core::{CommandId, EntityId, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VillageWitness {
    pub observer: EntityId,
    pub position: Vec3,
    pub actor_position: Vec3,
    pub container_position: Vec3,
}

impl Villager {
    #[must_use]
    pub fn sees_transfer(&self, observer: Vec3, actor: Vec3, container: Vec3) -> bool {
        [actor, container].into_iter().all(|target| {
            (observer.x - target.x).powi(2)
                + (observer.y - target.y).powi(2)
                + (observer.z - target.z).powi(2)
                <= f32::from(self.range_m).powi(2)
        })
    }
}

impl GameSession {
    pub(crate) fn snapshot_village_witnesses(
        &self,
        request: &GameRequest,
        observations: &[FactionWitnessObservation],
    ) -> Result<Vec<VillageWitness>, GameplayError> {
        let refused = || GameplayError::ActionRefused("invalid village observation".into());
        let village = self.document.village().ok_or_else(refused)?;
        let direction = village
            .observed_transfer(&request.action)
            .ok_or_else(refused)?;
        if observations.len() > MAX_VILLAGERS {
            return Err(refused());
        }
        let mut unique = BTreeSet::new();
        let mut accepted = Vec::new();
        let actor_position = self
            .state
            .actors
            .get(&request.actor)
            .ok_or_else(refused)?
            .position;
        let container_position = self
            .state
            .objects
            .get(&village.container)
            .ok_or_else(refused)?
            .position;
        for observation in observations {
            let observer = observation.observer;
            let profile = village.residents.get(&observer).ok_or_else(refused)?;
            let actor = self.state.actors.get(&observer).ok_or_else(refused)?;
            if observer == request.actor || !unique.insert(observer) {
                return Err(refused());
            }
            if actor.active
                && actor.vitality > 0
                && observation.line_of_sight
                && profile.access(direction) != FactAccess::Forbidden
                && profile.sees_transfer(actor.position, actor_position, container_position)
            {
                accepted.push(VillageWitness {
                    observer,
                    position: actor.position,
                    actor_position,
                    container_position,
                });
            }
        }
        accepted.sort_unstable_by_key(|w| w.observer);
        Ok(accepted)
    }

    pub(crate) fn validate_village_witnesses(&self) -> Result<(), GameplayError> {
        let invalid =
            || GameplayError::IncompatibleSave("invalid local observation of a transfer".into());
        for receipt in &self.state.receipts {
            let entries = &receipt.village_witnesses;
            let Some(first) = entries.first() else {
                continue;
            };
            let village = self.document.village().ok_or_else(invalid)?;
            let direction = village
                .observed_transfer(&receipt.request.action)
                .ok_or_else(invalid)?;
            if entries.len() > MAX_VILLAGERS
                || entries
                    .windows(2)
                    .any(|pair| pair[0].observer >= pair[1].observer)
                || receipt.simulation_time_ns.is_none()
                || !receipt.faction_witnesses.is_empty()
            {
                return Err(invalid());
            }
            for w in entries {
                let profile = village.residents.get(&w.observer).ok_or_else(invalid)?;
                if [w.position, w.actor_position, w.container_position]
                    .into_iter()
                    .any(|position| crate::validation::position(position).is_err())
                    || w.actor_position != first.actor_position
                    || w.container_position != first.container_position
                    || w.observer == receipt.request.actor
                    || profile.access(direction) == FactAccess::Forbidden
                    || !profile.sees_transfer(w.position, w.actor_position, w.container_position)
                {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }

    /// Author inspection only. Player dialogue uses the smaller disclosure projection.
    #[must_use]
    pub fn villager_memory(&self, observer: EntityId) -> Vec<VillageMemory> {
        let Some(village) = self.document.village() else {
            return Vec::new();
        };
        if !village.residents.contains_key(&observer) {
            return Vec::new();
        }
        let Some(now) = self.state.simulation.as_ref().map(|state| state.elapsed_ns) else {
            return Vec::new();
        };
        let Some(unit) = self
            .document
            .simulation
            .as_ref()
            .and_then(|sim| sim.clock.nanoseconds_per_minute())
        else {
            return Vec::new();
        };
        // Only this resident and their finite chain of sources can affect
        // their memory slots. A cycle terminates at the first repeated ID.
        let mut relevant = BTreeMap::new();
        let mut next = Some(observer);
        while let Some(id) = next {
            let Some(person) = village.residents.get(&id) else {
                break;
            };
            if relevant.insert(id, person).is_some() {
                break;
            }
            next = person.hears_from;
        }
        let mut timeline = Timeline::default();
        for receipt in self
            .state
            .receipts
            .iter()
            .filter(|r| !r.village_witnesses.is_empty())
        {
            let Some(occurred) = receipt.simulation_time_ns else {
                continue;
            };
            timeline.deliver(occurred.min(now));
            for (&id, profile) in &relevant {
                if let Some(memory) = village.memory_of(id, profile, receipt, now, unit) {
                    timeline.observe(id, memory);
                }
            }
        }
        timeline.deliver(now);
        timeline
            .known
            .remove(&observer)
            .into_iter()
            .flatten()
            .filter(|memory| now < memory.expires_ns)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageSource {
    Direct,
    Rumour { from: EntityId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VillageMemory {
    pub cause: CommandId,
    pub sequence: u64,
    pub subject: EntityId,
    pub direction: TransferDirection,
    pub quantity: u32,
    pub source: VillageSource,
    pub occurred_ns: u64,
    pub learned_ns: u64,
    pub expires_ns: u64,
    pub secret: bool,
}

impl VillageDefinition {
    fn memory_of(
        &self,
        observer: EntityId,
        profile: &Villager,
        receipt: &GameReceipt,
        now: u64,
        unit: u64,
    ) -> Option<VillageMemory> {
        let direction = self.observed_transfer(&receipt.request.action)?;
        let GameAction::TransferItem { quantity, .. } = receipt.request.action else {
            return None;
        };
        let occurred_ns = receipt.simulation_time_ns?;
        let access = profile.access(direction);
        let witnessed = |id| {
            receipt
                .village_witnesses
                .iter()
                .any(|entry| entry.observer == id)
        };
        let (source, learned_ns) = if witnessed(observer) && access != FactAccess::Forbidden {
            (VillageSource::Direct, occurred_ns)
        } else {
            // No transitive rumours, no copying from another actor's opinion.
            let from = profile.hears_from?;
            let witness = self.residents.get(&from)?;
            if access != FactAccess::Shared
                || witness.access(direction) != FactAccess::Shared
                || !witnessed(from)
                || profile.rumour_delay_minutes >= witness.remember_minutes
            {
                return None;
            }
            (
                VillageSource::Rumour { from },
                occurred_ns
                    .checked_add(unit.checked_mul(u64::from(profile.rumour_delay_minutes))?)?,
            )
        };
        let expires_ns =
            learned_ns.saturating_add(unit.saturating_mul(u64::from(profile.remember_minutes)));
        (learned_ns <= now).then_some(VillageMemory {
            cause: receipt.request.command_id,
            sequence: receipt.sequence,
            subject: receipt.request.actor,
            direction,
            quantity,
            source,
            occurred_ns,
            learned_ns,
            expires_ns,
            secret: access == FactAccess::Secret,
        })
    }
}

/// Reconstructed, never serialized. A resident may hear a report only if its
/// source could still recall the direct observation at the time of delivery.
/// Each listener has one source with at most `MAX_VILLAGE_MEMORIES` direct facts.
#[derive(Default)]
struct Timeline {
    known: BTreeMap<EntityId, VecDeque<VillageMemory>>,
    pending: BTreeMap<(u64, u64, EntityId), VillageMemory>,
}

impl Timeline {
    fn observe(&mut self, resident: EntityId, fact: VillageMemory) {
        if matches!(fact.source, VillageSource::Direct) {
            self.remember(resident, fact);
        } else {
            self.pending
                .insert((fact.learned_ns, fact.sequence, resident), fact);
        }
    }

    fn remember(&mut self, resident: EntityId, fact: VillageMemory) {
        let known = self.known.entry(resident).or_default();
        if known.len() == MAX_VILLAGE_MEMORIES
            && let Some(lost) = known.pop_front()
            && matches!(lost.source, VillageSource::Direct)
        {
            self.pending.retain(|_, waiting| {
                waiting.cause != lost.cause
                    || waiting.source != VillageSource::Rumour { from: resident }
            });
        }
        known.push_back(fact);
    }

    fn deliver(&mut self, deadline: u64) {
        while let Some(entry) = self.pending.first_entry() {
            if entry.key().0 > deadline {
                break;
            }
            let ((_, _, recipient), fact) = entry.remove_entry();
            let VillageSource::Rumour { from } = fact.source else {
                continue;
            };
            let still_known = self.known.get(&from).is_some_and(|known| {
                known.iter().any(|source| {
                    source.cause == fact.cause
                        && source.source == VillageSource::Direct
                        && !source.secret
                        && source.expires_ns > fact.learned_ns
                })
            });
            if still_known {
                self.remember(recipient, fact);
            }
        }
    }
}
