#![cfg(not(target_arch = "wasm32"))]
use forge_core::{CommandId, ModuleId, ProjectId, bytes_sha256, document_store::DocumentStore};
use forge_project::{
    authoring::{host::AuthoringHost, new_terrain, workspace::WorkspaceHostRequest as Request},
    workspace::{
        ModuleEntry, ProjectEntry, WorkspaceHead,
        file_session::FileWorkspaceSession,
        objects::{ReviewedZone, ZoneObjectStore},
        session::{WorkspaceAction, WorkspaceRequest, WorkspaceSession},
    },
    zone_authoring::session::ZoneEditSession,
};

fn create_project_request(session: &WorkspaceSession, key: &str) -> WorkspaceRequest {
    WorkspaceRequest {
        command_id: CommandId::deterministic(key),
        base_hash: session.head().content_hash().unwrap(),
        base_revision: session.head().revision,
        action: WorkspaceAction::CreateProject {
            id: ProjectId::deterministic(key),
            name: key.into(),
        },
    }
}

#[test]
fn failed_save_preserves_edits_and_refuses_a_newer_authority() {
    let root = std::env::temp_dir().join(format!("forge-save-retry-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut file = FileWorkspaceSession::create(&root).unwrap();
    file.save().unwrap();
    let authority = root.join("workspace-v1");
    let saved = authority.join("authoring.json");
    let pending = authority.join("authoring.pending");
    let initial = std::fs::read(&saved).unwrap();
    file.execute(&create_project_request(file.session(), "local-edit"))
        .unwrap();
    let local = file.session().head().clone();

    // An interrupted staging file prevents a new write. Preserve it until reviewed.
    std::fs::write(&pending, b"interrupted staging").unwrap();
    assert!(file.save().is_err());
    assert!(file.is_dirty());
    assert_eq!(file.session().head(), &local);
    assert_eq!(std::fs::read(&saved).unwrap(), initial);
    assert_eq!(std::fs::read(&pending).unwrap(), b"interrupted staging");
    // Remove only the test-created obstruction, then retry without re-entering the edit.
    std::fs::remove_file(&pending).unwrap();
    file.save().unwrap();
    assert!(!file.is_dirty());
    let committed = std::fs::read(&saved).unwrap();
    assert_eq!(
        WorkspaceSession::from_archive_bytes(&committed)
            .unwrap()
            .head(),
        &local
    );

    file.execute(&create_project_request(file.session(), "second-local-edit"))
        .unwrap();
    let mut external = WorkspaceSession::from_archive_bytes(&committed).unwrap();
    external
        .execute(&create_project_request(&external, "external-edit"))
        .unwrap();
    let newer = external.archive_bytes().unwrap();
    // Simulate an external writer that does not honor the process lock.
    std::fs::write(&saved, &newer).unwrap();
    assert_eq!(
        file.save().unwrap_err(),
        "stored document changed; reopen before saving"
    );
    assert!(file.is_dirty());
    assert_eq!(std::fs::read(&saved).unwrap(), newer);
    assert!(
        file.session()
            .head()
            .projects
            .iter()
            .any(|p| p.name == "second-local-edit")
    );
    drop(file);
    let reopened = FileWorkspaceSession::open(&root).unwrap();
    assert_eq!(reopened.session().head(), external.head());
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn reopened_workspace_replays_history_once_and_keeps_undo() {
    let root = std::env::temp_dir().join(format!("forge-history-reopen-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut file = FileWorkspaceSession::create(&root).unwrap();
    file.execute(&create_project_request(file.session(), "history-a"))
        .unwrap();
    file.save().unwrap();
    file.execute(&create_project_request(file.session(), "history-b"))
        .unwrap();
    file.save().unwrap();
    let expected = file.session().head().clone();
    drop(file);

    let mut reopened = FileWorkspaceSession::open(&root).unwrap();
    assert_eq!(reopened.session().head(), &expected);
    assert_eq!(reopened.session().audit().len(), 2);
    let undo = WorkspaceRequest {
        command_id: CommandId::deterministic("history-undo"),
        base_hash: reopened.session().head().content_hash().unwrap(),
        base_revision: reopened.session().head().revision,
        action: WorkspaceAction::Undo,
    };
    reopened.execute(&undo).unwrap();
    assert_eq!(reopened.session().head().projects.len(), 1);
    assert_eq!(reopened.session().head().projects[0].name, "history-a");
    reopened.save().unwrap();
    drop(reopened);
    let reopened = FileWorkspaceSession::open(&root).unwrap();
    assert_eq!(reopened.session().audit().len(), 3);
    assert_eq!(reopened.session().head().projects.len(), 1);
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn recovered_pending_workspace_retains_undo_without_duplicate_commands() {
    let root = std::env::temp_dir().join(format!("forge-pending-history-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut file = FileWorkspaceSession::create(&root).unwrap();
    file.execute(&create_project_request(file.session(), "saved-project"))
        .unwrap();
    file.save().unwrap();
    file.execute(&create_project_request(file.session(), "pending-project"))
        .unwrap();
    let pending = file.session().archive_bytes().unwrap();
    drop(file);

    let authority = root.join("workspace-v1");
    let saved = std::fs::read(authority.join("authoring.json")).unwrap();
    std::fs::write(authority.join("authoring.pending"), &pending).unwrap();
    let mut host = AuthoringHost::new(&root).unwrap();
    host.execute_workspace(Request::Recover {
        expected_saved: Some(bytes_sha256(&saved)),
        expected_pending: bytes_sha256(&pending),
        promote: true,
    })
    .unwrap();
    drop(host);
    let mut reopened = FileWorkspaceSession::open(&root).unwrap();
    assert_eq!(reopened.session().audit().len(), 2);
    assert_eq!(reopened.session().head().projects.len(), 2);
    let undo = WorkspaceRequest {
        command_id: CommandId::deterministic("pending-history-undo"),
        base_hash: reopened.session().head().content_hash().unwrap(),
        base_revision: reopened.session().head().revision,
        action: WorkspaceAction::Undo,
    };
    reopened.execute(&undo).unwrap();
    assert_eq!(reopened.session().head().projects.len(), 1);
    assert_eq!(reopened.session().head().projects[0].name, "saved-project");
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn draft_journal_requires_identity_and_reviewed_version_and_preserves_corruption() {
    use forge_project::workspace::draft_recovery::{DraftIdentity, DraftJournal, FormDraft};
    let root = std::env::temp_dir().join(format!("forge-draft-journal-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let identity = DraftIdentity {
        project: ProjectId::deterministic("project-a"),
        area: forge_core::AreaId::deterministic("area-a"),
        form: "dialogue.reply".into(),
        object: "reply-a".into(),
    };
    let mut draft = FormDraft {
        schema_version: 1,
        identity: identity.clone(),
        base: bytes_sha256(b"saved revision"),
        source: serde_json::json!("durable"),
        baseline: serde_json::json!(["durable"]),
        fields: serde_json::json!(["draft"]),
    };
    let journal = DraftJournal::open(&root).unwrap();
    let first = journal.save(None, &draft).unwrap();
    assert_eq!(
        journal.inspect(&identity).unwrap(),
        Some((first, draft.clone()))
    );
    draft.fields = serde_json::json!(["newer"]);
    assert!(journal.save(None, &draft).is_err());
    let mut other = identity.clone();
    other.project = ProjectId::deterministic("project-b");
    assert!(journal.inspect(&other).is_err());
    let second = journal.save(Some(first), &draft).unwrap();
    assert_ne!(first, second);
    assert!(journal.save(Some(first), &draft).is_err());
    drop(journal);

    std::fs::write(root.join("authoring.pending"), b"{truncated pending").unwrap();
    let journal = DraftJournal::open(&root).unwrap();
    let review = journal.review_pending(&identity).unwrap();
    assert_eq!(review.saved.unwrap().hash, second);
    assert!(review.pending.draft.is_none());
    let broken_hash = bytes_sha256(b"{truncated pending");
    assert!(
        journal
            .resolve_pending(&identity, Some(second), broken_hash, true)
            .is_err()
    );
    assert!(
        journal
            .resolve_pending(&identity, Some(first), broken_hash, false)
            .is_err()
    );
    journal
        .resolve_pending(&identity, Some(second), broken_hash, false)
        .unwrap();
    assert_eq!(
        journal.inspect(&identity).unwrap(),
        Some((second, draft.clone()))
    );
    assert_eq!(
        std::fs::read(root.join(format!("recovery-{broken_hash}.json"))).unwrap(),
        b"{truncated pending"
    );
    drop(journal);

    let path = root.join("authoring.json");
    std::fs::write(&path, b"{truncated").unwrap();
    let journal = DraftJournal::open(&root).unwrap();
    assert!(journal.inspect(&identity).is_err());
    assert!(journal.save(None, &draft).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"{truncated");
    drop(journal);

    let mut foreign = draft.clone();
    foreign.identity = other;
    let foreign_bytes = serde_json::to_vec(&foreign).unwrap();
    let candidate = serde_json::to_vec(&draft).unwrap();
    std::fs::write(root.join("authoring.json"), &foreign_bytes).unwrap();
    std::fs::write(root.join("authoring.pending"), &candidate).unwrap();
    let journal = DraftJournal::open(&root).unwrap();
    assert!(
        journal
            .resolve_pending(
                &identity,
                Some(bytes_sha256(&foreign_bytes)),
                bytes_sha256(&candidate),
                true
            )
            .is_err()
    );
    assert_eq!(
        std::fs::read(root.join("authoring.json")).unwrap(),
        foreign_bytes
    );
    assert_eq!(
        std::fs::read(root.join("authoring.pending")).unwrap(),
        candidate
    );
    drop(journal);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn interrupted_workspace_recovery_is_explicit_hash_bound_and_preserves_versions() {
    let root =
        std::env::temp_dir().join(format!("forge-workspace-recovery-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut file = FileWorkspaceSession::create(&root).unwrap();
    file.save().unwrap();
    drop(file);
    let authority = root.join("workspace-v1");
    let saved_path = authority.join("authoring.json");
    let pending_path = authority.join("authoring.pending");
    let saved = std::fs::read(&saved_path).unwrap();
    std::fs::write(&pending_path, b"corrupt").unwrap();
    let mut host = AuthoringHost::new(&root).unwrap();
    assert!(host.execute_workspace(Request::Open).is_err());
    let review = host
        .execute_workspace(Request::ReviewRecovery)
        .unwrap()
        .recovery
        .unwrap();
    assert!(review.pending.head.is_none());
    let choice = |promote| Request::Recover {
        expected_saved: Some(bytes_sha256(&saved)),
        expected_pending: bytes_sha256(b"corrupt"),
        promote,
    };
    assert!(host.execute_workspace(choice(true)).is_err());
    assert_eq!(std::fs::read(&pending_path).unwrap(), b"corrupt");
    host.execute_workspace(choice(false)).unwrap();
    assert_eq!(std::fs::read(&saved_path).unwrap(), saved);
    assert_eq!(
        std::fs::read(authority.join(format!("recovery-{}.json", bytes_sha256(b"corrupt"))))
            .unwrap(),
        b"corrupt"
    );
    assert!(!pending_path.exists());

    let (area, zone, object, head) = candidate_zone();
    let candidate = WorkspaceSession::new(head.clone())
        .unwrap()
        .archive_bytes()
        .unwrap();
    std::fs::write(&pending_path, &candidate).unwrap();
    // The prior decision is stale, even when choosing to keep the saved version.
    assert!(host.execute_workspace(choice(false)).is_err());
    let request = Request::Recover {
        expected_saved: Some(bytes_sha256(&saved)),
        expected_pending: bytes_sha256(&candidate),
        promote: true,
    };
    assert!(
        host.execute_workspace(Request::ReviewRecovery)
            .unwrap()
            .recovery
            .unwrap()
            .pending
            .head
            .is_none()
    );
    assert!(host.execute_workspace(request.clone()).is_err());
    ZoneObjectStore::open(&authority)
        .unwrap()
        .publish(&object)
        .unwrap();
    assert_eq!(
        host.execute_workspace(Request::ReviewRecovery)
            .unwrap()
            .recovery
            .unwrap()
            .pending
            .head,
        Some(head.clone())
    );
    let source = root.join(area.to_string());
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("authoring.json"), &zone).unwrap();
    let source_lock = DocumentStore::open(&source).unwrap();
    assert!(host.execute_workspace(request.clone()).is_err());
    assert_eq!(std::fs::read(&saved_path).unwrap(), saved);
    drop(source_lock);
    let wire = serde_json::to_vec(&request).unwrap();
    host.execute_workspace(serde_json::from_slice(&wire).unwrap())
        .unwrap();
    assert!(!pending_path.exists());
    assert_eq!(std::fs::read(&saved_path).unwrap(), candidate);
    assert_eq!(std::fs::read(source.join("authoring.json")).unwrap(), zone);
    assert_eq!(
        std::fs::read(authority.join(format!("recovery-{}.json", bytes_sha256(&saved)))).unwrap(),
        saved
    );
    assert_eq!(
        std::fs::read(authority.join(format!("recovery-{}.json", bytes_sha256(&candidate))))
            .unwrap(),
        candidate
    );
    let opened = host.execute_workspace(Request::Open).unwrap();
    assert_eq!(opened.head, Some(head));
    assert!(!opened.dirty);
    assert!(host.execute_workspace(Request::ReviewRecovery).is_err());
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
}

fn candidate_zone() -> (forge_core::AreaId, Vec<u8>, ReviewedZone, WorkspaceHead) {
    let terrain = new_terrain("recovery", "zone", "Recovered zone").unwrap();
    let area = terrain.area_id;
    let zone = ZoneEditSession::from_initial_terrain(terrain)
        .unwrap()
        .archive_bytes()
        .unwrap();
    let object = ReviewedZone::from_bytes(&zone, bytes_sha256(&zone)).unwrap();
    let head = WorkspaceHead {
        projects: vec![ProjectEntry {
            id: object.project_id(),
            name: "Recovered project".into(),
            game: None,
            modules: vec![ModuleEntry {
                creator: None,
                passages: Vec::new(),
                id: ModuleId::deterministic("recovery-module"),
                name: "Recovered module".into(),
                origin: None,
                zones: vec![object.reference().clone()],
            }],
        }],
        ..WorkspaceHead::default()
    };
    (area, zone, object, head)
}
