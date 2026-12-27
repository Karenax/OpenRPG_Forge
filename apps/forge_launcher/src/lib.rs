#![deny(unsafe_code)]
use forge_delivery::cooperative_status::CampaignRestore;
use serde::{Deserialize, Serialize};

#[must_use]
pub fn has_embedded_script_reference(html: &str, name: &str, script: &[u8]) -> bool {
    if script.is_empty() {
        return false;
    }
    if html.contains(&format!("src=\"{name}\"")) {
        return true;
    }
    let hash = forge_core::bytes_sha256(script).to_string();
    html.contains(&format!("src=\"{name}?v={}\"", &hash[..16]))
}

#[must_use]
pub fn has_codex_payloads(
    script: &[u8],
    has_asset: impl Fn(&str) -> bool,
    require_text_only: bool,
) -> bool {
    let Some(manifest) = std::str::from_utf8(script)
        .ok()
        .and_then(|script| script.lines().next())
        .and_then(|line| line.strip_prefix("window.FORGE_CODEX = "))
        .and_then(|line| line.strip_suffix(';'))
        .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
    else {
        return false;
    };
    if require_text_only && manifest["illustrationsWithheld"].as_bool() != Some(true) {
        return false;
    }
    ["guide", "bestiaire"].into_iter().all(|section| {
        let Some(name) = manifest["files"][section].as_str() else {
            return false;
        };
        let fingerprint = name
            .strip_prefix(&format!("codex-{section}."))
            .and_then(|name| name.strip_suffix(".json"));
        fingerprint.is_some_and(|hash| {
            hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) && has_asset(name)
    })
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QualityPreset {
    Balanced,
    High,
    #[default]
    Ultra,
}

impl QualityPreset {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Équilibré",
            Self::High => "Élevé",
            Self::Ultra => "Ultra",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    Windowed,
    #[default]
    Borderless,
    Fullscreen,
}

impl DisplayMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Windowed => "Fenêtré",
            Self::Borderless => "Fenêtré plein écran",
            Self::Fullscreen => "Plein écran",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSettings {
    pub quality: QualityPreset,
    pub display_mode: DisplayMode,
    pub master_volume: u8,
    pub music_volume: u8,
    pub reduce_motion: bool,
    pub subtitles: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            quality: QualityPreset::Ultra,
            display_mode: DisplayMode::Borderless,
            master_volume: 82,
            music_volume: 64,
            reduce_motion: false,
            subtitles: true,
        }
    }
}

impl LauncherSettings {
    pub fn validate(self) -> Result<Self, String> {
        if self.master_volume > 100 {
            return Err("Le volume principal doit rester compris entre 0 et 100.".to_owned());
        }
        if self.music_volume > 100 {
            return Err("Le volume de la musique doit rester compris entre 0 et 100.".to_owned());
        }
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum LauncherCommand {
    Snapshot,
    GameView,
    InstallerStatus,
    BrowseInstallFolder {
        destination: String,
    },
    PrepareInstall {
        destination: String,
    },
    ApplyInstall,
    EnsurePlayerEntry,
    ReverifyInstalled,
    LaunchInstalled,
    PrepareRollback,
    ApplyRollback,
    StartUninstall,
    ApplyUninstall,
    CleanupUninstallHelper,
    SaveSettings {
        settings: LauncherSettings,
    },
    RequestLaunch,
    RequestEntryLaunch {
        selection: forge_delivery::installed_modules::ModuleSelection,
    },
    ListModules,
    RequestModuleLaunch {
        selection: forge_delivery::installed_modules::ModuleSelection,
    },
    RequestResume {
        resume: forge_delivery::installed_modules::ResumeSelection,
    },
    ReviewLegacySave {
        selection: forge_delivery::installed_modules::ModuleSelection,
    },
    ImportLegacySave {
        resume: forge_delivery::installed_modules::ResumeSelection,
    },
    GameStatus {
        launch_id: u32,
    },
    CooperativeStatus {
        player_count: Option<usize>,
    },
    HostLocalCooperative {
        code: Option<String>,
    },
    HostNetworkCooperative {
        address: String,
        code: Option<String>,
    },
    HostCooperativeParty {
        address: Option<String>,
        code: Option<String>,
        player_count: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_campaign: bool,
    },
    HostInternetCooperative {
        address: String,
        code: Option<String>,
        internet: CooperativeInternet,
        player_count: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_campaign: bool,
    },
    RecoverCooperative {
        address: Option<String>,
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        internet: Option<CooperativeInternet>,
        player_count: Option<usize>,
        recovery: forge_delivery::cooperative_status::CampaignRecovery,
        #[serde(default, skip_serializing_if = "CampaignRestore::is_committed")]
        restore: CampaignRestore,
    },
    PlayLocalCooperative,
    JoinLocalCooperative {
        invitation: String,
        code: Option<String>,
    },
    ReplaceCooperativeInvitation {
        seat: usize,
    },
    DisconnectCooperativeGuest {
        seat: usize,
    },
    StopLocalCooperative,
    Window {
        action: WindowAction,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CooperativeInternet {
    pub public_address: String,
    pub port: u16,
}

/// Process observation only; a running process is not proof that the game is ready.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum GameProcessStatus {
    Running,
    Exited {
        success: bool,
        exit_code: Option<i32>,
    },
    Superseded,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct InstalledAdventure {
    pub name: String,
    pub version: String,
    pub zones: Vec<forge_delivery::installed_modules::ModuleSelection>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RejectedAdventure {
    pub pack_id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum LauncherResponse {
    NotInstaller,
    InstallerReady {
        title: String,
        destination: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        browse_supported: bool,
    },
    InstallFolderSelected {
        destination: Option<String>,
    },
    InstallPrepared {
        destination: String,
        update: bool,
        already_installed: bool,
        entry: Option<String>,
        entry_error: Option<String>,
    },
    InstallCompleted {
        entry: Option<String>,
        entry_error: Option<String>,
    },
    PlayerEntryReady {
        path: String,
    },
    InstallRevalidated {
        entry: Option<String>,
        entry_error: Option<String>,
    },
    InstalledLauncherStarted {
        process_id: u32,
    },
    RollbackPrepared {
        available: bool,
    },
    RollbackCompleted,
    UninstallHelperReady {
        title: String,
        path: String,
    },
    UninstallHelperStarted {
        path: String,
    },
    UninstallCompleted {
        path: String,
        preserved_files: usize,
        preserved_packages: usize,
        #[serde(default)]
        counts_partial: bool,
    },
    UninstallNeedsAttention {
        path: String,
        reason: String,
    },
    UninstallCleanupRequested,
    Snapshot {
        settings: LauncherSettings,
        runtime_connected: bool,
        prototype_version: String,
    },
    SettingsSaved {
        settings: LauncherSettings,
    },
    GameView {
        game: forge_delivery::standalone::GameView,
        runtime_connected: bool,
        #[serde(default)]
        legacy_installation_found: bool,
    },
    LegacySaveReviewed {
        saved_hash: String,
    },
    LegacySaveImported,
    Modules {
        modules: Vec<InstalledAdventure>,
        rejected: Vec<RejectedAdventure>,
    },
    LaunchBlocked {
        code: String,
        reason: String,
    },
    LaunchStarted {
        process_id: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        launch_id: Option<u32>,
    },
    GameStatus {
        launch_id: u32,
        status: GameProcessStatus,
    },
    CooperativeStatus {
        hosted: bool,
        stopping: bool,
        player_count: usize,
        invitation: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        guest_invitations: Vec<String>,
        #[serde(default)]
        custom_code: bool,
        #[serde(default)]
        can_replace_invitation: bool,
        #[serde(default)]
        can_disconnect_guest: bool,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server: Option<CooperativeServerStatus>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recovery: Option<forge_delivery::cooperative_status::CampaignRecovery>,
    },
    WindowActionAccepted {
        action: WindowAction,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CooperativeServerStatus {
    /// Timestamp of the exact `StatusPublisher` sample carried by `simulation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation_sampled_at_ms: Option<u64>,
    /// Enables the explicit local timing-qualification accessibility bridge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing_diagnostics: Option<bool>,
    pub simulation: Option<forge_delivery::cooperative_status::SimulationStatus>,
    pub resources: CooperativeResources,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct CooperativeResources {
    pub cpu_percent_one_core: Option<f64>,
    /// Wall-clock bounds of the process-time interval used for the CPU value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_interval: Option<CpuInterval>,
    pub resident_bytes: Option<u64>,
    pub campaign_free_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CpuInterval {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_script_versions_match_the_embedded_bytes() {
        let script = b"const bridgeVersion = 2;";
        let hash = forge_core::bytes_sha256(script).to_string();
        let versioned = format!(
            "<script defer src=\"desktop.js?v={}\"></script>",
            &hash[..16]
        );
        let legacy = "<script defer src=\"desktop.js\"></script>";
        assert!(has_embedded_script_reference(
            &versioned,
            "desktop.js",
            script
        ));
        assert!(has_embedded_script_reference(legacy, "desktop.js", script));
        assert!(!has_embedded_script_reference(
            &versioned, "aube.js", script
        ));
        assert!(!has_embedded_script_reference(
            &versioned,
            "desktop.js",
            b"old"
        ));
        assert!(!has_embedded_script_reference(legacy, "desktop.js", b""));
    }

    #[test]
    fn codex_bundle_requires_both_versioned_payloads() {
        let guide = "codex-guide.0123456789abcdef.json";
        let bestiary = "codex-bestiaire.fedcba9876543210.json";
        let header = format!(
            "window.FORGE_CODEX = {{\"files\":{{\"guide\":\"{guide}\",\"bestiaire\":\"{bestiary}\"}}}};\n/* app */"
        );
        let both_payloads = |name: &str| name == guide || name == bestiary;
        assert!(has_codex_payloads(header.as_bytes(), both_payloads, false));
        assert!(!has_codex_payloads(header.as_bytes(), both_payloads, true));
        let text_only = header.replace("\"files\":", "\"illustrationsWithheld\":true,\"files\":");
        assert!(has_codex_payloads(
            text_only.as_bytes(),
            both_payloads,
            true
        ));
        assert!(!has_codex_payloads(
            text_only.as_bytes(),
            |name| name == guide,
            true
        ));
        let stale = header.replace(bestiary, "content.js");
        assert!(!has_codex_payloads(stale.as_bytes(), |_| true, false));
    }

    #[test]
    fn default_settings_are_valid_and_accessible() {
        let settings = LauncherSettings::default()
            .validate()
            .expect("defaults must stay valid");
        assert_eq!(settings.quality, QualityPreset::Ultra);
        assert_eq!(settings.display_mode, DisplayMode::Borderless);
        assert!(settings.subtitles);
        assert!(!settings.reduce_motion);
    }

    #[test]
    fn settings_reject_out_of_range_volumes() {
        let invalid = LauncherSettings {
            master_volume: 101,
            ..LauncherSettings::default()
        };
        assert!(invalid.validate().unwrap_err().contains("0 et 100"));
    }

    #[test]
    fn command_contract_round_trips_through_json() {
        let command = LauncherCommand::SaveSettings {
            settings: LauncherSettings::default(),
        };
        let encoded = serde_json::to_string(&command).expect("command must serialize");
        let decoded: LauncherCommand =
            serde_json::from_str(&encoded).expect("command must deserialize");
        assert_eq!(decoded, command);
    }

    #[test]
    fn cooperative_diagnostics_keep_the_previous_status_shape_readable() {
        let legacy = serde_json::json!({
            "simulation": null,
            "resources": {
                "cpu_percent_one_core": 1.5,
                "resident_bytes": 2,
                "campaign_free_bytes": 3
            }
        });
        let status: CooperativeServerStatus = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(status.simulation_sampled_at_ms, None);
        assert_eq!(status.resources.cpu_interval, None);
        assert_eq!(serde_json::to_value(&status).unwrap(), legacy);
        let timed = serde_json::json!({
            "simulation_sampled_at_ms": 1_766_450_000_123u64,
            "simulation": null,
            "resources": {
                "cpu_percent_one_core": 1.5,
                "cpu_interval": {"start_ms": 1_766_449_999_900u64, "end_ms": 1_766_450_000_900u64},
                "resident_bytes": 2,
                "campaign_free_bytes": 3
            }
        });
        let status: CooperativeServerStatus = serde_json::from_value(timed.clone()).unwrap();
        assert_eq!(status.simulation_sampled_at_ms, Some(1_766_450_000_123));
        assert_eq!(
            status.resources.cpu_interval,
            Some(CpuInterval {
                start_ms: 1_766_449_999_900,
                end_ms: 1_766_450_000_900
            })
        );
        assert_eq!(serde_json::to_value(&status).unwrap(), timed);
    }

    #[test]
    fn process_status_contract_keeps_legacy_launch_responses_readable() {
        let legacy = serde_json::json!({"kind": "launch-started", "process_id": 42});
        let decoded: LauncherResponse = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), legacy);
        let command = LauncherCommand::GameStatus { launch_id: 7 };
        assert_eq!(
            serde_json::to_value(command).unwrap(),
            serde_json::json!({"kind": "game-status", "launch_id": 7})
        );
        let status = LauncherResponse::GameStatus {
            launch_id: 7,
            status: GameProcessStatus::Exited {
                success: false,
                exit_code: Some(9),
            },
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["status"]["state"], "exited");
        assert_eq!(json["status"]["exit_code"], 9);
        assert_eq!(
            serde_json::from_value::<LauncherResponse>(json).unwrap(),
            status
        );
    }

    #[test]
    fn uninstall_response_accepts_the_previous_shape_and_partial_counts() {
        let mut value = serde_json::json!({
            "kind": "uninstall-completed", "path": "game/helper",
            "preserved_files": 0, "preserved_packages": 0
        });
        assert!(matches!(
            serde_json::from_value::<LauncherResponse>(value.clone()).unwrap(),
            LauncherResponse::UninstallCompleted {
                counts_partial: false,
                ..
            }
        ));
        value["counts_partial"] = true.into();
        assert!(matches!(
            serde_json::from_value::<LauncherResponse>(value).unwrap(),
            LauncherResponse::UninstallCompleted {
                counts_partial: true,
                ..
            }
        ));
    }

    #[test]
    fn module_launch_accepts_ids_only_and_rejects_invalid_or_extra_fields() {
        let selection = serde_json::json!({
            "module_id": "b65b7a97-77d4-58a1-9a0f-3304d680ff2c",
            "area_id": "30e53b52-88ff-50bf-8ded-18283e0a48d6",
        });
        let command = serde_json::json!({
            "kind": "request-module-launch", "selection": selection,
        });
        let parsed: LauncherCommand = serde_json::from_value(command.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), command);
        let mut invalid = command.clone();
        invalid["selection"]["area_id"] = "invalid".into();
        assert!(serde_json::from_value::<LauncherCommand>(invalid).is_err());
        let mut path_override = command;
        path_override["selection"]["executable"] = "foreign.exe".into();
        assert!(serde_json::from_value::<LauncherCommand>(path_override).is_err());
        let entry = serde_json::json!({
            "kind": "request-entry-launch", "selection": selection,
        });
        let parsed: LauncherCommand = serde_json::from_value(entry.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), entry);
    }

    #[test]
    fn standalone_game_view_round_trips_without_paths_or_executable_arguments() {
        let selection = serde_json::json!({
            "module_id": "b65b7a97-77d4-58a1-9a0f-3304d680ff2c",
            "area_id": "30e53b52-88ff-50bf-8ded-18283e0a48d6",
        });
        let mut response = serde_json::json!({
            "kind": "game-view",
            "runtime_connected": true,
            "legacy_installation_found": false,
            "game": {
                "game_id": "62284c67-e993-5a8e-a6e8-9932ea8d0cf1",
                "title": "Les deux criques",
                "summary": "Une aventure.",
                "entry": selection,
                "modules": [{"name": "Le port", "version": "1.0", "zones": [
                    {"name": "La crique", "selection": selection, "resume": {"status":"absent"}, "pending_resume": false}
                ]}],
            },
        });
        let parsed: LauncherResponse = serde_json::from_value(response.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), response);
        response["game"]["local_cooperative"] = true.into();
        let parsed: LauncherResponse = serde_json::from_value(response.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), response);
        let command: LauncherCommand = serde_json::from_value(serde_json::json!({
            "kind": "game-view"
        }))
        .unwrap();
        assert_eq!(command, LauncherCommand::GameView);
    }

    #[test]
    fn linked_save_projects_the_resident_without_redirecting_the_slot() {
        let anchor = serde_json::json!({
            "module_id": "b65b7a97-77d4-58a1-9a0f-3304d680ff2c",
            "area_id": "30e53b52-88ff-50bf-8ded-18283e0a48d6"
        });
        let resident = "62284c67-e993-5a8e-a6e8-9932ea8d0cf1";
        let zone = serde_json::json!({
            "name": "Le port",
            "selection": anchor,
            "resident_area_id": resident,
            "resume": {"status": "ready", "saved_hash": "a".repeat(64)},
            "pending_resume": false
        });
        let parsed: forge_delivery::standalone::GameViewZone =
            serde_json::from_value(zone.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), zone);
        let mut command = serde_json::json!({
            "kind": "request-resume",
            "resume": {"selection": anchor, "saved_hash": zone["resume"]["saved_hash"]}
        });
        let parsed: LauncherCommand = serde_json::from_value(command.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), command);
        command["resume"]["resident_area_id"] = resident.into();
        assert!(serde_json::from_value::<LauncherCommand>(command).is_err());
    }

    #[test]
    fn resume_command_accepts_only_selection_and_pinned_save() {
        let mut command = serde_json::json!({
            "kind": "request-resume",
            "resume": {
                "selection": {
                    "module_id": "b65b7a97-77d4-58a1-9a0f-3304d680ff2c",
                    "area_id": "30e53b52-88ff-50bf-8ded-18283e0a48d6"
                },
                "saved_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            }
        });
        let parsed: LauncherCommand = serde_json::from_value(command.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), command);
        command["resume"]["path"] = "foreign-save.json".into();
        assert!(serde_json::from_value::<LauncherCommand>(command).is_err());
    }

    #[test]
    fn recovery_choice_is_additive_and_defaults_to_the_validated_copy() {
        let mut command = serde_json::json!({
            "kind": "recover-cooperative",
            "address": null,
            "code": null,
            "player_count": null,
            "recovery": {"committed": "a".repeat(64), "interrupted": "b".repeat(64)}
        });
        let parsed: LauncherCommand = serde_json::from_value(command.clone()).unwrap();
        let LauncherCommand::RecoverCooperative {
            recovery, restore, ..
        } = parsed
        else {
            panic!("recover-cooperative command expected");
        };
        assert_eq!(restore, CampaignRestore::Committed);
        assert_eq!(recovery.committed.to_string(), "a".repeat(64));
        assert_eq!(recovery.interrupted.to_string(), "b".repeat(64));
        assert_eq!(
            serde_json::to_value(&LauncherCommand::RecoverCooperative {
                address: None,
                code: None,
                internet: None,
                player_count: None,
                recovery,
                restore,
            })
            .unwrap(),
            command
        );

        let selected = recovery.selecting(CampaignRestore::Interrupted);
        assert_eq!(selected.committed, recovery.committed);
        assert_eq!(selected.interrupted, recovery.interrupted);
        assert_eq!(selected.restore, CampaignRestore::Interrupted);
        command["restore"] = "interrupted".into();
        let parsed: LauncherCommand = serde_json::from_value(command.clone()).unwrap();
        let LauncherCommand::RecoverCooperative { restore, .. } = parsed else {
            panic!("recover-cooperative command expected");
        };
        assert_eq!(restore, CampaignRestore::Interrupted);
        assert_eq!(
            serde_json::to_value(&LauncherCommand::RecoverCooperative {
                address: None,
                code: None,
                internet: None,
                player_count: None,
                recovery,
                restore,
            })
            .unwrap(),
            command
        );
    }
}
