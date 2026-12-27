//! Inventory units stay in the bag. Slots reference an owned unit by item type.
//! Losing the last unit through an authoritative action releases its slot.
use crate::{
    GameSession, GameState, GameplayDocument, GameplayError, GameplayEvent, ItemDefinition,
    TradeStack,
};
use forge_core::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EquipmentSlot {
    Head,
    Body,
    Hand,
    Accessory,
}

impl EquipmentSlot {
    pub const ALL: [Self; 4] = [Self::Head, Self::Body, Self::Hand, Self::Accessory];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Head => "Tête",
            Self::Body => "Corps",
            Self::Hand => "Main",
            Self::Accessory => "Accessoire",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Body => "body",
            Self::Hand => "hand",
            Self::Accessory => "accessory",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentDefinition {
    pub slot: EquipmentSlot,
    pub attack_protection_bonus: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_ability: Option<EntityId>,
}

/// A fixed price is the currency stack for one unit, in either trade direction.
/// Items without a listed price retain the original negotiation and gift rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemRules {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment: Option<EquipmentDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<TradeStack>,
}

pub type EquippedItems = BTreeMap<EquipmentSlot, EntityId>;

impl ItemDefinition {
    /// Names may differ across areas; the same stack must keep its effects and value.
    #[must_use]
    pub fn compatible_inventory_item(&self, other: &Self) -> bool {
        self.id == other.id && self.max_stack == other.max_stack && self.rules == other.rules
    }

    #[must_use]
    pub fn equipment(&self) -> Option<EquipmentDefinition> {
        self.rules?.equipment
    }

    #[must_use]
    pub fn unit_price(&self) -> Option<TradeStack> {
        self.rules?.unit_price
    }

    pub(crate) fn validate_rules(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        let Some(rules) = self.rules else {
            return Ok(());
        };
        let invalid =
            |reason: &str| GameplayError::InvalidDocument(format!("item {}: {reason}", self.id));
        if rules.version != 1 || (rules.equipment.is_none() && rules.unit_price.is_none()) {
            return Err(invalid("unsupported or empty item rules"));
        }
        if let Some(gear) = rules.equipment {
            if gear.attack_protection_bonus == 0
                || gear.attack_protection_bonus > crate::MAX_ABILITY_POINTS
            {
                return Err(invalid("equipment protection outside supported bounds"));
            }
            if let Some(required) = gear.required_ability
                && document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.ability(required))
                    .is_none()
            {
                return Err(invalid("unknown required ability"));
            }
        }
        if let Some(price) = rules.unit_price {
            let currency = document
                .item(price.item)
                .ok_or_else(|| invalid("unknown price currency"))?;
            if price.item == self.id
                || price.quantity == 0
                || price.quantity > currency.max_stack
                || currency.unit_price().is_some()
            {
                return Err(invalid("invalid price or currency is itself priced"));
            }
        }
        Ok(())
    }
}

fn refused(reason: &str) -> GameplayError {
    GameplayError::ActionRefused(format!("equipment: {reason}"))
}

impl GameplayDocument {
    pub(crate) fn change_equipment(
        &self,
        actor: EntityId,
        bag: &BTreeMap<EntityId, u32>,
        equipped: &mut EquippedItems,
        slot: EquipmentSlot,
        item: Option<EntityId>,
    ) -> Result<GameplayEvent, GameplayError> {
        let previous = equipped.get(&slot).copied();
        if previous == item {
            return Err(refused("slot already in the requested state"));
        }
        if let Some(id) = item {
            let gear = self
                .item(id)
                .and_then(ItemDefinition::equipment)
                .ok_or_else(|| refused("item is not wearable"))?;
            if gear.slot != slot || bag.get(&id).copied().unwrap_or_default() == 0 {
                return Err(refused("item is absent or incompatible with this slot"));
            }
            if gear
                .required_ability
                .is_some_and(|required| !self.ability_ids_for(actor).contains(&required))
            {
                return Err(refused("required ability was not acquired"));
            }
            equipped.insert(slot, id);
        } else {
            equipped.remove(&slot);
        }
        Ok(GameplayEvent::EquipmentChanged {
            slot,
            item,
            previous,
        })
    }

    /// Validate one side against the authored module price without mutating state.
    pub fn check_trade_price(
        &self,
        goods: TradeStack,
        payment: Option<TradeStack>,
    ) -> Result<(), GameplayError> {
        let Some(price) = self.item(goods.item).and_then(ItemDefinition::unit_price) else {
            return Ok(());
        };
        let due = price.quantity.checked_mul(goods.quantity).ok_or_else(|| {
            GameplayError::ActionRefused("trade price exceeds the quantity limit".into())
        })?;
        if payment != Some(TradeStack::new(price.item, due)) {
            return Err(GameplayError::ActionRefused(
                "trade differs from the module price".into(),
            ));
        }
        Ok(())
    }
}

impl GameSession {
    pub(crate) fn apply_equipment(
        &self,
        state: &mut GameState,
        actor: EntityId,
        slot: EquipmentSlot,
        item: Option<EntityId>,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let owner = state
            .actors
            .get_mut(&actor)
            .ok_or_else(|| refused("wearer is absent"))?;
        let event = self.document.change_equipment(
            actor,
            &owner.inventory,
            &mut owner.equipped,
            slot,
            item,
        )?;
        Ok(vec![event])
    }
}
