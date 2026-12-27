#![cfg(not(target_arch = "wasm32"))]
use forge_core::{AreaId, EntityId, ModuleId, bytes_sha256};
use forge_gameplay::{DialogueEffect, GameplayDocument};
use forge_project::{
    assistant::diagnostics::{Kind, inspect},
    module_package::ModulePassage,
    workspace::{ModuleEntry, ZoneReference},
};
use serde_json::json;

fn id(value: &str) -> EntityId {
    EntityId::deterministic(format!("diagnostic/{value}"))
}
fn fixture() -> (GameplayDocument, ModuleEntry) {
    let area = AreaId::deterministic("diagnostic/a");
    let destination = AreaId::deterministic("diagnostic/b");
    let document: GameplayDocument = serde_json::from_value(json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("diagnostic/module"),"area_id":area,"player":id("player"),
        "profile":{"id":"test","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "actors":[{"id":id("player"),"name":"Joueur","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[],"objects":[{"id":id("door"),"name":"Porte","position":{"x":2,"y":0,"z":0},"kind":{"kind":"door","initially_open":false},"physics":{"body_half_extents_m":{"x":0.5,"y":0.5,"z":0.5},"mass_kg":0,"pushable":false,"throwable":false,"break_energy_j":null,"supports":[],"flammable":false,"heat_damage_per_tick":0}}],"places":[],
        "dialogues":[{"id":id("dialogue"),"start":id("node"),"nodes":[{"id":id("node"),"text":"Texte","choices":[{"id":id("choice"),"text":"Finir","condition":{"kind":"always"},"effects":[],"next":null}]}]}],"quests":[]
    })).unwrap();
    let reference = |area_id| ZoneReference {
        area_id,
        archive_hash: bytes_sha256(b"archive"),
        head_hash: bytes_sha256(b"head"),
    };
    let module = ModuleEntry {
        id: document.module_id,
        name: "Module".into(),
        origin: None,
        creator: None,
        zones: vec![reference(area), reference(destination)],
        passages: vec![ModulePassage {
            required_quest: None,
            source: area,
            door: id("door"),
            destination,
            arrival: None,
        }],
    };
    (document, module)
}

#[test]
fn isolated_findings_are_read_only_and_never_claim_physical_crossing() {
    let (document, module) = fixture();
    let before = serde_json::to_vec(&document).unwrap();
    let valid = inspect(&document, Some(&module));
    assert!(valid.findings.is_empty());
    assert!(valid.passages_checked);
    assert!(!valid.physical_crossing_checked);
    assert!(!inspect(&document, None).passages_checked);

    let mut far = document.clone();
    far.objects[0].position.x = 4.0;
    assert_eq!(
        inspect(&far, Some(&module)).findings[0].kind,
        Kind::OutOfRangeAtStart
    );
    let mut missing = module.clone();
    missing.zones.pop();
    assert_eq!(
        inspect(&document, Some(&missing)).findings[0].kind,
        Kind::MissingDestination
    );
    let mut duplicate = document.clone();
    duplicate.dialogues[0].nodes[0].choices[0].effects = vec![
        DialogueEffect::CompleteQuest { quest: id("quest") },
        DialogueEffect::CompleteQuest { quest: id("quest") },
    ];
    assert_eq!(
        inspect(&duplicate, Some(&module)).findings[0].kind,
        Kind::DuplicateCompletion
    );
    assert_eq!(serde_json::to_vec(&document).unwrap(), before);
}
