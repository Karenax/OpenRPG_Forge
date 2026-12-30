use super::*;
use forge_gameplay::PlayerBodyProfile;
use forge_project::module_package::{
    MODULE_PLAYER_BODY_API_VERSION, ModulePackageError, minimum_zone_api,
};
use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};

#[test]
fn player_height_requires_new_api_even_after_undo_and_export() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    let mut doc = fixture
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let mut simulation = doc.simulation.clone().unwrap_or_default();
    simulation.player_body = Some(PlayerBodyProfile {
        version: 1,
        standing_height_m: 1.9,
    });
    doc = doc.with_simulation_definition(Some(simulation)).unwrap();
    let request = fixture
        .zone
        .head()
        .prepare_gameplay(Some(doc), CommandId::deterministic("player-height"))
        .unwrap();
    fixture.zone.execute(&request).unwrap();
    assert_eq!(
        minimum_zone_api(&fixture.zone),
        MODULE_PLAYER_BODY_API_VERSION
    );
    fixture
        .zone
        .execute(&ZoneRequest {
            command_id: CommandId::deterministic("undo-player-height"),
            expected_hash: fixture.zone.head().content_hash().unwrap(),
            expected_revision: fixture.zone.head().revision,
            action: ZoneAction::Undo,
        })
        .unwrap();
    assert_eq!(
        minimum_zone_api(&fixture.zone),
        MODULE_PLAYER_BODY_API_VERSION
    );
    let package = fixture.build(&temp.0.join("export")).unwrap();
    let loaded = module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("cache")),
    )
    .unwrap();
    assert_eq!(
        loaded.manifest.compatibility.module_api_version,
        MODULE_PLAYER_BODY_API_VERSION
    );
    let mut older = loaded.manifest.clone();
    older.compatibility.module_api_version = MODULE_PLAYER_BODY_API_VERSION - 1;
    assert!(matches!(
        older.open_zone_archive(package.area_id, &loaded.archive),
        Err(ModulePackageError::Compatibility)
    ));
}
