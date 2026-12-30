use crate::{
    ActionObservation, ActorRole, Condition, DamageObservation, DialogueEffect, GameAction,
    GameReceipt, GameRequest, GameSession, GameState, GameplayError, GameplayEvent, ObjectKind,
    PartyCombatEvent, QuestScope, QuestStatus,
};
use forge_core::{EntityId, Vec3};

fn refused(message: &str) -> GameplayError {
    GameplayError::ActionRefused(message.into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogueOption {
    pub id: EntityId,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogueView {
    pub speaker: EntityId,
    pub node: EntityId,
    pub text: String,
    pub choices: Vec<DialogueOption>,
}

impl GameSession {
    pub fn execute(
        &mut self,
        request: &GameRequest,
        observation: ActionObservation,
    ) -> Result<GameReceipt, GameplayError> {
        self.execute_with_witnesses(request, observation, &[])
    }

    pub fn execute_with_witnesses(
        &mut self,
        request: &GameRequest,
        observation: ActionObservation,
        witnesses: &[crate::FactionWitnessObservation],
    ) -> Result<GameReceipt, GameplayError> {
        if let Some(receipt) = self
            .state
            .receipts
            .iter()
            .find(|v| v.request.command_id == request.command_id)
        {
            if receipt.request != *request {
                return Err(refused("command ID reused with different parameters"));
            }
            return Ok(receipt.clone());
        }
        self.validate_action_context(request, observation.line_of_sight)?;
        let mut next = self.state.clone();
        let (faction_witnesses, village_witnesses) = if self
            .document
            .village()
            .and_then(|v| v.observed_transfer(&request.action))
            .is_some()
        {
            (vec![], self.snapshot_village_witnesses(request, witnesses)?)
        } else {
            (self.snapshot_faction_witnesses(request, witnesses)?, vec![])
        };
        let mut events = self.apply_action(&mut next, request, observation)?;
        // A defeated target permanently releases every matching temporary
        // order, including if that enemy is later activated again.
        if let GameAction::Attack { target } = request.action
            && self
                .state
                .actors
                .get(&target)
                .is_some_and(|actor| actor.active && actor.vitality > 0)
            && next
                .actors
                .get(&target)
                .is_some_and(|actor| actor.vitality == 0)
            && let Some(simulation) = &self.document.simulation
        {
            if self
                .document
                .actor(target)
                .is_some_and(|definition| definition.role != ActorRole::Player)
                && let Some(policy) = self
                    .document
                    .party_combat_rules()
                    .and_then(|rules| rules.rescue)
                && let Some(simulation) = next.simulation.as_mut()
                && let Some(combat) = simulation.party_combat.as_mut()
            {
                let record = if self
                    .document
                    .actor(target)
                    .is_some_and(|definition| definition.role == ActorRole::Friendly)
                {
                    crate::RescueRecord::downed(
                        target,
                        simulation.elapsed_ns,
                        u64::from(policy.duration_ms) * 1_000_000,
                    )?
                } else {
                    crate::RescueRecord {
                        version: 1,
                        actor: target,
                        phase: crate::RescuePhase::Dead,
                    }
                };
                match record.phase {
                    crate::RescuePhase::Downed { deadline_ns } => {
                        events.push(GameplayEvent::RescueDowned {
                            actor: target,
                            deadline_ns,
                        })
                    }
                    crate::RescuePhase::Dead => {
                        events.push(GameplayEvent::RescueDied { actor: target })
                    }
                    _ => (),
                }
                combat.rescues.insert(target, record);
            }
            for companion in simulation.player_followers.keys().copied() {
                if self.tactical_order(companion) == Some(crate::TacticalOrder::Attack { target }) {
                    events.push(GameplayEvent::TacticalTargetLost { companion, target });
                }
            }
        }
        // A transfer, trade, quest or ability can spend the final owned unit.
        // Settle all debits and credits before updating slots.
        for owner in next.actors.values_mut() {
            owner
                .equipped
                .retain(|_, id| owner.inventory.contains_key(id));
        }
        events.extend(self.apply_faction_reactions(&mut next, request, &faction_witnesses)?);
        self.settle_encounter_experience(&mut next, &mut events)?;
        // Learning is derived from the same authoritative events as the receipt,
        // and committed atomically with the action and its quest reward.
        self.apply_quest_practice(&mut next, request.actor, &events)?;
        if next.tick_events_used.saturating_add(events.len())
            > self.document.profile.max_events_per_tick
        {
            return Err(refused("event quota reached"));
        }
        next.tick_events_used += events.len();
        next.sequence = next
            .sequence
            .checked_add(1)
            .ok_or_else(|| refused("sequence overflow"))?;
        let receipt = GameReceipt {
            simulation_time_ns: next
                .simulation
                .as_ref()
                .map(|simulation| simulation.elapsed_ns),
            request: request.clone(),
            sequence: next.sequence,
            tick: next.tick,
            faction_witnesses,
            village_witnesses,
            events,
        };
        next.receipts.push(receipt.clone());
        self.commit_with_finale(next);
        Ok(receipt)
    }

    fn validate_action_context(
        &self,
        request: &GameRequest,
        line_of_sight: bool,
    ) -> Result<(), GameplayError> {
        if request.expected_sequence != self.state.sequence {
            return Err(refused("stale game sequence"));
        }
        if self.state.requires_physics_revalidation {
            return Err(refused(
                "current physics projection must be observed before another action",
            ));
        }
        if self.state.receipts.len() >= self.document.profile.max_action_receipts {
            return Err(refused("action journal quota reached"));
        }
        let actor = self
            .state
            .actors
            .get(&request.actor)
            .ok_or_else(|| GameplayError::MissingReference(request.actor.to_string()))?;
        if (!actor.active
            && !matches!(
                request.action,
                GameAction::InterruptDoorGesture | GameAction::InterruptLongRest
            ))
            || (actor.vitality == 0
                && !matches!(
                    request.action,
                    GameAction::RecoverDefeated
                        | GameAction::InterruptDoorGesture
                        | GameAction::InterruptLongRest
                ))
        {
            return Err(refused("actor is absent or defeated"));
        }
        if self.state.cinematic.is_some()
            && request.actor == self.document.player
            && !matches!(
                request.action,
                GameAction::SkipCinematic
                    | GameAction::InterruptCinematic
                    | GameAction::InterruptDoorGesture
                    | GameAction::InterruptLongRest
                    | GameAction::RecoverDefeated
            )
            && !self.is_pending_cast_completion(request)
        {
            return Err(refused(
                "cinematic owns player control; skip or interrupt it first",
            ));
        }
        if !line_of_sight
            && !self.is_pending_cast_completion(request)
            && !matches!(
                request.action,
                GameAction::InterruptDoorGesture | GameAction::InterruptLongRest
            )
        {
            return Err(refused("target is occluded"));
        }
        Ok(())
    }

    fn apply_action(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        observation: ActionObservation,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        match request.action {
            GameAction::RecruitCompanion { companion } => {
                self.apply_companion_membership(state, request.actor, companion, true)
            }
            GameAction::DismissCompanion { companion } => {
                self.apply_companion_membership(state, request.actor, companion, false)
            }
            GameAction::BeginLongRest { duration_minutes } => {
                self.begin_long_rest(state, request.actor, duration_minutes)
            }
            GameAction::FinishLongRest => self.finish_long_rest(state, request.actor),
            GameAction::InterruptLongRest => self.interrupt_long_rest(request.actor),
            GameAction::Stabilize { target } => {
                self.apply_rescue(state, request.actor, target, false)
            }
            GameAction::Raise { target } => self.apply_rescue(state, request.actor, target, true),
            GameAction::CreatePlayerCharacter { ref draft } => {
                self.apply_create_player_character(state, request.actor, draft)
            }
            GameAction::ConsolidatePractice { ref skill } => {
                self.apply_consolidate_practice(state, request, skill)
            }
            GameAction::BuyCharacterTalent { ref talent } => {
                self.apply_buy_character_talent(state, request.actor, talent)
            }
            GameAction::RaiseCharacterAttribute { ref attribute } => {
                self.apply_raise_character_attribute(state, request.actor, attribute)
            }
            GameAction::SetTacticalOrder { companion, order } => {
                self.apply_tactical_order(request.actor, companion, order)?;
                Ok(Vec::new())
            }
            GameAction::RunScript { script } => self.apply_script_or_finale(state, request, script),
            GameAction::StartCinematic { sequence } => {
                self.apply_start_cinematic(state, request, sequence)
            }
            GameAction::SkipCinematic => {
                self.apply_stop_cinematic(state, request.actor, crate::CinematicEndReason::Skipped)
            }
            GameAction::InterruptCinematic => self.apply_stop_cinematic(
                state,
                request.actor,
                crate::CinematicEndReason::Interrupted,
            ),
            GameAction::PrepareSpell { ability, prepared } => {
                if self
                    .pending_casts()
                    .iter()
                    .any(|cast| cast.actor == request.actor)
                {
                    return Err(refused("An incantation is in progress"));
                }
                self.check_preparation(
                    request.actor,
                    ability,
                    prepared,
                    &self.prepared_spells(request.actor),
                )?;
                Ok(Vec::new())
            }
            GameAction::UseAbility { ability, target } => {
                if self.requires_preparation(request.actor, ability)
                    && !self.prepared_spells(request.actor).contains(&ability)
                {
                    return Err(refused("Spell is not prepared"));
                }
                self.apply_use_ability(state, request, ability, target, observation.line_of_sight)
            }
            GameAction::CancelEffect { instance } => {
                if self.is_toxic_effect(instance) {
                    return Err(refused("toxicity dissipates over time"));
                }
                Self::apply_cancel_or_cast(state, request.actor, instance)
            }
            GameAction::SetEquipment { slot, item } => {
                self.apply_equipment(state, request.actor, slot, item)
            }
            GameAction::RecoverDefeated => {
                if self
                    .document
                    .actor(request.actor)
                    .is_some_and(|a| a.role != ActorRole::Player)
                    && request.command_id != self.defeat_recovery_request(request.actor).command_id
                {
                    return Err(refused("invalid environmental settlement"));
                }
                self.apply_defeat_recovery(state, request.actor)
            }
            GameAction::ProposeTrade {
                recipient,
                offered,
                requested,
            } => self.apply_trade_proposal(
                state,
                request.command_id,
                request.actor,
                recipient,
                offered,
                requested,
            ),
            GameAction::AcceptTrade { offer } => {
                self.apply_trade_acceptance(state, request.actor, offer)
            }
            GameAction::CancelTrade { offer } => {
                self.apply_trade_cancellation(state, request.actor, offer)
            }
            GameAction::BuyFromShop { vendor, quote } => {
                self.apply_shop_purchase(state, request.actor, vendor, quote)
            }
            GameAction::StartWorkshop { .. }
            | GameAction::CancelWorkshop
            | GameAction::FinishWorkshop => {
                self.apply_workshop(state, request.actor, &request.action)
            }
            GameAction::TransferItem {
                object,
                item,
                quantity,
                direction,
            } => self.apply_container_transfer(
                state,
                request.actor,
                object,
                item,
                quantity,
                direction,
            ),
            GameAction::SetContainerLocked { object, locked } => {
                self.apply_container_lock(state, request.actor, object, locked)
            }
            GameAction::Pickup { object } => self.apply_pickup(state, request, object),
            GameAction::ChooseDialogue {
                speaker,
                node,
                choice,
            } => self.apply_dialogue(state, request, speaker, node, choice),
            GameAction::Attack { target } => self.apply_attack(state, request, observation, target),
            GameAction::SetDoor { object, open } => {
                self.apply_door(state, request, object, open, observation)
            }
            GameAction::InterruptDoorGesture => {
                let simulation = state
                    .simulation
                    .as_mut()
                    .ok_or_else(|| refused("simulation absent"))?;
                if simulation
                    .door_gesture
                    .as_ref()
                    .is_none_or(|gesture| gesture.actor != request.actor)
                {
                    return Err(refused("no door gesture for this actor"));
                }
                simulation.door_gesture = None;
                Ok(vec![])
            }
            GameAction::Push { object, impulse } | GameAction::Throw { object, impulse } => {
                self.apply_impulse(state, request, observation, object, impulse)
            }
            GameAction::Ignite { object } | GameAction::Extinguish { object } => {
                self.apply_heat(state, request, observation, object)
            }
        }
    }
    fn apply_pickup(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        object: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let mut events = Vec::new();
        let definition = self
            .document
            .object(object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        let ObjectKind::Pickup { item, quantity } = definition.kind else {
            return Err(refused("object is not a pickup"));
        };
        let current = state
            .objects
            .get(&object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        Self::within(
            state,
            request.actor,
            current.position,
            self.document.profile.interaction_range_m,
        )?;
        if current.consumed || current.destroyed || current.in_motion {
            return Err(refused("pickup is no longer available"));
        }
        self.add_item(state, request.actor, item, quantity)?;
        state
            .objects
            .get_mut(&object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?
            .consumed = true;
        events.push(GameplayEvent::PickedUp {
            object,
            item,
            quantity,
        });

        Ok(events)
    }

    /// A cast-delayed ability starts without cost or effect; completion re-enters
    /// this same transaction with the deterministic completion command ID.
    fn apply_use_ability(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        ability: EntityId,
        target: EntityId,
        line_of_sight: bool,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let Some(rules) = self.document.party_combat_rules() else {
            return self.apply_ability(state, request, ability, target);
        };
        if rules.cast_time_ms(ability) == 0 {
            return self.apply_ability(state, request, ability, target);
        }
        if self.is_retained_cast_completion(request.command_id) {
            return Err(refused("stale cast completion"));
        }
        if let Some(cast) = state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.party_combat.as_ref())
            .and_then(|combat| combat.pending_for(request.actor))
            .copied()
            && Self::completion_command_id(&cast) == request.command_id
        {
            if cast.ability != ability || cast.target != target {
                return Err(refused("cast completion differs from its pending cast"));
            }
            return self.finish_pending_cast(state, cast, line_of_sight);
        }
        let mut combat = state
            .simulation
            .as_mut()
            .and_then(|simulation| simulation.party_combat.take())
            .unwrap_or_default();
        let started = self.begin_pending_cast(state, &mut combat, rules, request);
        if let Some(simulation) = state.simulation.as_mut() {
            simulation.party_combat = Some(combat);
        }
        Ok(started?
            .unwrap_or_default()
            .into_iter()
            .map(|event| GameplayEvent::PartyCombat { event })
            .collect())
    }

    /// A scheduled completion stays allowed while a cinematic owns the player,
    /// so a deferred cast never becomes eternal.
    fn is_pending_cast_completion(&self, request: &GameRequest) -> bool {
        let GameAction::UseAbility { ability, target } = &request.action else {
            return false;
        };
        self.state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.party_combat.as_ref())
            .and_then(|combat| combat.pending_for(request.actor))
            .is_some_and(|cast| {
                cast.ability == *ability
                    && cast.target == *target
                    && Self::completion_command_id(cast) == request.command_id
            })
    }

    /// A completion identity that already ended (completed or interrupted)
    /// cannot silently start a second cast.
    fn is_retained_cast_completion(&self, command: forge_core::CommandId) -> bool {
        self.state
            .receipts
            .iter()
            .flat_map(|receipt| &receipt.events)
            .any(|event| match event {
                GameplayEvent::PartyCombat {
                    event:
                        PartyCombatEvent::CastCompleted { cast }
                        | PartyCombatEvent::CastInterrupted { cast, .. },
                } => Self::completion_command_id(cast) == command,
                _ => false,
            })
    }

    /// Completion is atomic: a refusal removes the cast and records an explicit
    /// interruption without any debit or partial effect.
    fn finish_pending_cast(
        &self,
        state: &mut GameState,
        cast: crate::PendingCast,
        line_of_sight: bool,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let now = state
            .simulation
            .as_ref()
            .map(|simulation| simulation.elapsed_ns)
            .ok_or_else(|| refused("the common simulation clock is absent"))?;
        if cast.ends_at_ns > now {
            return Err(refused("cast is not due"));
        }
        if let Some(combat) = state
            .simulation
            .as_mut()
            .and_then(|simulation| simulation.party_combat.as_mut())
        {
            combat.pending_casts.remove(&cast.actor);
        }
        let mut attempt = state.clone();
        if line_of_sight && let Ok(completion) = self.complete_cast(&mut attempt, &cast) {
            *state = attempt;
            let mut events = Vec::with_capacity(completion.events.len() + 1);
            events.push(GameplayEvent::PartyCombat {
                event: completion.event,
            });
            events.extend(completion.events);
            Ok(events)
        } else {
            let reason = if crate::can_act(state, cast.actor) {
                crate::CastInterruptReason::CompletionRefused
            } else {
                crate::CastInterruptReason::ActorDefeated
            };
            Ok(vec![GameplayEvent::PartyCombat {
                event: PartyCombatEvent::CastInterrupted { cast, reason },
            }])
        }
    }

    /// `CancelEffect` names either a timed effect or this actor's own cast.
    fn apply_cancel_or_cast(
        state: &mut GameState,
        actor: EntityId,
        instance: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if let Some(combat) = state
            .simulation
            .as_mut()
            .and_then(|simulation| simulation.party_combat.as_mut())
            && combat
                .pending_for(actor)
                .is_some_and(|cast| cast.id == instance)
        {
            let event = Self::interrupt_pending_cast(combat, actor, instance)?;
            return Ok(vec![GameplayEvent::PartyCombat { event }]);
        }
        Self::apply_cancel_effect(state, actor, instance)
    }

    fn apply_dialogue(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        speaker: EntityId,
        node: EntityId,
        choice: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let mut events = Vec::new();
        let view = self.dialogue_view_for_state(state, request.actor, speaker)?;
        if view.node != node {
            return Err(refused("dialogue node is not active"));
        }
        if !view.choices.iter().any(|v| v.id == choice) {
            return Err(refused("dialogue choice is unavailable"));
        }
        let dialogue_id = self
            .document
            .actor(speaker)
            .and_then(|v| v.dialogue)
            .ok_or_else(|| refused("speaker has no dialogue"))?;
        let selected = self
            .document
            .dialogue(dialogue_id)
            .and_then(|d| d.nodes.iter().find(|n| n.id == node))
            .and_then(|n| n.choices.iter().find(|c| c.id == choice))
            .ok_or_else(|| GameplayError::MissingReference(choice.to_string()))?;
        for effect in &selected.effects {
            match *effect {
                DialogueEffect::AcceptQuest { quest } => {
                    let definition = self
                        .document
                        .quest(quest)
                        .ok_or_else(|| GameplayError::MissingReference(quest.to_string()))?;
                    if definition.giver != speaker
                        || self.quest_status_for_state(state, request.actor, quest)
                            != Some(QuestStatus::Available)
                        || !self.quest_prerequisites_met_for_state(state, request.actor, quest)
                    {
                        return Err(refused("quest cannot be accepted here"));
                    }
                    self.set_quest_status_for_state(
                        state,
                        request.actor,
                        quest,
                        QuestStatus::Active,
                    )?;
                    events.push(GameplayEvent::QuestChanged {
                        quest,
                        status: QuestStatus::Active,
                    });
                }
                DialogueEffect::CompleteQuest { quest } => {
                    self.complete_quest(state, request.actor, speaker, quest)?;
                    events.push(GameplayEvent::QuestChanged {
                        quest,
                        status: QuestStatus::Completed,
                    });
                }
                DialogueEffect::SetDoor { object, open } => {
                    let current = state
                        .objects
                        .get_mut(&object)
                        .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
                    if current.destroyed || current.consumed || current.in_motion {
                        return Err(refused("door is unavailable"));
                    }
                    current.open = open;
                    events.push(GameplayEvent::DoorChanged { object, open });
                }
                DialogueEffect::SetVariable { .. }
                | DialogueEffect::CompleteQuestSolution { .. }
                | DialogueEffect::FailQuest { .. } => {
                    events.extend(self.apply_narrative_effect(
                        state,
                        request.actor,
                        speaker,
                        effect,
                    )?);
                }
            }
        }
        if let Some(next) = selected.next {
            self.set_dialogue_cursor(state, request.actor, speaker, Some(next));
        } else {
            self.set_dialogue_cursor(state, request.actor, speaker, None);
        }

        Ok(events)
    }

    /// Personal quests keep one cursor per player; documents without any
    /// personal scope keep the historical speaker-keyed cursor bytes.
    pub(crate) fn uses_personal_dialogue_cursors(&self) -> bool {
        self.document.narrative.as_ref().is_some_and(|narrative| {
            narrative
                .quests
                .iter()
                .any(|flow| flow.scope == QuestScope::Personal)
        })
    }

    fn set_dialogue_cursor(
        &self,
        state: &mut GameState,
        actor: EntityId,
        speaker: EntityId,
        next: Option<EntityId>,
    ) {
        if self.uses_personal_dialogue_cursors()
            && let Some(narrative) = state.narrative.as_mut()
        {
            narrative.set_dialogue_cursor(actor, speaker, next);
            return;
        }
        if let Some(next) = next {
            state.dialogue_cursors.insert(speaker, next);
        } else {
            state.dialogue_cursors.remove(&speaker);
        }
    }

    fn quest_prerequisites_met_for_state(
        &self,
        state: &GameState,
        actor: EntityId,
        quest: EntityId,
    ) -> bool {
        self.document.quest_flow(quest).is_none_or(|flow| {
            let personal = self.document.quest_scope(quest) == QuestScope::Personal;
            flow.prerequisites.iter().all(|prerequisite| {
                let status = if personal {
                    self.quest_status_for_state(state, actor, *prerequisite)
                } else {
                    state.quests.get(prerequisite).copied()
                };
                status == Some(QuestStatus::Completed)
            })
        })
    }

    fn apply_attack(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        observation: ActionObservation,
        target: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let mut events = Vec::new();
        if self
            .document
            .actor(request.actor)
            .is_some_and(|actor| actor.role == ActorRole::Player)
            && self
                .document
                .actor(target)
                .is_some_and(|actor| actor.role == ActorRole::Player)
        {
            return Err(refused("player-to-player attacks are disabled"));
        }
        let target_state = state
            .actors
            .get(&target)
            .ok_or_else(|| GameplayError::MissingReference(target.to_string()))?;
        if target == request.actor || !target_state.active || target_state.vitality == 0 {
            return Err(refused("target cannot be attacked"));
        }
        Self::within(
            state,
            request.actor,
            target_state.position,
            self.document.profile.attack_range_m,
        )?;
        if !observation.confirmed_contact {
            return Err(refused("no physical contact confirmed"));
        }
        let actor = state
            .actors
            .get_mut(&request.actor)
            .ok_or_else(|| GameplayError::MissingReference(request.actor.to_string()))?;
        let profile = &self.document.profile;
        if actor.stamina < profile.attack_stamina_cost {
            return Err(refused("insufficient stamina"));
        }
        actor.stamina -= profile.attack_stamina_cost;
        let protection = self
            .attack_protection_for_state(state, target)
            .ok_or_else(|| GameplayError::MissingReference(target.to_string()))?;
        let damage = profile.attack_damage.saturating_sub(protection);
        let victim = state
            .actors
            .get_mut(&target)
            .ok_or_else(|| refused("target disappeared"))?;
        let damage = damage.min(victim.vitality);
        victim.vitality -= damage;
        events.push(GameplayEvent::Damage {
            target,
            contact: true,
            amount: damage,
        });
        self.append_party_combat(
            state,
            DamageObservation {
                attacker: request.actor,
                target,
                contact: true,
                amount: damage,
            },
            &mut events,
        )?;
        Ok(events)
    }

    fn append_party_combat(
        &self,
        state: &mut GameState,
        observation: DamageObservation,
        events: &mut Vec<GameplayEvent>,
    ) -> Result<(), GameplayError> {
        if let Some(rules) = self.document.party_combat_rules()
            && let Some(mut combat) = state
                .simulation
                .as_mut()
                .and_then(|simulation| simulation.party_combat.take())
        {
            let observed = self.observe_confirmed_damage(state, &mut combat, rules, observation)?;
            events.extend(
                observed
                    .into_iter()
                    .map(|event| GameplayEvent::PartyCombat { event }),
            );
            let defeated: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    GameplayEvent::Damage { target, .. } => Some(*target),
                    GameplayEvent::PartyCombat {
                        event: PartyCombatEvent::Counterattacked { attacker, .. },
                    } => Some(*attacker),
                    _ => None,
                })
                .filter(|actor| {
                    self.document
                        .actor(*actor)
                        .is_some_and(|definition| definition.role == ActorRole::Player)
                        && state
                            .actors
                            .get(actor)
                            .is_some_and(|current| current.vitality == 0)
                })
                .collect();
            if !defeated.is_empty() {
                let returned =
                    self.resolve_death_return_for(state, &mut combat, rules, &defeated)?;
                events.extend(
                    returned
                        .into_iter()
                        .map(|event| GameplayEvent::PartyCombat { event }),
                );
            }
            if let Some(simulation) = state.simulation.as_mut() {
                simulation.party_combat = Some(combat);
            }
        }

        Ok(())
    }

    pub(crate) fn apply_door(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        object: EntityId,
        open: bool,
        observation: ActionObservation,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let mut events = Vec::new();
        let definition = self
            .document
            .object(object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        if !matches!(definition.kind, ObjectKind::Door { .. }) {
            return Err(refused("object is not a door"));
        }
        let current = state
            .objects
            .get(&object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        Self::within(
            state,
            request.actor,
            current.position,
            self.document.profile.interaction_range_m,
        )?;
        if current.destroyed || current.in_motion {
            return Err(refused("door is destroyed"));
        }
        if let Some(definition) = self
            .document
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.door_gestures.get(&object))
            .filter(|_| matches!(request.action, GameAction::SetDoor { .. }))
        {
            let simulation = state
                .simulation
                .as_mut()
                .ok_or_else(|| refused("simulation absent"))?;
            if let Some(gesture) = &simulation.door_gesture {
                let elapsed = simulation.elapsed_ns.saturating_sub(gesture.started_at_ns);
                if gesture.actor != request.actor
                    || gesture.door != object
                    || gesture.open != open
                    || elapsed < u64::from(definition.contact_ms) * 1_000_000
                    || elapsed > u64::from(definition.duration_ms) * 1_000_000
                    || !observation.confirmed_contact
                {
                    return Err(refused(
                        "door gesture has no confirmed contact at its marker",
                    ));
                }
                simulation.door_gesture = None;
            } else {
                simulation.door_gesture = Some(crate::DoorGesturePlayback {
                    actor: request.actor,
                    door: object,
                    open,
                    cause: request.command_id,
                    started_at_ns: simulation.elapsed_ns,
                });
                return Ok(events);
            }
        }
        state
            .objects
            .get_mut(&object)
            .ok_or_else(|| refused("door disappeared"))?
            .open = open;
        events.push(GameplayEvent::DoorChanged { object, open });

        Ok(events)
    }

    fn apply_impulse(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        observation: ActionObservation,
        object: EntityId,
        impulse: Vec3,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if !observation.confirmed_contact {
            return Err(refused("physical interaction requires confirmed contact"));
        }
        let mut events = Vec::new();
        let definition = self
            .document
            .object(object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        let throwing = matches!(request.action, GameAction::Throw { .. });
        if (throwing && !definition.physics.throwable)
            || (!throwing && !definition.physics.pushable)
        {
            return Err(refused("object does not support this action"));
        }
        crate::validation::position(impulse)?;
        if impulse == Vec3::ZERO {
            return Err(refused("impulse is zero"));
        }
        let current = state
            .objects
            .get(&object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        Self::within(
            state,
            request.actor,
            current.position,
            self.document.profile.interaction_range_m,
        )?;
        if current.destroyed || current.consumed {
            return Err(refused("object is unavailable"));
        }
        if !throwing
            && !current.released
            && self
                .document
                .objects
                .iter()
                .any(|parent| parent.physics.supports.contains(&object))
        {
            return Err(refused("object remains held by its support"));
        }
        let current = state
            .objects
            .get_mut(&object)
            .ok_or_else(|| refused("object disappeared"))?;
        current.in_motion = true;
        current.initiator = Some(request.actor);
        if throwing {
            current.released = true;
        }
        events.push(GameplayEvent::Impulse { object, impulse });

        Ok(events)
    }

    fn apply_heat(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        observation: ActionObservation,
        object: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let mut events = Vec::new();
        let definition = self
            .document
            .object(object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        let active = matches!(request.action, GameAction::Ignite { .. });
        if !active && !observation.water_contact {
            return Err(refused("extinguishing requires observed water contact"));
        }
        let current = state
            .objects
            .get(&object)
            .ok_or_else(|| GameplayError::MissingReference(object.to_string()))?;
        Self::within(
            state,
            request.actor,
            current.position,
            self.document.profile.interaction_range_m,
        )?;
        if current.destroyed
            || current.consumed
            || current.in_motion
            || (active && !definition.physics.flammable)
        {
            return Err(refused("object cannot burn"));
        }
        state
            .objects
            .get_mut(&object)
            .ok_or_else(|| refused("object disappeared"))?
            .burning = active;
        events.push(GameplayEvent::Burning { object, active });

        Ok(events)
    }

    fn complete_quest(
        &self,
        state: &mut GameState,
        actor: EntityId,
        speaker: EntityId,
        quest: EntityId,
    ) -> Result<(), GameplayError> {
        if self.document.quest_flow(quest).is_some() {
            return Err(refused("quest requires an explicit solution"));
        }
        let definition = self
            .document
            .quest(quest)
            .ok_or_else(|| GameplayError::MissingReference(quest.to_string()))?;
        if definition.giver != speaker
            || self.quest_status_for_state(state, actor, quest) != Some(QuestStatus::Active)
        {
            return Err(refused("quest is not active for this speaker"));
        }
        let inventory = &mut state
            .actors
            .get_mut(&actor)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?
            .inventory;
        let quantity = inventory
            .get(&definition.required_item)
            .copied()
            .unwrap_or(0);
        if quantity < definition.required_quantity {
            return Err(refused("quest item missing"));
        }
        let remaining = quantity - definition.required_quantity;
        if remaining == 0 {
            inventory.remove(&definition.required_item);
        } else {
            inventory.insert(definition.required_item, remaining);
        }
        if let Some(item) = definition.reward_item {
            self.add_item(state, actor, item, definition.reward_quantity)?;
        }
        self.set_quest_status_for_state(state, actor, quest, QuestStatus::Completed)?;
        Ok(())
    }

    pub(crate) fn add_item(
        &self,
        state: &mut GameState,
        actor: EntityId,
        item: EntityId,
        quantity: u32,
    ) -> Result<(), GameplayError> {
        let capacity = self
            .document
            .actor(actor)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?
            .inventory_capacity;
        let inventory = &mut state
            .actors
            .get_mut(&actor)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?
            .inventory;
        crate::containers::insert_units(&self.document, inventory, capacity, item, quantity)
    }

    pub(crate) fn within(
        state: &GameState,
        actor: EntityId,
        target: Vec3,
        range: f32,
    ) -> Result<(), GameplayError> {
        let source = state
            .actors
            .get(&actor)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
        if !source.active {
            return Err(refused("actor is absent"));
        }
        let source = source.position;
        let distance = (source.x - target.x).powi(2)
            + (source.y - target.y).powi(2)
            + (source.z - target.z).powi(2);
        if distance > range * range {
            return Err(refused("target out of range"));
        }
        Ok(())
    }

    #[must_use]
    pub fn condition(&self, actor: EntityId, condition: &Condition) -> bool {
        self.condition_for_state(&self.state, actor, condition)
    }

    pub(crate) fn condition_for_state(
        &self,
        state: &GameState,
        actor: EntityId,
        condition: &Condition,
    ) -> bool {
        match *condition {
            Condition::Relation {
                observer,
                subject,
                comparison,
                threshold,
            } => self
                .relation_for_state(state, observer, subject)
                .is_some_and(|actual| {
                    comparison.evaluate(
                        &crate::NarrativeValue::Integer(i32::from(actual)),
                        &crate::NarrativeValue::Integer(i32::from(threshold)),
                    )
                }),
            Condition::Variable {
                variable,
                comparison,
                ref value,
            } => state
                .narrative
                .as_ref()
                .and_then(|narrative| narrative.variables.get(&variable))
                .is_some_and(|actual| comparison.evaluate(actual, value)),
            Condition::All { ref conditions } => conditions
                .iter()
                .all(|condition| self.condition_for_state(state, actor, condition)),
            Condition::Any { ref conditions } => conditions
                .iter()
                .any(|condition| self.condition_for_state(state, actor, condition)),
            Condition::Always => true,
            Condition::Quest { quest, status } => {
                self.quest_status_matches_for_state(state, actor, quest, status)
            }
            Condition::HasItem { item, quantity } => state
                .actors
                .get(&actor)
                .and_then(|a| a.inventory.get(&item))
                .is_some_and(|v| *v >= quantity),
            Condition::LacksItem { item } => state
                .actors
                .get(&actor)
                .is_some_and(|a| a.inventory.get(&item).copied().unwrap_or_default() == 0),
            Condition::ActorDefeated { actor } => {
                state.actors.get(&actor).is_some_and(|v| v.vitality == 0)
            }
            Condition::ObjectDestroyed { object } => {
                state.objects.get(&object).is_some_and(|v| v.destroyed)
            }
        }
    }

    pub fn dialogue_view(
        &self,
        actor: EntityId,
        speaker: EntityId,
    ) -> Result<DialogueView, GameplayError> {
        self.dialogue_view_for_state(&self.state, actor, speaker)
    }

    fn dialogue_view_for_state(
        &self,
        state: &GameState,
        actor: EntityId,
        speaker: EntityId,
    ) -> Result<DialogueView, GameplayError> {
        let speaker_state = state
            .actors
            .get(&speaker)
            .ok_or_else(|| GameplayError::MissingReference(speaker.to_string()))?;
        if !speaker_state.active || speaker_state.vitality == 0 {
            return Err(refused("speaker is absent or defeated"));
        }
        Self::within(
            state,
            actor,
            speaker_state.position,
            self.document.profile.interaction_range_m,
        )?;
        let definition = self
            .document
            .actor(speaker)
            .and_then(|v| v.dialogue)
            .and_then(|id| self.document.dialogue(id))
            .ok_or_else(|| refused("speaker has no dialogue"))?;
        let node_id = state
            .narrative
            .as_ref()
            .filter(|_| self.uses_personal_dialogue_cursors())
            .and_then(|narrative| narrative.dialogue_cursor(actor, speaker))
            .or_else(|| state.dialogue_cursors.get(&speaker).copied())
            .unwrap_or(definition.start);
        let node = definition
            .nodes
            .iter()
            .find(|v| v.id == node_id)
            .ok_or_else(|| GameplayError::MissingReference(node_id.to_string()))?;
        Ok(DialogueView {
            speaker,
            node: node_id,
            text: if node_id == definition.start {
                self.village_reply(speaker, None).map_or_else(
                    || node.text.clone(),
                    |reply| format!("{}\n{}", reply.text, node.text),
                )
            } else {
                node.text.clone()
            },
            choices: node
                .choices
                .iter()
                .filter(|c| self.condition_for_state(state, actor, &c.condition))
                .map(|c| DialogueOption {
                    id: c.id,
                    text: c.text.clone(),
                })
                .collect(),
        })
    }
}
