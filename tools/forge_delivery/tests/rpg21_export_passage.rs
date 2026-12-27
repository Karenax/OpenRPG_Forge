//! Opt-in replay of the exact Studio RPG21 export, with explicit domain observations.
use forge_core::{AreaId, CommandId, EntityId, Vec3, bytes_sha256};
use forge_delivery::module_runtime;
use forge_gameplay::{
    ActionObservation, ContactObservation, GameAction, GameRequest, GameSession, GameplayEvent,
    ObjectObservation, PhysicsFrame, QuestStatus,
};
use std::{env, fs, path::PathBuf};

fn frame(game: &GameSession) -> PhysicsFrame {
    PhysicsFrame {
        simulation_step_ns: game.document().simulation.as_ref().map(|_| 16_666_667),
        source_hash: game.source_hash(),
        tick: game.state().tick + 1,
        actors: vec![],
        objects: vec![],
        contacts: vec![],
        heat: vec![],
        danger: vec![],
    }
}

#[test]
#[ignore = "requires an explicitly pinned synthetic Studio export"]
fn exported_passage_records_distinct_solutions_and_one_reward() {
    let package = PathBuf::from(env::var_os("FORGE_RPG21_PACKAGE").expect("package path"));
    let cache = PathBuf::from(env::var_os("FORGE_RPG21_CACHE").expect("cache path"));
    let area: AreaId = env::var("FORGE_RPG21_AREA").expect("area").parse().unwrap();
    let expected_package = env::var("FORGE_RPG21_PACKAGE_SHA256").expect("package hash");
    let expected_head = env::var("FORGE_RPG21_HEAD_SHA256").expect("head hash");
    assert_eq!(area.to_string(), "651d5f09-dce7-5121-a36e-98438f537a55");
    assert_eq!(
        expected_package,
        "efbe0177a44fdd9c999f8f37b591e094bc3ee1e1ff106adc2eae546501973bad"
    );
    assert_eq!(
        expected_head,
        "96f519a238f7cc413733fbb529036c5f62030b9b5d9c530a06db7421a2217dce"
    );
    assert_eq!(
        bytes_sha256(&fs::read(&package).unwrap()).to_string(),
        expected_package
    );
    let loaded = module_runtime::load(&package, area, Some(&cache)).expect("admit exported module");
    assert_eq!(
        bytes_sha256(&loaded.archive).to_string(),
        "2c6958f84b2643f2dae82a810d5de5c6729f583008d9f07a491f6fdd4a8c5beb"
    );
    let head_hash = loaded.zone.head().content_hash().unwrap();
    assert_eq!(head_hash.to_string(), expected_head);
    let document = loaded
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let id = |text: &str| text.parse::<EntityId>().unwrap();
    let player = document.player;
    let quest = id("aa79893b-acea-5b1a-ba2e-8e606b860b7e");
    let reward = id("f261cf80-ec4e-596a-a7b3-816298788a65");
    let door = id("d87c8e90-4260-5baa-a35c-dbd3cdbbf993");
    let crate_id = id("405e0a17-b1d0-5ffc-8cb7-64002b9b2a6b");
    let accept = id("1d1f6064-57b5-5df0-928a-5429af8eb417");
    let physical = id("4459ea81-8252-5568-ab0c-efe1fb883069");
    let negotiated = id("8d0a30f8-83ad-558d-85bf-375863915955");
    let physical_solution = id("a22f7c0c-646c-5089-820e-5308d21a2a5c");
    let negotiated_solution = id("456475ec-c47a-5858-9337-118c18796411");
    let speaker = document.quest(quest).unwrap().giver;
    let dialogue = document.actor(speaker).unwrap().dialogue.unwrap();
    let node = document.dialogue(dialogue).unwrap().start;
    assert_eq!(document.quest(quest).unwrap().reward_item, Some(reward));
    assert_eq!(document.quest(quest).unwrap().reward_quantity, 2);
    assert_eq!(
        document.object(door).unwrap().physics.break_energy_j,
        Some(30.0)
    );
    assert_eq!(document.object(crate_id).unwrap().physics.mass_kg, 10.0);
    let choose = |game: &mut GameSession, choice, command| {
        game.execute(
            &GameRequest {
                command_id: CommandId::deterministic(command),
                expected_sequence: game.state().sequence,
                actor: player,
                action: GameAction::ChooseDialogue {
                    speaker,
                    node,
                    choice,
                },
            },
            ActionObservation {
                line_of_sight: true,
                ..Default::default()
            },
        )
    };
    for destroy in [true, false] {
        let mut game = GameSession::new(document.clone(), head_hash).unwrap();
        choose(&mut game, accept, "accept").unwrap();
        assert_eq!(
            game.quest_status_for(player, quest),
            Some(QuestStatus::Active)
        );
        assert!(!game.state().objects[&door].open && !game.state().objects[&door].destroyed);
        let before = game.save_bytes().unwrap();
        assert!(choose(&mut game, physical, "premature").is_err());
        assert_eq!(game.save_bytes().unwrap(), before);
        if destroy {
            game.execute(
                &GameRequest {
                    command_id: CommandId::deterministic("throw"),
                    expected_sequence: game.state().sequence,
                    actor: player,
                    action: GameAction::Throw {
                        object: crate_id,
                        impulse: Vec3::new(0.0, 0.0, -20.0),
                    },
                },
                ActionObservation {
                    line_of_sight: true,
                    confirmed_contact: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let mut hit = frame(&game);
            hit.contacts.push(ContactObservation {
                command_id: CommandId::deterministic("door-impact"),
                source: crate_id,
                target: door,
                initiator: Some(player),
                normal_speed_m_s: 3.0,
            });
            let receipt = game.advance_frame(&hit).unwrap();
            assert!(
                receipt
                    .events
                    .contains(&GameplayEvent::Destroyed { object: door })
            );
            let mut settled = frame(&game);
            settled.objects.push(ObjectObservation {
                object: crate_id,
                position: game.state().objects[&crate_id].position,
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                in_motion: false,
            });
            game.advance_frame(&settled).unwrap();
        }
        let receipt = choose(
            &mut game,
            if destroy { physical } else { negotiated },
            "resolve",
        )
        .unwrap();
        if !destroy {
            assert!(receipt.events.contains(&GameplayEvent::DoorChanged {
                object: door,
                open: true
            }));
        }
        let solution = if destroy {
            physical_solution
        } else {
            negotiated_solution
        };
        let journal = game.quest_journal_for(player);
        let entry = journal.iter().find(|e| e.quest == quest).unwrap();
        assert_eq!(entry.status, QuestStatus::Completed);
        assert_eq!(entry.solution, Some(solution));
        assert!(!entry.text.is_empty());
        let saved = game.save_bytes().unwrap();
        let mut resumed = GameSession::resume(document.clone(), head_hash, &saved, false).unwrap();
        assert_eq!(resumed.quest_journal_for(player), journal);
        assert_eq!(resumed.state().actors[&player].inventory[&reward], 2);
        let gate = &resumed.state().objects[&door];
        assert_eq!(gate.destroyed, destroy);
        if !destroy {
            assert!(gate.open);
        }
        assert!(
            choose(
                &mut resumed,
                if destroy { negotiated } else { physical },
                "duplicate"
            )
            .is_err()
        );
        assert_eq!(resumed.save_bytes().unwrap(), saved);
        println!("RPG21 solution {solution}, destroyed={destroy}, reward=2, duplicate refused");
    }
}
