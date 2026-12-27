//! Generic native module arguments; no workspace or Vault fallback.
use forge_core::{AreaId, ContentHash};
use forge_engine::WindowResizeRequest;
use forge_gameplay::native_storage::StartIntent;
use forge_project::VisualQualityTier;
use forge_project::workspace::launcher::DisplayMode;
use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    path::PathBuf,
};

#[derive(Debug, PartialEq, Eq)]
pub struct ModuleGameOptions {
    pub package: PathBuf,
    pub area_id: AreaId,
    pub cache_root: PathBuf,
    pub save_root: PathBuf,
    pub capture: Option<PathBuf>,
    pub exit_after_frames: Option<u32>,
    pub resize_request: Option<WindowResizeRequest>,
    pub expected_zone: Option<ExpectedZonePins>,
    pub expected_package_manifest: Option<ContentHash>,
    pub start_intent: StartIntent,
    /// Intent from the installed launcher, never proof of package admission.
    pub solo_passage: bool,
    pub solo_roundtrip: bool,
    pub default_quality: Option<VisualQualityTier>,
    /// Qualification-only scripted walk through the real player controller.
    #[cfg(feature = "qualification")]
    pub walk_report: Option<PathBuf>,
    /// Qualification-only target-support traversal plan.
    #[cfg(feature = "qualification")]
    pub walk_support_plan: Option<PathBuf>,
    /// Qualification-only target-support traversal report.
    #[cfg(feature = "qualification")]
    pub walk_support_report: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpectedZonePins {
    pub head_hash: ContentHash,
    pub archive_sha256: ContentHash,
}

/// Called after immutable package admission and before constructing a game scene.
pub fn verify_expected_zone(
    expected: Option<ExpectedZonePins>,
    actual_head: ContentHash,
    archive: &[u8],
) -> Result<(), String> {
    let Some(expected) = expected else {
        return Ok(());
    };
    if actual_head != expected.head_hash {
        return Err("Admitted module head differs from the reviewed Studio zone".into());
    }
    if forge_core::bytes_sha256(archive) != expected.archive_sha256 {
        return Err("Admitted module archive differs from the reviewed Studio archive".into());
    }
    Ok(())
}

impl ModuleGameOptions {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut arguments = arguments.into_iter();
        let (mut package, mut area_id, mut cache_root, mut save_root) = (None, None, None, None);
        let (mut capture, mut exit_after_frames) = (None, None);
        let (mut resize_at_frame, mut resize_width, mut resize_height) = (None, None, None);
        let (mut expected_head, mut expected_archive) = (None, None);
        let mut expected_package_manifest = None;
        let mut start_intent = StartIntent::Legacy;
        let mut solo_passage = false;
        let mut solo_roundtrip = false;
        let mut default_quality = None;
        #[cfg(feature = "qualification")]
        let mut walk_report = None;
        #[cfg(feature = "qualification")]
        let (mut walk_support_plan, mut walk_support_report) = (None, None);
        let mut seen = BTreeSet::new();
        while let Some(flag) = arguments.next() {
            let flag = flag.to_str().ok_or("Module option names must be Unicode")?;
            if !seen.insert(flag.to_owned()) {
                return Err(format!("Duplicate module option: {flag}"));
            }
            let value = arguments
                .next()
                .ok_or_else(|| format!("Missing value for {flag}"))?;
            match flag {
                "--module" => package = Some(PathBuf::from(value)),
                "--zone" => {
                    area_id = Some(
                        value
                            .to_str()
                            .ok_or("Invalid zone ID")?
                            .parse::<AreaId>()
                            .map_err(|error| error.to_string())?,
                    );
                }
                "--cache" => cache_root = Some(PathBuf::from(value)),
                "--save-root" => save_root = Some(PathBuf::from(value)),
                "--capture" => capture = Some(PathBuf::from(value)),
                "--resize-at-frame" => resize_at_frame = Some(parse_resize_part(flag, &value)?),
                "--resize-width" => resize_width = Some(parse_resize_part(flag, &value)?),
                "--resize-height" => resize_height = Some(parse_resize_part(flag, &value)?),
                "--expected-head" => {
                    expected_head = Some(parse_hash(&value, "expected head")?);
                }
                "--expected-archive-sha256" => {
                    expected_archive = Some(parse_hash(&value, "expected archive SHA-256")?);
                }
                "--expected-package-manifest-sha256" => {
                    expected_package_manifest =
                        Some(parse_hash(&value, "package manifest SHA-256")?);
                }
                "--start-intent" => start_intent = parse_start_intent(&value)?,
                forge_delivery::manifest::SOLO_PASSAGE_OPTION => match value.to_str() {
                    Some(forge_delivery::manifest::SOLO_PASSAGE_RUNTIME_CONTRACT) => {
                        solo_passage = true;
                    }
                    Some(forge_delivery::manifest::SOLO_ROUNDTRIP_RUNTIME_CONTRACT) => {
                        solo_passage = true;
                        solo_roundtrip = true;
                    }
                    _ => return Err("Contrat de passage solo inconnu.".into()),
                },
                "--default-quality" => default_quality = Some(parse_quality(&value)?),
                #[cfg(feature = "qualification")]
                "--walk-collisions" => walk_report = Some(PathBuf::from(value)),
                #[cfg(feature = "qualification")]
                "--walk-support-plan" => walk_support_plan = Some(PathBuf::from(value)),
                #[cfg(feature = "qualification")]
                "--walk-support-report" => walk_support_report = Some(PathBuf::from(value)),
                "--frames" => exit_after_frames = Some(parse_frame_limit(&value)?),
                _ => return Err(format!("Unknown module option: {flag}")),
            }
        }
        let options = Self {
            package: package.ok_or("--module is required")?,
            area_id: area_id.ok_or("--zone is required")?,
            cache_root: cache_root.ok_or("--cache is required")?,
            save_root: save_root.ok_or("--save-root is required")?,
            capture,
            exit_after_frames,
            resize_request: WindowResizeRequest::from_optional_parts(
                resize_at_frame,
                resize_width,
                resize_height,
            )?,
            expected_zone: expected_zone(expected_head, expected_archive)?,
            expected_package_manifest,
            start_intent,
            solo_passage,
            solo_roundtrip,
            default_quality,
            #[cfg(feature = "qualification")]
            walk_report,
            #[cfg(feature = "qualification")]
            walk_support_plan,
            #[cfg(feature = "qualification")]
            walk_support_report,
        };
        options.validate()?;
        Ok(options)
    }

    fn validate(&self) -> Result<(), String> {
        if self.solo_passage
            && (self.start_intent == StartIntent::Legacy
                || self.expected_package_manifest.is_none()
                || self.expected_zone.is_none())
        {
            return Err("Le passage nécessite les cartes vérifiées du jeu installé.".into());
        }
        for path in [&self.cache_root, &self.save_root]
            .into_iter()
            .chain(self.capture.iter())
        {
            if !path.is_absolute()
                || path.components().any(|part| {
                    matches!(
                        part,
                        std::path::Component::CurDir | std::path::Component::ParentDir
                    )
                })
            {
                return Err(
                    "Module cache, save and capture paths must be absolute and normalized".into(),
                );
            }
        }
        if self.capture.is_some() && self.exit_after_frames.is_none() {
            return Err("--capture requires an explicit --frames limit".into());
        }
        #[cfg(feature = "qualification")]
        if let Some(path) = &self.walk_report
            && (!path.is_absolute()
                || path.components().any(|part| {
                    matches!(
                        part,
                        std::path::Component::CurDir | std::path::Component::ParentDir
                    )
                }))
        {
            return Err("Module walk report path must be absolute and normalized".into());
        }
        #[cfg(feature = "qualification")]
        match (&self.walk_support_plan, &self.walk_support_report) {
            (None, None) => {}
            (Some(plan), Some(report)) => {
                for (label, path) in [("plan", plan), ("report", report)] {
                    if !path.is_absolute()
                        || path.components().any(|part| {
                            matches!(
                                part,
                                std::path::Component::CurDir | std::path::Component::ParentDir
                            )
                        })
                    {
                        return Err(format!(
                            "Module walk-support {label} path must be absolute and normalized"
                        ));
                    }
                }
                if plan == report {
                    return Err("Module walk-support plan and report paths must differ".into());
                }
                if self.walk_report.is_some() {
                    return Err(
                        "--walk-support-plan cannot be combined with --walk-collisions".into(),
                    );
                }
                if self.capture.is_some() || self.exit_after_frames.is_some() {
                    return Err(
                        "Walk-support qualification owns completion; --capture and --frames are not allowed"
                            .into(),
                    );
                }
                if self.expected_zone.is_none() || self.expected_package_manifest.is_none() {
                    return Err(
                        "Walk-support qualification requires zone and package-manifest pins".into(),
                    );
                }
                if !matches!(self.start_intent, StartIntent::Fresh) {
                    return Err("Walk-support qualification requires --start-intent fresh".into());
                }
            }
            _ => {
                return Err(
                    "--walk-support-plan and --walk-support-report must be supplied together"
                        .into(),
                );
            }
        }
        if self.expected_package_manifest.is_some() && self.expected_zone.is_none() {
            return Err("A package manifest pin requires the reviewed zone pin pair".into());
        }
        Ok(())
    }
}

fn parse_frame_limit(value: &OsStr) -> Result<u32, String> {
    let frames = value
        .to_str()
        .ok_or("Invalid module frame limit")?
        .parse::<u32>()
        .map_err(|error| error.to_string())?;
    if !(1..=60_000).contains(&frames) {
        return Err("Module frame limit must be between 1 and 60000".into());
    }
    Ok(frames)
}

fn parse_resize_part(flag: &str, value: &OsStr) -> Result<u32, String> {
    value
        .to_str()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("Invalid integer for {flag}"))
}

fn expected_zone(
    head: Option<ContentHash>,
    archive: Option<ContentHash>,
) -> Result<Option<ExpectedZonePins>, String> {
    match (head, archive) {
        (None, None) => Ok(None),
        (Some(head_hash), Some(archive_sha256)) => Ok(Some(ExpectedZonePins {
            head_hash,
            archive_sha256,
        })),
        _ => Err("--expected-head and --expected-archive-sha256 must be supplied together".into()),
    }
}

fn parse_start_intent(value: &OsString) -> Result<StartIntent, String> {
    let value = value.to_str().ok_or("Invalid game start intent")?;
    if value == "fresh" {
        return Ok(StartIntent::Fresh);
    }
    if let Some(hash) = value.strip_prefix("resume:") {
        return hash
            .parse::<ContentHash>()
            .map(StartIntent::Resume)
            .map_err(|error| format!("Invalid resume hash: {error}"));
    }
    Err("Invalid game start intent".into())
}

fn parse_quality(value: &OsString) -> Result<VisualQualityTier, String> {
    let tier = value.to_str().ok_or("Invalid default graphics quality")?;
    serde_json::from_value(serde_json::Value::String(tier.to_owned()))
        .map_err(|error| format!("Invalid default graphics quality: {error}"))
}

/// An absent default keeps legacy launches unchanged; malformed values are refused.
pub fn parse_default_display_mode(value: Option<&OsStr>) -> Result<Option<DisplayMode>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mode = value.to_str().ok_or("Invalid default display mode")?;
    serde_json::from_value(serde_json::Value::String(mode.to_owned()))
        .map(Some)
        .map_err(|error| format!("Invalid default display mode: {error}"))
}

fn parse_hash(value: &OsString, label: &str) -> Result<ContentHash, String> {
    value
        .to_str()
        .ok_or_else(|| format!("Invalid {label}"))?
        .parse::<ContentHash>()
        .map_err(|error| format!("Invalid {label}: {error}"))
}

#[cfg(all(test, feature = "qualification"))]
mod tests {
    use super::*;

    fn qualification_args(extra: &[&str]) -> Vec<OsString> {
        let zone = AreaId::deterministic("walk-support-test-zone").to_string();
        let head = forge_core::bytes_sha256(b"walk-support-test-head").to_string();
        let archive = forge_core::bytes_sha256(b"walk-support-test-archive").to_string();
        let manifest = forge_core::bytes_sha256(b"walk-support-test-manifest").to_string();
        [
            "--module",
            r"H:\fixture\module",
            "--zone",
            zone.as_str(),
            "--cache",
            r"H:\fixture\cache",
            "--save-root",
            r"H:\fixture\saves",
            "--expected-head",
            head.as_str(),
            "--expected-archive-sha256",
            archive.as_str(),
            "--expected-package-manifest-sha256",
            manifest.as_str(),
            "--start-intent",
            "fresh",
        ]
        .into_iter()
        .chain(extra.iter().copied())
        .map(OsString::from)
        .collect()
    }

    fn remove_option(arguments: &mut Vec<OsString>, flag: &str) {
        if let Some(index) = arguments
            .iter()
            .position(|value| value.as_os_str() == OsStr::new(flag))
        {
            arguments.drain(index..=index + 1);
        }
    }

    #[test]
    fn walk_support_requires_a_plan_and_report_pair() {
        let error = ModuleGameOptions::parse(qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
        ]))
        .expect_err("a support plan without its report path must be rejected");
        assert!(error.contains("must be supplied together"), "{error}");
    }

    #[test]
    fn walk_support_requires_pins_fresh_start_and_owns_completion() {
        let options = ModuleGameOptions::parse(qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
            "--walk-support-report",
            r"H:\fixture\walk-report.json",
        ]))
        .expect("a pinned fresh support traversal must parse");
        assert!(options.walk_support_plan.is_some());
        assert!(options.walk_support_report.is_some());

        let mut unpinned = qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
            "--walk-support-report",
            r"H:\fixture\walk-report.json",
        ]);
        remove_option(&mut unpinned, "--expected-package-manifest-sha256");
        let error = ModuleGameOptions::parse(unpinned)
            .expect_err("support qualification requires immutable package pins");
        assert!(
            error.contains("requires zone and package-manifest pins"),
            "{error}"
        );

        let mut legacy_start = qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
            "--walk-support-report",
            r"H:\fixture\walk-report.json",
        ]);
        remove_option(&mut legacy_start, "--start-intent");
        let error = ModuleGameOptions::parse(legacy_start)
            .expect_err("support qualification requires an explicit fresh start");
        assert!(error.contains("requires --start-intent fresh"), "{error}");

        let error = ModuleGameOptions::parse(qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
            "--walk-support-report",
            r"H:\fixture\walk-plan.json",
        ]))
        .expect_err("plan input and report output must be distinct");
        assert!(error.contains("paths must differ"), "{error}");

        let error = ModuleGameOptions::parse(qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
            "--walk-support-report",
            r"H:\fixture\walk-report.json",
            "--frames",
            "60",
        ]))
        .expect_err("a frame limit must not race the probe completion");
        assert!(error.contains("--frames are not allowed"), "{error}");

        let error = ModuleGameOptions::parse(qualification_args(&[
            "--walk-support-plan",
            r"H:\fixture\walk-plan.json",
            "--walk-support-report",
            r"H:\fixture\walk-report.json",
            "--walk-collisions",
            r"H:\fixture\collision-report.json",
        ]))
        .expect_err("obstacle and traversable support probes must stay separate");
        assert!(error.contains("cannot be combined"), "{error}");
    }
}
