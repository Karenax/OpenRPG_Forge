//! Validate persistent references and observation journals before activating a save.
use crate::{GameAction, GameRequest, GameSession, GameplayError, GameplayEvent, ObjectKind};
use forge_core::EntityId;
use std::collections::BTreeSet;

fn invalid(message: &str) -> GameplayError {
    GameplayError::IncompatibleSave(message.into())
}

impl GameSession {
    pub(crate) fn validate_saved_action(&self, request: &GameRequest) -> Result<(), GameplayError> {
        let valid = match request.action {
            GameAction::RecruitCompanion { companion }
            | GameAction::DismissCompanion { companion } => {
                request.actor == self.document.player
                    && self
                        .document
                        .party_combat_rules()
                        .is_some_and(|rules| rules.recruitable.contains(&companion))
            }
            GameAction::PrepareSpell { ability, .. } => {
                self.requires_preparation(request.actor, ability)
            }
            GameAction::BeginLongRest { duration_minutes } => {
                self.document
                    .party_combat_rules()
                    .is_some_and(|rules| rules.camp.is_some())
                    && self
                        .document
                        .actor(request.actor)
                        .is_some_and(|actor| actor.role == crate::ActorRole::Player)
                    && (360..=1440).contains(&duration_minutes)
            }
            GameAction::FinishLongRest | GameAction::InterruptLongRest => {
                self.document
                    .party_combat_rules()
                    .is_some_and(|rules| rules.camp.is_some())
                    && self
                        .document
                        .actor(request.actor)
                        .is_some_and(|actor| actor.role == crate::ActorRole::Player)
            }
            GameAction::CreatePlayerCharacter { ref draft } => {
                request.actor == self.document.player
                    && self
                        .document
                        .creator
                        .as_ref()
                        .and_then(|c| c.character_creation.as_ref())
                        .is_some_and(|profile| draft.validate(profile).is_ok())
            }
            GameAction::ConsolidatePractice { ref skill } => {
                request.actor == self.document.player
                    && self
                        .document
                        .creator
                        .as_ref()
                        .and_then(|c| c.character_creation.as_ref())
                        .is_some_and(|profile| profile.skills.contains_key(skill))
            }
            GameAction::BuyCharacterTalent { ref talent } => {
                request.actor == self.document.player
                    && self
                        .document
                        .creator
                        .as_ref()
                        .and_then(|c| c.character_creation.as_ref())
                        .is_some_and(|profile| profile.talents.contains_key(talent))
            }
            GameAction::RaiseCharacterAttribute { ref attribute } => {
                request.actor == self.document.player
                    && self
                        .document
                        .creator
                        .as_ref()
                        .and_then(|c| c.character_creation.as_ref())
                        .is_some_and(|profile| profile.attributes.contains_key(attribute))
            }
            GameAction::Stabilize { target } | GameAction::Raise { target } => {
                self.document
                    .party_combat_rules()
                    .is_some_and(|rules| rules.rescue.is_some())
                    && request.actor != target
                    && self.document.actor(target).is_some()
            }
            GameAction::SetTacticalOrder { companion, order } => {
                request.actor == self.document.player
                    && self.document.simulation.as_ref().is_some_and(|simulation| {
                        simulation.player_followers.contains_key(&companion)
                    })
                    && match order {
                        Some(crate::TacticalOrder::Attack { target }) => self
                            .document
                            .actor(target)
                            .is_some_and(|actor| actor.role == crate::ActorRole::Enemy),
                        _ => true,
                    }
            }
            GameAction::RunScript { script } => self.document.script_definition(script).is_some(),
            GameAction::StartCinematic { sequence } => {
                request.actor == self.document.player
                    && self.document.cinematic_definition(sequence).is_some()
            }
            GameAction::SkipCinematic | GameAction::InterruptCinematic => {
                request.actor == self.document.player && self.document.cinematics.is_some()
            }
            GameAction::InterruptDoorGesture => self
                .document
                .simulation
                .as_ref()
                .is_some_and(|simulation| !simulation.door_gestures.is_empty()),
            GameAction::UseAbility { ability, target } => {
                self.saved_ability_is_valid(request.actor, ability, target)
            }
            GameAction::SetEquipment { slot, item } => item.is_none_or(|id| {
                self.document
                    .item(id)
                    .and_then(crate::ItemDefinition::equipment)
                    .is_some_and(|gear| gear.slot == slot)
            }),
            GameAction::CancelEffect { .. } => self.document.simulation.is_some(),
            GameAction::RecoverDefeated => {
                self.document.party_combat_rules().is_some_and(|rules| {
                    self.document.actor(request.actor).is_some_and(|actor| {
                        actor.role == crate::ActorRole::Player
                            || rules.rescue.is_some()
                                && self.state.receipts.iter().any(|r| {
                                    r.request == *request
                                        && crate::party_combat::environmental_receipt(
                                            r,
                                            request.actor,
                                        )
                                })
                    })
                })
            }
            GameAction::ProposeTrade { .. }
            | GameAction::AcceptTrade { .. }
            | GameAction::CancelTrade { .. } => self.validate_trade_action(request),
            GameAction::BuyFromShop { vendor, quote } => self
                .document
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.workshop.as_ref())
                .is_some_and(|catalog| {
                    catalog.shops.iter().any(|shop| {
                        shop.vendor == vendor
                            && shop.offers.iter().any(|offer| {
                                offer.item == quote.item && offer.currency == quote.currency
                            })
                            && quote.quantity > 0
                            && quote.total > 0
                    })
                }),
            GameAction::StartWorkshop { recipe, station } => self
                .document
                .simulation
                .as_ref()
                .and_then(|s| s.workshop.as_ref())
                .is_some_and(|catalog| {
                    catalog
                        .workshop
                        .recipes
                        .iter()
                        .any(|entry| entry.id == recipe && entry.station == station)
                }),
            GameAction::CancelWorkshop | GameAction::FinishWorkshop => self
                .document
                .simulation
                .as_ref()
                .is_some_and(|s| s.workshop.is_some()),
            GameAction::TransferItem {
                object,
                item,
                quantity,
                ..
            } => {
                self.document.container_definition(object).is_some()
                    && self
                        .document
                        .item(item)
                        .is_some_and(|definition| quantity > 0 && quantity <= definition.max_stack)
            }
            GameAction::SetContainerLocked { object, .. } => self
                .document
                .container_definition(object)
                .is_some_and(|definition| definition.key.is_some()),
            GameAction::Pickup { object } => self
                .document
                .object(object)
                .is_some_and(|o| matches!(o.kind, ObjectKind::Pickup { .. })),
            GameAction::SetDoor { object, .. } => self
                .document
                .object(object)
                .is_some_and(|o| matches!(o.kind, ObjectKind::Door { .. })),
            GameAction::Push { object, impulse } | GameAction::Throw { object, impulse } => {
                crate::validation::position(impulse)?;
                self.document.object(object).is_some_and(|o| {
                    impulse != forge_core::Vec3::ZERO
                        && if matches!(request.action, GameAction::Throw { .. }) {
                            o.physics.throwable
                        } else {
                            o.physics.pushable
                        }
                })
            }
            GameAction::Ignite { object } | GameAction::Extinguish { object } => {
                self.document.object(object).is_some()
            }
            GameAction::Attack { target } => {
                target != request.actor && self.document.actor(target).is_some()
            }
            GameAction::ChooseDialogue {
                speaker,
                node,
                choice,
            } => self
                .document
                .actor(speaker)
                .and_then(|a| a.dialogue)
                .and_then(|id| self.document.dialogue(id))
                .and_then(|d| d.nodes.iter().find(|n| n.id == node))
                .is_some_and(|n| n.choices.iter().any(|c| c.id == choice)),
        };
        if valid {
            Ok(())
        } else {
            Err(invalid("action journal reference invalid"))
        }
    }

    fn saved_ability_is_valid(&self, actor: EntityId, ability: EntityId, target: EntityId) -> bool {
        self.document.simulation.as_ref().is_some_and(|simulation| {
            simulation.ability(ability).is_some_and(|definition| {
                definition.target != crate::AbilityTarget::SelfOnly || target == actor
            }) && self.document.ability_ids_for(actor).contains(&ability)
                && self.document.actor(target).is_some()
        })
    }

    fn equipment_or_faction_event_valid(&self, event: &GameplayEvent) -> bool {
        match *event {
            GameplayEvent::EquipmentChanged {
                slot,
                item,
                previous,
            } => {
                item != previous
                    && [item, previous].into_iter().flatten().all(|id| {
                        self.document
                            .item(id)
                            .and_then(crate::ItemDefinition::equipment)
                            .is_some_and(|gear| gear.slot == slot)
                    })
            }
            GameplayEvent::FactionReaction { ref change } => {
                self.document.factions.is_some()
                    && self.document.actor(change.observer).is_some()
                    && self.document.actor(change.subject).is_some()
                    && (crate::MIN_RELATION..=crate::MAX_RELATION).contains(&change.previous)
                    && (crate::MIN_RELATION..=crate::MAX_RELATION).contains(&change.current)
                    && change.previous != change.current
            }
            _ => false,
        }
    }

    pub(crate) fn validate_event(&self, event: &GameplayEvent) -> Result<(), GameplayError> {
        let valid =
            match *event {
                GameplayEvent::CompanionRelationChanged {
                    observer,
                    subject,
                    previous,
                    current,
                } => {
                    self.document.actor(observer).is_some()
                        && self.document.actor(subject).is_some()
                        && observer != subject
                        && previous.is_none_or(|value| {
                            (crate::MIN_RELATION..=crate::MAX_RELATION).contains(&value)
                        })
                        && (crate::MIN_RELATION..=crate::MAX_RELATION).contains(&current)
                }
                GameplayEvent::CompanionJoined { companion }
                | GameplayEvent::CompanionLeft { companion } => self
                    .document
                    .party_combat_rules()
                    .is_some_and(|rules| rules.recruitable.contains(&companion)),
                GameplayEvent::LongRestStarted {
                    actor,
                    duration_minutes,
                    position,
                    ref guards,
                } => {
                    self.document.actor(actor).is_some()
                        && (360..=1440).contains(&duration_minutes)
                        && crate::validation::position(position).is_ok()
                        && guards.len() <= crate::MAX_COOPERATIVE_PLAYERS
                        && guards
                            .iter()
                            .all(|guard| self.document.actor(*guard).is_some())
                        && guards.iter().copied().collect::<BTreeSet<_>>().len() == guards.len()
                }
                GameplayEvent::LongRestInterrupted { actor }
                | GameplayEvent::LongRestFinished { actor, .. } => {
                    self.document.actor(actor).is_some()
                }
                GameplayEvent::LongRestRecovered {
                    actor,
                    before,
                    after,
                } => self.document.actor(actor).is_some_and(|definition| {
                    before > 0 && before < after && after <= definition.max_vitality
                }),
                GameplayEvent::RescueDowned { actor, .. } | GameplayEvent::RescueDied { actor } => {
                    self.document.actor(actor).is_some()
                        && self
                            .document
                            .party_combat_rules()
                            .is_some_and(|rules| rules.rescue.is_some())
                }
                GameplayEvent::RescueStabilized { actor } => {
                    self.document.actor(actor).is_some()
                        && self
                            .document
                            .party_combat_rules()
                            .is_some_and(|rules| rules.rescue.is_some())
                }
                GameplayEvent::RescueRaised { actor, vitality } => {
                    self.document.actor(actor).is_some_and(|definition| {
                        vitality > 0 && vitality <= definition.max_vitality
                    }) && self
                        .document
                        .party_combat_rules()
                        .is_some_and(|rules| rules.rescue.is_some())
                }
                GameplayEvent::TacticalTargetLost { companion, target } => {
                    self.document.simulation.as_ref().is_some_and(|simulation| {
                        simulation.player_followers.contains_key(&companion)
                    }) && self
                        .document
                        .actor(target)
                        .is_some_and(|actor| actor.role == crate::ActorRole::Enemy)
                }
                GameplayEvent::EquipmentChanged { .. } | GameplayEvent::FactionReaction { .. } => {
                    self.equipment_or_faction_event_valid(event)
                }
                GameplayEvent::VariableChanged {
                    variable,
                    ref value,
                } => self
                    .document
                    .validate_variable_value(variable, value)
                    .is_ok(),
                GameplayEvent::ItemTransferred {
                    object,
                    actor,
                    item,
                    quantity,
                    ..
                } => {
                    self.document.container_definition(object).is_some()
                        && self.document.actor(actor).is_some()
                        && self.document.item(item).is_some_and(|definition| {
                            quantity > 0 && quantity <= definition.max_stack
                        })
                }
                GameplayEvent::ShopPurchased { vendor, quote } => self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|simulation| simulation.workshop.as_ref())
                    .is_some_and(|catalog| {
                        catalog.shops.iter().any(|shop| {
                            shop.vendor == vendor
                                && shop.offers.iter().any(|offer| {
                                    offer.item == quote.item && offer.currency == quote.currency
                                })
                                && quote.quantity > 0
                                && quote.total > 0
                        })
                    }),
                GameplayEvent::WorkshopStarted {
                    recipe, station, ..
                } => self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.workshop.as_ref())
                    .is_some_and(|catalog| {
                        catalog
                            .workshop
                            .recipes
                            .iter()
                            .any(|entry| entry.id == recipe && entry.station == station)
                    }),
                GameplayEvent::WorkshopCancelled { recipe }
                | GameplayEvent::WorkshopFinished { recipe, .. } => self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.workshop.as_ref())
                    .is_some_and(|catalog| {
                        catalog
                            .workshop
                            .recipes
                            .iter()
                            .any(|entry| entry.id == recipe)
                    }),
                GameplayEvent::ContainerLocked { object, .. } => self
                    .document
                    .container_definition(object)
                    .is_some_and(|definition| definition.key.is_some()),
                GameplayEvent::PickedUp {
                    object,
                    item,
                    quantity,
                } => self
                    .document
                    .object(object)
                    .is_some_and(|o| o.kind == ObjectKind::Pickup { item, quantity }),
                GameplayEvent::QuestChanged { quest, .. } => self.document.quest(quest).is_some(),
                GameplayEvent::TradeProposed { .. }
                | GameplayEvent::TradeAccepted { .. }
                | GameplayEvent::TradeCancelled { .. } => self.validate_trade_event(event),
                GameplayEvent::PartyCombat { ref event } => self.party_combat_event_valid(event),
                GameplayEvent::Damage { target, amount, .. } => self
                    .document
                    .actor(target)
                    .is_some_and(|a| amount <= a.max_vitality),
                GameplayEvent::Impact {
                    source,
                    target,
                    initiator,
                    energy_j,
                } => {
                    self.document.object(source).is_some()
                        && (self.document.object(target).is_some()
                            || self.document.actor(target).is_some())
                        && initiator.is_none_or(|id| self.document.actor(id).is_some())
                        && energy_j.is_finite()
                        && energy_j >= 0.0
                }
                GameplayEvent::DoorChanged { object, .. } => self
                    .document
                    .object(object)
                    .is_some_and(|o| matches!(o.kind, ObjectKind::Door { .. })),
                GameplayEvent::Impulse { object, impulse } => {
                    crate::validation::position(impulse)?;
                    self.document
                        .object(object)
                        .is_some_and(|o| o.physics.pushable || o.physics.throwable)
                        && impulse != forge_core::Vec3::ZERO
                }
                GameplayEvent::Destroyed { object } => self
                    .document
                    .object(object)
                    .is_some_and(|o| o.physics.break_energy_j.is_some()),
                GameplayEvent::Released { object } => self
                    .document
                    .objects
                    .iter()
                    .any(|o| o.physics.supports.contains(&object)),
                GameplayEvent::Burning { object, active } => self
                    .document
                    .object(object)
                    .is_some_and(|o| !active || o.physics.flammable),
                GameplayEvent::Fleeing { actor } => {
                    self.document.actor(actor).is_some_and(|a| a.flees_danger)
                }
                _ => self.temporal_event_valid(event) || self.presentation_event_valid(event),
            };
        if valid {
            Ok(())
        } else {
            Err(invalid("event journal reference or value invalid"))
        }
    }

    pub(crate) fn validate_environment_state(&self) -> Result<(), GameplayError> {
        let quota = self.document.profile.max_events_per_tick;
        if self.state.tick_events_used > quota {
            return Err(invalid("tick event quota invalid"));
        }
        self.validate_contact_journal(quota)?;
        self.validate_last_frame(quota)
    }

    fn validate_contact_journal(&self, quota: usize) -> Result<(), GameplayError> {
        let mut contact_pairs = BTreeSet::new();
        for (id, receipt) in &self.state.contacts {
            self.validate_contact(&receipt.observation)?;
            if *id != receipt.observation.command_id
                || receipt.tick == 0
                || receipt.tick > self.state.tick
                || receipt.events.len() > quota
                || !contact_pairs.insert((
                    receipt.tick,
                    receipt.observation.source,
                    receipt.observation.target,
                ))
            {
                return Err(invalid("contact journal identity or tick invalid"));
            }
            for event in &receipt.events {
                self.validate_event(event)?;
            }
        }
        Ok(())
    }

    fn validate_last_frame(&self, quota: usize) -> Result<(), GameplayError> {
        let Some(last) = &self.state.last_frame else {
            if self.state.requires_physics_revalidation && self.state.tick_events_used == 0 {
                return Ok(());
            }
            let count = self
                .state
                .receipts
                .iter()
                .try_fold(0_usize, |count, receipt| {
                    count.checked_add(receipt.events.len())
                });
            return if self.state.tick == 0
                && self.state.contacts.is_empty()
                && count == Some(self.state.tick_events_used)
            {
                Ok(())
            } else {
                Err(invalid("physics tick has no retained observation"))
            };
        };
        if last.frame.tick != self.state.tick
            || last.frame.source_hash != self.source_hash
            || self.state.requires_physics_revalidation
            || last.events.len() > quota
            || last.frame.actors.len() > self.document.actors.len()
            || last.frame.objects.len() > self.document.objects.len()
            || last.frame.contacts.len() > quota
            || last.frame.heat.len() > quota
            || last.frame.danger.len() > quota
        {
            return Err(invalid("last physics frame bounds invalid"));
        }
        let mut observed = BTreeSet::new();
        for observation in &last.frame.actors {
            crate::validation::position(observation.position)?;
            if self.document.actor(observation.actor).is_none()
                || !observed.insert(observation.actor)
            {
                return Err(invalid("invalid saved actor observation"));
            }
        }
        for observation in &last.frame.objects {
            crate::validation::position(observation.position)?;
            crate::validation::rotation(observation.rotation_xyzw)?;
            if self.document.object(observation.object).is_none()
                || !observed.insert(observation.object)
            {
                return Err(invalid("invalid saved object observation"));
            }
        }
        for contact in &last.frame.contacts {
            self.validate_contact(contact)?;
        }
        for observation in &last.frame.heat {
            if self.document.object(observation.object).is_none()
                || self.document.actor(observation.actor).is_none()
            {
                return Err(invalid("invalid saved heat observation"));
            }
        }
        for observation in &last.frame.danger {
            if self.document.object(observation.object).is_none()
                || self.document.actor(observation.actor).is_none()
            {
                return Err(invalid("invalid saved danger observation"));
            }
        }
        for event in &last.events {
            self.validate_event(event)?;
        }
        let count = self
            .state
            .receipts
            .iter()
            .filter(|r| r.tick == self.state.tick)
            .try_fold(last.events.len(), |count, r| {
                count.checked_add(r.events.len())
            });
        if count != Some(self.state.tick_events_used) {
            return Err(invalid("tick event accounting invalid"));
        }
        Ok(())
    }
}
