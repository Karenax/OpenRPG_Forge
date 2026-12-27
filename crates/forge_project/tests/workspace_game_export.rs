//! Saved project intent and existing module snapshots for standalone export.
#![cfg(not(target_arch = "wasm32"))]
use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId, ProjectId};
use forge_gameplay::GameplayDocument;
use forge_project::{
    VisualQualityTier,
    audit::AuditStamp,
    authoring::{
        AuthoringRequest,
        creation::{NewTerrainSettings, prepare_module_terrain},
        host::AuthoringHost,
        workspace::WorkspaceHostRequest as HostRequest,
    },
    module_package::ModulePassage,
    workspace::{
        launcher::{
            DisplayMode, GAME_CONFIGURATION_VERSION, GameConfiguration, GameContent, GameLocation,
            PlayerDefaults,
        },
        session::{WorkspaceAction, WorkspaceRequest},
    },
};
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let path = root.join(format!(
            "forge-game-export-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
}

fn set_gameplay(
    host: &mut AuthoringHost,
    area: AreaId,
    module: ModuleId,
    door: Option<EntityId>,
    present: bool,
) {
    let head = host
        .execute(AuthoringRequest::OpenManaged { area_id: area })
        .unwrap()
        .zone_head
        .unwrap();
    let player = EntityId::deterministic("export-passage/player");
    let document: GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay", "version":1, "module_id":module, "area_id":area,
        "profile":{"id":"forge.gate3-minimal","version":1,"interaction_range_m":3.0,
            "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,
            "max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "player":player,"actors":[{"id":player,"name":"Joueur","role":"player",
            "position":{"x":0.0,"y":1.0,"z":0.0},"max_vitality":100,"protection":0,
            "inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[],"objects":door.into_iter().map(|id| serde_json::json!({
            "id":id,"name":"Arche","kind":{"kind":"door","initially_open":false},
            "position":{"x":1.0,"y":1.0,"z":0.0},
            "physics":forge_gameplay::ObjectPhysics::default()
        })).collect::<Vec<_>>(),"places":[],"dialogues":[],"quests":[]
    }))
    .unwrap();
    let request = head
        .prepare_gameplay(
            present.then_some(document),
            CommandId::deterministic(format!("export-passage/{area}/{present}")),
        )
        .unwrap();
    host.execute(AuthoringRequest::PreviewZone {
        request: request.clone(),
    })
    .unwrap();
    host.execute(AuthoringRequest::ApplyZone { request })
        .unwrap();
    host.execute(AuthoringRequest::Save).unwrap();
    host.execute(AuthoringRequest::Close).unwrap();
}

#[test]
fn export_identifies_a_passage_when_destination_loses_gameplay() {
    let fixture = Fixture::new();
    let mut host = AuthoringHost::new(&fixture.0).unwrap();
    host.execute_workspace(HostRequest::Create).unwrap();
    let project = ProjectId::deterministic("export-passage/project");
    let module = ModuleId::deterministic("export-passage/module");
    apply(
        &mut host,
        "passage-project",
        WorkspaceAction::CreateProject {
            id: project,
            name: "Projet".into(),
        },
    );
    apply(
        &mut host,
        "passage-module",
        WorkspaceAction::CreateModule {
            project_id: project,
            id: module,
            name: "Module".into(),
        },
    );
    host.execute_workspace(HostRequest::Save).unwrap();
    let source = create_area(&mut host, project, module, "Camp");
    let destination = create_area(&mut host, project, module, "Cour");
    let door = EntityId::deterministic("export-passage/door");
    set_gameplay(&mut host, source, module, Some(door), true);
    set_gameplay(&mut host, destination, module, None, true);
    apply(
        &mut host,
        "passage-link",
        WorkspaceAction::ConfigurePassages {
            project_id: project,
            module_id: module,
            passages: vec![ModulePassage {
                required_quest: None,
                source,
                door,
                destination,
                arrival: None,
            }],
        },
    );
    host.execute_workspace(HostRequest::Save).unwrap();

    let export = |host: &mut AuthoringHost| {
        let expected = host
            .execute_workspace(HostRequest::Inspect)
            .unwrap()
            .head
            .unwrap()
            .content_hash()
            .unwrap();
        let head = host
            .execute(AuthoringRequest::OpenManaged { area_id: source })
            .unwrap()
            .zone_head
            .unwrap()
            .content_hash()
            .unwrap();
        let result = host.module_export_snapshot(head, Some(expected));
        host.execute(AuthoringRequest::Close).unwrap();
        result
    };
    // A one-way link is valid without a return passage.
    assert!(export(&mut host).is_ok());
    set_gameplay(&mut host, destination, module, None, false);
    let error = export(&mut host).err().unwrap();
    assert_eq!(
        error,
        "Passage « Camp · Arche → Cour » à réparer, une carte ne contient plus de joueur. \
         Ouvrez Modules > Passages entre les cartes du module."
    );
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(
            self.0.parent(),
            Some(std::env::temp_dir().canonicalize().unwrap().as_path())
        );
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn request(host: &mut AuthoringHost, key: &str, action: WorkspaceAction) -> WorkspaceRequest {
    let head = host
        .execute_workspace(HostRequest::Inspect)
        .unwrap()
        .head
        .unwrap();
    WorkspaceRequest {
        command_id: CommandId::deterministic(key),
        base_revision: head.revision,
        base_hash: head.content_hash().unwrap(),
        action,
    }
}

fn apply(host: &mut AuthoringHost, key: &str, action: WorkspaceAction) {
    let command = request(host, key, action);
    host.execute_workspace_with_audit(
        HostRequest::Apply {
            request: Box::new(command),
        },
        AuditStamp::human("game-export-test", "2026-11-02T20:00:00Z").unwrap(),
    )
    .unwrap();
}

fn create_area(
    host: &mut AuthoringHost,
    project: ProjectId,
    module: ModuleId,
    name: &str,
) -> AreaId {
    let document = prepare_module_terrain(
        project,
        module,
        &format!("game-export-{name}"),
        name,
        NewTerrainSettings::default(),
    )
    .unwrap();
    let area = document.area_id;
    let reviewed = host
        .execute_workspace(HostRequest::ReviewNewZone {
            module_id: module,
            document: Box::new(document.clone()),
        })
        .unwrap()
        .receipt
        .unwrap();
    host.execute_workspace_with_audit(
        HostRequest::CreateNewZone {
            request: Box::new(reviewed.request),
            document: Box::new(document),
        },
        AuditStamp::human("game-export-test", "2026-11-02T20:00:00Z").unwrap(),
    )
    .unwrap();
    host.execute_workspace(HostRequest::Save).unwrap();
    area
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one transaction checks saved identity, tampering, pending recovery and partial selection"
)]
fn saved_game_plan_pins_exact_selected_modules_and_refuses_stale_or_partial_sources() {
    let fixture = Fixture::new();
    let mut host = AuthoringHost::new(&fixture.0).unwrap();
    host.execute_workspace(HostRequest::Create).unwrap();
    let project = ProjectId::deterministic("game-export-project");
    let other = ProjectId::deterministic("game-export-other-project");
    let first = ModuleId::deterministic("game-export-first-module");
    let second = ModuleId::deterministic("game-export-second-module");
    let foreign = ModuleId::deterministic("game-export-foreign-module");
    apply(
        &mut host,
        "project",
        WorkspaceAction::CreateProject {
            id: project,
            name: "Jeu indépendant".into(),
        },
    );
    apply(
        &mut host,
        "other-project",
        WorkspaceAction::CreateProject {
            id: other,
            name: "Autre jeu".into(),
        },
    );
    for (key, owner, module) in [
        ("first", project, first),
        ("second", project, second),
        ("foreign", other, foreign),
    ] {
        apply(
            &mut host,
            key,
            WorkspaceAction::CreateModule {
                project_id: owner,
                id: module,
                name: format!("Module {key}"),
            },
        );
    }
    host.execute_workspace(HostRequest::Save).unwrap();
    let area_a = create_area(&mut host, project, first, "first-map");
    let area_b = create_area(&mut host, project, second, "second-map");
    let _ = create_area(&mut host, other, foreign, "foreign-map");
    let game = GameConfiguration {
        version: GAME_CONFIGURATION_VERSION,
        title: "Jeu indépendant".into(),
        summary: "Aventure".into(),
        max_cooperative_places: None,
        player_movement: None,
        icon: None,
        logo: None,
        background: None,
        contents: vec![
            GameContent {
                module_id: first,
                areas: vec![area_a],
            },
            GameContent {
                module_id: second,
                areas: vec![area_b],
            },
        ],
        entry: GameLocation {
            module_id: second,
            area_id: area_b,
        },
        defaults: PlayerDefaults {
            quality: VisualQualityTier::High,
            display_mode: DisplayMode::Borderless,
            master_volume: 80,
            music_volume: 60,
            reduce_motion: false,
            subtitles: true,
        },
    };
    apply(
        &mut host,
        "game",
        WorkspaceAction::ConfigureGame {
            project_id: project,
            before: None,
            after: Some(Box::new(game)),
        },
    );
    let dirty = host
        .execute_workspace(HostRequest::Inspect)
        .unwrap()
        .head
        .unwrap();
    let expected = dirty.content_hash().unwrap();
    assert!(
        host.game_export_plan(project, expected)
            .err()
            .unwrap()
            .contains("Save the workspace")
    );
    host.execute_workspace(HostRequest::Save).unwrap();
    let plan = host.game_export_plan(project, expected).unwrap();
    assert_eq!(plan.workspace_hash, expected);
    assert_eq!(plan.game.game_id(), project);
    assert_eq!(
        plan.modules
            .iter()
            .map(|module| module.module_id)
            .collect::<Vec<_>>(),
        vec![first, second]
    );
    assert_eq!(plan.modules[1].primary_area, area_b);
    assert!(plan.modules.iter().all(|module| module.origin.is_none()));
    assert!(
        host.game_export_plan(project, ContentHash::from_bytes([42; 32]))
            .is_err()
    );
    let authority = fixture.0.join("workspace-v1");
    let saved_file = authority.join("authoring.json");
    let original = std::fs::read(&saved_file).unwrap();
    std::fs::write(&saved_file, b"externally altered").unwrap();
    assert!(
        host.game_export_plan(project, expected)
            .err()
            .unwrap()
            .contains("changed outside")
    );
    std::fs::write(&saved_file, &original).unwrap();
    let pending = authority.join("authoring.pending");
    std::fs::write(&pending, b"interrupted fixture").unwrap();
    assert!(
        host.game_export_plan(project, expected)
            .err()
            .unwrap()
            .contains("interrupted")
    );
    assert_eq!(std::fs::read(&pending).unwrap(), b"interrupted fixture");
    assert_eq!(std::fs::read(&saved_file).unwrap(), original);
    std::fs::remove_file(pending).unwrap();
    assert!(host.game_export_plan(project, expected).is_ok());
    assert!(host.game_export_module(project, foreign, expected).is_err());
    let module = host.game_export_module(project, first, expected).unwrap();
    assert_eq!(module.project_id, project);
    assert_eq!(module.module_id, first);
    assert_eq!(module.zones.len(), 1);
    assert_eq!(module.zones[0].area_id, area_a);
    assert_eq!(module.workspace_hash, Some(expected));

    host.execute(AuthoringRequest::OpenManaged { area_id: area_a })
        .unwrap();
    assert!(host.game_export_plan(project, expected).is_err());
    host.execute(AuthoringRequest::Close).unwrap();
    assert!(host.game_export_plan(project, expected).is_ok());

    // Adding a second map leaves a valid authoring configuration, but the
    // current exporter refuses to leak an unselected map into the package.
    let _ = create_area(&mut host, project, first, "first-extra-map");
    let current = host
        .execute_workspace(HostRequest::Inspect)
        .unwrap()
        .head
        .unwrap()
        .content_hash()
        .unwrap();
    assert!(
        host.game_export_plan(project, current)
            .err()
            .unwrap()
            .contains("partial module export")
    );
}
