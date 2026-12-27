//! Prepared lot D checks reconstruct timed effects and encounter resources.
use crate::experience::share_experience;
use crate::party_combat::{CastInterruptReason, PartyCombatEvent, PendingCast};
use crate::temporal::{
    AbilityDefinition, AbilityEffect, ActiveEffect, CalendarEventDefinition, EffectEndReason,
    EncounterActivation, EncounterRearm, ExperienceAward, MAX_ACTIVE_EFFECTS,
    MAX_ENCOUNTER_ACTIVATIONS, MAX_SIMULATION_EVENTS_PER_STEP, MAX_SIMULATION_STEP_NS,
    SimulationDefinition, SimulationState,
};
use crate::{ActorRole, GameAction, GameSession, GameplayError, GameplayEvent};
use forge_core::EntityId;
use std::collections::{BTreeMap, BTreeSet};

fn invalid(reason: impl Into<String>) -> GameplayError {
    GameplayError::IncompatibleSave(format!("simulation: {}", reason.into()))
}

fn temporal_event(event: &GameplayEvent) -> bool {
    matches!(
        event,
        GameplayEvent::AbilityUsed { .. }
            | GameplayEvent::Healed { .. }
            | GameplayEvent::TimedEffectApplied { .. }
            | GameplayEvent::TimedEffectEnded { .. }
            | GameplayEvent::CalendarTriggered { .. }
            | GameplayEvent::EncounterActivated { .. }
            | GameplayEvent::ExperienceAwarded { .. }
            | GameplayEvent::PartyCombat { .. }
    )
}

fn timed_event(event: &GameplayEvent) -> bool {
    matches!(
        event,
        GameplayEvent::TimedEffectApplied { .. } | GameplayEvent::TimedEffectEnded { .. }
    )
}

impl GameSession {
    pub(crate) fn temporal_event_valid(&self, event: &GameplayEvent) -> bool {
        match *event {
            GameplayEvent::AbilityUsed { ability, target } => {
                self.document
                    .simulation
                    .as_ref()
                    .is_some_and(|simulation| simulation.ability(ability).is_some())
                    && self.document.actor(target).is_some()
            }
            GameplayEvent::Healed { target, amount } => {
                amount > 0
                    && self
                        .document
                        .actor(target)
                        .is_some_and(|actor| amount <= actor.max_vitality)
            }
            GameplayEvent::TimedEffectApplied { ref effect } => {
                self.document
                    .simulation
                    .as_ref()
                    .and_then(|simulation| simulation.effect(effect.effect))
                    .is_some_and(|definition| {
                        effect.expires_at_ns.checked_sub(effect.applied_at_ns)
                            == Some(u64::from(definition.duration_ms) * 1_000_000)
                    })
                    && self.document.actor(effect.target).is_some()
            }
            GameplayEvent::TimedEffectEnded { .. } => self.document.simulation.is_some(),
            GameplayEvent::CalendarTriggered { event, .. } => self
                .document
                .simulation
                .as_ref()
                .is_some_and(|simulation| simulation.event(event).is_some()),
            GameplayEvent::EncounterActivated { ref activation } => self
                .document
                .simulation
                .as_ref()
                .is_some_and(|simulation| simulation.encounter(activation.encounter).is_some()),
            GameplayEvent::ExperienceAwarded { ref award } => self.experience_award_valid(award),
            GameplayEvent::PartyCombat { ref event } => self.party_combat_event_valid(event),
            _ => false,
        }
    }

    pub(crate) fn validate_simulation_state(&self) -> Result<(), GameplayError> {
        if self
            .state
            .contacts
            .values()
            .flat_map(|contact| &contact.events)
            .any(temporal_event)
        {
            return Err(invalid(
                "temporal consequences outside the physics/action authority",
            ));
        }
        let Some(definitions) = &self.document.simulation else {
            if self.state.simulation.is_some()
                || self.state.actors.values().any(|actor| !actor.active)
                || self.state.receipts.iter().any(|receipt| {
                    receipt.simulation_time_ns.is_some()
                        || receipt.events.iter().any(temporal_event)
                })
                || self.state.last_frame.as_ref().is_some_and(|frame| {
                    frame.frame.simulation_step_ns.is_some()
                        || frame.events.iter().any(temporal_event)
                })
            {
                return Err(invalid("temporal state without authored definitions"));
            }
            // Handover between zones without simulation still keeps a valid XP ledger.
            self.validate_progression_transfers()?;
            return self.validate_experience_balances();
        };
        let current = self
            .state
            .simulation
            .as_ref()
            .ok_or_else(|| invalid("simulation state is absent"))?;
        if current.effects.len() > MAX_ACTIVE_EFFECTS
            || current.activations.len() > MAX_ENCOUNTER_ACTIVATIONS
            || current.elapsed_ns < self.state.tick
            || current.elapsed_ns > self.state.tick.saturating_mul(MAX_SIMULATION_STEP_NS)
        {
            return Err(invalid("simulation time or state quota is invalid"));
        }
        self.validate_action_times(current.elapsed_ns)?;
        self.validate_encounter_records(definitions, current)?;
        self.validate_experience_ledger(definitions, current)?;
        self.validate_party_combat(definitions, current)?;
        self.validate_temporal_actor_resources(definitions, current)?;
        let expected = self.rebuild_effects_at(current.elapsed_ns, self.state.tick)?;
        if expected != current.effects {
            return Err(invalid(
                "active effects differ from retained ability/cancel receipts",
            ));
        }
        self.validate_last_simulation_frame(definitions, current)
    }

    fn validate_action_times(&self, now: u64) -> Result<(), GameplayError> {
        let mut previous = None;
        for receipt in &self.state.receipts {
            let time = receipt
                .simulation_time_ns
                .ok_or_else(|| invalid("action is missing its simulation time"))?;
            if time > now
                || time < receipt.tick
                || time > receipt.tick.saturating_mul(MAX_SIMULATION_STEP_NS)
                || (receipt.tick == self.state.tick && time != now)
            {
                return Err(invalid("action time is outside its observed tick"));
            }
            if let Some((tick, before)) = previous
                && ((tick == receipt.tick && before != time)
                    || (tick < receipt.tick && before >= time))
            {
                return Err(invalid("action times are not monotone"));
            }
            previous = Some((receipt.tick, time));
        }
        Ok(())
    }

    fn validate_encounter_records(
        &self,
        definitions: &SimulationDefinition,
        current: &SimulationState,
    ) -> Result<(), GameplayError> {
        let minute = definitions
            .clock
            .nanoseconds_per_minute()
            .ok_or_else(|| invalid("invalid minute duration"))?;
        let mut seen = BTreeSet::new();
        let mut latest = BTreeMap::<EntityId, &EncounterActivation>::new();
        let mut previous = None;
        for activation in &current.activations {
            let encounter = definitions
                .encounter(activation.encounter)
                .ok_or_else(|| invalid("encounter source is absent"))?;
            let event = definitions
                .event(activation.event)
                .ok_or_else(|| invalid("encounter event is absent"))?;
            let scheduled = occurrence_time(event, minute, activation.cycle)?;
            if encounter.event != activation.event
                || activation.scheduled_ns != scheduled
                || activation.elapsed_ns < scheduled
                || activation.elapsed_ns - scheduled > MAX_SIMULATION_STEP_NS
                || activation.elapsed_ns > current.elapsed_ns
                || activation.tick == 0
                || activation.tick > self.state.tick
                || activation.elapsed_ns < activation.tick
                || activation.elapsed_ns > activation.tick.saturating_mul(MAX_SIMULATION_STEP_NS)
                || !seen.insert((activation.encounter, activation.cycle))
            {
                return Err(invalid("encounter occurrence/cause is invalid"));
            }
            if let Some((tick, time)) = previous
                && (activation.tick < tick
                    || activation.elapsed_ns < time
                    || (activation.tick == tick && activation.elapsed_ns != time))
            {
                return Err(invalid("encounter chronology is invalid"));
            }
            previous = Some((activation.tick, activation.elapsed_ns));
            let expected: BTreeSet<_> = encounter.participants.iter().copied().collect();
            if activation
                .previous_vitality
                .keys()
                .copied()
                .collect::<BTreeSet<_>>()
                != expected
            {
                return Err(invalid(
                    "encounter participant snapshot differs from its definition",
                ));
            }
            for (actor, vitality) in &activation.previous_vitality {
                if self
                    .document
                    .actor(*actor)
                    .is_none_or(|actor| *vitality > actor.max_vitality)
                {
                    return Err(invalid("encounter snapshot vitality is invalid"));
                }
            }
            if let Some(before) = latest.insert(activation.encounter, activation) {
                let EncounterRearm::AfterDefeat { cooldown_minutes } = encounter.rearm else {
                    return Err(invalid("one-shot encounter repeated"));
                };
                let ready_at = u64::from(cooldown_minutes)
                    .checked_mul(minute)
                    .and_then(|delay| before.elapsed_ns.checked_add(delay))
                    .ok_or_else(|| invalid("encounter cooldown overflow"))?;
                if activation.cycle <= before.cycle
                    || activation.elapsed_ns < ready_at
                    || activation
                        .previous_vitality
                        .values()
                        .any(|vitality| *vitality != 0)
                {
                    return Err(invalid("encounter rearmed before defeat or cooldown"));
                }
            } else if activation
                .previous_vitality
                .iter()
                .any(|(actor, vitality)| {
                    self.document
                        .actor(*actor)
                        .is_none_or(|actor| *vitality != actor.max_vitality)
                })
            {
                return Err(invalid(
                    "initial encounter snapshot differs from absent participants",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn experience_award_valid(&self, award: &ExperienceAward) -> bool {
        let Some(definitions) = &self.document.simulation else {
            return false;
        };
        let Some(encounter) = definitions.encounter(award.encounter) else {
            return false;
        };
        let reward = definitions
            .encounter_experience
            .get(&award.encounter)
            .copied()
            .unwrap_or(0);
        if reward == 0
            || award.reward != reward
            || award.recipients.len() != award.shares.len()
            || encounter.participants.is_empty()
        {
            return false;
        }
        let mut unique = BTreeSet::new();
        if award.recipients.iter().any(|recipient| {
            !unique.insert(*recipient)
                || self
                    .document
                    .actor(*recipient)
                    .is_none_or(|actor| actor.role != ActorRole::Player)
        }) {
            return false;
        }
        if award.recipients.is_empty() {
            return award.shares.is_empty();
        }
        award.shares.iter().all(|share| *share > 0)
            && award.shares == share_experience(award.reward, award.recipients.len())
    }

    fn validate_experience_ledger(
        &self,
        definitions: &SimulationDefinition,
        current: &SimulationState,
    ) -> Result<(), GameplayError> {
        self.validate_experience_awards(definitions, current)?;
        self.validate_progression_transfers()?;
        self.validate_experience_balances()
    }

    fn validate_experience_awards(
        &self,
        definitions: &SimulationDefinition,
        current: &SimulationState,
    ) -> Result<(), GameplayError> {
        let activations: BTreeSet<_> = current
            .activations
            .iter()
            .map(|activation| (activation.encounter, activation.cycle))
            .collect();
        let mut seen = BTreeSet::new();
        for award in &current.awards {
            if !self.experience_award_valid(award)
                || !activations.contains(&(award.encounter, award.cycle))
                || !seen.insert((award.encounter, award.cycle))
            {
                return Err(invalid(
                    "experience award is invalid, duplicated, or has no activation",
                ));
            }
        }
        if self
            .state
            .receipts
            .iter()
            .flat_map(|receipt| &receipt.events)
            .chain(
                self.state
                    .last_frame
                    .iter()
                    .flat_map(|receipt| &receipt.events),
            )
            .any(|event| {
                matches!(
                    event,
                    GameplayEvent::ExperienceAwarded { award }
                        if !current.awards.contains(award)
                )
            })
        {
            return Err(invalid("experience output has no retained award"));
        }
        for activation in &current.activations {
            let Some(encounter) = definitions.encounter(activation.encounter) else {
                continue;
            };
            let reward = definitions
                .encounter_experience
                .get(&activation.encounter)
                .copied()
                .unwrap_or(0);
            if reward != 0
                && !seen.contains(&(activation.encounter, activation.cycle))
                && encounter.participants.iter().all(|participant| {
                    self.state
                        .actors
                        .get(participant)
                        .is_some_and(|actor| actor.vitality == 0)
                })
            {
                return Err(invalid("defeated encounter has no experience award"));
            }
        }
        Ok(())
    }

    fn validate_progression_transfers(&self) -> Result<(), GameplayError> {
        let mut previous = 0;
        for transfer in &self.state.progression_transfers {
            let departing_valid = transfer.origin != self.document.area_id
                || self
                    .document
                    .actor(transfer.departing_actor)
                    .is_some_and(|actor| actor.role == ActorRole::Player);
            let arriving_valid = transfer.destination != self.document.area_id
                || self
                    .document
                    .actor(transfer.arriving_actor)
                    .is_some_and(|actor| actor.role == ActorRole::Player);
            if transfer.sequence == 0
                || transfer.sequence <= previous
                || transfer.origin == transfer.destination
                || (transfer.origin != self.document.area_id
                    && transfer.destination != self.document.area_id)
                || transfer.experience == 0
                || !departing_valid
                || !arriving_valid
            {
                return Err(invalid("campaign progression transfer is invalid"));
            }
            previous = transfer.sequence;
        }
        Ok(())
    }

    fn validate_experience_balances(&self) -> Result<(), GameplayError> {
        let awards: &[ExperienceAward] = self
            .state
            .simulation
            .as_ref()
            .map_or(&[], |simulation| simulation.awards.as_slice());
        for definition in &self.document.actors {
            let state = self
                .state
                .actors
                .get(&definition.id)
                .ok_or_else(|| invalid("experience actor is absent"))?;
            if definition.role != ActorRole::Player {
                if state.experience != 0 {
                    return Err(invalid("experience belongs to a non-player actor"));
                }
                continue;
            }
            let mut expected = 0_u64;
            for award in awards {
                expected = expected.saturating_add(u64::from(award.share_for(definition.id)));
            }
            for transfer in &self.state.progression_transfers {
                if transfer.destination == self.document.area_id
                    && transfer.arriving_actor == definition.id
                {
                    expected = expected.saturating_add(u64::from(transfer.experience));
                }
                if transfer.origin == self.document.area_id
                    && transfer.departing_actor == definition.id
                {
                    expected = expected
                        .checked_sub(u64::from(transfer.experience))
                        .ok_or_else(|| invalid("experience transfers exceed local credits"))?;
                }
            }
            if u64::from(state.experience) != expected {
                return Err(invalid("experience differs from its retained credits"));
            }
        }
        Ok(())
    }

    /// Structural checks for one party combat event before a receipt or save uses it.
    pub(crate) fn party_combat_event_valid(&self, event: &PartyCombatEvent) -> bool {
        let Some(rules) = self.document.party_combat_rules() else {
            return false;
        };
        match event {
            PartyCombatEvent::ThreatRaised {
                enemy,
                attacker,
                amount,
                total,
            } => {
                *amount > 0
                    && *total >= *amount
                    && rules
                        .threat
                        .as_ref()
                        .is_some_and(|threat| *total <= threat.max_per_attacker)
                    && self
                        .document
                        .actor(*enemy)
                        .is_some_and(|actor| actor.role == ActorRole::Enemy)
                    && self
                        .document
                        .actor(*attacker)
                        .is_some_and(|actor| actor.role == ActorRole::Player)
            }
            PartyCombatEvent::Counterattacked {
                enemy,
                attacker,
                amount,
                eligible_targets,
            } => {
                *amount > 0
                    && *amount <= self.document.profile.attack_damage
                    && rules.counterattack.is_some()
                    && eligible_targets.len() <= crate::MAX_COOPERATIVE_PLAYERS
                    && eligible_targets.contains(attacker)
                    && eligible_targets
                        .iter()
                        .copied()
                        .collect::<BTreeSet<_>>()
                        .len()
                        == eligible_targets.len()
                    && eligible_targets.iter().all(|actor| {
                        self.document
                            .actor(*actor)
                            .is_some_and(|definition| definition.role == ActorRole::Player)
                    })
                    && self
                        .document
                        .actor(*enemy)
                        .is_some_and(|actor| actor.role == ActorRole::Enemy)
                    && self
                        .document
                        .actor(*attacker)
                        .is_some_and(|actor| actor.role == ActorRole::Player)
            }
            PartyCombatEvent::CastStarted { cast }
            | PartyCombatEvent::CastCompleted { cast }
            | PartyCombatEvent::CastInterrupted { cast, .. } => {
                self.pending_cast_valid(cast, rules)
            }
            PartyCombatEvent::ActorDefeated { actor } => self
                .document
                .actor(*actor)
                .is_some_and(|actor| actor.role == ActorRole::Player),
            PartyCombatEvent::ActorReturned {
                actor,
                anchor,
                vitality,
            } => {
                let Some(rule) = &rules.death_return else {
                    return false;
                };
                self.document.actor(*actor).is_some_and(|definition| {
                    definition.role == ActorRole::Player
                        && rule.anchor == *anchor
                        && *vitality == rule.vitality.clamp(1, definition.max_vitality.max(1))
                })
            }
        }
    }

    fn pending_cast_valid(&self, cast: &PendingCast, rules: &crate::PartyCombatDefinition) -> bool {
        let duration = u64::from(rules.cast_time_ms(cast.ability)).checked_mul(1_000_000);
        self.document
            .actor(cast.actor)
            .is_some_and(|actor| actor.role == ActorRole::Player)
            && self.document.actor(cast.target).is_some()
            && self
                .document
                .simulation
                .as_ref()
                .is_some_and(|simulation| simulation.ability(cast.ability).is_some())
            && duration.is_some_and(|duration| {
                cast.ends_at_ns.checked_sub(cast.started_at_ns) == Some(duration)
            })
            && cast.id == EntityId::deterministic(format!("party-combat/cast/{}", cast.cause))
    }

    /// Rebuilds threat, hit cadence and pending casts from the retained receipts,
    /// so a save cannot claim a counter, exposure or interruption it never had.
    #[expect(
        clippy::too_many_lines,
        reason = "The complete ordered receipt replay shares a single threat, hit, defeat and cast state."
    )]
    fn validate_party_combat(
        &self,
        definitions: &SimulationDefinition,
        current: &SimulationState,
    ) -> Result<(), GameplayError> {
        if self
            .state
            .contacts
            .values()
            .flat_map(|contact| &contact.events)
            .chain(self.state.last_frame.iter().flat_map(|frame| &frame.events))
            .any(|event| matches!(event, GameplayEvent::PartyCombat { .. }))
        {
            return Err(invalid("party combat event outside an action receipt"));
        }
        match (
            definitions.party_combat.as_ref(),
            current.party_combat.as_ref(),
        ) {
            (None, None) => {
                if self
                    .state
                    .receipts
                    .iter()
                    .any(|receipt| has_party_combat(&receipt.events))
                {
                    return Err(invalid("party combat journal without authored rules"));
                }
                return Ok(());
            }
            (Some(rules), Some(combat)) => combat.validate(&self.document, &self.state, rules)?,
            _ => return Err(invalid("party combat rules and state disagree")),
        }
        let rules = definitions
            .party_combat
            .as_ref()
            .ok_or_else(|| invalid("party combat rules disappeared"))?;
        let combat = current
            .party_combat
            .as_ref()
            .ok_or_else(|| invalid("party combat state disappeared"))?;
        let mut pending: BTreeMap<EntityId, PendingCast> = BTreeMap::new();
        let mut threat: BTreeMap<(EntityId, EntityId), u64> = BTreeMap::new();
        let mut hits: BTreeMap<(EntityId, EntityId), u64> = BTreeMap::new();
        for receipt in &self.state.receipts {
            let action = &receipt.request.action;
            let confirmed = confirmed_damage(self, receipt);
            let defeated: BTreeSet<EntityId> = receipt
                .events
                .iter()
                .filter_map(|event| match event {
                    GameplayEvent::PartyCombat {
                        event: PartyCombatEvent::ActorDefeated { actor },
                    } => Some(*actor),
                    _ => None,
                })
                .collect();
            let lethal_evidence = |actor: EntityId| {
                if matches!(action, GameAction::RecoverDefeated) && receipt.request.actor == actor {
                    return true;
                }
                receipt.events.iter().any(|event| match event {
                    GameplayEvent::Damage {
                        target,
                        contact: true,
                        amount,
                    } => *target == actor && *amount > 0,
                    GameplayEvent::PartyCombat {
                        event: PartyCombatEvent::Counterattacked { attacker, .. },
                    } => *attacker == actor,
                    _ => false,
                })
            };
            let mut seen_threat = false;
            let mut seen_counter = false;
            let threat_expected = confirmed.map(|(enemy, attacker, damage)| {
                let key = (enemy, attacker);
                let previous = threat.get(&key).copied().unwrap_or_default();
                let cap = rules
                    .threat
                    .as_ref()
                    .map_or(0, |threat| threat.max_per_attacker);
                let raised = u64::from(damage).min(cap.saturating_sub(previous));
                (key, previous, raised)
            });
            for event in &receipt.events {
                let GameplayEvent::PartyCombat { event } = event else {
                    continue;
                };
                if !self.party_combat_event_valid(event) {
                    return Err(invalid("party combat event is structurally invalid"));
                }
                match event {
                    PartyCombatEvent::ThreatRaised {
                        enemy,
                        attacker,
                        amount,
                        total,
                    } => {
                        let Some((key, previous, raised)) = threat_expected else {
                            return Err(invalid("threat without confirmed damage"));
                        };
                        if seen_threat
                            || (*enemy, *attacker) != key
                            || *amount != raised
                            || *total != previous.saturating_add(raised)
                        {
                            return Err(invalid("threat amount does not match its hit"));
                        }
                        seen_threat = true;
                    }
                    PartyCombatEvent::Counterattacked {
                        enemy,
                        attacker,
                        eligible_targets,
                        ..
                    } => {
                        let Some((target, source, _)) = confirmed else {
                            return Err(invalid("counter without confirmed damage"));
                        };
                        let key = (target, source);
                        let cadence = rules
                            .counterattack
                            .as_ref()
                            .map(|counter| u64::from(counter.every_hits))
                            .ok_or_else(|| invalid("counter without its rule"))?;
                        let expected = hits.get(&key).copied().unwrap_or_default() + 1;
                        let score = |candidate| {
                            let previous = threat
                                .get(&(target, candidate))
                                .copied()
                                .unwrap_or_default();
                            let raised = threat_expected
                                .filter(|(key, _, _)| *key == (target, candidate))
                                .map_or(0, |(_, _, raised)| raised);
                            previous.saturating_add(raised)
                        };
                        let selected = if rules.threat.is_some() {
                            eligible_targets.iter().copied().reduce(|best, candidate| {
                                if score(candidate) > score(best) {
                                    candidate
                                } else {
                                    best
                                }
                            })
                        } else if eligible_targets.as_slice() == [source] {
                            Some(source)
                        } else {
                            None
                        };
                        if seen_counter
                            || *enemy != target
                            || !expected.is_multiple_of(cadence)
                            || selected != Some(*attacker)
                        {
                            return Err(invalid("counter does not follow the hit rhythm"));
                        }
                        seen_counter = true;
                    }
                    PartyCombatEvent::CastStarted { cast } => {
                        let GameAction::UseAbility { ability, target } = action else {
                            return Err(invalid("cast start outside a use ability action"));
                        };
                        if cast.actor != receipt.request.actor
                            || cast.ability != *ability
                            || cast.target != *target
                            || cast.cause != receipt.request.command_id
                            || receipt.simulation_time_ns != Some(cast.started_at_ns)
                            || receipt.events.iter().any(|event| {
                                matches!(
                                    event,
                                    GameplayEvent::AbilityUsed { .. }
                                        | GameplayEvent::Healed { .. }
                                        | GameplayEvent::TimedEffectApplied { .. }
                                )
                            })
                            || pending.insert(cast.actor, *cast).is_some()
                        {
                            return Err(invalid("cast start does not match its receipt"));
                        }
                    }
                    PartyCombatEvent::CastCompleted { cast } => {
                        let GameAction::UseAbility { ability, target } = action else {
                            return Err(invalid("cast completion outside a use ability action"));
                        };
                        let used = receipt.events.iter().any(|event| {
                            matches!(
                                event,
                                GameplayEvent::AbilityUsed { ability: used, .. }
                                    if *used == *ability
                            )
                        });
                        if cast.actor != receipt.request.actor
                            || cast.ability != *ability
                            || cast.target != *target
                            || receipt.request.command_id
                                != crate::GameSession::completion_command_id(cast)
                            || receipt
                                .simulation_time_ns
                                .is_none_or(|time| time < cast.ends_at_ns)
                            || !used
                            || pending.remove(&cast.actor) != Some(*cast)
                        {
                            return Err(invalid("cast completion does not match its receipt"));
                        }
                    }
                    PartyCombatEvent::CastInterrupted { cast, reason } => {
                        if pending.remove(&cast.actor) != Some(*cast) {
                            return Err(invalid("cast interruption has no pending cast"));
                        }
                        let allowed = match reason {
                            CastInterruptReason::ActorInterrupted => matches!(
                                action,
                                GameAction::CancelEffect { instance } if *instance == cast.id
                            ),
                            CastInterruptReason::ActorDefeated => defeated.contains(&cast.actor),
                            CastInterruptReason::CompletionRefused => {
                                matches!(action, GameAction::UseAbility { .. })
                                    && receipt.request.command_id
                                        == crate::GameSession::completion_command_id(cast)
                                    && receipt
                                        .simulation_time_ns
                                        .is_some_and(|time| time >= cast.ends_at_ns)
                                    && !receipt.events.iter().any(|event| {
                                        matches!(event, GameplayEvent::AbilityUsed { .. })
                                    })
                            }
                        };
                        if !allowed
                            || (*reason != CastInterruptReason::ActorDefeated
                                && receipt.request.actor != cast.actor)
                        {
                            return Err(invalid("cast interruption does not match its receipt"));
                        }
                    }
                    PartyCombatEvent::ActorDefeated { actor } => {
                        if !matches!(
                            action,
                            GameAction::Attack { .. } | GameAction::RecoverDefeated
                        ) || !lethal_evidence(*actor)
                        {
                            return Err(invalid("defeat outside a confirming attack"));
                        }
                    }
                    PartyCombatEvent::ActorReturned { actor, .. } => {
                        if !defeated.contains(actor) || !lethal_evidence(*actor) {
                            return Err(invalid("return without a recorded defeat"));
                        }
                    }
                }
            }
            if let Some((key, previous, raised)) = threat_expected {
                if seen_threat != (raised > 0) {
                    return Err(invalid("confirmed hit lacks or repeats its threat"));
                }
                if rules.threat.is_some() && (raised > 0 || previous > 0) {
                    threat.insert(key, previous.saturating_add(raised));
                }
                let expected = hits.get(&key).copied().unwrap_or_default() + 1;
                if rules.counterattack.is_some() {
                    hits.insert(key, expected);
                }
            } else if seen_threat || seen_counter {
                return Err(invalid("combat consequence without a confirmed hit"));
            }
        }
        if pending != combat.pending_casts
            || flattened(&threat) != combat.threat
            || flattened(&hits) != combat.confirmed_hits
        {
            return Err(invalid("party combat state differs from retained actions"));
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Replay actor costs, counterattacks and encounter activations in their original order."
    )]
    fn validate_temporal_actor_resources(
        &self,
        definitions: &SimulationDefinition,
        current: &SimulationState,
    ) -> Result<(), GameplayError> {
        let mut stamina: BTreeMap<_, _> = self
            .document
            .actors
            .iter()
            .map(|actor| (actor.id, self.document.profile.max_stamina))
            .collect();
        let mut present: BTreeMap<_, _> = self
            .document
            .actors
            .iter()
            .map(|actor| (actor.id, self.document.actor_initially_present(actor.id)))
            .collect();
        let mut activations = current.activations.iter().peekable();
        for receipt in &self.state.receipts {
            while activations
                .peek()
                .is_some_and(|activation| activation.tick <= receipt.tick)
            {
                let activation = activations
                    .next()
                    .ok_or_else(|| invalid("activation disappeared"))?;
                reset_resources(
                    activation,
                    definitions,
                    &mut stamina,
                    &mut present,
                    self.document.profile.max_stamina,
                )?;
            }
            if present.get(&receipt.request.actor) != Some(&true) {
                return Err(invalid("absent actor acted"));
            }
            if receipt
                .faction_witnesses
                .iter()
                .any(|witness| present.get(&witness.observer) != Some(&true))
            {
                return Err(invalid("absent actor witnessed an assault"));
            }
            let cost = match receipt.request.action {
                GameAction::Attack { target } => {
                    if present.get(&target) != Some(&true) {
                        return Err(invalid("attack on an absent actor"));
                    }
                    self.document.profile.attack_stamina_cost
                }
                GameAction::UseAbility { ability, target } => {
                    let completed = receipt.events.iter().any(|event| {
                        matches!(
                            event,
                            GameplayEvent::AbilityUsed { ability: used, .. } if *used == ability
                        )
                    });
                    if completed {
                        if present.get(&target) != Some(&true) {
                            return Err(invalid("ability on an absent actor"));
                        }
                        definitions
                            .ability(ability)
                            .ok_or_else(|| invalid("ability source is absent"))?
                            .stamina_cost
                    } else {
                        // A cast start or a refused completion never debits its cost.
                        0
                    }
                }
                GameAction::ChooseDialogue { speaker, .. } => {
                    if present.get(&speaker) != Some(&true) {
                        return Err(invalid("dialogue with an absent speaker"));
                    }
                    0
                }
                _ => 0,
            };
            let available = stamina
                .get_mut(&receipt.request.actor)
                .ok_or_else(|| invalid("resource actor is absent"))?;
            *available = available
                .checked_sub(cost)
                .ok_or_else(|| invalid("retained costs exceed available stamina"))?;
            for event in &receipt.events {
                if let GameplayEvent::PartyCombat {
                    event: PartyCombatEvent::Counterattacked { enemy, .. },
                } = event
                {
                    if present.get(enemy) != Some(&true) {
                        return Err(invalid("counterattack by an absent actor"));
                    }
                    let available = stamina
                        .get_mut(enemy)
                        .ok_or_else(|| invalid("counterattack actor is absent"))?;
                    *available = available
                        .checked_sub(self.document.profile.attack_stamina_cost)
                        .ok_or_else(|| invalid("counterattacks exceed available stamina"))?;
                }
            }
        }
        for activation in activations {
            reset_resources(
                activation,
                definitions,
                &mut stamina,
                &mut present,
                self.document.profile.max_stamina,
            )?;
        }
        for (actor, state) in &self.state.actors {
            if stamina.get(actor) != Some(&state.stamina)
                || present.get(actor) != Some(&state.active)
            {
                return Err(invalid(
                    "actor resources/presence differ from actions and encounter activations",
                ));
            }
            if !state.active
                && self.document.actor(*actor).is_none_or(|definition| {
                    state.vitality != definition.max_vitality
                        || state.position != definition.position
                })
            {
                return Err(invalid("absent actor changed vitality or pose"));
            }
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "The ordered effect replay preserves the exact ordering of application, cancellation and expiration."
    )]
    fn rebuild_effects_at(
        &self,
        cutoff_ns: u64,
        cutoff_tick: u64,
    ) -> Result<BTreeMap<EntityId, ActiveEffect>, GameplayError> {
        let definitions = self
            .document
            .simulation
            .as_ref()
            .ok_or_else(|| invalid("effect definitions are absent"))?;
        let mut projected = self.state.clone();
        projected.simulation = Some(SimulationState::default());
        for receipt in self
            .state
            .receipts
            .iter()
            .filter(|receipt| receipt.tick <= cutoff_tick)
        {
            let time = receipt
                .simulation_time_ns
                .ok_or_else(|| invalid("ability time is absent"))?;
            if time > cutoff_ns {
                continue;
            }
            let simulation = projected
                .simulation
                .as_mut()
                .ok_or_else(|| invalid("effect projection disappeared"))?;
            simulation.elapsed_ns = time;
            simulation
                .effects
                .retain(|_, effect| effect.expires_at_ns > time);
            let mut expected = Vec::new();
            match receipt.request.action {
                GameAction::UseAbility { ability, target } => {
                    let completed = receipt.events.iter().any(|event| {
                        matches!(
                            event,
                            GameplayEvent::AbilityUsed { ability: used, .. } if *used == ability
                        )
                    });
                    if !completed {
                        if receipt.events.iter().any(|event| {
                            matches!(
                                event,
                                GameplayEvent::AbilityUsed { .. }
                                    | GameplayEvent::Healed { .. }
                                    | GameplayEvent::TimedEffectApplied { .. }
                            )
                        }) {
                            return Err(invalid("ability output outside a completed cast"));
                        }
                        continue;
                    }
                    let definition = definitions
                        .ability(ability)
                        .ok_or_else(|| invalid("retained ability source is absent"))?;
                    if !self
                        .document
                        .ability_ids_for(receipt.request.actor)
                        .contains(&ability)
                    {
                        return Err(invalid("retained ability was not assigned"));
                    }
                    for (ordinal, effect) in definition.effects.iter().enumerate() {
                        if let AbilityEffect::Timed { effect } = effect {
                            expected.extend(
                                self.apply_timed_effect(
                                    &mut projected,
                                    &receipt.request,
                                    ability,
                                    target,
                                    *effect,
                                    ordinal,
                                )
                                .map_err(|error| invalid(error.to_string()))?,
                            );
                        }
                    }
                    validate_ability_events(receipt, definition, target, !expected.is_empty())?;
                }
                GameAction::CancelEffect { instance } => {
                    let cast_cancel = receipt.events.iter().any(|event| {
                        matches!(
                            event,
                            GameplayEvent::PartyCombat {
                                event: PartyCombatEvent::CastInterrupted { cast, .. }
                            } if cast.id == instance
                        )
                    });
                    if !cast_cancel {
                        expected.extend(
                            Self::apply_cancel_effect(
                                &mut projected,
                                receipt.request.actor,
                                instance,
                            )
                            .map_err(|error| invalid(error.to_string()))?,
                        );
                    }
                }
                _ => {
                    if receipt.events.iter().any(|event| {
                        matches!(
                            event,
                            GameplayEvent::AbilityUsed { .. } | GameplayEvent::Healed { .. }
                        )
                    }) {
                        return Err(invalid("ability output outside an ability receipt"));
                    }
                }
            }
            let actual: Vec<_> = receipt
                .events
                .iter()
                .filter(|event| timed_event(event))
                .cloned()
                .collect();
            if actual != expected {
                return Err(invalid("timed events differ from their source action"));
            }
            if receipt.events.iter().any(|event| {
                matches!(
                    event,
                    GameplayEvent::CalendarTriggered { .. }
                        | GameplayEvent::EncounterActivated { .. }
                )
            }) {
                return Err(invalid("calendar consequence outside a physics frame"));
            }
        }
        let mut expected = projected
            .simulation
            .ok_or_else(|| invalid("effect projection disappeared"))?
            .effects;
        expected.retain(|_, effect| effect.expires_at_ns > cutoff_ns);
        Ok(expected)
    }

    fn validate_last_simulation_frame(
        &self,
        definitions: &SimulationDefinition,
        current: &SimulationState,
    ) -> Result<(), GameplayError> {
        let Some(receipt) = &self.state.last_frame else {
            return Ok(());
        };
        let step = receipt
            .frame
            .simulation_step_ns
            .filter(|step| (1..=MAX_SIMULATION_STEP_NS).contains(step))
            .ok_or_else(|| invalid("last frame has no bounded simulation step"))?;
        let before = current
            .elapsed_ns
            .checked_sub(step)
            .ok_or_else(|| invalid("last simulation interval is invalid"))?;
        if receipt.events.iter().any(|event| {
            matches!(
                event,
                GameplayEvent::AbilityUsed { .. }
                    | GameplayEvent::Healed { .. }
                    | GameplayEvent::TimedEffectApplied { .. }
            )
        }) {
            return Err(invalid("ability event in a physics frame"));
        }
        validate_calendar_frame(definitions, current, receipt, before)?;
        let before_effects =
            self.rebuild_effects_at(before, receipt.frame.tick.saturating_sub(1))?;
        let expected_ended: BTreeSet<_> = before_effects
            .values()
            .filter(|effect| effect.expires_at_ns <= current.elapsed_ns)
            .map(|effect| effect.id)
            .collect();
        let mut actual_ended = BTreeSet::new();
        for event in &receipt.events {
            if let GameplayEvent::TimedEffectEnded { instance, reason } = event
                && (*reason != EffectEndReason::Expired || !actual_ended.insert(*instance))
            {
                return Err(invalid(
                    "last-frame expiration is duplicated or has another cause",
                ));
            }
        }
        if expected_ended != actual_ended {
            return Err(invalid(
                "last-frame expirations differ from retained activations",
            ));
        }
        let expected: Vec<_> = current
            .activations
            .iter()
            .filter(|activation| activation.tick == receipt.frame.tick)
            .cloned()
            .collect();
        let actual: Vec<_> = receipt
            .events
            .iter()
            .filter_map(|event| {
                if let GameplayEvent::EncounterActivated { activation } = event {
                    Some(activation.clone())
                } else {
                    None
                }
            })
            .collect();
        if actual != expected {
            return Err(invalid(
                "last-frame encounter outputs differ from retained activations",
            ));
        }
        Ok(())
    }
}

fn validate_calendar_frame(
    definitions: &SimulationDefinition,
    current: &SimulationState,
    receipt: &crate::PhysicsFrameReceipt,
    before: u64,
) -> Result<(), GameplayError> {
    let expected_due = definitions
        .due_events(
            before,
            current.elapsed_ns,
            receipt.frame.tick == 1,
            MAX_SIMULATION_EVENTS_PER_STEP,
        )
        .map_err(|error| invalid(error.to_string()))?;
    let actual_due: Vec<_> = receipt
        .events
        .iter()
        .filter_map(|event| {
            if let GameplayEvent::CalendarTriggered {
                event,
                cycle,
                scheduled_ns,
            } = event
            {
                Some((*scheduled_ns, *event, *cycle))
            } else {
                None
            }
        })
        .collect();
    if actual_due
        != expected_due
            .iter()
            .map(|event| (event.elapsed_ns, event.event, event.cycle))
            .collect::<Vec<_>>()
    {
        return Err(invalid(
            "last calendar outputs differ from the observed interval",
        ));
    }
    Ok(())
}

fn reset_resources(
    activation: &EncounterActivation,
    definitions: &SimulationDefinition,
    stamina: &mut BTreeMap<EntityId, u32>,
    present: &mut BTreeMap<EntityId, bool>,
    maximum: u32,
) -> Result<(), GameplayError> {
    for actor in &definitions
        .encounter(activation.encounter)
        .ok_or_else(|| invalid("encounter source is absent"))?
        .participants
    {
        stamina.insert(*actor, maximum);
        present.insert(*actor, true);
    }
    Ok(())
}

fn occurrence_time(
    event: &CalendarEventDefinition,
    minute: u64,
    cycle: u64,
) -> Result<u64, GameplayError> {
    let first = u64::from(event.first_minute)
        .checked_mul(minute)
        .ok_or_else(|| invalid("event time overflow"))?;
    match event.repeat_every_minutes {
        Some(period) => cycle
            .checked_mul(u64::from(period))
            .and_then(|offset| offset.checked_mul(minute))
            .and_then(|offset| first.checked_add(offset))
            .ok_or_else(|| invalid("event occurrence overflow")),
        None if cycle == 0 => Ok(first),
        None => Err(invalid("one-shot event has another cycle")),
    }
}

fn has_party_combat(events: &[GameplayEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, GameplayEvent::PartyCombat { .. }))
}

/// Effective damage of a confirming attack from a player to an enemy.
fn confirmed_damage(
    session: &GameSession,
    receipt: &crate::GameReceipt,
) -> Option<(EntityId, EntityId, u32)> {
    let GameAction::Attack { target } = &receipt.request.action else {
        return None;
    };
    let amount = receipt.events.iter().find_map(|event| match event {
        GameplayEvent::Damage {
            target: hit,
            contact: true,
            amount,
        } if hit == target => Some(*amount),
        _ => None,
    })?;
    if amount == 0
        || session
            .document
            .actor(receipt.request.actor)
            .is_none_or(|actor| actor.role != ActorRole::Player)
        || session
            .document
            .actor(*target)
            .is_none_or(|actor| actor.role != ActorRole::Enemy)
    {
        return None;
    }
    Some((*target, receipt.request.actor, amount))
}

fn flattened(
    values: &BTreeMap<(EntityId, EntityId), u64>,
) -> BTreeMap<EntityId, BTreeMap<EntityId, u64>> {
    let mut nested: BTreeMap<EntityId, BTreeMap<EntityId, u64>> = BTreeMap::new();
    for ((enemy, attacker), total) in values {
        nested.entry(*enemy).or_default().insert(*attacker, *total);
    }
    nested
}

fn validate_ability_events(
    receipt: &crate::GameReceipt,
    definition: &AbilityDefinition,
    target: EntityId,
    timed: bool,
) -> Result<(), GameplayError> {
    let used: Vec<_> = receipt
        .events
        .iter()
        .filter_map(|event| {
            if let GameplayEvent::AbilityUsed { ability, target } = event {
                Some((*ability, *target))
            } else {
                None
            }
        })
        .collect();
    if used != vec![(definition.id, target)] {
        return Err(invalid("ability use event differs from request"));
    }
    let maximum: u64 = definition
        .effects
        .iter()
        .filter_map(|effect| {
            if let AbilityEffect::Heal { points } = effect {
                Some(u64::from(*points))
            } else {
                None
            }
        })
        .sum();
    let mut healed = 0_u64;
    for event in &receipt.events {
        if let GameplayEvent::Healed {
            target: recipient,
            amount,
        } = event
        {
            if *recipient != target || *amount == 0 {
                return Err(invalid("invalid healing target/amount"));
            }
            healed = healed
                .checked_add(u64::from(*amount))
                .ok_or_else(|| invalid("healing overflow"))?;
        }
    }
    if healed > maximum || (healed == 0 && !timed) {
        return Err(invalid("healing differs from source effects"));
    }
    Ok(())
}
