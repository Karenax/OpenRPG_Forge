#![cfg(not(target_arch = "wasm32"))]
use forge_core::{AreaId, CommandId, ProjectId, bytes_sha256};
use forge_project::workspace::{
    draft_recovery::{DraftIdentity, DraftJournal, FormDraft},
    file_session::FileWorkspaceSession,
    recent_projects::{RecentRegistry, review_path},
    session::{WorkspaceAction, WorkspaceRequest},
};

fn make_project(root: &std::path::Path, id: ProjectId) {
    std::fs::create_dir(root).unwrap();
    let mut workspace = FileWorkspaceSession::create(root).unwrap();
    let request = WorkspaceRequest {
        command_id: CommandId::deterministic(format!("create-{id}")),
        base_revision: workspace.session().head().revision,
        base_hash: workspace.session().head().content_hash().unwrap(),
        action: WorkspaceAction::CreateProject {
            id,
            name: "Homonyme".into(),
        },
    };
    workspace.execute(&request).unwrap();
    workspace.save().unwrap();
}

#[test]
fn relocation_requires_project_identity_and_never_touches_drafts() {
    let root = std::env::temp_dir().join(format!("forge-recents-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let a = root.join("a");
    let b = root.join("b");
    let moved = root.join("moved");
    let registry_dir = root.join("registry");
    std::fs::create_dir(&registry_dir).unwrap();
    let id_a = ProjectId::deterministic("recent-a");
    let id_b = ProjectId::deterministic("recent-b");
    make_project(&a, id_a);
    make_project(&b, id_b);
    let draft_directory = a.join(".forge-drafts-v1").join("fixture");
    std::fs::create_dir_all(&draft_directory).unwrap();
    let identity = DraftIdentity {
        project: id_a,
        area: AreaId::deterministic("recent-area"),
        form: "dialogue.reply".into(),
        object: "reply".into(),
    };
    let draft = FormDraft {
        schema_version: 1,
        identity: identity.clone(),
        base: bytes_sha256(b"base"),
        source: serde_json::json!("durable"),
        baseline: serde_json::json!(["durable"]),
        fields: serde_json::json!(["newer draft"]),
    };
    let journal = DraftJournal::open(&draft_directory).unwrap();
    let draft_hash = journal.save(None, &draft).unwrap();
    drop(journal);
    let registry = RecentRegistry::open(&registry_dir).unwrap();
    let first = registry.attach(None, &a, id_a).unwrap();
    let original = a.canonicalize().unwrap();
    std::fs::rename(&a, &moved).unwrap();
    assert!(registry.attach(Some(first), &b, id_a).is_err());
    let (unchanged, list) = registry.inspect().unwrap();
    assert_eq!(unchanged, Some(first));
    assert_eq!(list.projects[0].root, original);
    let journal = DraftJournal::open(&moved.join(".forge-drafts-v1").join("fixture")).unwrap();
    assert_eq!(
        journal.inspect(&identity).unwrap(),
        Some((draft_hash, draft.clone()))
    );
    drop(journal);
    let second = registry.attach(Some(first), &moved, id_a).unwrap();
    assert_ne!(first, second);
    assert_eq!(
        registry.inspect().unwrap().1.projects[0].root,
        moved.canonicalize().unwrap()
    );
    assert!(registry.attach(Some(first), &b, id_b).is_err());
    let journal = DraftJournal::open(&moved.join(".forge-drafts-v1").join("fixture")).unwrap();
    assert_eq!(
        journal.inspect(&identity).unwrap(),
        Some((draft_hash, draft.clone()))
    );
    drop(journal);
    let live = FileWorkspaceSession::open(&moved).unwrap();
    let third = registry
        .remember_open(Some(second), &moved, live.session().head(), id_a)
        .unwrap();
    let canonical = moved.canonicalize().unwrap();
    let selected = registry
        .select(Some(third), id_a, Some((&canonical, live.session().head())))
        .unwrap();
    assert_eq!(registry.inspect().unwrap().1.active, Some(id_a));
    let saved_path = moved.join("workspace-v1").join("authoring.json");
    let saved_bytes = std::fs::read(&saved_path).unwrap();
    std::fs::write(
        &saved_path,
        std::fs::read(b.join("workspace-v1").join("authoring.json")).unwrap(),
    )
    .unwrap();
    assert!(
        registry
            .remember_open(Some(selected), &moved, live.session().head(), id_a)
            .is_err()
    );
    assert!(
        registry
            .select(
                Some(selected),
                id_a,
                Some((&canonical, live.session().head()))
            )
            .is_err()
    );
    assert_eq!(registry.inspect().unwrap().0, Some(selected));
    std::fs::write(saved_path, saved_bytes).unwrap();
    drop(live);
    verify_review_is_revision_bound(&registry, &b, id_b, selected);
    drop(registry);
    std::fs::remove_dir_all(root).unwrap();
}

fn verify_review_is_revision_bound(
    registry: &RecentRegistry,
    b: &std::path::Path,
    id_b: ProjectId,
    selected: forge_core::ContentHash,
) {
    let review = review_path(b).unwrap();
    assert_eq!(review.projects.len(), 1);
    assert_eq!(review.projects[0].id, id_b);
    let mut changed = FileWorkspaceSession::open(b).unwrap();
    let request = WorkspaceRequest {
        command_id: CommandId::deterministic("recent-change-after-review"),
        base_revision: changed.session().head().revision,
        base_hash: changed.session().head().content_hash().unwrap(),
        action: WorkspaceAction::CreateProject {
            id: ProjectId::deterministic("new-project"),
            name: "Nouveau".into(),
        },
    };
    changed.execute(&request).unwrap();
    changed.save().unwrap();
    drop(changed);
    assert!(
        registry
            .attach_reviewed(Some(selected), b, id_b, review.archive_hash)
            .is_err()
    );
    assert_eq!(registry.inspect().unwrap().0, Some(selected));
    let fresh = review_path(b).unwrap();
    assert!(
        registry
            .attach_reviewed(Some(selected), b, id_b, fresh.archive_hash)
            .is_ok()
    );
}
