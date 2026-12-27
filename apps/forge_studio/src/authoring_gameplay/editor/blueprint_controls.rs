//! Blueprint changes use the same validated preview/apply/history path as actor edits.
use super::{Edit, edit, id};
use forge_core::{EntityId, canonical_json_sha256};
use forge_gameplay::{
    ActorBlueprintDefaults, ActorBlueprintDefinition, ActorBlueprintOverrides, ActorRole,
    CreatorSurface, GameplayDocument,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[derive(Clone, Copy)]
struct DefaultsFields {
    role: RwSignal<String>,
    vitality: RwSignal<String>,
    protection: RwSignal<String>,
    capacity: RwSignal<String>,
    flees: RwSignal<bool>,
}

impl DefaultsFields {
    fn set(self, defaults: &ActorBlueprintDefaults) {
        self.role.set(
            match defaults.role {
                ActorRole::Player => "player",
                ActorRole::Friendly => "friendly",
                ActorRole::Enemy => "enemy",
            }
            .into(),
        );
        self.vitality.set(defaults.max_vitality.to_string());
        self.protection.set(defaults.protection.to_string());
        self.capacity.set(defaults.inventory_capacity.to_string());
        self.flees.set(defaults.flees_danger);
    }

    fn read(self) -> Result<ActorBlueprintDefaults, String> {
        let integer = |value: String| {
            value
                .trim()
                .parse::<u32>()
                .map_err(|_| "Saisir un entier positif ou nul.".to_owned())
        };
        Ok(ActorBlueprintDefaults {
            role: match self.role.get_untracked().as_str() {
                "player" => ActorRole::Player,
                "friendly" => ActorRole::Friendly,
                "enemy" => ActorRole::Enemy,
                _ => return Err("Choisir un rôle disponible.".into()),
            },
            max_vitality: integer(self.vitality.get_untracked())?,
            protection: integer(self.protection.get_untracked())?,
            inventory_capacity: integer(self.capacity.get_untracked())?,
            flees_danger: self.flees.get_untracked(),
        })
    }
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "One selection owns the blueprint form and preview callback"
)]
pub(super) fn BlueprintControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
    selected: RwSignal<String>,
) -> impl IntoView {
    let navigation = super::super::GameplayNavigation::context();
    let document = move || {
        state
            .get()
            .and_then(|s| s.zone_head)
            .and_then(|h| h.corrections.gameplay.map(|d| *d))
    };
    let blueprint = navigation.character_model;
    let name = RwSignal::new("Nouveau modèle".to_owned());
    let restore = RwSignal::new("all".to_owned());
    let fields = DefaultsFields {
        role: RwSignal::new("enemy".to_owned()),
        vitality: RwSignal::new("100".to_owned()),
        protection: RwSignal::new("0".to_owned()),
        capacity: RwSignal::new("0".to_owned()),
        flees: RwSignal::new(true),
    };
    let definition = move || {
        document().and_then(|d| {
            d.actor_blueprints().and_then(|library| {
                library
                    .definitions
                    .iter()
                    .find(|b| b.id.to_string() == blueprint.get())
                    .cloned()
            })
        })
    };
    let draft_notice = super::draft::bind(
        "editor.blueprint_controls.1",
        move || {
            let selected = blueprint.get();
            let source = super::draft::records(state, &selected);
            (selected, source)
        },
        vec![
            super::draft::Field::new(name),
            super::draft::Field::new(fields.role),
            super::draft::Field::new(fields.vitality),
            super::draft::Field::new(fields.protection),
            super::draft::Field::new(fields.capacity),
            super::draft::Field::new(fields.flees),
        ],
        move || {
            if let Some(current) = definition() {
                name.set(current.name);
                fields.set(&current.defaults);
            }
        },
    );
    let definition_send = draft_notice.submitter(send);
    let new_definition_send = draft_notice.submitter_for(send, &[0]);

    let disabled = move || {
        busy.get()
            || state
                .get()
                .is_none_or(|s| s.zone_head.is_none() || s.playtest_hash.is_some())
    };
    view! {
        <Show when=move ||document().is_some_and(|d|d.surface_visible(CreatorSurface::Blueprints))>
            <details class="creator-blueprints"><summary id="gameplay-character-models">"Modèles de personnage"</summary>
                <fieldset disabled=disabled><super::draft::DraftNotice notice=draft_notice/>
                    <label>"Personnage à lier ou à utiliser comme point de départ"<select prop:value=move ||selected.get() on:change=move |e|selected.set(event_target_value(&e))>
                        <option value="">"Choisir un personnage"</option>
                        {move ||document().map(|d|d.actors.into_iter().map(|a|view!{
                            <option value=a.id.to_string()>{a.name}</option>
                        }).collect_view())}
                    </select></label>
                    <label>"Modèle de personnage"<select prop:value=move ||blueprint.get() on:change=move |e|blueprint.set(event_target_value(&e))>
                        <option value="">"Choisir un modèle"</option>
                        {move || document().map(|d|d.actor_blueprints().map(|library|library.definitions.iter().map(|b|view!{
                            <option value=b.id.to_string()>{format!("{} · v{}",b.name,b.version)}</option>
                        }).collect_view()))}
                    </select></label>
                    <label>"Nom du modèle"<input prop:value=move ||name.get() on:input=move |e|name.set(event_target_value(&e))/></label>
                    <button on:click=move |_|new_definition_send.run(edit(state.get_untracked(),move |_,source| {
                        let actor = source.actor(id(&selected.get_untracked())?).ok_or("Choisir un personnage")?;
                        let hash = canonical_json_sha256(source).map_err(|e|e.to_string())?;
                        let definition = ActorBlueprintDefinition {
                            id: EntityId::deterministic(format!("blueprint/{}/{hash}",source.area_id)),
                            version: 1, name: name.get_untracked(), defaults: ActorBlueprintDefaults::from_actor(actor),
                        };
                        *source = source.with_actor_blueprint(definition).map_err(|e|e.to_string())?;
                        Ok(())
                    }))>"Prévisualiser la création depuis ce personnage"</button>
                    <Show when=move ||definition().is_some()>
                        <label>"Rôle hérité"<select prop:value=move ||fields.role.get() on:change=move |e|fields.role.set(event_target_value(&e))>
                            <option value="player">"Joueur"</option><option value="friendly">"Allié"</option><option value="enemy">"Ennemi"</option>
                        </select></label>
                        <label>"Vitalité héritée"<input type="number" min="1" max="1000000" prop:value=move ||fields.vitality.get() on:input=move |e|fields.vitality.set(event_target_value(&e))/></label>
                        <label>"Protection héritée"<input type="number" min="0" max="1000000" prop:value=move ||fields.protection.get() on:input=move |e|fields.protection.set(event_target_value(&e))/></label>
                        <label>"Capacité d’inventaire héritée"<input type="number" min="0" max=forge_gameplay::MAX_INVENTORY_UNITS.to_string() prop:value=move ||fields.capacity.get() on:input=move |e|fields.capacity.set(event_target_value(&e))/></label>
                        <label><input type="checkbox" prop:checked=move ||fields.flees.get() on:change=move |e|fields.flees.set(event_target_checked(&e))/>"Fuir le danger par défaut"</label>
                        <BlueprintModelImpact state=state model=blueprint fields=fields/>
                        <CharacterModelUses state=state model=blueprint/>
                        <p>"La révision met à jour les valeurs héritées. Les réglages propres à chaque personnage sont conservés. Une modification des statistiques peut rendre une sauvegarde incompatible."</p>
                        <button on:click=move |_|definition_send.run(edit(state.get_untracked(),move |_,source| {
                            let selected = id(&blueprint.get_untracked())?;
                            let mut revised = source.actor_blueprints().and_then(|l|l.definitions.iter().find(|b|b.id == selected)).cloned().ok_or("Sélectionner un modèle existant.")?;
                            revised.version = revised.version.checked_add(1).ok_or("Version maximale atteinte")?;
                            revised.name = name.get_untracked();
                            revised.defaults = fields.read()?;
                            *source = source.with_actor_blueprint(revised).map_err(|e|e.to_string())?;
                            Ok(())
                        }))>"Prévisualiser la révision du modèle"</button>
                        <p>"Le nouveau lien reprend les statistiques du modèle et conserve l’identité et la position du personnage."</p>
                        <button on:click=move |_|send.run(edit(state.get_untracked(),move |_,source| {
                            *source = source.with_actor_blueprint_binding(id(&selected.get_untracked())?,id(&blueprint.get_untracked())?,ActorBlueprintOverrides::default()).map_err(|e|e.to_string())?;
                            Ok(())
                        }))>"Prévisualiser le lien au modèle"</button>
                        <button on:click=move |_|send.run(edit(state.get_untracked(),move |_,source| {
                            let selected = id(&blueprint.get_untracked())?;
                            *source = source.without_actor_blueprint(selected).map_err(|error| {
                                if source.actor_blueprints().is_some_and(|library|
                                    library.bindings.iter().any(|binding| binding.blueprint == selected))
                                {
                                    "Ce modèle est utilisé par des personnages. Détachez-les d’abord.".into()
                                } else {
                                    error.to_string()
                                }
                            })?;
                            Ok(())
                        }))>"Prévisualiser la suppression du modèle inutilisé"</button>
                    </Show>
                    <BlueprintValueOrigins state=state selected=selected send=send/>
                    <fieldset disabled=move || !document().is_some_and(|d| {
                        id(&selected.get()).ok().is_some_and(|actor| d.actor_blueprints()
                            .is_some_and(|library| library.bindings.iter().any(|b| b.actor == actor)))
                    })>
                    <legend>"Héritage du personnage sélectionné"</legend>
                    <label>"Rétablir l’héritage"<select prop:value=move ||restore.get() on:change=move |e|restore.set(event_target_value(&e))>
                        <option value="all">"Tous les champs"</option><option value="role">"Rôle"</option><option value="vitality">"Vitalité"</option><option value="protection">"Protection"</option><option value="capacity">"Inventaire"</option><option value="flees">"Fuite"</option>
                    </select></label>
                    <button on:click=move |_|send.run(edit(state.get_untracked(),move |_,source| {
                        let actor = id(&selected.get_untracked())?;
                        let mut overrides = source.actor_blueprints().and_then(|l|l.bindings.iter().find(|b|b.actor == actor)).ok_or("Choisir un personnage lié à un modèle.")?.overrides.clone();
                        match restore.get_untracked().as_str() {
                            "all" => overrides = ActorBlueprintOverrides::default(),
                            "role" => overrides.role = None, "vitality" => overrides.max_vitality = None,
                            "protection" => overrides.protection = None, "capacity" => overrides.inventory_capacity = None,
                            "flees" => overrides.flees_danger = None, _ => return Err("Choisir un champ".into()),
                        }
                        *source = source.with_actor_blueprint_overrides(actor,overrides).map_err(|e|e.to_string())?;
                        Ok(())
                    }))>"Examiner le retour aux valeurs héritées"</button>
                    <button on:click=move |_|send.run(edit(state.get_untracked(),move |_,source| {
                        *source = source.without_actor_blueprint_binding(id(&selected.get_untracked())?).map_err(|e|e.to_string())?;
                        Ok(())
                    }))>"Examiner le détachement en conservant les statistiques"</button>
                    </fieldset>
                </fieldset>
            </details>
        </Show>
    }
}

#[path = "blueprint_values.rs"]
mod blueprint_values;
use blueprint_values::{BlueprintField, counted};

#[component]
fn BlueprintModelImpact(
    state: RwSignal<Option<AuthoringState>>,
    model: RwSignal<String>,
    fields: DefaultsFields,
) -> impl IntoView {
    let impact = Memo::new(move |_| {
        // Track the draft fields before parsing them without subscriptions.
        let _draft = (
            fields.role.get(),
            fields.vitality.get(),
            fields.protection.get(),
            fields.capacity.get(),
            fields.flees.get(),
        );
        let after = fields.read().ok()?;
        let model = id(&model.get()).ok()?;
        state.with(|current| {
            let source = super::super::navigation::gameplay_source(current.as_ref())?;
            let library = source.actor_blueprints()?;
            let definition = library.definitions.iter().find(|item| item.id == model)?;
            let bindings = library
                .bindings
                .iter()
                .filter(|item| item.blueprint == model)
                .map(|item| item.overrides.clone())
                .collect::<Vec<_>>();
            Some((
                bindings.len(),
                blueprint_values::impact(&definition.defaults, &after, &bindings),
            ))
        })
    });
    view! {
        <section aria-label="Effets de la révision">
            <h3>"Effets de la révision"</h3>
            {move || match impact.get() {
                Some((linked, impact)) => view! {
                    <p>{format!("{} · {} · {}",
                        counted(linked, "personnage lié", "personnages liés"),
                        counted(impact.affected, "personnage modifié", "personnages modifiés"),
                        counted(impact.protected_fields, "valeur locale conservée", "valeurs locales conservées"))}</p>
                    <ul>{impact.fields.into_iter().map(|(field, inherited, protected)| view! {
                        <li>{format!("{} · {} · {}", field.label(),
                            counted(inherited, "valeur héritée modifiée", "valeurs héritées modifiées"),
                            counted(protected, "valeur locale conservée", "valeurs locales conservées"))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
                None => view! { <p>"Vérifier les valeurs du modèle pour calculer les effets."</p> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn BlueprintValueOrigins(
    state: RwSignal<Option<AuthoringState>>,
    selected: RwSignal<String>,
    send: Callback<Edit>,
) -> impl IntoView {
    let linked = Memo::new(move |_| {
        let actor = id(&selected.get()).ok()?;
        state.with(|current| {
            let source = super::super::navigation::gameplay_source(current.as_ref())?;
            let library = source.actor_blueprints()?;
            let binding = library
                .bindings
                .iter()
                .find(|binding| binding.actor == actor)?;
            let model = library
                .definitions
                .iter()
                .find(|model| model.id == binding.blueprint)?;
            Some((
                model.name.clone(),
                model.version,
                model.defaults.clone(),
                binding.overrides.clone(),
            ))
        })
    });
    view! {
        <Show when=move || linked.get().is_some()>
            <section aria-label="Valeurs du personnage lié">
                {move || linked.get().map(|(name, version, defaults, overrides)| {
                    let effective = overrides.resolve(&defaults);
                    view! {
                        <h3>{format!("{name} · version {version}")}</h3>
                        <dl>{BlueprintField::ALL.into_iter().map(|field| {
                            let local = field.is_local(&overrides);
                            let origin = if local { "Local" } else { "Hérité" };
                            let value = field.value(&effective);
                            let model_value = field.value(&defaults);
                            view! {
                                <dt>{field.label()}</dt>
                                <dd>
                                    <span>{format!("{value} · {origin} · modèle {model_value}")}</span>
                                    <Show when=move || !local>
                                        <button type="button" on:click=move |_| send.run(edit(
                                            state.get_untracked(),
                                            move |_, source| {
                                                let actor = id(&selected.get_untracked())?;
                                                let library = source.actor_blueprints().ok_or("Aucun modèle lié.")?;
                                                let binding = library.bindings.iter().find(|b| b.actor == actor)
                                                    .ok_or("Choisir un personnage lié à un modèle.")?;
                                                let model = library.definitions.iter().find(|m| m.id == binding.blueprint)
                                                    .ok_or("Modèle absent.")?;
                                                let mut overrides = binding.overrides.clone();
                                                field.pin(&mut overrides, &model.defaults);
                                                *source = source.with_actor_blueprint_overrides(actor, overrides)
                                                    .map_err(|error| error.to_string())?;
                                                Ok(())
                                            },
                                        ))>{format!("Conserver localement · {}", field.label())}</button>
                                    </Show>
                                </dd>
                            }
                        }).collect_view()}</dl>
                    }
                })}
            </section>
        </Show>
    }
}

#[component]
fn CharacterModelUses(
    state: RwSignal<Option<AuthoringState>>,
    model: RwSignal<String>,
) -> impl IntoView {
    let navigation = super::super::GameplayNavigation::context();
    let actors = Memo::new(move |_| {
        let model = id(&model.get()).ok()?;
        state.with(|current| {
            let source = super::super::navigation::gameplay_source(current.as_ref())?;
            let library = source.actor_blueprints()?;
            Some(
                library
                    .bindings
                    .iter()
                    .filter(|binding| binding.blueprint == model)
                    .filter_map(|binding| {
                        let actor = source.actor(binding.actor)?;
                        Some((
                            actor.id,
                            actor.name.clone(),
                            override_summary(&binding.overrides),
                        ))
                    })
                    .collect::<Vec<_>>(),
            )
        })
    });
    view! {
        <section class="gameplay-character-model-uses" aria-label="Personnages liés">
            <h3>"Personnages liés sur cette carte"</h3>
            {move || {
                let uses = actors.get().unwrap_or_default();
                if uses.is_empty() {
                    return view! { <p>"Aucun personnage lié à ce modèle sur cette carte."</p> }.into_any();
                }
                view! { <ul>{uses.into_iter().map(|(actor, name, summary)| {
                    view! {
                        <li>
                            <button type="button" on:click=move |_| state.with_untracked(|current| {
                                if let Some(source) = super::super::navigation::gameplay_source(current.as_ref()) {
                                    navigation.open_actor(source, actor);
                                }
                            })>{name}</button>
                            <span>{summary}</span>
                        </li>
                    }
                }).collect_view()}</ul> }.into_any()
            }}
        </section>
    }
}

fn override_summary(overrides: &ActorBlueprintOverrides) -> String {
    let fields = [
        (overrides.role.is_some(), "rôle"),
        (overrides.max_vitality.is_some(), "vitalité"),
        (overrides.protection.is_some(), "protection"),
        (overrides.inventory_capacity.is_some(), "inventaire"),
        (overrides.flees_danger.is_some(), "réaction au danger"),
    ];
    let fields = fields
        .iter()
        .filter_map(|(custom, field)| custom.then_some(*field))
        .collect::<Vec<_>>();
    if fields.is_empty() {
        "Valeurs du modèle".into()
    } else {
        format!("Réglages propres · {}", fields.join(", "))
    }
}

#[component]
pub(super) fn OpenActorModel(
    state: RwSignal<Option<AuthoringState>>,
    actor: EntityId,
) -> impl IntoView {
    let navigation = super::super::GameplayNavigation::context();
    view! {
        <Show when=move || state.with(|current| {
            super::super::navigation::gameplay_source(current.as_ref())
                .and_then(|source| linked_model_name(source, actor)).is_some()
        })>
            <button type="button" on:click=move |_| state.with_untracked(|current| {
                if let Some(source) = super::super::navigation::gameplay_source(current.as_ref()) {
                    navigation.open_actor_model(source, actor);
                }
            })>{move || state.with(|current| {
                super::super::navigation::gameplay_source(current.as_ref())
                    .and_then(|source| linked_model_name(source, actor))
                    .map(|name| format!("Ouvrir son modèle · {name}"))
            })}</button>
        </Show>
    }
}

fn linked_model_name(source: &GameplayDocument, actor: EntityId) -> Option<String> {
    if !source.surface_visible(CreatorSurface::Blueprints) {
        return None;
    }
    let library = source.actor_blueprints()?;
    let binding = library
        .bindings
        .iter()
        .find(|binding| binding.actor == actor)?;
    library
        .definitions
        .iter()
        .find(|definition| definition.id == binding.blueprint)
        .map(|definition| definition.name.clone())
}
