//! Resolve authored links without inferring a quest from its giver.
use forge_core::EntityId;
use forge_gameplay::{Condition, CreatorSurface, DialogueChoice, DialogueEffect, GameplayDocument};

/// A presentation bookmark; it never owns or changes the authored records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DialogueReturnTarget {
    pub(crate) dialogue: EntityId,
    pub(crate) node: EntityId,
    pub(crate) choice: Option<EntityId>,
    pub(crate) actor: Option<EntityId>,
}

impl DialogueReturnTarget {
    pub(crate) fn capture(
        source: &GameplayDocument,
        dialogue: EntityId,
        node: EntityId,
        choice: Option<EntityId>,
        selected: Option<EntityId>,
    ) -> Self {
        Self {
            dialogue,
            node,
            choice,
            actor: selected.filter(|id| {
                source
                    .actor(*id)
                    .is_some_and(|actor| actor.dialogue == Some(dialogue))
            }),
        }
    }

    /// Resolve against the current head while leaving all field drafts untouched.
    pub(crate) fn resolve(self, source: &GameplayDocument) -> Result<(Self, String), String> {
        if !source.surface_visible(CreatorSurface::Dialogues) {
            return Err("Le dialogue d’origine est masqué par le profil du module. Réactiver les dialogues pour retrouver la réplique. Le brouillon est conservé.".into());
        }
        let dialogue = source.dialogue(self.dialogue).ok_or_else(||
            "Le dialogue d’origine a été supprimé. Le brouillon est conservé ; choisir un dialogue dans Projet.".to_owned())?;
        let node = dialogue.nodes.iter().find(|node|node.id == self.node).ok_or_else(||
            "La réplique d’origine a été supprimée. Le brouillon est conservé ; choisir une réplique dans le dialogue.".to_owned())?;
        let mut resolved = self;
        let mut notices = vec![];
        if self
            .choice
            .is_some_and(|id| !node.choices.iter().any(|choice| choice.id == id))
        {
            resolved.choice = None;
            notices.push("Le choix d’origine a été supprimé. La réplique reste accessible ; le brouillon du choix est conservé.");
        }
        if let Some(actor) = self.actor {
            if !source.surface_visible(CreatorSurface::Actors) {
                resolved.actor = None;
                notices.push("Le personnage d’origine est masqué par le profil du module. La réplique est ouverte sans sélectionner de personnage.");
            } else if let Some(actor) = source.actor(actor) {
                if actor.dialogue != Some(self.dialogue) {
                    resolved.actor = None;
                    notices.push("Le personnage d’origine n’est plus lié à ce dialogue. La réplique est ouverte sans sélectionner de personnage.");
                }
            } else {
                resolved.actor = None;
                notices.push("Le personnage d’origine a été supprimé. La réplique est ouverte sans sélectionner de personnage.");
            }
        }
        Ok((resolved, notices.join(" ")))
    }
}

/// Only explicit quest references count, including nested boolean conditions.
pub(crate) fn choice_quests(choice: &DialogueChoice) -> Vec<EntityId> {
    fn visit(condition: &Condition, result: &mut Vec<EntityId>) {
        match condition {
            Condition::Quest { quest, .. } => result.push(*quest),
            Condition::All { conditions } | Condition::Any { conditions } => {
                for condition in conditions {
                    visit(condition, result);
                }
            }
            _ => (),
        }
    }
    let mut result = vec![];
    visit(&choice.condition, &mut result);
    for effect in &choice.effects {
        match effect {
            DialogueEffect::AcceptQuest { quest }
            | DialogueEffect::CompleteQuest { quest }
            | DialogueEffect::CompleteQuestSolution { quest, .. }
            | DialogueEffect::FailQuest { quest } => result.push(*quest),
            _ => (),
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    result.retain(|quest| seen.insert(*quest));
    result
}

/// Find incoming actor and object references inside nested conditions.
pub(crate) fn entity_condition_uses(condition: &Condition, target: EntityId) -> bool {
    match condition {
        Condition::ActorDefeated { actor } => *actor == target,
        Condition::ObjectDestroyed { object } => *object == target,
        Condition::All { conditions } | Condition::Any { conditions } => conditions
            .iter()
            .any(|condition| entity_condition_uses(condition, target)),
        _ => false,
    }
}

/// Door references retain their identities, including inside nested conditions.
pub(crate) fn choice_doors(choice: &DialogueChoice) -> Vec<EntityId> {
    fn visit(condition: &Condition, result: &mut Vec<EntityId>) {
        match condition {
            Condition::ObjectDestroyed { object } => result.push(*object),
            Condition::All { conditions } | Condition::Any { conditions } => {
                for condition in conditions {
                    visit(condition, result);
                }
            }
            _ => (),
        }
    }
    let mut result = Vec::new();
    visit(&choice.condition, &mut result);
    for effect in &choice.effects {
        if let DialogueEffect::SetDoor { object, .. } = effect {
            result.push(*object);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    result.retain(|id| seen.insert(*id));
    result
}

/// A name is sufficient for a unique door. Coordinates and an ordinal distinguish overlaps.
pub(crate) fn door_label(source: &GameplayDocument, door: EntityId) -> Option<String> {
    let object = source.object(door)?;
    if !matches!(object.kind, forge_gameplay::ObjectKind::Door { .. }) {
        return None;
    }
    let peers = source
        .objects
        .iter()
        .filter(|other| {
            matches!(other.kind, forge_gameplay::ObjectKind::Door { .. })
                && other.name.trim().eq_ignore_ascii_case(object.name.trim())
        })
        .collect::<Vec<_>>();
    if peers.len() == 1 {
        return Some(object.name.clone());
    }
    let position = |p: &forge_core::Vec3| {
        format!(
            "X {:.1}, Y {:.1}, Z {:.1} m",
            p.x + 0.0,
            p.y + 0.0,
            p.z + 0.0
        )
    };
    let location = position(&object.position);
    let mut coincident = peers
        .into_iter()
        .filter(|other| position(&other.position) == location)
        .map(|other| other.id)
        .collect::<Vec<_>>();
    coincident.sort();
    let ordinal = if coincident.len() > 1 {
        coincident
            .iter()
            .position(|id| *id == door)
            .map(|index| format!(" · Repère {}", index + 1))
            .unwrap_or_default()
    } else {
        String::new()
    };
    Some(format!("{} · {location}{ordinal}", object.name))
}

fn condition_variables(condition: &Condition, result: &mut Vec<EntityId>) {
    match condition {
        Condition::Variable { variable, .. } => result.push(*variable),
        Condition::All { conditions } | Condition::Any { conditions } => {
            for condition in conditions {
                condition_variables(condition, result);
            }
        }
        _ => (),
    }
}

/// Return each variable once, preserving the condition/effect distinction.
pub(crate) fn choice_variables(choice: &DialogueChoice) -> Vec<(EntityId, bool, bool)> {
    let mut conditions = Vec::new();
    condition_variables(&choice.condition, &mut conditions);
    let mut references = Vec::<(EntityId, bool, bool)>::new();
    for variable in conditions {
        if !references.iter().any(|entry| entry.0 == variable) {
            references.push((variable, true, false));
        }
    }
    for effect in &choice.effects {
        if let DialogueEffect::SetVariable { variable, .. } = effect {
            if let Some(entry) = references.iter_mut().find(|entry| entry.0 == *variable) {
                entry.2 = true;
            } else {
                references.push((*variable, false, true));
            }
        }
    }
    references
}

pub(crate) fn variable_replies(
    source: &GameplayDocument,
    variable: EntityId,
) -> Vec<(DialogueReturnTarget, String, String, bool, bool)> {
    let mut replies = Vec::new();
    for dialogue in &source.dialogues {
        for node in &dialogue.nodes {
            for choice in &node.choices {
                if let Some((_, condition, effect)) = choice_variables(choice)
                    .into_iter()
                    .find(|entry| entry.0 == variable)
                {
                    replies.push((
                        DialogueReturnTarget {
                            dialogue: dialogue.id,
                            node: node.id,
                            choice: Some(choice.id),
                            actor: None,
                        },
                        node.text.clone(),
                        choice.text.clone(),
                        condition,
                        effect,
                    ));
                }
            }
        }
    }
    replies
}

/// Quest solution and failure conditions can also read narrative variables.
pub(crate) fn variable_quests(
    source: &GameplayDocument,
    variable: EntityId,
) -> Vec<(EntityId, String)> {
    let mut result = Vec::new();
    if let Some(narrative) = &source.narrative {
        for flow in &narrative.quests {
            let uses = |condition: &Condition| {
                let mut references = Vec::new();
                condition_variables(condition, &mut references);
                references.contains(&variable)
            };
            for solution in &flow.solutions {
                if uses(&solution.condition) {
                    result.push((flow.quest, format!("Solution · {}", solution.name)));
                }
            }
            if flow.failure_condition.as_ref().is_some_and(uses) {
                result.push((flow.quest, "Condition d’échec".into()));
            }
        }
    }
    result
}

pub(crate) fn door_replies(
    source: &GameplayDocument,
    door: EntityId,
) -> Vec<(DialogueReturnTarget, String, String)> {
    let mut replies = Vec::new();
    for dialogue in &source.dialogues {
        for node in &dialogue.nodes {
            for choice in &node.choices {
                if choice_doors(choice).contains(&door) {
                    replies.push((
                        DialogueReturnTarget {
                            dialogue: dialogue.id,
                            node: node.id,
                            choice: Some(choice.id),
                            actor: None,
                        },
                        node.text.clone(),
                        choice.text.clone(),
                    ));
                }
            }
        }
    }
    replies
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DoorUseTarget {
    Quest(EntityId),
    Script(EntityId),
}

/// Read-only references outside dialogues. Each entry identifies an editable document.
pub(crate) fn door_document_uses(
    source: &GameplayDocument,
    door: EntityId,
) -> Vec<(DoorUseTarget, String)> {
    fn condition_uses(condition: &Condition, door: EntityId) -> bool {
        match condition {
            Condition::ObjectDestroyed { object } => *object == door,
            Condition::All { conditions } | Condition::Any { conditions } => {
                conditions.iter().any(|c| condition_uses(c, door))
            }
            _ => false,
        }
    }
    fn steps_use(steps: &[forge_gameplay::ScriptInstruction], door: EntityId) -> bool {
        steps.iter().any(|step| match &step.operation {
            forge_gameplay::ScriptOperation::SetDoor { object, .. } => *object == door,
            forge_gameplay::ScriptOperation::If {
                then_steps,
                else_steps,
                ..
            } => steps_use(then_steps, door) || steps_use(else_steps, door),
            forge_gameplay::ScriptOperation::Repeat { steps, .. } => steps_use(steps, door),
            _ => false,
        })
    }
    let mut uses = Vec::new();
    if let Some(narrative) = &source.narrative {
        for flow in &narrative.quests {
            for solution in &flow.solutions {
                if condition_uses(&solution.condition, door) {
                    uses.push((
                        DoorUseTarget::Quest(flow.quest),
                        format!("Solution · {}", solution.name),
                    ));
                }
            }
            if flow
                .failure_condition
                .as_ref()
                .is_some_and(|c| condition_uses(c, door))
            {
                uses.push((DoorUseTarget::Quest(flow.quest), "Condition d’échec".into()));
            }
        }
    }
    if let Some(scripting) = &source.scripting {
        for script in &scripting.scripts {
            if script.permissions.doors.contains(&door) {
                uses.push((
                    DoorUseTarget::Script(script.id),
                    "Autorisation de porte".into(),
                ));
            }
            if steps_use(&script.steps, door) {
                uses.push((DoorUseTarget::Script(script.id), "Commande de porte".into()));
            }
        }
    }
    uses
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_gameplay::QuestStatus;

    fn entity(name: &str) -> EntityId {
        EntityId::deterministic(name)
    }

    #[test]
    fn entity_condition_uses_finds_nested_actor_and_object_without_false_matches() {
        let actor = entity("actor");
        let object = entity("object");
        let condition = Condition::All {
            conditions: vec![Condition::Any {
                conditions: vec![
                    Condition::ActorDefeated { actor },
                    Condition::ObjectDestroyed { object },
                ],
            }],
        };
        assert!(entity_condition_uses(&condition, actor));
        assert!(entity_condition_uses(&condition, object));
        assert!(!entity_condition_uses(&condition, entity("other")));
        assert!(!entity_condition_uses(&Condition::Always, actor));
    }

    #[test]
    fn door_links_include_nested_conditions_and_effects_without_duplicates() {
        let door = entity("door");
        let other = entity("other-door");
        let choice = choice(
            Condition::All {
                conditions: vec![Condition::Any {
                    conditions: vec![Condition::ObjectDestroyed { object: door }],
                }],
            },
            vec![
                DialogueEffect::SetDoor {
                    object: door,
                    open: true,
                },
                DialogueEffect::SetDoor {
                    object: other,
                    open: false,
                },
            ],
        );
        assert_eq!(choice_doors(&choice), vec![door, other]);
    }

    fn choice(condition: Condition, effects: Vec<DialogueEffect>) -> DialogueChoice {
        DialogueChoice {
            id: entity("reply-choice"),
            text: "Suivre cette piste".into(),
            condition,
            effects,
            next: Some(entity("next-reply")),
        }
    }

    #[test]
    fn follows_nested_conditions_and_all_quest_effects_in_authored_order() {
        let active_quest = entity("first-quest");
        let completed_quest = entity("second-quest");
        let completion_target = entity("third-quest");
        let solution_target = entity("fourth-quest");
        let failure_target = entity("fifth-quest");
        let choice = choice(
            Condition::All {
                conditions: vec![
                    Condition::Quest {
                        quest: active_quest,
                        status: QuestStatus::Active,
                    },
                    Condition::Any {
                        conditions: vec![
                            Condition::Always,
                            Condition::Quest {
                                quest: completed_quest,
                                status: QuestStatus::Completed,
                            },
                        ],
                    },
                ],
            },
            vec![
                DialogueEffect::AcceptQuest {
                    quest: active_quest,
                },
                DialogueEffect::CompleteQuest {
                    quest: completion_target,
                },
                DialogueEffect::CompleteQuestSolution {
                    quest: solution_target,
                    solution: entity("solution"),
                },
                DialogueEffect::FailQuest {
                    quest: failure_target,
                },
            ],
        );
        assert_eq!(
            choice_quests(&choice),
            vec![
                active_quest,
                completed_quest,
                completion_target,
                solution_target,
                failure_target
            ]
        );
    }

    #[test]
    fn does_not_infer_quests_from_other_entity_ids_or_next_reply() {
        let unrelated = entity("not-a-quest-link");
        let choice = choice(
            Condition::Any {
                conditions: vec![
                    Condition::HasItem {
                        item: unrelated,
                        quantity: 1,
                    },
                    Condition::ActorDefeated { actor: unrelated },
                    Condition::ObjectDestroyed { object: unrelated },
                ],
            },
            vec![DialogueEffect::SetDoor {
                object: unrelated,
                open: true,
            }],
        );
        assert!(choice_quests(&choice).is_empty());
    }

    #[test]
    fn retains_missing_quest_references_for_visible_repair() {
        let missing = entity("deleted-quest");
        let choice = choice(
            Condition::Always,
            vec![DialogueEffect::AcceptQuest { quest: missing }],
        );
        assert_eq!(choice_quests(&choice), vec![missing]);
    }

    fn return_fixture() -> (GameplayDocument, DialogueReturnTarget) {
        use forge_core::{AreaId, ModuleId};
        let actors = ["player", "origin-actor", "other-actor"].map(|name|serde_json::json!({
            "id":entity(name),"name":name,"role":if name=="player" {"player"} else {"friendly"},
            "position":{"x":0.0,"y":0.85,"z":0.0},"max_vitality":100,"protection":0,
            "inventory_capacity":12,"dialogue":if name=="origin-actor" {Some(entity("origin-dialogue"))} else {None},
            "patrol":[],"flees_danger":false
        }));
        let source: GameplayDocument = serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay","version":1,
            "module_id":ModuleId::deterministic("return"),"area_id":AreaId::deterministic("return"),
            "profile":{"id":"return.minimal","version":1,"interaction_range_m":3.0,
                "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,
                "max_action_receipts":512,"max_events_per_tick":128},
            "player":entity("player"),"actors":actors,"items":[],"objects":[],"places":[],"quests":[],
            "dialogues":[{"id":entity("origin-dialogue"),"start":entity("origin-node"),"nodes":[{
                "id":entity("origin-node"),"text":"Bonjour","choices":[{
                    "id":entity("origin-choice"),"text":"Je vous écoute","condition":{"kind":"always"},"effects":[],"next":null
                }]
            }]}]
        })).unwrap();
        let target = DialogueReturnTarget::capture(
            &source,
            entity("origin-dialogue"),
            entity("origin-node"),
            Some(entity("origin-choice")),
            Some(entity("origin-actor")),
        );
        (source, target)
    }

    #[test]
    fn door_replies_use_identity_for_homonymous_doors() {
        let (mut source, target) = return_fixture();
        let first = entity("first-door");
        let second = entity("second-door");
        for id in [first, second] {
            source.objects.push(forge_gameplay::ObjectDefinition {
                id,
                name: "Porte du gué".into(),
                position: forge_core::Vec3::new(0.0, 0.0, 0.0),
                kind: forge_gameplay::ObjectKind::Door {
                    initially_open: false,
                },
                physics: forge_gameplay::ObjectPhysics::default(),
            });
        }
        source.dialogues[0].nodes[0].choices[0].effects = vec![DialogueEffect::SetDoor {
            object: first,
            open: true,
        }];
        let mut other = source.dialogues[0].clone();
        other.id = entity("other-dialogue");
        other.nodes[0].id = entity("other-node");
        other.start = other.nodes[0].id;
        other.nodes[0].choices[0].id = entity("other-choice");
        other.nodes[0].choices[0].effects = vec![DialogueEffect::SetDoor {
            object: second,
            open: false,
        }];
        source.dialogues.push(other);
        let first_links = door_replies(&source, first);
        let second_links = door_replies(&source, second);
        assert_eq!(first_links.len(), 1);
        assert_eq!(
            first_links[0].0,
            DialogueReturnTarget {
                actor: None,
                ..target
            }
        );
        assert_eq!(second_links.len(), 1);
        assert_eq!(second_links[0].0.dialogue, entity("other-dialogue"));
        assert_eq!(second_links[0].0.choice, Some(entity("other-choice")));
    }

    #[test]
    fn door_documents_include_nested_quest_conditions_and_script_permissions_and_steps() {
        use forge_gameplay::{
            NarrativeComparison, NarrativeValue, QuestFlow, QuestScope, QuestSolution,
            ScriptDefinition, ScriptInstruction, ScriptOperation, ScriptPermissions,
        };
        let (mut source, _) = return_fixture();
        let door = entity("door");
        let other = entity("other-door");
        let quest = entity("quest");
        let script = entity("script");
        let condition = Condition::All {
            conditions: vec![Condition::Any {
                conditions: vec![Condition::ObjectDestroyed { object: door }],
            }],
        };
        source.narrative = Some(forge_gameplay::NarrativeDefinition {
            version: 1,
            variables: vec![],
            quests: vec![QuestFlow {
                quest,
                scope: QuestScope::Group,
                prerequisites: vec![],
                solutions: vec![QuestSolution {
                    id: entity("solution"),
                    name: "Passage".into(),
                    condition: condition.clone(),
                    consume: vec![],
                }],
                failure_condition: Some(condition),
                journal_available: String::new(),
                journal_active: String::new(),
                journal_completed: String::new(),
                journal_failed: String::new(),
            }],
        });
        let step = |name, operation| ScriptInstruction {
            id: entity(name),
            operation,
        };
        source.scripting = Some(forge_gameplay::ScriptingDefinition {
            version: 1,
            scripts: vec![ScriptDefinition {
                id: script,
                name: "Passage".into(),
                permissions: ScriptPermissions {
                    doors: [door].into_iter().collect(),
                    ..Default::default()
                },
                steps: vec![step(
                    "if",
                    ScriptOperation::If {
                        variable: entity("flag"),
                        comparison: NarrativeComparison::Equal,
                        value: NarrativeValue::Boolean(true),
                        then_steps: vec![],
                        else_steps: vec![step(
                            "repeat",
                            ScriptOperation::Repeat {
                                iterations: 2,
                                steps: vec![step(
                                    "door",
                                    ScriptOperation::SetDoor {
                                        object: door,
                                        open: true,
                                    },
                                )],
                            },
                        )],
                    },
                )],
            }],
        });
        assert_eq!(
            door_document_uses(&source, door),
            vec![
                (DoorUseTarget::Quest(quest), "Solution · Passage".into()),
                (DoorUseTarget::Quest(quest), "Condition d’échec".into()),
                (
                    DoorUseTarget::Script(script),
                    "Autorisation de porte".into()
                ),
                (DoorUseTarget::Script(script), "Commande de porte".into()),
            ]
        );
        assert!(door_document_uses(&source, other).is_empty());
    }

    #[test]
    fn door_labels_show_position_only_for_homonyms_and_disambiguate_overlaps() {
        let (mut source, _) = return_fixture();
        let doors = [entity("door-a"), entity("door-b"), entity("door-c")];
        for id in doors {
            source.objects.push(forge_gameplay::ObjectDefinition {
                id,
                name: "Porte du gué".into(),
                position: forge_core::Vec3::new(1.0, 0.0, 2.0),
                kind: forge_gameplay::ObjectKind::Door {
                    initially_open: false,
                },
                physics: forge_gameplay::ObjectPhysics::default(),
            });
        }
        source.objects[2].position.x = 9.0;
        let labels = doors.map(|id| door_label(&source, id).unwrap());
        assert_ne!(labels[0], labels[1]);
        assert!(labels[0].contains("Repère") && labels[1].contains("Repère"));
        assert!(labels[2].contains("9.0"));
        source.objects.truncate(1);
        assert_eq!(
            door_label(&source, doors[0]).as_deref(),
            Some("Porte du gué")
        );
    }

    #[test]
    fn variable_links_distinguish_nested_reads_and_effects() {
        let (mut source, _) = return_fixture();
        let variable = entity("flag");
        let other = entity("other-flag");
        let read = |variable| Condition::Variable {
            variable,
            comparison: forge_gameplay::NarrativeComparison::Equal,
            value: forge_gameplay::NarrativeValue::Boolean(true),
        };
        source.dialogues[0].nodes[0].choices[0].condition = Condition::All {
            conditions: vec![Condition::Any {
                conditions: vec![read(variable), read(variable)],
            }],
        };
        source.dialogues[0].nodes[0].choices[0].effects = vec![
            DialogueEffect::SetVariable {
                variable,
                value: forge_gameplay::NarrativeValue::Boolean(false),
            },
            DialogueEffect::SetVariable {
                variable: other,
                value: forge_gameplay::NarrativeValue::Boolean(true),
            },
        ];
        assert_eq!(
            choice_variables(&source.dialogues[0].nodes[0].choices[0]),
            vec![(variable, true, true), (other, false, true)]
        );
        let links = variable_replies(&source, variable);
        assert_eq!(links.len(), 1);
        assert!(links[0].3 && links[0].4);
        assert!(variable_replies(&source, entity("unrelated")).is_empty());
    }

    #[test]
    fn variable_quest_links_include_nested_solutions_and_failure() {
        let (mut source, _) = return_fixture();
        let variable = entity("quest-flag");
        let quest = entity("quest");
        let condition = Condition::Variable {
            variable,
            comparison: forge_gameplay::NarrativeComparison::Equal,
            value: forge_gameplay::NarrativeValue::Boolean(true),
        };
        source.narrative = Some(forge_gameplay::NarrativeDefinition {
            version: 1,
            variables: vec![],
            quests: vec![forge_gameplay::QuestFlow {
                quest,
                scope: forge_gameplay::QuestScope::Group,
                prerequisites: vec![],
                solutions: vec![forge_gameplay::QuestSolution {
                    id: entity("solution"),
                    name: "Passage".into(),
                    condition: Condition::Any {
                        conditions: vec![condition.clone()],
                    },
                    consume: vec![],
                }],
                failure_condition: Some(condition),
                journal_available: String::new(),
                journal_active: String::new(),
                journal_completed: String::new(),
                journal_failed: String::new(),
            }],
        });
        assert_eq!(
            variable_quests(&source, variable),
            vec![
                (quest, "Solution · Passage".into()),
                (quest, "Condition d’échec".into()),
            ]
        );
        assert!(variable_quests(&source, entity("other-flag")).is_empty());
    }

    #[test]
    fn return_keeps_the_origin_actor_and_does_not_capture_an_unrelated_selection() {
        let (source, target) = return_fixture();
        let (restored, message) = target.resolve(&source).unwrap();
        assert_eq!(restored.actor, Some(entity("origin-actor")));
        assert_eq!(restored, target);
        assert!(message.is_empty());
        let unrelated = DialogueReturnTarget::capture(
            &source,
            target.dialogue,
            target.node,
            target.choice,
            Some(entity("other-actor")),
        );
        assert_eq!(unrelated.actor, None);
        assert_eq!(unrelated.resolve(&source).unwrap().0.actor, None);
    }

    #[test]
    fn return_refuses_a_removed_dialogue_reply_or_hidden_dialogue_surface() {
        let (source, target) = return_fixture();
        let mut removed_dialogue = source.clone();
        removed_dialogue.dialogues.clear();
        assert!(
            target
                .resolve(&removed_dialogue)
                .unwrap_err()
                .starts_with("Le dialogue d’origine a été supprimé.")
        );
        let mut removed_reply = source.clone();
        removed_reply.dialogues[0].nodes.clear();
        assert!(
            target
                .resolve(&removed_reply)
                .unwrap_err()
                .starts_with("La réplique d’origine a été supprimée.")
        );
        let mut hidden = source;
        let mut config = hidden.creator_configuration();
        config
            .surfaces
            .retain(|surface| *surface != CreatorSurface::Dialogues);
        hidden.creator = Some(config);
        assert!(
            target
                .resolve(&hidden)
                .unwrap_err()
                .starts_with("Le dialogue d’origine est masqué")
        );
    }

    #[test]
    fn return_restores_the_valid_reply_and_reports_a_removed_choice_and_detached_actor() {
        let (mut source, target) = return_fixture();
        source.dialogues[0].nodes[0].choices.clear();
        source
            .actors
            .iter_mut()
            .find(|actor| actor.id == entity("origin-actor"))
            .unwrap()
            .dialogue = None;
        let before = source.clone();
        let (restored, message) = target.resolve(&source).unwrap();
        assert_eq!(restored.node, target.node);
        assert_eq!(restored.choice, None);
        assert_eq!(restored.actor, None);
        assert!(message.contains("Le choix d’origine a été supprimé."));
        assert!(message.contains("Le personnage d’origine n’est plus lié à ce dialogue."));
        assert_eq!(source, before);
    }

    #[test]
    fn return_reports_a_removed_or_hidden_origin_actor_without_selecting_another() {
        let (source, target) = return_fixture();
        let mut removed = source.clone();
        removed
            .actors
            .retain(|actor| actor.id != entity("origin-actor"));
        let (restored, message) = target.resolve(&removed).unwrap();
        assert_eq!(restored.actor, None);
        assert!(message.starts_with("Le personnage d’origine a été supprimé."));
        let mut hidden = source;
        let mut config = hidden.creator_configuration();
        config
            .surfaces
            .retain(|surface| *surface != CreatorSurface::Actors);
        hidden.creator = Some(config);
        let (restored, message) = target.resolve(&hidden).unwrap();
        assert_eq!(restored.actor, None);
        assert!(message.starts_with("Le personnage d’origine est masqué"));
    }
}
