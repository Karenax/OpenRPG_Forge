use forge_core::player_preferences::{
    INITIAL_PROFILE, MovementKey, PlayerPreferenceDocument, PlayerPreferences, PlayerProfile,
    storage,
};

#[test]
fn two_profiles_are_isolated_round_trip_reset_and_reject_conflicts() {
    let root = std::env::temp_dir().join(format!(
        "forge-player-preferences-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let game_a = root.join("game-a");
    let game_b = root.join("game-b");
    std::fs::create_dir_all(&game_a).unwrap();
    std::fs::create_dir_all(&game_b).unwrap();
    let (mut document, revision) = storage::read(&game_a).unwrap();
    assert_eq!(
        document.active_preferences().unwrap(),
        &PlayerPreferences::default()
    );
    let mut second = PlayerPreferences {
        sensitivity_percent: 60,
        text_scale_percent: 150,
        reduce_motion: true,
        ..PlayerPreferences::default()
    };
    second.movement.forward = MovementKey::Z;
    second.audio.language = "en".into();
    document.profiles.push(PlayerProfile {
        name: "Deuxième".into(),
        preferences: second.clone(),
    });
    document.active = "Deuxième".into();
    storage::save(&game_a, revision, &document).unwrap();
    let (mut reopened, saved_revision) = storage::read(&game_a).unwrap();
    assert_eq!(reopened.active_preferences().unwrap(), &second);
    let language = &reopened.active_preferences().unwrap().audio.language;
    assert_eq!(
        forge_core::localization::text(language, "launcher.resume", &[], None),
        "Resume"
    );
    let other = storage::read(&game_b).unwrap().0;
    assert_eq!(
        forge_core::localization::text(
            &other.active_preferences().unwrap().audio.language,
            "launcher.resume",
            &[],
            None,
        ),
        "Reprendre"
    );
    assert_eq!(
        storage::read(&game_b).unwrap().0,
        PlayerPreferenceDocument::default()
    );
    let before = std::fs::read(game_a.join("authoring.json")).unwrap();
    reopened.profiles[1].preferences.movement.forward = MovementKey::A;
    assert!(storage::save(&game_a, saved_revision, &reopened).is_err());
    assert_eq!(
        std::fs::read(game_a.join("authoring.json")).unwrap(),
        before
    );
    reopened.profiles[1].preferences = second;
    reopened.reset("Deuxième").unwrap();
    assert_eq!(
        reopened.active_preferences().unwrap(),
        &PlayerPreferences::default()
    );
    assert_eq!(
        reopened
            .profiles
            .iter()
            .find(|p| p.name == INITIAL_PROFILE)
            .unwrap()
            .preferences,
        PlayerPreferences::default()
    );
    storage::save(&game_a, saved_revision, &reopened).unwrap();
    assert_eq!(storage::read(&game_a).unwrap().0, reopened);
    assert!(storage::save(&game_a, saved_revision, &document).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn older_profiles_default_audio_and_invalid_audio_never_passes_validation() {
    let mut json = serde_json::to_value(PlayerPreferenceDocument::default()).unwrap();
    json["profiles"][0]["preferences"]
        .as_object_mut()
        .unwrap()
        .remove("audio");
    json.as_object_mut().unwrap().remove("initial");
    let mut old: PlayerPreferenceDocument = serde_json::from_value(json).unwrap();
    old.validate().unwrap();
    assert_eq!(old.active_preferences().unwrap().audio.language, "fr");
    assert_eq!(old.active_preferences().unwrap().audio.master, 100);
    old.profiles[0].preferences.audio.voice = 101;
    assert!(old.validate().is_err());
    old.profiles[0].preferences.audio.voice = 100;
    old.profiles[0].preferences.audio.language = "fr--FR".into();
    assert!(old.validate().is_err());
}

#[test]
fn narrative_consent_defaults_off_and_round_trips_without_changing_old_data() {
    use forge_core::player_preferences::{NarrativeMode, NarrativePreferences};
    let old = serde_json::to_value(PlayerPreferences::default()).unwrap();
    assert!(old.get("narrative").is_none());
    let mut profile: PlayerPreferences = serde_json::from_value(old).unwrap();
    assert_eq!(profile.narrative, NarrativePreferences::default());
    profile.narrative.mode = NarrativeMode::Intent;
    profile.narrative.local_port = Some(12_345);
    profile.narrative.model = "example/model:1".into();
    profile.validate().unwrap();
    let reopened: PlayerPreferences =
        serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
    assert_eq!(reopened, profile);
    profile.narrative.local_port = Some(0);
    assert!(profile.validate().is_err());
    profile.narrative.local_port = Some(12_345);
    profile.narrative.model = "bad model".into();
    assert!(profile.validate().is_err());
    profile.narrative = NarrativePreferences::default();
    assert_eq!(profile.narrative.local_port, None);
}
