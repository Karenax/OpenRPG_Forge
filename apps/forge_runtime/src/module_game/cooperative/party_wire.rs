//! Bounded wire contract for the cooperative party overlay (RPG-23 / RPG-32).
//!
//! Two directions, one authority:
//!
//! - [`PartyIntent`] is a client request. It carries no price, no derived
//!   availability and no consequence; the host revalidates every intent through
//!   the common gameplay transaction.
//! - [`PartyView`] is the confirmed state of one seat only: that seat's
//!   inventory page, the online players present in its area, the open offers in
//!   which it is a party, the abilities it may use, its own pending cast and the
//!   effects it may cancel. No other seat's inventory is ever serialized.
//!
//! Lists are paged and bounded, and each page must be complete for its declared
//! total. A truncated or silently shortened page is rejected by
//! [`PartyView::validate`] instead of being shown as if it were exhaustive.
//!
//! ## Domain dependency
//!
//! This module reuses the common `forge_gameplay` `TradeStack`, `TradeOffer`,
//! `TradeStatus`, `PendingCast`, `PartyCombatState` and the `ProposeTrade`,
//! `AcceptTrade` and `CancelTrade` action variants. It adds no second trade,
//! inventory or casting model.
//!
//! ## Host construction
//!
//! ```ignore
//! let catalog = PartyCatalog::new(zone.session.document());
//! let online: Vec<(u8, EntityId)> = zone
//!     .seats
//!     .iter()
//!     .enumerate()
//!     .filter(|(_, seat)| seat.body.is_some() && seat.online)
//!     .filter_map(|(seat, seat_state)| {
//!         Some((u8::try_from(seat + 1).ok()?, seat_state.actor))
//!     })
//!     .collect();
//! let view = PartyView::confirmed(
//!     &catalog,
//!     &zone.session,
//!     &online,
//!     seat.actor,
//!     durable_revision,
//!     request.page,
//! )?;
//! ```
//!
//! The reply is [`PartyReply`] with the same `sequence` as the request and, for
//! a mutation, the authoritative [`PartyOutcome`]. A trade proposal or
//! acceptance must also push a fresh `PartyReply` to the other participant.

use forge_core::{CommandId, EntityId};
use forge_gameplay::{
    AbilityTarget, ActorRole, EquipmentSlot, GameAction, GameRequest, GameSession,
    GameplayDocument, MAX_COOPERATIVE_PLAYERS, PendingCast, TradeOffer, TradeStack, TradeStatus,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Highest accepted page number; a defensive bound on every paged list.
pub(super) const MAX_PARTY_PAGE: u32 = 4_096;
/// Inventory stacks in one confirmed page.
pub(super) const PARTY_INVENTORY_PAGE: usize = 12;
/// Open offers in one confirmed page.
pub(super) const PARTY_OFFER_PAGE: usize = 6;
/// Cancelable effects in one confirmed page.
pub(super) const PARTY_EFFECT_PAGE: usize = 8;
/// Authorized abilities in one confirmed page.
pub(super) const PARTY_ABILITY_PAGE: usize = 8;
/// Longest accepted roster name, in bytes, matching the authored limit.
pub(super) const MAX_PARTY_ACTOR_NAME: usize = 256;

/// Authored definitions needed to validate a party view and to label it.
///
/// Built once from the admitted gameplay document, never from live state.
/// The immutable document supplies equipment and price hints; only the host
/// decides whether an action is accepted or changes state.
#[derive(Clone, Debug, Default)]
pub(super) struct PartyCatalog {
    pub(super) source: Option<GameplayDocument>,
    pub(super) actors: BTreeMap<EntityId, PartyActorDefinition>,
    pub(super) items: BTreeMap<EntityId, PartyItemDefinition>,
    pub(super) effects: BTreeMap<EntityId, String>,
    pub(super) abilities: BTreeMap<EntityId, PartyAbilityDefinition>,
}

#[derive(Clone, Debug)]
pub(super) struct PartyActorDefinition {
    pub(super) name: String,
    pub(super) max_vitality: u32,
}

#[derive(Clone, Debug)]
pub(super) struct PartyItemDefinition {
    pub(super) name: String,
    pub(super) max_stack: u32,
}

#[derive(Clone, Debug)]
pub(super) struct PartyAbilityDefinition {
    pub(super) name: String,
    pub(super) target: AbilityTarget,
    pub(super) stamina_cost: u32,
    pub(super) item_costs: Vec<TradeStack>,
}

impl PartyCatalog {
    #[must_use]
    pub(super) fn new(document: &GameplayDocument) -> Self {
        let mut catalog = Self {
            source: Some(document.clone()),
            ..Self::default()
        };
        for actor in &document.actors {
            catalog.actors.insert(
                actor.id,
                PartyActorDefinition {
                    name: actor.name.clone(),
                    max_vitality: actor.max_vitality,
                },
            );
        }
        for item in &document.items {
            catalog.items.insert(
                item.id,
                PartyItemDefinition {
                    name: item.name.clone(),
                    max_stack: item.max_stack,
                },
            );
        }
        let Some(simulation) = &document.simulation else {
            return catalog;
        };
        for effect in &simulation.effects {
            catalog.effects.insert(effect.id, effect.name.clone());
        }
        for ability in &simulation.abilities {
            catalog.abilities.insert(
                ability.id,
                PartyAbilityDefinition {
                    name: ability.name.clone(),
                    target: ability.target,
                    stamina_cost: ability.stamina_cost,
                    item_costs: ability
                        .item_costs
                        .iter()
                        .map(|cost| TradeStack::new(cost.item, cost.quantity))
                        .collect(),
                },
            );
        }
        catalog
    }

    fn valid_stack(&self, stack: &TradeStack) -> bool {
        stack.quantity > 0
            && self
                .items
                .get(&stack.item)
                .is_some_and(|item| stack.quantity <= item.max_stack)
    }
}

/// One client mutation. The host maps it to a common `GameAction` and revalidates
/// range, condition, inventory, consent and capacity before committing.
///
/// `CancelEffect` names either a pending cast or an active timed effect. The
/// common transaction resolves which one applies; the client never decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PartyIntent {
    Stabilize {
        target: EntityId,
    },
    Raise {
        target: EntityId,
    },
    SetEquipment {
        slot: EquipmentSlot,
        item: Option<EntityId>,
    },
    UseAbility {
        ability: EntityId,
        target: EntityId,
    },
    CancelEffect {
        instance: EntityId,
    },
    ProposeTrade {
        recipient: EntityId,
        offered: TradeStack,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        requested: Option<TradeStack>,
    },
    AcceptTrade {
        offer: CommandId,
    },
    CancelTrade {
        offer: CommandId,
    },
}

impl PartyIntent {
    /// Common action executed by the host. No client-computed result crosses
    /// this boundary.
    #[must_use]
    pub(super) fn action(&self) -> GameAction {
        match *self {
            Self::Stabilize { target } => GameAction::Stabilize { target },
            Self::Raise { target } => GameAction::Raise { target },
            Self::SetEquipment { slot, item } => GameAction::SetEquipment { slot, item },
            Self::UseAbility { ability, target } => GameAction::UseAbility { ability, target },
            Self::CancelEffect { instance } => GameAction::CancelEffect { instance },
            Self::ProposeTrade {
                recipient,
                offered,
                requested,
            } => GameAction::ProposeTrade {
                recipient,
                offered,
                requested,
            },
            Self::AcceptTrade { offer } => GameAction::AcceptTrade { offer },
            Self::CancelTrade { offer } => GameAction::CancelTrade { offer },
        }
    }

    /// Authoritative request with a deterministic command identity. Replaying
    /// the same sequence cannot settle an offer twice.
    #[must_use]
    pub(super) fn request(
        &self,
        actor: EntityId,
        sequence: u64,
        expected_sequence: u64,
    ) -> GameRequest {
        GameRequest {
            command_id: CommandId::deterministic(format!("coop-party:{actor}:{sequence}")),
            expected_sequence,
            actor,
            action: self.action(),
        }
    }
}

/// One request: a page refresh, a mutation, or both.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartyRequest {
    pub(super) sequence: u64,
    pub(super) page: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) intent: Option<PartyIntent>,
}

impl PartyRequest {
    pub(super) fn validate(&self) -> Result<(), String> {
        if self.page > MAX_PARTY_PAGE {
            return Err("party page is out of bounds".into());
        }
        let zero_quantity = match &self.intent {
            Some(PartyIntent::ProposeTrade {
                offered, requested, ..
            }) => {
                offered.quantity == 0
                    || requested
                        .as_ref()
                        .is_some_and(|requested| requested.quantity == 0)
            }
            Some(
                PartyIntent::UseAbility { .. }
                | PartyIntent::Stabilize { .. }
                | PartyIntent::Raise { .. }
                | PartyIntent::SetEquipment { .. }
                | PartyIntent::CancelEffect { .. }
                | PartyIntent::AcceptTrade { .. }
                | PartyIntent::CancelTrade { .. },
            )
            | None => false,
        };
        if zero_quantity {
            return Err("party intent carries a zero quantity".into());
        }
        Ok(())
    }
}

/// Authoritative result of one mutation; absent on a read-only refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PartyOutcome {
    Accepted,
    Refused,
}

/// Confirmed recipient state and, when applicable, its mutation outcome.
///
/// A trade proposal or acceptance also pushes a fresh reply to the other
/// participant with `outcome: None` and `sequence: 0`; the client applies it
/// only when its revision is newer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartyReply {
    pub(super) sequence: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) outcome: Option<PartyOutcome>,
    pub(super) view: PartyView,
}

/// One online, controllable player in the viewer's area.
///
/// The confirmed name and maximum vitality make the roster self-describing:
/// cooperative guest actors are derived by the host and need not exist in the
/// client's authored document.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartyActor {
    pub(super) actor: EntityId,
    /// One-based cooperative seat, used to disambiguate identical authored names.
    pub(super) slot: u8,
    pub(super) online: bool,
    pub(super) name: String,
    pub(super) max_vitality: u32,
    pub(super) vitality: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) rescue: Option<forge_gameplay::RescuePhase>,
}

/// An active effect whose target may cancel it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartyEffect {
    pub(super) instance: EntityId,
    pub(super) effect: EntityId,
    pub(super) target: EntityId,
}

/// Confirmed view of exactly one seat.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartyView {
    pub(super) viewer: EntityId,
    /// Monotone durable revision used to discard stale replies.
    pub(super) revision: u64,
    pub(super) page: u32,
    pub(super) vitality: u32,
    #[serde(default)]
    pub(super) inventory: Vec<TradeStack>,
    pub(super) inventory_total: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) equipped: BTreeMap<EquipmentSlot, EntityId>,
    #[serde(default)]
    pub(super) actors: Vec<PartyActor>,
    #[serde(default)]
    pub(super) offers: Vec<TradeOffer>,
    pub(super) offers_total: u32,
    #[serde(default)]
    pub(super) abilities: Vec<EntityId>,
    pub(super) abilities_total: u32,
    #[serde(default)]
    pub(super) effects: Vec<PartyEffect>,
    pub(super) effects_total: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) pending_cast: Option<PendingCast>,
}

impl PartyView {
    /// Build the confirmed view from the host's committed session only.
    ///
    /// `online` is the seat order of players physically present and connected in
    /// this area, as `(one-based slot, actor)`. The viewer's pending cast comes
    /// from the party-combat state already held by the same session.
    #[expect(
        clippy::too_many_lines,
        reason = "One confirmed projection keeps roster, paged lists and pending cast derived from the same session snapshot."
    )]
    pub(super) fn confirmed(
        catalog: &PartyCatalog,
        session: &GameSession,
        online: &[(u8, EntityId)],
        viewer: EntityId,
        revision: u64,
        page: u32,
    ) -> Result<Self, String> {
        if page > MAX_PARTY_PAGE {
            return Err("party page is out of bounds".into());
        }
        let state = session.state();
        let document = session.document();
        let viewer_status = state
            .actors
            .get(&viewer)
            .ok_or_else(|| "party viewer is absent from the session".to_owned())?;
        let viewer_definition = document
            .actor(viewer)
            .ok_or_else(|| "party viewer is not an authored player".to_owned())?;
        if viewer_definition.role != ActorRole::Player {
            return Err("party viewer is not an authored player".into());
        }
        let mut seen = BTreeSet::new();
        let mut slots = BTreeSet::new();
        let mut actors = Vec::new();
        for &(slot, actor) in online {
            if slot == 0 || usize::from(slot) > MAX_COOPERATIVE_PLAYERS {
                return Err("party roster contains an invalid slot".into());
            }
            if !slots.insert(slot) {
                return Err("party roster repeats a slot".into());
            }
            if !seen.insert(actor) {
                return Err("party roster repeats a player".into());
            }
            let definition = document
                .actor(actor)
                .ok_or_else(|| "party roster actor is not authored".to_owned())?;
            if definition.role != ActorRole::Player {
                return Err("party roster contains a non-player actor".into());
            }
            let status = state
                .actors
                .get(&actor)
                .ok_or_else(|| "party roster actor is absent from the session".to_owned())?;
            if !status.active {
                continue;
            }
            actors.push(PartyActor {
                actor,
                slot,
                online: true,
                name: definition.name.clone(),
                max_vitality: definition.max_vitality,
                vitality: status.vitality,
                rescue: session.rescue_phase(actor),
            });
        }
        if actors.len() > MAX_COOPERATIVE_PLAYERS {
            return Err("party roster exceeds the admitted party size".into());
        }
        if !actors.iter().any(|actor| actor.actor == viewer) {
            return Err("party viewer is not in the online roster".into());
        }
        let mut inventory = viewer_status
            .inventory
            .iter()
            .filter(|(_, quantity)| **quantity > 0)
            .map(|(&item, &quantity)| TradeStack::new(item, quantity))
            .collect::<Vec<_>>();
        inventory.sort_by_key(|stack| stack.item);
        let inventory_total = u32::try_from(inventory.len())
            .map_err(|_| "party inventory count is out of bounds".to_owned())?;
        let inventory = page_of(inventory, page, PARTY_INVENTORY_PAGE)?;

        let mut offers = Vec::new();
        for offer in session
            .trade_offers_for(viewer)
            .map_err(|error| error.to_string())?
        {
            if offer.status == TradeStatus::Open {
                offers.push(offer.offer);
            }
        }
        let offers_total = u32::try_from(offers.len())
            .map_err(|_| "party offer count is out of bounds".to_owned())?;
        let offers = page_of(offers, page, PARTY_OFFER_PAGE)?;

        let mut abilities = document
            .ability_ids_for(viewer)
            .iter()
            .copied()
            .filter(|ability| catalog.abilities.contains_key(ability))
            .collect::<Vec<_>>();
        abilities.dedup();
        let abilities_total = u32::try_from(abilities.len())
            .map_err(|_| "party ability count is out of bounds".to_owned())?;
        let abilities = page_of(abilities, page, PARTY_ABILITY_PAGE)?;

        let mut effects = Vec::new();
        if let Some(simulation) = &state.simulation {
            for (&instance, effect) in &simulation.effects {
                if effect.target == viewer {
                    effects.push(PartyEffect {
                        instance,
                        effect: effect.effect,
                        target: effect.target,
                    });
                }
            }
        }
        effects.sort_by_key(|effect| effect.instance);
        let effects_total = u32::try_from(effects.len())
            .map_err(|_| "party effect count is out of bounds".to_owned())?;
        let effects = page_of(effects, page, PARTY_EFFECT_PAGE)?;

        let pending_cast = state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.party_combat.as_ref())
            .and_then(|combat| combat.pending_casts.get(&viewer).copied())
            .filter(|cast| cast.actor == viewer);
        let view = Self {
            viewer,
            revision,
            page,
            vitality: viewer_status.vitality,
            inventory,
            inventory_total,
            equipped: viewer_status.equipped.clone(),
            actors,
            offers,
            offers_total,
            abilities,
            abilities_total,
            effects,
            effects_total,
            pending_cast,
        };
        view.validate(catalog)?;
        Ok(view)
    }

    /// Reject any page that is not the complete declared slice, any stack,
    /// ability, effect or offer the authored catalog cannot explain, and any
    /// roster or vitality inconsistency. Roster names and maxima are confirmed
    /// by the host because cooperative guest actors are derived there.
    pub(super) fn validate(&self, catalog: &PartyCatalog) -> Result<(), String> {
        if self.page > MAX_PARTY_PAGE {
            return Err("party page is out of bounds".into());
        }
        if self.actors.len() > MAX_COOPERATIVE_PLAYERS {
            return Err("party roster exceeds the admitted party size".into());
        }
        let mut actors = BTreeSet::new();
        let mut slots = BTreeSet::new();
        for actor in &self.actors {
            if !actors.insert(actor.actor) {
                return Err("party roster repeats a player".into());
            }
            if actor.slot == 0 || usize::from(actor.slot) > MAX_COOPERATIVE_PLAYERS {
                return Err("party roster contains an invalid slot".into());
            }
            if !slots.insert(actor.slot) {
                return Err("party roster repeats a slot".into());
            }
            if !actor.online {
                return Err("party roster contains an offline player".into());
            }
            if actor.name.trim().is_empty() || actor.name.len() > MAX_PARTY_ACTOR_NAME {
                return Err("party roster contains an invalid name".into());
            }
            if actor.max_vitality == 0 || actor.vitality > actor.max_vitality {
                return Err("party roster contains an invalid vitality".into());
            }
            if actor.rescue.is_some()
                && catalog
                    .source
                    .as_ref()
                    .and_then(GameplayDocument::party_combat_rules)
                    .is_none_or(|rules| rules.rescue.is_none())
            {
                return Err("party rescue state lacks authored rules".into());
            }
            if matches!(
                actor.rescue,
                Some(
                    forge_gameplay::RescuePhase::Downed { .. }
                        | forge_gameplay::RescuePhase::Stabilized
                        | forge_gameplay::RescuePhase::Dead
                )
            ) && actor.vitality != 0
                || matches!(actor.rescue, Some(forge_gameplay::RescuePhase::Recovered))
                    && actor.vitality == 0
            {
                return Err("party rescue state disagrees with vitality".into());
            }
        }
        let Some(viewer) = self.actors.iter().find(|actor| actor.actor == self.viewer) else {
            return Err("party viewer is absent from the confirmed roster".into());
        };
        if viewer.vitality != self.vitality {
            return Err("party viewer vitality disagrees with the roster".into());
        }
        if self.inventory.len()
            != expected_page(self.inventory_total, self.page, PARTY_INVENTORY_PAGE)?
        {
            return Err("party inventory page is incomplete".into());
        }
        let mut items = BTreeSet::new();
        for stack in &self.inventory {
            if !items.insert(stack.item) || !catalog.valid_stack(stack) {
                return Err("party inventory page contains an invalid stack".into());
            }
        }
        for (&slot, &item) in &self.equipped {
            if catalog
                .source
                .as_ref()
                .and_then(|document| document.item(item))
                .and_then(forge_gameplay::ItemDefinition::equipment)
                .is_none_or(|equipment| equipment.slot != slot)
            {
                return Err("party equipment does not match the authored slot".into());
            }
        }
        self.validate_offers_and_abilities(catalog)
    }

    fn validate_offers_and_abilities(&self, catalog: &PartyCatalog) -> Result<(), String> {
        if self.offers.len() != expected_page(self.offers_total, self.page, PARTY_OFFER_PAGE)? {
            return Err("party offer page is incomplete".into());
        }
        let mut offer_ids = BTreeSet::new();
        for offer in &self.offers {
            if !offer_ids.insert(offer.id) {
                return Err("party offer page repeats an offer".into());
            }
            if offer.sender == offer.recipient {
                return Err("party offer parties are invalid".into());
            }
            if offer.sender != self.viewer && offer.recipient != self.viewer {
                return Err("party offer does not involve the viewer".into());
            }
            if !catalog.valid_stack(&offer.offered)
                || offer
                    .requested
                    .as_ref()
                    .is_some_and(|requested| !catalog.valid_stack(requested))
            {
                return Err("party offer contains an invalid stack".into());
            }
        }
        if self.abilities.len()
            != expected_page(self.abilities_total, self.page, PARTY_ABILITY_PAGE)?
        {
            return Err("party ability page is incomplete".into());
        }
        let mut abilities = BTreeSet::new();
        for ability in &self.abilities {
            if !abilities.insert(*ability) || !catalog.abilities.contains_key(ability) {
                return Err("party ability page contains an invalid ability".into());
            }
        }
        if self.effects.len() != expected_page(self.effects_total, self.page, PARTY_EFFECT_PAGE)? {
            return Err("party effect page is incomplete".into());
        }
        let mut effects = BTreeSet::new();
        for effect in &self.effects {
            if !effects.insert(effect.instance)
                || effect.target != self.viewer
                || !catalog.effects.contains_key(&effect.effect)
            {
                return Err("party effect page contains an invalid effect".into());
            }
        }
        if let Some(cast) = &self.pending_cast
            && (cast.actor != self.viewer
                || !catalog.abilities.contains_key(&cast.ability)
                || cast.ends_at_ns < cast.started_at_ns)
        {
            return Err("party pending cast is invalid".into());
        }
        Ok(())
    }
}

fn page_of<T>(items: Vec<T>, page: u32, size: usize) -> Result<Vec<T>, String> {
    let start = usize::try_from(page)
        .map_err(|_| "party page is out of bounds".to_owned())?
        .checked_mul(size)
        .ok_or_else(|| "party page is out of bounds".to_owned())?;
    Ok(items.into_iter().skip(start).take(size).collect())
}

fn expected_page(total: u32, page: u32, size: usize) -> Result<usize, String> {
    let start = usize::try_from(page)
        .map_err(|_| "party page is out of bounds".to_owned())?
        .checked_mul(size)
        .ok_or_else(|| "party page is out of bounds".to_owned())?;
    let total = usize::try_from(total).map_err(|_| "party total is out of bounds".to_owned())?;
    Ok(total.saturating_sub(start).min(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> EntityId {
        EntityId::deterministic(name)
    }

    fn catalog() -> PartyCatalog {
        let mut catalog = PartyCatalog::default();
        for name in ["viewer", "guest"] {
            catalog.actors.insert(
                id(name),
                PartyActorDefinition {
                    name: name.into(),
                    max_vitality: 10,
                },
            );
        }
        catalog.items.insert(
            id("token"),
            PartyItemDefinition {
                name: "Token".into(),
                max_stack: 9,
            },
        );
        catalog.items.insert(
            id("coin"),
            PartyItemDefinition {
                name: "Coin".into(),
                max_stack: 99,
            },
        );
        catalog.effects.insert(id("ward"), "Ward".into());
        catalog.abilities.insert(
            id("heal"),
            PartyAbilityDefinition {
                name: "Heal".into(),
                target: AbilityTarget::AnyLivingActor,
                stamina_cost: 4,
                item_costs: Vec::new(),
            },
        );
        catalog
    }

    fn view() -> PartyView {
        PartyView {
            viewer: id("viewer"),
            revision: 7,
            page: 0,
            vitality: 8,
            inventory: vec![TradeStack::new(id("token"), 2)],
            inventory_total: 1,
            equipped: BTreeMap::new(),
            actors: vec![
                PartyActor {
                    actor: id("viewer"),
                    slot: 1,
                    online: true,
                    name: "Viewer".into(),
                    max_vitality: 10,
                    vitality: 8,
                    rescue: None,
                },
                PartyActor {
                    actor: id("guest"),
                    slot: 2,
                    online: true,
                    name: "Guest".into(),
                    max_vitality: 10,
                    vitality: 5,
                    rescue: None,
                },
            ],
            offers: vec![TradeOffer {
                id: CommandId::deterministic("offer"),
                sender: id("guest"),
                recipient: id("viewer"),
                offered: TradeStack::new(id("coin"), 3),
                requested: Some(TradeStack::new(id("token"), 1)),
            }],
            offers_total: 1,
            abilities: vec![id("heal")],
            abilities_total: 1,
            effects: vec![PartyEffect {
                instance: id("ward-instance"),
                effect: id("ward"),
                target: id("viewer"),
            }],
            effects_total: 1,
            pending_cast: None,
        }
    }

    #[test]
    fn rescue_phase_round_trips_in_party_roster() {
        let mut actor = view().actors[1].clone();
        actor.vitality = 0;
        actor.rescue = Some(forge_gameplay::RescuePhase::Downed { deadline_ns: 150 });
        let bytes = serde_json::to_vec(&actor).unwrap();
        let restored: PartyActor = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored, actor);
        assert_eq!(
            restored.rescue,
            Some(forge_gameplay::RescuePhase::Downed { deadline_ns: 150 })
        );
    }

    fn codec<T: Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
        serde_json::from_slice(&serde_json::to_vec(value).expect("serializes")).expect("decodes")
    }

    #[test]
    fn intents_round_trip_and_refuse_unknown_fields() {
        let intents = [
            PartyIntent::SetEquipment {
                slot: EquipmentSlot::Hand,
                item: Some(id("token")),
            },
            PartyIntent::SetEquipment {
                slot: EquipmentSlot::Hand,
                item: None,
            },
            PartyIntent::UseAbility {
                ability: id("heal"),
                target: id("guest"),
            },
            PartyIntent::CancelEffect {
                instance: id("ward-instance"),
            },
            PartyIntent::ProposeTrade {
                recipient: id("guest"),
                offered: TradeStack::new(id("token"), 2),
                requested: Some(TradeStack::new(id("coin"), 3)),
            },
            PartyIntent::AcceptTrade {
                offer: CommandId::deterministic("offer"),
            },
            PartyIntent::CancelTrade {
                offer: CommandId::deterministic("offer"),
            },
        ];
        for intent in intents {
            assert_eq!(codec(&intent), intent);
        }
        let mut value = serde_json::to_value(PartyIntent::CancelEffect {
            instance: id("ward-instance"),
        })
        .expect("serializes");
        value["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<PartyIntent>(value).is_err());
    }

    #[test]
    fn a_confirmed_view_round_trips_and_validates() {
        let catalog = catalog();
        let view = view();
        assert!(
            serde_json::to_value(&view)
                .unwrap()
                .get("equipped")
                .is_none()
        );
        view.validate(&catalog).expect("valid view");
        assert_eq!(codec(&view), view);
    }

    #[test]
    fn incomplete_pages_and_foreign_entries_are_rejected() {
        let catalog = catalog();
        let mut view = view();
        view.inventory_total = 13;
        assert!(view.validate(&catalog).is_err());

        let mut view = self::view();
        view.effects[0].target = id("guest");
        assert!(view.validate(&catalog).is_err());

        let mut view = self::view();
        view.offers[0].sender = id("guest");
        view.offers[0].recipient = id("guest");
        assert!(view.validate(&catalog).is_err());

        let mut view = self::view();
        view.actors[1].name.clear();
        assert!(view.validate(&catalog).is_err());

        let mut view = self::view();
        view.actors[1].slot = 1;
        assert!(view.validate(&catalog).is_err());

        let mut view = self::view();
        view.vitality = view.actors[0].vitality + 1;
        assert!(view.validate(&catalog).is_err());
    }

    #[test]
    fn second_page_must_hold_the_declared_remainder() {
        let catalog = catalog();
        let mut view = view();
        view.page = 1;
        view.inventory.clear();
        view.inventory_total = 13;
        view.offers.clear();
        view.offers_total = 0;
        view.abilities.clear();
        view.abilities_total = 0;
        view.effects.clear();
        view.effects_total = 0;
        assert!(view.validate(&catalog).is_err());
        view.inventory.push(TradeStack::new(id("token"), 2));
        assert!(view.validate(&catalog).is_ok());
    }

    #[test]
    fn a_full_page_fits_one_wire_frame() {
        let mut offers = Vec::new();
        for index in 0..PARTY_OFFER_PAGE {
            offers.push(TradeOffer {
                id: CommandId::deterministic(format!("offer-{index}")),
                sender: id("guest"),
                recipient: id("viewer"),
                offered: TradeStack::new(id("coin"), 99),
                requested: Some(TradeStack::new(id("token"), 9)),
            });
        }
        let inventory = (0..PARTY_INVENTORY_PAGE)
            .map(|_| TradeStack::new(id("token"), 9))
            .collect();
        let actor_name = "x".repeat(MAX_PARTY_ACTOR_NAME);
        let actors = (0..MAX_COOPERATIVE_PLAYERS)
            .map(|index| PartyActor {
                actor: id("guest"),
                slot: u8::try_from(index + 1).expect("party slot"),
                online: true,
                name: actor_name.clone(),
                max_vitality: u32::MAX,
                vitality: u32::MAX,
                rescue: None,
            })
            .collect();
        let abilities = (0..PARTY_ABILITY_PAGE).map(|_| id("heal")).collect();
        let effects = (0..PARTY_EFFECT_PAGE)
            .map(|_| PartyEffect {
                instance: id("ward-instance"),
                effect: id("ward"),
                target: id("viewer"),
            })
            .collect();
        let view = PartyView {
            viewer: id("viewer"),
            revision: u64::MAX,
            page: u32::MAX,
            vitality: u32::MAX,
            inventory,
            inventory_total: u32::MAX,
            equipped: BTreeMap::new(),
            actors,
            offers,
            offers_total: u32::MAX,
            abilities,
            abilities_total: u32::MAX,
            effects,
            effects_total: u32::MAX,
            pending_cast: Some(PendingCast {
                id: id("cast"),
                actor: id("viewer"),
                ability: id("heal"),
                target: id("guest"),
                cause: CommandId::deterministic("cast-cause"),
                started_at_ns: 0,
                ends_at_ns: u64::MAX,
            }),
        };
        let frame = serde_json::to_vec(&PartyReply {
            sequence: u64::MAX,
            outcome: Some(PartyOutcome::Accepted),
            view,
        })
        .expect("serializes");
        assert!(frame.len() < super::super::LIMIT);
    }

    #[test]
    fn out_of_bound_pages_are_refused_before_serialization() {
        let mut view = view();
        view.page = MAX_PARTY_PAGE + 1;
        assert!(view.validate(&catalog()).is_err());
        let request = PartyRequest {
            sequence: 1,
            page: MAX_PARTY_PAGE + 1,
            intent: None,
        };
        assert!(request.validate().is_err());
        let request = PartyRequest {
            sequence: 2,
            page: 0,
            intent: Some(PartyIntent::ProposeTrade {
                recipient: id("guest"),
                offered: TradeStack::new(id("token"), 0),
                requested: None,
            }),
        };
        assert!(request.validate().is_err());
    }
}
