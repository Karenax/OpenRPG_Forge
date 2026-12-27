use super::*;
use forge_core::{ProjectId, bytes_sha256};
use forge_gameplay::native_storage::GameStorage;
use forge_project::workspace::launcher::DerivedGameManifest;
use serde_json::json;

fn manifest(fixture: &Fixture) -> DerivedGameManifest {
    let game_id = ProjectId::deterministic("save-boundaries/game");
    let module = fixture.gameplay.module_id;
    let area = fixture.area_id;
    let value = json!({
        "schema": "forge.game-launch-manifest",
        "version": 1,
        "game_id": game_id,
        "source_workspace_hash": fixture.source_hash,
        "save_namespace": format!("games/{game_id}/saves"),
        "configuration": {
            "version": 1, "title": "Save boundary", "summary": "",
            "icon": null, "logo": null, "background": null,
            "contents": [{"module_id": module, "areas": [area]}],
            "entry": {"module_id": module, "area_id": area},
            "defaults": {"quality": "medium", "display_mode": "windowed",
                "master_volume": 100, "music_volume": 100,
                "reduce_motion": false, "subtitles": true}
        }
    });
    DerivedGameManifest::from_bytes(&serde_json::to_vec(&value).unwrap()).unwrap()
}

fn run(root: &Path) -> Vec<ContentHash> {
    let author = root.join("workspace");
    let sessions = root.join("game-sessions");
    let user = root.join("player");
    fs::create_dir(&author).unwrap();
    let (_, mut host, fixture) = setup_at(author.clone(), "three-spaces");
    let manifest = manifest(&fixture);
    // The Studio passes session_root/saves. The installed launcher uses
    // user_root/<validated manifest namespace>.
    let trial_root = sessions.join("saves");
    let campaign_root = user.join(manifest.save_namespace());
    let module = fixture.gameplay.module_id.to_string();
    let area = fixture.area_id.to_string();
    let trial_file = trial_root.join(&module).join(&area).join("authoring.json");
    let campaign_file = campaign_root
        .join(&module)
        .join(&area)
        .join("authoring.json");
    let source_file = authoring_path(&author, fixture.area_id);
    let initial = String::from_utf8(
        GameSession::new(fixture.gameplay.clone(), fixture.source_hash)
            .unwrap()
            .save_bytes()
            .unwrap(),
    )
    .unwrap();
    let changed = game_save_json(&fixture);
    assert_ne!(initial, changed);
    {
        let mut campaign = GameStorage::open(&campaign_root, &fixture.gameplay).unwrap();
        campaign.save(initial.as_bytes()).unwrap();
    }
    let mut trial = GameStorage::open(&trial_root, &fixture.gameplay).unwrap();
    trial.save(initial.as_bytes()).unwrap();
    let before_source = bytes_sha256(&fs::read(&source_file).unwrap());
    let before_campaign = bytes_sha256(&fs::read(&campaign_file).unwrap());
    host.execute(Request::StartPlaytest {
        expected_hash: fixture.source_hash,
    })
    .unwrap();
    trial.save(changed.as_bytes()).unwrap();
    drop(trial);
    let trial_hash = bytes_sha256(&fs::read(&trial_file).unwrap());
    host.execute(Request::StopPlaytest { diagnostics: None })
        .unwrap();
    let inspected = host.execute(Request::Inspect).unwrap().zone_head.unwrap();
    assert_eq!(inspected.content_hash().unwrap(), fixture.source_hash);
    assert_eq!(
        bytes_sha256(&fs::read(&source_file).unwrap()),
        before_source
    );
    assert_eq!(
        bytes_sha256(&fs::read(&campaign_file).unwrap()),
        before_campaign
    );
    assert_eq!(bytes_sha256(&fs::read(&trial_file).unwrap()), trial_hash);
    assert_eq!(fs::read(&source_file).unwrap(), fixture.source_bytes);
    let loaded = GameStorage::open_existing(&campaign_root, &fixture.gameplay)
        .unwrap()
        .unwrap();
    assert_eq!(
        loaded
            .resume_candidate(&fixture.gameplay, fixture.source_hash, false)
            .unwrap(),
        Some(before_campaign)
    );
    drop(loaded);
    let resumed = GameSession::resume(
        fixture.gameplay.clone(),
        fixture.source_hash,
        &fs::read(&trial_file).unwrap(),
        false,
    )
    .unwrap();
    assert_eq!(
        resumed.state().actors[&fixture.ids.player]
            .inventory
            .get(&fixture.ids.item),
        Some(&1)
    );
    host.execute(Request::Close).unwrap();
    drop(host);
    vec![before_source, trial_hash, before_campaign]
}

#[test]
fn configured_spaces_preserve_author_and_campaign_when_trial_is_abandoned_and_replayed() {
    let root = root("three-spaces");
    let first = root.join("first");
    let replay = root.join("replay");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&replay).unwrap();
    assert_eq!(run(&first), run(&replay));
    cleanup(root);
}
