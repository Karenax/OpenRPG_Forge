use forge_nwn_rules::ItemCatalog;
use forge_nwn_runtime::{M5Save, NwnTrace, compare_m5, m5::M5Error, run_m5};
use std::path::PathBuf;

#[test]
fn m4_copy_migrates_without_inventing_a_trace_and_diff_exposes_divergence() {
    let bundle = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../forge_aurora_bridge/tests/fixtures/ab_proving.module-migration-v1");
    let report = run_m5(&bundle, 2026).unwrap();
    let catalog = ItemCatalog::synthetic().unwrap();
    let original = serde_json::to_string(&report.save.m4).unwrap();
    let copy = original.clone();
    let migrated = M5Save::from_json(&copy, &catalog).unwrap();
    assert_eq!(migrated.m4, report.save.m4);
    assert_eq!(
        migrated.metadata.source_schema,
        report.migration.from_schema
    );
    assert!(migrated.trace.entries.is_empty());
    assert_eq!(migrated.trace.module, "migrated-m4");
    let reopened = M5Save::from_json(&migrated.to_json_pretty().unwrap(), &catalog).unwrap();
    assert_eq!(reopened, migrated);
    assert_eq!(serde_json::to_string(&report.save.m4).unwrap(), original);
    assert_eq!(copy, original);

    assert_eq!(report.repeated_transitions, 2);
    assert!(report.resume_idempotent);
    assert_eq!(report.m4.oracle_status, "not-run");
    assert!(compare_m5(&report, &report).matches);
    let mut divergent = report.clone();
    let mut entries = divergent.trace.entries.clone();
    entries[0].detail.push_str(" changed");
    divergent.trace = NwnTrace::from_entries(divergent.trace.module.clone(), 2026, entries);
    let diff = compare_m5(&report, &divergent);
    assert!(!diff.matches);
    assert!(
        diff.divergences
            .iter()
            .any(|entry| entry.path == "trace.entriesSha256")
    );
}

#[test]
fn corrupted_or_unknown_legacy_save_is_refused_without_changing_original() {
    let bundle = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../forge_aurora_bridge/tests/fixtures/ab_proving.module-migration-v1");
    let report = run_m5(&bundle, 2026).unwrap();
    let catalog = ItemCatalog::synthetic().unwrap();
    let original = serde_json::to_string(&report.save.m4).unwrap();
    let mut corrupted = report.save.m4.clone();
    corrupted.rules.characters[0].current_hp = 999;
    let copy = serde_json::to_string(&corrupted).unwrap();
    assert!(matches!(
        M5Save::from_json(&copy, &catalog),
        Err(M5Error::Save(_))
    ));

    let mut unknown = report.save.m4.clone();
    unknown.schema = "forge.aurora-m4-save@999".into();
    let copy = serde_json::to_string(&unknown).unwrap();
    assert!(matches!(
        M5Save::from_json(&copy, &catalog),
        Err(M5Error::UnsupportedSchema(_))
    ));
    assert!(matches!(
        M5Save::from_json("{broken", &catalog),
        Err(M5Error::Json(_))
    ));
    assert_eq!(serde_json::to_string(&report.save.m4).unwrap(), original);
}
