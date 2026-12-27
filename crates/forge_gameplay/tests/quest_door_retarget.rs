use forge_core::{AreaId, EntityId, ModuleId, Vec3};
use forge_gameplay::*;
use serde_json::json;

fn id(name: &str) -> EntityId {
    EntityId::deterministic(format!("quest-door-retarget/{name}"))
}

fn add_doors(document: &mut GameplayDocument) {
    for (name, kind, energy) in [
        (
            "old",
            ObjectKind::Door {
                initially_open: false,
            },
            Some(10.0),
        ),
        (
            "new",
            ObjectKind::Door {
                initially_open: true,
            },
            Some(20.0),
        ),
        (
            "solid",
            ObjectKind::Door {
                initially_open: false,
            },
            None,
        ),
        ("prop", ObjectKind::Prop, Some(10.0)),
    ] {
        document.objects.push(ObjectDefinition {
            id: id(name),
            name: name.into(),
            position: Vec3::new(0.0, 0.0, 0.0),
            kind,
            physics: ObjectPhysics {
                break_energy_j: energy,
                ..Default::default()
            },
        });
    }
}

fn fixture() -> GameplayDocument {
    let mut document: GameplayDocument = serde_json::from_value(json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("retarget"),
        "area_id":AreaId::deterministic("retarget"),
        "profile":{"id":"story.minimal","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
            "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,
            "max_action_receipts":512,"max_events_per_tick":128},
        "player":id("player"),"actors":[
            {"id":id("player"),"name":"Player","role":"player","position":{"x":0,"y":0,"z":0},
             "max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false},
            {"id":id("giver"),"name":"Giver","role":"friendly","position":{"x":1,"y":0,"z":0},
             "max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[{"id":id("item"),"name":"Item","max_stack":10}],
        "objects":[],"places":[],"dialogues":[],
        "quests":[
            {"id":id("quest1"),"name":"First","giver":id("giver"),"required_item":id("item"),
             "required_quantity":1,"reward_item":id("item"),"reward_quantity":1},
            {"id":id("quest2"),"name":"Second","giver":id("giver"),"required_item":id("item"),
             "required_quantity":1,"reward_item":id("item"),"reward_quantity":1}]
    })).unwrap();
    add_doors(&mut document);
    let destroyed = || Condition::ObjectDestroyed { object: id("old") };
    let flow = |quest: &str, solution: &str, condition| QuestFlow {
        quest: id(quest),
        scope: QuestScope::Group,
        prerequisites: vec![],
        solutions: vec![QuestSolution {
            id: id(solution),
            name: solution.into(),
            condition,
            consume: vec![],
        }],
        failure_condition: Some(destroyed()),
        journal_available: "Available".into(),
        journal_active: "Active".into(),
        journal_completed: "Completed".into(),
        journal_failed: "Failed".into(),
    };
    document.narrative = Some(NarrativeDefinition {
        version: 1,
        variables: vec![],
        quests: vec![
            flow(
                "quest1",
                "solution1",
                Condition::All {
                    conditions: vec![Condition::Any {
                        conditions: vec![destroyed(), Condition::Always],
                    }],
                },
            ),
            flow("quest2", "solution2", destroyed()),
        ],
    });
    document.dialogues.push(
        serde_json::from_value(json!({
            "id": id("dialogue"), "start": id("node"), "nodes": [{
                "id": id("node"), "text": "The door.",
                "choices": [{
                    "id": id("choice"), "text": "Continue",
                    "condition": {"kind":"object_destroyed", "object":id("old")},
                    "effects": [], "next": null
                }]
            }]
        }))
        .unwrap(),
    );
    let creator = document.creator_configuration();
    document.with_creator_configuration(creator).unwrap()
}

#[test]
fn retargets_nested_quest_conditions_without_mutating_source() {
    let original = fixture();
    let snapshot = original.clone();
    let changed = original
        .with_quest_door_retargeted(id("old"), id("new"))
        .unwrap();
    assert_eq!(original, snapshot);
    assert_eq!(changed.objects, original.objects);
    assert_eq!(changed.dialogues, original.dialogues);
    let mut expected = original.clone();
    let narrative = expected.narrative.as_mut().unwrap();
    for quest in &mut narrative.quests {
        quest.failure_condition = Some(Condition::ObjectDestroyed { object: id("new") });
    }
    narrative.quests[0].solutions[0].condition = Condition::All {
        conditions: vec![Condition::Any {
            conditions: vec![
                Condition::ObjectDestroyed { object: id("new") },
                Condition::Always,
            ],
        }],
    };
    narrative.quests[1].solutions[0].condition = Condition::ObjectDestroyed { object: id("new") };
    assert_eq!(changed, expected);
}

#[test]
fn rejects_incompatible_or_unused_targets_without_changing_document() {
    let original = fixture();
    let snapshot = original.clone();
    for (from, to) in [
        ("old", "solid"),
        ("old", "prop"),
        ("old", "old"),
        ("new", "old"),
    ] {
        assert!(
            original
                .with_quest_door_retargeted(id(from), id(to))
                .is_err()
        );
        assert_eq!(original, snapshot);
    }
}
