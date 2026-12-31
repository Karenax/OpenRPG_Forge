//! Inventory navigation reads the active module and shares the item draft selection.
use super::*;
use forge_gameplay::CreatorSurface::{Actors, Containers, Objects, Quests};

fn uses(doc: &GameplayDocument, item: EntityId) -> Vec<String> {
    let mut list = Vec::new();
    for object in &doc.objects {
        match &object.kind {
            ObjectKind::Pickup {
                item: found,
                quantity,
            } if *found == item && doc.surface_visible(Objects) => {
                list.push(format!("À ramasser · {} × {quantity}", object.name))
            }
            ObjectKind::Container { definition } if doc.surface_visible(Containers) => {
                if let Some(quantity) = definition.initial_items.get(&item) {
                    let source = if doc.corpse_source(object.id).is_some() {
                        "Butin"
                    } else {
                        "Coffre"
                    };
                    list.push(format!("{source} · {} × {quantity}", object.name));
                }
                if definition.key == Some(item) {
                    list.push(format!("Clé · {}", object.name));
                }
            }
            _ => {}
        }
    }
    if doc.surface_visible(Quests) {
        for quest in &doc.quests {
            if quest.required_item == item {
                list.push(format!(
                    "Objectif · {} × {}",
                    quest.name, quest.required_quantity
                ));
            }
            if quest.reward_item == Some(item) {
                list.push(format!(
                    "Récompense · {} × {}",
                    quest.name, quest.reward_quantity
                ));
            }
        }
    }
    if let Some(catalog) = doc.simulation.as_ref().and_then(|s| s.workshop.as_ref()) {
        for shop in &catalog.shops {
            let vendor = doc
                .actor(shop.vendor)
                .map_or("Marchand", |v| v.name.as_str());
            for offer in &shop.offers {
                if offer.item == item {
                    let currency = doc.item(offer.currency).map_or("?", |v| v.name.as_str());
                    let resale = offer
                        .buyback_price
                        .map_or_else(|| "sans reprise".to_owned(), |p| format!("reprise {p}"));
                    list.push(format!(
                        "{vendor} · {} {currency} · {resale} · stock initial {}",
                        offer.unit_price,
                        shop.initial_stock.get(&item).copied().unwrap_or_default()
                    ));
                } else if offer.currency == item {
                    let product = doc.item(offer.item).map_or("?", |v| v.name.as_str());
                    list.push(format!(
                        "Monnaie · {vendor} · {product} × 1 pour {}",
                        offer.unit_price
                    ));
                }
            }
        }
        for recipe in &catalog.workshop.recipes {
            if recipe.tools.contains(&item) {
                list.push(format!("Outil · {}", recipe.name));
            }
            for ingredient in recipe.ingredients.iter().filter(|v| v.item == item) {
                list.push(format!(
                    "Ingrédient · {} × {}",
                    recipe.name, ingredient.quantity
                ));
            }
            if recipe.result.item == item {
                list.push(format!(
                    "Fabrication · {} × {}",
                    recipe.name, recipe.result.quantity
                ));
            }
            if let Some(quality) = &recipe.quality_result
                && quality.result.item == item
            {
                list.push(format!(
                    "Fabrication de qualité · {} × {}",
                    recipe.name, quality.result.quantity
                ));
            }
        }
    }
    list
}

#[component]
pub(super) fn EconomyDesk(
    state: RwSignal<Option<AuthoringState>>,
    selected: RwSignal<String>,
) -> impl IntoView {
    let visible = move |surface| {
        state.with(|s| gameplay_source(s.as_ref()).is_some_and(|doc| doc.surface_visible(surface)))
    };
    let catalog = move || visible(Objects) || visible(Containers);
    let links = [
        ("Inventaire", ".creator-item-catalog"),
        ("Équipement", "#economy-slot"),
        ("Prix d’échange", "#economy-price"),
        ("Capacité du sac", "#economy-capacity"),
        ("Coffres", ".creator-containers"),
        ("Butin", "#economy-loot"),
        ("Marchands", "#economy-vendor"),
        ("Simuler un échange", "#economy-preview"),
        ("Artisanat", "#economy-recipe"),
        ("Alchimie", "#economy-alchemy"),
    ];
    let summary = move || {
        state.with(|s|{
        let doc = gameplay_source(s.as_ref())?;
        let item = doc.item(id(&selected.get()).ok()?)?;
        let gear = item.equipment().map_or_else(||"Non équipable".to_owned(),|g|format!("{} · protection +{}",g.slot.label(),g.attack_protection_bonus));
        let price = item.unit_price().map_or_else(||"Échange libre".to_owned(),|p|format!("Prix d’échange · {} {}",p.quantity,doc.item(p.item).map_or("?",|v|v.name.as_str())));
        let rows = uses(doc,item.id);
        let count = rows.len();
        Some(view!{
            <span role="status">{format!("Pile de {} · {gear} · {price}",item.max_stack)}</span>
            <details>
                <summary>{format!("Utilisations enregistrées sur la carte ({count})")}</summary>
                {(count==0).then(||view!{<p>"Aucun ramassage, coffre, objectif, récompense, marchand ou atelier associé."</p>})}
                <ul>{rows.into_iter().map(|text|view!{<li>{text}</li>}).collect_view()}</ul>
            </details>
        })
    })
    };
    view! {
        <section class="economy-desk" aria-label="Objets et économie">
            <h3 id="economy-heading" tabindex="-1">"Objets et économie"</h3>
            <Show when=catalog>
                <label>"Objet du module"
                    <select prop:value=move ||selected.get() on:change=move |e|selected.set(event_target_value(&e))>
                        <option value="">"Nouvel objet…"</option>
                        {move ||state.with(|s| gameplay_source(s.as_ref()).map(|doc|doc.items.iter().map(|item|view!{
                            <option value=item.id.to_string()>{item.name.clone()}</option>
                        }).collect_view()))}
                    </select>
                </label>
                {summary}
            </Show>
            <nav aria-label="Outils des objets et de l’économie">
                {links.into_iter().map(|(label,target)|view!{
                    <button type="button" hidden=move ||match target {
                        ".creator-item-catalog"|"#economy-slot"|"#economy-price"=>!catalog(),
                        ".creator-containers"|"#economy-loot"=>!visible(Containers),
                        "#economy-capacity"=>!visible(Actors),
                        _=>false,
                    } on:click=move |_|crate::authoring_controls::reveal_surface(target)>{label}</button>
                }).collect_view()}
            </nav>
        </section>
    }
}
