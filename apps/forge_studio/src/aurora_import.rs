//! Native Studio entry point for the read-only Aurora diagnostic.

use forge_delivery::manifest;
use serde::Serialize;
use std::path::{Path, PathBuf};

fn workspace_bundle(root: &Path, bundle: &str) -> Result<PathBuf, String> {
    let relative = bundle.replace('\\', "/");
    manifest::relative(&relative)
        .map_err(|_| "Indiquez un dossier local sous l’espace de travail.".to_owned())?;
    let path = root.join(relative);
    manifest::safe_chain(&path)
        .map_err(|_| "Choisissez un dossier local sans lien ni redirection.".to_owned())?;
    if !path.is_dir() {
        return Err("Dossier Aurora introuvable dans l’espace de travail.".to_owned());
    }
    Ok(path)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuroraGameplayView {
    pub schema: String,
    pub module: String,
    pub seed: u64,
    pub winner: Option<String>,
    pub rounds: u32,
    pub party_hp: i32,
    pub guardian_hp: i32,
    pub quest_status: String,
    pub gold: i64,
    pub journal_entries: Vec<u32>,
    pub trace_entries: usize,
    pub trace_sha256: String,
    pub save_sha256: String,
    pub migration_accepted: bool,
    pub migration_restored: bool,
    pub resume_idempotent: bool,
    pub unsupported: Vec<String>,
    pub oracle_status: String,
    pub note: String,
}

fn gameplay(bundle: &Path, seed: u64) -> Result<AuroraGameplayView, String> {
    let report = forge_nwn_runtime::run_m5(bundle, seed).map_err(|error| error.to_string())?;
    Ok(AuroraGameplayView {
        schema: report.schema.clone(),
        module: report.m4.module.clone(),
        seed: report.m4.seed,
        winner: report.m4.winner.clone(),
        rounds: report.m4.rounds,
        party_hp: report.m4.party_hp,
        guardian_hp: report.m4.guardian_hp,
        quest_status: report.m4.quest_status.clone(),
        gold: report.m4.gold,
        journal_entries: report.m4.journal_entries.clone(),
        trace_entries: report.trace.entries.len(),
        trace_sha256: report.trace.entries_sha256.to_string(),
        save_sha256: report.save_sha256.to_string(),
        migration_accepted: report.migration.accepted,
        migration_restored: report.migration.restored,
        resume_idempotent: report.resume_idempotent,
        unsupported: report.m4.unsupported.clone(),
        oracle_status: report.m4.oracle_status.clone(),
        note: "Scénario de compatibilité synthétique ; aucune compatibilité NWN générale."
            .to_owned(),
    })
}

#[tauri::command]
pub async fn run_aurora_gameplay(bundle: String, seed: u64) -> Result<AuroraGameplayView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = forge_studio_frontend::launch_configuration::authoring_root()?
            .ok_or("Configurez l’espace de travail pour utiliser le diagnostic Aurora.")?;
        let bundle = workspace_bundle(&root, &bundle)?;
        gameplay(&bundle, seed)
    })
    .await
    .map_err(|error| format!("Scénario Aurora interrompu : {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("repository root")
            .join("crates/forge_aurora_bridge/tests/fixtures")
    }

    #[test]
    fn refuses_paths_outside_the_workspace() {
        let root = fixtures_root();
        let outside = root.parent().expect("fixture parent").to_string_lossy();
        for path in [outside.as_ref(), "..", "//invalid.example/share", ""] {
            assert!(workspace_bundle(&root, path).is_err());
        }
    }

    #[test]
    fn refuses_a_missing_bundle_directory() {
        let error = workspace_bundle(&fixtures_root(), "missing-bundle").expect_err("missing");
        assert!(error.contains("introuvable"), "{error}");
    }

    #[test]
    fn gameplay_view_exposes_compatibility_diagnostics() {
        let bundle = workspace_bundle(&fixtures_root(), "ab_proving.module-migration-v1")
            .expect("workspace bundle");
        let view = gameplay(&bundle, 2026).expect("gameplay");
        assert_eq!(view.quest_status, "completed");
        assert_eq!(view.guardian_hp, 0);
        assert!(view.trace_entries > 0);
        assert!(view.migration_accepted);
        assert!(view.migration_restored);
        assert!(view.resume_idempotent);
        assert_eq!(view.oracle_status, "not-run");
        assert!(!view.unsupported.is_empty());
    }
}
