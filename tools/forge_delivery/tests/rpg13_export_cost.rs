//! Opt-in qualification of a specific Studio-exported RPG13 package.
use forge_core::{AreaId, CommandId, bytes_sha256};
use forge_delivery::module_runtime;
use forge_gameplay::{ActionObservation, GameAction, GameRequest, GameSession, GameplayEvent};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires an explicitly pinned synthetic Studio export"]
fn exported_ability_debits_authored_stamina() {
    let package = PathBuf::from(env::var_os("FORGE_RPG13_PACKAGE").expect("package path"));
    let cache = PathBuf::from(env::var_os("FORGE_RPG13_CACHE").expect("cache path"));
    let area: AreaId = env::var("FORGE_RPG13_AREA")
        .expect("area")
        .parse()
        .expect("area ID");
    let expected_package = env::var("FORGE_RPG13_PACKAGE_SHA256").expect("package hash");
    let expected_head = env::var("FORGE_RPG13_HEAD_SHA256").expect("head hash");
    assert_eq!(area.to_string(), "651d5f09-dce7-5121-a36e-98438f537a55");
    assert_eq!(
        expected_package,
        "37ab8f6b32e4568d6dd9db05fc914a08fefbd2a241d5257763d6f250550adb61"
    );
    assert_eq!(
        expected_head,
        "270a1e951afb48061c50b0712d1f153468e5e324355ed19f4b4888bf4b20fbba"
    );
    assert_eq!(
        bytes_sha256(&fs::read(&package).expect("read package")).to_string(),
        expected_package
    );
    let loaded = module_runtime::load(&package, area, Some(&cache)).expect("admit exported module");
    let head_hash = loaded.zone.head().content_hash().expect("zone hash");
    assert_eq!(head_hash.to_string(), expected_head);
    let document = loaded
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .expect("exported gameplay")
        .clone();
    let player = document.player;
    assert_eq!(player.to_string(), "9782122d-5907-5601-b3e8-4c0159102809");
    let ability = document
        .simulation
        .as_ref()
        .expect("simulation")
        .abilities
        .iter()
        .find(|ability| ability.name == "Capacité RPG13 témoin")
        .expect("authored ability");
    assert_eq!(ability.range_m, 3.5);
    assert_eq!(ability.stamina_cost, 7);
    let ability_id = ability.id;
    assert_eq!(
        ability_id.to_string(),
        "b2cb8479-84de-5b98-b1c8-03c6f3875076"
    );
    assert!(document.ability_ids_for(player).contains(&ability_id));
    let mut game = GameSession::new(document, head_hash).expect("initial exported game");
    let before = game.state().actors[&player].stamina;
    let request = GameRequest {
        command_id: CommandId::deterministic("rpg13-export/use"),
        expected_sequence: game.state().sequence,
        actor: player,
        action: GameAction::UseAbility {
            ability: ability_id,
            target: player,
        },
    };
    let receipt = game
        .execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                ..Default::default()
            },
        )
        .expect("use exported ability");
    assert!(receipt.events.contains(&GameplayEvent::AbilityUsed {
        ability: ability_id,
        target: player
    }));
    assert_eq!(game.state().actors[&player].stamina, before - 7);
    println!(
        "RPG13 exported ability: stamina {before} -> {}",
        game.state().actors[&player].stamina
    );
}
