use forge_core::CommandId;
use forge_project::{
    assistant::ScopePolicy,
    audit::AuditStamp,
    authoring::{AuthoringRequest as Request, host::AuthoringHost, new_terrain},
    terrain_edit::{TerrainAction, TerrainEdit},
};

#[test]
fn native_host_reuses_candidate_validation_and_saves_the_accepted_ai_receipt() {
    let root = std::env::temp_dir().join(format!("forge-assistant-host-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut host = AuthoringHost::new(&root)
        .unwrap()
        .with_zone_validator(|head| {
            if head.corrections.name.as_deref() == Some("Forbidden") {
                Err("Native candidate policy rejected proposal".into())
            } else {
                Ok(())
            }
        });
    let document = new_terrain("assistant-host", "zone", "Original").unwrap();
    let area_id = document.area_id;
    let state = host
        .execute(Request::CreateZone {
            document: Box::new(document),
        })
        .unwrap();
    host.execute(Request::Save).unwrap();
    let head = state.zone_head.unwrap();
    let path = root.join(area_id.to_string()).join("authoring.json");
    let saved = std::fs::read(&path).unwrap();
    let policy = ScopePolicy::new(vec!["/corrections/name".into()], vec![]).unwrap();
    let audit = AuditStamp::ai("synthetic-host-test", "2026-10-22T12:00:00Z").unwrap();
    let request = |key: &str, name: &str| {
        head.prepare_terrain_action(
            TerrainAction::Edit(TerrainEdit::Rename { name: name.into() }),
            CommandId::deterministic(key),
        )
        .unwrap()
    };
    assert!(
        host.prepare_assistant(request("reject", "Forbidden"), &policy, audit.clone())
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    let review = host
        .prepare_assistant(request("accept", "Accepted"), &policy, audit.clone())
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert!(!host.execute(Request::Inspect).unwrap().dirty);
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    let state = host.apply_assistant(&policy, &review, &approval).unwrap();
    assert_eq!(state.zone_receipt.as_ref(), Some(review.receipt()));
    assert_eq!(state.zone_receipt.unwrap().audit, audit);
    assert!(state.dirty);
    host.execute(Request::Save).unwrap();
    host.execute(Request::Close).unwrap();
    let reopened = host.execute(Request::Open { area_id }).unwrap();
    assert_eq!(reopened.document.unwrap().name, "Accepted");
    let bytes = std::fs::read(&path).unwrap();
    let replay = host.apply_assistant(&policy, &review, &approval).unwrap();
    assert!(!replay.dirty);
    assert_eq!(replay.zone_receipt.as_ref(), Some(review.receipt()));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn local_quest_fix_uses_host_review_and_explicit_approval_without_provider() {
    use forge_core::Vec3;
    use forge_gameplay::{Condition, QuestStatus};
    use forge_project::assistant::{
        planning::{PlanProposal, PlannedOperation},
        selection::{Region, Selection, SelectionScope},
    };
    let root = std::env::temp_dir().join(format!("forge-local-quest-host-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut host = AuthoringHost::new(&root).unwrap();
    let terrain = new_terrain("local-quest-host", "zone", "Carte").unwrap();
    let area = terrain.area_id;
    host.execute(Request::CreateZone {
        document: Box::new(terrain),
    })
    .unwrap();
    host.execute(Request::Save).unwrap();
    let target = setup_local_quest(&mut host, area);
    let quest = target.quest;
    let head = host.execute(Request::Inspect).unwrap().zone_head.unwrap();
    let selection = Selection {
        quest_statuses: vec![target.clone()],
        ..Selection::default()
    };
    let scope = SelectionScope::new(
        &head,
        &selection,
        Region {
            minimum: Vec3::new(-5.0, -5.0, -5.0),
            maximum: Vec3::new(5.0, 5.0, 5.0),
        },
    )
    .unwrap();
    let plan = PlanProposal {
        context_hash: scope.context().content_hash().unwrap(),
        summary: "Correction locale".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::RepairQuestStatus { target }],
    };
    let request = plan
        .compile(&head, &scope, CommandId::deterministic("local-quest/fix"))
        .unwrap();
    let audit =
        AuditStamp::ai("forge-controle-deterministe-local", "2026-12-27T12:00:00Z").unwrap();
    let review = host
        .prepare_assistant(request, scope.policy(), audit)
        .unwrap();
    assert_eq!(review.changes().len(), 1);
    assert!(
        review
            .approve(forge_core::bytes_sha256(b"wrong review"))
            .is_err()
    );
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    assert!(
        host.apply_assistant(scope.policy(), &review, &approval)
            .unwrap()
            .dirty
    );
    host.execute(Request::Save).unwrap();
    host.execute(Request::Close).unwrap();
    let reopened = host
        .execute(Request::Open { area_id: area })
        .unwrap()
        .zone_head
        .unwrap();
    assert_eq!(
        reopened
            .corrections
            .gameplay
            .as_ref()
            .unwrap()
            .narrative
            .as_ref()
            .unwrap()
            .quests[0]
            .solutions[0]
            .condition,
        Condition::Quest {
            quest,
            status: QuestStatus::Active
        }
    );
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
}

fn setup_local_quest(
    host: &mut AuthoringHost,
    area: forge_core::AreaId,
) -> forge_project::assistant::quest_repair::QuestStatusTarget {
    use forge_core::{EntityId, ModuleId};
    use forge_gameplay::{
        Condition, GameplayDocument, NarrativeDefinition, QuestFlow, QuestScope, QuestSolution,
        QuestStatus,
    };
    use forge_project::assistant::quest_repair::QuestStatusTarget;
    let head = host.execute(Request::Inspect).unwrap().zone_head.unwrap();
    let player = EntityId::deterministic("local-quest/player");
    let giver = EntityId::deterministic("local-quest/giver");
    let quest = EntityId::deterministic("local-quest/quest");
    let solution = EntityId::deterministic("local-quest/solution");
    let item = EntityId::deterministic("local-quest/item");
    let base: GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("local-quest/module"),"area_id":area,"player":player,
        "profile":{"id":"test","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "actors":[{"id":player,"name":"Joueur","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false},{"id":giver,"name":"Garde","role":"friendly","position":{"x":1,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[{"id":item,"name":"Preuve","max_stack":5}],"objects":[],"places":[],"dialogues":[],"quests":[{"id":quest,"name":"Quête","giver":giver,"required_item":item,"required_quantity":1,"reward_item":null,"reward_quantity":0}]
    })).unwrap();
    let base = base
        .with_creator_configuration(base.creator_configuration())
        .unwrap();
    let document = base
        .with_narrative_definition(Some(NarrativeDefinition {
            version: 1,
            variables: vec![],
            quests: vec![QuestFlow {
                quest,
                scope: QuestScope::Group,
                prerequisites: vec![],
                solutions: vec![QuestSolution {
                    id: solution,
                    name: "Solution".into(),
                    condition: Condition::Quest {
                        quest,
                        status: QuestStatus::Completed,
                    },
                    consume: vec![],
                }],
                failure_condition: None,
                journal_available: "Disponible".into(),
                journal_active: "En cours".into(),
                journal_completed: "Terminé".into(),
                journal_failed: "Échec".into(),
            }],
        }))
        .unwrap();
    let setup = head
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic("local-quest/setup"),
        )
        .unwrap();
    host.execute(Request::PreviewZone {
        request: setup.clone(),
    })
    .unwrap();
    host.execute(Request::ApplyZone { request: setup }).unwrap();
    host.execute(Request::Save).unwrap();
    QuestStatusTarget {
        quest,
        solution,
        path: vec![],
    }
}
