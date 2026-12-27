#[path = "support/standalone_fixture.rs"]
mod fixture;

use forge_core::{CommandId, EntityId, canonical_json_sha256};
use forge_delivery::{archive, install, module_runtime, orpmod};
use forge_gameplay::{
    ActionObservation, GameAction, GameRequest, GameSession, GameplayCapability, ScriptDefinition,
    ScriptInstruction, ScriptOperation, ScriptPermissions,
};
use forge_project::{
    module_package::ModulePackageManifest, zone_authoring::session::ZoneEditSession,
};
use std::fs;

#[test]
fn admitted_package_runs_only_declared_script_without_mutating_on_refusal() {
    let fixture = fixture::Fixture::new();
    let mut game = fixture.with_gameplay(&fixture.first);
    let source = fixture.root().join("harbor");
    let manifest_path = source.join("module.json");
    let mut manifest =
        ModulePackageManifest::from_bytes(&fs::read(&manifest_path).unwrap()).unwrap();
    let entry = manifest
        .zones
        .iter_mut()
        .find(|zone| zone.area_id == game.area)
        .unwrap();
    let zone_path = source.join(&entry.archive_path);
    let mut zone = ZoneEditSession::from_archive_bytes(&fs::read(&zone_path).unwrap()).unwrap();
    let document = zone.head().corrections.gameplay.as_deref().unwrap();
    let script = EntityId::deterministic("soc-21/script");
    let document = document
        .with_script_definition(ScriptDefinition {
            id: script,
            name: "Message".into(),
            permissions: ScriptPermissions::default(),
            steps: vec![ScriptInstruction {
                id: EntityId::deterministic("soc-21/message"),
                operation: ScriptOperation::Message {
                    text: "Bonjour".into(),
                },
            }],
        })
        .unwrap();
    let mut denied = document.creator_configuration();
    denied
        .required_capabilities
        .retain(|cap| *cap != GameplayCapability::SandboxedScripts);
    assert!(document.with_creator_configuration(denied).is_err());

    entry.gameplay_sha256 = Some(canonical_json_sha256(&document).unwrap());
    let edit = zone
        .head()
        .prepare_gameplay(Some(document), CommandId::deterministic("soc-21/author"))
        .unwrap();
    zone.execute(&edit).unwrap();
    let bytes = zone.archive_bytes().unwrap();
    fs::write(&zone_path, &bytes).unwrap();
    entry.archive_sha256 = forge_core::bytes_sha256(&bytes);
    entry.head_hash = zone.head().content_hash().unwrap();
    let file = manifest
        .files
        .iter_mut()
        .find(|file| file.path == entry.archive_path)
        .unwrap();
    file.bytes = bytes.len() as u64;
    file.sha256 = entry.archive_sha256;
    game.archive_hash = entry.archive_sha256;
    game.head_hash = entry.head_hash;
    fs::write(&manifest_path, manifest.to_bytes().unwrap()).unwrap();
    let (mut descriptor, _) = archive::inspect(&game.archive).unwrap();
    descriptor.version.clone_from(&manifest.module_version);
    game.archive = fixture.root().join("soc-script.orpmod");
    let (_, revision) = orpmod::pack(&source, descriptor, &game.archive, false).unwrap();
    game.revision = revision;
    let root = fixture.installation("soc-script");
    let state = install::apply(&fixture.prepare_new(&game, "soc-script", "Script")).unwrap();
    let package =
        install::package_root(&root, &state.active.packs[&game.module.to_string()]).unwrap();
    let loaded = module_runtime::load(&package, game.area, None).unwrap();
    let document = loaded
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let mut session =
        GameSession::new(document.clone(), loaded.zone.head().content_hash().unwrap()).unwrap();
    let request = GameRequest {
        command_id: CommandId::deterministic("soc-21/run"),
        expected_sequence: session.state().sequence,
        actor: document.player,
        action: GameAction::RunScript { script },
    };
    let observation = ActionObservation {
        line_of_sight: true,
        confirmed_contact: true,
        water_contact: false,
    };
    session.execute(&request, observation).unwrap();
    let before = session.save_bytes().unwrap();
    let denied = GameRequest {
        command_id: CommandId::deterministic("soc-21/denied"),
        expected_sequence: session.state().sequence,
        action: GameAction::RunScript {
            script: EntityId::deterministic("soc-21/undeclared"),
        },
        ..request
    };
    assert!(session.execute(&denied, observation).is_err());
    assert_eq!(session.save_bytes().unwrap(), before);
}
