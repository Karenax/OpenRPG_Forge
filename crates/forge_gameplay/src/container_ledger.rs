//! Read-only item, quest-progress and trade conservation proof derived from the
//! retained action journal. No positions, simulation clock or second executable
//! game state are stored here.
use crate::campaign_inventory::withdraw;
use crate::containers::{insert_units, transfer_units};
use crate::trade_runtime::{TradeLedger, TradeObservation, settled_inventories};
use crate::{
    ActorRole, CampaignInventoryTransfer, ContainerState, DialogueEffect, GameAction, GameReceipt,
    GameSession, GameState, GameplayDocument, GameplayError, GameplayEvent, ObjectKind, QuestFlow,
    QuestScope, QuestStatus, TransferDirection,
};
use forge_core::EntityId;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Inventory = BTreeMap<EntityId, u32>;

mod temporal;

fn invalid(reason: impl Into<String>) -> GameplayError {
    GameplayError::IncompatibleSave(format!("item ledger: {}", reason.into()))
}

fn is_item_event(event: &GameplayEvent) -> bool {
    matches!(
        event,
        GameplayEvent::EquipmentChanged { .. }
            | GameplayEvent::PickedUp { .. }
            | GameplayEvent::QuestChanged { .. }
            | GameplayEvent::ItemTransferred { .. }
            | GameplayEvent::ContainerLocked { .. }
            | GameplayEvent::TradeAccepted { .. }
            | GameplayEvent::ShopPurchased { .. }
            | GameplayEvent::WorkshopStarted { .. }
            | GameplayEvent::WorkshopCancelled { .. }
            | GameplayEvent::WorkshopFinished { .. }
    )
}

fn check_item_events(
    receipt: &GameReceipt,
    expected: &[GameplayEvent],
) -> Result<(), GameplayError> {
    let actual: Vec<_> = receipt
        .events
        .iter()
        .filter(|event| is_item_event(event))
        .cloned()
        .collect();
    if actual != expected {
        return Err(invalid("events do not match their action and source"));
    }
    Ok(())
}

struct ItemLedger<'a> {
    document: &'a GameplayDocument,
    actors: BTreeMap<EntityId, Inventory>,
    equipment: BTreeMap<EntityId, crate::EquippedItems>,
    containers: BTreeMap<EntityId, ContainerState>,
    /// Party ledger. Personally scoped quests keep their historical
    /// `Available` placeholder here and progress in `personal_quests`.
    quests: BTreeMap<EntityId, QuestStatus>,
    /// Actor -> quest status for `QuestScope::Personal` only. An absent entry
    /// means `Available`, matching `NarrativeState::personal_quests`.
    personal_quests: BTreeMap<EntityId, BTreeMap<EntityId, QuestStatus>>,
    pickups: BTreeSet<EntityId>,
    trades: TradeLedger,
    shops: BTreeMap<EntityId, crate::ShopState>,
    workshops: BTreeMap<EntityId, crate::WorkshopState>,
}

impl<'a> ItemLedger<'a> {
    fn new(document: &'a GameplayDocument) -> Self {
        Self {
            document,
            equipment: BTreeMap::new(),
            actors: document
                .actors
                .iter()
                .map(|actor| (actor.id, Inventory::new()))
                .collect(),
            containers: document
                .objects
                .iter()
                .filter_map(|object| {
                    document
                        .container_definition(object.id)
                        .map(|definition| (object.id, definition.initial_state()))
                })
                .collect(),
            quests: document
                .quests
                .iter()
                .map(|quest| (quest.id, QuestStatus::Available))
                .collect(),
            personal_quests: BTreeMap::new(),
            pickups: BTreeSet::new(),
            trades: TradeLedger::default(),
            shops: document
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.workshop.as_ref())
                .map(|catalog| catalog.initial_state().shops)
                .unwrap_or_default(),
            workshops: BTreeMap::new(),
        }
    }

    /// Group progress comes from the party ledger; personal progress is keyed
    /// by the acting player. The two maps never borrow each other's entries.
    fn quest_status(&self, actor: EntityId, quest: EntityId) -> QuestStatus {
        if self.document.quest_scope(quest) == QuestScope::Group {
            return self
                .quests
                .get(&quest)
                .copied()
                .unwrap_or(QuestStatus::Available);
        }
        self.personal_quests
            .get(&actor)
            .and_then(|quests| quests.get(&quest))
            .copied()
            .unwrap_or(QuestStatus::Available)
    }

    fn set_quest_status(&mut self, actor: EntityId, quest: EntityId, status: QuestStatus) {
        if self.document.quest_scope(quest) == QuestScope::Group {
            self.quests.insert(quest, status);
        } else {
            self.personal_quests
                .entry(actor)
                .or_default()
                .insert(quest, status);
        }
    }

    /// Group quests keep the historical party-wide prerequisite check. A
    /// personal quest resolves every prerequisite for its own actor, including
    /// group prerequisites, which stay shared.
    fn prerequisites_met(&self, actor: EntityId, quest: EntityId, flow: &QuestFlow) -> bool {
        let personal = self.document.quest_scope(quest) == QuestScope::Personal;
        flow.prerequisites.iter().all(|prerequisite| {
            let status = if personal {
                self.quest_status(actor, *prerequisite)
            } else {
                self.quests
                    .get(prerequisite)
                    .copied()
                    .unwrap_or(QuestStatus::Available)
            };
            status == QuestStatus::Completed
        })
    }

    fn give(
        &mut self,
        actor: EntityId,
        item: EntityId,
        quantity: u32,
    ) -> Result<(), GameplayError> {
        let capacity = self
            .document
            .actor(actor)
            .ok_or_else(|| invalid("actor absent"))?
            .inventory_capacity;
        insert_units(
            self.document,
            self.actors
                .get_mut(&actor)
                .ok_or_else(|| invalid("actor absent"))?,
            capacity,
            item,
            quantity,
        )
    }

    fn spend(
        &mut self,
        actor: EntityId,
        item: EntityId,
        quantity: u32,
    ) -> Result<(), GameplayError> {
        let inventory = self
            .actors
            .get_mut(&actor)
            .ok_or_else(|| invalid("actor absent"))?;
        withdraw(inventory, item, quantity)
    }

    fn carry(&mut self, transfer: &CampaignInventoryTransfer) -> Result<(), GameplayError> {
        let area = self.document.area_id;
        let receives = transfer.destination == area;
        let actor = if receives {
            transfer.arriving_actor
        } else {
            transfer.departing_actor
        };
        if transfer.origin == transfer.destination
            || (!receives && transfer.origin != area)
            || transfer.items.is_empty()
            || self
                .document
                .actor(actor)
                .is_none_or(|definition| definition.role != ActorRole::Player)
        {
            return Err(invalid(
                "campaign transfer does not belong to this player and area",
            ));
        }
        if let Some(carried) = &transfer.equipment {
            let current = self.equipment.get(&actor).cloned().unwrap_or_default();
            let bag = self
                .actors
                .get(&actor)
                .ok_or_else(|| invalid("wearer is absent"))?;
            if (receives && (!current.is_empty() || !bag.is_empty()))
                || (!receives && (current != *carried || *bag != transfer.items))
            {
                return Err(invalid("campaign equipment differs from carried slots"));
            }
        }
        for (&item, &quantity) in &transfer.items {
            if quantity == 0 || self.document.item(item).is_none() {
                return Err(invalid("invalid campaign transfer stack"));
            }
            if receives {
                self.give(actor, item, quantity)?;
            } else {
                self.spend(actor, item, quantity)?;
            }
        }
        self.release_missing_items();
        if receives && let Some(carried) = &transfer.equipment {
            let bag = self
                .actors
                .get(&actor)
                .ok_or_else(|| invalid("wearer is absent"))?;
            let equipped = self.equipment.entry(actor).or_default();
            for (&slot, &item) in carried {
                self.document
                    .change_equipment(actor, bag, equipped, slot, Some(item))?;
            }
        }
        Ok(())
    }

    fn dialogue(
        &mut self,
        actor: EntityId,
        speaker: EntityId,
        node: EntityId,
        choice: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let document = self.document;
        let selected = document
            .actor(speaker)
            .and_then(|a| a.dialogue)
            .and_then(|id| document.dialogue(id))
            .and_then(|d| d.nodes.iter().find(|n| n.id == node))
            .and_then(|n| n.choices.iter().find(|c| c.id == choice))
            .ok_or_else(|| invalid("dialogue source absent"))?;
        let mut events = Vec::new();
        for effect in &selected.effects {
            let (quest, expected, next) = match *effect {
                DialogueEffect::AcceptQuest { quest } => {
                    (quest, QuestStatus::Available, QuestStatus::Active)
                }
                DialogueEffect::CompleteQuest { quest }
                | DialogueEffect::CompleteQuestSolution { quest, .. } => {
                    (quest, QuestStatus::Active, QuestStatus::Completed)
                }
                DialogueEffect::FailQuest { quest } => {
                    (quest, QuestStatus::Active, QuestStatus::Failed)
                }
                DialogueEffect::SetDoor { .. } | DialogueEffect::SetVariable { .. } => continue,
            };
            let definition = document
                .quest(quest)
                .ok_or_else(|| invalid("quest source absent"))?;
            if definition.giver != speaker || self.quest_status(actor, quest) != expected {
                return Err(invalid("quest transition does not match its source"));
            }
            if next == QuestStatus::Active
                && document
                    .quest_flow(quest)
                    .is_some_and(|flow| !self.prerequisites_met(actor, quest, flow))
            {
                return Err(invalid("quest prerequisites were not completed"));
            }
            if next == QuestStatus::Completed {
                if let DialogueEffect::CompleteQuestSolution { solution, .. } = *effect {
                    let solution = document
                        .quest_solution(quest, solution)
                        .ok_or_else(|| invalid("quest solution source absent"))?;
                    for cost in &solution.consume {
                        self.spend(actor, cost.item, cost.quantity)?;
                    }
                } else {
                    if document.quest_flow(quest).is_some() {
                        return Err(invalid("quest requires explicit solution"));
                    }
                    self.spend(
                        actor,
                        definition.required_item,
                        definition.required_quantity,
                    )?;
                }
                if let Some(item) = definition.reward_item {
                    self.give(actor, item, definition.reward_quantity)?;
                }
            }
            self.set_quest_status(actor, quest, next);
            events.push(GameplayEvent::QuestChanged {
                quest,
                status: next,
            });
        }
        Ok(events)
    }

    fn transfer(
        &mut self,
        actor: EntityId,
        object: EntityId,
        item: EntityId,
        quantity: u32,
        direction: TransferDirection,
    ) -> Result<(), GameplayError> {
        let definition = self
            .document
            .container_definition(object)
            .ok_or_else(|| invalid("container source absent"))?;
        let container = self
            .containers
            .get_mut(&object)
            .ok_or_else(|| invalid("container absent"))?;
        if container.locked || (direction == TransferDirection::Put && !definition.accepts(item)) {
            return Err(invalid("transfer violates lock or filter"));
        }
        let actor_capacity = self
            .document
            .actor(actor)
            .ok_or_else(|| invalid("actor absent"))?
            .inventory_capacity;
        let inventory = self
            .actors
            .get_mut(&actor)
            .ok_or_else(|| invalid("actor absent"))?;
        match direction {
            TransferDirection::Take => transfer_units(
                self.document,
                &mut container.items,
                inventory,
                actor_capacity,
                item,
                quantity,
            ),
            TransferDirection::Put => transfer_units(
                self.document,
                inventory,
                &mut container.items,
                definition.capacity_units,
                item,
                quantity,
            ),
        }
    }

    fn release_missing_items(&mut self) {
        for (actor, slots) in &mut self.equipment {
            slots.retain(|_, id| {
                self.actors
                    .get(actor)
                    .is_some_and(|bag| bag.contains_key(id))
            });
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Replay all item-mutating actions in one ordered dispatch before comparing their events."
    )]
    fn apply(
        &mut self,
        receipt: &GameReceipt,
        historical_character: Option<&crate::CreatedCharacter>,
    ) -> Result<(), GameplayError> {
        let actor = receipt.request.actor;
        match self.trades.observe(&receipt.request)? {
            TradeObservation::None => {}
            TradeObservation::Proposed(offer) | TradeObservation::Cancelled(offer) => {
                offer.validate(self.document)?;
                return check_item_events(receipt, &[]);
            }
            TradeObservation::Accepted(offer) => {
                offer.validate(self.document)?;
                let sender_inventory = self
                    .actors
                    .get(&offer.sender)
                    .ok_or_else(|| invalid("trade sender inventory is absent"))?;
                let recipient_inventory = self
                    .actors
                    .get(&offer.recipient)
                    .ok_or_else(|| invalid("trade recipient inventory is absent"))?;
                let (sender, recipient) = settled_inventories(
                    self.document,
                    &offer,
                    sender_inventory,
                    recipient_inventory,
                )?;
                self.actors.insert(offer.sender, sender);
                self.actors.insert(offer.recipient, recipient);
                return check_item_events(receipt, &[GameplayEvent::TradeAccepted { offer }]);
            }
        }
        let expected = match receipt.request.action {
            GameAction::SetEquipment { slot, item } => {
                let bag = self
                    .actors
                    .get(&actor)
                    .ok_or_else(|| invalid("wearer is absent"))?;
                vec![self.document.change_equipment(
                    actor,
                    bag,
                    self.equipment.entry(actor).or_default(),
                    slot,
                    item,
                )?]
            }
            GameAction::Pickup { object } => {
                let ObjectKind::Pickup { item, quantity } = self
                    .document
                    .object(object)
                    .ok_or_else(|| invalid("pickup absent"))?
                    .kind
                else {
                    return Err(invalid("source is not a pickup"));
                };
                if !self.pickups.insert(object) {
                    return Err(invalid("pickup repeated"));
                }
                self.give(actor, item, quantity)?;
                vec![GameplayEvent::PickedUp {
                    object,
                    item,
                    quantity,
                }]
            }
            GameAction::ChooseDialogue {
                speaker,
                node,
                choice,
            } => self.dialogue(actor, speaker, node, choice)?,
            GameAction::TransferItem {
                object,
                item,
                quantity,
                direction,
            } => {
                self.transfer(actor, object, item, quantity, direction)?;
                vec![GameplayEvent::ItemTransferred {
                    object,
                    actor,
                    item,
                    quantity,
                    direction,
                }]
            }
            GameAction::BuyFromShop { vendor, quote } => {
                let shop = self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|simulation| simulation.workshop.as_ref())
                    .and_then(|catalog| catalog.shops.iter().find(|shop| shop.vendor == vendor))
                    .ok_or_else(|| invalid("shop absent"))?;
                let capacity = self
                    .document
                    .actor(actor)
                    .ok_or_else(|| invalid("actor absent"))?
                    .inventory_capacity;
                let stock = self
                    .shops
                    .get_mut(&vendor)
                    .ok_or_else(|| invalid("shop stock absent"))?;
                let bag = self
                    .actors
                    .get_mut(&actor)
                    .ok_or_else(|| invalid("actor absent"))?;
                shop.purchase(self.document, stock, bag, capacity, &quote)?;
                vec![GameplayEvent::ShopPurchased { vendor, quote }]
            }
            GameAction::StartWorkshop { recipe, station } => {
                let catalog = &self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.workshop.as_ref())
                    .ok_or_else(|| invalid("workshop absent"))?
                    .workshop;
                let definition = catalog
                    .recipes
                    .iter()
                    .find(|entry| entry.id == recipe)
                    .ok_or_else(|| invalid("recipe absent"))?;
                let skill = match &definition.skill {
                    Some(id) => historical_character
                        .and_then(|character| character.progress.skills.get(id))
                        .copied()
                        .ok_or_else(|| invalid("profession skill absent"))?,
                    None => 0,
                };
                let now = receipt
                    .simulation_time_ns
                    .ok_or_else(|| invalid("workshop time absent"))?;
                let bag = self
                    .actors
                    .get_mut(&actor)
                    .ok_or_else(|| invalid("actor absent"))?;
                catalog.start(
                    self.document,
                    self.workshops.entry(actor).or_default(),
                    bag,
                    recipe,
                    station,
                    now,
                    skill,
                )?;
                vec![GameplayEvent::WorkshopStarted {
                    recipe,
                    station,
                    skill,
                }]
            }
            GameAction::CancelWorkshop => {
                let catalog = &self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.workshop.as_ref())
                    .ok_or_else(|| invalid("workshop absent"))?
                    .workshop;
                let capacity = self
                    .document
                    .actor(actor)
                    .ok_or_else(|| invalid("actor absent"))?
                    .inventory_capacity;
                let current = self
                    .workshops
                    .get_mut(&actor)
                    .ok_or_else(|| invalid("workshop job absent"))?;
                let recipe = current
                    .active
                    .as_ref()
                    .ok_or_else(|| invalid("workshop job absent"))?
                    .recipe;
                catalog.cancel(
                    self.document,
                    current,
                    self.actors
                        .get_mut(&actor)
                        .ok_or_else(|| invalid("actor absent"))?,
                    capacity,
                )?;
                vec![GameplayEvent::WorkshopCancelled { recipe }]
            }
            GameAction::FinishWorkshop => {
                let catalog = &self
                    .document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.workshop.as_ref())
                    .ok_or_else(|| invalid("workshop absent"))?
                    .workshop;
                let capacity = self
                    .document
                    .actor(actor)
                    .ok_or_else(|| invalid("actor absent"))?
                    .inventory_capacity;
                let current = self
                    .workshops
                    .get_mut(&actor)
                    .ok_or_else(|| invalid("workshop job absent"))?;
                let recipe = current
                    .active
                    .as_ref()
                    .ok_or_else(|| invalid("workshop job absent"))?
                    .recipe;
                let now = receipt
                    .simulation_time_ns
                    .ok_or_else(|| invalid("workshop time absent"))?;
                let success = catalog.finish(
                    self.document,
                    current,
                    self.actors
                        .get_mut(&actor)
                        .ok_or_else(|| invalid("actor absent"))?,
                    capacity,
                    now,
                )?;
                vec![GameplayEvent::WorkshopFinished { recipe, success }]
            }
            GameAction::SetContainerLocked { object, locked } => {
                let key = self
                    .document
                    .container_definition(object)
                    .and_then(|d| d.key)
                    .ok_or_else(|| invalid("container lock absent"))?;
                if self
                    .actors
                    .get(&actor)
                    .and_then(|items| items.get(&key))
                    .is_none_or(|quantity| *quantity == 0)
                {
                    return Err(invalid("lock action has no possessed key"));
                }
                let container = self
                    .containers
                    .get_mut(&object)
                    .ok_or_else(|| invalid("container absent"))?;
                if container.locked == locked {
                    return Err(invalid("lock action repeated"));
                }
                container.locked = locked;
                vec![GameplayEvent::ContainerLocked { object, locked }]
            }
            GameAction::UseAbility { ability, .. } => {
                // Cast-delay contract: a `UseAbility` receipt that only
                // starts a party-combat cast carries `CastStarted` and no
                // `AbilityUsed`, so it must not debit item costs. The
                // completion receipt replays the ability and carries
                // `AbilityUsed`; that is the single debit point. The
                // explicit `CastStarted` veto also protects against a
                // future integration that restates the normal ability event
                // while opening a cast. Do not key the debit on stamina or
                // effect events, and do not add a second debit for a
                // completion action: only `AbilityUsed` marks a completed
                // use.
                let cast_started = receipt.events.iter().any(|event| {
                    matches!(
                        event,
                        GameplayEvent::PartyCombat {
                            event: crate::PartyCombatEvent::CastStarted { .. }
                        }
                    )
                });
                let completed = receipt.events.iter().any(|event| {
                    matches!(
                        event,
                        GameplayEvent::AbilityUsed { ability: used, .. } if *used == ability
                    )
                });
                if completed && !cast_started {
                    self.spend_ability_costs(actor, ability)?;
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        check_item_events(receipt, &expected)
    }

    /// Personal progress is authoritative in `NarrativeState`; the item ledger
    /// only proves its statuses. Solution identities stay under the narrative
    /// ledger's control, and a group entry must never be mirrored here.
    fn validate_personal_projection(&self, state: &GameState) -> Result<(), GameplayError> {
        let narrative = state.narrative.as_ref();
        for (actor, quests) in &self.personal_quests {
            for (quest, status) in quests {
                let actual = narrative
                    .and_then(|narrative| narrative.personal_quest(*actor, *quest))
                    .map_or(QuestStatus::Available, |entry| entry.status);
                if actual != *status {
                    return Err(invalid(
                        "personal quest status differs from retained actions",
                    ));
                }
            }
        }
        let Some(narrative) = narrative else {
            return Ok(());
        };
        for (actor, quests) in &narrative.personal_quests {
            for (quest, entry) in quests {
                if self.document.quest_scope(*quest) != QuestScope::Personal {
                    continue;
                }
                if self.quest_status(*actor, *quest) != entry.status {
                    return Err(invalid(
                        "personal quest status differs from retained actions",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl GameSession {
    /// Every save kind justifies its inventories, pickups, quest states and
    /// containers from the retained journal. A v1/v2 document without containers
    /// or narrative still carries pickups and dialogue quests, so the absence of
    /// those features is not proof that nothing has to be replayed.
    pub(crate) fn validate_inventory_ledger(&self) -> Result<(), GameplayError> {
        self.validate_linked_inventory_ledger()
    }

    /// The opening balance is checked even before the first campaign transfer.
    pub(crate) fn validate_linked_inventory_ledger(&self) -> Result<(), GameplayError> {
        // Every save kind reaches this method. Trading keeps its own offer
        // statuses in `TradeLedger`, so validate its journal here before the
        // inventory replay settles the accepted stacks.
        self.validate_trade_journal()?;
        let transfers = &self.state.inventory_transfers;
        let mut previous_transfer = 0;
        let mut previous_action = 0;
        for receipt in transfers {
            if receipt.transfer.sequence <= previous_transfer
                || receipt.after_action < previous_action
                || receipt.after_action > self.state.sequence
            {
                return Err(invalid("campaign inventory timeline is invalid"));
            }
            previous_transfer = receipt.transfer.sequence;
            previous_action = receipt.after_action;
        }
        if self
            .state
            .contacts
            .values()
            .flat_map(|contact| &contact.events)
            .chain(self.state.last_frame.iter().flat_map(|frame| &frame.events))
            .any(is_item_event)
        {
            return Err(invalid(
                "item event outside an authoritative action receipt",
            ));
        }
        let mut ledger = ItemLedger::new(&self.document);
        let mut transfers = transfers.iter().peekable();
        for receipt in &self.state.receipts {
            while let Some(transfer) =
                transfers.next_if(|entry| entry.after_action < receipt.sequence)
            {
                ledger
                    .carry(&transfer.transfer)
                    .map_err(|error| invalid(error.to_string()))?;
            }
            let historical = if matches!(receipt.request.action, GameAction::StartWorkshop { .. }) {
                self.character_at_sequence(receipt.request.actor, Some(receipt.sequence))?
            } else {
                None
            };
            ledger
                .apply(receipt, historical.as_ref())
                .map_err(|error| invalid(error.to_string()))?;
            ledger.release_missing_items();
        }
        for transfer in transfers {
            ledger
                .carry(&transfer.transfer)
                .map_err(|error| invalid(error.to_string()))?;
        }
        for (id, inventory) in &ledger.actors {
            if self.state.actors.get(id).is_none_or(|actor| {
                actor.inventory != *inventory
                    || ledger.equipment.get(id).map_or_else(
                        || !actor.equipped.is_empty(),
                        |slots| *slots != actor.equipped,
                    )
            }) {
                return Err(invalid("actor inventory differs from retained actions"));
            }
        }
        for (id, container) in &ledger.containers {
            if self
                .state
                .objects
                .get(id)
                .and_then(|object| object.container.as_ref())
                != Some(container)
            {
                return Err(invalid(
                    "container inventory or lock differs from retained actions",
                ));
            }
        }
        if self
            .state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.workshop.as_ref())
            .map(|workshop| &workshop.shops)
            != self
                .document
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.workshop.as_ref())
                .map(|_| &ledger.shops)
        {
            return Err(invalid("shop stock differs from retained actions"));
        }
        if self
            .state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.workshop.as_ref())
            .map(|workshop| &workshop.actors)
            != self
                .document
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.workshop.as_ref())
                .map(|_| &ledger.workshops)
        {
            return Err(invalid("workshop state differs from retained actions"));
        }
        for object in &self.document.objects {
            if matches!(object.kind, ObjectKind::Pickup { .. })
                && self
                    .state
                    .objects
                    .get(&object.id)
                    .is_none_or(|current| current.consumed != ledger.pickups.contains(&object.id))
            {
                return Err(invalid("pickup consumption differs from retained actions"));
            }
        }
        if ledger.quests != self.state.quests {
            return Err(invalid("quest states differ from retained actions"));
        }
        ledger.validate_personal_projection(&self.state)?;
        Ok(())
    }
}
