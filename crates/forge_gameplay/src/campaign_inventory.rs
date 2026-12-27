//! An inventory handover has equal and opposite entries in two area saves.
use crate::{ActorRole, GameSession, GameplayError, containers::insert_units};
use forge_core::{AreaId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignInventoryTransfer {
    pub sequence: u64,
    pub origin: AreaId,
    pub destination: AreaId,
    pub departing_actor: EntityId,
    pub arriving_actor: EntityId,
    pub items: BTreeMap<EntityId, u32>,
    /// Explicit carried slots for the versioned bidirectional solo contract.
    /// Absent retains the historical transfer representation and behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment: Option<crate::EquippedItems>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TransferReceipt {
    pub(crate) after_action: u64,
    pub(crate) transfer: CampaignInventoryTransfer,
}

pub(crate) fn withdraw(
    inventory: &mut BTreeMap<EntityId, u32>,
    item: EntityId,
    quantity: u32,
) -> Result<(), GameplayError> {
    let remaining = inventory
        .get(&item)
        .copied()
        .unwrap_or_default()
        .checked_sub(quantity)
        .ok_or_else(|| GameplayError::ActionRefused("source has insufficient items".into()))?;
    if remaining == 0 {
        inventory.remove(&item);
    } else {
        inventory.insert(item, remaining);
    }
    Ok(())
}

impl GameSession {
    #[must_use]
    pub fn campaign_inventory_transfers(
        &self,
    ) -> impl DoubleEndedIterator<Item = &CampaignInventoryTransfer> {
        self.state
            .inventory_transfers
            .iter()
            .map(|receipt| &receipt.transfer)
    }

    /// Carry as many compatible units as fit. Other units remain in their
    /// original area and are available to a later compatible destination.
    pub fn carry_campaign_inventory_to(
        &mut self,
        destination: &mut Self,
        departing_actor: EntityId,
        arriving_actor: EntityId,
        sequence: u64,
    ) -> Result<Option<CampaignInventoryTransfer>, GameplayError> {
        let arriving = destination.player_inventory_capacity(arriving_actor)?;
        self.player_inventory_capacity(departing_actor)?;
        let carried = &destination.state.actors[&arriving_actor].inventory;
        let mut room = u64::from(arriving)
            .saturating_sub(carried.values().map(|&value| u64::from(value)).sum());
        let mut items = BTreeMap::new();
        for (&item, &quantity) in &self.state.actors[&departing_actor].inventory {
            let Some(stack) = destination.document.item(item) else {
                continue;
            };
            if self
                .document
                .item(item)
                .is_none_or(|source| !source.compatible_inventory_item(stack))
            {
                continue;
            }
            let stack_room = stack
                .max_stack
                .saturating_sub(carried.get(&item).copied().unwrap_or(0));
            let accepted = quantity
                .min(stack_room)
                .min(u32::try_from(room).expect("inventory capacity"));
            if accepted != 0 {
                items.insert(item, accepted);
                room -= u64::from(accepted);
            }
        }
        if items.is_empty() {
            return Ok(None);
        }
        let transfer = CampaignInventoryTransfer {
            sequence,
            origin: self.document.area_id,
            destination: destination.document.area_id,
            departing_actor,
            arriving_actor,
            items,
            equipment: None,
        };
        self.apply_campaign_inventory_transfer(destination, &transfer)?;
        Ok(Some(transfer))
    }

    /// A one-way passage cannot leave even part of the bag behind. Unlike a
    /// cooperative campaign, neither the pair nor the selected actors can vary.
    pub(crate) fn carry_linked_solo(
        &mut self,
        destination: &mut Self,
    ) -> Result<Option<CampaignInventoryTransfer>, GameplayError> {
        self.document.validate()?;
        destination.document.validate()?;
        if self.document.module_id != destination.document.module_id
            || self.document.area_id == destination.document.area_id
            || !self.state.inventory_transfers.is_empty()
            || !destination.state.inventory_transfers.is_empty()
        {
            return Err(GameplayError::ActionRefused(
                "invalid fresh solo edge".into(),
            ));
        }
        let departing_actor = self.document.player;
        let arriving_actor = destination.document.player;
        let items = &self.state.actors[&departing_actor].inventory;
        if items.is_empty() {
            return Ok(None);
        }
        let capacity = destination
            .document
            .actor(arriving_actor)
            .ok_or_else(|| GameplayError::MissingReference(arriving_actor.to_string()))?
            .inventory_capacity;
        let transfer = CampaignInventoryTransfer {
            sequence: 1,
            origin: self.document.area_id,
            destination: destination.document.area_id,
            departing_actor,
            arriving_actor,
            items: items.clone(),
            equipment: None,
        };
        self.apply_checked(destination, &transfer, capacity)?;
        Ok(Some(transfer))
    }

    /// Move the complete solo bag and its equipped slots with a shared passage sequence.
    /// Both snapshots remain unchanged if any item, slot, ability or capacity is invalid.
    pub fn carry_linked_solo_v2(
        &mut self,
        destination: &mut Self,
        sequence: u64,
    ) -> Result<Option<CampaignInventoryTransfer>, GameplayError> {
        self.document.validate()?;
        destination.document.validate()?;
        if self.document.module_id != destination.document.module_id
            || self.document.area_id == destination.document.area_id
            || sequence == 0
            || self
                .campaign_inventory_transfers()
                .next_back()
                .is_some_and(|prior| prior.sequence >= sequence)
            || destination
                .campaign_inventory_transfers()
                .next_back()
                .is_some_and(|prior| prior.sequence >= sequence)
        {
            return Err(GameplayError::ActionRefused("invalid solo edge".into()));
        }
        let departing_actor = self.document.player;
        let arriving_actor = destination.document.player;
        let items = self.state.actors[&departing_actor].inventory.clone();
        let equipment = self.state.actors[&departing_actor].equipped.clone();
        let arrival = &destination.state.actors[&arriving_actor];
        if !arrival.inventory.is_empty() || !arrival.equipped.is_empty() {
            return Err(GameplayError::ActionRefused(
                "destination already owns inventory or equipment".into(),
            ));
        }
        if items.is_empty() {
            if !equipment.is_empty() {
                return Err(GameplayError::ActionRefused(
                    "equipped item is absent from the bag".into(),
                ));
            }
            return Ok(None);
        }
        let capacity = destination
            .document
            .actor(arriving_actor)
            .ok_or_else(|| GameplayError::MissingReference(arriving_actor.to_string()))?
            .inventory_capacity;
        let transfer = CampaignInventoryTransfer {
            sequence,
            origin: self.document.area_id,
            destination: destination.document.area_id,
            departing_actor,
            arriving_actor,
            items,
            equipment: Some(equipment),
        };
        let mut origin = self.clone();
        let mut target = destination.clone();
        origin.apply_checked(&mut target, &transfer, capacity)?;
        origin.validate_linked_inventory_ledger()?;
        target.validate_linked_inventory_ledger()?;
        *self = origin;
        *destination = target;
        Ok(Some(transfer))
    }

    /// Both sides are validated before either inventory changes.
    pub fn apply_campaign_inventory_transfer(
        &mut self,
        destination: &mut Self,
        transfer: &CampaignInventoryTransfer,
    ) -> Result<(), GameplayError> {
        let capacity = destination.player_inventory_capacity(transfer.arriving_actor)?;
        self.player_inventory_capacity(transfer.departing_actor)?;
        self.apply_checked(destination, transfer, capacity)
    }

    fn apply_checked(
        &mut self,
        destination: &mut Self,
        transfer: &CampaignInventoryTransfer,
        capacity: u32,
    ) -> Result<(), GameplayError> {
        if transfer.sequence == 0
            || transfer.origin != self.document.area_id
            || transfer.destination != destination.document.area_id
            || transfer.origin == transfer.destination
            || self.document.module_id != destination.document.module_id
            || transfer.items.is_empty()
            || self
                .campaign_inventory_transfers()
                .next_back()
                .is_some_and(|prior| prior.sequence >= transfer.sequence)
            || destination
                .campaign_inventory_transfers()
                .next_back()
                .is_some_and(|prior| prior.sequence >= transfer.sequence)
        {
            return Err(GameplayError::ActionRefused(
                "invalid campaign inventory route or sequence".into(),
            ));
        }
        let mut before = self.state.actors[&transfer.departing_actor]
            .inventory
            .clone();
        let mut after = destination.state.actors[&transfer.arriving_actor]
            .inventory
            .clone();
        for (&item, &quantity) in &transfer.items {
            if quantity == 0
                || self
                    .document
                    .item(item)
                    .zip(destination.document.item(item))
                    .is_none_or(|(left, right)| !left.compatible_inventory_item(right))
            {
                return Err(GameplayError::ActionRefused(
                    "incompatible campaign item".into(),
                ));
            }
            withdraw(&mut before, item, quantity)?;
            insert_units(&destination.document, &mut after, capacity, item, quantity)?;
        }
        // Compute both equipment states before mutating either session.
        let source_equipment = &self.state.actors[&transfer.departing_actor].equipped;
        let mut destination_equipment = destination.state.actors[&transfer.arriving_actor]
            .equipped
            .clone();
        if let Some(carried) = &transfer.equipment {
            if carried != source_equipment
                || self.state.actors[&transfer.departing_actor].inventory != transfer.items
                || !destination.state.actors[&transfer.arriving_actor]
                    .inventory
                    .is_empty()
                || !destination_equipment.is_empty()
            {
                return Err(GameplayError::ActionRefused(
                    "incompatible solo equipment state".into(),
                ));
            }
            for (&slot, &item) in carried {
                destination.document.change_equipment(
                    transfer.arriving_actor,
                    &after,
                    &mut destination_equipment,
                    slot,
                    Some(item),
                )?;
            }
        }
        for (session, actor, inventory, receiving) in [
            (self, transfer.departing_actor, before, false),
            (destination, transfer.arriving_actor, after, true),
        ] {
            let owner = session
                .state
                .actors
                .get_mut(&actor)
                .expect("validated player");
            owner.equipped.retain(|_, id| inventory.contains_key(id));
            owner.inventory = inventory;
            if receiving && transfer.equipment.is_some() {
                owner.equipped = destination_equipment.clone();
            }
            session.state.inventory_transfers.push(TransferReceipt {
                after_action: session.state.sequence,
                transfer: transfer.clone(),
            });
        }
        Ok(())
    }

    fn player_inventory_capacity(&self, actor: EntityId) -> Result<u32, GameplayError> {
        let definition = self
            .document
            .actor(actor)
            .filter(|actor| actor.role == ActorRole::Player)
            .ok_or_else(|| GameplayError::MissingReference(actor.to_string()))?;
        if self
            .document
            .actors
            .iter()
            .filter(|actor| actor.role == ActorRole::Player)
            .nth(1)
            .is_none()
        {
            return Err(GameplayError::ActionRefused(
                "campaign inventory requires cooperative actors".into(),
            ));
        }
        Ok(definition.inventory_capacity)
    }
}
