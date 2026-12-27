//! Nodes and choices retain identities; every change goes through shared preview.
use super::{Edit, edit, id};
use forge_core::{EntityId, canonical_json_sha256};
use forge_gameplay::{
    Condition, CreatorSurface, DialogueChoice, DialogueEffect, DialogueNode, GameplayDocument,
    NarrativeValue, QuestStatus,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[derive(Clone, Copy)]
struct Fields {
    dialogue: RwSignal<String>,
    node: RwSignal<String>,
    choice: RwSignal<String>,
    reply: RwSignal<String>,
    text: RwSignal<String>,
    next: RwSignal<String>,
    condition: RwSignal<String>,
    reference: RwSignal<String>,
    subject: RwSignal<String>,
    comparison: RwSignal<String>,
    value: RwSignal<String>,
    effect: RwSignal<String>,
    effect_mode: RwSignal<String>,
    effect_reference: RwSignal<String>,
    effect_value: RwSignal<String>,
    solution: RwSignal<String>,
}

#[derive(Clone, Copy)]
enum GraphCommand {
    RetouchNode,
    SetStart,
    RemoveNode,
    RemoveChoice,
}

impl Fields {
    fn condition(self, document: &GameplayDocument) -> Result<Condition, String> {
        let reference = self.reference.get_untracked();
        Ok(match self.condition.get_untracked().as_str() {
            "always" => Condition::Always,
            "variable" => {
                let variable = id(&reference)?;
                Condition::Variable {
                    variable,
                    comparison: super::variable_value_field::parse_comparison(
                        &self.comparison.get_untracked(),
                    )?,
                    value: variable_value(document, variable, &self.value.get_untracked())?,
                }
            }
            "quest_active" => Condition::Quest {
                quest: id(&reference)?,
                status: QuestStatus::Active,
            },
            "quest_return" => {
                let quest = document
                    .quest(id(&reference)?)
                    .ok_or("Choisir la quête dont le joueur rapporte l’objet.")?;
                Condition::All {
                    conditions: vec![
                        Condition::Quest {
                            quest: quest.id,
                            status: QuestStatus::Active,
                        },
                        Condition::HasItem {
                            item: quest.required_item,
                            quantity: quest.required_quantity,
                        },
                    ],
                }
            }
            "quest_completed" => Condition::Quest {
                quest: id(&reference)?,
                status: QuestStatus::Completed,
            },
            "quest_available" => Condition::Quest {
                quest: id(&reference)?,
                status: QuestStatus::Available,
            },
            "quest_failed" => Condition::Quest {
                quest: id(&reference)?,
                status: QuestStatus::Failed,
            },
            "relation" => {
                Condition::Relation {
                    observer: id(&reference)?,
                    subject: if self.subject.get_untracked().is_empty() {
                        document.player
                    } else {
                        id(&self.subject.get_untracked())?
                    },
                    comparison: super::variable_value_field::parse_comparison(
                        &self.comparison.get_untracked(),
                    )?,
                    threshold: self.value.get_untracked().trim().parse().map_err(|_| {
                        "Saisir un seuil entier entre −100 et 100 points.".to_owned()
                    })?,
                }
            }
            "exclusive_item" => {
                let present = id(&reference)?;
                let absent = id(&self.subject.get_untracked())?;
                if present == absent
                    || document.item(present).is_none()
                    || document.item(absent).is_none()
                {
                    return Err("Choisissez deux objets différents de cette carte.".into());
                }
                Condition::All {
                    conditions: vec![
                        Condition::HasItem {
                            item: present,
                            quantity: 1,
                        },
                        Condition::LacksItem { item: absent },
                    ],
                }
            }
            "lacks_item" => Condition::LacksItem {
                item: id(&reference)?,
            },
            "actor_defeated" => Condition::ActorDefeated {
                actor: id(&reference)?,
            },
            "object_destroyed" => Condition::ObjectDestroyed {
                object: id(&reference)?,
            },
            "has_item" => Condition::HasItem {
                item: id(&reference)?,
                quantity: self
                    .value
                    .get_untracked()
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "Saisir une quantité entière positive".to_owned())?,
            },
            _ => return Err("Choisir une condition".into()),
        })
    }

    fn effect(self, document: &GameplayDocument) -> Result<Vec<DialogueEffect>, String> {
        let reference = self.effect_reference.get_untracked();
        Ok(match self.effect.get_untracked().as_str() {
            "none" => vec![],
            "variable" => {
                let variable = id(&reference)?;
                vec![DialogueEffect::SetVariable {
                    variable,
                    value: variable_value(document, variable, &self.effect_value.get_untracked())?,
                }]
            }
            "accept" => vec![DialogueEffect::AcceptQuest {
                quest: id(&reference)?,
            }],
            "complete" => vec![DialogueEffect::CompleteQuest {
                quest: id(&reference)?,
            }],
            "solution" => vec![DialogueEffect::CompleteQuestSolution {
                quest: id(&reference)?,
                solution: id(&self.solution.get_untracked())?,
            }],
            "fail" => vec![DialogueEffect::FailQuest {
                quest: id(&reference)?,
            }],
            "open_door" | "close_door" => vec![DialogueEffect::SetDoor {
                object: id(&reference)?,
                open: self.effect.get_untracked() == "open_door",
            }],
            _ => return Err("Choisir un effet".into()),
        })
    }

    fn preview(self, state: Option<AuthoringState>, add_node: bool) -> Edit {
        edit(state, move |_, document| {
            let dialogue_id = id(&self.dialogue.get_untracked())?;
            let mut dialogue = document
                .dialogue(dialogue_id)
                .cloned()
                .ok_or("Choisir un dialogue courant".to_owned())?;
            let hash = canonical_json_sha256(document).map_err(|error| error.to_string())?;
            if add_node {
                dialogue.nodes.push(DialogueNode {
                    id: EntityId::deterministic(format!("dialogue-node/{dialogue_id}/{hash}")),
                    text: self.reply.get_untracked(),
                    choices: vec![],
                });
            } else {
                let node_id = id(&self.node.get_untracked())?;
                let node = dialogue
                    .nodes
                    .iter_mut()
                    .find(|node| node.id == node_id)
                    .ok_or("Choisir un nœud courant".to_owned())?;
                node.text = self.reply.get_untracked();
                let choice_id = self.choice.get_untracked();
                let choice_id = if choice_id.is_empty() {
                    EntityId::deterministic(format!("dialogue-choice/{node_id}/{hash}"))
                } else {
                    id(&choice_id)?
                };
                let previous = node.choices.iter().find(|entry| entry.id == choice_id);
                let condition = if self.condition.get_untracked() == "keep" {
                    previous.map_or(Condition::Always, |choice| choice.condition.clone())
                } else {
                    self.condition(document)?
                };
                let effects = if self.effect.get_untracked() == "keep" {
                    previous.map_or_else(Vec::new, |choice| choice.effects.clone())
                } else if self.effect_mode.get_untracked() == "append" {
                    let mut effects =
                        previous.map_or_else(Vec::new, |choice| choice.effects.clone());
                    effects.extend(self.effect(document)?);
                    effects
                } else {
                    self.effect(document)?
                };
                let next = self.next.get_untracked();
                let candidate = DialogueChoice {
                    id: choice_id,
                    text: self.text.get_untracked(),
                    condition,
                    effects,
                    next: if next.is_empty() {
                        None
                    } else {
                        Some(id(&next)?)
                    },
                };
                if let Some(current) = node.choices.iter_mut().find(|entry| entry.id == choice_id) {
                    *current = candidate;
                } else {
                    node.choices.push(candidate);
                }
            }
            *document = document
                .with_dialogue_definition(dialogue)
                .map_err(|error| error.to_string())?;
            Ok(())
        })
    }
    fn command(self, state: Option<AuthoringState>, command: GraphCommand) -> Edit {
        edit(state, move |_, source| {
            let dialogue_id = id(&self.dialogue.get_untracked())?;
            let node_id = id(&self.node.get_untracked())?;
            let mut dialogue = source
                .dialogue(dialogue_id)
                .cloned()
                .ok_or("Choisir un dialogue courant".to_owned())?;
            if !dialogue.nodes.iter().any(|node| node.id == node_id) {
                return Err("Choisir un nœud courant".into());
            }
            match command {
                GraphCommand::SetStart => dialogue.start = node_id,
                GraphCommand::RemoveNode => {
                    if dialogue.start == node_id {
                        return Err(
                            "Choisir un autre nœud initial avant de retirer celui-ci.".into()
                        );
                    }
                    if dialogue
                        .nodes
                        .iter()
                        .filter(|node| node.id != node_id)
                        .flat_map(|node| &node.choices)
                        .any(|choice| choice.next == Some(node_id))
                    {
                        return Err(
                            "Retoucher les choix qui mènent à ce nœud avant de le retirer.".into(),
                        );
                    }
                    dialogue.nodes.retain(|node| node.id != node_id);
                }
                GraphCommand::RetouchNode => {
                    dialogue
                        .nodes
                        .iter_mut()
                        .find(|node| node.id == node_id)
                        .ok_or("Nœud absent")?
                        .text = self.reply.get_untracked();
                }
                GraphCommand::RemoveChoice => {
                    let choice = id(&self.choice.get_untracked())?;
                    let node = dialogue
                        .nodes
                        .iter_mut()
                        .find(|node| node.id == node_id)
                        .ok_or("Nœud absent")?;
                    if !node.choices.iter().any(|entry| entry.id == choice) {
                        return Err("Choisir un choix courant".into());
                    }
                    node.choices.retain(|entry| entry.id != choice);
                }
            }
            *source = source
                .with_dialogue_definition(dialogue)
                .map_err(|error| error.to_string())?;
            Ok(())
        })
    }
}

pub(super) fn variable_value(
    document: &GameplayDocument,
    variable: EntityId,
    value: &str,
) -> Result<NarrativeValue, String> {
    let initial = &document
        .narrative
        .as_ref()
        .and_then(|narrative| narrative.variable(variable))
        .ok_or("Choisir une variable courante".to_owned())?
        .initial;
    super::variable_value_field::parse_value(initial, value)
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "A node/choice form shares its atomic preview callback"
)]
pub(super) fn DialogueControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    let navigation = super::super::navigation::GameplayNavigation::context();
    let documents = use_context::<crate::authoring_documents::DocumentNavigation>();
    let fields = Fields {
        dialogue: navigation.dialogue,
        node: navigation.node,
        choice: navigation.choice,
        reply: RwSignal::new("Nouvelle réplique".into()),
        text: RwSignal::new("Nouveau choix".into()),
        next: RwSignal::new(String::new()),
        condition: RwSignal::new("always".into()),
        reference: RwSignal::new(String::new()),
        subject: RwSignal::new(String::new()),
        comparison: RwSignal::new("equal".into()),
        value: RwSignal::new("true".into()),
        effect: RwSignal::new("none".into()),
        effect_mode: RwSignal::new("replace".into()),
        effect_reference: RwSignal::new(String::new()),
        effect_value: RwSignal::new("true".into()),
        solution: RwSignal::new(String::new()),
    };
    let document = move || {
        state
            .get()
            .and_then(|state| state.zone_head)
            .and_then(|head| head.corrections.gameplay.map(|document| *document))
    };
    let graph = move || {
        document().and_then(|document| {
            id(&fields.dialogue.get())
                .ok()
                .and_then(|id| document.dialogue(id).cloned())
        })
    };
    let selected_choice = move || {
        let node = id(&fields.node.get()).ok()?;
        let choice = id(&fields.choice.get()).ok()?;
        graph()?
            .nodes
            .into_iter()
            .find(|entry| entry.id == node)?
            .choices
            .into_iter()
            .find(|entry| entry.id == choice)
    };
    let node_notice = super::draft::bind(
        "editor.dialogue_controls.1",
        move || {
            let key = format!("{}|{}", fields.dialogue.get(), fields.node.get());
            (
                key,
                serde_json::to_value(
                    graph()
                        .and_then(|dialogue| {
                            id(&fields.node.get()).ok().and_then(|id| {
                                dialogue.nodes.into_iter().find(|node| node.id == id)
                            })
                        })
                        .map(|node| node.text),
                )
                .unwrap_or_default(),
            )
        },
        vec![super::draft::Field::new(fields.reply)],
        move || {
            if let Some(node) = graph().and_then(|dialogue| {
                id(&fields.node.get())
                    .ok()
                    .and_then(|id| dialogue.nodes.into_iter().find(|node| node.id == id))
            }) {
                fields.reply.set(node.text);
            }
        },
    );
    let choice_notice = super::draft::bind(
        "editor.dialogue_controls.2",
        move || {
            let key = format!(
                "{}|{}|{}",
                fields.dialogue.get(),
                fields.node.get(),
                fields.choice.get()
            );
            (
                key,
                serde_json::to_value(
                    graph()
                        .and_then(|dialogue| {
                            id(&fields.node.get()).ok().and_then(|id| {
                                dialogue.nodes.into_iter().find(|node| node.id == id)
                            })
                        })
                        .and_then(|node| {
                            id(&fields.choice.get()).ok().and_then(|id| {
                                node.choices.into_iter().find(|choice| choice.id == id)
                            })
                        }),
                )
                .unwrap_or_default(),
            )
        },
        vec![
            super::draft::Field::new(fields.text),
            super::draft::Field::new(fields.next),
            super::draft::Field::new(fields.condition),
            super::draft::Field::new(fields.reference),
            super::draft::Field::new(fields.subject),
            super::draft::Field::new(fields.comparison),
            super::draft::Field::new(fields.value),
            super::draft::Field::new(fields.effect),
            super::draft::Field::new(fields.effect_mode),
            super::draft::Field::new(fields.effect_reference),
            super::draft::Field::new(fields.effect_value),
            super::draft::Field::new(fields.solution),
        ],
        move || {
            if let Some(choice) = graph()
                .and_then(|dialogue| {
                    id(&fields.node.get())
                        .ok()
                        .and_then(|id| dialogue.nodes.into_iter().find(|node| node.id == id))
                })
                .and_then(|node| {
                    id(&fields.choice.get())
                        .ok()
                        .and_then(|id| node.choices.into_iter().find(|choice| choice.id == id))
                })
            {
                fields.text.set(choice.text);
                fields.next.set(
                    choice
                        .next
                        .map_or_else(String::new, |next| next.to_string()),
                );
                fields.condition.set("keep".into());
                fields.effect.set("keep".into());
            } else {
                fields.text.set("Nouveau choix".into());
                fields.next.set(String::new());
                fields.condition.set("always".into());
                fields.effect.set("none".into());
            }
        },
    );
    let node_send = node_notice.submitter(send);
    let graph_send = choice_notice.submitter(node_send);

    let drafts = expect_context::<crate::authoring_controls::DraftRegistry>();
    let profile_visible =
        move || document().is_some_and(|source| source.surface_visible(CreatorSurface::Dialogues));
    let disabled = move || {
        !profile_visible()
            || busy.get()
            || state
                .get()
                .is_none_or(|state| state.zone_head.is_none() || state.playtest_hash.is_some())
    };
    view! {
        <Show when=move || profile_visible() || drafts.is_dirty_for(&["editor.dialogue_controls."])>
            <Show when=move || !profile_visible()><p role="status">"Brouillon conservé en lecture seule. Réactivez cet outil dans le profil pour le modifier."</p></Show>
            <details class="creator-dialogue-graph" open=move ||documents.is_some_and(|documents|documents.active.get()==crate::authoring_documents::DocumentKind::Dialogue)><summary>"Dialogue"</summary>
            <h2 id="gameplay-dialogue-heading" tabindex="-1">{move ||document().zip(id(&fields.dialogue.get()).ok()).map_or_else(||"Choisir un dialogue".into(),|(document,id)|super::super::navigation::dialogue_name(&document,id))}</h2>
            <fieldset disabled=disabled><super::draft::DraftNotice notice=node_notice/><super::draft::DraftNotice notice=choice_notice/>
                <div class="dialogue-workspace">
                <section class="dialogue-plan" aria-labelledby="gameplay-dialogue-plan-heading">
                <h3 id="gameplay-dialogue-plan-heading">"Répliques et choix"</h3>
                <div class="dialogue-plan-tools">
                <label>"Dialogue"<select prop:value=move ||fields.dialogue.get() on:change=move |event|{
                    let value=event_target_value(&event);
                    if let (Ok(id),Some(document))=(id(&value),document()){navigation.open_dialogue(&document,id);}else{fields.dialogue.set(value);fields.node.set(String::new());fields.choice.set(String::new());}
                }>
                    <option value="">"Choisir un dialogue"</option>{move ||document().map(|document|document.dialogues.iter().map(|dialogue| {
                        let name=super::super::navigation::dialogue_name(&document,dialogue.id);
                        view!{<option value=dialogue.id.to_string()>{name}</option>}
                    }).collect_view())}
                </select></label>
                <button type="button" disabled=move ||!navigation.can_back_node() on:click=move |_|navigation.back_node()>"Revenir à la réplique précédente"</button>
                </div>
                {move || {
                    let source=document()?;
                    let dialogue=graph()?;
                    let diagnostics=forge_gameplay::analyze_dialogue_in(&source,&dialogue);
                    if diagnostics.is_empty() {return None;}
                    Some(view!{<section aria-label="Vérification du dialogue">
                        <h3>"Vérification du dialogue"</h3>
                        <ul>{diagnostics.into_iter().map(|diagnostic| {
                            use forge_gameplay::DialogueDiagnosticKind as Kind;
                            let message=match diagnostic.kind {
                                Kind::MissingStart=>"Réplique de début absente",
                                Kind::MissingDestination=>"Destination du choix absente",
                                Kind::MissingReference=>"Référence de condition ou d’effet absente",
                                Kind::UnreachableNode=>"Réplique inaccessible depuis le début",
                                Kind::ClosedCycle=>"Cycle sans sortie",
                                Kind::ConditionalExit=>"Sortie du cycle dépendante d’une condition",
                            };
                            let node=dialogue.nodes.iter().find(|node|node.id==diagnostic.node);
                            let context=node.map(|node|node.text.chars().take(64).collect::<String>());
                            let label=context.map_or_else(||message.to_owned(),|text|format!("{message} · {text}"));
                            let can_navigate=node.is_some();
                            let current=source.clone();
                            view!{<li><button type="button" disabled=!can_navigate on:click=move |_| {
                                navigation.follow_node(diagnostic.node,&current);
                                if let Some(choice)=diagnostic.choice {fields.choice.set(choice.to_string());}
                            }>{label}</button></li>}
                        }).collect_view()}</ul>
                    </section>})
                }}
                <ol class="dialogue-outline" aria-label="Répliques et choix">{move ||graph().map(|dialogue| {
                    let names=dialogue.nodes.iter().map(|node|(node.id,node.text.clone())).collect::<std::collections::BTreeMap<_,_>>();
                    let start=dialogue.start;
                    dialogue.nodes.into_iter().map(|node| {
                    let node_id=node.id;
                    let links=node.choices.iter().map(|choice| {
                        let destination=choice.next.map_or_else(||"Fin du dialogue".into(),|id|names.get(&id).cloned().unwrap_or_else(||"Référence absente".into()));
                        (choice.clone(),destination)
                    }).collect::<Vec<_>>();
                    let title=if node_id==start {format!("{} · Début",node.text)} else {node.text};
                    view!{<li class:selected=move ||fields.node.get()==node_id.to_string()><button type="button" aria-controls="gameplay-dialogue-properties" aria-pressed=move ||(fields.node.get()==node_id.to_string()).to_string() on:click=move |_|{if let Some(source)=document(){navigation.follow_node(node_id,&source);}}><span class="dialogue-outline-text">{title}</span></button><ul>{links.into_iter().map(|(choice,destination)| {
                        let choice_id=choice.id;
                        let next=choice.next;
                        let quests=super::super::navigation::choice_quests(&choice);
                        let doors=crate::authoring_gameplay_links::choice_doors(&choice);
                        let variables=crate::authoring_gameplay_links::choice_variables(&choice);
                        let next_missing=next.is_some_and(|id|!names.contains_key(&id));
                        view!{<li><button type="button" aria-controls="gameplay-dialogue-properties" aria-pressed=move ||(fields.node.get()==node_id.to_string() && fields.choice.get()==choice_id.to_string()).to_string() on:click=move |_| {fields.node.set(node_id.to_string());fields.choice.set(choice_id.to_string());super::super::navigation::focus("gameplay-dialogue-choice");}><span class="dialogue-outline-text">{choice.text}</span></button>
                            <button type="button" disabled=next.is_none() || next_missing on:click=move |_| {fields.node.set(node_id.to_string());fields.choice.set(choice_id.to_string());if let (Some(next),Some(source))=(next,document()){navigation.follow_node(next,&source);}}>{format!("Aller à : {destination}")}</button>
                            {quests.into_iter().map(|quest| {
                                let name=document().and_then(|document|document.quest(quest).map(|quest|quest.name.clone()));
                                let missing=name.is_none();
                                view!{<button type="button" disabled=missing on:click=move |_| {fields.node.set(node_id.to_string());fields.choice.set(choice_id.to_string());if let Some(source)=document(){navigation.open_quest(&source,quest,true);}}>{name.map_or_else(||"Quête liée absente · corriger ce choix".into(),|name|format!("Ouvrir la quête : {name}"))}</button>}
                            }).collect_view()}
                            {doors.into_iter().filter_map(|door| {
                                let source=document()?;
                                let label=format!("Ouvrir la porte : {}",crate::authoring_gameplay_links::door_label(&source,door)?);
                                let available=source.surface_visible(CreatorSurface::Objects);
                                Some(view!{<button type="button" disabled=!available on:click=move |_| {
                                    fields.node.set(node_id.to_string()); fields.choice.set(choice_id.to_string());
                                    if let Some(source)=document(){navigation.open_door_from_reply(&source,door);}
                                }>{label}</button>})
                            }).collect_view()}
                            {variables.into_iter().map(|(variable,condition,effect)| {
                                let source=document();
                                let name=source.as_ref().and_then(|source|source.narrative.as_ref()?.variable(variable).map(|v|v.name.clone()));
                                let available=name.is_some() && source.as_ref().is_some_and(|s|s.surface_visible(CreatorSurface::Dialogues));
                                let usage=match (condition,effect) {(true,true)=>"condition et effet",(true,false)=>"condition",_=>"effet"};
                                let label=name.map_or_else(||"Variable absente · corriger ce choix".into(),|name|format!("Ouvrir la variable : {name} · {usage}"));
                                view!{<button type="button" disabled=!available on:click=move |_| {
                                    fields.node.set(node_id.to_string()); fields.choice.set(choice_id.to_string());
                                    if let Some(source)=document(){navigation.open_variable_from_reply(&source,variable);}
                                }>{label}</button>}
                            }).collect_view()}
                        </li>}
                    }).collect_view()}</ul></li>}
                }).collect_view()})}</ol>
                </section>
                <section id="gameplay-dialogue-properties" class="dialogue-properties" aria-labelledby="gameplay-dialogue-properties-heading">
                <h3 id="gameplay-dialogue-properties-heading">"Réplique et choix"</h3>
                <label>"Réplique"<textarea id="gameplay-dialogue-reply" prop:value=move ||fields.reply.get() on:input=move |event|fields.reply.set(event_target_value(&event))/></label>
                <button on:click=move |_|node_send.run(fields.preview(state.get_untracked(),true))>"Examiner un nouveau nœud"</button>
                <button on:click=move |_|node_send.run(fields.command(state.get_untracked(),GraphCommand::RetouchNode))>"Examiner la réplique seule"</button>
                <button on:click=move |_|send.run(fields.command(state.get_untracked(),GraphCommand::SetStart))>"Examiner ce nœud comme début"</button>
                <button on:click=move |_|send.run(fields.command(state.get_untracked(),GraphCommand::RemoveNode))>"Examiner la suppression du nœud"</button>
                <label>"Choix à remplacer"<select id="gameplay-dialogue-choice" prop:value=move ||fields.choice.get() on:change=move |event|fields.choice.set(event_target_value(&event))>
                    <option value="">"Créer un nouveau choix"</option>{move ||graph().and_then(|dialogue|id(&fields.node.get()).ok().and_then(|id|dialogue.nodes.into_iter().find(|node|node.id==id))).map(|node|node.choices.into_iter().map(|choice|view!{<option value=choice.id.to_string()>{choice.text}</option>}).collect_view())}
                </select></label>
                <button on:click=move |_|send.run(fields.command(state.get_untracked(),GraphCommand::RemoveChoice))>"Examiner la suppression du choix"</button>
                <p>"La retouche conserve l’identité du choix. Gardez la condition et les effets pour modifier uniquement le texte ou les liens."</p>
                {move ||document().zip(selected_choice()).map(|(document,choice)| {
                    let condition=super::variable_value_field::condition_label(&document,&choice.condition);
                    let effects=choice.effects.iter().map(|effect|super::variable_value_field::effect_label(&document,effect)).collect::<Vec<_>>();
                    view!{<p>{format!("Condition enregistrée : {condition}")}</p><p>{format!("Effets enregistrés, dans l’ordre : {}",if effects.is_empty() {"Aucun".into()} else {effects.join(" ; ")})}</p>}
                })}
                <label>"Texte du choix"<input prop:value=move ||fields.text.get() on:input=move |event|fields.text.set(event_target_value(&event))/></label>
                <label>"Destination"<select prop:value=move ||fields.next.get() on:change=move |event|fields.next.set(event_target_value(&event))><option value="">"Fin du dialogue"</option>{move ||graph().map(|dialogue|dialogue.nodes.into_iter().map(|node|view!{<option value=node.id.to_string()>{node.text}</option>}).collect_view())}</select></label>
                <label>"Condition"<select prop:value=move ||fields.condition.get() on:change=move |event| {
                    let mode=event_target_value(&event);
                    fields.reference.set(String::new());
                    fields.subject.set(String::new());
                    if mode=="relation" {fields.value.set("0".into());}
                    else if mode=="has_item" {fields.value.set("1".into());}
                    fields.condition.set(mode);
                }>
                    <option value="keep">"Garder la condition existante"</option><option value="always">"Toujours"</option><option value="variable">"Variable"</option><option value="relation">"Opinion locale d’un personnage"</option><option value="quest_available">"Quête disponible"</option><option value="quest_active">"Quête active"</option><option value="quest_return">"Quête en cours et objet requis en inventaire"</option><option value="quest_completed">"Quête terminée"</option><option value="quest_failed">"Quête échouée"</option><option value="has_item">"Objet d’inventaire possédé"</option><option value="lacks_item">"Objet absent de l’inventaire"</option><option value="exclusive_item">"Une preuve sans l’autre"</option><option value="actor_defeated">"Personnage vaincu"</option><option value="object_destroyed">"Objet détruit"</option>
                </select></label>
                <Show when=move ||!matches!(fields.condition.get().as_str(),"always"|"keep")>
                <label>{move ||if fields.condition.get()=="relation" {"Personnage observateur"} else {"Référence de la condition"}}<select prop:value=move ||fields.reference.get() on:change=move |event|fields.reference.set(event_target_value(&event))>
                    <option value="">"Choisir une référence"</option>{move ||document().map(|document|condition_options(&document,&fields.condition.get()).into_iter().map(|(id,name)|view!{<option value=id.to_string()>{name}</option>}).collect_view())}
                </select></label>
                </Show>
                <Show when=move ||fields.condition.get()=="quest_return">
                    <p>"La quantité et l’objet à rapporter sont définis dans la quête."</p>
                </Show>
                <Show when=move ||fields.condition.get()=="variable">
                    <super::variable_value_field::ComparisonField value=fields.comparison label="Comparaison de variable"/>
                    <super::variable_value_field::VariableValueField state=state selected=fields.reference value=fields.value label="Valeur de la condition"/>
                </Show>
                <Show when=move ||fields.condition.get()=="relation">
                    <label>"Opinion envers"<select prop:value=move ||fields.subject.get() on:change=move |event|fields.subject.set(event_target_value(&event))>
                        <option value="">"Le joueur de cette carte"</option>{move ||document().map(|document|document.actors.into_iter().filter(|actor|actor.id!=document.player).map(|actor|view!{<option value=actor.id.to_string()>{actor.name}</option>}).collect_view())}
                    </select></label>
                    <super::variable_value_field::ComparisonField value=fields.comparison label="Comparaison de l’opinion"/>
                    <label>"Seuil d’opinion (points)"<input type="number" min=forge_gameplay::MIN_RELATION.to_string() max=forge_gameplay::MAX_RELATION.to_string() step="1" prop:value=move ||fields.value.get() on:input=move |event|fields.value.set(event_target_value(&event))/></label>
                </Show>
                <Show when=move ||fields.condition.get()=="exclusive_item">
                    <label>"Preuve qui doit être absente"<select prop:value=move ||fields.subject.get() on:change=move |event|fields.subject.set(event_target_value(&event))><option value="">"Choisir une autre preuve"</option>{move ||document().map(|document|document.items.into_iter().map(|item|view!{<option value=item.id.to_string()>{item.name}</option>}).collect_view())}</select></label>
                </Show>
                <Show when=move ||fields.condition.get()=="has_item">
                    <label>"Quantité requise"<input type="number" min="1" step="1" prop:value=move ||fields.value.get() on:input=move |event|fields.value.set(event_target_value(&event))/></label>
                </Show>
                <label>"Effet"<select prop:value=move ||fields.effect.get() on:change=move |event|fields.effect.set(event_target_value(&event))><option value="keep">"Garder les effets existants"</option><option value="none">"Aucun"</option><option value="variable">"Affecter une variable"</option><option value="accept">"Accepter une quête"</option><option value="complete">"Terminer une récupération simple"</option><option value="solution">"Résoudre par une solution"</option><option value="fail">"Échouer une quête"</option><option value="open_door">"Ouvrir une porte"</option><option value="close_door">"Fermer une porte"</option></select></label>
                <Show when=move ||!matches!(fields.effect.get().as_str(),"none"|"keep")>
                <label>"Référence de l’effet"<select prop:value=move ||fields.effect_reference.get() on:change=move |event|fields.effect_reference.set(event_target_value(&event))><option value="">"Choisir une référence"</option>{move ||document().map(|document|condition_options(&document,match fields.effect.get().as_str() {"variable"=>"variable","open_door"|"close_door"=>"door",_=>"quest_active"}).into_iter().map(|(id,name)|view!{<option value=id.to_string()>{name}</option>}).collect_view())}</select></label>
                </Show>
                <Show when=move ||fields.effect.get()=="variable">
                    <super::variable_value_field::VariableValueField state=state selected=fields.effect_reference value=fields.effect_value label="Nouvelle valeur de variable"/>
                </Show>
                <Show when=move ||fields.effect.get()!="keep">
                    <label>"Application du nouvel effet"<select prop:value=move ||fields.effect_mode.get() on:change=move |event|fields.effect_mode.set(event_target_value(&event))><option value="replace">"Remplacer la liste des effets"</option><option value="append">"Ajouter après les effets existants"</option></select></label>
                </Show>
                <Show when=move ||fields.effect.get()=="solution">
                    <label>"Solution"<select prop:value=move ||fields.solution.get() on:change=move |event|fields.solution.set(event_target_value(&event))><option value="">"Choisir une solution"</option>{move ||document().and_then(|document|id(&fields.effect_reference.get()).ok().and_then(|id|document.quest_flow(id).cloned())).map(|flow|flow.solutions.into_iter().map(|solution|view!{<option value=solution.id.to_string()>{solution.name}</option>}).collect_view())}</select></label>
                </Show>
                <button on:click=move |_|graph_send.run(fields.preview(state.get_untracked(),false))>"Examiner le nœud et le choix"</button>
                </section>
                </div>
            </fieldset></details>
        </Show>
    }
}

fn condition_options(document: &GameplayDocument, kind: &str) -> Vec<(EntityId, String)> {
    match kind {
        "relation" => document
            .actors
            .iter()
            .filter(|actor| {
                document
                    .factions
                    .as_ref()
                    .and_then(|factions| factions.actor_faction(actor.id))
                    .is_some()
            })
            .map(|actor| (actor.id, actor.name.clone()))
            .collect(),
        "variable" => document
            .narrative
            .as_ref()
            .map_or_else(Vec::new, |narrative| {
                narrative
                    .variables
                    .iter()
                    .map(|variable| (variable.id, variable.name.clone()))
                    .collect()
            }),
        "has_item" | "lacks_item" | "exclusive_item" => document
            .items
            .iter()
            .map(|item| (item.id, item.name.clone()))
            .collect(),
        "actor_defeated" => document
            .actors
            .iter()
            .map(|actor| (actor.id, actor.name.clone()))
            .collect(),
        "object_destroyed" | "door" => document
            .objects
            .iter()
            .filter(|object| {
                kind != "door" || matches!(object.kind, forge_gameplay::ObjectKind::Door { .. })
            })
            .map(|object| (object.id, object.name.clone()))
            .collect(),
        "always" => vec![],
        _ => document
            .quests
            .iter()
            .map(|quest| (quest.id, quest.name.clone()))
            .collect(),
    }
}
