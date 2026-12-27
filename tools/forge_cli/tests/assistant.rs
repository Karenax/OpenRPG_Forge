use forge_cli::assistant;
use forge_core::{CommandId, ContentHash, Vec3};
use forge_project::{
    assistant::{
        planning::{PlanProposal, PlannedOperation},
        selection::{Region, Selection},
    },
    audit::AuditStamp,
    authoring::{AuthoringRequest, host::AuthoringHost, new_terrain},
};
use serde_json::{Value, json};
use std::{path::Path, process::Command};

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_forge_cli"))
        .args(args)
        .output()
        .unwrap()
}

fn output(args: &[&str]) -> Value {
    let result = cli(args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn create(root: &Path) -> forge_core::AreaId {
    std::fs::create_dir(root).unwrap();
    let mut host = AuthoringHost::new(root).unwrap();
    let state = host
        .execute(AuthoringRequest::CreateZone {
            document: Box::new(new_terrain("cli-parity", "zone", "Original").unwrap()),
        })
        .unwrap();
    let area = state.zone_head.unwrap().base.terrain.area_id;
    host.execute(AuthoringRequest::Save).unwrap();
    area
}

fn preview_and_approve(
    cli_root: &Path,
    area: forge_core::AreaId,
    scope_file: &Path,
    proposal_file: &Path,
) -> (Value, Value, PlanProposal, CommandId) {
    let scope = Selection {
        zone_properties: true,
        ..Selection::default()
    };
    let region = Region {
        minimum: Vec3::new(-5.0, -5.0, -5.0),
        maximum: Vec3::new(5.0, 5.0, 5.0),
    };
    std::fs::write(
        scope_file,
        serde_json::to_vec(&json!({"selection":scope,"region":region})).unwrap(),
    )
    .unwrap();
    let root = cli_root.to_str().unwrap();
    let area_text = area.to_string();
    let scope_text = scope_file.to_str().unwrap();
    let proposal_text = proposal_file.to_str().unwrap();
    let context = output(&[
        "assistant-context",
        "--root",
        root,
        "--area",
        &area_text,
        "--scope",
        scope_text,
    ]);
    let context_hash = ContentHash::parse(context["context_hash"].as_str().unwrap()).unwrap();
    let plan = PlanProposal {
        context_hash,
        summary: "Rename".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::RenameZone {
            name: "Variant".into(),
        }],
    };
    std::fs::write(proposal_file, serde_json::to_vec(&plan).unwrap()).unwrap();
    let command = CommandId::deterministic("cli-parity");
    let command_text = command.to_string();
    let args = [
        "--root",
        root,
        "--area",
        &area_text,
        "--scope",
        scope_text,
        "--proposal",
        proposal_text,
        "--command-id",
        &command_text,
        "--proposer",
        "cli-fixture",
        "--at",
        "2026-10-22T12:00:00Z",
    ];
    let mut preview_args = vec!["assistant-preview"];
    preview_args.extend(args);
    let review = output(&preview_args);
    let mut apply_args = vec!["assistant-apply"];
    apply_args.extend(args);
    let wrong = "0".repeat(64);
    apply_args.extend(["--approve-review", &wrong]);
    assert!(!cli(&apply_args).status.success());
    apply_args.pop();
    let hash = review["review_hash"].as_str().unwrap();
    apply_args.push(hash);
    let applied = output(&apply_args);
    (review, applied, plan, command)
}

#[test]
fn cli_preview_apply_and_history_share_native_receipts_and_reject_wrong_approval() {
    let parent = std::env::temp_dir().join(format!("forge-cli-assistant-{}", std::process::id()));
    std::fs::create_dir(&parent).unwrap();
    let cli_root = parent.join("cli");
    let native_root = parent.join("native");
    let area = create(&cli_root);
    assert_eq!(area, create(&native_root));
    let scope_file = parent.join("scope.json");
    let proposal_file = parent.join("proposal.json");
    let (review, applied, plan, command) =
        preview_and_approve(&cli_root, area, &scope_file, &proposal_file);
    let hash = review["review_hash"].as_str().unwrap();
    let root = cli_root.to_str().unwrap();
    let area_text = area.to_string();

    let mut host = assistant::open(&native_root, area, false).unwrap();
    let input = assistant::read_scope(&scope_file).unwrap();
    let (native_scope, native_review) = assistant::preview(
        &mut host,
        &input,
        &plan,
        command,
        AuditStamp::ai("cli-fixture", "2026-10-22T12:00:00Z").unwrap(),
    )
    .unwrap();
    assert_eq!(review, assistant::review_output(&native_review).unwrap());
    let native = assistant::apply(
        &mut host,
        &native_scope,
        &native_review,
        ContentHash::parse(hash).unwrap(),
    )
    .unwrap();
    assert_eq!(
        applied["head_hash"],
        json!(native.zone_head.unwrap().content_hash().unwrap())
    );
    let native_receipt = host.assistant_receipt(command).unwrap().unwrap();
    drop(host);
    let cli_host = assistant::open(&cli_root, area, false).unwrap();
    assert_eq!(
        cli_host.assistant_receipt(command).unwrap().unwrap(),
        native_receipt
    );
    drop(cli_host);

    let expected = applied["head_hash"].as_str().unwrap();
    let undo = CommandId::deterministic("cli-undo").to_string();
    let common = [
        "--root",
        root,
        "--area",
        &area_text,
        "--actor",
        "cli-user",
        "--at",
        "2026-10-22T12:00:01Z",
    ];
    let mut history = vec!["assistant-history"];
    history.extend(common);
    history.extend(["--expected-head", expected, "--command-id", &undo]);
    let undone = output(&history);
    assert!(!cli(&history).status.success());
    let redo = CommandId::deterministic("cli-redo").to_string();
    let mut history = vec!["assistant-history"];
    history.extend(common);
    history.extend([
        "--expected-head",
        undone["head_hash"].as_str().unwrap(),
        "--command-id",
        &redo,
        "--redo",
    ]);
    output(&history);
    let mut host = assistant::open(&cli_root, area, false).unwrap();
    assert_eq!(
        host.execute(AuthoringRequest::Inspect)
            .unwrap()
            .zone_head
            .unwrap()
            .effective()
            .unwrap()
            .0
            .name,
        "Variant"
    );
    drop(host);
    let resolved = parent.canonicalize().unwrap();
    assert_eq!(
        resolved.parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    assert!(
        resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("forge-cli-assistant-")
    );
    std::fs::remove_dir_all(resolved).unwrap();
}

fn managed_workspace() -> (std::path::PathBuf, forge_core::AreaId) {
    use forge_core::{ModuleId, ProjectId};
    use forge_project::{
        authoring::{
            creation::{NewTerrainSettings, prepare_module_terrain},
            workspace::WorkspaceHostRequest as W,
        },
        workspace::session::{WorkspaceAction, WorkspaceRequest},
    };

    let root = std::env::temp_dir().join(format!("forge-cli-managed-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut host = AuthoringHost::new(&root).unwrap();
    host.execute_workspace(W::Create).unwrap();
    let project = ProjectId::deterministic("cli-managed-project");
    let module = ModuleId::deterministic("cli-managed-module");
    for (key, action) in [
        (
            "project",
            WorkspaceAction::CreateProject {
                id: project,
                name: "Project".into(),
            },
        ),
        (
            "module",
            WorkspaceAction::CreateModule {
                project_id: project,
                id: module,
                name: "Module".into(),
            },
        ),
    ] {
        let head = host.execute_workspace(W::Inspect).unwrap().head.unwrap();
        host.execute_workspace(W::Apply {
            request: Box::new(WorkspaceRequest {
                command_id: CommandId::deterministic(key),
                base_hash: head.content_hash().unwrap(),
                base_revision: head.revision,
                action,
            }),
        })
        .unwrap();
    }
    let document = Box::new(
        prepare_module_terrain(
            project,
            module,
            "zone",
            "Original",
            NewTerrainSettings::default(),
        )
        .unwrap(),
    );
    let area = document.area_id;
    let review = host
        .execute_workspace(W::ReviewNewZone {
            module_id: module,
            document: document.clone(),
        })
        .unwrap()
        .receipt
        .unwrap();
    host.execute_workspace(W::CreateNewZone {
        request: Box::new(review.request),
        document,
    })
    .unwrap();
    host.execute_workspace(W::Save).unwrap();
    drop(host);
    (root, area)
}

#[test]
fn managed_cli_uses_workspace_transactions_and_reopens_the_saved_zone() {
    let (root, area) = managed_workspace();
    let scope_file = root.join("scope.json");
    let proposal_file = root.join("proposal.json");
    let region = Region {
        minimum: Vec3::new(-5.0, -5.0, -5.0),
        maximum: Vec3::new(5.0, 5.0, 5.0),
    };
    std::fs::write(&scope_file, serde_json::to_vec(&json!({
        "selection": Selection { zone_properties: true, ..Selection::default() }, "region": region
    })).unwrap()).unwrap();
    let root_text = root.to_str().unwrap();
    let area_text = area.to_string();
    let scope_text = scope_file.to_str().unwrap();
    let context = output(&[
        "assistant-context",
        "--root",
        root_text,
        "--area",
        &area_text,
        "--managed",
        "--scope",
        scope_text,
    ]);
    let proposal = PlanProposal {
        context_hash: ContentHash::parse(context["context_hash"].as_str().unwrap()).unwrap(),
        summary: "Rename managed zone".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::RenameZone {
            name: "Managed variant".into(),
        }],
    };
    std::fs::write(&proposal_file, serde_json::to_vec(&proposal).unwrap()).unwrap();
    let command = CommandId::deterministic("cli-managed-rename").to_string();
    let common = [
        "--root",
        root_text,
        "--area",
        &area_text,
        "--managed",
        "--scope",
        scope_text,
        "--proposal",
        proposal_file.to_str().unwrap(),
        "--command-id",
        &command,
        "--proposer",
        "managed-fixture",
        "--at",
        "2026-10-22T12:00:00Z",
    ];
    let mut args = vec!["assistant-preview"];
    args.extend(common);
    let preview = output(&args);
    args[0] = "assistant-apply";
    args.extend(["--approve-review", preview["review_hash"].as_str().unwrap()]);
    let result = output(&args);
    let mut host = assistant::open(&root, area, true).unwrap();
    let state = host.execute(AuthoringRequest::Inspect).unwrap();
    let head = state.zone_head.unwrap();
    assert_eq!(json!(head.content_hash().unwrap()), result["head_hash"]);
    assert_eq!(head.effective().unwrap().0.name, "Managed variant");
    drop(host);
    let resolved = root.canonicalize().unwrap();
    assert_eq!(
        resolved.parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    assert!(
        resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("forge-cli-managed-")
    );
    std::fs::remove_dir_all(resolved).unwrap();
}
