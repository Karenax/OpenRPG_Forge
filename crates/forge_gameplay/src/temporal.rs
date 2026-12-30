//! Versioned simulation, ability and encounter definitions; no engine or UI handles.
use crate::{Condition, QuestConsumption};
use forge_core::{CommandId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_ABILITIES: usize = 128;
pub const MAX_TIMED_EFFECT_DEFINITIONS: usize = 128;
pub const MAX_ACTOR_ABILITIES: usize = 16;
pub const MAX_ACTIVE_EFFECTS: usize = 128;
pub const MAX_CALENDAR_EVENTS: usize = 64;
pub const MAX_ENCOUNTERS: usize = 64;
pub const MAX_ENCOUNTER_PARTICIPANTS: usize = 16;
pub const MAX_ENCOUNTER_ACTIVATIONS: usize = 128;
pub const MAX_RANKS: usize = 64;
pub const MAX_EXPERIENCE_REWARD: u32 = 1_000_000;
pub const MAX_EXPERIENCE_THRESHOLD: u32 = 1_000_000_000;
pub const MAX_SIMULATION_STEP_NS: u64 = 1_000_000_000;
pub const MAX_ABILITY_EFFECTS: usize = 8;
pub const MAX_ABILITY_ITEM_COSTS: usize = 8;
pub const MAX_EFFECT_EXCLUSIONS: usize = 8;
pub const MAX_EFFECT_DURATION_MS: u32 = 600_000;
pub const MAX_ABILITY_POINTS: u32 = 1_000_000;
pub const MAX_ABILITY_RANGE_M: f32 = 50.0;
pub const MAX_SIMULATION_EVENTS_PER_STEP: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationClockDefinition {
    pub start_day: u32,
    pub start_minute: u16,
    /// A minute of the authored calendar, measured in simulation milliseconds.
    pub milliseconds_per_minute: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarMoment {
    pub day: u64,
    pub hour: u8,
    pub minute: u8,
}

impl SimulationClockDefinition {
    #[must_use]
    pub fn nanoseconds_per_minute(&self) -> Option<u64> {
        (self.milliseconds_per_minute > 0)
            .then_some(u64::from(self.milliseconds_per_minute) * 1_000_000)
    }

    #[must_use]
    pub fn moment_at(&self, elapsed_ns: u64) -> Option<CalendarMoment> {
        let minutes = u64::from(self.start_day) * 1440
            + u64::from(self.start_minute)
            + elapsed_ns.checked_div(self.nanoseconds_per_minute()?)?;
        Some(CalendarMoment {
            day: minutes / 1440,
            hour: u8::try_from((minutes % 1440) / 60).ok()?,
            minute: u8::try_from(minutes % 60).ok()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityTarget {
    SelfOnly,
    AnyLivingActor,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AbilityEffect {
    Heal { points: u32 },
    Timed { effect: EntityId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityDefinition {
    pub id: EntityId,
    pub name: String,
    pub target: AbilityTarget,
    pub range_m: f32,
    pub condition: Condition,
    pub stamina_cost: u32,
    pub item_costs: Vec<QuestConsumption>,
    pub effects: Vec<AbilityEffect>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EffectStacking {
    Reject,
    Refresh,
    Stack { max_instances: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimedEffectDefinition {
    pub id: EntityId,
    pub name: String,
    pub duration_ms: u32,
    pub attack_protection_bonus: u32,
    pub stacking: EffectStacking,
    pub exclusive_with: Vec<EntityId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarEventDefinition {
    pub id: EntityId,
    pub name: String,
    /// Minutes elapsed since the authored starting date.
    pub first_minute: u32,
    pub repeat_every_minutes: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EncounterRearm {
    Once,
    AfterDefeat { cooldown_minutes: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterDefinition {
    pub id: EntityId,
    pub name: String,
    pub event: EntityId,
    pub participants: Vec<EntityId>,
    pub condition: Condition,
    pub rearm: EncounterRearm,
}

/// Cumulative experience totals for ranks after the initial rank 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionDefinition {
    /// Rank 2 at the first total, rank 3 at the second, and so on.
    pub thresholds: Vec<u32>,
}

impl ProgressionDefinition {
    /// Rank 1 starts at zero experience; later ranks depend only on this table.
    #[must_use]
    pub fn rank_for(&self, experience: u32) -> u32 {
        let reached = self
            .thresholds
            .iter()
            .take_while(|threshold| experience >= **threshold)
            .count();
        u32::try_from(reached).map_or(u32::MAX, |rank| rank + 1)
    }

    #[must_use]
    pub fn experience_for_rank(&self, rank: u32) -> Option<u32> {
        match rank {
            0 => None,
            1 => Some(0),
            rank => self
                .thresholds
                .get(usize::try_from(rank - 2).ok()?)
                .copied(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationDefinition {
    pub version: u32,
    pub clock: SimulationClockDefinition,
    pub abilities: Vec<AbilityDefinition>,
    pub effects: Vec<TimedEffectDefinition>,
    pub actor_abilities: BTreeMap<EntityId, Vec<EntityId>>,
    pub events: Vec<CalendarEventDefinition>,
    pub encounters: Vec<EncounterDefinition>,
    /// Optional reward keyed by encounter; an absent entry means no experience.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub encounter_experience: BTreeMap<EntityId, u32>,
    /// Optional derived rank table; disabling it preserves the authored identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progression: Option<ProgressionDefinition>,
    /// Optional party combat rules. Absent keeps every previous byte and hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party_combat: Option<crate::PartyCombatDefinition>,
    /// Optional common NPC envelope for this zone; absent preserves the legacy profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigation_profile: Option<NpcNavigationProfile>,
    /// Optional authored player-following behavior, keyed by an existing friendly actor.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub player_followers: BTreeMap<EntityId, PlayerFollowPolicy>,
    /// Optional player envelope. Absent preserves the historical game geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_body: Option<PlayerBodyProfile>,
    /// Local time and the accepted inventory journal drive all village projections.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub village: Option<crate::VillageDefinition>,
    /// Optional game-authored merchants and recipes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workshop: Option<crate::WorkshopCatalog>,
    /// Authored corpse container to actor association. Empty retains legacy containers.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub corpse_sources: BTreeMap<EntityId, EntityId>,
    /// Optional per-door gesture; empty preserves instant historic interactions.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub door_gestures: BTreeMap<EntityId, DoorGestureDefinition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoorGestureDefinition {
    pub version: u32,
    pub duration_ms: u32,
    pub contact_ms: u32,
}

/// A pending action is retained across save/reload; it has not changed the door.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoorGesturePlayback {
    pub actor: EntityId,
    pub door: EntityId,
    pub open: bool,
    pub cause: CommandId,
    pub started_at_ns: u64,
}

/// Radius of the native game player capsule, including older games.
pub const PLAYER_CAPSULE_RADIUS_M: f32 = 0.3;

/// Historical standing capsule of the native game, in metres.
pub const DEFAULT_PLAYER_STANDING_HEIGHT_M: f32 = 1.75;

impl crate::GameplayDocument {
    /// Effective player height, including the historic value for old documents.
    #[must_use]
    pub fn player_standing_height_m(&self) -> f32 {
        self.simulation
            .as_ref()
            .and_then(|s| s.player_body)
            .map_or(DEFAULT_PLAYER_STANDING_HEIGHT_M, |p| p.standing_height_m)
    }
}

/// Versioned following behavior for one authored friendly actor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerFollowPolicy {
    pub version: u32,
    pub stop_distance_m: f32,
}

/// Versioned player standing height in metres; the existing radius is retained.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerBodyProfile {
    pub version: u32,
    pub standing_height_m: f32,
}

/// Engine-neutral, versioned envelope shared by NPC collision and navigation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpcNavigationProfile {
    pub version: u32,
    pub radius_m: f32,
    pub height_m: f32,
    pub speed_mps: f32,
    pub step_m: f32,
    pub snap_m: f32,
    pub max_slope_radians: f32,
}

impl Default for SimulationDefinition {
    fn default() -> Self {
        Self {
            version: 1,
            clock: SimulationClockDefinition {
                start_day: 1,
                start_minute: 8 * 60,
                milliseconds_per_minute: 1000,
            },
            abilities: Vec::new(),
            effects: Vec::new(),
            actor_abilities: BTreeMap::new(),
            events: Vec::new(),
            encounters: Vec::new(),
            encounter_experience: BTreeMap::new(),
            progression: None,
            party_combat: None,
            navigation_profile: None,
            player_followers: BTreeMap::new(),
            player_body: None,
            village: None,
            workshop: None,
            corpse_sources: BTreeMap::new(),
            door_gestures: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveEffect {
    pub id: EntityId,
    pub effect: EntityId,
    pub target: EntityId,
    pub cause: CommandId,
    pub applied_at_ns: u64,
    pub expires_at_ns: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectEndReason {
    Expired,
    Cancelled,
    Refreshed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterActivation {
    pub encounter: EntityId,
    pub event: EntityId,
    pub cycle: u64,
    pub elapsed_ns: u64,
    pub scheduled_ns: u64,
    pub tick: u64,
    pub previous_vitality: BTreeMap<EntityId, u32>,
}

/// One settled encounter cycle. At most one award exists per encounter/cycle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceAward {
    pub encounter: EntityId,
    pub cycle: u64,
    /// Authored reward for this encounter; retained even when nobody was eligible.
    pub reward: u32,
    /// Eligible seats in authoritative order, credited once each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recipients: Vec<EntityId>,
    /// Positive amounts parallel to `recipients`; together they equal `reward`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<u32>,
}

impl ExperienceAward {
    #[must_use]
    pub fn credited(&self) -> u32 {
        self.shares
            .iter()
            .fold(0, |total, share| total.saturating_add(*share))
    }

    #[must_use]
    pub fn share_for(&self, actor: EntityId) -> u32 {
        self.recipients
            .iter()
            .position(|recipient| *recipient == actor)
            .and_then(|index| self.shares.get(index))
            .copied()
            .unwrap_or(0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationState {
    pub elapsed_ns: u64,
    pub effects: BTreeMap<EntityId, ActiveEffect>,
    pub activations: Vec<EncounterActivation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub awards: Vec<ExperienceAward>,
    /// Optional party combat bookkeeping, present exactly when the rules are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party_combat: Option<crate::PartyCombatState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door_gesture: Option<DoorGesturePlayback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workshop: Option<crate::WorkshopCampaignState>,
}

impl SimulationDefinition {
    #[must_use]
    pub fn ability(&self, id: EntityId) -> Option<&AbilityDefinition> {
        self.abilities.iter().find(|ability| ability.id == id)
    }

    #[must_use]
    pub fn effect(&self, id: EntityId) -> Option<&TimedEffectDefinition> {
        self.effects.iter().find(|effect| effect.id == id)
    }

    #[must_use]
    pub fn event(&self, id: EntityId) -> Option<&CalendarEventDefinition> {
        self.events.iter().find(|event| event.id == id)
    }

    #[must_use]
    pub fn encounter(&self, id: EntityId) -> Option<&EncounterDefinition> {
        self.encounters.iter().find(|encounter| encounter.id == id)
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    #[test]
    fn calendar_day_rollover_uses_integer_simulation_time() {
        let clock = SimulationClockDefinition {
            start_day: 7,
            start_minute: 1439,
            milliseconds_per_minute: 999,
        };
        assert_eq!(
            clock.moment_at(998_999_999),
            Some(CalendarMoment {
                day: 7,
                hour: 23,
                minute: 59
            })
        );
        assert_eq!(
            clock.moment_at(999_000_000),
            Some(CalendarMoment {
                day: 8,
                hour: 0,
                minute: 0
            })
        );
        assert_eq!(
            clock.moment_at(999_000_000 * 61),
            Some(CalendarMoment {
                day: 8,
                hour: 1,
                minute: 0
            })
        );
    }

    #[test]
    fn rank_one_starts_at_zero_and_later_ranks_follow_the_authored_totals() {
        let progression = ProgressionDefinition {
            thresholds: vec![10, 30, 60],
        };
        assert_eq!(progression.rank_for(0), 1);
        assert_eq!(progression.rank_for(9), 1);
        assert_eq!(progression.rank_for(10), 2);
        assert_eq!(progression.rank_for(29), 2);
        assert_eq!(progression.rank_for(30), 3);
        assert_eq!(progression.rank_for(60), 4);
        assert_eq!(progression.rank_for(u32::MAX), 4);
        assert_eq!(progression.experience_for_rank(1), Some(0));
        assert_eq!(progression.experience_for_rank(4), Some(60));
        assert_eq!(progression.experience_for_rank(5), None);
        assert_eq!(progression.experience_for_rank(0), None);
    }

    #[test]
    fn zero_calendar_scale_is_rejected_and_large_elapsed_time_does_not_overflow() {
        let mut clock = SimulationClockDefinition {
            start_day: u32::MAX,
            start_minute: 1439,
            milliseconds_per_minute: 1,
        };
        assert!(clock.moment_at(u64::MAX).is_some());
        clock.milliseconds_per_minute = 0;
        assert!(clock.nanoseconds_per_minute().is_none());
        assert!(clock.moment_at(1).is_none());
    }
}
