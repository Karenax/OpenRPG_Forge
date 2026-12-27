//! Read-only structural diagnostics for authored dialogue graphs.
use crate::{Condition, DialogueDefinition, DialogueEffect, GameplayDocument};
use forge_core::EntityId;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogueDiagnosticKind {
    MissingStart,
    MissingDestination,
    MissingReference,
    UnreachableNode,
    ClosedCycle,
    ConditionalExit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogueDiagnostic {
    pub kind: DialogueDiagnosticKind,
    pub node: EntityId,
    pub choice: Option<EntityId>,
    pub target: Option<EntityId>,
}

fn reachable(edges: &[Vec<usize>], seeds: impl IntoIterator<Item = usize>) -> Vec<bool> {
    let mut seen = vec![false; edges.len()];
    let mut stack: Vec<_> = seeds.into_iter().collect();
    while let Some(node) = stack.pop() {
        if !seen[node] {
            seen[node] = true;
            stack.extend(edges[node].iter().copied());
        }
    }
    seen
}

fn components(edges: &[Vec<usize>], reverse: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; edges.len()];
    let mut order = Vec::new();
    for root in 0..edges.len() {
        let mut stack = vec![(root, false)];
        while let Some((node, finished)) = stack.pop() {
            if finished {
                order.push(node);
            } else if !seen[node] {
                seen[node] = true;
                stack.push((node, true));
                stack.extend(edges[node].iter().map(|&next| (next, false)));
            }
        }
    }
    seen.fill(false);
    let mut result = Vec::new();
    for root in order.into_iter().rev() {
        if seen[root] {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !seen[node] {
                seen[node] = true;
                component.push(node);
                stack.extend(reverse[node].iter().copied());
            }
        }
        component.sort_unstable();
        result.push(component);
    }
    result
}

/// A structural hint may identify an authored exit, never prove a condition false.
/// Only select an unambiguous exit with no further condition needed to finish.
fn unique_conditional_exit(
    dialogue: &DialogueDefinition,
    component: &[usize],
    index: &BTreeMap<EntityId, usize>,
    can_exit: &[bool],
    can_exit_unconditionally: &[bool],
) -> Option<(EntityId, EntityId)> {
    let mut candidate = None;
    for &i in component {
        let node = &dialogue.nodes[i];
        for choice in &node.choices {
            if let Some(target) = choice.next {
                let Some(&next) = index.get(&target) else {
                    continue;
                };
                if component.binary_search(&next).is_ok() || !can_exit[next] {
                    continue;
                }
                if !can_exit_unconditionally[next] {
                    return None;
                }
            }
            if matches!(choice.condition, Condition::Always) || candidate.is_some() {
                return None;
            }
            candidate = Some((node.id, choice.id));
        }
    }
    candidate
}

/// Analyze authored edges without evaluating mutable game state or refusing export.
#[must_use]
pub fn analyze_dialogue(dialogue: &DialogueDefinition) -> Vec<DialogueDiagnostic> {
    let index: BTreeMap<_, _> = dialogue
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id, i))
        .collect();
    let mut diagnostics = Vec::new();
    let mut edges = vec![Vec::new(); dialogue.nodes.len()];
    let mut reverse = edges.clone();
    let mut unconditional_reverse = edges.clone();
    let mut terminals = Vec::new();
    let mut unconditional_terminals = Vec::new();
    for (i, node) in dialogue.nodes.iter().enumerate() {
        if node.choices.is_empty() {
            terminals.push(i);
            unconditional_terminals.push(i);
        }
        for choice in &node.choices {
            let unconditional = matches!(choice.condition, Condition::Always);
            if let Some(target) = choice.next {
                if let Some(&next) = index.get(&target) {
                    edges[i].push(next);
                    reverse[next].push(i);
                    if unconditional {
                        unconditional_reverse[next].push(i);
                    }
                } else {
                    diagnostics.push(DialogueDiagnostic {
                        kind: DialogueDiagnosticKind::MissingDestination,
                        node: node.id,
                        choice: Some(choice.id),
                        target: Some(target),
                    });
                }
            } else {
                terminals.push(i);
                if unconditional {
                    unconditional_terminals.push(i);
                }
            }
        }
    }
    if let Some(&start) = index.get(&dialogue.start) {
        let from_start = reachable(&edges, [start]);
        report_unreachable_nodes(dialogue, &from_start, &mut diagnostics);
        let can_exit = reachable(&reverse, terminals);
        let can_exit_unconditionally = reachable(&unconditional_reverse, unconditional_terminals);
        for component in components(&edges, &reverse) {
            let first = component[0];
            let cycle = component.len() > 1 || edges[first].contains(&first);
            let Some(first_uncertain) = component
                .iter()
                .copied()
                .find(|&node| !can_exit_unconditionally[node])
            else {
                continue;
            };
            if !cycle || !from_start[first] {
                continue;
            }
            let kind = if can_exit[first] {
                DialogueDiagnosticKind::ConditionalExit
            } else {
                DialogueDiagnosticKind::ClosedCycle
            };
            let mut diagnostic = DialogueDiagnostic {
                kind,
                node: dialogue.nodes[first_uncertain].id,
                choice: None,
                target: None,
            };
            if kind == DialogueDiagnosticKind::ConditionalExit
                && let Some((node, choice)) = unique_conditional_exit(
                    dialogue,
                    &component,
                    &index,
                    &can_exit,
                    &can_exit_unconditionally,
                )
            {
                diagnostic.node = node;
                diagnostic.choice = Some(choice);
            }
            diagnostics.push(diagnostic);
        }
    } else {
        diagnostics.push(DialogueDiagnostic {
            kind: DialogueDiagnosticKind::MissingStart,
            node: dialogue.start,
            choice: None,
            target: Some(dialogue.start),
        });
    }
    diagnostics
}

fn report_unreachable_nodes(
    dialogue: &DialogueDefinition,
    from_start: &[bool],
    diagnostics: &mut Vec<DialogueDiagnostic>,
) {
    for (i, node) in dialogue.nodes.iter().enumerate() {
        if !from_start[i] {
            diagnostics.push(DialogueDiagnostic {
                kind: DialogueDiagnosticKind::UnreachableNode,
                node: node.id,
                choice: None,
                target: None,
            });
        }
    }
}

/// Include references to other authored definitions, preserving the choice location.
#[must_use]
pub fn analyze_dialogue_in(
    document: &GameplayDocument,
    dialogue: &DialogueDefinition,
) -> Vec<DialogueDiagnostic> {
    let mut diagnostics = analyze_dialogue(dialogue);
    let actors: BTreeSet<_> = document.actors.iter().map(|v| v.id).collect();
    let items: BTreeSet<_> = document.items.iter().map(|v| v.id).collect();
    let objects: BTreeSet<_> = document.objects.iter().map(|v| v.id).collect();
    let quests: BTreeSet<_> = document.quests.iter().map(|v| v.id).collect();
    let variables: BTreeSet<_> = document
        .narrative
        .iter()
        .flat_map(|n| n.variables.iter())
        .map(|v| v.id)
        .collect();
    let solutions: BTreeSet<_> = document
        .narrative
        .iter()
        .flat_map(|n| n.quests.iter())
        .flat_map(|q| q.solutions.iter().map(move |s| (q.quest, s.id)))
        .collect();
    for node in &dialogue.nodes {
        for choice in &node.choices {
            let mut missing = Vec::new();
            let mut stack = vec![&choice.condition];
            while let Some(condition) = stack.pop() {
                match condition {
                    Condition::All { conditions } | Condition::Any { conditions } => {
                        stack.extend(conditions);
                    }
                    Condition::Relation {
                        observer, subject, ..
                    } => {
                        for id in [observer, subject] {
                            if !actors.contains(id) {
                                missing.push(*id);
                            }
                        }
                    }
                    Condition::Quest { quest, .. } if !quests.contains(quest) => {
                        missing.push(*quest);
                    }
                    Condition::HasItem { item, .. } | Condition::LacksItem { item }
                        if !items.contains(item) =>
                    {
                        missing.push(*item);
                    }
                    Condition::ActorDefeated { actor } if !actors.contains(actor) => {
                        missing.push(*actor);
                    }
                    Condition::ObjectDestroyed { object } if !objects.contains(object) => {
                        missing.push(*object);
                    }
                    Condition::Variable { variable, .. } if !variables.contains(variable) => {
                        missing.push(*variable);
                    }
                    _ => (),
                }
            }
            for effect in &choice.effects {
                match effect {
                    DialogueEffect::SetVariable { variable, .. }
                        if !variables.contains(variable) =>
                    {
                        missing.push(*variable);
                    }
                    DialogueEffect::SetDoor { object, .. } if !objects.contains(object) => {
                        missing.push(*object);
                    }
                    DialogueEffect::AcceptQuest { quest }
                    | DialogueEffect::CompleteQuest { quest }
                    | DialogueEffect::FailQuest { quest }
                        if !quests.contains(quest) =>
                    {
                        missing.push(*quest);
                    }
                    DialogueEffect::CompleteQuestSolution { quest, solution } => {
                        if !quests.contains(quest) {
                            missing.push(*quest);
                        } else if !solutions.contains(&(*quest, *solution)) {
                            missing.push(*solution);
                        }
                    }
                    _ => (),
                }
            }
            missing.sort();
            missing.dedup();
            diagnostics.extend(missing.into_iter().map(|target| DialogueDiagnostic {
                kind: DialogueDiagnosticKind::MissingReference,
                node: node.id,
                choice: Some(choice.id),
                target: Some(target),
            }));
        }
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DialogueChoice, DialogueNode, NarrativeComparison, NarrativeValue};

    fn id(name: &str) -> EntityId {
        EntityId::deterministic(name)
    }
    fn choice(name: &str, next: Option<&str>, conditional: bool) -> DialogueChoice {
        DialogueChoice {
            id: id(name),
            text: name.into(),
            next: next.map(id),
            effects: vec![],
            condition: if conditional {
                Condition::Variable {
                    variable: id("flag"),
                    comparison: NarrativeComparison::Equal,
                    value: NarrativeValue::Boolean(true),
                }
            } else {
                Condition::Always
            },
        }
    }
    fn node(name: &str, choices: Vec<DialogueChoice>) -> DialogueNode {
        DialogueNode {
            id: id(name),
            text: name.into(),
            choices,
        }
    }
    fn graph(nodes: Vec<DialogueNode>) -> DialogueDefinition {
        DialogueDefinition {
            id: id("dialogue"),
            start: id("start"),
            nodes,
        }
    }

    #[test]
    fn dialogue_diagnostics_find_missing_unreachable_and_closed_cycle() {
        let graph = graph(vec![
            node(
                "start",
                vec![
                    choice("go", Some("loop"), false),
                    choice("broken", Some("missing"), false),
                ],
            ),
            node("loop", vec![choice("again", Some("loop"), false)]),
            node("unused", vec![]),
        ]);
        let diagnostics = analyze_dialogue(&graph);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.kind == DialogueDiagnosticKind::MissingDestination
                    && d.choice == Some(id("broken")))
        );
        assert!(
            diagnostics.iter().any(
                |d| d.kind == DialogueDiagnosticKind::UnreachableNode && d.node == id("unused")
            )
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.kind == DialogueDiagnosticKind::ClosedCycle && d.node == id("loop"))
        );
    }

    #[test]
    fn dialogue_diagnostics_allow_refusal_and_distinguish_conditional_exit() {
        let mut graph = graph(vec![node(
            "start",
            vec![
                choice("again", Some("start"), false),
                choice("refuse", None, false),
            ],
        )]);
        assert!(analyze_dialogue(&graph).is_empty());
        graph.nodes[0].choices[1] = choice("refuse", None, true);
        let diagnostics = analyze_dialogue(&graph);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].kind, DialogueDiagnosticKind::ConditionalExit);
        assert_eq!(diagnostics[0].choice, Some(id("refuse")));
        assert_eq!(diagnostics[0].target, None);
    }

    #[test]
    fn conditional_exit_points_to_the_exit_owner_not_the_first_cycle_node() {
        let mut dialogue = graph(vec![
            node("start", vec![choice("go", Some("loop"), false)]),
            node(
                "loop",
                vec![
                    choice("again", Some("start"), true),
                    choice("escape", Some("end"), true),
                ],
            ),
            node("end", vec![]),
        ]);
        assert_eq!(
            analyze_dialogue(&dialogue),
            vec![DialogueDiagnostic {
                kind: DialogueDiagnosticKind::ConditionalExit,
                node: id("loop"),
                choice: Some(id("escape")),
                target: None,
            }]
        );
        dialogue.nodes[1].choices[1].text = "Renamed".into();
        assert_eq!(analyze_dialogue(&dialogue)[0].choice, Some(id("escape")));
        dialogue.nodes[1].choices[1].condition = Condition::Always;
        dialogue.nodes[1].choices[0].condition = Condition::Always;
        assert!(analyze_dialogue(&dialogue).is_empty());
        dialogue.nodes[1].choices.remove(1);
        let diagnostics = analyze_dialogue(&dialogue);
        assert_eq!(diagnostics.len(), 2);
        assert!(diagnostics.contains(&DialogueDiagnostic {
            kind: DialogueDiagnosticKind::UnreachableNode,
            node: id("end"),
            choice: None,
            target: None,
        }));
        assert!(diagnostics.contains(&DialogueDiagnostic {
            kind: DialogueDiagnosticKind::ClosedCycle,
            node: id("start"),
            choice: None,
            target: None,
        }));
    }

    #[test]
    fn conditional_exit_does_not_guess_between_exits_or_downstream_conditions() {
        let mut dialogue = graph(vec![
            node(
                "start",
                vec![
                    choice("again", Some("start"), false),
                    choice("out", Some("gate"), true),
                    choice("other", None, true),
                ],
            ),
            node("gate", vec![choice("leave", None, false)]),
        ]);
        let ambiguous = analyze_dialogue(&dialogue);
        assert_eq!(ambiguous.len(), 1);
        assert_eq!(ambiguous[0].kind, DialogueDiagnosticKind::ConditionalExit);
        assert_eq!(ambiguous[0].choice, None);
        dialogue.nodes[0].choices.pop();
        assert_eq!(analyze_dialogue(&dialogue)[0].choice, Some(id("out")));
        dialogue.nodes[1].choices[0] = choice("leave", None, true);
        let chained = analyze_dialogue(&dialogue);
        assert_eq!(chained[0].kind, DialogueDiagnosticKind::ConditionalExit);
        assert_eq!(chained[0].choice, None);
        dialogue.nodes[0].choices[1].condition = Condition::Always;
        assert_eq!(analyze_dialogue(&dialogue), chained);
    }

    #[test]
    fn dialogue_diagnostics_handle_missing_start_and_multi_node_cycles() {
        let mut graph = graph(vec![
            node("start", vec![choice("a", Some("b"), false)]),
            node("b", vec![choice("b", Some("start"), false)]),
        ]);
        assert_eq!(
            analyze_dialogue(&graph)[0].kind,
            DialogueDiagnosticKind::ClosedCycle
        );
        graph.start = id("absent");
        assert_eq!(
            analyze_dialogue(&graph)[0].kind,
            DialogueDiagnosticKind::MissingStart
        );
    }

    #[test]
    fn dialogue_diagnostics_locate_nested_missing_references() {
        use forge_core::{AreaId, ModuleId};
        let document: GameplayDocument = serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1, "module_id":ModuleId::deterministic("test"),
            "area_id":AreaId::deterministic("test"),
            "profile":{"id":"test","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
                "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
            "player":id("player"),"actors":[],"items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
        })).unwrap();
        let mut reply = choice("choice", None, true);
        reply.condition = Condition::All {
            conditions: vec![reply.condition],
        };
        reply.effects.push(DialogueEffect::SetDoor {
            object: id("door"),
            open: true,
        });
        let dialogue = graph(vec![node("start", vec![reply])]);
        let diagnostics = analyze_dialogue_in(&document, &dialogue);
        assert_eq!(diagnostics.len(), 2);
        assert!(
            diagnostics
                .iter()
                .all(|d| d.kind == DialogueDiagnosticKind::MissingReference
                    && d.choice == Some(id("choice")))
        );
    }
}
