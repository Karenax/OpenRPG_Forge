//! Generic installed-module entry point shared by every admitted adventure.
mod audio;
mod camera_diagnostic;
mod character_creation;
mod companions;
mod cooperative;
mod environment;
mod evidence;
mod evidence_contract;
mod graphics;
mod imported;
pub mod input;
mod lights;
mod log_output;
mod manual;
mod narrative;
mod output;
mod player_preferences;
#[cfg(feature = "qualification")]
mod player_support_oracle;
#[cfg(feature = "qualification")]
mod player_support_walk;
#[cfg(feature = "qualification")]
mod player_walk;
mod rivers;
mod scene;
mod solo;
mod source_terrain;
mod species;
mod streamed;
pub mod studio;
mod temporal;
mod water;

use forge_project::workspace::launcher::PlayerMovement;
use std::{error::Error, ffi::OsString};

fn initial_player_preferences() -> Result<forge_core::player_preferences::PlayerPreferences, String>
{
    let mut initial = forge_core::player_preferences::PlayerPreferences::default();
    let Some(value) = std::env::var_os(forge_delivery::installed_modules::GAME_PLAYER_DEFAULTS_ENV)
    else {
        return Ok(initial);
    };
    let value = value
        .to_str()
        .ok_or("Réglages initiaux du joueur illisibles.")?;
    if value.len() > 4096 {
        return Err("Réglages initiaux du joueur trop volumineux.".into());
    }
    let authored: forge_project::workspace::launcher::PlayerDefaults =
        serde_json::from_str(value).map_err(|_| "Réglages initiaux du joueur invalides.")?;
    initial.audio.master = authored.master_volume;
    initial.audio.music = authored.music_volume;
    initial.subtitles = authored.subtitles;
    initial.reduce_motion = authored.reduce_motion;
    initial.validate()?;
    Ok(initial)
}

fn configured_movement() -> Result<PlayerMovement, String> {
    static MOVEMENT: std::sync::OnceLock<Result<PlayerMovement, String>> =
        std::sync::OnceLock::new();
    MOVEMENT
        .get_or_init(|| {
            let Some(data) =
                std::env::var_os(forge_delivery::installed_modules::GAME_PLAYER_MOVEMENT_ENV)
            else {
                return Ok(PlayerMovement::default());
            };
            let data = data.to_str().ok_or("Réglages de déplacement illisibles.")?;
            let movement: PlayerMovement =
                serde_json::from_str(data).map_err(|error| error.to_string())?;
            movement.validate().map_err(|error| error.to_string())?;
            Ok(movement)
        })
        .clone()
}

fn motion_profile() -> Result<forge_engine::amphibious_locomotion::MotionProfile, String> {
    let movement = configured_movement()?;
    let mut motion = forge_engine::amphibious_locomotion::MotionProfile::default();
    motion.sprint_speed_mps *= f32::from(movement.sprint_speed);
    // With unchanged gravity, the apex is proportional to the square of the impulse.
    motion.jump_impulse_mps *= f32::from(movement.jump_height).sqrt();
    Ok(motion)
}

#[cfg(test)]
#[path = "../../../../tools/forge_delivery/tests/support/installed_fixture.rs"]
mod installed_fixture;
#[cfg(test)]
#[allow(
    dead_code,
    reason = "Reuse the original qualification generator in runtime tests"
)]
#[path = "../../examples/source_fragment_module_fixture.rs"]
mod qualification_fixture;
#[cfg(test)]
#[path = "qualification_module_tests.rs"]
mod qualification_module_tests;

pub fn run(arguments: impl IntoIterator<Item = OsString>) -> Result<(), Box<dyn Error>> {
    run_inner(arguments, false, false)
}

/// One fresh renderer for the already committed destination. No invitation,
/// network role or transition command is accepted by this entry point.
pub fn run_solo_zone_worker(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    let revision = solo::worker::receive()?;
    let mut admitted = preflight(arguments, false, false)?;
    if admitted.options.solo_roundtrip {
        let rules =
            solo::rules_v2(&admitted)?.ok_or("Passage solo non disponible dans ce module.")?;
        let launch = solo::prepare_v2(&mut admitted, rules, Some(revision))?;
        let destination = launch.destination();
        launch.render(admitted)?;
        if let Some(next) = destination.get() {
            println!("{}{}", solo::worker::NEXT_MARKER, next);
        }
        return Ok(());
    }
    let rules = solo::rules(&admitted)?.ok_or("Passage solo non disponible dans ce module.")?;
    let launch = solo::prepare(&mut admitted, rules, Some(revision))?;
    launch.render(admitted)?;
    Ok(())
}

pub fn run_cooperative(
    server: bool,
    config: OsString,
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    let admitted = cooperative_preflight(arguments.iter().cloned())?;
    let path = std::path::Path::new(&config);
    if server {
        return cooperative::server::run(path, &admitted.loaded);
    }
    if !admitted.loaded.manifest.passages.is_empty() {
        return cooperative::scene_switch::run(path, &arguments, admitted);
    }
    run_cooperative_scene(&cooperative::read_config_bytes(path)?, admitted, None)
}

/// The module client uses a fresh renderer process when changing areas.
pub fn run_cooperative_zone_worker(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    let config = cooperative::scene_switch::receive_config()?;
    let admitted = cooperative_preflight(arguments)?;
    if admitted.loaded.manifest.passages.is_empty() {
        return Err("Ce module ne contient aucun passage.".into());
    }
    let change = cooperative::scene_switch::Destination::default();
    run_cooperative_scene(&config, admitted, Some(change.clone()))?;
    change.report()?;
    Ok(())
}

fn cooperative_preflight(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<PreparedModuleStart, Box<dyn Error>> {
    configured_movement()?;
    let admitted = preflight(arguments, false, false)?;
    if admitted.options.solo_passage {
        return Err("Un passage solo ne peut pas lancer une partie coopérative.".into());
    }
    if admitted.options.expected_zone.is_none()
        || admitted.options.expected_package_manifest.is_none()
    {
        return Err("La partie coopérative exige les empreintes du paquet et de la zone.".into());
    }
    Ok(admitted)
}

fn run_cooperative_scene(
    config: &[u8],
    admitted: PreparedModuleStart,
    destination: Option<cooperative::scene_switch::Destination>,
) -> Result<(), Box<dyn Error>> {
    let client = cooperative::client::Client::open(config, &admitted.loaded, destination)?;
    scene::run(
        admitted.options,
        admitted.loaded,
        false,
        false,
        admitted.default_display_mode,
        Some(client),
        None,
    )?;
    Ok(())
}

/// Exercise the server's inputs through the installed-module admission path.
#[cfg(feature = "qualification")]
pub fn check_server_module(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    use forge_gameplay::GameSession;
    use forge_project::authoring::playtest::PlaytestSnapshot;

    let admitted = preflight(arguments, false, false)?;
    let zone_pins = admitted
        .options
        .expected_zone
        .ok_or("Server module check requires the reviewed zone and archive hashes")?;
    let package_pin = admitted
        .options
        .expected_package_manifest
        .ok_or("Server module check requires the installed package manifest hash")?;
    let snapshot = PlaytestSnapshot::from_zone(admitted.loaded.zone.head(), zone_pins.head_hash)?;
    let document = snapshot
        .gameplay()
        .cloned()
        .ok_or("Server module check requires an authored gameplay document")?;
    let session = GameSession::new(document, zone_pins.head_hash)?;
    let report = serde_json::json!({
        "schema": "forge.server-module-check.v1",
        "module_id": session.document().module_id,
        "area_id": session.document().area_id,
        "head_hash": session.source_hash(),
        "archive_sha256": zone_pins.archive_sha256,
        "package_manifest_sha256": package_pin,
        "functional_hash": session.document().functional_hash()?,
        "actor_count": session.state().actors.len(),
        "object_count": session.state().objects.len(),
        "quest_count": session.state().quests.len(),
    });
    serde_json::to_writer_pretty(std::io::stdout().lock(), &report)?;
    println!();
    Ok(())
}

#[cfg(feature = "qualification")]
pub fn run_water_qualification(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    run_inner(arguments, true, false)
}

#[cfg(feature = "qualification")]
pub fn run_source_graph_qualification(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    run_inner(arguments, false, true)
}

fn run_inner(
    arguments: impl IntoIterator<Item = OsString>,
    water_qualification: bool,
    source_graph_qualification: bool,
) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    let mut admitted = preflight(
        arguments.iter().cloned(),
        water_qualification,
        source_graph_qualification,
    )?;
    if !water_qualification && !source_graph_qualification && admitted.options.solo_roundtrip {
        let rules =
            solo::rules_v2(&admitted)?.ok_or("Passage solo non disponible dans ce module.")?;
        let launch = solo::prepare_v2(&mut admitted, rules, None)?;
        let destination = launch.destination();
        launch.render(admitted)?;
        if let Some(revision) = destination.get() {
            solo::worker::run_roundtrip(&arguments, *revision)?;
        }
        return Ok(());
    }
    if !water_qualification
        && !source_graph_qualification
        && let Some(rules) = solo::rules(&admitted)?
    {
        let launch = solo::prepare(&mut admitted, rules, None)?;
        let destination = launch.destination();
        launch.render(admitted)?;
        if let Some(revision) = destination.get() {
            solo::worker::run(&arguments, *revision)?;
        }
        return Ok(());
    }
    scene::run(
        admitted.options,
        admitted.loaded,
        water_qualification,
        source_graph_qualification,
        admitted.default_display_mode,
        None,
        None,
    )
    .map_err(Into::into)
}

struct PreparedModuleStart {
    options: input::ModuleGameOptions,
    loaded: forge_delivery::module_runtime::LoadedModuleZone,
    default_display_mode: Option<forge_project::workspace::launcher::DisplayMode>,
}

fn preflight(
    arguments: impl IntoIterator<Item = OsString>,
    water_qualification: bool,
    source_graph_qualification: bool,
) -> Result<PreparedModuleStart, Box<dyn Error>> {
    let options = input::ModuleGameOptions::parse(arguments)?;
    let display_environment =
        std::env::var_os(forge_delivery::installed_modules::GAME_DEFAULT_DISPLAY_MODE_ENV);
    let default_display_mode = input::parse_default_display_mode(display_environment.as_deref())?;
    let loaded = forge_delivery::module_runtime::load(
        &options.package,
        options.area_id,
        Some(&options.cache_root),
    )?;
    if !source_companion_admission(
        options.expected_zone.is_some(),
        options.expected_package_manifest.is_some(),
        loaded
            .manifest
            .placement_companions
            .iter()
            .map(|item| item.kind),
    ) {
        loaded.reject_unhandled_placement_companions()?;
    }
    // The normal game prepares declared water through the same engine host as
    // qualification; incomplete inputs are rejected by scene::run.
    if water_qualification {
        if options.expected_zone.is_none() || options.expected_package_manifest.is_none() {
            return Err(
                "Water qualification requires exact reviewed module and transport pins".into(),
            );
        }
        if loaded.ocean()?.is_none() {
            return Err("Water qualification requires an explicit ocean binding".into());
        }
    }
    if source_graph_qualification
        && (options.expected_zone.is_none() || options.expected_package_manifest.is_none())
    {
        return Err(
            "Source-graph qualification requires exact reviewed module and transport pins".into(),
        );
    }
    input::verify_expected_zone(
        options.expected_zone,
        loaded.zone.head().content_hash()?,
        &loaded.archive,
    )?;
    if let Some(expected) = options.expected_package_manifest {
        forge_delivery::module_runtime::verify_transport_revision(&loaded, expected)?;
    }
    Ok(PreparedModuleStart {
        options,
        loaded,
        default_display_mode,
    })
}

/// Both entry paths require exact reviewed zone and transport pins before
/// source companions reach the common physics and effect admission.
fn source_companion_admission(
    has_zone_pins: bool,
    has_manifest_pin: bool,
    kinds: impl IntoIterator<Item = forge_project::module_package::ModulePlacementCompanionKind>,
) -> bool {
    use forge_project::module_package::ModulePlacementCompanionKind;
    has_zone_pins
        && has_manifest_pin
        && kinds.into_iter().all(|kind| {
            matches!(
                kind,
                ModulePlacementCompanionKind::Physics | ModulePlacementCompanionKind::Particles
            )
        })
}

/// Studio preview request on an isolated pipe. No paths or game commands.
pub fn preview_interface() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{Read, Write};
    let (doc, screen, band): (forge_gameplay::GameplayDocument, u8, usize) =
        serde_json::from_reader(std::io::stdin().lock().take(67_108_864))?;
    let frame =
        forge_engine::native_gameplay::render_interface_preview(doc, screen, band, |app| {
            character_creation::preview(app, screen, band);
        })?;
    let mut out = std::io::stdout().lock();
    out.write_all(b"FORGE-PREVIEW-1\n")?;
    out.write_all(&frame)?;
    Ok(())
}

#[cfg(test)]
mod qualification_scope_tests {
    // One Bevy renderer per process. The matrix runner supplies an existing
    // document on stdin and consumes a single frame without saving a game.
    #[test]
    #[ignore = "requires a verified adapter and an interface document on stdin"]
    fn interface_frame() -> Result<(), Box<dyn std::error::Error>> {
        use std::io::{Read, Write};
        let (doc, screen, band, size): (forge_gameplay::GameplayDocument, u8, usize, [u32; 2]) =
            serde_json::from_reader(std::io::stdin().lock().take(67_108_864))?;
        assert!(matches!(screen, 1..=14 | 16..=34));
        assert!(band == 0 || (screen == 14 && band <= 6));
        let frame = forge_engine::native_gameplay::render_interface_preview_at(
            doc,
            screen,
            band,
            size,
            matches!(screen, 14 | 16..=23).then_some(|app: &mut bevy::prelude::App| {
                super::character_creation::preview(app, screen, band);
            }),
        )?;
        let mut out = std::io::stdout().lock();
        out.write_all(b"FORGE-PREVIEW-1\n")?;
        out.write_all(&frame)?;
        Ok(())
    }

    use super::source_companion_admission;
    use forge_project::module_package::ModulePlacementCompanionKind::{Particles, Physics};

    #[test]
    fn only_fully_pinned_source_companions_can_reach_the_common_host() {
        assert!(source_companion_admission(true, true, [Physics]));
        for (zone_pin, manifest_pin) in [(false, true), (true, false), (false, false)] {
            assert!(!source_companion_admission(
                zone_pin,
                manifest_pin,
                [Physics],
            ));
            assert!(!source_companion_admission(
                zone_pin,
                manifest_pin,
                [Particles],
            ));
        }
        assert!(source_companion_admission(true, true, [Particles]));
        assert!(source_companion_admission(true, true, [Physics, Particles],));
    }
}
