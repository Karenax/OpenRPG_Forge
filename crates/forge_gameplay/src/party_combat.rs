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
            cast_times: BTreeMap::new(),
        }
    }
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
                    && (rules.death_return.is_some() || combat.pending_casts.contains_key(actor))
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
