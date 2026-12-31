//! The catalog uses the same item definitions as pickup, container and quest commands.
use super::{Edit, edit, id};
use forge_core::{EntityId, canonical_json_sha256};
use forge_gameplay::{
    CreatorSurface, EquipmentDefinition, EquipmentSlot, ItemDefinition, ItemRules,
    MAX_INVENTORY_UNITS, TradeStack,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[derive(Clone, Copy)]
struct UsageFields {
    slot: RwSignal<String>,
    bonus: RwSignal<String>,
    ability: RwSignal<String>,
    currency: RwSignal<String>,
    cost: RwSignal<String>,
}

impl UsageFields {
    fn load(self, item: Option<&ItemDefinition>) {
        let gear = item.and_then(ItemDefinition::equipment);
        let price = item.and_then(ItemDefinition::unit_price);
        self.slot.set(gear.map_or("", |g| g.slot.key()).to_owned());
        self.bonus
            .set(gear.map_or(1, |g| g.attack_protection_bonus).to_string());
        self.ability.set(
            gear.and_then(|g| g.required_ability)
                .map_or_else(String::new, |v| v.to_string()),
        );
        self.currency
            .set(price.map_or_else(String::new, |p| p.item.to_string()));
        self.cost.set(price.map_or(1, |p| p.quantity).to_string());
    }

    fn rules(self) -> Result<Option<ItemRules>, String> {
        let selected = self.slot.get_untracked();
        let equipment = if selected.is_empty() {
            None
        } else {
            let slot = EquipmentSlot::ALL
                .into_iter()
                .find(|s| s.key() == selected)
                .ok_or("Choisir un emplacement d’équipement.")?;
            let bonus = self
                .bonus
                .get_untracked()
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|bonus| (1..=forge_gameplay::MAX_ABILITY_POINTS).contains(bonus))
                .ok_or("Indiquer un bonus de protection entre 1 et 1 000 000.")?;
            let ability = self.ability.get_untracked();
            Some(EquipmentDefinition {
                slot,
                attack_protection_bonus: bonus,
                required_ability: (!ability.is_empty()).then(|| id(&ability)).transpose()?,
            })
        };
        let currency = self.currency.get_untracked();
        let unit_price = if currency.is_empty() {
            None
        } else {
            let cost = self
                .cost
                .get_untracked()
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|cost| *cost > 0)
                .ok_or("Indiquer un prix entier supérieur à zéro.")?;
            Some(TradeStack::new(id(&currency)?, cost))
        };
        Ok(
            (equipment.is_some() || unit_price.is_some()).then_some(ItemRules {
                version: 1,
                equipment,
                unit_price,
            }),
        )
    }
}

#[component]
pub(super) fn ItemControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    let document = move || {
        state
            .get()
            .and_then(|s| s.zone_head)
            .and_then(|h| h.corrections.gameplay.map(|d| *d))
    };
    let selected = RwSignal::new(String::new());
    let name = RwSignal::new("Nouvel objet d’inventaire".to_owned());
    let stack = RwSignal::new("10".to_owned());
    let usage = UsageFields {
        slot: RwSignal::new(String::new()),
        bonus: RwSignal::new("1".into()),
        ability: RwSignal::new(String::new()),
        currency: RwSignal::new(String::new()),
        cost: RwSignal::new("1".into()),
    };
    let draft_notice = super::draft::bind(
        "item.selected",
        move || {
            let selected = selected.get();
            let source = super::draft::records(state, &selected);
            (selected, source)
        },
        vec![
            super::draft::Field::new(name),
            super::draft::Field::new(stack),
            super::draft::Field::new(usage.slot),
            super::draft::Field::new(usage.bonus),
            super::draft::Field::new(usage.ability),
            super::draft::Field::new(usage.currency),
            super::draft::Field::new(usage.cost),
        ],
        move || {
            if let Some(item) = document().and_then(|d| {
                id(&selected.get())
                    .ok()
                    .and_then(|key| d.item(key).cloned())
            }) {
                usage.load(Some(&item));
                name.set(item.name);
                stack.set(item.max_stack.to_string());
            } else {
                usage.load(None);
                name.set("Nouvel objet d’inventaire".into());
                stack.set("10".into());
            }
        },
    );
    let definition_send = draft_notice.submitter(send);

    let max_stack =
        move || {
            stack.get_untracked().trim().parse::<u32>().map_err(|_| {
                "Saisir une limite de pile entière et strictement positive.".to_owned()
            })
        };
    let disabled = move || {
        busy.get()
            || state
                .get()
                .is_none_or(|s| s.zone_head.is_none() || s.playtest_hash.is_some())
    };
    view! {
        <super::economy_desk::EconomyDesk state=state selected=selected/>
        <Show when=move ||document().is_some_and(|d|d.surface_visible(CreatorSurface::Objects) || d.surface_visible(CreatorSurface::Containers))>
            <details class="creator-item-catalog"><summary>"Objets d’inventaire"</summary>
                <fieldset disabled=disabled><super::draft::DraftNotice notice=draft_notice/>
                    <p>"Les ramassages, quêtes, clés et conteneurs utilisent ce catalogue commun. Créer un objet d’inventaire ne place pas de ramassage dans la scène."</p>
                    <label>"Objet d’inventaire à retoucher"<select prop:value=move ||selected.get() on:change=move |e|selected.set(event_target_value(&e))>
                        <option value="">"Choisir un objet d’inventaire"</option>
                        {move ||document().map(|d|d.items.into_iter().map(|item|view!{<option value=item.id.to_string()>{item.name}</option>}).collect_view())}
                    </select></label>
                    <label>"Nom de l’objet d’inventaire"<input prop:value=move ||name.get() on:input=move |e|name.set(event_target_value(&e))/></label>
                    <label>"Limite d’une pile (unités)"<input type="number" min="1" max=MAX_INVENTORY_UNITS.to_string() step="1" prop:value=move ||stack.get() on:input=move |e|stack.set(event_target_value(&e))/></label>
                    <label>"Emplacement"<select id="economy-slot" prop:value=move ||usage.slot.get() on:change=move |e|usage.slot.set(event_target_value(&e))>
                        <option value="">"Objet non équipable"</option>
                        {EquipmentSlot::ALL.into_iter().map(|slot|view!{<option value=slot.key()>{slot.label()}</option>}).collect_view()}
                    </select></label>
                    <Show when=move ||!usage.slot.get().is_empty()>
                        <label>"Bonus de protection"<input type="number" min="1" max=forge_gameplay::MAX_ABILITY_POINTS.to_string() step="1" prop:value=move ||usage.bonus.get() on:input=move |e|usage.bonus.set(event_target_value(&e))/></label>
                        <label>"Compétence requise"<select prop:value=move ||usage.ability.get() on:change=move |e|usage.ability.set(event_target_value(&e))>
                            <option value="">"Aucune"</option>
                            {move ||document().and_then(|d| d.simulation).map(|s|s.abilities.into_iter().map(|a|view!{<option value=a.id.to_string()>{a.name}</option>}).collect_view())}
                        </select></label>
                    </Show>
                    <label>"Paiement des échanges"<select id="economy-price" prop:value=move ||usage.currency.get() on:change=move |e|usage.currency.set(event_target_value(&e))>
                        <option value="">"Échange libre"</option>
                        {move ||document().map(|d| {
                            let current = id(&selected.get()).ok();
                            d.items.into_iter().filter(|i| Some(i.id)!=current && i.unit_price().is_none())
                                .map(|i|view!{<option value=i.id.to_string()>{i.name}</option>}).collect_view()
                        })}
                    </select></label>
                    <Show when=move ||!usage.currency.get().is_empty()>
                        <label>"Prix par unité"<input type="number" min="1" step="1" prop:value=move ||usage.cost.get() on:input=move |e|usage.cost.set(event_target_value(&e))/></label>
                        <p>"Ce prix s’applique dans les deux sens et exclut le don."</p>
                    </Show>
                    <button on:click=move |_|definition_send.run(edit(state.get_untracked(),move |_,source| {
                        let hash = canonical_json_sha256(source).map_err(|e|e.to_string())?;
                        let item = ItemDefinition {rules:usage.rules()?, id:EntityId::deterministic(format!("catalog-item/{}/{hash}",source.area_id)),name:name.get_untracked(),max_stack:max_stack()?};
                        *source = source.with_item_definition(item).map_err(|e|e.to_string())?;
                        Ok(())
                    }))>"Examiner un nouvel objet d’inventaire"</button>
                    <button on:click=move |_|definition_send.run(edit(state.get_untracked(),move |_,source| {
                        let item = ItemDefinition {rules:usage.rules()?, id:id(&selected.get_untracked())?,name:name.get_untracked(),max_stack:max_stack()?};
                        if source.item(item.id).is_none() { return Err("Choisir un objet d’inventaire courant".into()); }
                        *source = source.with_item_definition(item).map_err(|e|e.to_string())?;
                        Ok(())
                    }))>"Examiner la retouche de l’objet d’inventaire"</button>
                    <p>"Vérifiez les piles et les usages avant de modifier cet objet. Changer ses règles ou le supprimer peut rendre une partie incompatible."</p>
                    <button on:click=move |_|send.run(edit(state.get_untracked(),move |_,source| {
                        *source = source.without_item_definition(id(&selected.get_untracked())?).map_err(|e|e.to_string())?;
                        Ok(())
                    }))>"Examiner la suppression de l’objet d’inventaire inutilisé"</button>
                </fieldset>
            </details>
        </Show>
    }
}
