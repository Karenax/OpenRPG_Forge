//! Consensual player-to-player exchange derived from the bounded action journal.
//!
//! A proposal, its acceptance and its cancellation are ordinary action receipts.
//! The proposal command ID is the offer identity. No pending-offer field is added
//! to `GameState`: `TradeLedger` rebuilds every offer and its status from the
//! retained receipts, and `validate_trade_journal` proves that each trade event
//! matches its action and its source.
//!
//! A trade moves at most one declared item stack per side. The requested stack
//! is optional (a gift), and any authored item may act as currency. Quantities
//! are positive and bounded by `ItemDefinition::max_stack`; acceptance also
//! checks current possession, both inventory capacities and interaction range.
//! Both inventories are computed before either is committed, so a refusal leaves
//! the cloned `GameState` untouched. Only the named recipient can accept, only
//! the sender can cancel, and a second settlement of the same offer is refused.

use crate::campaign_inventory::withdraw;
use crate::container_ledger::Inventory;
use crate::containers::insert_units;
use crate::{
    ActorRole, ActorState, GameAction, GameReceipt, GameRequest, GameSession, GameState,
    GameplayDocument, GameplayError, GameplayEvent, QuestConsumption,
};
use forge_core::{CommandId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One declared item and a positive quantity.
///
/// The shape is the same as `QuestConsumption`, so an authored item used as
/// currency follows the existing capacity and stack rules without a new field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TradeStack {
    pub item: EntityId,
    pub quantity: u32,
}

impl TradeStack {
    #[must_use]
    pub const fn new(item: EntityId, quantity: u32) -> Self {
        Self { item, quantity }
    }

    /// A stack must reference a declared item and fit its authored maximum.
    pub fn validate(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        if self.quantity == 0 {
            return Err(refused("trade quantity must be positive"));
        }
        let item = document
            .item(self.item)
            .ok_or_else(|| GameplayError::MissingReference(self.item.to_string()))?;
        if self.quantity > item.max_stack {
            return Err(refused("trade stack exceeds the authored maximum"));
        }
        Ok(())
    }
}

impl From<QuestConsumption> for TradeStack {
    fn from(value: QuestConsumption) -> Self {
        Self {
            item: value.item,
            quantity: value.quantity,
        }
    }
}

impl From<TradeStack> for QuestConsumption {
    fn from(value: TradeStack) -> Self {
        Self {
            item: value.item,
            quantity: value.quantity,
        }
    }
}

/// A durable offer. `id` is the `command_id` of the proposal receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TradeOffer {
    pub id: CommandId,
    pub sender: EntityId,
    pub recipient: EntityId,
    pub offered: TradeStack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested: Option<TradeStack>,
}

impl TradeOffer {
    pub fn validate(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        if self.sender == self.recipient {
            return Err(refused("trade parties must differ"));
        }
        for (actor, role) in [
            (self.sender, "trade sender must be a player"),
            (self.recipient, "trade recipient must be a player"),
        ] {
            let definition = document
                .actor(actor)
                .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
            if definition.role != ActorRole::Player {
                return Err(refused(role));
            }
        }
        self.offered.validate(document)?;
        document.check_trade_price(self.offered, self.requested)?;
        if let Some(requested) = self.requested {
            requested.validate(document)?;
            document.check_trade_price(requested, Some(self.offered))?;
        }
        Ok(())
    }
}

/// Status rebuilt from receipts; never stored separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TradeStatus {
    Open,
    Accepted { acceptance: CommandId },
    Cancelled { cancellation: CommandId },
}

/// Read model for Studio panels and tests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TradeOfferView {
    pub offer: TradeOffer,
    pub status: TradeStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TradeAction {
    Propose {
        recipient: EntityId,
        offered: TradeStack,
        requested: Option<TradeStack>,
    },
    Accept {
        offer: CommandId,
    },
    Cancel {
        offer: CommandId,
    },
}

fn parse_trade_action(action: &GameAction) -> Option<TradeAction> {
    match action {
        GameAction::ProposeTrade {
            recipient,
            offered,
            requested,
        } => Some(TradeAction::Propose {
            recipient: *recipient,
            offered: *offered,
            requested: *requested,
        }),
        GameAction::AcceptTrade { offer } => Some(TradeAction::Accept { offer: *offer }),
        GameAction::CancelTrade { offer } => Some(TradeAction::Cancel { offer: *offer }),
        _ => None,
    }
}

/// The journal outcome attached to one trade receipt.
#[derive(Clone, Debug)]
pub(crate) enum TradeObservation {
    None,
    Proposed(TradeOffer),
    Accepted(TradeOffer),
    Cancelled(TradeOffer),
}

/// Rebuilds offers and their terminal status from receipts only.
#[derive(Clone, Debug, Default)]
pub(crate) struct TradeLedger {
    offers: BTreeMap<CommandId, TradeOffer>,
    statuses: BTreeMap<CommandId, TradeStatus>,
    order: Vec<CommandId>,
    commands: BTreeSet<CommandId>,
}

impl TradeLedger {
    pub(crate) fn from_receipts(receipts: &[GameReceipt]) -> Result<Self, GameplayError> {
        let mut ledger = Self::default();
        for receipt in receipts {
            ledger.observe(&receipt.request)?;
        }
        Ok(ledger)
    }

    /// Feed one retained receipt in sequence order.
    pub(crate) fn observe(
        &mut self,
        request: &GameRequest,
    ) -> Result<TradeObservation, GameplayError> {
        let Some(action) = parse_trade_action(&request.action) else {
            return Ok(TradeObservation::None);
        };
        if !self.commands.insert(request.command_id) {
            return Err(invalid("duplicate trade command ID"));
        }
        match action {
            TradeAction::Propose {
                recipient,
                offered,
                requested,
            } => {
                if recipient == request.actor {
                    return Err(invalid("trade parties must differ"));
                }
                if offered.quantity == 0
                    || requested.is_some_and(|requested| requested.quantity == 0)
                {
                    return Err(invalid("trade quantities must be positive"));
                }
                let offer = TradeOffer {
                    id: request.command_id,
                    sender: request.actor,
                    recipient,
                    offered,
                    requested,
                };
                self.statuses.insert(offer.id, TradeStatus::Open);
                self.order.push(offer.id);
                self.offers.insert(offer.id, offer.clone());
                Ok(TradeObservation::Proposed(offer))
            }
            TradeAction::Accept { offer } => {
                let proposal = self
                    .offers
                    .get(&offer)
                    .cloned()
                    .ok_or_else(|| invalid("trade offer has no proposal"))?;
                if proposal.recipient != request.actor {
                    return Err(invalid("trade acceptance actor is not the recipient"));
                }
                match self.statuses.get(&offer) {
                    Some(TradeStatus::Open) => {}
                    Some(TradeStatus::Accepted { .. }) => {
                        return Err(invalid("trade offer accepted twice"));
                    }
                    Some(TradeStatus::Cancelled { .. }) => {
                        return Err(invalid("trade offer accepted after cancellation"));
                    }
                    None => return Err(invalid("trade offer status is absent")),
                }
                self.statuses.insert(
                    offer,
                    TradeStatus::Accepted {
                        acceptance: request.command_id,
                    },
                );
                Ok(TradeObservation::Accepted(proposal))
            }
            TradeAction::Cancel { offer } => {
                let proposal = self
                    .offers
                    .get(&offer)
                    .cloned()
                    .ok_or_else(|| invalid("trade offer has no proposal"))?;
                if proposal.sender != request.actor {
                    return Err(invalid("trade cancellation actor is not the sender"));
                }
                match self.statuses.get(&offer) {
                    Some(TradeStatus::Open) => {}
                    Some(TradeStatus::Accepted { .. }) => {
                        return Err(invalid("accepted trade cannot be cancelled"));
                    }
                    Some(TradeStatus::Cancelled { .. }) => {
                        return Err(invalid("trade offer cancelled twice"));
                    }
                    None => return Err(invalid("trade offer status is absent")),
                }
                self.statuses.insert(
                    offer,
                    TradeStatus::Cancelled {
                        cancellation: request.command_id,
                    },
                );
                Ok(TradeObservation::Cancelled(proposal))
            }
        }
    }

    pub(crate) fn acceptance_target(
        &self,
        offer: CommandId,
        actor: EntityId,
    ) -> Result<TradeOffer, GameplayError> {
        let proposal = self
            .offers
            .get(&offer)
            .ok_or_else(|| refused("trade offer is unknown"))?;
        if proposal.recipient != actor {
            return Err(refused("only the offer recipient can accept it"));
        }
        match self.statuses.get(&offer) {
            Some(TradeStatus::Open) => Ok(proposal.clone()),
            Some(TradeStatus::Accepted { .. }) => Err(refused("trade offer was already accepted")),
            Some(TradeStatus::Cancelled { .. }) => Err(refused("trade offer was cancelled")),
            None => Err(refused("trade offer is unknown")),
        }
    }

    pub(crate) fn cancellation_target(
        &self,
        offer: CommandId,
        actor: EntityId,
    ) -> Result<TradeOffer, GameplayError> {
        let proposal = self
            .offers
            .get(&offer)
            .ok_or_else(|| refused("trade offer is unknown"))?;
        if proposal.sender != actor {
            return Err(refused("only the offer sender can cancel it"));
        }
        match self.statuses.get(&offer) {
            Some(TradeStatus::Open) => Ok(proposal.clone()),
            Some(TradeStatus::Accepted { .. }) => {
                Err(refused("accepted trade cannot be cancelled"))
            }
            Some(TradeStatus::Cancelled { .. }) => {
                Err(refused("trade offer was already cancelled"))
            }
            None => Err(refused("trade offer is unknown")),
        }
    }

    fn views(&self) -> impl Iterator<Item = TradeOfferView> + '_ {
        self.order.iter().filter_map(|id| {
            Some(TradeOfferView {
                offer: self.offers.get(id)?.clone(),
                status: *self.statuses.get(id)?,
            })
        })
    }
}

/// Compute both post-trade inventories without touching either input map.
///
/// Withdrawals happen before insertions, so a same-item exchange frees the paid
/// units before checking the incoming stack. Any failure leaves both maps as
/// they were, which is what makes the acceptance atomic inside `GameSession`.
pub(crate) fn settled_inventories(
    document: &GameplayDocument,
    offer: &TradeOffer,
    sender_inventory: &Inventory,
    recipient_inventory: &Inventory,
) -> Result<(Inventory, Inventory), GameplayError> {
    offer.validate(document)?;
    let sender_capacity = document
        .actor(offer.sender)
        .ok_or_else(|| GameplayError::MissingReference(offer.sender.to_string()))?
        .inventory_capacity;
    let recipient_capacity = document
        .actor(offer.recipient)
        .ok_or_else(|| GameplayError::MissingReference(offer.recipient.to_string()))?
        .inventory_capacity;
    let mut sender = sender_inventory.clone();
    let mut recipient = recipient_inventory.clone();
    if sender.get(&offer.offered.item).copied().unwrap_or(0) < offer.offered.quantity {
        return Err(refused("sender lacks the offered items"));
    }
    if let Some(requested) = offer.requested
        && recipient.get(&requested.item).copied().unwrap_or(0) < requested.quantity
    {
        return Err(refused("recipient lacks the requested items"));
    }
    withdraw(&mut sender, offer.offered.item, offer.offered.quantity)?;
    if let Some(requested) = offer.requested {
        withdraw(&mut recipient, requested.item, requested.quantity)?;
    }
    if let Some(requested) = offer.requested {
        insert_units(
            document,
            &mut sender,
            sender_capacity,
            requested.item,
            requested.quantity,
        )
        .map_err(|error| refused(format!("sender cannot receive payment: {error}")))?;
    }
    insert_units(
        document,
        &mut recipient,
        recipient_capacity,
        offer.offered.item,
        offer.offered.quantity,
    )
    .map_err(|error| {
        refused(format!(
            "recipient cannot receive the offered stack: {error}"
        ))
    })?;
    Ok((sender, recipient))
}

impl GameSession {
    /// Record a consensual offer without moving any item.
    pub(crate) fn apply_trade_proposal(
        &self,
        state: &mut GameState,
        command_id: CommandId,
        sender: EntityId,
        recipient: EntityId,
        offered: TradeStack,
        requested: Option<TradeStack>,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let recipient_state = self.validate_trade_party(state, recipient)?;
        self.validate_trade_party(state, sender)?;
        let offer = TradeOffer {
            id: command_id,
            sender,
            recipient,
            offered,
            requested,
        };
        offer.validate(&self.document)?;
        Self::within(
            state,
            sender,
            recipient_state.position,
            self.document.profile.interaction_range_m,
        )?;
        let available = state
            .actors
            .get(&sender)
            .ok_or_else(|| GameplayError::MissingReference(sender.to_string()))?
            .inventory
            .get(&offered.item)
            .copied()
            .unwrap_or(0);
        if available < offered.quantity {
            return Err(refused("sender lacks the offered items"));
        }
        Ok(vec![GameplayEvent::TradeProposed { offer }])
    }

    /// Settle the named offer only when its recipient accepts it.
    pub(crate) fn apply_trade_acceptance(
        &self,
        state: &mut GameState,
        actor: EntityId,
        offer_id: CommandId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let ledger = TradeLedger::from_receipts(&state.receipts)?;
        let offer = ledger.acceptance_target(offer_id, actor)?;
        self.validate_trade_party(state, offer.sender)?;
        let recipient_state = self.validate_trade_party(state, offer.recipient)?;
        let sender_position = state
            .actors
            .get(&offer.sender)
            .ok_or_else(|| GameplayError::MissingReference(offer.sender.to_string()))?
            .position;
        Self::within(
            state,
            offer.recipient,
            sender_position,
            self.document.profile.interaction_range_m,
        )?;
        let sender_inventory = state
            .actors
            .get(&offer.sender)
            .ok_or_else(|| GameplayError::MissingReference(offer.sender.to_string()))?
            .inventory
            .clone();
        let recipient_inventory = &recipient_state.inventory;
        let (sender, recipient) = settled_inventories(
            &self.document,
            &offer,
            &sender_inventory,
            recipient_inventory,
        )?;
        state
            .actors
            .get_mut(&offer.sender)
            .ok_or_else(|| GameplayError::MissingReference(offer.sender.to_string()))?
            .inventory = sender;
        state
            .actors
            .get_mut(&offer.recipient)
            .ok_or_else(|| GameplayError::MissingReference(offer.recipient.to_string()))?
            .inventory = recipient;
        Ok(vec![GameplayEvent::TradeAccepted { offer }])
    }

    /// Cancel an open offer. Cancellation never moves items.
    pub(crate) fn apply_trade_cancellation(
        &self,
        state: &GameState,
        actor: EntityId,
        offer_id: CommandId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let ledger = TradeLedger::from_receipts(&state.receipts)?;
        let offer = ledger.cancellation_target(offer_id, actor)?;
        self.validate_trade_party(state, offer.sender)?;
        offer.validate(&self.document)?;
        Ok(vec![GameplayEvent::TradeCancelled { offer }])
    }

    /// All offers still present in the bounded journal, in proposal order.
    pub fn trade_offers(&self) -> Result<Vec<TradeOfferView>, GameplayError> {
        Ok(TradeLedger::from_receipts(&self.state.receipts)?
            .views()
            .collect())
    }

    /// Offers visible to one participant; other players do not receive them.
    pub fn trade_offers_for(&self, actor: EntityId) -> Result<Vec<TradeOfferView>, GameplayError> {
        Ok(self
            .trade_offers()?
            .into_iter()
            .filter(|view| view.offer.sender == actor || view.offer.recipient == actor)
            .collect())
    }

    pub fn trade_offer(&self, offer: CommandId) -> Result<Option<TradeOfferView>, GameplayError> {
        Ok(TradeLedger::from_receipts(&self.state.receipts)?
            .views()
            .find(|view| view.offer.id == offer))
    }

    /// Replay every trade receipt and require exactly one matching event.
    pub(crate) fn validate_trade_journal(&self) -> Result<(), GameplayError> {
        let mut ledger = TradeLedger::default();
        for receipt in &self.state.receipts {
            let observation = ledger.observe(&receipt.request)?;
            match observation {
                TradeObservation::None => {
                    if receipt.events.iter().any(is_trade_event) {
                        return Err(invalid("trade event outside a trade action"));
                    }
                }
                TradeObservation::Proposed(offer) => {
                    self.validate_trade_offer(&offer)?;
                    require_trade_event(receipt, &GameplayEvent::TradeProposed { offer })?;
                }
                TradeObservation::Accepted(offer) => {
                    self.validate_trade_offer(&offer)?;
                    require_trade_event(receipt, &GameplayEvent::TradeAccepted { offer })?;
                }
                TradeObservation::Cancelled(offer) => {
                    self.validate_trade_offer(&offer)?;
                    require_trade_event(receipt, &GameplayEvent::TradeCancelled { offer })?;
                }
            }
        }
        if self
            .state
            .contacts
            .values()
            .flat_map(|contact| &contact.events)
            .chain(self.state.last_frame.iter().flat_map(|frame| &frame.events))
            .any(is_trade_event)
        {
            return Err(invalid(
                "trade event outside an authoritative action receipt",
            ));
        }
        Ok(())
    }

    /// Hook for `integrity::validate_saved_action`.
    pub(crate) fn validate_trade_action(&self, request: &GameRequest) -> bool {
        match &request.action {
            GameAction::ProposeTrade {
                recipient,
                offered,
                requested,
            } => {
                request.actor != *recipient
                    && self.player_definition(request.actor)
                    && self.player_definition(*recipient)
                    && self.valid_trade_stack(*offered)
                    && requested
                        .as_ref()
                        .is_none_or(|requested| self.valid_trade_stack(*requested))
            }
            GameAction::AcceptTrade { offer } | GameAction::CancelTrade { offer } => {
                *offer != request.command_id
                    && self.player_definition(request.actor)
                    && self
                        .state
                        .receipts
                        .iter()
                        .any(|receipt| receipt.request.command_id == *offer)
            }
            _ => false,
        }
    }

    /// Hook for `integrity::validate_event`.
    pub(crate) fn validate_trade_event(&self, event: &GameplayEvent) -> bool {
        let (GameplayEvent::TradeProposed { offer }
        | GameplayEvent::TradeAccepted { offer }
        | GameplayEvent::TradeCancelled { offer }) = event
        else {
            return false;
        };
        offer.validate(&self.document).is_ok()
    }

    fn validate_trade_offer(&self, offer: &TradeOffer) -> Result<(), GameplayError> {
        offer
            .validate(&self.document)
            .map_err(|error| invalid(error.to_string()))
    }

    fn player_definition(&self, actor: EntityId) -> bool {
        self.document
            .actor(actor)
            .is_some_and(|definition| definition.role == ActorRole::Player)
    }

    fn valid_trade_stack(&self, stack: TradeStack) -> bool {
        stack.quantity > 0
            && self
                .document
                .item(stack.item)
                .is_some_and(|item| stack.quantity <= item.max_stack)
    }

    fn validate_trade_party<'a>(
        &self,
        state: &'a GameState,
        actor: EntityId,
    ) -> Result<&'a ActorState, GameplayError> {
        let definition = self
            .document
            .actor(actor)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
        if definition.role != ActorRole::Player {
            return Err(refused("trade requires player actors"));
        }
        let status = state
            .actors
            .get(&actor)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
        if !status.active || status.vitality == 0 {
            return Err(refused("trade actor is absent or defeated"));
        }
        Ok(status)
    }
}

fn is_trade_event(event: &GameplayEvent) -> bool {
    matches!(
        event,
        GameplayEvent::TradeProposed { .. }
            | GameplayEvent::TradeAccepted { .. }
            | GameplayEvent::TradeCancelled { .. }
    )
}

fn require_trade_event(
    receipt: &GameReceipt,
    expected: &GameplayEvent,
) -> Result<(), GameplayError> {
    let mut events = receipt.events.iter().filter(|event| is_trade_event(event));
    let Some(actual) = events.next() else {
        return Err(invalid("trade action has no trade event"));
    };
    if events.next().is_some() || actual != expected {
        return Err(invalid("trade event does not match its action"));
    }
    Ok(())
}

fn refused(message: impl Into<String>) -> GameplayError {
    GameplayError::ActionRefused(message.into())
}

fn invalid(message: impl Into<String>) -> GameplayError {
    let message = message.into();
    GameplayError::IncompatibleSave(format!("trade ledger: {message}"))
}

#[cfg(test)]
mod tests;
