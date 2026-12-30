//! Authorable, engine-neutral trade and workshop contracts.
//! Mutations work on candidates and commit only after all item checks succeed.
use crate::campaign_inventory::withdraw;
use crate::containers::insert_units;
use crate::{GameplayDocument, GameplayError, TradeStack};
use forge_core::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

fn refused(reason: &str) -> GameplayError {
    GameplayError::ActionRefused(reason.into())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopOffer {
    pub item: EntityId,
    pub currency: EntityId,
    pub unit_price: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buyback_price: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopDefinition {
    pub version: u32,
    pub vendor: EntityId,
    pub capacity_units: u32,
    pub initial_stock: BTreeMap<EntityId, u32>,
    pub offers: Vec<ShopOffer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopCatalog {
    pub version: u32,
    pub shops: Vec<ShopDefinition>,
    pub workshop: WorkshopDefinition,
    /// Potion item to its authored self-targeting, item-consuming ability.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub potions: BTreeMap<EntityId, PotionDefinition>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<EntityId, AlchemyProperty>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PotionDefinition {
    pub ability: EntityId,
    pub toxicity_effect: EntityId,
    #[serde(default = "default_toxicity")]
    pub toxicity_points: u32,
}

fn default_toxicity() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlchemyProperty {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopCampaignState {
    pub shops: BTreeMap<EntityId, ShopState>,
    pub actors: BTreeMap<EntityId, WorkshopState>,
}

impl WorkshopCatalog {
    /// Conservative authoring warning: a cycle can duplicate resources, but a
    /// cycle alone does not establish a profitable yield.
    #[must_use]
    pub fn cyclic_recipes(&self) -> Vec<EntityId> {
        let mut edges: BTreeMap<EntityId, BTreeSet<EntityId>> = BTreeMap::new();
        for recipe in &self.workshop.recipes {
            for ingredient in &recipe.ingredients {
                edges
                    .entry(ingredient.item)
                    .or_default()
                    .insert(recipe.result.item);
                if let Some(quality) = recipe.quality_result {
                    edges
                        .entry(ingredient.item)
                        .or_default()
                        .insert(quality.result.item);
                }
            }
        }
        self.workshop
            .recipes
            .iter()
            .filter(|recipe| {
                recipe.ingredients.iter().any(|ingredient| {
                    let mut pending = vec![recipe.result.item];
                    if let Some(quality) = recipe.quality_result {
                        pending.push(quality.result.item);
                    }
                    let mut seen = BTreeSet::new();
                    while let Some(item) = pending.pop() {
                        if item == ingredient.item {
                            return true;
                        }
                        if seen.insert(item) {
                            if let Some(next) = edges.get(&item) {
                                pending.extend(next.iter().copied());
                            }
                        }
                    }
                    false
                })
            })
            .map(|recipe| recipe.id)
            .collect()
    }

    pub fn validate(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        if self.version != 1
            || self.workshop.version != 1
            || self.shops.len() > crate::MAX_GAMEPLAY_ENTRIES
            || self.workshop.recipes.len() > crate::MAX_GAMEPLAY_ENTRIES
            || self.potions.len() > crate::MAX_GAMEPLAY_ENTRIES
        {
            return Err(refused("invalid workshop catalog"));
        }
        let mut vendors = BTreeSet::new();
        for shop in &self.shops {
            if shop.version != 1
                || shop.vendor == document.player
                || !vendors.insert(shop.vendor)
                || document.actor(shop.vendor).is_none()
                || shop.capacity_units > crate::MAX_INVENTORY_UNITS
                || shop.offers.len() > crate::MAX_GAMEPLAY_ENTRIES
            {
                return Err(refused("invalid shop"));
            }
            let mut stock = BTreeMap::new();
            for (&item, &quantity) in &shop.initial_stock {
                insert_units(document, &mut stock, shop.capacity_units, item, quantity)?;
            }
            let mut offered = BTreeSet::new();
            for offer in &shop.offers {
                if !offered.insert(offer.item)
                    || offer.item == offer.currency
                    || offer.unit_price == 0
                    || document.item(offer.item).is_none()
                    || document.item(offer.currency).is_none()
                {
                    return Err(refused("invalid shop offer"));
                }
            }
        }
        for recipe in &self.workshop.recipes {
            self.workshop.recipe(document, recipe.id)?;
        }
        for (&item, potion) in &self.potions {
            let ability = document
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.ability(potion.ability))
                .ok_or_else(|| refused("potion ability absent"))?;
            if document.item(item).is_none() || ability.target != crate::AbilityTarget::SelfOnly
                || !ability.item_costs.iter().any(|cost| cost.item == item && cost.quantity == 1)
                || !ability.effects.iter().any(|effect| matches!(effect, crate::AbilityEffect::Timed { effect } if *effect == potion.toxicity_effect))
                || document.simulation.as_ref().and_then(|simulation| simulation.effect(potion.toxicity_effect)).is_none()
                || potion.toxicity_points == 0
                || self.potions.values().any(|other| other.toxicity_effect == potion.toxicity_effect && other.toxicity_points != potion.toxicity_points) {
                return Err(refused("potion must consume one item and apply a timed effect to its user"));
            }
        }
        if self.properties.len() > crate::MAX_GAMEPLAY_ENTRIES
            || self.properties.values().any(|property| {
                property.name.trim().is_empty()
                    || property.name.len() > 256
                    || property.description.len() > 4096
            })
        {
            return Err(refused("invalid alchemy property"));
        }
        for recipe in &self.workshop.recipes {
            if recipe
                .discoveries
                .iter()
                .any(|id| !self.properties.contains_key(id))
            {
                return Err(refused("unknown alchemy property"));
            }
            if let Some(skill) = &recipe.skill {
                if document
                    .creator
                    .as_ref()
                    .and_then(|creator| creator.character_creation.as_ref())
                    .is_none_or(|profile| !profile.skills.contains_key(skill))
                {
                    return Err(refused("recipe skill absent from character profile"));
                }
            }
        }
        Ok(())
    }

    pub fn initial_state(&self) -> WorkshopCampaignState {
        WorkshopCampaignState {
            shops: self
                .shops
                .iter()
                .map(|shop| {
                    (
                        shop.vendor,
                        ShopState {
                            revision: 0,
                            stock: shop.initial_stock.clone(),
                        },
                    )
                })
                .collect(),
            actors: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopState {
    pub revision: u64,
    pub stock: BTreeMap<EntityId, u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShopQuote {
    pub revision: u64,
    pub item: EntityId,
    pub quantity: u32,
    pub currency: EntityId,
    pub total: u32,
    #[serde(default)]
    pub direction: ShopDirection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShopDirection {
    #[default]
    Buy,
    Sell,
}

impl crate::GameSession {
    /// Toxicity is derived from active effect instances and expires with them.
    #[must_use]
    pub fn alchemy_toxicity(&self, actor: EntityId) -> u64 {
        let Some(simulation) = self.document.simulation.as_ref() else {
            return 0;
        };
        let Some(catalog) = simulation.workshop.as_ref() else {
            return 0;
        };
        let Some(current) = self.state.simulation.as_ref() else {
            return 0;
        };
        current
            .effects
            .values()
            .filter(|effect| effect.target == actor && effect.expires_at_ns > current.elapsed_ns)
            .filter_map(|effect| {
                catalog
                    .potions
                    .values()
                    .find(|potion| potion.toxicity_effect == effect.effect)
            })
            .map(|potion| u64::from(potion.toxicity_points))
            .sum()
    }

    #[must_use]
    pub fn is_toxic_effect(&self, instance: EntityId) -> bool {
        let Some(simulation) = self.document.simulation.as_ref() else {
            return false;
        };
        let Some(catalog) = simulation.workshop.as_ref() else {
            return false;
        };
        self.state
            .simulation
            .as_ref()
            .and_then(|state| state.effects.get(&instance))
            .is_some_and(|effect| {
                catalog
                    .potions
                    .values()
                    .any(|potion| potion.toxicity_effect == effect.effect)
            })
    }

    /// Only properties discovered by this actor are exposed to presentation.
    #[must_use]
    pub fn alchemy_discoveries(&self, actor: EntityId) -> Vec<(EntityId, &AlchemyProperty)> {
        let Some(catalog) = self
            .document
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
        else {
            return Vec::new();
        };
        let Some(current) = self
            .state
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
            .and_then(|workshop| workshop.actors.get(&actor))
        else {
            return Vec::new();
        };
        current
            .discoveries
            .iter()
            .filter_map(|id| catalog.properties.get(id).map(|property| (*id, property)))
            .collect()
    }

    pub(crate) fn apply_workshop(
        &self,
        state: &mut crate::GameState,
        actor: EntityId,
        action: &crate::GameAction,
    ) -> Result<Vec<crate::GameplayEvent>, GameplayError> {
        let catalog = self
            .document
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
            .ok_or_else(|| refused("workshop absent"))?;
        let current = state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("clock absent"))?;
        let now = current.elapsed_ns;
        let mut job = current
            .workshop
            .as_ref()
            .ok_or_else(|| refused("workshop state absent"))?
            .actors
            .get(&actor)
            .cloned()
            .unwrap_or_default();
        let mut bag = state
            .actors
            .get(&actor)
            .ok_or_else(|| refused("actor absent"))?
            .inventory
            .clone();
        let capacity = self
            .document
            .actor(actor)
            .ok_or_else(|| refused("actor absent"))?
            .inventory_capacity;
        let station = match action {
            crate::GameAction::StartWorkshop { station, .. } => Some(*station),
            crate::GameAction::FinishWorkshop => job
                .active
                .as_ref()
                .and_then(|job| {
                    catalog
                        .workshop
                        .recipes
                        .iter()
                        .find(|recipe| recipe.id == job.recipe)
                })
                .map(|recipe| recipe.station),
            _ => None,
        };
        if let Some(station) = station {
            let object = state
                .objects
                .get(&station)
                .ok_or_else(|| refused("station absent"))?;
            if object.consumed || object.destroyed || object.in_motion {
                return Err(refused("station unavailable"));
            }
            Self::within(
                state,
                actor,
                object.position,
                self.document.profile.interaction_range_m,
            )?;
        }
        let event = match action {
            crate::GameAction::StartWorkshop { recipe, station } => {
                let definition = catalog
                    .workshop
                    .recipes
                    .iter()
                    .find(|entry| entry.id == *recipe)
                    .ok_or_else(|| refused("recipe absent"))?;
                let skill = match &definition.skill {
                    Some(skill) => state
                        .characters
                        .get(&actor)
                        .and_then(|character| character.progress.skills.get(skill))
                        .copied()
                        .ok_or_else(|| refused("profession skill unavailable"))?,
                    None => 0,
                };
                catalog.workshop.start(
                    &self.document,
                    &mut job,
                    &mut bag,
                    *recipe,
                    *station,
                    now,
                    skill,
                )?;
                crate::GameplayEvent::WorkshopStarted {
                    recipe: *recipe,
                    station: *station,
                    skill,
                }
            }
            crate::GameAction::CancelWorkshop => {
                let recipe = job
                    .active
                    .as_ref()
                    .ok_or_else(|| refused("workshop job absent"))?
                    .recipe;
                catalog
                    .workshop
                    .cancel(&self.document, &mut job, &mut bag, capacity)?;
                crate::GameplayEvent::WorkshopCancelled { recipe }
            }
            crate::GameAction::FinishWorkshop => {
                let recipe = job
                    .active
                    .as_ref()
                    .ok_or_else(|| refused("workshop job absent"))?
                    .recipe;
                let success =
                    catalog
                        .workshop
                        .finish(&self.document, &mut job, &mut bag, capacity, now)?;
                crate::GameplayEvent::WorkshopFinished { recipe, success }
            }
            _ => return Err(refused("not a workshop action")),
        };
        state
            .actors
            .get_mut(&actor)
            .ok_or_else(|| refused("actor absent"))?
            .inventory = bag;
        state
            .simulation
            .as_mut()
            .and_then(|s| s.workshop.as_mut())
            .ok_or_else(|| refused("workshop state absent"))?
            .actors
            .insert(actor, job);
        Ok(vec![event])
    }

    /// Current offers only; the transaction rechecks the quote at execution.
    #[must_use]
    pub fn shop_quotes(&self, actor: EntityId) -> Vec<(EntityId, ShopQuote)> {
        self.shop_quotes_for(actor, 1)
    }

    #[must_use]
    pub fn shop_quotes_for(&self, actor: EntityId, quantity: u32) -> Vec<(EntityId, ShopQuote)> {
        let Some(catalog) = self
            .document
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
        else {
            return Vec::new();
        };
        let Some(current) = self
            .state
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
        else {
            return Vec::new();
        };
        let mut quotes = Vec::new();
        for shop in &catalog.shops {
            let Some(vendor) = self.state.actors.get(&shop.vendor) else {
                continue;
            };
            if !vendor.active
                || vendor.vitality == 0
                || Self::within(
                    &self.state,
                    actor,
                    vendor.position,
                    self.document.profile.interaction_range_m,
                )
                .is_err()
            {
                continue;
            }
            let Some(stock) = current.shops.get(&shop.vendor) else {
                continue;
            };
            for offer in &shop.offers {
                if let Ok(quote) = shop.quote(&self.document, stock, offer.item, quantity) {
                    quotes.push((shop.vendor, quote));
                }
                if self
                    .state
                    .actors
                    .get(&actor)
                    .and_then(|owner| owner.inventory.get(&offer.item))
                    .copied()
                    .unwrap_or(0)
                    > 0
                {
                    if let Ok(quote) = shop.sale_quote(&self.document, stock, offer.item, quantity)
                    {
                        quotes.push((shop.vendor, quote));
                    }
                }
            }
        }
        quotes
    }

    pub(crate) fn apply_shop_purchase(
        &self,
        state: &mut crate::GameState,
        actor: EntityId,
        vendor: EntityId,
        quote: ShopQuote,
    ) -> Result<Vec<crate::GameplayEvent>, GameplayError> {
        let shop = self
            .document
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
            .and_then(|catalog| catalog.shops.iter().find(|shop| shop.vendor == vendor))
            .ok_or_else(|| refused("shop absent"))?;
        let seller = state
            .actors
            .get(&vendor)
            .ok_or_else(|| refused("vendor absent"))?;
        if !seller.active || seller.vitality == 0 {
            return Err(refused("vendor unavailable"));
        }
        Self::within(
            state,
            actor,
            seller.position,
            self.document.profile.interaction_range_m,
        )?;
        let capacity = self
            .document
            .actor(actor)
            .ok_or_else(|| refused("actor absent"))?
            .inventory_capacity;
        let stock = state
            .simulation
            .as_mut()
            .and_then(|s| s.workshop.as_mut())
            .and_then(|workshop| workshop.shops.get_mut(&vendor))
            .ok_or_else(|| refused("shop state absent"))?;
        let bag = &mut state
            .actors
            .get_mut(&actor)
            .ok_or_else(|| refused("actor absent"))?
            .inventory;
        shop.purchase(&self.document, stock, bag, capacity, &quote)?;
        Ok(vec![crate::GameplayEvent::ShopPurchased { vendor, quote }])
    }
}

impl ShopDefinition {
    pub fn quote(
        &self,
        document: &GameplayDocument,
        stock: &ShopState,
        item: EntityId,
        quantity: u32,
    ) -> Result<ShopQuote, GameplayError> {
        if self.version != 1
            || self.vendor == document.player
            || document.actor(self.vendor).is_none()
        {
            return Err(refused("invalid shop definition"));
        }
        let mut matching = self.offers.iter().filter(|offer| offer.item == item);
        let offer = matching.next().ok_or_else(|| refused("item not offered"))?;
        if matching.next().is_some() || offer.unit_price == 0 || item == offer.currency {
            return Err(refused("invalid shop offer"));
        }
        TradeStack::new(item, quantity).validate(document)?;
        if document.item(offer.currency).is_none()
            || stock.stock.get(&item).copied().unwrap_or(0) < quantity
        {
            return Err(refused("shop stock changed"));
        }
        let total = offer
            .unit_price
            .checked_mul(quantity)
            .ok_or_else(|| refused("price overflow"))?;
        Ok(ShopQuote {
            revision: stock.revision,
            item,
            quantity,
            currency: offer.currency,
            total,
            direction: ShopDirection::Buy,
        })
    }

    pub fn sale_quote(
        &self,
        document: &GameplayDocument,
        stock: &ShopState,
        item: EntityId,
        quantity: u32,
    ) -> Result<ShopQuote, GameplayError> {
        if self.version != 1
            || self.vendor == document.player
            || document.actor(self.vendor).is_none()
        {
            return Err(refused("invalid shop definition"));
        }
        let mut offers = self.offers.iter().filter(|offer| offer.item == item);
        let offer = offers.next().ok_or_else(|| refused("item not accepted"))?;
        if offers.next().is_some() || offer.item == offer.currency {
            return Err(refused("invalid shop offer"));
        }
        TradeStack::new(item, quantity).validate(document)?;
        let price = offer
            .buyback_price
            .filter(|price| *price > 0)
            .ok_or_else(|| refused("item not accepted for resale"))?;
        let total = price
            .checked_mul(quantity)
            .ok_or_else(|| refused("price overflow"))?;
        if stock.stock.get(&offer.currency).copied().unwrap_or(0) < total {
            return Err(refused("vendor cannot pay"));
        }
        Ok(ShopQuote {
            revision: stock.revision,
            item,
            quantity,
            currency: offer.currency,
            total,
            direction: ShopDirection::Sell,
        })
    }

    /// Commits the entire purchase only if the submitted quote is still current.
    pub fn purchase(
        &self,
        document: &GameplayDocument,
        stock: &mut ShopState,
        bag: &mut BTreeMap<EntityId, u32>,
        bag_capacity: u32,
        quote: &ShopQuote,
    ) -> Result<(), GameplayError> {
        let current = match quote.direction {
            ShopDirection::Buy => self.quote(document, stock, quote.item, quote.quantity)?,
            ShopDirection::Sell => self.sale_quote(document, stock, quote.item, quote.quantity)?,
        };
        if current != *quote {
            return Err(refused("shop quote changed"));
        }
        let mut next_stock = stock.stock.clone();
        let mut next_bag = bag.clone();
        match quote.direction {
            ShopDirection::Buy => {
                withdraw(&mut next_stock, quote.item, quote.quantity)?;
                withdraw(&mut next_bag, quote.currency, quote.total)?;
                insert_units(
                    document,
                    &mut next_bag,
                    bag_capacity,
                    quote.item,
                    quote.quantity,
                )?;
                insert_units(
                    document,
                    &mut next_stock,
                    self.capacity_units,
                    quote.currency,
                    quote.total,
                )?;
            }
            ShopDirection::Sell => {
                withdraw(&mut next_bag, quote.item, quote.quantity)?;
                withdraw(&mut next_stock, quote.currency, quote.total)?;
                insert_units(
                    document,
                    &mut next_stock,
                    self.capacity_units,
                    quote.item,
                    quote.quantity,
                )?;
                insert_units(
                    document,
                    &mut next_bag,
                    bag_capacity,
                    quote.currency,
                    quote.total,
                )?;
            }
        }
        let revision = stock
            .revision
            .checked_add(1)
            .ok_or_else(|| refused("shop revision overflow"))?;
        stock.stock = next_stock;
        stock.revision = revision;
        *bag = next_bag;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopRecipe {
    pub id: EntityId,
    pub name: String,
    #[serde(default)]
    pub kind: RecipeKind,
    pub station: EntityId,
    pub tools: Vec<EntityId>,
    pub ingredients: Vec<TradeStack>,
    pub result: TradeStack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_result: Option<QualityResult>,
    pub duration_ns: u64,
    pub difficulty: u32,
    /// Stable skill identifier from the game's character profile, if required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    #[serde(default)]
    pub discoveries: Vec<EntityId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeKind {
    #[default]
    Craft,
    Extraction,
    Alchemy,
    Repair,
    Recover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualityResult {
    pub minimum_skill: u32,
    pub result: TradeStack,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopDefinition {
    pub version: u32,
    pub recipes: Vec<WorkshopRecipe>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopJob {
    pub recipe: EntityId,
    pub started_ns: u64,
    pub reserved: Vec<TradeStack>,
    pub skill: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopState {
    pub active: Option<WorkshopJob>,
    #[serde(default)]
    pub discoveries: BTreeSet<EntityId>,
}

impl WorkshopDefinition {
    fn recipe(
        &self,
        document: &GameplayDocument,
        id: EntityId,
    ) -> Result<&WorkshopRecipe, GameplayError> {
        if self.version != 1 {
            return Err(refused("unsupported workshop version"));
        }
        let mut found = self.recipes.iter().filter(|recipe| recipe.id == id);
        let recipe = found.next().ok_or_else(|| refused("recipe absent"))?;
        if found.next().is_some()
            || document.object(recipe.station).is_none()
            || recipe.duration_ns == 0
            || recipe.ingredients.is_empty()
            || recipe.name.trim().is_empty()
            || recipe.name.len() > 256
            || recipe.ingredients.len() > crate::MAX_GAMEPLAY_ENTRIES
            || recipe.tools.len() > crate::MAX_GAMEPLAY_ENTRIES
            || recipe.discoveries.len() > crate::MAX_GAMEPLAY_ENTRIES
        {
            return Err(refused("invalid recipe"));
        }
        let mut distinct = BTreeSet::new();
        for ingredient in &recipe.ingredients {
            ingredient.validate(document)?;
            if !distinct.insert(ingredient.item) {
                return Err(refused("duplicate ingredient"));
            }
        }
        recipe.result.validate(document)?;
        if let Some(quality) = recipe.quality_result {
            quality.result.validate(document)?;
        }
        if recipe
            .tools
            .iter()
            .any(|tool| document.item(*tool).is_none())
        {
            return Err(refused("unknown tool"));
        }
        Ok(recipe)
    }

    /// Reserves ingredients in the persisted job; interruption never awards a result.
    pub fn start(
        &self,
        document: &GameplayDocument,
        state: &mut WorkshopState,
        bag: &mut BTreeMap<EntityId, u32>,
        recipe: EntityId,
        station: EntityId,
        now_ns: u64,
        skill: u32,
    ) -> Result<(), GameplayError> {
        if state.active.is_some() {
            return Err(refused("workshop job already active"));
        }
        let recipe = self.recipe(document, recipe)?;
        if recipe.station != station
            || recipe
                .tools
                .iter()
                .any(|tool| bag.get(tool).copied().unwrap_or(0) == 0)
        {
            return Err(refused("required station or tool missing"));
        }
        let mut next = bag.clone();
        for ingredient in &recipe.ingredients {
            withdraw(&mut next, ingredient.item, ingredient.quantity)?;
        }
        if recipe
            .tools
            .iter()
            .any(|tool| next.get(tool).copied().unwrap_or(0) == 0)
        {
            return Err(refused("reservation would consume a required tool"));
        }
        state.active = Some(WorkshopJob {
            recipe: recipe.id,
            started_ns: now_ns,
            reserved: recipe.ingredients.clone(),
            skill,
        });
        *bag = next;
        Ok(())
    }

    /// Returns escrow atomically, retaining the job if the bag cannot hold it.
    pub fn cancel(
        &self,
        document: &GameplayDocument,
        state: &mut WorkshopState,
        bag: &mut BTreeMap<EntityId, u32>,
        capacity: u32,
    ) -> Result<(), GameplayError> {
        let job = state
            .active
            .as_ref()
            .ok_or_else(|| refused("workshop job absent"))?;
        let mut next = bag.clone();
        for item in &job.reserved {
            insert_units(document, &mut next, capacity, item.item, item.quantity)?;
        }
        *bag = next;
        state.active = None;
        Ok(())
    }

    /// Resolves an authored difficulty against a supplied, authoritative skill.
    pub fn finish(
        &self,
        document: &GameplayDocument,
        state: &mut WorkshopState,
        bag: &mut BTreeMap<EntityId, u32>,
        capacity: u32,
        now_ns: u64,
    ) -> Result<bool, GameplayError> {
        let job = state
            .active
            .as_ref()
            .ok_or_else(|| refused("workshop job absent"))?;
        let recipe = self.recipe(document, job.recipe)?;
        if job.reserved != recipe.ingredients {
            return Err(refused("recipe changed during job"));
        }
        if recipe
            .tools
            .iter()
            .any(|tool| bag.get(tool).copied().unwrap_or(0) == 0)
        {
            return Err(refused("required tool missing"));
        }
        if now_ns
            .checked_sub(job.started_ns)
            .is_none_or(|elapsed| elapsed < recipe.duration_ns)
        {
            return Err(refused("workshop job incomplete"));
        }
        let success = job.skill >= recipe.difficulty;
        let mut next = bag.clone();
        if success {
            let result = recipe
                .quality_result
                .filter(|quality| job.skill >= quality.minimum_skill)
                .map_or(recipe.result, |quality| quality.result);
            insert_units(document, &mut next, capacity, result.item, result.quantity)?;
        }
        if success {
            state.discoveries.extend(recipe.discoveries.iter().copied());
        }
        *bag = next;
        state.active = None;
        Ok(success)
    }
}
