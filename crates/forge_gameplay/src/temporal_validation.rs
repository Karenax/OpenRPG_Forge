//! Prepared lot D source checks; not registered until the runtime is wired.
use crate::temporal::{
    AbilityEffect, EffectStacking, EncounterRearm, MAX_ABILITIES, MAX_ABILITY_EFFECTS,
    MAX_ABILITY_ITEM_COSTS, MAX_ABILITY_POINTS, MAX_ABILITY_RANGE_M, MAX_ACTOR_ABILITIES,
    MAX_CALENDAR_EVENTS, MAX_EFFECT_DURATION_MS, MAX_EFFECT_EXCLUSIONS, MAX_ENCOUNTER_PARTICIPANTS,
    MAX_ENCOUNTERS, MAX_EXPERIENCE_REWARD, MAX_EXPERIENCE_THRESHOLD, MAX_RANKS,
    MAX_TIMED_EFFECT_DEFINITIONS, SimulationDefinition,
};
use crate::{ActorRole, GameplayDocument, GameplayError};
use forge_core::EntityId;
use std::collections::BTreeSet;

fn invalid(reason: impl Into<String>) -> GameplayError {
    GameplayError::InvalidDocument(format!("simulation: {}", reason.into()))
}

fn named(ids: &mut BTreeSet<EntityId>, id: EntityId, name: &str) -> Result<(), GameplayError> {
    if !ids.insert(id) {
        return Err(invalid(format!("duplicate identity {id}")));
    }
    if name.trim().is_empty() || name.len() > 256 {
        return Err(invalid(format!("invalid name {id}")));
    }
    Ok(())
}

impl SimulationDefinition {
    pub(crate) fn validate(
        &self,
        document: &GameplayDocument,
        ids: &mut BTreeSet<EntityId>,
    ) -> Result<(), GameplayError> {
        if self.version != 1
            || self.abilities.len() > MAX_ABILITIES
            || self.effects.len() > MAX_TIMED_EFFECT_DEFINITIONS
            || self.actor_abilities.len() > crate::MAX_GAMEPLAY_ENTRIES
            || self.events.len() > MAX_CALENDAR_EVENTS
            || self.encounters.len() > MAX_ENCOUNTERS
        {
            return Err(invalid("unsupported version or definition quota exceeded"));
        }
        if self.clock.start_minute >= 1440
            || !(1..=3_600_000).contains(&self.clock.milliseconds_per_minute)
        {
            return Err(invalid(
                "clock minute must be within a day and its duration between 1 ms and one hour",
            ));
        }
        self.validate_effects(ids)?;
        self.validate_abilities(document, ids)?;
        self.validate_assignments(document)?;
        self.validate_events(ids)?;
        self.validate_encounters(document, ids)?;
        self.validate_progression()?;
        if self.door_gestures.len() > crate::MAX_GAMEPLAY_ENTRIES {
            return Err(invalid("too many door gestures"));
        }
        for (door, gesture) in &self.door_gestures {
            if !document
                .object(*door)
                .is_some_and(|object| matches!(object.kind, crate::ObjectKind::Door { .. }))
                || gesture.version != 1
                || !(1..=60_000).contains(&gesture.duration_ms)
                || gesture.contact_ms == 0
                || gesture.contact_ms > gesture.duration_ms
            {
                return Err(invalid("invalid door gesture or door reference"));
            }
        }
        if let Some(village) = &self.village {
            village.validate(document)?;
        }
        if let Some(workshop) = &self.workshop {
            workshop.validate(document)?;
        }
        let mut corpse_actors = BTreeSet::new();
        for (&container, &actor) in &self.corpse_sources {
            if document.container_definition(container).is_none()
                || document.actor(actor).is_none()
                || !corpse_actors.insert(actor)
            {
                return Err(invalid(
                    "corpse must reference one container and one distinct actor",
                ));
            }
        }
        if let Some(party_combat) = &self.party_combat {
            party_combat.validate(document)?;
        }
        if self.player_followers.len() > crate::MAX_GAMEPLAY_ENTRIES
            || self.player_followers.iter().any(|(id, policy)| {
                document
                    .actor(*id)
                    .is_none_or(|actor| actor.role != ActorRole::Friendly)
                    || policy.version != 1
                    || !policy.stop_distance_m.is_finite()
                    || !(0.5..=10.0).contains(&policy.stop_distance_m)
            })
        {
            return Err(invalid("invalid friendly player follower or stop distance"));
        }
        if let Some(profile) = self.player_body
            && (profile.version != 1
                || !profile.standing_height_m.is_finite()
                || !(1.2..=2.2).contains(&profile.standing_height_m))
        {
            return Err(invalid("invalid player standing height"));
        }
        if let Some(profile) = self.navigation_profile
            && (profile.version != 1
                || [
                    profile.radius_m,
                    profile.height_m,
                    profile.speed_mps,
                    profile.step_m,
                    profile.snap_m,
                    profile.max_slope_radians,
                ]
                .iter()
                .any(|value| !value.is_finite())
                || !(0.05..=2.0).contains(&profile.radius_m)
                || !(profile.radius_m * 2.0..=8.0).contains(&profile.height_m)
                || !(0.0..=20.0).contains(&profile.speed_mps)
                || !(0.0..=profile.height_m).contains(&profile.step_m)
                || !(0.0..=profile.height_m).contains(&profile.snap_m)
                || !(0.0..std::f32::consts::FRAC_PI_2).contains(&profile.max_slope_radians))
        {
            return Err(invalid("invalid NPC navigation profile"));
        }
        Ok(())
    }

    fn validate_progression(&self) -> Result<(), GameplayError> {
        if self.encounter_experience.len() > MAX_ENCOUNTERS
            || self.encounter_experience.iter().any(|(encounter, reward)| {
                self.encounter(*encounter).is_none()
                    || *reward == 0
                    || *reward > MAX_EXPERIENCE_REWARD
            })
        {
            return Err(invalid(
                "encounter experience must reference a bounded known encounter",
            ));
        }
        if let Some(progression) = &self.progression {
            if progression.thresholds.is_empty() || progression.thresholds.len() + 1 > MAX_RANKS {
                return Err(invalid("progression rank table is empty or too large"));
            }
            let mut previous = 0;
            for threshold in &progression.thresholds {
                if *threshold == 0
                    || *threshold <= previous
                    || *threshold > MAX_EXPERIENCE_THRESHOLD
                {
                    return Err(invalid("progression thresholds must increase from rank 2"));
                }
                previous = *threshold;
            }
        }
        Ok(())
    }

    fn validate_effects(&self, ids: &mut BTreeSet<EntityId>) -> Result<(), GameplayError> {
        for effect in &self.effects {
            named(ids, effect.id, &effect.name)?;
            if !(1..=MAX_EFFECT_DURATION_MS).contains(&effect.duration_ms)
                || !(1..=MAX_ABILITY_POINTS).contains(&effect.attack_protection_bonus)
                || effect.exclusive_with.len() > MAX_EFFECT_EXCLUSIONS
            {
                return Err(invalid(format!("effect bounds {}", effect.id)));
            }
            if let EffectStacking::Stack { max_instances } = effect.stacking
                && !(1..=8).contains(&max_instances)
            {
                return Err(invalid(format!("effect stack bound {}", effect.id)));
            }
            let mut references = BTreeSet::new();
            for other in &effect.exclusive_with {
                if *other == effect.id
                    || self.effect(*other).is_none()
                    || !references.insert(*other)
                {
                    return Err(invalid(format!("effect exclusivity reference {other}")));
                }
            }
        }
        Ok(())
    }

    fn validate_abilities(
        &self,
        document: &GameplayDocument,
        ids: &mut BTreeSet<EntityId>,
    ) -> Result<(), GameplayError> {
        for ability in &self.abilities {
            named(ids, ability.id, &ability.name)?;
            if !ability.range_m.is_finite()
                || !(0.0..=MAX_ABILITY_RANGE_M).contains(&ability.range_m)
                || ability.stamina_cost > document.profile.max_stamina
                || ability.effects.is_empty()
                || ability.effects.len() > MAX_ABILITY_EFFECTS
                || ability.item_costs.len() > MAX_ABILITY_ITEM_COSTS
            {
                return Err(invalid(format!("ability bounds {}", ability.id)));
            }
            document.validate_condition(&ability.condition)?;
            let mut costs = BTreeSet::new();
            for cost in &ability.item_costs {
                if !costs.insert(cost.item)
                    || cost.quantity == 0
                    || document
                        .item(cost.item)
                        .is_none_or(|item| cost.quantity > item.max_stack)
                {
                    return Err(invalid(format!("ability item cost {}", cost.item)));
                }
            }
            for effect in &ability.effects {
                match effect {
                    AbilityEffect::Heal { points }
                        if !(1..=MAX_ABILITY_POINTS).contains(points) =>
                    {
                        return Err(invalid("healing points out of bounds"));
                    }
                    AbilityEffect::Timed { effect } if self.effect(*effect).is_none() => {
                        return Err(invalid(format!("missing timed effect {effect}")));
                    }
                    _ => (),
                }
            }
        }
        Ok(())
    }

    fn validate_assignments(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        for (actor, abilities) in &self.actor_abilities {
            if document.actor(*actor).is_none() || abilities.len() > MAX_ACTOR_ABILITIES {
                return Err(invalid(format!("actor ability assignment {actor}")));
            }
            let mut unique = BTreeSet::new();
            for ability in abilities {
                if !unique.insert(*ability) || self.ability(*ability).is_none() {
                    return Err(invalid(format!(
                        "actor ability reference {actor}/{ability}"
                    )));
                }
            }
        }
        Ok(())
    }

    fn validate_events(&self, ids: &mut BTreeSet<EntityId>) -> Result<(), GameplayError> {
        let minute_ns = self
            .clock
            .nanoseconds_per_minute()
            .ok_or_else(|| invalid("invalid calendar duration"))?;
        for event in &self.events {
            named(ids, event.id, &event.name)?;
            if event.first_minute > 1_000_000_000
                || event
                    .repeat_every_minutes
                    .is_some_and(|period| period == 0 || period > 1_000_000_000)
                || u64::from(event.first_minute)
                    .checked_mul(minute_ns)
                    .is_none()
                || event
                    .repeat_every_minutes
                    .is_some_and(|period| u64::from(period).checked_mul(minute_ns).is_none())
            {
                return Err(invalid(format!("calendar event bounds {}", event.id)));
            }
        }
        Ok(())
    }

    fn validate_encounters(
        &self,
        document: &GameplayDocument,
        ids: &mut BTreeSet<EntityId>,
    ) -> Result<(), GameplayError> {
        let mut assigned = BTreeSet::new();
        for encounter in &self.encounters {
            named(ids, encounter.id, &encounter.name)?;
            if matches!(encounter.rearm, EncounterRearm::AfterDefeat { .. })
                && self
                    .event(encounter.event)
                    .is_some_and(|event| event.repeat_every_minutes.is_none())
            {
                return Err(invalid(format!(
                    "recurrent encounter requires a recurrent calendar event {}",
                    encounter.id
                )));
            }
            if self.event(encounter.event).is_none()
                || encounter.participants.is_empty()
                || encounter.participants.len() > MAX_ENCOUNTER_PARTICIPANTS
            {
                return Err(invalid(format!(
                    "encounter event or participant bound {}",
                    encounter.id
                )));
            }
            if let EncounterRearm::AfterDefeat { cooldown_minutes } = encounter.rearm
                && (cooldown_minutes > 1_000_000_000
                    || self.clock.nanoseconds_per_minute().is_none_or(|minute_ns| {
                        u64::from(cooldown_minutes).checked_mul(minute_ns).is_none()
                    }))
            {
                return Err(invalid(format!(
                    "encounter cooldown bound {}",
                    encounter.id
                )));
            }
            for actor in &encounter.participants {
                if document
                    .actor(*actor)
                    .is_none_or(|actor| actor.role == ActorRole::Player)
                    || !assigned.insert(*actor)
                {
                    return Err(invalid(format!(
                        "encounter participant must be a unique non-player actor {actor}"
                    )));
                }
            }
            document.validate_condition(&encounter.condition)?;
        }
        Ok(())
    }
}
