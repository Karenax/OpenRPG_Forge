//! A real zone command and module, two languages, silence instead of protected media.
use super::*;
use forge_gameplay::{
    DialogueChoice, DialogueDefinition, DialogueNode, PlaceDefinition, SoundBinding, SoundPin,
    SoundTarget, ZoneAudio,
};
use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};

/// Two seconds of silent mono PCM, authored for media transport/clock assertions only.
fn silent_wav() -> Vec<u8> {
    let frames = 16_000_u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + 2 * frames).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(8000_u32.to_le_bytes());
    bytes.extend(16000_u32.to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((frames * 2).to_le_bytes());
    bytes.resize(44 + 32_000, 0);
    bytes
}

fn with_audio() -> Fixture {
    let mut fixture = Fixture::new(false);
    let mut doc = fixture
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let place = EntityId::deterministic("builder/venue");
    let dialogue = EntityId::deterministic("builder/talk");
    let node = EntityId::deterministic("builder/speech");
    doc.places.push(PlaceDefinition {
        id: place,
        name: "Camp".into(),
        position: Vec3::ZERO,
        links: vec![],
    });
    doc.actors[1].dialogue = Some(dialogue);
    doc.dialogues.push(DialogueDefinition {
        id: dialogue,
        start: node,
        nodes: vec![DialogueNode {
            id: node,
            text: "Salut.".into(),
            choices: vec![DialogueChoice {
                id: EntityId::deterministic("builder/close"),
                text: "Au revoir.".into(),
                condition: forge_gameplay::Condition::Always,
                effects: vec![],
                next: None,
            }],
        }],
    });
    let wav = silent_wav();
    let pin = SoundPin {
        asset_id: AssetId::deterministic("builder/silence"),
        sha256: bytes_sha256(&wav),
    };
    let voice = SoundBinding {
        target: SoundTarget::Dialogue { node },
        language: "fr".into(),
        clip: Some(pin),
        subtitle: None,
        gain_percent: 76,
        range_m: 12.0,
        fade_ms: 20,
    };
    let english = SoundBinding {
        language: "en".into(),
        clip: None,
        subtitle: Some("Hello.".into()),
        ..voice.clone()
    };
    let music = SoundBinding {
        target: SoundTarget::Music { place },
        language: "und".into(),
        ..voice.clone()
    };
    let doc = doc
        .with_audio(Some(ZoneAudio {
            version: 1,
            fallback_language: "fr".into(),
            bindings: vec![voice, english, music],
        }))
        .unwrap();
    let request = fixture
        .zone
        .head()
        .prepare_gameplay(Some(doc), CommandId::deterministic("builder/sound"))
        .unwrap();
    assert!(
        fixture
            .zone
            .head()
            .corrections
            .gameplay
            .as_ref()
            .unwrap()
            .audio
            .is_none()
    );
    assert_eq!(
        forge_project::module_package::minimum_zone_api(&fixture.zone),
        1
    );
    fixture.zone.execute(&request).unwrap();
    assert_eq!(
        forge_project::module_package::minimum_zone_api(&fixture.zone),
        forge_project::module_package::MODULE_GAMEPLAY_EXTENSIONS_API_VERSION
    );
    let path = "assets/sound.wav";
    let notice = "licenses/sound.txt";
    fixture.catalog.assets.push(GovernedImportAsset {
        id: pin.asset_id,
        name: "Silence".into(),
        kind: GovernedAssetKind::Audio,
        payload: GovernedAssetFile {
            path: path.into(),
            sha256: pin.sha256,
            bytes: wav.len() as u64,
        },
        provenance: AssetProvenance {
            source: "Original silent PCM fixture".into(),
            author: "Forge tests".into(),
            license: "CC0-1.0".into(),
            evidence: notice.into(),
            acquired_on: "2026-12-27".into(),
            rights: AssetRights {
                local_use: true,
                redistribution: RedistributionRights::Allowed,
                redistribution_evidence: Some(notice.into()),
            },
        },
        derived_from: None,
        transformations: vec![],
        authored_changes: false,
        durable_source: None,
        thumbnail: None,
    });
    fixture.payloads.insert(path.into(), wav);
    fixture.payloads.insert(
        notice.into(),
        b"Original silent PCM fixture. CC0-1.0".to_vec(),
    );
    fixture
}

fn publish(fixture: &Fixture, root: &std::path::Path) -> Result<ExportedModule, String> {
    let mut metadata = Fixture::metadata();
    metadata.rights = ModuleRights::Redistributable;
    build_zone(
        root,
        &fixture.zone.archive_bytes().unwrap(),
        fixture.zone.head().content_hash().unwrap(),
        metadata,
        fixture.catalog.clone(),
        fixture.payloads.clone(),
    )
}

#[test]
fn sound_history_languages_and_notice_survive_an_independent_export() {
    let temp = Temp::new();
    let mut fixture = with_audio();
    fixture.zone =
        ZoneEditSession::from_archive_bytes(&fixture.zone.archive_bytes().unwrap()).unwrap();
    let expected = fixture.zone.head().corrections.clone();
    for (key, action, present) in [
        ("undo", ZoneAction::Undo, false),
        ("redo", ZoneAction::Redo, true),
    ] {
        let request = ZoneRequest {
            command_id: CommandId::deterministic(format!("sound/{key}")),
            expected_hash: fixture.zone.head().content_hash().unwrap(),
            expected_revision: fixture.zone.head().revision,
            action,
        };
        fixture.zone.execute(&request).unwrap();
        // Undo removes the setting from the head, not from the immutable journal.
        let restored =
            ZoneEditSession::from_archive_bytes(&fixture.zone.archive_bytes().unwrap()).unwrap();
        assert_eq!(
            forge_project::module_package::minimum_zone_api(&restored),
            forge_project::module_package::MODULE_GAMEPLAY_EXTENSIONS_API_VERSION
        );
        assert_eq!(
            fixture
                .zone
                .head()
                .corrections
                .gameplay
                .as_ref()
                .unwrap()
                .audio
                .is_some(),
            present
        );
    }
    assert_eq!(fixture.zone.head().corrections, expected);
    let package = publish(&fixture, &temp.0.join("Voices")).unwrap();
    let manifest = orpmod::inspect(&package.package_path, true).unwrap();
    assert!(
        manifest
            .files
            .iter()
            .any(|f| f.path == "licenses/sound.txt")
    );
    assert_eq!(
        manifest
            .assets
            .iter()
            .filter(|a| a.asset_id == fixture.catalog.assets[1].id)
            .count(),
        1
    );
    fs::rename(&package.source_root, temp.0.join("offline")).unwrap();
    let loaded = module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("Cache")),
    )
    .unwrap();
    let doc = loaded.zone.head().corrections.gameplay.as_deref().unwrap();
    let target = SoundTarget::Dialogue {
        node: doc.dialogues[0].start,
    };
    let audio = doc.audio.as_ref().unwrap();
    let english = audio.binding(target, "en").unwrap();
    assert_eq!(english.subtitle.as_deref(), Some("Hello."));
    assert_eq!(english.clip, None);
    assert_eq!(
        audio.binding(target, "fr").unwrap().clip.unwrap().sha256,
        bytes_sha256(&silent_wav())
    );
    assert_eq!(
        loaded.read_payload("assets/sound.wav", 65536).unwrap(),
        silent_wav()
    );
    assert_eq!(
        loaded.read_payload("licenses/sound.txt", 512).unwrap(),
        fixture.payloads["licenses/sound.txt"]
    );
}

#[test]
fn private_music_is_local_only_and_a_modified_track_never_replaces_the_pin() {
    let temp = Temp::new();
    let mut fixture = with_audio();
    let refusal = temp.0.join("refused");
    let provenance = &mut fixture.catalog.assets[1].provenance;
    provenance.rights.redistribution = RedistributionRights::Forbidden;
    provenance.rights.redistribution_evidence = None;
    let local = fixture.build(&temp.0.join("local")).unwrap();
    assert!(orpmod::inspect(&local.package_path, false).is_ok());
    assert!(orpmod::inspect(&local.package_path, true).is_err());
    assert!(publish(&fixture, &refusal).is_err());
    assert!(!refusal.exists());
    fixture.catalog.assets[1].provenance.rights.local_use = false;
    assert!(fixture.build(&refusal).is_err());
    assert!(!refusal.exists());
    let mut changed = with_audio();
    let bytes = changed.payloads.get_mut("assets/sound.wav").unwrap();
    bytes[100] = 1;
    changed.catalog.assets[1].payload.sha256 = bytes_sha256(bytes);
    let error = changed.build(&refusal).unwrap_err();
    assert!(error.to_lowercase().contains("audio"), "{error}");
    assert!(!refusal.exists());
}
