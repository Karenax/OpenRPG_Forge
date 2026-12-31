//! Author merchant stock and recipes through the normal preview/history command.
use super::{Edit, document, edit, id, identity, integer};
use forge_gameplay::{
    ShopDefinition, ShopOffer, TradeStack, WorkshopCatalog, WorkshopDefinition, WorkshopRecipe,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
use std::collections::BTreeMap;

fn catalog() -> WorkshopCatalog {
    WorkshopCatalog {
        version: 1,
        shops: Vec::new(),
        workshop: WorkshopDefinition {
            version: 1,
            recipes: Vec::new(),
        },
        potions: BTreeMap::new(),
        properties: BTreeMap::new(),
    }
}

#[component]
pub(super) fn WorkshopControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let vendor = RwSignal::new(String::new());
    let item = RwSignal::new(String::new());
    let currency = RwSignal::new(String::new());
    let stock = RwSignal::new("1".to_owned());
    let price = RwSignal::new("1".to_owned());
    let buyback = RwSignal::new("0".to_owned());
    let cash = RwSignal::new("0".to_owned());
    let shop_capacity = RwSignal::new("100".to_owned());
    let station = RwSignal::new(String::new());
    let tool = RwSignal::new(String::new());
    let ingredient = RwSignal::new(String::new());
    let ingredient_count = RwSignal::new("1".to_owned());
    let result = RwSignal::new(String::new());
    let result_count = RwSignal::new("1".to_owned());
    let quality_item = RwSignal::new(String::new());
    let quality_count = RwSignal::new("1".to_owned());
    let quality_threshold = RwSignal::new("0".to_owned());
    let recipe_name = RwSignal::new(String::new());
    let recipe_kind = RwSignal::new("craft".to_owned());
    let potion = RwSignal::new(String::new());
    let potion_ability = RwSignal::new(String::new());
    let toxicity = RwSignal::new(String::new());
    let toxicity_points = RwSignal::new("1".to_owned());
    let property_name = RwSignal::new(String::new());
    let property_description = RwSignal::new(String::new());
    let discovery = RwSignal::new(String::new());
    let duration = RwSignal::new("1000".to_owned());
    let difficulty = RwSignal::new("0".to_owned());
    let skill = RwSignal::new(String::new());
    view! {
        <h4 id="economy-vendor" tabindex="-1">"Marchand"</h4>
        <WorkshopPreview state=state/>
        <label>"Vendeur"<select prop:value=move || vendor.get() on:change=move |e|vendor.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.actors.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Objet vendu"<select prop:value=move || item.get() on:change=move |e|item.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Monnaie"<select prop:value=move || currency.get() on:change=move |e|currency.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Stock initial"<input type="number" min="1" prop:value=move ||stock.get() on:input=move |e|stock.set(event_target_value(&e))/></label>
        <label>"Prix par objet"<input type="number" min="1" prop:value=move ||price.get() on:input=move |e|price.set(event_target_value(&e))/></label>
        <label>"Prix de reprise par objet (0 : refus)"<input type="number" min="0" prop:value=move ||buyback.get() on:input=move |e|buyback.set(event_target_value(&e))/></label>
        <label>"Monnaie initiale du marchand"<input type="number" min="0" prop:value=move ||cash.get() on:input=move |e|cash.set(event_target_value(&e))/></label>
        <label>"Capacité du marchand"<input type="number" min="1" prop:value=move ||shop_capacity.get() on:input=move |e|shop_capacity.set(event_target_value(&e))/></label>
        <button type="button" on:click=move |_|send.run(edit(state.get_untracked(), move |_, source| {
            let vendor = id(&vendor.get_untracked())?; let item = id(&item.get_untracked())?; let currency = id(&currency.get_untracked())?;
            let mut simulation = source.simulation.clone().unwrap_or_default();
            let catalog = simulation.workshop.get_or_insert_with(catalog);
            if !catalog.shops.iter().any(|shop|shop.vendor == vendor) { catalog.shops.push(ShopDefinition { version: 1, vendor, capacity_units: 0, initial_stock: BTreeMap::new(), offers: Vec::new() }); }
            let shop = catalog.shops.iter_mut().find(|shop|shop.vendor == vendor).ok_or("Marchand absent")?;
            shop.capacity_units = integer(&shop_capacity.get_untracked(), "Capacité")?;
            shop.initial_stock.insert(item, integer(&stock.get_untracked(), "Stock")?);
            let cash: u32 = integer(&cash.get_untracked(), "Monnaie")?;
            if cash == 0 { shop.initial_stock.remove(&currency); } else { shop.initial_stock.insert(currency, cash); }
            let buyback: u32 = integer(&buyback.get_untracked(), "Prix de reprise")?;
            shop.offers.retain(|offer|offer.item != item);
            shop.offers.push(ShopOffer { item, currency, unit_price: integer(&price.get_untracked(), "Prix")?, buyback_price: (buyback > 0).then_some(buyback) });
            *source = source.with_simulation_definition(Some(simulation)).map_err(|error| error.to_string())?; Ok(())
        }))>"Examiner l’offre"</button>
        <h4 id="economy-alchemy" tabindex="-1">"Propriété à découvrir"</h4>
        <label>"Nom"<input prop:value=move ||property_name.get() on:input=move |e|property_name.set(event_target_value(&e))/></label>
        <label>"Description"<input prop:value=move ||property_description.get() on:input=move |e|property_description.set(event_target_value(&e))/></label>
        <button type="button" on:click=move |_|send.run(edit(state.get_untracked(), move |_, source| {
            let key = identity(source, "alchemy-property", "", true)?;
            let property = forge_gameplay::AlchemyProperty { name: property_name.get_untracked(), description: property_description.get_untracked() };
            let mut simulation = source.simulation.clone().unwrap_or_default();
            simulation.workshop.get_or_insert_with(catalog).properties.insert(key, property);
            *source = source.with_simulation_definition(Some(simulation)).map_err(|error| error.to_string())?; Ok(())
        }))>"Examiner la propriété"</button>
        <h4 id="economy-recipe" tabindex="-1">"Recette d’atelier"</h4>
        {move || document(state).and_then(|d| d.simulation).and_then(|s| s.workshop).and_then(|w| {
            let cycles = w.cyclic_recipes();
            (!cycles.is_empty()).then(|| format!("Attention : {} recette(s) participent à un cycle de matériaux. Vérifiez les rendements avant utilisation.", cycles.len()))
        }).map(|warning| view! { <p role="status">{warning}</p> })}
        <label>"Type"<select prop:value=move ||recipe_kind.get() on:change=move |e|recipe_kind.set(event_target_value(&e))><option value="craft">"Artisanat"</option><option value="repair">"Réparation"</option><option value="recover">"Récupération"</option><option value="extraction">"Extraction"</option><option value="alchemy">"Alchimie"</option></select></label>
        <p>"Pour réparer ou récupérer, choisissez l’objet à transformer comme ingrédient et l’objet réparé ou le composant récupéré comme résultat."</p>
        <label>"Nom"<input prop:value=move ||recipe_name.get() on:input=move |e|recipe_name.set(event_target_value(&e))/></label>
        <label>"Poste"<select prop:value=move ||station.get() on:change=move |e|station.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.objects.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Outil nécessaire"<select prop:value=move ||tool.get() on:change=move |e|tool.set(event_target_value(&e))><option value="">"Aucun"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Ingrédient"<select prop:value=move ||ingredient.get() on:change=move |e|ingredient.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Quantité nécessaire"<input type="number" min="1" prop:value=move ||ingredient_count.get() on:input=move |e|ingredient_count.set(event_target_value(&e))/></label>
        <label>"Objet fabriqué"<select prop:value=move ||result.get() on:change=move |e|result.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Quantité produite"<input type="number" min="1" prop:value=move ||result_count.get() on:input=move |e|result_count.set(event_target_value(&e))/></label>
        <label>"Résultat de qualité supérieure"<select prop:value=move ||quality_item.get() on:change=move |e|quality_item.set(event_target_value(&e))><option value="">"Aucun"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Quantité de qualité supérieure"<input type="number" min="1" prop:value=move ||quality_count.get() on:input=move |e|quality_count.set(event_target_value(&e))/></label>
        <label>"Maîtrise nécessaire à cette qualité"<input type="number" min="0" prop:value=move ||quality_threshold.get() on:input=move |e|quality_threshold.set(event_target_value(&e))/></label>
        <label>"Durée (ms de simulation)"<input type="number" min="1" prop:value=move ||duration.get() on:input=move |e|duration.set(event_target_value(&e))/></label>
        <label>"Difficulté"<input type="number" min="0" prop:value=move ||difficulty.get() on:input=move |e|difficulty.set(event_target_value(&e))/></label>
        <label>"Compétence"<select prop:value=move ||skill.get() on:change=move |e|skill.set(event_target_value(&e))><option value="">"Aucune"</option>{move || document(state).and_then(|d| d.creator).and_then(|c| c.character_creation).map(|p| p.skills.into_iter().map(|(key, value)|view!{<option value=key>{value.name}</option>}).collect_view())}</select></label>
        <label>"Propriété révélée en cas de réussite"<select prop:value=move ||discovery.get() on:change=move |e|discovery.set(event_target_value(&e))><option value="">"Aucune"</option>{move ||document(state).and_then(|d|d.simulation).and_then(|s|s.workshop).map(|w|w.properties.into_iter().map(|(key, value)|view!{<option value=key.to_string()>{value.name}</option>}).collect_view())}</select></label>
        <button type="button" on:click=move |_|send.run(edit(state.get_untracked(), move |_, source| {
            let name = recipe_name.get_untracked(); if name.trim().is_empty() { return Err("Indiquer le nom de la recette.".into()); }
            let key = identity(source, "workshop-recipe", "", true)?;
            let duration_ms: u64 = integer(&duration.get_untracked(), "Durée")?;
            let skill = skill.get_untracked();
            let tool = tool.get_untracked();
            let tools = if tool.is_empty() { Vec::new() } else { vec![id(&tool)?] };
            let discovery = discovery.get_untracked();
            let discoveries = if discovery.is_empty() { Vec::new() } else { vec![id(&discovery)?] };
            let kind = match recipe_kind.get_untracked().as_str() { "extraction" => forge_gameplay::RecipeKind::Extraction, "alchemy" => forge_gameplay::RecipeKind::Alchemy, "repair" => forge_gameplay::RecipeKind::Repair, "recover" => forge_gameplay::RecipeKind::Recover, _ => forge_gameplay::RecipeKind::Craft };
            let quality = quality_item.get_untracked();
            let quality_result = if quality.is_empty() { None } else { Some(forge_gameplay::QualityResult { minimum_skill: integer(&quality_threshold.get_untracked(), "Maîtrise")?, result: TradeStack::new(id(&quality)?, integer(&quality_count.get_untracked(), "Quantité de qualité")?) }) };
            let recipe = WorkshopRecipe { id: key, name, kind, station: id(&station.get_untracked())?, tools, ingredients: vec![TradeStack::new(id(&ingredient.get_untracked())?, integer(&ingredient_count.get_untracked(), "Quantité nécessaire")?)], result: TradeStack::new(id(&result.get_untracked())?, integer(&result_count.get_untracked(), "Quantité produite")?), quality_result, duration_ns: duration_ms.checked_mul(1_000_000).ok_or("Durée trop grande")?, difficulty: integer(&difficulty.get_untracked(), "Difficulté")?, skill: (!skill.is_empty()).then_some(skill), discoveries };
            let mut simulation = source.simulation.clone().unwrap_or_default(); simulation.workshop.get_or_insert_with(catalog).workshop.recipes.push(recipe);
            *source = source.with_simulation_definition(Some(simulation)).map_err(|error| error.to_string())?; Ok(())
        }))>"Examiner la recette"</button>
        <h4>"Consommation d’une potion"</h4>
        <p>"L’action choisie doit consommer une unité de la potion et appliquer un effet temporaire au personnage. Préparer la potion ne déclenche pas l’effet."</p>
        <label>"Potion"<select prop:value=move ||potion.get() on:change=move |e|potion.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d| d.items.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Action de consommation"<select prop:value=move ||potion_ability.get() on:change=move |e|potion_ability.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).and_then(|d|d.simulation).map(|s|s.abilities.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Effet temporaire de toxicité"<select prop:value=move ||toxicity.get() on:change=move |e|toxicity.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).and_then(|d|d.simulation).map(|s|s.effects.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}</select></label>
        <label>"Points de toxicité par effet actif"<input type="number" min="1" prop:value=move ||toxicity_points.get() on:input=move |e|toxicity_points.set(event_target_value(&e))/></label>
        <button type="button" on:click=move |_|send.run(edit(state.get_untracked(), move |_, source| {
            let mut simulation = source.simulation.clone().unwrap_or_default();
            simulation.workshop.get_or_insert_with(catalog).potions.insert(id(&potion.get_untracked())?, forge_gameplay::PotionDefinition { ability: id(&potion_ability.get_untracked())?, toxicity_effect: id(&toxicity.get_untracked())?, toxicity_points: integer(&toxicity_points.get_untracked(), "Toxicité")? });
            *source = source.with_simulation_definition(Some(simulation)).map_err(|error| error.to_string())?; Ok(())
        }))>"Examiner la consommation"</button>
    }
}

/// Local projections only: no preview/apply command and no project mutation.
#[component]
fn WorkshopPreview(state: RwSignal<Option<AuthoringState>>) -> impl IntoView {
    let vendor = RwSignal::new(String::new());
    let selected_item = RwSignal::new(String::new());
    let quantity = RwSignal::new("1".to_owned());
    let carried = RwSignal::new("0".to_owned());
    let funds = RwSignal::new("0".to_owned());
    let capacity = RwSignal::new("100".to_owned());
    let skill = RwSignal::new("0".to_owned());
    view! {
        <details id="economy-preview"><summary>"Simuler sans modifier le jeu"</summary>
            <label>"Vendeur"<select prop:value=move ||vendor.get() on:change=move |e|vendor.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).and_then(|d| d.simulation.clone().and_then(|s|s.workshop).map(|w| (d,w))).map(|(d,w)|w.shops.into_iter().filter_map(|s|d.actor(s.vendor).map(|a|(s.vendor,a.name.clone()))).map(|(id,name)|view!{<option value=id.to_string()>{name}</option>}).collect_view())}</select></label>
            <label>"Objet"<select prop:value=move ||selected_item.get() on:change=move |e|selected_item.set(event_target_value(&e))><option value="">"Choisir"</option>{move || document(state).map(|d|d.items.into_iter().map(|item|view!{<option value=item.id.to_string()>{item.name}</option>}).collect_view())}</select></label>
            <label>"Quantité du lot"<input type="number" min="1" prop:value=move ||quantity.get() on:input=move |e|quantity.set(event_target_value(&e))/></label>
            <label>"Objets possédés"<input type="number" min="0" prop:value=move ||carried.get() on:input=move |e|carried.set(event_target_value(&e))/></label>
            <label>"Monnaie possédée"<input type="number" min="0" prop:value=move ||funds.get() on:input=move |e|funds.set(event_target_value(&e))/></label>
            <label>"Capacité du sac"<input type="number" min="0" prop:value=move ||capacity.get() on:input=move |e|capacity.set(event_target_value(&e))/></label>
            <p>{move || {
                let calculate = || -> Result<String, String> {
                    let document = document(state).ok_or("Ouvrir un document de jeu.")?;
                    let vendor = id(&vendor.get())?; let item = id(&selected_item.get())?;
                    let quantity: u32 = integer(&quantity.get(), "Quantité")?;
                    let carried: u32 = integer(&carried.get(), "Objets possédés")?;
                    let funds: u32 = integer(&funds.get(), "Monnaie")?;
                    let capacity: u32 = integer(&capacity.get(), "Capacité")?;
                    let catalog = document.simulation.as_ref().and_then(|s|s.workshop.as_ref()).ok_or("Créer d’abord un marchand.")?;
                    let shop = catalog.shops.iter().find(|shop|shop.vendor == vendor).ok_or("Choisir un marchand configuré.")?;
                    let offer = shop.offers.iter().find(|offer|offer.item == item).ok_or("Cet objet n’est pas proposé.")?;
                    if u64::from(carried) + u64::from(funds) > u64::from(capacity)
                        || document.item(item).is_none_or(|entry| carried > entry.max_stack)
                        || document.item(offer.currency).is_none_or(|entry| funds > entry.max_stack) {
                        return Err("Le sac simulé dépasse sa capacité ou une limite de pile.".into());
                    }
                    let state = forge_gameplay::ShopState { revision: 0, stock: shop.initial_stock.clone() };
                    let describe = |sell: bool| {
                        let quote = if sell { shop.sale_quote(&document, &state, item, quantity) } else { shop.quote(&document, &state, item, quantity) };
                        match quote {
                            Err(error) => format!("{} : {}", if sell {"Reprise"} else {"Achat"}, error),
                            Ok(quote) => {
                                let mut bag = BTreeMap::new();
                                if carried > 0 { bag.insert(item, carried); }
                                if funds > 0 { bag.insert(offer.currency, funds); }
                                let mut stock = state.clone();
                                match shop.purchase(&document, &mut stock, &mut bag, capacity, &quote) {
                                    Ok(()) => format!("{} : prix {}, sac {} unités, stock restant {}", if sell {"Reprise"} else {"Achat"}, quote.total, bag.values().map(|&v|u64::from(v)).sum::<u64>(), stock.stock.get(&item).copied().unwrap_or(0)),
                                    Err(error) => format!("{} : prix {}, refus : {}", if sell {"Reprise"} else {"Achat"}, quote.total, error),
                                }
                            }
                        }
                    };
                    Ok(format!("{} · {}", describe(false), describe(true)))
                };
                calculate().unwrap_or_else(|error| error)
            }}</p>
            <label>"Maîtrise pour simuler les recettes"<input type="number" min="0" prop:value=move ||skill.get() on:input=move |e|skill.set(event_target_value(&e))/></label>
            <ul>{move || {
                let Some(document) = document(state) else { return Vec::new(); };
                let Some(catalog) = document.simulation.as_ref().and_then(|s|s.workshop.as_ref()) else { return Vec::new(); };
                let Ok(skill) = skill.get().trim().parse::<u32>() else { return Vec::new(); };
                catalog.workshop.recipes.iter().map(|recipe| {
                    let mut bag = BTreeMap::new();
                    for ingredient in &recipe.ingredients { bag.insert(ingredient.item, ingredient.quantity); }
                    for tool in &recipe.tools { let count = bag.entry(*tool).or_insert(0_u32); *count = count.saturating_add(1); }
                    let mut work = forge_gameplay::WorkshopState::default();
                    let outcome = catalog.workshop.start(&document, &mut work, &mut bag, recipe.id, recipe.station, 0, skill)
                        .and_then(|()| catalog.workshop.finish(&document, &mut work, &mut bag, forge_gameplay::MAX_INVENTORY_UNITS, recipe.duration_ns));
                    let detail = match outcome {
                        Ok(true) => format!("sac après fabrication : {}", bag.into_iter().map(|(id, count)|format!("{} × {}", document.item(id).map_or("objet absent", |i|i.name.as_str()), count)).collect::<Vec<_>>().join(", ")),
                        Ok(false) => "échec : ingrédients consommés".to_owned(),
                        Err(error) => format!("refus : {error}"),
                    };
                    view!{<li>{format!("{} : {}", recipe.name, detail)}</li>}
                }).collect::<Vec<_>>()
            }}</ul>
        </details>
    }
}
