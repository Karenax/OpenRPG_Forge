//! RPG-23 common-domain party combat rules.
//!
//! The authored rule is optional and disabled by default: without
//! [`PartyCombatDefinition`] and [`PartyCombatState`], documents, canonical
//! hashes and saves keep their previous bytes. No client computes a
//! consequence; every entry point below is called by the authoritative
//! transaction with an explicit simulation time.
//!
//! Integration surface, owned by the shared transaction (not this module):
//!
//! - `SimulationDefinition::party_combat` carries the optional authored rules;
//! - `SimulationState::party_combat` carries their optional bookkeeping;
//! - `validation.rs`, `save.rs`, `actions.rs` and the physics/action transaction
//!   call [`PartyCombatDefinition::validate`], [`PartyCombatState::validate`]
//!   and the methods below through [`GameplayEvent::PartyCombat`].
//!
//! Authority rules: threat only comes from confirmed effective damage dealt to
//! an enemy by a player; counters only go from an enemy to the attacker; no
//! randomness, no `PvP`, no duplicated item or reward.

use crate::{
    AbilityDefinition, ActorRole, GameAction, GameRequest, GameSession, GameState,
    GameplayDocument, GameplayError, GameplayEvent,
};
use forge_core::{CommandId, EntityId, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const PARTY_COMBAT_VERSION: u32 = 1;
pub const MAX_THREAT_PER_ATTACKER: u64 = 1_000_000_000;
pub const MAX_COUNTER_INTERVAL: u32 = 100;
pub const MAX_CAST_TIME_MS: u32 = 600_000;
pub const MAX_PENDING_CASTS: usize = crate::MAX_COOPERATIVE_PLAYERS;

/// Authored recovery rates and the maximum vitality of an untreated serious
/// wound. Time itself is advanced by the ordinary simulation, not by this
/// calculation, so calendar events and interruptions remain authoritative.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampRecoveryPolicy {
    pub version: u32,
    pub vitality_per_hour: u32,
    pub untreated_serious_wound_cap_percent: u8,
    /// Vitality at or below this percentage is considered a serious wound.
    pub serious_wound_below_percent: u8,
    pub danger_radius_m: u16,
    /// Minutes per guard turn; zero disables watch rotation.
    pub guard_turn_minutes: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampRecoveryPreview {
    pub elapsed_minutes: u32,
    pub before: u32,
    pub after: u32,
    pub interrupted: bool,
}

fn camp_rest_minutes(total: u32, turn_minutes: u16, guards: &[EntityId], member: EntityId) -> u32 {
    if turn_minutes == 0 || guards.is_empty() {
        return total;
    }
    let Some(index) = guards.iter().position(|guard| *guard == member) else {
        return total;
    };
    let turn = u32::from(turn_minutes);
    let slots = total / turn;
    let count = guards.len() as u32;
    let index = index as u32;
    let full_turns = slots / count + u32::from(index < slots % count);
    let partial = if slots % count == index {
        total % turn
    } else {
        0
    };
    total.saturating_sub(full_turns.saturating_mul(turn).saturating_add(partial))
}

impl CampRecoveryPolicy {
    /// Computes a bounded recovery from actual elapsed time. A cap cannot
    /// reduce existing vitality, and no rest can revive a defeated actor.
    pub fn preview(
        self,
        vitality: u32,
        maximum: u32,
        requested_minutes: u32,
        elapsed_minutes: u32,
        serious_wound: bool,
        treated: bool,
    ) -> Result<CampRecoveryPreview, GameplayError> {
        if self.version != 1
            || self.untreated_serious_wound_cap_percent > 100
            || self.serious_wound_below_percent > 100
            || self.danger_radius_m == 0
            || self.danger_radius_m > 100
            || self.guard_turn_minutes > 1440
            || maximum == 0
            || vitality > maximum
            || requested_minutes == 0
            || elapsed_minutes > requested_minutes
            || requested_minutes > 7 * 24 * 60
            || self.vitality_per_hour > crate::MAX_ABILITY_POINTS
        {
            return Err(refused("invalid camp recovery parameters"));
        }
        let cap = if serious_wound && !treated {
            (u64::from(maximum) * u64::from(self.untreated_serious_wound_cap_percent) / 100) as u32
        } else {
            maximum
        };
        let recovery = u64::from(self.vitality_per_hour) * u64::from(elapsed_minutes) / 60;
        let after = if vitality == 0 {
            0
        } else {
            u64::from(vitality)
                .saturating_add(recovery)
                .min(u64::from(cap.max(vitality))) as u32
        };
        Ok(CampRecoveryPreview {
            elapsed_minutes,
            before: vitality,
            after,
            interrupted: elapsed_minutes < requested_minutes,
        })
    }
}

/// Saved rescue state uses an absolute simulation deadline, so loading or
/// reconnecting cannot restart the rescue interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub enum RescuePhase {
    Downed { deadline_ns: u64 },
    Stabilized,
    Dead,
    Recovered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescueRecord {
    pub version: u32,
    pub actor: EntityId,
    pub phase: RescuePhase,
}

impl RescueRecord {
    pub fn downed(
        actor: EntityId,
        now_ns: u64,
        rescue_duration_ns: u64,
    ) -> Result<Self, GameplayError> {
        if rescue_duration_ns == 0 {
            return Err(refused("rescue duration must be positive"));
        }
        let deadline_ns = now_ns
            .checked_add(rescue_duration_ns)
            .ok_or_else(|| refused("rescue deadline overflow"))?;
        Ok(Self {
            version: 1,
            actor,
            phase: RescuePhase::Downed { deadline_ns },
        })
    }

    /// Settle the deadline before handling an aid request at the same instant.
    pub fn observe_time(&mut self, now_ns: u64) {
        if matches!(self.phase, RescuePhase::Downed { deadline_ns } if now_ns >= deadline_ns) {
            self.phase = RescuePhase::Dead;
        }
    }

    pub fn stabilize(&mut self, now_ns: u64) -> Result<(), GameplayError> {
        self.observe_time(now_ns);
        if !matches!(self.phase, RescuePhase::Downed { .. }) {
            return Err(refused("actor cannot be stabilized"));
        }
        self.phase = RescuePhase::Stabilized;
        Ok(())
    }

    pub fn raise(&mut self) -> Result<(), GameplayError> {
        if self.phase != RescuePhase::Stabilized {
            return Err(refused("actor must be stabilized before being raised"));
        }
        self.phase = RescuePhase::Recovered;
        Ok(())
    }
}

/// A companion's controller is explicit and distinct from the companion's
/// identity. The surrounding authoritative transaction supplies the issuer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TacticalOrder {
    Follow,
    Hold,
    Attack { target: EntityId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TacticalAssignment {
    pub version: u32,
    pub companion: EntityId,
    pub controller: EntityId,
    pub default_order: TacticalOrder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary_order: Option<TacticalOrder>,
}

impl TacticalAssignment {
    pub fn set_order(
        &mut self,
        session: &GameSession,
        issuer: EntityId,
        order: Option<TacticalOrder>,
    ) -> Result<(), GameplayError> {
        if self.version != 1
            || issuer != self.controller
            || session
                .document()
                .actor(self.controller)
                .is_none_or(|actor| actor.role != ActorRole::Player)
            || session
                .document()
                .actor(self.companion)
                .is_none_or(|actor| actor.role != ActorRole::Friendly)
            || session
                .state()
                .actors
                .get(&self.controller)
                .is_none_or(|actor| !actor.active || actor.vitality == 0)
            || session
                .state()
                .actors
                .get(&self.companion)
                .is_none_or(|actor| !actor.active || actor.vitality == 0)
        {
            return Err(refused("issuer cannot command this companion"));
        }
        if let Some(TacticalOrder::Attack { target }) = order {
            if session
                .document()
                .actor(target)
                .is_none_or(|actor| actor.role != ActorRole::Enemy)
                || session
                    .state()
                    .actors
                    .get(&target)
                    .is_none_or(|actor| !actor.active || actor.vitality == 0)
            {
                return Err(refused("tactical target is unavailable"));
            }
        }
        self.temporary_order = order;
        Ok(())
    }

    /// Drop a lost target and return to the authored default instead of
    /// leaving a companion permanently attached to an invalid target.
    pub fn refresh(&mut self, session: &GameSession) {
        if let Some(TacticalOrder::Attack { target }) = self.temporary_order {
            if session
                .state()
                .actors
                .get(&target)
                .is_none_or(|actor| !actor.active || actor.vitality == 0)
            {
                self.temporary_order = None;
            }
        }
    }

    #[must_use]
    pub fn effective_order(&self) -> TacticalOrder {
        self.temporary_order.unwrap_or(self.default_order)
    }
}

impl GameSession {
    #[must_use]
    pub fn long_rest_guard(&self, actor: EntityId) -> Option<EntityId> {
        let start = self.active_long_rest(&self.state, actor)?;
        let policy = self.document.party_combat_rules()?.camp?;
        if policy.guard_turn_minutes == 0 {
            return None;
        }
        let GameplayEvent::LongRestStarted { guards, .. } = start
            .events
            .iter()
            .find(|event| matches!(event, GameplayEvent::LongRestStarted { .. }))?
        else {
            return None;
        };
        if guards.is_empty() {
            return None;
        }
        let (elapsed, _) = self.long_rest_progress(actor)?;
        Some(guards[(elapsed / u32::from(policy.guard_turn_minutes)) as usize % guards.len()])
    }

    #[must_use]
    pub fn companion_relation(&self, observer: EntityId, subject: EntityId) -> Option<i16> {
        let rule = self
            .document
            .party_combat_rules()?
            .companion_relations
            .iter()
            .find(|rule| rule.observer == observer && rule.subject == subject)?;
        self.state
            .receipts
            .iter()
            .rev()
            .flat_map(|receipt| receipt.events.iter().rev())
            .find_map(|event| match event {
                GameplayEvent::CompanionRelationChanged {
                    observer: from,
                    subject: to,
                    current,
                    ..
                } if *from == observer && *to == subject => Some(*current),
                _ => None,
            })
            .or(rule.initial)
    }

    #[must_use]
    pub fn companion_recruited(&self, companion: EntityId) -> bool {
        if self
            .document
            .simulation
            .as_ref()
            .is_none_or(|simulation| !simulation.player_followers.contains_key(&companion))
        {
            return false;
        }
        if self
            .document
            .party_combat_rules()
            .is_none_or(|rules| !rules.recruitable.contains(&companion))
        {
            return true;
        }
        self.state
            .receipts
            .iter()
            .rev()
            .find_map(|receipt| match receipt.request.action {
                GameAction::RecruitCompanion { companion: member } if member == companion => {
                    Some(true)
                }
                GameAction::DismissCompanion { companion: member } if member == companion => {
                    Some(false)
                }
                _ => None,
            })
            .unwrap_or(false)
    }

    pub(crate) fn apply_companion_membership(
        &self,
        state: &GameState,
        actor: EntityId,
        companion: EntityId,
        recruit: bool,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if actor != self.document.player
            || self
                .document
                .party_combat_rules()
                .is_none_or(|rules| !rules.recruitable.contains(&companion))
            || self.companion_recruited(companion) == recruit
        {
            return Err(refused("companion membership is unavailable"));
        }
        let member = state
            .actors
            .get(&companion)
            .ok_or_else(|| refused("companion is absent"))?;
        let owner = state
            .actors
            .get(&actor)
            .ok_or_else(|| refused("controller is absent"))?;
        if !member.active || member.vitality == 0 {
            return Err(refused("companion is unavailable"));
        }
        if recruit {
            if let Some(rules) = self.document.party_combat_rules() {
                if rules.recruitment_quests.get(&companion).is_some_and(|q| {
                    self.quest_status_for_state(state, actor, *q)
                        != Some(crate::QuestStatus::Completed)
                }) {
                    return Err(refused(
                        "La quête nécessaire au recrutement reste à terminer.",
                    ));
                }
                if rules
                    .recruitment_affinity
                    .get(&companion)
                    .is_some_and(|required| {
                        self.companion_relation(companion, actor)
                            .is_none_or(|value| value < *required)
                    })
                {
                    return Err(refused("Ce compagnon ne souhaite pas rejoindre le groupe."));
                }
            }
            let dx = member.position.x - owner.position.x;
            let dy = member.position.y - owner.position.y;
            let dz = member.position.z - owner.position.z;
            if dx * dx + dy * dy + dz * dz > self.document.profile.interaction_range_m.powi(2) {
                return Err(refused("companion is out of reach"));
            }
            let count = self.document.simulation.as_ref().map_or(0, |simulation| {
                simulation
                    .player_followers
                    .keys()
                    .filter(|id| self.companion_recruited(**id))
                    .count()
            });
            if count >= crate::MAX_COOPERATIVE_PLAYERS - 1 {
                return Err(refused("party is full"));
            }
        }
        Ok(vec![if recruit {
            GameplayEvent::CompanionJoined { companion }
        } else {
            GameplayEvent::CompanionLeft { companion }
        }])
    }

    #[must_use]
    pub fn long_rest_progress(&self, actor: EntityId) -> Option<(u32, u32)> {
        let start = self.active_long_rest(&self.state, actor)?;
        let GameAction::BeginLongRest { duration_minutes } = start.request.action else {
            return None;
        };
        let minute = self
            .document
            .simulation
            .as_ref()?
            .clock
            .nanoseconds_per_minute()?;
        let now = self.state.simulation.as_ref()?.elapsed_ns;
        let elapsed = now.checked_sub(start.simulation_time_ns?)? / minute;
        Some((
            u32::try_from(elapsed)
                .unwrap_or(u32::MAX)
                .min(duration_minutes),
            duration_minutes,
        ))
    }

    /// Called after each authoritative physics frame to turn a departure or
    /// newly observed danger into an ordinary interrupt command.
    #[must_use]
    pub fn long_rest_needs_interruption(&self, actor: EntityId) -> bool {
        let Some(start) = self.active_long_rest(&self.state, actor) else {
            return false;
        };
        let Some(policy) = self
            .document
            .party_combat_rules()
            .and_then(|rules| rules.camp)
        else {
            return true;
        };
        let Some(GameplayEvent::LongRestStarted { position, .. }) = start
            .events
            .iter()
            .find(|event| matches!(event, GameplayEvent::LongRestStarted { .. }))
        else {
            return true;
        };
        let Some(current) = self.state.actors.get(&actor) else {
            return true;
        };
        let distance = (current.position.x - position.x).powi(2)
            + (current.position.y - position.y).powi(2)
            + (current.position.z - position.z).powi(2);
        let guard_missing = policy.guard_turn_minutes > 0
            && self.long_rest_guard(actor).is_none_or(|guard| {
                if guard != actor && !self.companion_recruited(guard) {
                    return true;
                }
                self.state.actors.get(&guard).is_none_or(|state| {
                    let dx = state.position.x - position.x;
                    let dy = state.position.y - position.y;
                    let dz = state.position.z - position.z;
                    !state.active || state.vitality == 0 || dx * dx + dy * dy + dz * dz > 100.0
                })
            });
        !current.active
            || current.vitality == 0
            || distance > 0.25
            || guard_missing
            || !self.camp_is_safe(&self.state, actor, policy.danger_radius_m)
            || self.state.receipts.iter().any(|receipt| {
                receipt.sequence > start.sequence
                    && matches!(receipt.request.action, GameAction::Attack { .. })
            })
    }
    fn active_long_rest<'a>(
        &self,
        state: &'a GameState,
        actor: EntityId,
    ) -> Option<&'a crate::GameReceipt> {
        state
            .receipts
            .iter()
            .rev()
            .find(|receipt| {
                receipt.request.actor == actor
                    && matches!(
                        receipt.request.action,
                        GameAction::BeginLongRest { .. }
                            | GameAction::FinishLongRest
                            | GameAction::InterruptLongRest
                    )
            })
            .filter(|receipt| matches!(receipt.request.action, GameAction::BeginLongRest { .. }))
    }

    #[must_use]
    pub fn long_rest_window_in_state(&self, state: &GameState, actor: EntityId) -> bool {
        state
            .receipts
            .iter()
            .rev()
            .filter(|receipt| receipt.request.actor == actor)
            .find(|receipt| {
                !matches!(
                    &receipt.request.action,
                    GameAction::BuyCharacterTalent { .. }
                        | GameAction::RaiseCharacterAttribute { .. }
                )
            })
            .is_some_and(|receipt| matches!(receipt.request.action, GameAction::FinishLongRest))
    }

    #[must_use]
    pub fn long_rest_window(&self, actor: EntityId) -> bool {
        self.long_rest_window_in_state(&self.state, actor)
    }

    fn camp_is_safe(&self, state: &GameState, actor: EntityId, radius_m: u16) -> bool {
        let Some(origin) = state.actors.get(&actor).map(|actor| actor.position) else {
            return false;
        };
        !self
            .document
            .actors
            .iter()
            .filter(|actor| actor.role == ActorRole::Enemy)
            .any(|enemy| {
                state.actors.get(&enemy.id).is_some_and(|actor| {
                    let dx = actor.position.x - origin.x;
                    let dy = actor.position.y - origin.y;
                    let dz = actor.position.z - origin.z;
                    actor.active
                        && actor.vitality > 0
                        && dx * dx + dy * dy + dz * dz <= f32::from(radius_m).powi(2)
                })
            })
    }

    pub(crate) fn begin_long_rest(
        &self,
        state: &GameState,
        actor: EntityId,
        duration_minutes: u32,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let policy = self
            .document
            .party_combat_rules()
            .and_then(|rules| rules.camp)
            .ok_or_else(|| refused("camp is unavailable"))?;
        if !(360..=1440).contains(&duration_minutes)
            || self
                .document
                .actor(actor)
                .is_none_or(|definition| definition.role != ActorRole::Player)
            || self.active_long_rest(state, actor).is_some()
            || !self.camp_is_safe(state, actor, policy.danger_radius_m)
        {
            return Err(refused("rest cannot start here"));
        }
        let position = state
            .actors
            .get(&actor)
            .ok_or_else(|| refused("resting actor is absent"))?
            .position;
        let mut guards = Vec::new();
        if policy.guard_turn_minutes > 0 {
            guards.push(actor);
            if let Some(simulation) = &self.document.simulation {
                guards.extend(
                    simulation
                        .player_followers
                        .keys()
                        .copied()
                        .filter(|member| self.companion_recruited(*member))
                        .filter(|member| {
                            state.actors.get(member).is_some_and(|member| {
                                let dx = member.position.x - position.x;
                                let dy = member.position.y - position.y;
                                let dz = member.position.z - position.z;
                                member.active
                                    && member.vitality > 0
                                    && dx * dx + dy * dy + dz * dz <= 100.0
                            })
                        })
                        .take(crate::MAX_COOPERATIVE_PLAYERS - 1),
                );
            }
        }
        Ok(vec![GameplayEvent::LongRestStarted {
            actor,
            duration_minutes,
            position,
            guards,
        }])
    }

    pub(crate) fn interrupt_long_rest(
        &self,
        actor: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if self.active_long_rest(&self.state, actor).is_none() {
            return Err(refused("no rest is active"));
        }
        Ok(vec![GameplayEvent::LongRestInterrupted { actor }])
    }

    pub(crate) fn finish_long_rest(
        &self,
        state: &mut GameState,
        actor: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let policy = self
            .document
            .party_combat_rules()
            .and_then(|rules| rules.camp)
            .ok_or_else(|| refused("camp is unavailable"))?;
        let start = self
            .active_long_rest(&self.state, actor)
            .ok_or_else(|| refused("no rest is active"))?;
        let GameAction::BeginLongRest { duration_minutes } = start.request.action else {
            return Err(refused("invalid rest"));
        };
        let Some(GameplayEvent::LongRestStarted {
            position, guards, ..
        }) = start
            .events
            .iter()
            .find(|event| matches!(event, GameplayEvent::LongRestStarted { .. }))
        else {
            return Err(refused("rest start is absent"));
        };
        let now = state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("simulation clock is absent"))?
            .elapsed_ns;
        let minute = self
            .document
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.clock.nanoseconds_per_minute())
            .ok_or_else(|| refused("calendar is absent"))?;
        let elapsed = now
            .checked_sub(
                start
                    .simulation_time_ns
                    .ok_or_else(|| refused("rest time is absent"))?,
            )
            .ok_or_else(|| refused("invalid rest time"))?;
        let required = minute
            .checked_mul(u64::from(duration_minutes))
            .ok_or_else(|| refused("rest duration overflow"))?;
        let current = state
            .actors
            .get(&actor)
            .ok_or_else(|| refused("resting actor is absent"))?
            .position;
        let distance = (current.x - position.x).powi(2)
            + (current.y - position.y).powi(2)
            + (current.z - position.z).powi(2);
        if elapsed < required
            || distance > 0.25
            || self.long_rest_needs_interruption(actor)
            || !self.camp_is_safe(state, actor, policy.danger_radius_m)
            || self.state.receipts.iter().any(|receipt| {
                receipt.sequence > start.sequence
                    && matches!(receipt.request.action, GameAction::Attack { .. })
            })
        {
            return Err(refused("rest is incomplete or was interrupted"));
        }
        let followers = self
            .document
            .simulation
            .as_ref()
            .map(|simulation| &simulation.player_followers);
        let mut events = vec![GameplayEvent::LongRestFinished {
            actor,
            duration_minutes,
        }];
        for definition in &self.document.actors {
            if definition.role != ActorRole::Player
                && (!followers.is_some_and(|followers| followers.contains_key(&definition.id))
                    || !self.companion_recruited(definition.id))
            {
                continue;
            }
            let Some(current) = state.actors.get_mut(&definition.id) else {
                continue;
            };
            if !current.active || current.vitality == 0 {
                continue;
            }
            let dx = current.position.x - position.x;
            let dy = current.position.y - position.y;
            let dz = current.position.z - position.z;
            if dx * dx + dy * dy + dz * dz > 100.0 {
                continue;
            }
            let serious = u64::from(current.vitality) * 100
                <= u64::from(definition.max_vitality)
                    * u64::from(policy.serious_wound_below_percent);
            let resting = camp_rest_minutes(
                duration_minutes,
                policy.guard_turn_minutes,
                guards,
                definition.id,
            );
            let preview = policy.preview(
                current.vitality,
                definition.max_vitality,
                duration_minutes,
                resting,
                serious,
                false,
            )?;
            if preview.after > preview.before {
                current.vitality = preview.after;
                events.push(GameplayEvent::LongRestRecovered {
                    actor: definition.id,
                    before: preview.before,
                    after: preview.after,
                });
            }
        }
        Ok(events)
    }

    pub(crate) fn apply_rescue(
        &self,
        state: &mut GameState,
        rescuer: EntityId,
        target: EntityId,
        raise: bool,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if rescuer == target
            || self
                .document
                .actor(rescuer)
                .is_none_or(|actor| actor.role != ActorRole::Player)
        {
            return Err(refused("invalid rescuer"));
        }
        let policy = self
            .document
            .party_combat_rules()
            .and_then(|rules| rules.rescue)
            .ok_or_else(|| refused("rescue is not configured"))?;
        let rescuer_state = state
            .actors
            .get(&rescuer)
            .ok_or_else(|| refused("rescuer is absent"))?;
        let target_state = state
            .actors
            .get(&target)
            .ok_or_else(|| refused("target is absent"))?;
        let dx = rescuer_state.position.x - target_state.position.x;
        let dy = rescuer_state.position.y - target_state.position.y;
        let dz = rescuer_state.position.z - target_state.position.z;
        let distance_squared = dx * dx + dy * dy + dz * dz;
        if !target_state.active
            || target_state.vitality != 0
            || distance_squared > self.document.profile.interaction_range_m.powi(2)
        {
            return Err(refused("target is unavailable or out of reach"));
        }
        let simulation = state
            .simulation
            .as_mut()
            .ok_or_else(|| refused("simulation is absent"))?;
        let now = simulation.elapsed_ns;
        let record = simulation
            .party_combat
            .as_mut()
            .and_then(|combat| combat.rescues.get_mut(&target))
            .ok_or_else(|| refused("target has no rescue record"))?;
        record.observe_time(now);
        if raise {
            record.raise()?;
            let maximum = self
                .document
                .actor(target)
                .ok_or_else(|| refused("target definition is absent"))?
                .max_vitality;
            let vitality = policy.raised_vitality.min(maximum);
            state
                .actors
                .get_mut(&target)
                .ok_or_else(|| refused("target disappeared"))?
                .vitality = vitality;
            let mut events = vec![GameplayEvent::RescueRaised {
                actor: target,
                vitality,
            }];
            if let Some(rule) = self.document.party_combat_rules().and_then(|rules| {
                rules
                    .companion_relations
                    .iter()
                    .find(|rule| rule.observer == target && rule.subject == rescuer)
            }) && rule.rescue_delta != 0
            {
                let previous = self.companion_relation(target, rescuer);
                let current = previous
                    .unwrap_or(0)
                    .saturating_add(rule.rescue_delta)
                    .clamp(crate::MIN_RELATION, crate::MAX_RELATION);
                if previous != Some(current) {
                    events.push(GameplayEvent::CompanionRelationChanged {
                        observer: target,
                        subject: rescuer,
                        previous,
                        current,
                    });
                }
            }
            Ok(events)
        } else {
            record.stabilize(now)?;
            Ok(vec![GameplayEvent::RescueStabilized { actor: target }])
        }
    }

    pub(crate) fn validate_tactical_journal(&self) -> Result<(), GameplayError> {
        let mut orders = BTreeMap::<EntityId, TacticalOrder>::new();
        for receipt in &self.state.receipts {
            if let GameAction::DismissCompanion { companion } = receipt.request.action {
                orders.remove(&companion);
            }
            if let GameAction::SetTacticalOrder { companion, order } = receipt.request.action {
                orders.insert(companion, order.unwrap_or(TacticalOrder::Follow));
            }
            let mut ended = BTreeSet::new();
            for event in &receipt.events {
                if let GameplayEvent::TacticalTargetLost { companion, target } = *event {
                    if !ended.insert(companion)
                        || orders.get(&companion) != Some(&TacticalOrder::Attack { target })
                        || !(matches!(receipt.request.action, GameAction::Attack { target: attacked } if attacked == target)
                            && receipt.events.iter().any(|event| matches!(event, GameplayEvent::Damage { target: victim, contact: true, amount } if *victim == target && *amount > 0))
                            || environmental_receipt(receipt,target))
                    {
                        return Err(incompatible("invalid tactical target loss"));
                    }
                    orders.insert(companion, TacticalOrder::Follow);
                }
            }
        }
        self.validate_recruitment_journal()?;
        self.validate_companion_relation_journal()?;
        self.validate_rescue_journal()?;
        self.validate_rest_journal()
    }

    fn validate_companion_relation_journal(&self) -> Result<(), GameplayError> {
        let rules = self
            .document
            .party_combat_rules()
            .map(|rules| rules.companion_relations.as_slice())
            .unwrap_or_default();
        let mut values: BTreeMap<(EntityId, EntityId), Option<i16>> = rules
            .iter()
            .map(|rule| ((rule.observer, rule.subject), rule.initial))
            .collect();
        for receipt in &self.state.receipts {
            let mut expected = Vec::new();
            if let GameAction::Raise { target } = receipt.request.action
                && receipt.events.iter().any(|event| matches!(event, GameplayEvent::RescueRaised { actor, .. } if *actor == target))
                && let Some(rule) = rules.iter().find(|rule| rule.observer == target && rule.subject == receipt.request.actor)
                && rule.rescue_delta != 0 {
                let key = (rule.observer, rule.subject);
                let previous = values.get(&key).copied().flatten();
                let current = previous.unwrap_or(0).saturating_add(rule.rescue_delta).clamp(crate::MIN_RELATION, crate::MAX_RELATION);
                if previous != Some(current) {
                    expected.push(GameplayEvent::CompanionRelationChanged { observer: key.0, subject: key.1, previous, current });
                    values.insert(key, Some(current));
                }
            }
            let actual: Vec<_> = receipt
                .events
                .iter()
                .filter(|event| matches!(event, GameplayEvent::CompanionRelationChanged { .. }))
                .cloned()
                .collect();
            if actual != expected {
                return Err(incompatible(
                    "companion relations differ from recorded events",
                ));
            }
        }
        Ok(())
    }

    fn validate_recruitment_journal(&self) -> Result<(), GameplayError> {
        let recruitable = self
            .document
            .party_combat_rules()
            .map(|rules| &rules.recruitable);
        let rules = self.document.party_combat_rules();
        let mut affinity = BTreeMap::new();
        if let Some(rules) = rules {
            for pair in &rules.companion_relations {
                if pair.subject == self.document.player {
                    affinity.insert(pair.observer, pair.initial);
                }
            }
        }
        let mut completed = BTreeSet::new();
        let mut members = BTreeSet::new();
        for receipt in &self.state.receipts {
            let mut expected = None;
            match receipt.request.action {
                GameAction::RecruitCompanion { companion } => {
                    if receipt.request.actor != self.document.player
                        || recruitable.is_none_or(|set| !set.contains(&companion))
                        || !members.insert(companion)
                    {
                        return Err(incompatible("invalid companion recruitment"));
                    }
                    if let Some(rules) = rules
                        && (rules
                            .recruitment_quests
                            .get(&companion)
                            .is_some_and(|q| !completed.contains(q))
                            || rules
                                .recruitment_affinity
                                .get(&companion)
                                .is_some_and(|required| {
                                    affinity
                                        .get(&companion)
                                        .copied()
                                        .flatten()
                                        .is_none_or(|value| value < *required)
                                }))
                    {
                        return Err(incompatible("recruitment requirements not met"));
                    }
                    expected = Some(GameplayEvent::CompanionJoined { companion });
                }
                GameAction::DismissCompanion { companion } => {
                    if receipt.request.actor != self.document.player || !members.remove(&companion)
                    {
                        return Err(incompatible("invalid companion departure"));
                    }
                    expected = Some(GameplayEvent::CompanionLeft { companion });
                }
                GameAction::SetTacticalOrder { companion, .. } => {
                    if recruitable.is_some_and(|set| set.contains(&companion))
                        && !members.contains(&companion)
                    {
                        return Err(incompatible("order issued to an unrecruited companion"));
                    }
                }
                _ => (),
            }
            for event in &receipt.events {
                match event {
                    GameplayEvent::QuestChanged {
                        quest,
                        status: crate::QuestStatus::Completed,
                    } if receipt.request.actor == self.document.player
                        || self.document.quest_scope(*quest) == crate::QuestScope::Group =>
                    {
                        completed.insert(*quest);
                    }
                    GameplayEvent::CompanionRelationChanged {
                        observer,
                        subject,
                        current,
                        ..
                    } if *subject == self.document.player => {
                        affinity.insert(*observer, Some(*current));
                    }
                    _ => {}
                }
            }
            let actual: Vec<_> = receipt
                .events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        GameplayEvent::CompanionJoined { .. } | GameplayEvent::CompanionLeft { .. }
                    )
                })
                .cloned()
                .collect();
            if actual != expected.into_iter().collect::<Vec<_>>() {
                return Err(incompatible(
                    "companion membership events differ from command",
                ));
            }
        }
        Ok(())
    }

    fn validate_rest_journal(&self) -> Result<(), GameplayError> {
        let Some(policy) = self
            .document
            .party_combat_rules()
            .and_then(|rules| rules.camp)
        else {
            if self
                .state
                .receipts
                .iter()
                .flat_map(|receipt| &receipt.events)
                .any(|event| {
                    matches!(
                        event,
                        GameplayEvent::LongRestStarted { .. }
                            | GameplayEvent::LongRestInterrupted { .. }
                            | GameplayEvent::LongRestFinished { .. }
                            | GameplayEvent::LongRestRecovered { .. }
                    )
                })
            {
                return Err(incompatible("rest event without camp rules"));
            }
            return Ok(());
        };
        let minute = self
            .document
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.clock.nanoseconds_per_minute())
            .ok_or_else(|| incompatible("rest calendar missing"))?;
        let mut active = BTreeMap::<EntityId, (u64, u64, u32, Vec<EntityId>)>::new();
        for receipt in &self.state.receipts {
            let now = receipt
                .simulation_time_ns
                .ok_or_else(|| incompatible("rest receipt lacks time"))?;
            let actor = receipt.request.actor;
            match receipt.request.action {
                GameAction::BeginLongRest { duration_minutes } => {
                    if active.contains_key(&actor) || receipt.events.iter().filter(|event| matches!(event,
                        GameplayEvent::LongRestStarted { actor: owner, duration_minutes: duration, .. } if *owner == actor && *duration == duration_minutes)).count() != 1 {
                        return Err(incompatible("invalid rest start"));
                    }
                    let Some(GameplayEvent::LongRestStarted { guards, .. }) = receipt
                        .events
                        .iter()
                        .find(|event| matches!(event, GameplayEvent::LongRestStarted { .. }))
                    else {
                        return Err(incompatible("rest start missing"));
                    };
                    if (policy.guard_turn_minutes == 0 && !guards.is_empty())
                        || (policy.guard_turn_minutes > 0
                            && (guards.is_empty() || guards[0] != actor))
                    {
                        return Err(incompatible("invalid rest guard roster"));
                    }
                    active.insert(
                        actor,
                        (receipt.sequence, now, duration_minutes, guards.clone()),
                    );
                }
                GameAction::InterruptLongRest => {
                    if active.remove(&actor).is_none()
                        || receipt
                            .events
                            .iter()
                            .filter(|event| {
                                matches!(event,
                        GameplayEvent::LongRestInterrupted { actor: owner } if *owner == actor)
                            })
                            .count()
                            != 1
                    {
                        return Err(incompatible("invalid rest interruption"));
                    }
                }
                GameAction::FinishLongRest => {
                    let (sequence, started, duration, guards) = active
                        .remove(&actor)
                        .ok_or_else(|| incompatible("rest start missing"))?;
                    if now.checked_sub(started).is_none_or(|elapsed| elapsed < minute.saturating_mul(u64::from(duration)))
                        || self.state.receipts.iter().any(|entry| entry.sequence > sequence && entry.sequence < receipt.sequence && matches!(entry.request.action, GameAction::Attack { .. }))
                        || receipt.events.iter().filter(|event| matches!(event, GameplayEvent::LongRestFinished { actor: owner, duration_minutes } if *owner == actor && *duration_minutes == duration)).count() != 1 {
                        return Err(incompatible("invalid rest completion"));
                    }
                    let mut recovered = BTreeSet::new();
                    for event in &receipt.events {
                        if let GameplayEvent::LongRestRecovered {
                            actor: member,
                            before,
                            after,
                        } = *event
                        {
                            let definition = self
                                .document
                                .actor(member)
                                .ok_or_else(|| incompatible("rest member missing"))?;
                            let allowed = definition.role == ActorRole::Player
                                || self.document.simulation.as_ref().is_some_and(|simulation| {
                                    simulation.player_followers.contains_key(&member)
                                });
                            let serious = u64::from(before) * 100
                                <= u64::from(definition.max_vitality)
                                    * u64::from(policy.serious_wound_below_percent);
                            let resting = camp_rest_minutes(
                                duration,
                                policy.guard_turn_minutes,
                                &guards,
                                member,
                            );
                            let expected = policy
                                .preview(
                                    before,
                                    definition.max_vitality,
                                    duration,
                                    resting,
                                    serious,
                                    false,
                                )
                                .map_err(|error| incompatible(error.to_string()))?;
                            if !allowed
                                || !recovered.insert(member)
                                || expected.after != after
                                || after <= before
                            {
                                return Err(incompatible("invalid rest recovery"));
                            }
                        }
                    }
                }
                _ if receipt.events.iter().any(|event| {
                    matches!(
                        event,
                        GameplayEvent::LongRestStarted { .. }
                            | GameplayEvent::LongRestInterrupted { .. }
                            | GameplayEvent::LongRestFinished { .. }
                            | GameplayEvent::LongRestRecovered { .. }
                    )
                }) =>
                {
                    return Err(incompatible("rest event outside its command"));
                }
                _ => (),
            }
        }
        Ok(())
    }

    fn validate_rescue_journal(&self) -> Result<(), GameplayError> {
        let Some(policy) = self
            .document
            .party_combat_rules()
            .and_then(|rules| rules.rescue)
        else {
            return Ok(());
        };
        let mut records = BTreeMap::<EntityId, RescueRecord>::new();
        for receipt in &self.state.receipts {
            let now = receipt
                .simulation_time_ns
                .ok_or_else(|| incompatible("rescue receipt lacks clock"))?;
            for event in &receipt.events {
                match *event {
                    GameplayEvent::RescueDowned { actor, deadline_ns } => {
                        if self.document.actor(actor).is_none_or(|definition| definition.role != ActorRole::Friendly)
                            || !(environmental_receipt(receipt,actor) ||
                                matches!(receipt.request.action,GameAction::Attack{target} if target==actor)
                                && receipt.events.iter().any(|event|matches!(event,GameplayEvent::Damage{target,amount,contact:true} if *target==actor && *amount>0))) {
                            return Err(incompatible("invalid companion defeat"));
                        }
                        let record = RescueRecord::downed(
                            actor,
                            now,
                            u64::from(policy.duration_ms) * 1_000_000,
                        )
                        .map_err(|error| incompatible(error.to_string()))?;
                        if record.phase != (RescuePhase::Downed { deadline_ns }) {
                            return Err(incompatible("invalid rescue deadline"));
                        }
                        records.insert(actor, record);
                    }
                    GameplayEvent::RescueDied { actor } => {
                        if self.document.actor(actor).is_none_or(|definition| definition.role != ActorRole::Enemy)
                            || !(environmental_receipt(receipt,actor) ||
                                matches!(receipt.request.action,GameAction::Attack{target} if target==actor)
                                && receipt.events.iter().any(|event|matches!(event,GameplayEvent::Damage{target,amount,contact:true} if *target==actor && *amount>0))) {
                            return Err(incompatible("invalid enemy death"));
                        }
                        records.insert(
                            actor,
                            RescueRecord {
                                version: 1,
                                actor,
                                phase: RescuePhase::Dead,
                            },
                        );
                    }
                    GameplayEvent::PartyCombat {
                        event: PartyCombatEvent::ActorDefeated { actor },
                    } => {
                        if records
                            .get(&actor)
                            .is_none_or(|record| record.phase == RescuePhase::Recovered)
                        {
                            records.insert(
                                actor,
                                RescueRecord::downed(
                                    actor,
                                    now,
                                    u64::from(policy.duration_ms) * 1_000_000,
                                )
                                .map_err(|error| incompatible(error.to_string()))?,
                            );
                        }
                    }
                    GameplayEvent::RescueStabilized { actor } => {
                        if !matches!(receipt.request.action, GameAction::Stabilize { target } if target == actor)
                        {
                            return Err(incompatible(
                                "rescue stabilization has no matching command",
                            ));
                        }
                        records
                            .get_mut(&actor)
                            .ok_or_else(|| incompatible("rescue target was not downed"))?
                            .stabilize(now)
                            .map_err(|error| incompatible(error.to_string()))?;
                    }
                    GameplayEvent::RescueRaised { actor, vitality } => {
                        let maximum = self
                            .document
                            .actor(actor)
                            .ok_or_else(|| incompatible("rescue actor missing"))?
                            .max_vitality;
                        if !matches!(receipt.request.action, GameAction::Raise { target } if target == actor)
                            || vitality != policy.raised_vitality.min(maximum)
                        {
                            return Err(incompatible("rescue raising has no matching command"));
                        }
                        records
                            .get_mut(&actor)
                            .ok_or_else(|| incompatible("rescue target was not downed"))?
                            .raise()
                            .map_err(|error| incompatible(error.to_string()))?;
                    }
                    _ => (),
                }
            }
        }
        let saved = self
            .state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.party_combat.as_ref())
            .ok_or_else(|| incompatible("rescue state missing"))?;
        if records != saved.rescues {
            return Err(incompatible("rescue state differs from journal"));
        }
        Ok(())
    }

    /// Tactical state is reconstructed from retained action receipts, so it is
    /// saved with the authoritative action journal and never trusts a client copy.
    #[must_use]
    pub fn tactical_order(&self, companion: EntityId) -> Option<TacticalOrder> {
        self.document
            .simulation
            .as_ref()?
            .player_followers
            .get(&companion)?;
        if !self.companion_recruited(companion) {
            return None;
        }
        let order = self.state.receipts.iter().rev().find_map(|receipt| {
            if matches!(receipt.request.action, GameAction::DismissCompanion { companion: member } if member == companion) { return Some(None); }
            if receipt.events.iter().any(|event| matches!(event, GameplayEvent::TacticalTargetLost { companion: member, .. } if *member == companion)) {
                return Some(None);
            }
            if let GameAction::SetTacticalOrder { companion: member, order } = receipt.request.action {
                (member == companion).then_some(order)
            } else {
                None
            }
        }).flatten().unwrap_or(TacticalOrder::Follow);
        if let TacticalOrder::Attack { target } = order {
            if self
                .state
                .actors
                .get(&target)
                .is_none_or(|actor| !actor.active || actor.vitality == 0)
            {
                return Some(TacticalOrder::Follow);
            }
        }
        Some(order)
    }

    pub(crate) fn apply_tactical_order(
        &self,
        issuer: EntityId,
        companion: EntityId,
        order: Option<TacticalOrder>,
    ) -> Result<(), GameplayError> {
        if issuer != self.document.player
            || self
                .document
                .simulation
                .as_ref()
                .is_none_or(|simulation| !simulation.player_followers.contains_key(&companion))
            || !self.companion_recruited(companion)
        {
            return Err(refused("issuer cannot command this companion"));
        }
        TacticalAssignment {
            version: 1,
            companion,
            controller: issuer,
            default_order: TacticalOrder::Follow,
            temporary_order: None,
        }
        .set_order(self, issuer, order)
    }
}

fn refused(reason: &str) -> GameplayError {
    GameplayError::ActionRefused(format!("party combat: {reason}"))
}

fn invalid(reason: impl Into<String>) -> GameplayError {
    GameplayError::InvalidDocument(format!("party combat: {}", reason.into()))
}

fn incompatible(reason: impl Into<String>) -> GameplayError {
    GameplayError::IncompatibleSave(format!("party combat: {}", reason.into()))
}

fn default_version() -> u32 {
    PARTY_COMBAT_VERSION
}

fn default_threat_cap() -> u64 {
    MAX_THREAT_PER_ATTACKER
}

/// Optional authored combat rules. Every sub-rule is off when absent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyCombatDefinition {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threat: Option<ThreatDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterattack: Option<CounterattackDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death_return: Option<DeathReturnDefinition>,
    /// Optional rescue interval; absence preserves the historic defeat path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rescue: Option<RescuePolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camp: Option<CampRecoveryPolicy>,
    /// Followers in this set join only after an explicit recruitment action.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub recruitable: BTreeSet<EntityId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub recruitment_quests: BTreeMap<EntityId, EntityId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub recruitment_affinity: BTreeMap<EntityId, i16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companion_relations: Vec<CompanionRelationRule>,
    /// Authored cast duration per ability. Absent or zero keeps the immediate
    /// legacy ability path.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cast_times: BTreeMap<EntityId, u32>,
}

impl Default for PartyCombatDefinition {
    fn default() -> Self {
        Self {
            version: PARTY_COMBAT_VERSION,
            threat: None,
            counterattack: None,
            death_return: None,
            rescue: None,
            camp: None,
            recruitable: BTreeSet::new(),
            recruitment_quests: BTreeMap::new(),
            recruitment_affinity: BTreeMap::new(),
            companion_relations: Vec::new(),
            cast_times: BTreeMap::new(),
        }
    }
}

/// A directional opinion; `None` means unknown, not neutral.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanionRelationRule {
    pub observer: EntityId,
    pub subject: EntityId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<i16>,
    pub rescue_delta: i16,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescuePolicy {
    pub version: u32,
    pub duration_ms: u32,
    pub raised_vitality: u32,
}

/// Threat rule, scoped to one enemy/attacker pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreatDefinition {
    #[serde(default = "default_threat_cap")]
    pub max_per_attacker: u64,
}

impl Default for ThreatDefinition {
    fn default() -> Self {
        Self {
            max_per_attacker: MAX_THREAT_PER_ATTACKER,
        }
    }
}

/// Deterministic counter rhythm: one counter per `every_hits` confirmed hits
/// from the same attacker. No random roll is ever involved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterattackDefinition {
    pub every_hits: u32,
}

/// Explicit author choice for the return point and the bounded health restored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeathReturnDefinition {
    pub anchor: ReturnAnchor,
    pub vitality: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReturnAnchor {
    /// Authored place position.
    Place { place: EntityId },
    /// Position of the nearest living party member at death time.
    Party,
}

/// Confirmed hit reported by the existing attack transaction. `contact` is the
/// authoritative observation, never a client claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageObservation {
    pub attacker: EntityId,
    pub target: EntityId,
    pub contact: bool,
    pub amount: u32,
}

/// Authoritative pending cast. Costs and effects stay untouched until
/// completion; interruption removes the record without a partial debit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingCast {
    pub id: EntityId,
    pub actor: EntityId,
    pub ability: EntityId,
    pub target: EntityId,
    pub cause: CommandId,
    pub started_at_ns: u64,
    pub ends_at_ns: u64,
}

/// Persisted party-combat state. Empty fields are omitted, so an untouched
/// state serializes to `{}` and an absent state field keeps old saves intact.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyCombatState {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rescues: BTreeMap<EntityId, RescueRecord>,
    /// Enemy victim -> attacker -> accumulated effective damage.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub threat: BTreeMap<EntityId, BTreeMap<EntityId, u64>>,
    /// Enemy victim -> attacker -> confirmed effective hits.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub confirmed_hits: BTreeMap<EntityId, BTreeMap<EntityId, u64>>,
    /// One pending cast per playable actor.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pending_casts: BTreeMap<EntityId, PendingCast>,
}

/// Domain outcomes carried by [`GameplayEvent::PartyCombat`] so the receipt
/// ledger can validate them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PartyCombatEvent {
    ThreatRaised {
        enemy: EntityId,
        attacker: EntityId,
        amount: u64,
        total: u64,
    },
    Counterattacked {
        enemy: EntityId,
        attacker: EntityId,
        amount: u32,
        eligible_targets: Vec<EntityId>,
    },
    CastStarted {
        cast: PendingCast,
    },
    CastInterrupted {
        cast: PendingCast,
        reason: CastInterruptReason,
    },
    CastCompleted {
        cast: PendingCast,
    },
    ActorDefeated {
        actor: EntityId,
    },
    ActorReturned {
        actor: EntityId,
        anchor: ReturnAnchor,
        vitality: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastInterruptReason {
    ActorInterrupted,
    ActorDefeated,
    /// The completion transaction refused its target or costs; nothing was debited.
    CompletionRefused,
}

/// Completion carries both the audit event and the existing ability events so
/// the transaction records one receipt, one debit and one set of effects.
#[derive(Clone, Debug, PartialEq)]
pub struct CastCompletion {
    pub event: PartyCombatEvent,
    pub events: Vec<GameplayEvent>,
}

impl PartyCombatDefinition {
    pub fn validate(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        if self.version != PARTY_COMBAT_VERSION {
            return Err(invalid("unsupported version"));
        }
        if self.rescue.is_some_and(|policy| {
            policy.version != 1
                || policy.duration_ms == 0
                || policy.duration_ms > 86_400_000
                || policy.raised_vitality == 0
                || policy.raised_vitality > crate::MAX_ABILITY_POINTS
        }) {
            return Err(invalid("invalid rescue policy"));
        }
        if self.rescue.is_some() && self.death_return.is_some() {
            return Err(invalid("rescue and automatic return cannot both be active"));
        }
        if let Some(camp) = self.camp {
            camp.preview(1, 1, 360, 0, false, false)
                .map_err(|error| invalid(error.to_string()))?;
        }
        if self.recruitment_quests.iter().any(|(actor, quest)| {
            !self.recruitable.contains(actor) || document.quest(*quest).is_none()
        }) || self.recruitment_affinity.iter().any(|(actor, score)| {
            !self.recruitable.contains(actor)
                || !(-100..=100).contains(score)
                || !self
                    .companion_relations
                    .iter()
                    .any(|r| r.observer == *actor && r.subject == document.player)
        }) {
            return Err(invalid(
                "Définissez la quête et la relation du compagnon envers le joueur avant de fixer ses conditions de recrutement.",
            ));
        }
        if self.recruitable.len() > crate::MAX_COOPERATIVE_PLAYERS
            || self.recruitable.iter().any(|actor| {
                document
                    .actor(*actor)
                    .is_none_or(|definition| definition.role != ActorRole::Friendly)
                    || document
                        .simulation
                        .as_ref()
                        .is_none_or(|simulation| !simulation.player_followers.contains_key(actor))
            })
        {
            return Err(invalid("recruitable companions must be authored followers"));
        }
        let mut pairs = BTreeSet::new();
        if self.companion_relations.len() > crate::MAX_PERSONAL_RELATIONS
            || self.companion_relations.iter().any(|rule| {
                rule.observer == rule.subject
                    || document.actor(rule.observer).is_none()
                    || document.actor(rule.subject).is_none()
                    || !pairs.insert((rule.observer, rule.subject))
                    || rule.initial.is_some_and(|value| {
                        !(crate::MIN_RELATION..=crate::MAX_RELATION).contains(&value)
                    })
                    || !(crate::MIN_RELATION..=crate::MAX_RELATION).contains(&rule.rescue_delta)
            })
        {
            return Err(invalid("invalid companion relation"));
        }
        if let Some(threat) = &self.threat
            && !(1..=MAX_THREAT_PER_ATTACKER).contains(&threat.max_per_attacker)
        {
            return Err(invalid("threat cap must be positive and bounded"));
        }
        if let Some(counter) = &self.counterattack
            && !(1..=MAX_COUNTER_INTERVAL).contains(&counter.every_hits)
        {
            return Err(invalid(
                "counter cadence must be between one and the maximum",
            ));
        }
        if let Some(return_rule) = &self.death_return {
            if !(1..=crate::MAX_ABILITY_POINTS).contains(&return_rule.vitality) {
                return Err(invalid("return vitality must be positive and bounded"));
            }
            if let ReturnAnchor::Place { place } = return_rule.anchor
                && !document
                    .places
                    .iter()
                    .any(|candidate| candidate.id == place)
            {
                return Err(GameplayError::MissingReference(place.to_string()));
            }
        }
        if !self.cast_times.is_empty() && document.simulation.is_none() {
            return Err(invalid("cast times require the common simulation"));
        }
        for (ability, milliseconds) in &self.cast_times {
            if *milliseconds > MAX_CAST_TIME_MS {
                return Err(invalid("cast time must be bounded"));
            }
            if document
                .simulation
                .as_ref()
                .is_none_or(|simulation| simulation.ability(*ability).is_none())
            {
                return Err(GameplayError::MissingReference(ability.to_string()));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn cast_time_ms(&self, ability: EntityId) -> u32 {
        self.cast_times.get(&ability).copied().unwrap_or(0)
    }
}

impl PartyCombatState {
    #[must_use]
    pub fn threat_of(&self, enemy: EntityId, attacker: EntityId) -> u64 {
        self.threat
            .get(&enemy)
            .and_then(|attackers| attackers.get(&attacker))
            .copied()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn pending_for(&self, actor: EntityId) -> Option<&PendingCast> {
        self.pending_casts.get(&actor)
    }

    /// Validates saved threat, counter cadence and pending casts. A dead caster
    /// or a stale cast identity blocks the save until the shared transaction
    /// interrupts it, so a resume cannot silently complete an invalid cast.
    pub fn validate(
        &self,
        document: &GameplayDocument,
        state: &GameState,
        rules: &PartyCombatDefinition,
    ) -> Result<(), GameplayError> {
        rules
            .validate(document)
            .map_err(|error| incompatible(error.to_string()))?;
        for (&actor, record) in &self.rescues {
            if rules.rescue.is_none()
                || record.version != 1
                || record.actor != actor
                || document.actor(actor).is_none()
                || !state.actors.contains_key(&actor)
            {
                return Err(incompatible("invalid rescue record"));
            }
        }
        let threat_cap = rules
            .threat
            .as_ref()
            .map_or(0, |threat| threat.max_per_attacker);
        for (enemy, attackers) in &self.threat {
            if document
                .actor(*enemy)
                .is_none_or(|actor| actor.role != ActorRole::Enemy)
            {
                return Err(incompatible("threat victim is not an enemy"));
            }
            for (attacker, total) in attackers {
                if attacker == enemy
                    || document
                        .actor(*attacker)
                        .is_none_or(|actor| actor.role != ActorRole::Player)
                    || *total == 0
                    || *total > threat_cap
                {
                    return Err(incompatible("threat entry is invalid or unbounded"));
                }
            }
        }
        if rules.counterattack.is_none() && !self.confirmed_hits.is_empty() {
            return Err(incompatible("counter cadence exists without its rule"));
        }
        for (enemy, attackers) in &self.confirmed_hits {
            if document
                .actor(*enemy)
                .is_none_or(|actor| actor.role != ActorRole::Enemy)
            {
                return Err(incompatible("hit counter victim is not an enemy"));
            }
            for (attacker, hits) in attackers {
                if attacker == enemy
                    || document
                        .actor(*attacker)
                        .is_none_or(|actor| actor.role != ActorRole::Player)
                    || *hits == 0
                {
                    return Err(incompatible("hit counter entry is invalid"));
                }
            }
        }
        if self.pending_casts.len() > MAX_PENDING_CASTS {
            return Err(incompatible("pending cast quota exceeded"));
        }
        if !self.pending_casts.is_empty() && state.simulation.is_none() {
            return Err(incompatible("pending cast requires the simulation clock"));
        }
        let now = state
            .simulation
            .as_ref()
            .map_or(0, |simulation| simulation.elapsed_ns);
        let mut cast_ids = BTreeSet::new();
        let mut causes = BTreeSet::new();
        for (actor, cast) in &self.pending_casts {
            if cast.actor != *actor
                || !cast_ids.insert(cast.id)
                || !causes.insert(cast.cause)
                || document
                    .actor(*actor)
                    .is_none_or(|definition| definition.role != ActorRole::Player)
                || state
                    .actors
                    .get(actor)
                    .is_none_or(|current| !current.active || current.vitality == 0)
                || document
                    .simulation
                    .as_ref()
                    .and_then(|simulation| simulation.ability(cast.ability))
                    .is_none()
                || document.actor(cast.target).is_none()
            {
                return Err(incompatible("pending cast identity or actor is invalid"));
            }
            let duration = u64::from(rules.cast_time_ms(cast.ability))
                .checked_mul(1_000_000)
                .ok_or_else(|| incompatible("pending cast duration overflow"))?;
            if duration == 0
                || cast.ends_at_ns.checked_sub(cast.started_at_ns) != Some(duration)
                || cast.started_at_ns > now
                || cast.ends_at_ns <= now
            {
                return Err(incompatible("pending cast timing differs from its rule"));
            }
        }
        Ok(())
    }

    /// Pending casts in stable actor order, for the authoritative runtime to
    /// complete after it observes a frame that reaches their explicit end.
    #[must_use]
    pub fn pending_casts(&self) -> Vec<PendingCast> {
        self.pending_casts.values().copied().collect()
    }

    /// Removes every cast whose explicit end is reached, in stable actor order.
    /// The completion transaction revalidates the ability before any debit.
    #[must_use]
    pub fn take_due_casts(state: &GameState, combat: &mut Self) -> Vec<PendingCast> {
        let Some(now) = state.simulation.as_ref().map(|current| current.elapsed_ns) else {
            return Vec::new();
        };
        let due: Vec<_> = combat
            .pending_casts
            .iter()
            .filter(|(_, cast)| cast.ends_at_ns <= now)
            .map(|(actor, _)| *actor)
            .collect();
        due.into_iter()
            .filter_map(|actor| combat.pending_casts.remove(&actor))
            .collect()
    }
}

/// A defeated actor at zero vitality can never act, including casts. The
/// existing action transaction enforces the same gate; this predicate is for
/// authoritative previews and tests over the transaction's state.
#[must_use]
pub fn can_act(state: &GameState, actor: EntityId) -> bool {
    state
        .actors
        .get(&actor)
        .is_some_and(|current| current.active && current.vitality > 0)
}

impl GameSession {
    /// Chooses the enemy's living player target by accumulated damage, with
    /// ties resolved in the authoritative seat order.
    #[must_use]
    pub fn select_threat_target(
        &self,
        state: &GameState,
        combat: &PartyCombatState,
        rules: &PartyCombatDefinition,
        enemy: EntityId,
        candidates: &[EntityId],
    ) -> Option<EntityId> {
        rules.threat.as_ref()?;
        let eligible = self.eligible_counter_targets(state, enemy, candidates);
        strongest_threat(combat, enemy, &eligible)
    }

    fn eligible_counter_targets(
        &self,
        state: &GameState,
        enemy: EntityId,
        candidates: &[EntityId],
    ) -> Vec<EntityId> {
        let Some(source) = state.actors.get(&enemy) else {
            return Vec::new();
        };
        if !source.active || source.vitality == 0 {
            return Vec::new();
        }
        let mut seen = BTreeSet::new();
        let mut eligible = Vec::new();
        for candidate in candidates {
            if *candidate == enemy || !seen.insert(*candidate) {
                continue;
            }
            let Some(definition) = self.document.actor(*candidate) else {
                continue;
            };
            let Some(target) = state.actors.get(candidate) else {
                continue;
            };
            if definition.role != ActorRole::Player
                || !target.active
                || target.vitality == 0
                || !within(
                    source.position,
                    target.position,
                    self.document.profile.attack_range_m,
                )
            {
                continue;
            }
            eligible.push(*candidate);
        }
        eligible
    }

    /// Called with the confirmed `Damage` event of the existing attack path.
    /// Threat only counts effective (clamped) enemy damage from a player, and
    /// the counter cadence advances only on those confirmed hits.
    pub fn observe_confirmed_damage(
        &self,
        state: &mut GameState,
        combat: &mut PartyCombatState,
        rules: &PartyCombatDefinition,
        observation: DamageObservation,
    ) -> Result<Vec<PartyCombatEvent>, GameplayError> {
        let DamageObservation {
            attacker,
            target,
            contact,
            amount,
        } = observation;
        let attacker_definition = self
            .document
            .actor(attacker)
            .ok_or_else(|| GameplayError::MissingReference(attacker.to_string()))?;
        let target_definition = self
            .document
            .actor(target)
            .ok_or_else(|| GameplayError::MissingReference(target.to_string()))?;
        if attacker == target
            || attacker_definition.role != ActorRole::Player
            || target_definition.role != ActorRole::Enemy
            || !contact
            || amount == 0
        {
            return Ok(Vec::new());
        }
        if amount > target_definition.max_vitality {
            return Err(refused(
                "reported damage exceeds the enemy's authored vitality",
            ));
        }
        if rules
            .counterattack
            .as_ref()
            .is_some_and(|counter| counter.every_hits == 0)
        {
            return Err(refused("counter cadence is zero"));
        }
        let mut events = Vec::new();
        if let Some(threat_rule) = &rules.threat {
            let entry = combat
                .threat
                .entry(target)
                .or_default()
                .entry(attacker)
                .or_insert(0);
            let raised = u64::from(amount).min(threat_rule.max_per_attacker.saturating_sub(*entry));
            if raised > 0 {
                *entry = entry.saturating_add(raised);
                events.push(PartyCombatEvent::ThreatRaised {
                    enemy: target,
                    attacker,
                    amount: raised,
                    total: *entry,
                });
            }
        }
        if let Some(counter_rule) = &rules.counterattack {
            let hits = combat
                .confirmed_hits
                .entry(target)
                .or_default()
                .entry(attacker)
                .or_insert(0);
            *hits = hits.saturating_add(1);
            if (*hits).is_multiple_of(u64::from(counter_rule.every_hits)) {
                let eligible = if rules.threat.is_some() {
                    self.eligible_counter_targets(state, target, self.zone_presence().seats())
                } else {
                    vec![attacker]
                };
                if let Some(selected) = strongest_threat(combat, target, &eligible) {
                    events.extend(self.counterattack_once(state, target, selected, eligible)?);
                }
            }
        }
        Ok(events)
    }

    /// Starts an authored pending cast. Returns `None` for zero cast time so the
    /// caller keeps the exact legacy immediate `UseAbility` transaction.
    pub fn begin_pending_cast(
        &self,
        state: &mut GameState,
        combat: &mut PartyCombatState,
        rules: &PartyCombatDefinition,
        request: &GameRequest,
    ) -> Result<Option<Vec<PartyCombatEvent>>, GameplayError> {
        let GameAction::UseAbility { ability, target } = &request.action else {
            return Err(refused("a pending cast requires UseAbility"));
        };
        let ability = *ability;
        let target = *target;
        let definition: &AbilityDefinition = self
            .document
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.ability(ability))
            .ok_or_else(|| GameplayError::MissingReference(ability.to_string()))?;
        let milliseconds = rules.cast_time_ms(ability);
        if milliseconds == 0 {
            return Ok(None);
        }
        if let Some(existing) = combat.pending_casts.get(&request.actor) {
            if existing.cause == request.command_id
                && existing.ability == ability
                && existing.target == target
            {
                return Ok(Some(Vec::new()));
            }
            return Err(refused("actor already owns a pending cast"));
        }
        self.validate_ability_use(state, request, definition, target)?;
        let now = state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("the common simulation clock is absent"))?
            .elapsed_ns;
        if combat.pending_casts.len() >= MAX_PENDING_CASTS {
            return Err(refused("pending cast quota reached"));
        }
        let duration = u64::from(milliseconds)
            .checked_mul(1_000_000)
            .ok_or_else(|| refused("cast duration overflow"))?;
        let ends_at_ns = now
            .checked_add(duration)
            .ok_or_else(|| refused("cast expiration overflow"))?;
        let id = EntityId::deterministic(format!("party-combat/cast/{}", request.command_id));
        if combat.pending_casts.values().any(|cast| cast.id == id) {
            return Err(refused("cast identity reused"));
        }
        let cast = PendingCast {
            id,
            actor: request.actor,
            ability,
            target,
            cause: request.command_id,
            started_at_ns: now,
            ends_at_ns,
        };
        if self
            .state
            .receipts
            .iter()
            .any(|receipt| receipt.request.command_id == Self::completion_command_id(&cast))
        {
            return Err(refused("cast identity reused"));
        }
        combat.pending_casts.insert(request.actor, cast);
        Ok(Some(vec![PartyCombatEvent::CastStarted { cast }]))
    }

    /// Only the caster may interrupt their own pending cast, before any effect
    /// or debit. Callers may reuse `GameAction::CancelEffect { instance }` with
    /// the pending cast identity.
    pub fn interrupt_pending_cast(
        combat: &mut PartyCombatState,
        actor: EntityId,
        instance: EntityId,
    ) -> Result<PartyCombatEvent, GameplayError> {
        let cast = combat
            .pending_casts
            .get(&actor)
            .copied()
            .ok_or_else(|| refused("actor has no pending cast"))?;
        if cast.id != instance {
            return Err(refused("pending cast identity does not match"));
        }
        combat.pending_casts.remove(&actor);
        Ok(PartyCombatEvent::CastInterrupted {
            cast,
            reason: CastInterruptReason::ActorInterrupted,
        })
    }

    /// Stable identifier of the single completion transaction. Retrying the
    /// same completion is idempotent at the command ledger.
    #[must_use]
    pub fn completion_command_id(cast: &PendingCast) -> CommandId {
        CommandId::deterministic(format!("party-combat/complete/{}", cast.id))
    }

    /// Exact request the authority submits once its frame reaches the cast end.
    #[must_use]
    pub fn pending_cast_completion_request(&self, cast: &PendingCast) -> GameRequest {
        GameRequest {
            command_id: Self::completion_command_id(cast),
            expected_sequence: self.state.sequence,
            actor: cast.actor,
            action: GameAction::UseAbility {
                ability: cast.ability,
                target: cast.target,
            },
        }
    }

    /// Applies the authored ability once, after its explicit end. The shared
    /// transaction must invoke this on its cloned state so a refusal leaves no
    /// partial effect or debit.
    pub fn complete_cast(
        &self,
        state: &mut GameState,
        cast: &PendingCast,
    ) -> Result<CastCompletion, GameplayError> {
        let now = state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("the common simulation clock is absent"))?
            .elapsed_ns;
        if cast.ends_at_ns > now {
            return Err(refused("cast is not due"));
        }
        let request = GameRequest {
            command_id: Self::completion_command_id(cast),
            expected_sequence: 0,
            actor: cast.actor,
            action: GameAction::UseAbility {
                ability: cast.ability,
                target: cast.target,
            },
        };
        let events = self.apply_ability(state, &request, cast.ability, cast.target)?;
        Ok(CastCompletion {
            event: PartyCombatEvent::CastCompleted { cast: *cast },
            events,
        })
    }

    /// Returns every defeated player to the authored anchor, interrupts their
    /// own pending casts, restores only bounded vitality and never touches
    /// inventories, rewards or quests. The shared transaction must call this in
    /// the same transaction as the lethal damage.
    #[cfg(test)]
    fn resolve_death_return(
        &self,
        state: &mut GameState,
        combat: &mut PartyCombatState,
        rules: &PartyCombatDefinition,
    ) -> Result<Vec<PartyCombatEvent>, GameplayError> {
        let defeated = state
            .actors
            .iter()
            .filter(|(_, actor)| actor.vitality == 0)
            .map(|(&id, _)| id)
            .collect::<Vec<_>>();
        self.resolve_death_return_for(state, combat, rules, &defeated)
    }

    pub(crate) fn resolve_death_return_for(
        &self,
        state: &mut GameState,
        combat: &mut PartyCombatState,
        rules: &PartyCombatDefinition,
        defeated: &[EntityId],
    ) -> Result<Vec<PartyCombatEvent>, GameplayError> {
        let dead: Vec<(EntityId, Vec3)> = self
            .document
            .actors
            .iter()
            .filter(|definition| {
                definition.role == ActorRole::Player && defeated.contains(&definition.id)
            })
            .filter_map(|definition| {
                let current = state.actors.get(&definition.id)?;
                (current.active && current.vitality == 0)
                    .then_some((definition.id, current.position))
            })
            .collect();
        if dead.is_empty() {
            return Ok(Vec::new());
        }
        let living: Vec<(EntityId, Vec3)> = self
            .document
            .actors
            .iter()
            .filter(|definition| {
                definition.role == ActorRole::Player
                    && self.zone_presence().seats().contains(&definition.id)
            })
            .filter_map(|definition| {
                let current = state.actors.get(&definition.id)?;
                (current.active && current.vitality > 0)
                    .then_some((definition.id, current.position))
            })
            .collect();
        let interrupt_dead = |combat: &mut PartyCombatState| {
            let mut interruptions = Vec::new();
            for (actor, _) in &dead {
                if let Some(cast) = combat.pending_casts.remove(actor) {
                    interruptions.push(PartyCombatEvent::CastInterrupted {
                        cast,
                        reason: CastInterruptReason::ActorDefeated,
                    });
                }
            }
            interruptions
        };
        let mut events = interrupt_dead(combat);
        events.extend(
            dead.iter()
                .map(|(actor, _)| PartyCombatEvent::ActorDefeated { actor: *actor }),
        );
        if let Some(policy) = rules.rescue {
            let now = state
                .simulation
                .as_ref()
                .map(|simulation| simulation.elapsed_ns)
                .ok_or_else(|| refused("rescue requires the simulation clock"))?;
            for (actor, _) in &dead {
                if combat
                    .rescues
                    .get(actor)
                    .is_none_or(|record| record.phase == RescuePhase::Recovered)
                {
                    combat.rescues.insert(
                        *actor,
                        RescueRecord::downed(
                            *actor,
                            now,
                            u64::from(policy.duration_ms) * 1_000_000,
                        )?,
                    );
                }
            }
            return Ok(events);
        }
        let Some(rule) = &rules.death_return else {
            return Ok(events);
        };
        let mut plan = Vec::new();
        for (actor, position) in &dead {
            let (anchor, destination) = match rule.anchor {
                ReturnAnchor::Place { place } => {
                    let definition = self
                        .document
                        .places
                        .iter()
                        .find(|candidate| candidate.id == place)
                        .ok_or_else(|| GameplayError::MissingReference(place.to_string()))?;
                    (ReturnAnchor::Place { place }, definition.position)
                }
                ReturnAnchor::Party => {
                    // A party wipe still has a safe, authored starting point.
                    let destination = nearest_living(&living, *position)
                        .map(|(_, destination)| destination)
                        .or_else(|| {
                            self.document
                                .actor(*actor)
                                .map(|definition| definition.position)
                        })
                        .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
                    (ReturnAnchor::Party, destination)
                }
            };
            plan.push((*actor, anchor, destination));
        }
        for (actor, anchor, position) in plan {
            let definition = self
                .document
                .actor(actor)
                .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
            let upper = definition.max_vitality.max(1);
            let restored = rule.vitality.clamp(1, upper);
            let current = state
                .actors
                .get_mut(&actor)
                .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
            current.vitality = restored;
            current.position = position;
            current.active = true;
            events.push(PartyCombatEvent::ActorReturned {
                actor,
                anchor,
                vitality: restored,
            });
        }
        Ok(events)
    }

    /// Enemy-to-player counter at the explicit cadence. Uses the existing
    /// attack damage, stamina cost and protective effects; no random roll.
    fn counterattack_once(
        &self,
        state: &mut GameState,
        enemy: EntityId,
        attacker: EntityId,
        eligible_targets: Vec<EntityId>,
    ) -> Result<Vec<PartyCombatEvent>, GameplayError> {
        let enemy_state = state
            .actors
            .get(&enemy)
            .ok_or_else(|| GameplayError::MissingReference(enemy.to_string()))?;
        let attacker_state = state
            .actors
            .get(&attacker)
            .ok_or_else(|| GameplayError::MissingReference(attacker.to_string()))?;
        let profile = &self.document.profile;
        if !enemy_state.active
            || enemy_state.vitality == 0
            || !attacker_state.active
            || attacker_state.vitality == 0
            || enemy_state.stamina < profile.attack_stamina_cost
            || !within(
                enemy_state.position,
                attacker_state.position,
                profile.attack_range_m,
            )
        {
            return Ok(Vec::new());
        }
        let protection = self
            .attack_protection_for_state(state, attacker)
            .ok_or_else(|| GameplayError::MissingReference(attacker.to_string()))?;
        let damage = profile
            .attack_damage
            .saturating_sub(protection)
            .min(attacker_state.vitality);
        if damage == 0 {
            return Ok(Vec::new());
        }
        let enemy_state = state
            .actors
            .get_mut(&enemy)
            .ok_or_else(|| GameplayError::MissingReference(enemy.to_string()))?;
        enemy_state.stamina -= profile.attack_stamina_cost;
        let attacker_state = state
            .actors
            .get_mut(&attacker)
            .ok_or_else(|| GameplayError::MissingReference(attacker.to_string()))?;
        attacker_state.vitality -= damage;
        Ok(vec![PartyCombatEvent::Counterattacked {
            enemy,
            attacker,
            amount: damage,
            eligible_targets,
        }])
    }
}

fn strongest_threat(
    combat: &PartyCombatState,
    enemy: EntityId,
    candidates: &[EntityId],
) -> Option<EntityId> {
    candidates.iter().copied().reduce(|best, candidate| {
        if combat.threat_of(enemy, candidate) > combat.threat_of(enemy, best) {
            candidate
        } else {
            best
        }
    })
}

impl GameplayDocument {
    /// The optional authored party combat rules shared by Studio and runtime.
    #[must_use]
    pub fn party_combat_rules(&self) -> Option<&PartyCombatDefinition> {
        self.simulation.as_ref()?.party_combat.as_ref()
    }
}

impl GameSession {
    /// Persistent rescue outcome projected at the current simulation time.
    /// Unknown or unconfigured rescue state stays distinct from death.
    #[must_use]
    pub fn rescue_phase(&self, actor: EntityId) -> Option<RescuePhase> {
        // Never expose loot from an older life during a pending physics settlement.
        if self.environmental_defeats().contains(&actor) {
            return None;
        }
        let simulation = self.state.simulation.as_ref()?;
        let mut record = *simulation.party_combat.as_ref()?.rescues.get(&actor)?;
        // An encounter may reactivate an actor after a retained death. Never
        // expose a corpse while that actor is currently alive.
        if self
            .state
            .actors
            .get(&actor)
            .is_none_or(|state| !state.active || state.vitality > 0)
        {
            return (record.phase == RescuePhase::Recovered).then_some(RescuePhase::Recovered);
        }
        record.observe_time(simulation.elapsed_ns);
        Some(record.phase)
    }

    /// One authoritative settlement per newly lethal impact or heat exposure.
    /// The frame is already admitted by the physics adapter. A zero-damage
    /// contact on an old body cannot reset its rescue timer.
    #[must_use]
    pub fn environmental_defeats(&self) -> Vec<EntityId> {
        if self
            .document
            .party_combat_rules()
            .is_none_or(|rules| rules.rescue.is_none())
        {
            return Vec::new();
        }
        let Some(last) = &self.state.last_frame else {
            return Vec::new();
        };
        if last.frame.tick != self.state.tick {
            return Vec::new();
        }
        let mut actors = BTreeSet::new();
        for event in &last.events {
            if let GameplayEvent::Damage{target,amount,..}=event
                && *amount>0
                && self.document.actor(*target).is_some_and(|a|a.role!=ActorRole::Player)
                && self.state.actors.get(target).is_some_and(|a|a.active && a.vitality==0)
                && !self.state.receipts.iter().rev().take_while(|r|r.tick==self.state.tick).any(|r|
                    r.events.iter().any(|e|matches!(e,GameplayEvent::RescueDied{actor}|GameplayEvent::RescueDowned{actor,..} if actor==target))){
                actors.insert(*target);
            }
        }
        actors.into_iter().collect()
    }

    fn settle_environmental_defeat(
        &self,
        state: &mut GameState,
        actor: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if !self.environmental_defeats().contains(&actor) {
            return Err(refused("no current lethal exposure"));
        }
        let policy = self
            .document
            .party_combat_rules()
            .and_then(|r| r.rescue)
            .ok_or_else(|| refused("rescue rules missing"))?;
        let simulation = state
            .simulation
            .as_mut()
            .ok_or_else(|| refused("simulation missing"))?;
        let record = if self
            .document
            .actor(actor)
            .is_some_and(|a| a.role == ActorRole::Friendly)
        {
            RescueRecord::downed(
                actor,
                simulation.elapsed_ns,
                u64::from(policy.duration_ms) * 1_000_000,
            )?
        } else {
            RescueRecord {
                version: 1,
                actor,
                phase: RescuePhase::Dead,
            }
        };
        let mut events = vec![match record.phase {
            RescuePhase::Downed { deadline_ns } => {
                GameplayEvent::RescueDowned { actor, deadline_ns }
            }
            _ => GameplayEvent::RescueDied { actor },
        }];
        simulation
            .party_combat
            .as_mut()
            .ok_or_else(|| refused("combat missing"))?
            .rescues
            .insert(actor, record);
        if let Some(defs) = &self.document.simulation {
            for &companion in defs.player_followers.keys() {
                let order=self.state.receipts.iter().rev().find_map(|r|{
                    if let GameAction::SetTacticalOrder{companion:id,order}=r.request.action && id==companion{return Some(order);}
                    if matches!(r.request.action,GameAction::DismissCompanion{companion:id} if id==companion)
                        || r.events.iter().any(|e|matches!(e,GameplayEvent::TacticalTargetLost{companion:id,..} if *id==companion)){return Some(None);}
                    None
                }).flatten();
                if order == Some(TacticalOrder::Attack { target: actor }) {
                    events.push(GameplayEvent::TacticalTargetLost {
                        companion,
                        target: actor,
                    });
                }
            }
        }
        Ok(events)
    }

    /// Defeats observed by physics also settle through an authoritative action,
    /// including cancellation of an unfinished ability without a debit.
    #[must_use]
    pub fn defeated_players_requiring_recovery(&self) -> Vec<EntityId> {
        let Some(rules) = self.document.party_combat_rules() else {
            return Vec::new();
        };
        let Some(combat) = self
            .state
            .simulation
            .as_ref()
            .and_then(|state| state.party_combat.as_ref())
        else {
            return Vec::new();
        };
        self.zone_presence()
            .seats()
            .iter()
            .copied()
            .filter(|actor| {
                self.state
                    .actors
                    .get(actor)
                    .is_some_and(|state| state.active && state.vitality == 0)
                    && (rules.death_return.is_some()
                        || combat.pending_casts.contains_key(actor)
                        || rules.rescue.is_some()
                            && combat
                                .rescues
                                .get(actor)
                                .is_none_or(|record| record.phase == RescuePhase::Recovered))
                    && !(rules.rescue.is_some()
                        && combat
                            .rescues
                            .get(actor)
                            .is_some_and(|record| record.phase != RescuePhase::Recovered))
            })
            .collect()
    }

    #[must_use]
    pub fn defeat_recovery_request(&self, actor: EntityId) -> GameRequest {
        GameRequest {
            command_id: CommandId::deterministic(format!(
                "party-combat/recover/{actor}/{}",
                self.state.tick
            )),
            expected_sequence: self.state.sequence,
            actor,
            action: GameAction::RecoverDefeated,
        }
    }

    pub(crate) fn apply_defeat_recovery(
        &self,
        state: &mut GameState,
        actor: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if self
            .document
            .actor(actor)
            .is_some_and(|a| a.role != ActorRole::Player)
        {
            return self.settle_environmental_defeat(state, actor);
        }
        if !self.defeated_players_requiring_recovery().contains(&actor) {
            return Err(refused("actor has no defeat to resolve"));
        }
        let rules = self
            .document
            .party_combat_rules()
            .ok_or_else(|| refused("party combat rules are absent"))?;
        let mut combat = state
            .simulation
            .as_mut()
            .and_then(|simulation| simulation.party_combat.take())
            .ok_or_else(|| refused("party combat state is absent"))?;
        let events = self.resolve_death_return_for(state, &mut combat, rules, &[actor])?;
        state
            .simulation
            .as_mut()
            .ok_or_else(|| refused("simulation state is absent"))?
            .party_combat = Some(combat);
        Ok(events
            .into_iter()
            .map(|event| GameplayEvent::PartyCombat { event })
            .collect())
    }

    /// Pending casts currently held by the authoritative state, stable by actor.
    #[must_use]
    pub fn pending_casts(&self) -> Vec<PendingCast> {
        self.state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.party_combat.as_ref())
            .map(PartyCombatState::pending_casts)
            .unwrap_or_default()
    }

    /// Casts whose explicit end the observed simulation time already reached.
    #[must_use]
    pub fn due_pending_casts(&self) -> Vec<PendingCast> {
        let Some(now) = self
            .state
            .simulation
            .as_ref()
            .map(|simulation| simulation.elapsed_ns)
        else {
            return Vec::new();
        };
        self.pending_casts()
            .into_iter()
            .filter(|cast| cast.ends_at_ns <= now)
            .collect()
    }
}

fn within(source: Vec3, target: Vec3, range: f32) -> bool {
    squared_distance(source, target) <= range * range
}

fn nearest_living(living: &[(EntityId, Vec3)], origin: Vec3) -> Option<(EntityId, Vec3)> {
    let mut best: Option<(EntityId, Vec3, f32)> = None;
    for &(id, position) in living {
        let distance = squared_distance(position, origin);
        let replace = match best {
            None => true,
            Some((best_id, _, best_distance)) => {
                let ordering = distance.total_cmp(&best_distance);
                ordering.is_lt() || (ordering.is_eq() && id < best_id)
            }
        };
        if replace {
            best = Some((id, position, distance));
        }
    }
    best.map(|(id, position, _)| (id, position))
}

fn squared_distance(source: Vec3, target: Vec3) -> f32 {
    let x = source.x - target.x;
    let y = source.y - target.y;
    let z = source.z - target.z;
    x * x + y * y + z * z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AbilityEffect, AbilityTarget, Condition, GAMEPLAY_SCHEMA, ItemDefinition, PlaceDefinition,
        QuestConsumption, RulesProfile, SimulationDefinition,
    };
    use forge_core::{AreaId, ContentHash, ModuleId};
    use serde_json::json;

    fn id(name: &str) -> EntityId {
        EntityId::deterministic(format!("party-combat/{name}"))
    }

    fn fixture_profile() -> RulesProfile {
        RulesProfile {
            id: "party-combat.minimal".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 20,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 512,
            max_events_per_tick: 128,
            environment: None,
        }
    }

    fn fixture_actor(
        name: &str,
        role: ActorRole,
        position: Vec3,
        max_vitality: u32,
        protection: u32,
    ) -> crate::ActorDefinition {
        crate::ActorDefinition {
            id: id(name),
            name: name.into(),
            role,
            position,
            max_vitality,
            protection,
            inventory_capacity: 8,
            dialogue: None,
            patrol: Vec::new(),
            flees_danger: false,
        }
    }

    fn base_document() -> GameplayDocument {
        GameplayDocument {
            schema: GAMEPLAY_SCHEMA.into(),
            version: 1,
            module_id: ModuleId::deterministic("party-combat"),
            area_id: AreaId::deterministic("party-combat"),
            profile: fixture_profile(),
            creator: None,
            narrative: None,
            factions: None,
            simulation: None,
            scripting: None,
            cinematics: None,
            audio: None,
            player: id("player"),
            actors: vec![fixture_actor(
                "player",
                ActorRole::Player,
                Vec3::ZERO,
                100,
                5,
            )],
            items: vec![ItemDefinition {
                rules: None,
                id: id("herb"),
                name: "Herb".into(),
                max_stack: 8,
            }],
            objects: vec![],
            places: vec![PlaceDefinition {
                id: id("camp"),
                name: "Camp".into(),
                position: Vec3::new(5.0, 0.0, 0.0),
                links: vec![],
            }],
            dialogues: vec![],
            quests: vec![],
        }
    }

    fn combat_document() -> GameplayDocument {
        let mut document = base_document();
        document.actors.push(fixture_actor(
            "enemy",
            ActorRole::Enemy,
            Vec3::new(1.0, 0.0, 0.0),
            1_000,
            0,
        ));
        document.actors.push(fixture_actor(
            "enemy-two",
            ActorRole::Enemy,
            Vec3::new(0.0, 0.0, 1.0),
            1_000,
            0,
        ));
        document
    }

    fn cast_document() -> GameplayDocument {
        let simulation = SimulationDefinition {
            abilities: vec![AbilityDefinition {
                id: id("heal"),
                name: "Heal".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 7,
                item_costs: vec![QuestConsumption {
                    item: id("herb"),
                    quantity: 1,
                }],
                effects: vec![AbilityEffect::Heal { points: 25 }],
            }],
            actor_abilities: BTreeMap::from([(id("player"), vec![id("heal")])]),
            ..SimulationDefinition::default()
        };
        base_document()
            .with_simulation_definition(Some(simulation))
            .unwrap()
    }

    fn session(document: GameplayDocument) -> GameSession {
        GameSession::new(document, ContentHash::from_bytes([23; 32])).unwrap()
    }

    fn heal_request() -> GameRequest {
        GameRequest {
            command_id: CommandId::deterministic("party-combat/cast/heal"),
            expected_sequence: 0,
            actor: id("player"),
            action: GameAction::UseAbility {
                ability: id("heal"),
                target: id("player"),
            },
        }
    }

    fn threat_rules() -> PartyCombatDefinition {
        PartyCombatDefinition {
            threat: Some(ThreatDefinition::default()),
            ..PartyCombatDefinition::default()
        }
    }

    fn counter_rules(every_hits: u32) -> PartyCombatDefinition {
        PartyCombatDefinition {
            threat: Some(ThreatDefinition::default()),
            counterattack: Some(CounterattackDefinition { every_hits }),
            ..PartyCombatDefinition::default()
        }
    }

    fn cast_rules(milliseconds: u32) -> PartyCombatDefinition {
        PartyCombatDefinition {
            cast_times: BTreeMap::from([(id("heal"), milliseconds)]),
            ..PartyCombatDefinition::default()
        }
    }

    fn place_return_rules(vitality: u32) -> PartyCombatDefinition {
        PartyCombatDefinition {
            death_return: Some(DeathReturnDefinition {
                anchor: ReturnAnchor::Place { place: id("camp") },
                vitality,
            }),
            ..PartyCombatDefinition::default()
        }
    }

    fn give_herb(state: &mut GameState) {
        state
            .actors
            .get_mut(&id("player"))
            .unwrap()
            .inventory
            .insert(id("herb"), 1);
    }

    fn hit(attacker: EntityId, target: EntityId, contact: bool, amount: u32) -> DamageObservation {
        DamageObservation {
            attacker,
            target,
            contact,
            amount,
        }
    }

    fn tactical_fixture() -> GameplayDocument {
        let mut document = base_document();
        document.actors.push(fixture_actor(
            "companion",
            ActorRole::Friendly,
            Vec3::new(1.0, 0.0, 0.0),
            100,
            0,
        ));
        document.actors.push(fixture_actor(
            "target",
            ActorRole::Enemy,
            Vec3::new(1.0, 0.0, 0.0),
            20,
            0,
        ));
        let simulation = SimulationDefinition {
            player_followers: BTreeMap::from([(
                id("companion"),
                crate::PlayerFollowPolicy {
                    version: 1,
                    stop_distance_m: 1.5,
                },
            )]),
            party_combat: Some(PartyCombatDefinition {
                recruitable: BTreeSet::from([id("companion")]),
                ..PartyCombatDefinition::default()
            }),
            ..SimulationDefinition::default()
        };
        document
            .with_simulation_definition(Some(simulation))
            .unwrap()
    }

    fn issue(
        game: &mut GameSession,
        name: &str,
        actor: EntityId,
        action: GameAction,
    ) -> Result<crate::GameReceipt, GameplayError> {
        let request = GameRequest {
            command_id: CommandId::deterministic(format!("party-combat/test/{name}")),
            expected_sequence: game.state.sequence,
            actor,
            action,
        };
        game.execute(
            &request,
            crate::ActionObservation {
                line_of_sight: true,
                confirmed_contact: true,
                ..Default::default()
            },
        )
    }

    #[test]
    fn recruitment_is_authorized_and_orders_reset_after_departure() {
        let mut game = session(tactical_fixture());
        let player = id("player");
        let companion = id("companion");
        assert!(!game.companion_recruited(companion));
        assert!(
            issue(
                &mut game,
                "unauthorized",
                companion,
                GameAction::RecruitCompanion { companion }
            )
            .is_err()
        );
        issue(
            &mut game,
            "join",
            player,
            GameAction::RecruitCompanion { companion },
        )
        .unwrap();
        assert!(game.companion_recruited(companion));
        assert!(
            issue(
                &mut game,
                "join-again",
                player,
                GameAction::RecruitCompanion { companion }
            )
            .is_err()
        );
        issue(
            &mut game,
            "hold",
            player,
            GameAction::SetTacticalOrder {
                companion,
                order: Some(TacticalOrder::Hold),
            },
        )
        .unwrap();
        assert_eq!(game.tactical_order(companion), Some(TacticalOrder::Hold));
        issue(
            &mut game,
            "leave",
            player,
            GameAction::DismissCompanion { companion },
        )
        .unwrap();
        assert_eq!(game.tactical_order(companion), None);
        issue(
            &mut game,
            "rejoin",
            player,
            GameAction::RecruitCompanion { companion },
        )
        .unwrap();
        assert_eq!(game.tactical_order(companion), Some(TacticalOrder::Follow));
        let bytes = game.save_bytes().unwrap();
        let resumed = GameSession::resume(
            tactical_fixture(),
            ContentHash::from_bytes([23; 32]),
            &bytes,
            false,
        )
        .unwrap();
        assert!(resumed.companion_recruited(companion));
        assert_eq!(
            resumed.tactical_order(companion),
            Some(TacticalOrder::Follow)
        );
    }

    #[test]
    fn recruitment_affinity_distinguishes_unknown_from_zero() {
        let document = tactical_fixture();
        let companion = id("companion");
        let player = id("player");
        let mut rules = document.party_combat_rules().unwrap().clone();
        rules.recruitment_affinity.insert(companion, 0);
        rules.companion_relations.push(CompanionRelationRule {
            observer: companion,
            subject: player,
            initial: None,
            rescue_delta: 0,
            visible: true,
        });
        let unknown_document = document
            .with_party_combat_definition(Some(rules.clone()))
            .unwrap();
        let mut unknown = session(unknown_document);
        assert!(
            issue(
                &mut unknown,
                "unknown-affinity",
                player,
                GameAction::RecruitCompanion { companion }
            )
            .is_err()
        );
        assert!(!unknown.companion_recruited(companion));
        rules.companion_relations[0].initial = Some(0);
        let known_document = document.with_party_combat_definition(Some(rules)).unwrap();
        let mut known = session(known_document.clone());
        issue(
            &mut known,
            "zero-affinity",
            player,
            GameAction::RecruitCompanion { companion },
        )
        .unwrap();
        let saved = known.save_bytes().unwrap();
        let resumed = GameSession::resume(
            known_document,
            ContentHash::from_bytes([23; 32]),
            &saved,
            false,
        )
        .unwrap();
        assert!(resumed.companion_recruited(companion));
    }

    #[test]
    fn defeated_target_releases_order_even_after_reactivation() {
        let mut game = session(tactical_fixture());
        let player = id("player");
        let companion = id("companion");
        let target = id("target");
        issue(
            &mut game,
            "join-target",
            player,
            GameAction::RecruitCompanion { companion },
        )
        .unwrap();
        issue(
            &mut game,
            "target",
            player,
            GameAction::SetTacticalOrder {
                companion,
                order: Some(TacticalOrder::Attack { target }),
            },
        )
        .unwrap();
        let receipt = issue(
            &mut game,
            "defeat-target",
            player,
            GameAction::Attack { target },
        )
        .unwrap();
        assert!(receipt.events.iter().any(|event| matches!(event, GameplayEvent::TacticalTargetLost { companion: member, target: lost } if *member == companion && *lost == target)));
        let bytes = game.save_bytes().unwrap();
        let mut resumed = GameSession::resume(
            tactical_fixture(),
            ContentHash::from_bytes([23; 32]),
            &bytes,
            false,
        )
        .unwrap();
        resumed.state.actors.get_mut(&target).unwrap().vitality = 20;
        assert_eq!(
            resumed.tactical_order(companion),
            Some(TacticalOrder::Follow)
        );
    }

    #[test]
    fn rest_caps_serious_wounds_and_accounts_for_watch_time() {
        let policy = CampRecoveryPolicy {
            version: 1,
            vitality_per_hour: 10,
            untreated_serious_wound_cap_percent: 70,
            serious_wound_below_percent: 30,
            danger_radius_m: 10,
            guard_turn_minutes: 60,
        };
        let preview = policy.preview(20, 100, 480, 480, true, false).unwrap();
        assert_eq!(preview.after, 70);
        assert!(!preview.interrupted);
        assert_eq!(
            policy
                .preview(20, 100, 480, 120, true, false)
                .unwrap()
                .after,
            40
        );
        assert!(
            policy
                .preview(20, 100, 480, 120, true, false)
                .unwrap()
                .interrupted
        );
        assert_eq!(
            policy.preview(0, 100, 480, 480, true, false).unwrap().after,
            0
        );
        let guards = [id("player"), id("companion")];
        assert_eq!(camp_rest_minutes(150, 60, &guards, guards[0]), 60);
        assert_eq!(camp_rest_minutes(150, 60, &guards, guards[1]), 90);
    }

    #[test]
    fn completed_rest_uses_simulation_clock_and_reopens_after_save() {
        let policy = CampRecoveryPolicy {
            version: 1,
            vitality_per_hour: 10,
            untreated_serious_wound_cap_percent: 70,
            serious_wound_below_percent: 30,
            danger_radius_m: 10,
            guard_turn_minutes: 0,
        };
        let simulation = SimulationDefinition {
            clock: crate::SimulationClockDefinition {
                start_day: 0,
                start_minute: 22 * 60,
                milliseconds_per_minute: 1,
            },
            party_combat: Some(PartyCombatDefinition {
                camp: Some(policy),
                ..PartyCombatDefinition::default()
            }),
            ..SimulationDefinition::default()
        };
        let mut source = base_document();
        source.actors.push(fixture_actor(
            "companion",
            ActorRole::Friendly,
            Vec3::new(1.0, 0.0, 0.0),
            100,
            0,
        ));
        let document = source.with_simulation_definition(Some(simulation)).unwrap();
        let mut game = session(document.clone());
        let player = id("player");
        assert!(
            issue(
                &mut game,
                "rest-npc",
                id("companion"),
                GameAction::BeginLongRest {
                    duration_minutes: 480
                }
            )
            .is_err()
        );
        issue(
            &mut game,
            "rest-start",
            player,
            GameAction::BeginLongRest {
                duration_minutes: 480,
            },
        )
        .unwrap();
        assert!(
            issue(
                &mut game,
                "rest-too-early",
                player,
                GameAction::FinishLongRest
            )
            .is_err()
        );
        let frame = crate::PhysicsFrame {
            source_hash: game.source_hash(),
            tick: 1,
            simulation_step_ns: Some(480_000_000),
            actors: game
                .state
                .actors
                .iter()
                .map(|(&actor, state)| crate::ActorObservation {
                    actor,
                    position: state.position,
                })
                .collect(),
            objects: vec![],
            contacts: vec![],
            heat: vec![],
            danger: vec![],
        };
        game.advance_frame(&frame).unwrap();
        assert_eq!(game.long_rest_progress(player), Some((480, 480)));
        issue(&mut game, "rest-finish", player, GameAction::FinishLongRest).unwrap();
        assert!(game.long_rest_window(player));
        assert!(issue(&mut game, "rest-replay", player, GameAction::FinishLongRest).is_err());
        let bytes = game.save_bytes().unwrap();
        let resumed =
            GameSession::resume(document, ContentHash::from_bytes([23; 32]), &bytes, false)
                .unwrap();
        assert!(resumed.long_rest_window(player));
        let clock = &resumed.document().simulation.as_ref().unwrap().clock;
        let now = resumed.state().simulation.as_ref().unwrap().elapsed_ns;
        let moment = clock.moment_at(now).unwrap();
        assert_eq!((moment.day, moment.hour, moment.minute), (1, 6, 0));
    }

    #[test]
    fn serialized_rescue_keeps_deadline_and_cannot_raise_the_dead() {
        let actor = id("companion");
        let original = RescueRecord::downed(actor, 100, 50).unwrap();
        let bytes = serde_json::to_vec(&original).unwrap();
        let mut restored: RescueRecord = serde_json::from_slice(&bytes).unwrap();
        restored.observe_time(149);
        assert_eq!(restored.phase, RescuePhase::Downed { deadline_ns: 150 });
        assert!(restored.raise().is_err());
        restored.observe_time(150);
        assert_eq!(restored.phase, RescuePhase::Dead);
        assert!(restored.stabilize(150).is_err());
        assert!(restored.raise().is_err());
        let mut stabilized = original;
        stabilized.stabilize(149).unwrap();
        stabilized.observe_time(500);
        stabilized.raise().unwrap();
        assert_eq!(stabilized.phase, RescuePhase::Recovered);
    }

    #[test]
    fn rescue_changes_only_the_authored_direction_and_survives_reload() {
        let mut document = tactical_fixture();
        document.profile.attack_damage = 100;
        let companion = id("companion");
        let player = id("player");
        let mut rules = document.party_combat_rules().unwrap().clone();
        rules.rescue = Some(RescuePolicy {
            version: 1,
            duration_ms: 60_000,
            raised_vitality: 10,
        });
        rules.companion_relations = vec![
            CompanionRelationRule {
                observer: companion,
                subject: player,
                initial: None,
                rescue_delta: 8,
                visible: true,
            },
            CompanionRelationRule {
                observer: player,
                subject: companion,
                initial: Some(12),
                rescue_delta: 5,
                visible: true,
            },
        ];
        document = document.with_party_combat_definition(Some(rules)).unwrap();
        let mut game = session(document.clone());
        assert_eq!(game.companion_relation(companion, player), None);
        assert_eq!(game.companion_relation(player, companion), Some(12));
        issue(
            &mut game,
            "knock-down",
            id("target"),
            GameAction::Attack { target: companion },
        )
        .unwrap();
        assert!(matches!(
            game.rescue_phase(companion),
            Some(RescuePhase::Downed { .. })
        ));
        issue(
            &mut game,
            "stabilize",
            player,
            GameAction::Stabilize { target: companion },
        )
        .unwrap();
        issue(
            &mut game,
            "raise",
            player,
            GameAction::Raise { target: companion },
        )
        .unwrap();
        assert_eq!(game.companion_relation(companion, player), Some(8));
        assert_eq!(game.companion_relation(player, companion), Some(12));
        let bytes = game.save_bytes().unwrap();
        let resumed =
            GameSession::resume(document, ContentHash::from_bytes([23; 32]), &bytes, false)
                .unwrap();
        assert_eq!(resumed.companion_relation(companion, player), Some(8));
        assert_eq!(resumed.companion_relation(player, companion), Some(12));
    }

    #[test]
    fn threat_counts_only_confirmed_effective_enemy_damage() {
        let game = session(combat_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        let rules = threat_rules();
        let events = game
            .observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("player"), id("enemy"), true, 10),
            )
            .unwrap();
        assert_eq!(
            events,
            vec![PartyCombatEvent::ThreatRaised {
                enemy: id("enemy"),
                attacker: id("player"),
                amount: 10,
                total: 10,
            }]
        );
        assert_eq!(combat.threat_of(id("enemy"), id("player")), 10);
        assert!(
            game.observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("player"), id("enemy"), false, 10),
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(combat.threat_of(id("enemy"), id("player")), 10);
        assert!(
            game.observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("enemy"), id("player"), true, 10),
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(combat.threat_of(id("player"), id("enemy")), 0);
    }

    #[test]
    fn threat_target_selection_uses_descending_threat_then_candidate_order() {
        let game = GameSession::new_cooperative(
            combat_document(),
            ContentHash::from_bytes([23; 32]),
            id("guest"),
            Vec3::new(1.5, 0.0, 0.0),
        )
        .unwrap();
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        let rules = threat_rules();
        game.observe_confirmed_damage(
            &mut state,
            &mut combat,
            &rules,
            hit(id("player"), id("enemy"), true, 10),
        )
        .unwrap();
        game.observe_confirmed_damage(
            &mut state,
            &mut combat,
            &rules,
            hit(id("guest"), id("enemy"), true, 30),
        )
        .unwrap();
        assert_eq!(
            game.select_threat_target(
                &state,
                &combat,
                &rules,
                id("enemy"),
                &[id("player"), id("guest")],
            ),
            Some(id("guest"))
        );
        combat
            .threat
            .get_mut(&id("enemy"))
            .unwrap()
            .insert(id("guest"), 10);
        assert_eq!(
            game.select_threat_target(
                &state,
                &combat,
                &rules,
                id("enemy"),
                &[id("player"), id("guest")],
            ),
            Some(id("player"))
        );
        assert_eq!(
            game.select_threat_target(
                &state,
                &combat,
                &rules,
                id("enemy"),
                &[id("guest"), id("player")],
            ),
            Some(id("guest"))
        );
        state.actors.get_mut(&id("player")).unwrap().vitality = 0;
        assert_eq!(
            game.select_threat_target(
                &state,
                &combat,
                &rules,
                id("enemy"),
                &[id("player"), id("guest")],
            ),
            Some(id("guest"))
        );
        state.actors.get_mut(&id("guest")).unwrap().position = Vec3::new(50.0, 0.0, 0.0);
        assert_eq!(
            game.select_threat_target(
                &state,
                &combat,
                &rules,
                id("enemy"),
                &[id("player"), id("guest")],
            ),
            None
        );
    }

    #[test]
    fn counterattack_targets_the_highest_present_threat_even_when_another_player_hits() {
        let player = id("player");
        let guest = id("guest");
        let enemy = id("enemy");
        let mut game = GameSession::new_cooperative(
            combat_document(),
            ContentHash::from_bytes([23; 32]),
            guest,
            Vec3::new(1.5, 0.0, 0.0),
        )
        .unwrap();
        game.declare_zone_presence(crate::EncounterPresence::from_seats(vec![player, guest]))
            .unwrap();
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        let rules = counter_rules(1);
        game.observe_confirmed_damage(
            &mut state,
            &mut combat,
            &rules,
            hit(player, enemy, true, 30),
        )
        .unwrap();
        let before = state.actors[&player].vitality;
        let events = game
            .observe_confirmed_damage(&mut state, &mut combat, &rules, hit(guest, enemy, true, 5))
            .unwrap();
        assert!(events.iter().any(|event| matches!(event, PartyCombatEvent::Counterattacked { attacker, .. } if *attacker == player)));
        assert!(state.actors[&player].vitality < before);
        assert_eq!(state.actors[&guest].vitality, 100);
    }

    #[test]
    fn counterattack_follows_the_explicit_hit_rhythm_without_randomness() {
        let game = session(combat_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        let rules = counter_rules(2);
        let first = game
            .observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("player"), id("enemy"), true, 5),
            )
            .unwrap();
        assert_eq!(
            first,
            vec![PartyCombatEvent::ThreatRaised {
                enemy: id("enemy"),
                attacker: id("player"),
                amount: 5,
                total: 5,
            }]
        );
        let second = game
            .observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("player"), id("enemy"), true, 5),
            )
            .unwrap();
        assert_eq!(
            second,
            vec![
                PartyCombatEvent::ThreatRaised {
                    enemy: id("enemy"),
                    attacker: id("player"),
                    amount: 5,
                    total: 10,
                },
                PartyCombatEvent::Counterattacked {
                    enemy: id("enemy"),
                    attacker: id("player"),
                    amount: 15,
                    eligible_targets: vec![id("player")],
                },
            ]
        );
        assert_eq!(state.actors.get(&id("player")).unwrap().vitality, 85);
        assert_eq!(state.actors.get(&id("enemy")).unwrap().stamina, 95);
        for _ in 0..2 {
            game.observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("player"), id("enemy"), true, 5),
            )
            .unwrap();
        }
        assert_eq!(state.actors.get(&id("player")).unwrap().vitality, 70);
        assert_eq!(state.actors.get(&id("enemy")).unwrap().stamina, 90);
        state.actors.get_mut(&id("enemy")).unwrap().stamina = 4;
        for _ in 0..2 {
            game.observe_confirmed_damage(
                &mut state,
                &mut combat,
                &rules,
                hit(id("player"), id("enemy"), true, 5),
            )
            .unwrap();
        }
        assert_eq!(state.actors.get(&id("player")).unwrap().vitality, 70);
        assert_eq!(state.actors.get(&id("enemy")).unwrap().stamina, 4);
    }

    #[test]
    fn dead_player_cannot_act_and_returns_to_the_authored_place_without_rewards() {
        let game = session(combat_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        let inventory = state.actors.get(&id("player")).unwrap().inventory.clone();
        let quests = state.quests.clone();
        state.actors.get_mut(&id("player")).unwrap().vitality = 0;
        assert!(!can_act(&state, id("player")));
        let events = game
            .resolve_death_return(&mut state, &mut combat, &place_return_rules(40))
            .unwrap();
        assert_eq!(
            events,
            vec![
                PartyCombatEvent::ActorDefeated {
                    actor: id("player"),
                },
                PartyCombatEvent::ActorReturned {
                    actor: id("player"),
                    anchor: ReturnAnchor::Place { place: id("camp") },
                    vitality: 40,
                },
            ]
        );
        let restored = state.actors.get(&id("player")).unwrap();
        assert_eq!(restored.vitality, 40);
        assert_eq!(restored.position, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(restored.inventory, inventory);
        assert_eq!(state.quests, quests);
        assert!(can_act(&state, id("player")));
        assert!(
            game.resolve_death_return(&mut state, &mut combat, &place_return_rules(40))
                .unwrap()
                .is_empty()
        );
        state.actors.get_mut(&id("player")).unwrap().vitality = 0;
        game.resolve_death_return(&mut state, &mut combat, &place_return_rules(500))
            .unwrap();
        assert_eq!(state.actors.get(&id("player")).unwrap().vitality, 100);
    }

    #[test]
    fn party_return_uses_the_nearest_living_member_and_never_duplicates_items() {
        let document = combat_document();
        let mut game = GameSession::new_cooperative_party(
            document,
            ContentHash::from_bytes([24; 32]),
            &[(id("guest"), Vec3::new(2.0, 0.0, 0.0))],
        )
        .unwrap();
        game.declare_zone_presence(crate::EncounterPresence::from_seats(vec![
            id("player"),
            id("guest"),
        ]))
        .unwrap();
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        let player_inventory = state.actors.get(&id("player")).unwrap().inventory.clone();
        let guest_inventory = state.actors.get(&id("guest")).unwrap().inventory.clone();
        state.actors.get_mut(&id("player")).unwrap().vitality = 0;
        let rules = PartyCombatDefinition {
            death_return: Some(DeathReturnDefinition {
                anchor: ReturnAnchor::Party,
                vitality: 30,
            }),
            ..PartyCombatDefinition::default()
        };
        let events = game
            .resolve_death_return(&mut state, &mut combat, &rules)
            .unwrap();
        assert_eq!(
            events.last(),
            Some(&PartyCombatEvent::ActorReturned {
                actor: id("player"),
                anchor: ReturnAnchor::Party,
                vitality: 30,
            })
        );
        assert_eq!(
            state.actors.get(&id("player")).unwrap().position,
            Vec3::new(2.0, 0.0, 0.0)
        );
        assert_eq!(
            state.actors.get(&id("player")).unwrap().inventory,
            player_inventory
        );
        assert_eq!(
            state.actors.get(&id("guest")).unwrap().inventory,
            guest_inventory
        );
        let mut all_dead = game.state().clone();
        all_dead.actors.get_mut(&id("player")).unwrap().vitality = 0;
        all_dead.actors.get_mut(&id("guest")).unwrap().vitality = 0;
        let events = game
            .resolve_death_return(&mut all_dead, &mut PartyCombatState::default(), &rules)
            .unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, PartyCombatEvent::ActorDefeated { .. }))
                .count(),
            2
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, PartyCombatEvent::ActorReturned { .. }))
                .count(),
            2
        );
        assert_eq!(all_dead.actors[&id("player")].position, Vec3::ZERO);
        assert_eq!(
            all_dead.actors[&id("guest")].position,
            Vec3::new(2.0, 0.0, 0.0)
        );
        assert_eq!(all_dead.actors[&id("player")].vitality, 30);
        assert_eq!(all_dead.actors[&id("guest")].vitality, 30);
    }

    #[test]
    fn pending_cast_defers_costs_and_interruption_leaves_them_untouched() {
        let game = session(cast_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        let rules = cast_rules(1_500);
        let events = game
            .begin_pending_cast(&mut state, &mut combat, &rules, &heal_request())
            .unwrap()
            .expect("cast time is authored");
        let cast = combat.pending_for(id("player")).copied().unwrap();
        assert_eq!(events, vec![PartyCombatEvent::CastStarted { cast }]);
        assert_eq!(cast.started_at_ns, 0);
        assert_eq!(cast.ends_at_ns, 1_500_000_000);
        assert_eq!(state.actors.get(&id("player")).unwrap().stamina, 100);
        assert_eq!(
            state
                .actors
                .get(&id("player"))
                .unwrap()
                .inventory
                .get(&id("herb")),
            Some(&1)
        );
        assert!(state.simulation.as_ref().unwrap().effects.is_empty());
        assert!(GameSession::interrupt_pending_cast(&mut combat, id("enemy"), cast.id).is_err());
        assert!(
            GameSession::interrupt_pending_cast(&mut combat, id("player"), id("other")).is_err()
        );
        assert_eq!(
            GameSession::interrupt_pending_cast(&mut combat, id("player"), cast.id).unwrap(),
            PartyCombatEvent::CastInterrupted {
                cast,
                reason: CastInterruptReason::ActorInterrupted,
            }
        );
        assert!(combat.pending_casts.is_empty());
        assert_eq!(state.actors.get(&id("player")).unwrap().stamina, 100);
        assert_eq!(
            state
                .actors
                .get(&id("player"))
                .unwrap()
                .inventory
                .get(&id("herb")),
            Some(&1)
        );
        assert_eq!(state.actors.get(&id("player")).unwrap().vitality, 100);
        assert!(state.simulation.as_ref().unwrap().effects.is_empty());
    }

    #[test]
    fn zero_cast_time_keeps_the_immediate_ability_path_unchanged() {
        let game = session(cast_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        state.actors.get_mut(&id("player")).unwrap().vitality = 50;
        assert!(
            game.begin_pending_cast(
                &mut state,
                &mut combat,
                &PartyCombatDefinition::default(),
                &heal_request(),
            )
            .unwrap()
            .is_none()
        );
        assert!(combat.pending_casts.is_empty());
        let events = game
            .apply_ability(&mut state, &heal_request(), id("heal"), id("player"))
            .unwrap();
        assert!(matches!(
            events.first(),
            Some(GameplayEvent::AbilityUsed { .. })
        ));
        assert!(events.iter().any(|event| matches!(
            event,
            GameplayEvent::Healed {
                target,
                amount: 25
            } if *target == id("player")
        )));
        assert_eq!(state.actors.get(&id("player")).unwrap().stamina, 93);
        assert!(
            !state
                .actors
                .get(&id("player"))
                .unwrap()
                .inventory
                .contains_key(&id("herb"))
        );
    }

    #[test]
    fn due_cast_completes_once_after_its_explicit_end_and_survives_a_roundtrip() {
        let game = session(cast_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        state.actors.get_mut(&id("player")).unwrap().vitality = 50;
        let rules = cast_rules(1_000);
        game.begin_pending_cast(&mut state, &mut combat, &rules, &heal_request())
            .unwrap()
            .unwrap();
        assert!(PartyCombatState::take_due_casts(&state, &mut combat).is_empty());
        state.simulation.as_mut().unwrap().elapsed_ns = 1_000_000_000;
        let bytes = serde_json::to_vec(&combat).unwrap();
        let mut combat: PartyCombatState = serde_json::from_slice(&bytes).unwrap();
        let due = PartyCombatState::take_due_casts(&state, &mut combat);
        assert_eq!(due.len(), 1);
        assert!(combat.pending_casts.is_empty());
        let completion = game.complete_cast(&mut state, &due[0]).unwrap();
        assert_eq!(
            completion.event,
            PartyCombatEvent::CastCompleted { cast: due[0] }
        );
        assert!(
            completion
                .events
                .iter()
                .any(|event| matches!(event, GameplayEvent::Healed { amount: 25, .. }))
        );
        assert_eq!(state.actors.get(&id("player")).unwrap().stamina, 93);
        assert!(
            !state
                .actors
                .get(&id("player"))
                .unwrap()
                .inventory
                .contains_key(&id("herb"))
        );
        assert_eq!(
            GameSession::completion_command_id(&due[0]),
            GameSession::completion_command_id(&due[0])
        );
        let mut early = state.clone();
        early.simulation.as_mut().unwrap().elapsed_ns = 999_999_999;
        assert!(game.complete_cast(&mut early, &due[0]).is_err());
    }

    #[test]
    fn death_interrupts_the_victim_pending_cast_without_any_debit() {
        let game = session(cast_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        let rules = PartyCombatDefinition {
            cast_times: BTreeMap::from([(id("heal"), 1_000)]),
            death_return: Some(DeathReturnDefinition {
                anchor: ReturnAnchor::Place { place: id("camp") },
                vitality: 20,
            }),
            ..PartyCombatDefinition::default()
        };
        game.begin_pending_cast(&mut state, &mut combat, &rules, &heal_request())
            .unwrap()
            .unwrap();
        state.actors.get_mut(&id("player")).unwrap().vitality = 0;
        let events = game
            .resolve_death_return(&mut state, &mut combat, &rules)
            .unwrap();
        assert!(matches!(
            events.first(),
            Some(PartyCombatEvent::CastInterrupted {
                reason: CastInterruptReason::ActorDefeated,
                ..
            })
        ));
        assert!(combat.pending_casts.is_empty());
        assert_eq!(state.actors.get(&id("player")).unwrap().stamina, 100);
        assert_eq!(
            state
                .actors
                .get(&id("player"))
                .unwrap()
                .inventory
                .get(&id("herb")),
            Some(&1)
        );
    }

    #[test]
    fn authored_rules_and_saved_state_validate_their_references_and_bounds() {
        let document = cast_document();
        let game = session(document.clone());
        let rules = PartyCombatDefinition {
            threat: Some(ThreatDefinition::default()),
            counterattack: Some(CounterattackDefinition { every_hits: 2 }),
            death_return: Some(DeathReturnDefinition {
                anchor: ReturnAnchor::Place { place: id("camp") },
                vitality: 30,
            }),
            cast_times: BTreeMap::from([(id("heal"), 1_000)]),
            ..PartyCombatDefinition::default()
        };
        rules.validate(&document).unwrap();
        let mut bad = rules.clone();
        bad.counterattack = Some(CounterattackDefinition { every_hits: 0 });
        assert!(bad.validate(&document).is_err());
        let mut bad = rules.clone();
        bad.death_return = Some(DeathReturnDefinition {
            anchor: ReturnAnchor::Place {
                place: id("missing"),
            },
            vitality: 30,
        });
        assert!(bad.validate(&document).is_err());
        let mut bad = rules.clone();
        bad.cast_times = BTreeMap::from([(id("missing"), 10)]);
        assert!(bad.validate(&document).is_err());
        let mut bad = rules.clone();
        bad.cast_times = BTreeMap::from([(id("heal"), MAX_CAST_TIME_MS + 1)]);
        assert!(bad.validate(&document).is_err());

        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        game.begin_pending_cast(&mut state, &mut combat, &rules, &heal_request())
            .unwrap()
            .unwrap();
        combat.validate(&document, &state, &rules).unwrap();
        state.actors.get_mut(&id("player")).unwrap().vitality = 0;
        assert!(combat.validate(&document, &state, &rules).is_err());
    }

    #[test]
    fn empty_state_and_default_rule_keep_their_previous_serialized_shape() {
        assert_eq!(
            serde_json::to_value(PartyCombatState::default()).unwrap(),
            json!({})
        );
        assert_eq!(
            serde_json::from_value::<PartyCombatState>(json!({})).unwrap(),
            PartyCombatState::default()
        );
        assert_eq!(
            serde_json::to_value(PartyCombatDefinition::default()).unwrap(),
            json!({"version": PARTY_COMBAT_VERSION})
        );
    }

    #[test]
    fn a_physics_defeat_resolves_the_pending_cast_and_return_once() {
        let mut rules = cast_rules(1_000);
        rules.death_return = place_return_rules(40).death_return;
        let mut game = session(
            cast_document()
                .with_party_combat_definition(Some(rules))
                .unwrap(),
        );
        give_herb(&mut game.state);
        let observation = crate::ActionObservation {
            line_of_sight: true,
            ..Default::default()
        };
        game.execute(&heal_request(), observation).unwrap();
        let player = id("player");
        game.state.actors.get_mut(&player).unwrap().vitality = 0;
        assert_eq!(game.defeated_players_requiring_recovery(), vec![player]);
        let request = game.defeat_recovery_request(player);
        let receipt = game.execute(&request, observation).unwrap();
        assert!(receipt.events.iter().any(|event| matches!(
            event,
            GameplayEvent::PartyCombat {
                event: PartyCombatEvent::CastInterrupted {
                    reason: CastInterruptReason::ActorDefeated,
                    ..
                }
            }
        )));
        assert_eq!(game.state.actors[&player].vitality, 40);
        assert_eq!(game.state.actors[&player].inventory[&id("herb")], 1);
        assert!(game.pending_casts().is_empty());
        assert!(game.defeated_players_requiring_recovery().is_empty());
        assert_eq!(game.execute(&request, observation).unwrap(), receipt);
    }

    #[test]
    fn unknown_actor_or_missing_ability_is_refused_without_mutation() {
        let game = session(cast_document());
        let mut state = game.state().clone();
        let mut combat = PartyCombatState::default();
        give_herb(&mut state);
        let before = state.actors.get(&id("player")).unwrap().clone();
        assert!(
            game.begin_pending_cast(
                &mut state,
                &mut combat,
                &cast_rules(1_000),
                &GameRequest {
                    command_id: CommandId::deterministic("party-combat/cast/missing"),
                    expected_sequence: 0,
                    actor: id("missing"),
                    action: GameAction::UseAbility {
                        ability: id("heal"),
                        target: id("player"),
                    },
                },
            )
            .is_err()
        );
        assert_eq!(state.actors.get(&id("player")).unwrap(), &before);
        assert!(combat.pending_casts.is_empty());
        assert!(
            game.begin_pending_cast(
                &mut state,
                &mut combat,
                &cast_rules(1_000),
                &GameRequest {
                    command_id: CommandId::deterministic("party-combat/cast/no-ability"),
                    expected_sequence: 0,
                    actor: id("player"),
                    action: GameAction::UseAbility {
                        ability: id("missing"),
                        target: id("player"),
                    },
                },
            )
            .is_err()
        );
        assert_eq!(state.actors.get(&id("player")).unwrap(), &before);
        assert!(combat.pending_casts.is_empty());
    }
}

pub(crate) fn environmental_receipt(receipt: &crate::GameReceipt, actor: EntityId) -> bool {
    matches!(receipt.request.action,GameAction::RecoverDefeated) && receipt.request.actor==actor
        && receipt.request.command_id==CommandId::deterministic(format!("party-combat/recover/{actor}/{}",receipt.tick))
        && receipt.events.iter().filter(|e|matches!(e,GameplayEvent::RescueDied{actor:id}|GameplayEvent::RescueDowned{actor:id,..} if *id==actor)).count()==1
}
