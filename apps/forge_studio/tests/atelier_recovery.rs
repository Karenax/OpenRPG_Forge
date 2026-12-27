//! Disposable interruption test for the detached transform form.
#![cfg(not(target_arch = "wasm32"))]
use forge_core::{AreaId, ContentHash, ProjectId, Transform, bytes_sha256};
use forge_project::workspace::draft_recovery::{DraftIdentity, DraftJournal, FormDraft};
use forge_studio_frontend::{atelier_drafts::DraftScope, atelier_transform::TransformFields};

#[test]
fn detached_form_requires_identity_and_explicit_interrupted_version_choice() {
    let root = std::env::temp_dir().join(format!(
        "forge-atelier-recovery-{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let project = ProjectId::deterministic("atelier/project-a");
    let area = AreaId::deterministic("atelier/area");
    let base = ContentHash::from_bytes([7; 32]);
    let scope = DraftScope {
        project: project.to_string(),
        area: area.to_string(),
        object: "object-a".into(),
        base_hash: base.to_string(),
    };
    let identity = DraftIdentity {
        project,
        area,
        form: "atelier.transform".into(),
        object: scope.object.clone(),
    };
    let baseline =
        serde_json::to_value(TransformFields::from_transform(Transform::IDENTITY)).unwrap();
    let mut fields = TransformFields::from_transform(Transform::IDENTITY);
    fields.position[0] = "-".into();
    let draft = FormDraft {
        schema_version: 1,
        identity: identity.clone(),
        base,
        source: serde_json::to_value(&scope).unwrap(),
        baseline,
        fields: serde_json::to_value(fields).unwrap(),
    };
    let journal = DraftJournal::open(&root).unwrap();
    let first = journal.save(None, &draft).unwrap();
    assert!(journal.save(None, &draft).is_err());
    let mut foreign = identity.clone();
    foreign.project = ProjectId::deterministic("atelier/project-b");
    assert!(journal.inspect(&foreign).is_err());
    drop(journal);
    let mut interrupted = draft.clone();
    interrupted.fields["position"][0] = serde_json::json!("2.5");
    let bytes = serde_json::to_vec(&interrupted).unwrap();
    std::fs::write(root.join("authoring.pending"), &bytes).unwrap();
    let journal = DraftJournal::open(&root).unwrap();
    assert!(journal.inspect(&identity).is_err());
    let review = journal.review_pending(&identity).unwrap();
    assert_eq!(review.saved.unwrap().draft, Some(draft));
    assert_eq!(review.pending.draft, Some(interrupted.clone()));
    assert!(
        journal
            .resolve_pending(
                &identity,
                Some(first),
                ContentHash::from_bytes([0; 32]),
                true
            )
            .is_err()
    );
    journal
        .resolve_pending(&identity, Some(first), bytes_sha256(&bytes), true)
        .unwrap();
    drop(journal);
    let journal = DraftJournal::open(&root).unwrap();
    assert_eq!(journal.inspect(&identity).unwrap().unwrap().1, interrupted);
    drop(journal);
    std::fs::remove_dir_all(root).unwrap();
}
