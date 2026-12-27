//! Author the optional party combat rules through the common preview/apply boundary.
//!
//! Every sub-rule is opt-in, so leaving them all off keeps the previous combat
//! behaviour and the document bytes. Cast delays select an existing ability and
//! a duration instead of exposing the identifier map.
use super::super::draft::{DraftNotice, Field, bind};
use super::{Edit, document, edit, id, integer};
use forge_core::EntityId;
use forge_gameplay::{
    CounterattackDefinition, DeathReturnDefinition, MAX_ABILITY_POINTS, MAX_CAST_TIME_MS,
    MAX_COUNTER_INTERVAL, MAX_THREAT_PER_ATTACKER, PartyCombatDefinition, ReturnAnchor,
    ThreatDefinition,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;

const DEFAULT_COUNTER_HITS: u32 = 1;
const DEFAULT_VITALITY: u32 = 1;

#[derive(Clone, Copy)]
struct Fields {
    threat: RwSignal<bool>,
    threat_cap: RwSignal<String>,
    counterattack: RwSignal<bool>,
    counter_hits: RwSignal<String>,
    death_return: RwSignal<bool>,
    anchor: RwSignal<String>,
    place: RwSignal<String>,
    vitality: RwSignal<String>,
    ability: RwSignal<String>,
    cast_delay: RwSignal<String>,
    cast_times: RwSignal<BTreeMap<EntityId, u32>>,
    error: RwSignal<Option<String>>,
}

impl Fields {
    fn draft_fields(self) -> Vec<Field> {
        vec![
            Field::new(self.threat),
            Field::new(self.threat_cap),
            Field::new(self.counterattack),
            Field::new(self.counter_hits),
            Field::new(self.death_return),
            Field::new(self.anchor),
            Field::new(self.place),
            Field::new(self.vitality),
            Field::new(self.cast_times),
        ]
    }

    fn definition(self) -> Result<Option<PartyCombatDefinition>, String> {
        let threat = if self.threat.get_untracked() {
            let max_per_attacker =
                integer::<u64>(&self.threat_cap.get_untracked(), "Plafond de menace")?;
            if !(1..=MAX_THREAT_PER_ATTACKER).contains(&max_per_attacker) {
                return Err(format!(
                    "Plafond de menace : saisir de 1 à {MAX_THREAT_PER_ATTACKER}."
                ));
            }
            Some(ThreatDefinition { max_per_attacker })
        } else {
            None
        };
        let counterattack = if self.counterattack.get_untracked() {
            let every_hits = integer::<u32>(
                &self.counter_hits.get_untracked(),
                "Cadence de contre-attaque",
            )?;
            if !(1..=MAX_COUNTER_INTERVAL).contains(&every_hits) {
                return Err(format!(
                    "Cadence de contre-attaque : saisir de 1 à {MAX_COUNTER_INTERVAL} coups."
                ));
            }
            Some(CounterattackDefinition { every_hits })
        } else {
            None
        };
        let death_return = if self.death_return.get_untracked() {
            let anchor = match self.anchor.get_untracked().as_str() {
                "party" => ReturnAnchor::Party,
                "place" => ReturnAnchor::Place {
                    place: id(&self.place.get_untracked()).map_err(|_| {
                        "Retour après défaite : choisir un lieu de la zone.".to_owned()
                    })?,
                },
                _ => return Err("Retour après défaite : choisir le groupe ou un lieu.".into()),
            };
            let vitality = integer::<u32>(&self.vitality.get_untracked(), "Vitalité restaurée")?;
            if !(1..=MAX_ABILITY_POINTS).contains(&vitality) {
                return Err(format!(
                    "Vitalité restaurée : saisir de 1 à {MAX_ABILITY_POINTS}."
                ));
            }
            Some(DeathReturnDefinition { anchor, vitality })
        } else {
            None
        };
        let cast_times = self.cast_times.get_untracked();
        if threat.is_none()
            && counterattack.is_none()
            && death_return.is_none()
            && cast_times.is_empty()
        {
            return Ok(None);
        }
        Ok(Some(PartyCombatDefinition {
            threat,
            counterattack,
            death_return,
            cast_times,
            ..PartyCombatDefinition::default()
        }))
    }

    fn choose(self, selected: &str) {
        let delay = selected
            .parse::<EntityId>()
            .ok()
            .and_then(|ability| self.cast_times.get_untracked().get(&ability).copied())
            .unwrap_or(0);
        self.ability.set(selected.to_owned());
        self.cast_delay.set(delay.to_string());
    }

    fn stage_delay(self) -> Result<(), String> {
        let ability = id(&self.ability.get_untracked())
            .map_err(|_| "Choisir une capacité à retarder.".to_owned())?;
        let delay = integer::<u32>(&self.cast_delay.get_untracked(), "Délai d’incantation")?;
        if delay > MAX_CAST_TIME_MS {
            return Err(format!(
                "Délai d’incantation : saisir au plus {MAX_CAST_TIME_MS} ms."
            ));
        }
        self.cast_times.update(|times| {
            if delay == 0 {
                times.remove(&ability);
            } else {
                times.insert(ability, delay);
            }
        });
        Ok(())
    }

    fn preview(self, state: Option<AuthoringState>) -> Edit {
        edit(state, move |_, source| {
            let simulation = source
                .simulation
                .as_ref()
                .ok_or("Activer les règles de jeu")?;
            let definition = self.definition()?;
            if let Some(definition) = &definition {
                for ability in definition.cast_times.keys() {
                    if simulation.ability(*ability).is_none() {
                        return Err(
                            "Délai d’incantation : retirer les capacités absentes avant d’appliquer."
                                .into(),
                        );
                    }
                }
                if let Some(return_rule) = &definition.death_return
                    && let ReturnAnchor::Place { place } = return_rule.anchor
                    && !source.places.iter().any(|candidate| candidate.id == place)
                {
                    return Err("Retour après défaite : choisir un lieu de la zone.".into());
                }
            }
            *source = source
                .with_party_combat_definition(definition)
                .map_err(|error| error.to_string())?;
            Ok(())
        })
    }

    fn load(self, current: Option<PartyCombatDefinition>) {
        self.error.set(None);
        self.ability.set(String::new());
        self.cast_delay.set("0".into());
        let Some(definition) = current else {
            self.threat.set(false);
            self.threat_cap.set(MAX_THREAT_PER_ATTACKER.to_string());
            self.counterattack.set(false);
            self.counter_hits.set(DEFAULT_COUNTER_HITS.to_string());
            self.death_return.set(false);
            self.anchor.set("party".into());
            self.place.set(String::new());
            self.vitality.set(DEFAULT_VITALITY.to_string());
            self.cast_times.set(BTreeMap::new());
            return;
        };
        self.threat.set(definition.threat.is_some());
        self.threat_cap.set(
            definition
                .threat
                .map_or(MAX_THREAT_PER_ATTACKER, |threat| threat.max_per_attacker)
                .to_string(),
        );
        self.counterattack.set(definition.counterattack.is_some());
        self.counter_hits.set(
            definition
                .counterattack
                .map_or(DEFAULT_COUNTER_HITS, |counter| counter.every_hits)
                .to_string(),
        );
        self.death_return.set(definition.death_return.is_some());
        self.anchor.set(
            match definition.death_return.map(|rule| rule.anchor) {
                Some(ReturnAnchor::Place { .. }) => "place",
                Some(ReturnAnchor::Party) | None => "party",
            }
            .into(),
        );
        self.place
            .set(match definition.death_return.map(|rule| rule.anchor) {
                Some(ReturnAnchor::Place { place }) => place.to_string(),
                Some(ReturnAnchor::Party) | None => String::new(),
            });
        self.vitality.set(
            definition
                .death_return
                .map_or(DEFAULT_VITALITY, |rule| rule.vitality)
                .to_string(),
        );
        self.cast_times.set(definition.cast_times);
    }
}

#[component]
pub(super) fn PartyCombatControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let fields = Fields {
        threat: RwSignal::new(false),
        threat_cap: RwSignal::new(MAX_THREAT_PER_ATTACKER.to_string()),
        counterattack: RwSignal::new(false),
        counter_hits: RwSignal::new(DEFAULT_COUNTER_HITS.to_string()),
        death_return: RwSignal::new(false),
        anchor: RwSignal::new("party".into()),
        place: RwSignal::new(String::new()),
        vitality: RwSignal::new(DEFAULT_VITALITY.to_string()),
        ability: RwSignal::new(String::new()),
        cast_delay: RwSignal::new("0".into()),
        cast_times: RwSignal::new(BTreeMap::new()),
        error: RwSignal::new(None),
    };
    let notice = bind(
        "editor.temporal_controls.party_combat.1",
        move || {
            let definition = document(state)
                .and_then(|source| source.simulation)
                .and_then(|simulation| simulation.party_combat);
            (
                "party_combat".into(),
                definition.map_or(Value::Null, |definition| {
                    serde_json::to_value(definition).unwrap_or(Value::Null)
                }),
            )
        },
        fields.draft_fields(),
        move || {
            fields.load(
                document(state)
                    .and_then(|source| source.simulation)
                    .and_then(|simulation| simulation.party_combat),
            );
        },
    );
    let preview_send = notice.submitter(send);

    view! {
        <DraftNotice notice=notice/>
        <p>"Ces règles sont désactivées par défaut : sans activation, les combats suivent les règles actuelles."</p>
        <label><input type="checkbox" prop:checked=move ||fields.threat.get() on:change=move |event|fields.threat.set(event_target_checked(&event))/>"Menace : viser le personnage qui a le plus blessé l’ennemi"</label>
        <Show when=move ||fields.threat.get()>
            <label>"Plafond de menace par personnage"<input type="number" min="1" max=MAX_THREAT_PER_ATTACKER.to_string() step="1" prop:value=move ||fields.threat_cap.get() on:input=move |event|fields.threat_cap.set(event_target_value(&event))/></label>
            <p>"Seuls les dégâts confirmés des personnages joueurs sur un ennemi comptent. Un ennemi vivant vise le cumul le plus élevé, sans hasard."</p>
        </Show>
        <label><input type="checkbox" prop:checked=move ||fields.counterattack.get() on:change=move |event|fields.counterattack.set(event_target_checked(&event))/>"Contre-attaquer après un nombre fixe de coups"</label>
        <Show when=move ||fields.counterattack.get()>
            <label>"Coups confirmés avant chaque contre-attaque"<input type="number" min="1" max=MAX_COUNTER_INTERVAL.to_string() step="1" prop:value=move ||fields.counter_hits.get() on:input=move |event|fields.counter_hits.set(event_target_value(&event))/></label>
            <p>"Sans hasard : l’ennemi riposte vers le personnage qui vient de le frapper, avec les dégâts de son attaque habituelle."</p>
        </Show>
        <label><input type="checkbox" prop:checked=move ||fields.death_return.get() on:change=move |event|fields.death_return.set(event_target_checked(&event))/>"Retour après une défaite"</label>
        <Show when=move ||fields.death_return.get()>
            <label>"Point de retour"<select prop:value=move ||fields.anchor.get() on:change=move |event|fields.anchor.set(event_target_value(&event))>
                <option value="party">"Près du groupe vivant, sinon au départ"</option>
                <option value="place">"À un lieu de la zone"</option>
            </select></label>
            <Show when=move ||fields.anchor.get()=="place">
                <label>"Lieu de retour"<select prop:value=move ||fields.place.get() on:change=move |event|fields.place.set(event_target_value(&event))>
                    <option value="">"Choisir un lieu de retour"</option>
                    {move ||document(state).map(|source|source.places.into_iter().map(|place|view!{<option value=place.id.to_string()>{place.name}</option>}).collect_view())}
                </select></label>
                <Show when=move ||document(state).is_some_and(|source|source.places.is_empty())>
                    <p>"Aucun lieu dans cette zone : en créer un avant d’appliquer ce retour."</p>
                </Show>
            </Show>
            <label>"Vitalité restaurée"<input type="number" min="1" max=MAX_ABILITY_POINTS.to_string() step="1" prop:value=move ||fields.vitality.get() on:input=move |event|fields.vitality.set(event_target_value(&event))/></label>
            <p>"Le personnage revient actif avec cette vitalité, plafonnée à sa vitalité maximale. Aucun objet ni récompense n’est rendu deux fois."</p>
        </Show>
        <p>"Délais d’incantation par capacité"</p>
        {move ||{
            let names=document(state).and_then(|source|source.simulation).map(|simulation|simulation.abilities.into_iter().map(|ability|(ability.id,ability.name)).collect::<BTreeMap<_,_>>()).unwrap_or_default();
            let mut delays=fields.cast_times.get().into_iter().map(|(ability,delay)|(names.get(&ability).cloned().unwrap_or_else(||"Capacité absente".into()),ability,delay)).collect::<Vec<_>>();
            delays.sort_by(|left,right|left.0.cmp(&right.0));
            delays.into_iter().map(|(name,ability,delay)|view!{<p>{format!("{name} : {delay} ms")}<button type="button" on:click=move |_|fields.cast_times.update(|times|{times.remove(&ability);})>"Retirer ce délai"</button></p>}).collect_view()
        }}
        <Show when=move || !fields.cast_times.get().is_empty()>
            <button type="button" on:click=move |_|fields.cast_times.update(|times|times.clear())>"Retirer tous les délais"</button>
        </Show>
        <label>"Capacité à retarder"<select prop:value=move ||fields.ability.get() on:change=move |event|fields.choose(&event_target_value(&event))>
            <option value="">"Choisir une capacité"</option>
            {move ||document(state).and_then(|source|source.simulation).map(|simulation|simulation.abilities.into_iter().map(|ability|view!{<option value=ability.id.to_string()>{ability.name}</option>}).collect_view())}
        </select></label>
        <label>"Délai d’incantation (ms, 0 = immédiat)"<input type="number" min="0" max=MAX_CAST_TIME_MS.to_string() step="1" prop:value=move ||fields.cast_delay.get() on:input=move |event|fields.cast_delay.set(event_target_value(&event))/></label>
        <button type="button" on:click=move |_|fields.error.set(fields.stage_delay().err())>"Inscrire ce délai au brouillon"</button>
        <p>"Un délai se mesure sur l’horloge de simulation ; les coûts ne sont débités qu’à la fin et une interruption annule l’incantation sans dépense."</p>
        <Show when=move ||document(state).and_then(|source|source.simulation).is_some_and(|simulation|simulation.abilities.is_empty())>
            <p>"Aucune capacité : en créer une dans Effets temporaires avant d’ajouter un délai."</p>
        </Show>
        <p role="alert">{move ||fields.error.get()}</p>
        <button on:click=move |_|preview_send.run(fields.preview(state.get_untracked()))>"Examiner les règles de combat d’équipe"</button>
    }
}
