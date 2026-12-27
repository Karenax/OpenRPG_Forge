//! Browser labels and the actual passage command must agree after each revision.
#![cfg(not(target_arch = "wasm32"))]
use forge_core::{AreaId, CommandId, EntityId, ModuleId, ProjectId, Vec3};
use forge_gameplay::{GameplayDocument, ObjectDefinition, ObjectKind, ObjectPhysics};
use forge_project::{
    authoring::{
        AuthoringRequest as Edit,
        creation::{NewTerrainSettings, prepare_module_terrain},
        host::AuthoringHost,
        workspace::{WorkspaceHostRequest as W, WorkspaceHostState},
    },
    module_package::ModulePassage,
    workspace::session::{WorkspaceAction as Action, WorkspaceRequest},
};

fn review(host: &mut AuthoringHost, action: Action) -> Result<WorkspaceHostState, String> {
    let before = host.execute_workspace(W::Inspect)?.head.unwrap();
    let request = Box::new(WorkspaceRequest {
        command_id: CommandId::deterministic(format!(
            "{action:?}/{}",
            before.content_hash().unwrap()
        )),
        base_revision: before.revision,
        base_hash: before.content_hash().unwrap(),
        action,
    });
    let preview = host.execute_workspace(W::Preview {
        request: request.clone(),
    })?;
    assert_eq!(preview.head, Some(before));
    let applied = host.execute_workspace(W::Apply { request })?;
    assert_eq!(preview.receipt, applied.receipt);
    Ok(applied)
}

fn edit_area(
    host: &mut AuthoringHost,
    area_id: AreaId,
    module: ModuleId,
    y: f32,
    door: Option<EntityId>,
) {
    let head = host
        .execute(Edit::OpenManaged { area_id })
        .unwrap()
        .zone_head
        .unwrap();
    let player = EntityId::deterministic("test/hero");
    let mut document: GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay", "version":1, "module_id":module, "area_id":area_id,
        "profile":{"id":"forge.gate3-minimal","version":1,"interaction_range_m":3.0,
            "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,
            "max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "player":player,"actors":[{"id":player,"name":"Joueur","role":"player",
            "position":Vec3::new(0.0, y, 0.0),"max_vitality":100,"protection":0,
            "inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
    }))
    .unwrap();
    if door.is_some() {
        let giver = EntityId::deterministic("test/giver");
        let item = EntityId::deterministic("test/proof");
        document.actors.push(serde_json::from_value(serde_json::json!({"id":giver,"name":"Témoin","role":"friendly","position":Vec3::new(0.0,y,0.0),"max_vitality":100,"protection":0,"inventory_capacity":2,"dialogue":null,"patrol":[],"flees_danger":false})).unwrap());
        document.items.push(
            serde_json::from_value(serde_json::json!({"id":item,"name":"Preuve","max_stack":1}))
                .unwrap(),
        );
        document.quests.push(serde_json::from_value(serde_json::json!({"id":EntityId::deterministic("test/required-quest"),"name":"Retrouver la preuve","giver":giver,"required_item":item,"required_quantity":1,"reward_item":null,"reward_quantity":0})).unwrap());
    }
    document.objects.push(ObjectDefinition {
        id: door.unwrap_or_else(|| EntityId::deterministic("test/prop")),
        name: "Arche".into(),
        kind: if door.is_some() {
            ObjectKind::Door {
                initially_open: false,
            }
        } else {
            ObjectKind::Prop
        },
        position: Vec3::new(1.0, y, 0.0),
        physics: ObjectPhysics::default(),
    });
    let request = head
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic(format!("test/{area_id}/{y}")),
        )
        .unwrap();
    host.execute(Edit::PreviewZone {
        request: request.clone(),
    })
    .unwrap();
    host.execute(Edit::ApplyZone { request }).unwrap();
    let state = host.execute_workspace(W::Browse).unwrap();
    let map = state.modules[0]
        .maps
        .iter()
        .find(|map| map.area_id == area_id)
        .unwrap();
    assert!(map.dirty);
    assert_eq!(map.player_start, Some(Vec3::new(0.0, y, 0.0)));
    assert_eq!(
        map.doors.iter().map(|d| d.id).collect::<Vec<_>>(),
        door.into_iter().collect::<Vec<_>>()
    );
    host.execute(Edit::Save).unwrap();
    host.execute(Edit::Close).unwrap();
}

fn temporary_root() -> (std::path::PathBuf, std::path::PathBuf) {
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = temp.join(format!(
        "forge-test-passage-{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    (temp, root)
}

#[test]
fn accepted_doors_and_player_starts_follow_edits_history_and_reopen() {
    let (temp, root) = temporary_root();
    let mut host = AuthoringHost::new(&root).unwrap();
    let (project_id, module_id, source, destination) = create_passage_fixture(&mut host);
    let door = EntityId::deterministic("test/door");
    edit_area(&mut host, source, module_id, 2.0, Some(door));
    edit_area(&mut host, destination, module_id, 4.0, None);
    let link = ModulePassage {
        required_quest: Some(EntityId::deterministic("test/required-quest")),
        source,
        door,
        destination,
        arrival: Some(forge_project::module_package::PassageArrival {
            version: 1,
            position_mm: [1000, 4500, -2000],
            facing_millidegrees: 90000,
        }),
    };
    let configure = |passage| Action::ConfigurePassages {
        project_id,
        module_id,
        passages: vec![passage],
    };
    assert_invalid_passages(&mut host, &link, project_id, module_id);
    let accepted = review(&mut host, configure(link)).unwrap();
    assert!(accepted.dirty);
    assert!(accepted.modules[0].maps.iter().all(|map| !map.dirty));
    let head = host
        .execute(Edit::OpenManaged { area_id: source })
        .unwrap()
        .zone_head
        .unwrap();
    let mut document = head.corrections.gameplay.as_deref().unwrap().clone();
    document.quests.clear();
    let remove_quest = head
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic("test/remove-required-quest"),
        )
        .unwrap();
    assert!(
        host.execute(Edit::PreviewZone {
            request: remove_quest
        })
        .is_err()
    );
    host.execute(Edit::Close).unwrap();
    let undone = review(&mut host, Action::Undo).unwrap();
    assert!(
        undone.head.unwrap().projects[0].modules[0]
            .passages
            .is_empty()
    );
    review(&mut host, Action::Redo).unwrap();
    host.execute_workspace(W::Save).unwrap();
    edit_area(&mut host, destination, module_id, 7.0, None);
    let saved = host.execute_workspace(W::Inspect).unwrap();
    assert_eq!(
        saved.head.as_ref().unwrap().projects[0].modules[0].passages,
        vec![link]
    );
    host.execute_workspace(W::Close).unwrap();
    let reopened = host.execute_workspace(W::Open).unwrap();
    assert_eq!(reopened, saved);
    assert_eq!(
        reopened.modules[0]
            .maps
            .iter()
            .find(|map| map.area_id == destination)
            .unwrap()
            .player_start,
        Some(Vec3::new(0.0, 7.0, 0.0))
    );
    drop(host);
    assert_eq!(root.canonicalize().unwrap().parent(), Some(temp.as_path()));
    std::fs::remove_dir_all(root).unwrap();
}

fn create_passage_fixture(host: &mut AuthoringHost) -> (ProjectId, ModuleId, AreaId, AreaId) {
    host.execute_workspace(W::Create).unwrap();
    let project_id = ProjectId::deterministic("test/project");
    let module_id = ModuleId::deterministic("test/module");
    review(
        host,
        Action::CreateProject {
            id: project_id,
            name: "Voyage".into(),
        },
    )
    .unwrap();
    review(
        host,
        Action::CreateModule {
            project_id,
            id: module_id,
            name: "Rives".into(),
        },
    )
    .unwrap();
    let [source, destination] = ["A", "B"].map(|name| {
        let document = Box::new(
            prepare_module_terrain(
                project_id,
                module_id,
                name,
                name,
                NewTerrainSettings::default(),
            )
            .unwrap(),
        );
        let area = document.area_id;
        let proposal = host
            .execute_workspace(W::ReviewNewZone {
                module_id,
                document: document.clone(),
            })
            .unwrap();
        host.execute_workspace(W::CreateNewZone {
            request: Box::new(proposal.receipt.unwrap().request),
            document,
        })
        .unwrap();
        area
    });
    host.execute_workspace(W::Save).unwrap();
    (project_id, module_id, source, destination)
}

fn assert_invalid_passages(
    host: &mut AuthoringHost,
    link: &ModulePassage,
    project_id: ProjectId,
    module_id: ModuleId,
) {
    let configure = |passage| Action::ConfigurePassages {
        project_id,
        module_id,
        passages: vec![passage],
    };
    let invalid = ModulePassage {
        door: EntityId::deterministic("test/hero"),
        ..*link
    };
    assert!(review(host, configure(invalid)).is_err());
    let invalid_quest = ModulePassage {
        required_quest: Some(EntityId::deterministic("test/missing-quest")),
        ..*link
    };
    assert!(review(host, configure(invalid_quest)).is_err());
    let without_requirement = ModulePassage {
        required_quest: None,
        ..*link
    };
    assert!(
        serde_json::to_value(without_requirement)
            .unwrap()
            .get("required_quest")
            .is_none()
    );
    assert_eq!(
        serde_json::from_value::<ModulePassage>(serde_json::to_value(without_requirement).unwrap())
            .unwrap(),
        without_requirement
    );
    assert_eq!(
        serde_json::from_value::<ModulePassage>(serde_json::to_value(link).unwrap()).unwrap(),
        *link
    );
    let invalid_arrival = ModulePassage {
        arrival: Some(forge_project::module_package::PassageArrival {
            version: 2,
            position_mm: [0; 3],
            facing_millidegrees: 0,
        }),
        ..*link
    };
    assert!(review(host, configure(invalid_arrival)).is_err());
}
