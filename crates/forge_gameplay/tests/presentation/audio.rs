//! Source languages, asset pinning, spatial rules and continuity of old saves.
use super::*;
use forge_core::{AssetId, Vec3};

fn clip(name: &str, version: u8) -> SoundPin {
    SoundPin {
        asset_id: AssetId::deterministic(name),
        sha256: ContentHash::from_bytes([version; 32]),
    }
}

fn french() -> SoundBinding {
    SoundBinding {
        target: SoundTarget::Cue {
            cue: id("first-cue"),
        },
        language: "fr".into(),
        clip: Some(clip("fr", 1)),
        subtitle: Some("Au moulin.".into()),
        gain_percent: 80,
        range_m: 12.0,
        fade_ms: 100,
    }
}

fn tracks(bindings: Vec<SoundBinding>) -> ZoneAudio {
    ZoneAudio {
        version: 1,
        fallback_language: "fr".into(),
        bindings,
    }
}

#[test]
fn language_selects_explicit_translation_then_base_then_authored_fallback() {
    let source = cinematic_source();
    let target = french().target;
    let english = SoundBinding {
        language: "en".into(),
        clip: None,
        subtitle: Some("At the mill.".into()),
        ..french()
    };
    let canadian = SoundBinding {
        language: "fr-ca".into(),
        clip: Some(clip("fr-ca", 2)),
        ..french()
    };
    let updated = source
        .with_audio(Some(tracks(vec![
            french(),
            english.clone(),
            canadian.clone(),
        ])))
        .unwrap();
    let library = updated.audio.as_ref().unwrap();
    assert_eq!(library.binding(target, "fr-CA"), Some(&canadian));
    assert_eq!(library.binding(target, "en-GB"), Some(&english));
    assert_eq!(library.binding(target, "de"), Some(&french()));
    assert_eq!(
        library.binding(
            SoundTarget::Cue {
                cue: id("second-cue")
            },
            "en"
        ),
        None
    );
    assert_eq!(updated.sound_pins().count(), 2);
    assert_eq!(
        updated.functional_hash().unwrap(),
        source.functional_hash().unwrap()
    );
    assert_eq!(updated.with_audio(None).unwrap(), source);
    let restored: GameplayDocument =
        serde_json::from_slice(&serde_json::to_vec(&updated).unwrap()).unwrap();
    assert_eq!(restored, updated);
}

#[test]
fn audio_is_optional_and_updating_a_translation_preserves_the_exact_cue_clock() {
    let source = cinematic_source();
    assert!(
        serde_json::to_value(&source)
            .unwrap()
            .get("audio")
            .is_none()
    );
    let mut game = session(source.clone());
    start(&mut game);
    advance(&mut game, 50_000_000);
    let bytes = game.save_bytes().unwrap();
    let translated = source.with_audio(Some(tracks(vec![french()]))).unwrap();
    let mut resumed = GameSession::resume(translated, game.source_hash(), &bytes, false).unwrap();
    let cue = resumed.cinematic_presentation().unwrap().unwrap();
    assert_eq!(cue.cue_elapsed_ns, 50_000_000);
    assert_eq!(cue.cue, id("first-cue"));
    assert_eq!(cue.text.as_deref(), Some("First line"));
    advance(&mut resumed, 50_000_000);
    assert_eq!(
        resumed.cinematic_presentation().unwrap().unwrap().cue,
        id("second-cue")
    );
}

#[test]
fn stale_bindings_conflicting_pins_and_impossible_mixes_are_rejected_atomically() {
    let source = cinematic_source();
    for invalid in [
        SoundBinding {
            target: SoundTarget::Cue { cue: id("missing") },
            ..french()
        },
        SoundBinding {
            target: SoundTarget::Effect { object: id("door") },
            ..french()
        },
        SoundBinding {
            gain_percent: 101,
            ..french()
        },
        SoundBinding {
            range_m: f32::NAN,
            ..french()
        },
        SoundBinding {
            fade_ms: 15_001,
            ..french()
        },
        SoundBinding {
            language: "und".into(),
            ..french()
        },
        SoundBinding {
            language: "en--gb".into(),
            ..french()
        },
        SoundBinding {
            clip: None,
            subtitle: None,
            ..french()
        },
        SoundBinding {
            clip: Some(clip("fr", 0)),
            ..french()
        },
    ] {
        assert!(source.with_audio(Some(tracks(vec![invalid]))).is_err());
    }
    assert!(
        source
            .with_audio(Some(tracks(vec![french(), french()])))
            .is_err()
    );
    let other = SoundBinding {
        language: "en".into(),
        clip: Some(clip("fr", 2)),
        ..french()
    };
    assert!(
        source
            .with_audio(Some(tracks(vec![french(), other])))
            .is_err()
    );
    let mut unknown = tracks(vec![french()]);
    unknown.version += 1;
    assert!(source.with_audio(Some(unknown)).is_err());
    assert!(source.audio.is_none());
}

#[test]
fn ambience_and_effects_follow_distance_camera_orientation_and_unloading() {
    let mut source = cinematic_source();
    let place = id("mill");
    source.places.push(PlaceDefinition {
        id: place,
        name: "Moulin".into(),
        position: Vec3::ZERO,
        links: vec![],
    });
    let ambience = SoundBinding {
        target: SoundTarget::Ambience { place },
        language: "und".into(),
        subtitle: None,
        ..french()
    };
    let music = SoundBinding {
        target: SoundTarget::Music { place },
        ..ambience.clone()
    };
    let effect = SoundBinding {
        target: SoundTarget::Effect { object: id("door") },
        ..ambience.clone()
    };
    let updated = source
        .with_audio(Some(tracks(vec![
            ambience.clone(),
            music.clone(),
            effect.clone(),
        ])))
        .unwrap();
    assert!(ambience.target.loops() && music.target.loops() && !effect.target.loops());
    assert_eq!(
        updated.audio.as_ref().unwrap().binding(music.target, "fr"),
        Some(&music)
    );
    let right = Vec3::new(1.0, 0.0, 0.0);
    let a = ambience.spatial_level(Vec3::new(-6.0, 0.0, 0.0), right, Vec3::ZERO);
    let b = ambience.spatial_level(Vec3::new(6.0, 0.0, 0.0), right, Vec3::ZERO);
    let c = ambience.spatial_level(Vec3::ZERO, right, Vec3::ZERO);
    assert!(a.pan > 0.99 && b.pan < -0.99 && (a.gain - b.gain).abs() < 0.0001);
    assert!(a.gain > 0.0 && a.gain < c.gain && c.pan.abs() < 0.001);
    for distance in [12.0, 12.1, 100.0] {
        assert_eq!(
            ambience.spatial_level(Vec3::new(distance, 0.0, 0.0), right, Vec3::ZERO),
            SoundLevel::default()
        );
    }
    assert_eq!(updated.with_audio(None).unwrap().sound_pins().count(), 0);
}
