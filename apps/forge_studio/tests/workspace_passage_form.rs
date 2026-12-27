//! Use the same forms and native authoring commands as the Studio, without a `WebView`.
#![cfg(not(target_arch = "wasm32"))]
#[path = "../src/workspace_controls/create/game_form.rs"]
mod game_form;
#[path = "../src/workspace_controls/create/passage_form.rs"]
mod passage_form;

use forge_assets::governed_import::{
    GOVERNED_IMPORT_SCHEMA, GOVERNED_IMPORT_VERSION, GovernedImportCatalog,
};
use forge_core::{AreaId, CommandId, EntityId, ModuleId, ProjectId, Vec3, bytes_sha256};
use forge_delivery::{
    module_builder::{ExportMetadata, build_module_with_origin},
    module_runtime, orpmod,
};
use forge_project::{
    audit::AuditStamp,
    authoring::{
        AuthoringRequest as Edit,
        host::AuthoringHost,
        workspace::{
            WorkspaceDoorSummary, WorkspaceHostRequest as W, WorkspaceHostState,
            WorkspaceMapSummary, WorkspaceModuleSummary,
        },
    },
    module_package::{ModulePassage, ModuleRights},
    workspace::{
        ProjectEntry, WorkspaceHead, ZoneReference,
        launcher::GameLocation,
        session::{WorkspaceAction as Action, WorkspaceRequest},
    },
};
use forge_studio_frontend::module_workspace_bootstrap::{
    import_module_into_workspace, read_export_origin,
};
use game_form::{GameForm, describe_workspace_change};
use passage_form::{FieldEdit, PassageForm};
use std::{collections::BTreeMap, fs, path::PathBuf};

fn configuration(project: &ProjectEntry, module_id: ModuleId, link: ModulePassage) -> GameForm {
    let mut game = GameForm::from_project(project);
    for area in [link.source, link.destination] {
        game.set_area(module_id, area, true);
    }
    let location = GameLocation {
        module_id,
        area_id: link.source,
    };
    game.fields.entry = game.resolve_entry(&GameForm::entry_key(location));
    assert!(game.is_dirty());
    assert_eq!(game.fields.entry, Some(location));
    game
}

fn form_fixture(project: ProjectId, module: ModuleId, link: ModulePassage) -> WorkspaceHostState {
    let mut head = WorkspaceHead::default()
        .with_project(project, "Projet".into())
        .unwrap()
        .with_module(project, module, "Module".into())
        .unwrap();
    let maps = [
        link.source,
        link.destination,
        AreaId::deterministic("form/extra"),
    ]
    .map(|area_id| {
        let hash = bytes_sha256(area_id.to_string().as_bytes());
        head.projects[0].modules[0].zones.push(ZoneReference {
            area_id,
            archive_hash: hash,
            head_hash: hash,
        });
        WorkspaceMapSummary {
            area_id,
            name: "Carte".into(),
            dirty: false,
            player_start: Some(Vec3::Y),
            quests: vec![],
            doors: vec![WorkspaceDoorSummary {
                id: link.door,
                name: "Porte".into(),
                position: Vec3::ZERO,
            }],
        }
    });
    head.projects[0].game = Some(
        configuration(&head.projects[0], module, link)
            .configuration()
            .unwrap(),
    );
    head.projects[0].modules[0].passages = vec![link];
    WorkspaceHostState {
        head: Some(head),
        modules: vec![WorkspaceModuleSummary {
            id: module,
            name: "Module".into(),
            project_name: "Projet".into(),
            maps: maps.to_vec(),
        }],
        dirty: false,
        receipt: None,
        recovery: None,
        history: None,
    }
}

#[test]
fn choices_bind_real_door_to_included_player_and_remove_only_selected_link() {
    let project = ProjectId::deterministic("form/project");
    let module = ModuleId::deterministic("form/module");
    let id = module.to_string();
    let link = ModulePassage {
        required_quest: None,
        source: AreaId::deterministic("form/source"),
        door: EntityId::deterministic("form/door"),
        destination: AreaId::deterministic("form/target"),
        arrival: None,
    };
    let source = link.source.to_string();
    let door = link.door.to_string();
    let target = link.destination.to_string();
    let mut state = form_fixture(project, module, link);
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert_eq!((form.sources.len(), form.doors(&source).len()), (2, 1));
    assert_eq!(form.targets_for(&source).count(), 1);
    assert_eq!(
        form.selection(),
        (source.clone(), door.clone(), target.clone())
    );
    assert_eq!(form.link(&source, &door), Some(link));
    assert_eq!(form.first_link(&source), Some(link));
    assert!(form.review(&source, &door, Some(&target)).is_err());
    assert_arrival_preview(&state, &form, link, project, module);
    assert!(form.review("invalid", &door, Some(&target)).is_err());
    assert!(form.review(&source, "invalid", Some(&target)).is_err());
    assert!(form.review(&source, &door, Some(&source)).is_err());
    assert!(
        form.review(
            &source,
            &door,
            Some(&state.modules[0].maps[2].area_id.to_string())
        )
        .is_err()
    );
    assert_eq!(
        form.review(&source, &door, None).unwrap(),
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: Vec::new()
        }
    );
    state.head.as_mut().unwrap().projects[0].modules[0]
        .passages
        .clear();
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert_eq!(
        form.review(&source, &door, Some(&target)).unwrap(),
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![link]
        }
    );
    state.head.as_mut().unwrap().projects[0].modules[0].passages = vec![link];
    let other = EntityId::deterministic("form/other-door");
    state.modules[0].maps[0].doors.push(WorkspaceDoorSummary {
        id: other,
        name: "Autre porte".into(),
        position: Vec3::ZERO,
    });
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert!(form.review(&source, &other.to_string(), None).is_err());
    state.modules[0].maps[1].player_start = None;
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert_eq!(form.targets_for(&source).count(), 0);
    assert_eq!(form.selection(), (source.clone(), door.clone(), target));
    state.head.as_mut().unwrap().projects[0]
        .game
        .as_mut()
        .unwrap()
        .max_cooperative_places = Some(2);
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert_eq!(form.sources.len(), 2);
    assert_missing_door_can_be_removed(&mut state, project, module, link);
}

fn assert_arrival_preview(
    state: &WorkspaceHostState,
    form: &PassageForm,
    link: ModulePassage,
    project: ProjectId,
    module: ModuleId,
) {
    let (source, door, target) = (
        link.source.to_string(),
        link.door.to_string(),
        link.destination.to_string(),
    );
    let arrival = forge_project::module_package::PassageArrival {
        version: 1,
        position_mm: [1000, 4500, -2000],
        facing_millidegrees: 90000,
    };
    let action = form
        .review_with_arrival(
            &source,
            &door,
            Some(&target),
            FieldEdit::Replace(Some(arrival)),
        )
        .unwrap();
    assert_eq!(
        action,
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![ModulePassage {
                arrival: Some(arrival),
                ..link
            }]
        }
    );
    let before = state.head.as_ref().unwrap();
    let mut after = before.clone();
    after.projects[0].modules[0].passages[0].arrival = Some(arrival);
    let changes = describe_workspace_change(before, &after, &state.modules);
    assert!(
        changes
            .iter()
            .any(|line| line.contains("hauteur 4,5 m") && line.contains("cap 90°"))
    );
    assert!(changes.iter().any(|line| line.contains("point de départ")));
    let updated = WorkspaceHostState {
        head: Some(after),
        ..state.clone()
    };
    let updated_form = PassageForm::read(Some(&updated), &module.to_string()).unwrap();
    assert!(updated_form.review(&source, &door, Some(&target)).is_err());
    let removed = updated_form
        .review_with_arrival(&source, &door, Some(&target), FieldEdit::Replace(None))
        .unwrap();
    assert_eq!(
        removed,
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![link]
        }
    );
}

fn assert_missing_door_can_be_removed(
    state: &mut WorkspaceHostState,
    project: ProjectId,
    module: ModuleId,
    link: ModulePassage,
) {
    let source = link.source.to_string();
    let id = module.to_string();
    let stale_door = EntityId::deterministic("form/stale-door");
    let missing_link = ModulePassage {
        door: stale_door,
        ..link
    };
    let entry = &mut state.head.as_mut().unwrap().projects[0];
    entry.modules[0].passages = vec![link, missing_link];
    let form = PassageForm::read(Some(state), &id).unwrap();
    assert_eq!(
        form.link(&source, &stale_door.to_string()),
        Some(missing_link)
    );
    assert!(
        form.door_choices(&source)
            .iter()
            .any(|(door, _)| *door == stale_door)
    );
    assert!(
        form.review(
            &source,
            &stale_door.to_string(),
            Some(&link.destination.to_string())
        )
        .is_err()
    );
    assert_eq!(
        form.review(&source, &stale_door.to_string(), None).unwrap(),
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![link]
        }
    );
}

fn multi_passage_fixture() -> (WorkspaceHostState, ModuleId, [ModulePassage; 3]) {
    let project = ProjectId::deterministic("form/multi-project");
    let module = ModuleId::deterministic("form/multi-module");
    let cour = AreaId::deterministic("form/cour");
    let camp = AreaId::deterministic("form/camp");
    let forest = AreaId::deterministic("form/extra");
    let first = ModulePassage {
        required_quest: None,
        source: cour,
        door: EntityId::deterministic("form/cour-door"),
        destination: camp,
        arrival: None,
    };
    let mut state = form_fixture(project, module, first);
    let head = state.head.as_mut().unwrap();
    let game = head.projects[0].game.as_mut().unwrap();
    game.max_cooperative_places = Some(4);
    game.contents[0].areas.push(forest);
    let second = ModulePassage {
        required_quest: None,
        source: cour,
        door: EntityId::deterministic("form/cour-garden-door"),
        destination: forest,
        arrival: None,
    };
    let third = ModulePassage {
        required_quest: None,
        source: camp,
        door: first.door,
        destination: cour,
        arrival: None,
    };
    head.projects[0].modules[0].passages = vec![first, second, third];
    let doors = &mut state.modules[0].maps[0].doors;
    doors.push(WorkspaceDoorSummary {
        id: second.door,
        name: "Porte du jardin".into(),
        position: Vec3::ZERO,
    });
    doors.push(WorkspaceDoorSummary {
        id: EntityId::deterministic("form/cour-free-door"),
        name: "Porte libre".into(),
        position: Vec3::ZERO,
    });
    (state, module, [first, second, third])
}

#[test]
fn editing_one_link_preserves_multiple_passages_and_multiplayer() {
    let (mut state, module, [first, second, third]) = multi_passage_fixture();
    let project = ProjectId::deterministic("form/multi-project");
    let id = module.to_string();
    let source = first.source.to_string();
    let door = second.door.to_string();
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert_eq!(form.sources.len(), 3);
    assert_eq!(form.doors(&source).len(), 3);
    assert_eq!(form.targets_for(&source).count(), 2);
    assert_eq!(
        form.selection(),
        (
            source.clone(),
            first.door.to_string(),
            first.destination.to_string()
        )
    );
    assert_eq!(form.link(&source, &door), Some(second));
    let updated = ModulePassage {
        destination: first.destination,
        ..second
    };
    assert_eq!(
        form.review(&source, &door, Some(&first.destination.to_string()))
            .unwrap(),
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![first, updated, third]
        }
    );
    assert_eq!(
        form.review(&source, &door, None).unwrap(),
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![first, third]
        }
    );
    let return_updated = ModulePassage {
        destination: second.destination,
        ..third
    };
    assert_eq!(
        form.review(
            &first.destination.to_string(),
            &first.door.to_string(),
            Some(&second.destination.to_string())
        )
        .unwrap(),
        Action::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![first, second, return_updated]
        }
    );
    state.head.as_mut().unwrap().projects[0].modules[0].passages = vec![first, updated, third];
    let form = PassageForm::read(Some(&state), &id).unwrap();
    assert_eq!(form.link(&source, &door), Some(updated));
    assert_eq!(form.link(&source, &first.door.to_string()), Some(first));
    assert_eq!(
        form.link(&first.destination.to_string(), &first.door.to_string()),
        Some(third)
    );
}

fn apply(host: &mut AuthoringHost, action: Action) -> WorkspaceHostState {
    let before = host.execute_workspace(W::Inspect).unwrap().head.unwrap();
    let hash = before.content_hash().unwrap();
    let request = Box::new(WorkspaceRequest {
        command_id: CommandId::deterministic(format!("studio-create/{action:?}/{hash}")),
        base_revision: before.revision,
        base_hash: hash,
        action,
    });
    let preview = host
        .execute_workspace(W::Preview {
            request: request.clone(),
        })
        .unwrap();
    assert_eq!(preview.head, Some(before));
    let receipt = preview.receipt.unwrap();
    let details = describe_workspace_change(&receipt.before, &receipt.after, &preview.modules);
    assert!(!details.is_empty());
    println!("{details:?}");
    let applied = host
        .execute_workspace_with_audit(
            W::Apply { request },
            AuditStamp::ai("studio-form-test", "2026-12-12T20:00:00Z").unwrap(),
        )
        .unwrap();
    assert_eq!(applied.head.as_ref(), Some(&receipt.after));
    applied
}

fn export_private(
    host: &AuthoringHost,
    root: &std::path::Path,
    state: &WorkspaceHostState,
    link: ModulePassage,
    moved: Vec3,
) {
    let head = state.head.as_ref().unwrap();
    let project = &head.projects[0];
    let module = &project.modules[0];
    let hash = head.content_hash().unwrap();
    let plan = host.game_export_plan(project.id, hash).unwrap();
    assert!(plan.game.configuration().max_cooperative_places.is_none());
    let snapshot = host
        .game_export_module(project.id, module.id, hash)
        .unwrap();
    assert_eq!(snapshot.passages, vec![link]);
    assert_eq!(snapshot.primary_area, link.source);
    let origin = read_export_origin(root, module.id, module.origin.unwrap()).unwrap();
    let exported = build_module_with_origin(
        &root.join("output"),
        &snapshot,
        ExportMetadata {
            name: module.name.clone(),
            version: "1.0.3".into(),
            publisher: "OpenRPG Forge".into(),
            license_text: "Private authoring regression fixture.".into(),
            rights: ModuleRights::PrivateLocalOnly,
        },
        GovernedImportCatalog {
            schema: GOVERNED_IMPORT_SCHEMA.into(),
            schema_version: GOVERNED_IMPORT_VERSION,
            assets: Vec::new(),
        },
        BTreeMap::new(),
        Some(origin),
    )
    .unwrap();
    let manifest = orpmod::inspect(&exported.package_path, false).unwrap();
    assert_eq!(manifest.passages, vec![link]);
    assert_eq!(manifest.zones.len(), 2);
    let loaded = module_runtime::load(
        &exported.package_path,
        link.destination,
        Some(&root.join("cache")),
    )
    .unwrap();
    let document = loaded.zone.head().corrections.gameplay.as_deref().unwrap();
    assert_eq!(document.actor(document.player).unwrap().position, moved);
    let evidence = serde_json::json!({"module":exported,"workspace_hash":hash,
        "module_api":manifest.compatibility.module_api_version,"passage":link,
        "player_start_after":moved,"max_cooperative_places":plan.game.configuration().max_cooperative_places,
        "webview":false,"game_executable":false});
    fs::write(
        root.join("receipt.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    println!("{evidence}");
}

#[test]
#[ignore = "Requires the pinned private two-map fixture and a new proof directory"]
fn private_seuil_authoring_round_trip() {
    let package = PathBuf::from(std::env::var_os("FORGE_SOLO_AUTHORING_PACKAGE").unwrap());
    let root = PathBuf::from(std::env::var_os("FORGE_SOLO_AUTHORING_PROOF").unwrap());
    assert!(root.is_absolute() && package.is_absolute());
    let bytes = fs::read(&package).unwrap();
    let pin = bytes_sha256(&bytes);
    assert_eq!(
        pin.to_string(),
        "f8e712e36188ef7f8021d6f8aa98f74a627158b1d8077aa2d326f3f0fd27ca38"
    );
    fs::create_dir(&root).unwrap();
    let mut host = AuthoringHost::new(&root).unwrap();
    host.execute_workspace(W::Create).unwrap();
    let imported = host
        .import_native_module(|root, file| {
            import_module_into_workspace(
                root,
                file,
                bytes,
                AuditStamp::ai("studio-import-test", "2026-12-12T20:00:00Z").unwrap(),
            )
        })
        .unwrap();
    let project = &imported.head.as_ref().unwrap().projects[0];
    let module = &project.modules[0];
    let id = module.id.to_string();
    let link = module.passages[0];
    let game = configuration(project, module.id, link);
    let configured = apply(&mut host, game.action().unwrap());
    let current = PassageForm::read(Some(&configured), &id).unwrap();
    let (source, door, target) = current.selection();
    assert_eq!(source, link.source.to_string());
    assert_eq!(door, link.door.to_string());
    assert_eq!(target, link.destination.to_string());
    assert!(current.review(&source, &door, Some(&target)).is_err());
    let removed = apply(&mut host, current.review(&source, &door, None).unwrap());
    let empty = PassageForm::read(Some(&removed), &id).unwrap();
    assert!(empty.link(&source, &door).is_none());
    let restored = apply(
        &mut host,
        empty.review(&source, &door, Some(&target)).unwrap(),
    );
    assert_eq!(PassageForm::read(Some(&restored), &id).unwrap(), current);
    assert!(
        host.game_export_plan(project.id, restored.head.unwrap().content_hash().unwrap())
            .is_err()
    );
    let undo = apply(&mut host, Action::Undo);
    assert_eq!(PassageForm::read(Some(&undo), &id).unwrap(), empty);
    let redo = apply(&mut host, Action::Redo);
    assert_eq!(PassageForm::read(Some(&redo), &id).unwrap(), current);
    host.execute_workspace(W::Save).unwrap();
    let head = host
        .execute(Edit::OpenManaged {
            area_id: link.destination,
        })
        .unwrap()
        .zone_head
        .unwrap();
    let mut document = head.corrections.gameplay.as_deref().unwrap().clone();
    let player = document.player;
    let actor = document
        .actors
        .iter_mut()
        .find(|actor| actor.id == player)
        .unwrap();
    assert_eq!(actor.position, Vec3::new(0.0, 7.0, 0.0));
    let moved = Vec3::new(0.25, 7.0, 0.0);
    actor.position = moved;
    let request = head
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic("test/target/start"),
        )
        .unwrap();
    host.execute(Edit::PreviewZone {
        request: request.clone(),
    })
    .unwrap();
    host.execute_with_audit(
        Edit::ApplyZone { request },
        AuditStamp::ai("studio-actor-test", "2026-12-12T20:00:00Z").unwrap(),
    )
    .unwrap();
    host.execute(Edit::Save).unwrap();
    host.execute(Edit::Close).unwrap();
    let saved = host.execute_workspace(W::Inspect).unwrap();
    host.execute_workspace(W::Close).unwrap();
    let reopened = host.execute_workspace(W::Open).unwrap();
    assert_eq!(saved, reopened);
    let retouched = PassageForm::read(Some(&reopened), &id).unwrap();
    assert_eq!(retouched.link(&source, &door), current.link(&source, &door));
    assert_ne!(retouched.targets, current.targets);
    export_private(&host, &root, &reopened, link, moved);
    assert_eq!(bytes_sha256(&fs::read(package).unwrap()), pin);
}

#[test]
fn passage_quest_requirement_is_reviewed_and_cannot_target_another_map() {
    use forge_project::authoring::workspace::WorkspaceQuestSummary;
    let project = ProjectId::deterministic("form/multi-project");
    let (mut state, module, [first, _, _]) = multi_passage_fixture();
    let quest = EntityId::deterministic("form/source-quest");
    state.modules[0].maps[0].quests.push(WorkspaceQuestSummary {
        id: quest,
        name: "Retrouver la preuve".into(),
    });
    let other_quest = EntityId::deterministic("form/other-map-quest");
    state.modules[0].maps[1].quests.push(WorkspaceQuestSummary {
        id: other_quest,
        name: "Autre carte".into(),
    });
    let form = PassageForm::read(Some(&state), &module.to_string()).unwrap();
    let source = first.source.to_string();
    let door = first.door.to_string();
    let target = first.destination.to_string();
    let action = form
        .review_with_requirements(
            &source,
            &door,
            Some(&target),
            FieldEdit::Keep,
            FieldEdit::Replace(Some(&quest.to_string())),
        )
        .unwrap();
    let Action::ConfigurePassages {
        project_id,
        passages,
        ..
    } = action
    else {
        panic!("expected passage edit")
    };
    assert_eq!(project_id, project);
    assert_eq!(passages[0].required_quest, Some(quest));
    assert!(
        form.review_with_requirements(
            &source,
            &door,
            Some(&target),
            FieldEdit::Keep,
            FieldEdit::Replace(Some(&EntityId::deterministic("missing").to_string()))
        )
        .is_err()
    );
    assert!(
        form.review_with_requirements(
            &source,
            &door,
            Some(&target),
            FieldEdit::Keep,
            FieldEdit::Replace(Some(&other_quest.to_string()))
        )
        .is_err()
    );
    state.head.as_mut().unwrap().projects[0].modules[0].passages[0].required_quest = Some(quest);
    let form = PassageForm::read(Some(&state), &module.to_string()).unwrap();
    let changed = form
        .review(
            &source,
            &door,
            Some(&state.modules[0].maps[2].area_id.to_string()),
        )
        .unwrap();
    let Action::ConfigurePassages { passages, .. } = changed else {
        panic!("expected passage edit")
    };
    assert_eq!(passages[0].required_quest, Some(quest));
    state.modules[0].maps[0].quests.clear();
    let form = PassageForm::read(Some(&state), &module.to_string()).unwrap();
    assert!(
        form.quest_choices(&source, &door)
            .iter()
            .any(|(id, name)| *id == quest && name.contains("indisponible"))
    );
    assert!(
        form.review_with_requirements(
            &source,
            &door,
            Some(&target),
            FieldEdit::Keep,
            FieldEdit::Replace(Some(&quest.to_string()))
        )
        .is_err()
    );
}
