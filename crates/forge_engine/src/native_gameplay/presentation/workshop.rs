//! Live merchant commands. A displayed quote is always rechecked by the session.
use super::{GameView, distance_squared, navigation::Page};
use forge_gameplay::{GameAction, GameSession, RecipeKind, ShopDirection};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Remove actions for an associated corpse until authoritative death is known.
pub(super) fn expand_transfers(session: &GameSession, view: &mut GameView, quantity: u32) {
    view.actions.retain(|(_, action)| {
        let object = match action {
            GameAction::TransferItem { object, .. }
            | GameAction::SetContainerLocked { object, .. } => *object,
            _ => return true,
        };
        session
            .document()
            .corpse_source(object)
            .is_none_or(|actor| {
                session.rescue_phase(actor) == Some(forge_gameplay::RescuePhase::Dead)
            })
    });
    // Keep unit and maximum choices. The requested amount is another explicit
    // action, and execution rechecks access, stock and capacity.
    if quantity <= 1 {
        return;
    }
    let mut choices = BTreeSet::new();
    for (_, action) in &view.actions {
        if let GameAction::TransferItem {
            object,
            item,
            direction,
            ..
        } = action
        {
            choices.insert((
                *object,
                *item,
                *direction == forge_gameplay::TransferDirection::Put,
            ));
        }
    }
    for (object, item, put) in choices {
        let direction = if put {
            forge_gameplay::TransferDirection::Put
        } else {
            forge_gameplay::TransferDirection::Take
        };
        let action = GameAction::TransferItem {
            object,
            item,
            quantity,
            direction,
        };
        if !view.actions.iter().any(|(_, existing)| *existing == action)
            && let Some(label) = session.container_action_label(&action)
        {
            view.actions.push((label, action));
        }
    }
}

pub(super) fn describe(session: &GameSession, page: Page) -> String {
    let document = session.document();
    let Some(simulation) = &document.simulation else {
        return String::new();
    };
    if simulation.workshop.is_none() {
        return String::new();
    }
    let mut text = String::new();
    if page == Page::Alchemy {
        text.push_str(&alchemy_section(session));
    }
    let (active, job) = job_section(session);
    if !active {
        text.push_str(&recipes_section(session, page));
    }
    // A job only produces text when a workshop is active.
    if let Some(job) = job {
        text.push_str(&job);
    }
    text
}

fn alchemy_section(session: &GameSession) -> String {
    let player = session.document().player;
    let mut text = String::new();
    let _ = writeln!(
        text,
        "Toxicité actuelle : {}",
        session.alchemy_toxicity(player)
    );
    let discoveries = session.alchemy_discoveries(player);
    if discoveries.is_empty() {
        text.push_str("Propriétés connues : aucune.\n");
    } else {
        text.push_str("Propriétés découvertes :\n");
        for (_, property) in discoveries {
            let _ = writeln!(text, "• {} — {}", property.name, property.description);
        }
    }
    text.push_str(
        "La préparation ne déclenche pas la toxicité ; elle apparaît à la consommation.\n",
    );
    text
}

fn job_section(session: &GameSession) -> (bool, Option<String>) {
    let document = session.document();
    let Some(simulation) = &document.simulation else {
        return (false, None);
    };
    let Some(catalog) = &simulation.workshop else {
        return (false, None);
    };
    let state = session.state().simulation.as_ref();
    let Some(active) = state
        .and_then(|state| state.workshop.as_ref())
        .and_then(|workshop| workshop.actors.get(&document.player))
    else {
        return (false, None);
    };
    let Some(job) = active.active.as_ref() else {
        return (false, None);
    };
    let Some(recipe) = catalog
        .workshop
        .recipes
        .iter()
        .find(|recipe| recipe.id == job.recipe)
    else {
        return (true, None);
    };
    let mut text = String::new();
    let elapsed = state.map_or(0, |state| state.elapsed_ns.saturating_sub(job.started_ns));
    let remaining = recipe
        .duration_ns
        .saturating_sub(elapsed)
        .div_ceil(1_000_000_000);
    let _ = writeln!(
        text,
        "En cours : {} · {} s restantes · compétence {} / difficulté {}",
        recipe.name, remaining, job.skill, recipe.difficulty
    );
    text.push_str("Ingrédients réservés : ");
    for item in &job.reserved {
        let name = document
            .item(item.item)
            .map_or("objet absent", |item| item.name.as_str());
        let _ = write!(text, "{} × {}  ", name, item.quantity);
    }
    text.push('\n');
    (true, Some(text))
}

fn recipes_section(session: &GameSession, page: Page) -> String {
    let document = session.document();
    let Some(catalog) = document
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.workshop.as_ref())
    else {
        return String::new();
    };
    let mut text = String::new();
    for recipe in &catalog.workshop.recipes {
        let relevant = match page {
            Page::Craft => matches!(
                recipe.kind,
                RecipeKind::Craft | RecipeKind::Repair | RecipeKind::Recover
            ),
            Page::Alchemy => matches!(recipe.kind, RecipeKind::Extraction | RecipeKind::Alchemy),
            _ => false,
        };
        if !relevant {
            continue;
        }
        let station = document
            .object(recipe.station)
            .map_or("poste absent", |station| station.name.as_str());
        let _ = write!(
            text,
            "{} · {} · {} s · difficulté {}\n  Consomme : ",
            recipe.name,
            station,
            recipe.duration_ns.div_ceil(1_000_000_000),
            recipe.difficulty
        );
        for ingredient in &recipe.ingredients {
            let name = document
                .item(ingredient.item)
                .map_or("objet absent", |item| item.name.as_str());
            let _ = write!(text, "{} × {}  ", name, ingredient.quantity);
        }
        if !recipe.tools.is_empty() {
            text.push_str("· Outils : ");
            for tool in &recipe.tools {
                let _ = write!(
                    text,
                    "{}  ",
                    document
                        .item(*tool)
                        .map_or("objet absent", |item| item.name.as_str())
                );
            }
        }
        let result = document
            .item(recipe.result.item)
            .map_or("objet absent", |item| item.name.as_str());
        let _ = writeln!(text, "· Produit : {} × {}", result, recipe.result.quantity);
        if let Some(quality) = recipe.quality_result {
            let name = document
                .item(quality.result.item)
                .map_or("objet absent", |item| item.name.as_str());
            let _ = writeln!(
                text,
                "  Maîtrise {} : {} × {}",
                quality.minimum_skill, name, quality.result.quantity
            );
        }
    }
    text
}

pub(super) fn append(session: &GameSession, view: &mut GameView) {
    append_lots(session, view, 1);
    append_recipes(session, view);
}

pub(super) fn append_lots(session: &GameSession, view: &mut GameView, quantity: u32) {
    let document = session.document();
    for (vendor, quote) in session.shop_quotes_for(document.player, quantity) {
        let Some(seller) = document.actor(vendor) else {
            continue;
        };
        let Some(item) = document.item(quote.item) else {
            continue;
        };
        let Some(currency) = document.item(quote.currency) else {
            continue;
        };
        view.actions.push((
            format!(
                "{} · {} {} × {} — {} {}",
                seller.name,
                if quote.direction == ShopDirection::Buy {
                    "Acheter"
                } else {
                    "Vendre"
                },
                item.name,
                quote.quantity,
                quote.total,
                currency.name
            ),
            GameAction::BuyFromShop { vendor, quote },
        ));
    }
}

fn append_recipes(session: &GameSession, view: &mut GameView) {
    let document = session.document();
    let Some(simulation) = &document.simulation else {
        return;
    };
    let Some(catalog) = &simulation.workshop else {
        return;
    };
    let Some(current) = session
        .state()
        .simulation
        .as_ref()
        .and_then(|s| s.workshop.as_ref())
    else {
        return;
    };
    if let Some(player) = session.state().actors.get(&document.player) {
        for (&item, potion) in &catalog.potions {
            let ability = potion.ability;
            if player.inventory.get(&item).copied().unwrap_or(0) == 0
                || !simulation
                    .actor_abilities
                    .get(&document.player)
                    .is_some_and(|abilities| abilities.contains(&ability))
            {
                continue;
            }
            if let Some(item) = document.item(item) {
                view.actions.push((
                    format!("Consommer {}", item.name),
                    GameAction::UseAbility {
                        ability,
                        target: document.player,
                    },
                ));
            }
        }
    }
    if let Some(job) = current
        .actors
        .get(&document.player)
        .and_then(|actor| actor.active.as_ref())
    {
        let name = catalog
            .workshop
            .recipes
            .iter()
            .find(|recipe| recipe.id == job.recipe)
            .map_or("fabrication", |recipe| recipe.name.as_str());
        view.actions
            .push((format!("Terminer : {name}"), GameAction::FinishWorkshop));
        view.actions
            .push((format!("Annuler : {name}"), GameAction::CancelWorkshop));
    } else if let Some(player) = session.state().actors.get(&document.player) {
        for recipe in &catalog.workshop.recipes {
            let Some(station) = session.state().objects.get(&recipe.station) else {
                continue;
            };
            if station.consumed
                || station.destroyed
                || station.in_motion
                || distance_squared(player.position, station.position)
                    > document.profile.interaction_range_m.powi(2)
            {
                continue;
            }
            view.actions.push((
                format!("Préparer {}", recipe.name),
                GameAction::StartWorkshop {
                    recipe: recipe.id,
                    station: recipe.station,
                },
            ));
        }
    }
}

pub(super) fn category(session: &GameSession, action: &GameAction) -> Option<Page> {
    let catalog = session
        .document()
        .simulation
        .as_ref()
        .and_then(|s| s.workshop.as_ref());
    let recipe_page = |id| {
        catalog
            .and_then(|catalog| {
                catalog
                    .workshop
                    .recipes
                    .iter()
                    .find(|recipe| recipe.id == id)
            })
            .map_or(Page::Craft, |recipe| match recipe.kind {
                RecipeKind::Craft | RecipeKind::Repair | RecipeKind::Recover => Page::Craft,
                RecipeKind::Extraction | RecipeKind::Alchemy => Page::Alchemy,
            })
    };
    match action {
        GameAction::BuyFromShop { .. } => Some(Page::Merchant),
        GameAction::StartWorkshop { recipe, .. } => Some(recipe_page(*recipe)),
        GameAction::CancelWorkshop | GameAction::FinishWorkshop => session
            .state()
            .simulation
            .as_ref()
            .and_then(|s| s.workshop.as_ref())
            .and_then(|w| w.actors.get(&session.document().player))
            .and_then(|a| a.active.as_ref())
            .map(|job| recipe_page(job.recipe)),
        GameAction::UseAbility { ability, target }
            if *target == session.document().player
                && catalog.is_some_and(|catalog| {
                    catalog
                        .potions
                        .values()
                        .any(|potion| potion.ability == *ability)
                }) =>
        {
            Some(Page::Alchemy)
        }
        _ => None,
    }
}
