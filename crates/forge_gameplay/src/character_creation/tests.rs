use super::*;
use crate::{ActionObservation, GameAction, GameRequest, GameSession, GameplayDocument};
use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId};

#[test]
fn progression_thresholds_survive_tagged_editor_commands() {
    #[derive(Serialize, Deserialize)]
    #[serde(tag = "kind")]
    enum Edit {
        Profile { profile: CharacterCreationProfile },
    }
    let profile = crate::standard_character_profile();
    let command = Edit::Profile {
        profile: profile.clone(),
    };
    let bytes = serde_json::to_vec(&command).unwrap();
    let Edit::Profile { profile: restored } = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(restored, profile);
    for bad in [r#"{"01":1}"#, r#"{"1":1,"1":2}"#, r#"{"4294967296":1}"#] {
        assert!(thresholds::<_, u32>(&mut serde_json::Deserializer::from_str(bad)).is_err());
    }
}

fn draft(profile: &CharacterCreationProfile) -> CharacterDraft {
    let mut draft = CharacterDraft {
        name: "Ariane".into(),
        origin: profile.origins.iter().next().unwrap().clone(),
        silhouette: profile.appearances.keys().next().unwrap().clone(),
        ..CharacterDraft::default()
    };
    for (id, value) in [
        ("force", 7),
        ("dexterite", 6),
        ("constitution", 6),
        ("intelligence", 6),
        ("volonte", 5),
        ("perception", 5),
        ("presence", 5),
    ] {
        draft.attributes.insert(id.into(), value);
    }
    for skill in [
        "marksmanship",
        "athletics",
        "acrobatics",
        "climbing",
        "swimming",
        "survival",
    ] {
        draft.select_skill(profile, skill, true).unwrap();
    }
    for skill in [
        "stealth",
        "blades",
        "impact_weapons",
        "polearms",
        "throwing",
        "unarmed",
    ] {
        draft.select_skill(profile, skill, false).unwrap();
    }
    draft.set_bonus("marksmanship").unwrap();
    draft
}

fn document(profile: CharacterCreationProfile) -> GameplayDocument {
    let player = EntityId::deterministic("character/player");
    let source: GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay", "version":1,
        "module_id":ModuleId::deterministic("character/module"),
        "area_id":AreaId::deterministic("character/area"),
        "profile":{"id":"character-profile", "version":1, "interaction_range_m":3.0,
            "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,
            "max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "player":player,"actors":[{"id":player,"name":"Player","role":"player",
            "position":{"x":0.0,"y":0.0,"z":0.0},"max_vitality":100,"protection":0,
            "inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
    }))
    .unwrap();
    let mut configuration = source.creator_configuration();
    configuration.character_creation = Some(profile);
    source.with_creator_configuration(configuration).unwrap()
}

#[test]
fn standard_catalogue_and_creation_preserve_selections() {
    let profile = crate::standard_character_profile();
    profile.validate().unwrap();
    assert_eq!(profile.skills.len(), 42);
    assert_eq!(profile.talents.len(), 100);
    for (family, count) in [
        ("Mouvement", 6),
        ("Combat", 10),
        ("Savoir-faire", 8),
        ("Relations", 6),
        ("Observation", 5),
        ("Magie", 7),
    ] {
        assert_eq!(
            profile
                .skills
                .values()
                .filter(|s| s.family == family)
                .count(),
            count
        );
    }
    assert_eq!(profile.talents["talent_031"].name, "Souffle de visée");
    assert_eq!(profile.talents["talent_032"].name, "Tir en déplacement");
    let mut draft = draft(&profile);
    draft.validate(&profile).unwrap();
    let values = draft.skill_values(&profile);
    assert_eq!(values["marksmanship"], 15);
    assert_eq!(values.values().filter(|score| **score == 0).count(), 30);
    let progress = CharacterProgress::from_draft(&draft, &profile);
    assert!(
        progress
            .acquisitions
            .contains("marksmanship:Souffle de visée")
    );
    assert!(!progress.talents.contains_key("talent_031"));
    assert_eq!(progress.talent_points, 1);
    assert!(
        progress
            .talent_eligibility(&profile, "talent_032", true)
            .is_err()
    );
    let before = draft.clone();
    assert!(!profile.find_skills("tir", Some("Combat")).is_empty());
    assert_eq!(draft, before);
    draft.remove_skill("marksmanship");
    assert!(draft.bonus.is_none());
    assert!(draft.validate(&profile).is_err());
}

#[test]
fn practice_requires_trial_preserves_surplus_and_credits_once() {
    let profile = crate::standard_character_profile();
    let mut progress = CharacterProgress::from_draft(&draft(&profile), &profile);
    progress.skills.insert("marksmanship".into(), 24);
    progress.traces.insert("marksmanship".into(), 13);
    progress.milestones = 12;
    let event = PracticeConsolidation {
        receipt: "attempt-1".into(),
        skill: "marksmanship".into(),
    };
    let before = progress.clone();
    assert!(progress.consolidate(&profile, &event).is_err());
    assert_eq!(progress, before);
    let mut exact = before.clone();
    exact.traces.insert("marksmanship".into(), 10);
    exact.proven_difficulties.insert("marksmanship".into(), 18);
    exact.consolidate(&profile, &event).unwrap();
    assert_eq!(exact.traces["marksmanship"], 0);
    assert_eq!(exact.milestones, 14);
    progress
        .proven_difficulties
        .insert("marksmanship".into(), 18);
    progress.consolidate(&profile, &event).unwrap();
    assert_eq!(progress.skills["marksmanship"], 25);
    assert_eq!(progress.traces["marksmanship"], 3);
    assert_eq!(progress.milestones, 14);
    assert_eq!(progress.talent_points, 1);
    assert_eq!(progress.attribute_points, 0);
    assert!(progress.acquisitions.contains("marksmanship:Avance"));
    let after = progress.clone();
    progress.consolidate(&profile, &event).unwrap();
    assert_eq!(progress, after);
}

#[test]
fn movement_talent_uses_purchased_rank_and_never_reduces_sprint() {
    let mut profile = crate::standard_character_profile();
    profile.movement_penalties = MovementPenaltyProfile {
        walking: 4_000,
        lateral: 2_000,
        sprint: 5_000,
    };
    let mut progress = CharacterProgress::from_draft(&draft(&profile), &profile);
    progress.skills.insert("marksmanship".into(), 25);
    assert!(progress.buy_talent(&profile, "talent_032", false).is_err());
    progress.buy_talent(&profile, "talent_032", true).unwrap();
    assert_eq!(progress.talent_points, 0);
    assert_eq!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Walking)
            .unwrap()
            .final_penalty,
        3_000
    );
    assert_eq!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Lateral)
            .unwrap()
            .final_penalty,
        1_500
    );
    assert_eq!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Sprint)
            .unwrap()
            .final_penalty,
        5_000
    );
    assert_eq!(
        progress
            .aim_penalty_for_base(&profile, AimMovement::Falling, 4_000)
            .final_penalty,
        4_000
    );
    assert!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Falling)
            .is_none()
    );
    progress.talent_points = 2;
    progress.skills.insert("marksmanship".into(), 45);
    progress.attributes.insert("dexterite".into(), 6);
    progress.buy_talent(&profile, "talent_032", true).unwrap();
    assert_eq!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Walking)
            .unwrap()
            .final_penalty,
        2_000
    );
    progress.skills.insert("marksmanship".into(), 65);
    progress.attributes.insert("dexterite".into(), 8);
    progress.buy_talent(&profile, "talent_032", true).unwrap();
    assert_eq!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Walking)
            .unwrap()
            .final_penalty,
        1_000
    );
    assert_eq!(
        progress
            .aim_movement_penalty(&profile, AimMovement::Sprint)
            .unwrap()
            .final_penalty,
        5_000
    );
}

#[test]
fn creation_receipt_is_idempotent_and_saved_character_reopens() {
    let profile = crate::standard_character_profile();
    let draft = draft(&profile);
    let doc = document(profile);
    let player = doc.player;
    let source = ContentHash::from_bytes([93; 32]);
    let mut game = GameSession::new(doc.clone(), source).unwrap();
    let request = GameRequest {
        command_id: CommandId::deterministic("create-character"),
        expected_sequence: 0,
        actor: player,
        action: GameAction::CreatePlayerCharacter {
            draft: draft.clone(),
        },
    };
    let observation = ActionObservation {
        line_of_sight: true,
        ..Default::default()
    };
    let first = game.execute(&request, observation).unwrap();
    assert_eq!(game.execute(&request, observation).unwrap(), first);
    assert_eq!(game.state().characters.len(), 1);
    let duplicate = GameRequest {
        command_id: CommandId::deterministic("second-character"),
        expected_sequence: game.state().sequence,
        actor: player,
        action: GameAction::CreatePlayerCharacter { draft },
    };
    assert!(game.execute(&duplicate, observation).is_err());
    let save = game.save_bytes().unwrap();
    let restored = GameSession::resume(doc, source, &save, false).unwrap();
    assert_eq!(restored.state().characters, game.state().characters);
}
