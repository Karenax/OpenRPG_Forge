//! Author-owned, finite policies. Private receipts never become global narrative variables.
use crate::{ActorRole, GameAction, GameplayDocument, GameplayError, TransferDirection};
use forge_core::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_VILLAGERS: usize = 16;
pub const MAX_VILLAGE_MEMORIES: usize = 8;
pub const MAX_VILLAGE_MINUTES: u16 = 7 * 1440;
pub const VILLAGE_CLOSING_HOUR: u8 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VillageGoal {
    Observe,
    Guard,
    Mediate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactAccess {
    Forbidden,
    /// Personal recollection only. Excluded from speech and rumours.
    Secret,
    /// May speak only from a direct observation.
    Witness,
    /// May also relay to an explicitly linked listener after the authored delay.
    Shared,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VillageWork {
    pub occupation: String,
    pub hour: u8,
    pub initial: u16,
    pub quest_reserve: u16,
    pub produce: u16,
    pub need: u16,
    pub deliver: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customer: Option<EntityId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Villager {
    pub goal: VillageGoal,
    pub taking: FactAccess,
    pub returning: FactAccess,
    pub range_m: u16,
    pub remember_minutes: u16,
    pub rumour_delay_minutes: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hears_from: Option<EntityId>,
    /// An author's protected response to an observed withdrawal. Suggestions cannot replace it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<VillageWork>,
}

impl Default for Villager {
    fn default() -> Self {
        Self {
            goal: VillageGoal::Observe,
            taking: FactAccess::Witness,
            returning: FactAccess::Witness,
            range_m: 8,
            remember_minutes: 1440,
            rumour_delay_minutes: 30,
            hears_from: None,
            protected_line: None,
            work: None,
        }
    }
}

impl Villager {
    #[must_use]
    pub fn access(&self, direction: TransferDirection) -> FactAccess {
        match direction {
            TransferDirection::Take => self.taking,
            TransferDirection::Put => self.returning,
        }
    }

    fn validate(&self, actor: EntityId, village: &VillageDefinition) -> Result<(), GameplayError> {
        let linked = |id| id != actor && village.residents.contains_key(&id);
        if !(1..=50).contains(&self.range_m)
            || !(1..=MAX_VILLAGE_MINUTES).contains(&self.remember_minutes)
            || !(1..=MAX_VILLAGE_MINUTES).contains(&self.rumour_delay_minutes)
            || self.hears_from.is_some_and(|id| !linked(id))
            || self
                .protected_line
                .as_deref()
                .is_some_and(|text| !valid_text(text, 240))
        {
            return Err(invalid(
                "invalid resident perception, source, memory or protected reply",
            ));
        }
        if let Some(job) = &self.work
            && (!valid_text(&job.occupation, 64)
                || job.hour >= VILLAGE_CLOSING_HOUR
                || job.quest_reserve > job.initial
                || job.deliver > job.produce
                || (job.deliver > 0) != job.customer.is_some()
                || job.customer.is_some_and(|id| {
                    !linked(id)
                        || village
                            .residents
                            .get(&id)
                            .is_none_or(|resident| resident.work.is_none())
                }))
        {
            return Err(invalid("invalid work, quest reserve or delivery agreement"));
        }
        Ok(())
    }
}

fn valid_text(value: &str, max_bytes: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control)
}

fn invalid(reason: &str) -> GameplayError {
    GameplayError::InvalidDocument(format!("village: {reason}"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VillageDefinition {
    pub version: u32,
    pub seed: u32,
    pub container: EntityId,
    pub resource: EntityId,
    pub residents: BTreeMap<EntityId, Villager>,
}

impl VillageDefinition {
    pub(crate) fn validate(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        let Some(container) = document.container_definition(self.container) else {
            return Err(invalid("the watched object must be a container"));
        };
        if self.version != 1
            || self.residents.is_empty()
            || self.residents.len() > MAX_VILLAGERS
            || document.item(self.resource).is_none()
            || !container.accepts(self.resource)
        {
            return Err(invalid("unsupported version, resident count or resource"));
        }
        for (&actor, profile) in &self.residents {
            if document
                .actor(actor)
                .is_none_or(|a| a.role != ActorRole::Friendly)
                || !document.actor_initially_present(actor)
            {
                return Err(invalid(
                    "a resident must be a friendly actor present at the start",
                ));
            }
            profile.validate(actor, self)?;
        }
        Ok(())
    }

    #[must_use]
    pub fn observed_transfer(&self, action: &GameAction) -> Option<TransferDirection> {
        match *action {
            GameAction::TransferItem {
                object,
                item,
                direction,
                ..
            } if object == self.container && item == self.resource => Some(direction),
            _ => None,
        }
    }
}

impl GameplayDocument {
    #[must_use]
    pub fn village(&self) -> Option<&VillageDefinition> {
        self.simulation.as_ref()?.village.as_ref()
    }

    pub fn with_village(&self, village: Option<VillageDefinition>) -> Result<Self, GameplayError> {
        let mut simulation = self.simulation.clone().unwrap_or_default();
        simulation.village = village;
        self.with_simulation_definition(Some(simulation))
    }
}
