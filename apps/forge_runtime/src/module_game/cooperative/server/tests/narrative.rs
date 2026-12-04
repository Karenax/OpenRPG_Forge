use super::*;
use crate::module_game::cooperative::zone::tests::{LinkedScenario, linked_fixture_for};
use crate::module_game::cooperative::{DialogueChoice, DialogueOffer};
use crate::narrative_provider::{Broker, Capability, Context, Request as NarrativeRequest};
use std::sync::mpsc;

#[derive(Clone, Copy, Debug)]
enum Provider {
    Disabled,
    Slow,
    Unavailable,
    Incoherent,
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Checks the ordered combat, quest and pickup results of the same provider failure."
)]
fn provider_failures_preserve_authoritative_combat_quest_and_pickup() {
    let enemy = EntityId::deterministic("coop-worlds/narrative-combat");
    let (fixture, route, loaded, _) = linked_fixture_for(LinkedScenario::CampEnemy(enemy));
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let [speaker, quest, node, choice] = passage_quest();

    for mode in [
        Provider::Disabled,
        Provider::Slow,
        Provider::Unavailable,
        Provider::Incoherent,
    ] {
        let campaign = fixture.root.join(format!("narrative-{mode:?}"));
        fs::create_dir(&campaign).unwrap();
        let config = Config {
            address: "127.0.0.1:0".parse().unwrap(),
            keys: vec!["a".repeat(32), "b".repeat(32)],
            seconds: 10,
            campaign,
            stop: None,
            quic: true,
            recovery: None,
        };
        let (player, combat) = {
            let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
            let address = listener.local_addr();
            let mut server =
                Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
            let mut host = join(address, &certificate, &config, 0, &loaded[0], true);
            let mut guest = join(address, &certificate, &config, 1, &loaded[0], true);
            await_snapshot(&mut server, &mut host, |snapshot| {
                snapshot.players.iter().all(|player| player.online)
            });
            await_snapshot(&mut server, &mut guest, |snapshot| {
                snapshot.players.iter().all(|player| player.online)
            });
            guest
                .queue(&Request::Input(Input {
                    sequence: 1,
                    talk: Some(speaker),
                    ..Default::default()
                }))
                .unwrap();
            let offer = await_dialogue(&mut server, &mut guest);
            assert_eq!(offer.speaker, speaker);
            assert_eq!(offer.node, node);
            assert_eq!(offer.choices, [choice]);
            let state = server.worlds.areas[&route.source].zone.state();
            let player = state.seats[1].actor;
            let authored = state.session.dialogue_view(player, speaker).unwrap().text;
            assert_eq!(authored, "Rapportez le jeton du camp.");

            let (started, running) = mpsc::channel();
            let (release, unblock) = mpsc::channel();
            let mut broker = Broker::new(move |request, _| {
            started.send(()).unwrap();
            match mode {
                Provider::Disabled => panic!("disabled provider was called"),
                Provider::Slow => {
                    unblock.recv().ok()?;
                    Some(serde_json::to_vec(&json!({
                        "id": request.id, "capability": request.capability, "text": "Réponse tardive."
                    })).unwrap())
                }
                Provider::Unavailable => None,
                Provider::Incoherent => Some(serde_json::to_vec(&json!({
                    "id": request.id, "capability": request.capability, "text": "Avis invalide.", "effects": ["give_item"]
                })).unwrap()),
            }
        })
        .unwrap();
            let enabled = !matches!(mode, Provider::Disabled);
            broker.set_enabled(enabled);
            let now = Instant::now();
            let context = Context {
                player,
                speaker,
                presence: server.presence_revision,
                revision: state.session.state().sequence,
            };
            assert_eq!(
                broker.try_submit(
                    NarrativeRequest {
                        id: CommandId::deterministic("coop-worlds/narrative-hint"),
                        context,
                        capability: Capability::RephraseHint,
                        language: "fr-FR".into(),
                        authored_hint: authored,
                        deadline: now + Duration::from_millis(750),
                    },
                    now
                ),
                enabled
            );
            if enabled {
                running.recv_timeout(Duration::from_secs(2)).unwrap();
            }

            guest
                .queue(&Request::Input(Input {
                    sequence: 2,
                    dialogue_choice: Some(DialogueChoice {
                        speaker,
                        node,
                        choice,
                    }),
                    ..Default::default()
                }))
                .unwrap();
            await_snapshot(&mut server, &mut guest, |snapshot| {
                snapshot
                    .quests
                    .as_ref()
                    .and_then(|quests| quests.clone().into_statuses())
                    .is_some_and(|quests| quests == [QuestStatus::Active])
            });
            guest
                .queue(&Request::Input(Input {
                    sequence: 3,
                    pickup: Some(pickup),
                    ..Default::default()
                }))
                .unwrap();
            let picked = await_snapshot(&mut server, &mut guest, |snapshot| {
                snapshot.players[1].inventory == 1
            });
            assert_eq!(picked.taken, [pickup]);
            let attack_sequence = approach_sentinel(&mut server, &mut guest, route.source);
            guest
                .queue(&Request::Input(Input {
                    sequence: attack_sequence,
                    attack: Some(enemy),
                    ..Default::default()
                }))
                .unwrap();
            let hit = await_snapshot(&mut server, &mut guest, |snapshot| {
                snapshot.players[1]
                    .action
                    .is_some_and(|action| action.sequence == attack_sequence)
            });
            assert!(hit.players[1].action.unwrap().accepted, "{mode:?}");
            let combat = hit.combat.unwrap();
            assert_eq!(combat.enemy_vitality, [20]);
            assert_eq!(combat.stamina, [100, 95]);
            let observed_by_host = await_snapshot(&mut server, &mut host, |snapshot| {
                snapshot.combat.as_ref() == Some(&combat)
            });
            assert_eq!(observed_by_host.players[1].inventory, 1);
            // The authored choice moved the authoritative revision. Advice for the
            // earlier choice can no longer be presented, even if the player is online.
            let current = server.worlds.areas[&route.source]
                .zone
                .state()
                .session
                .state()
                .sequence;
            assert!(current > context.revision);
            broker.poll(
                Instant::now(),
                |context| context.revision == current,
                |_, _| panic!("obsolete advice"),
            );
            if matches!(mode, Provider::Slow) {
                release.send(()).unwrap();
            }

            server.campaign.finish().unwrap();
            (player, combat)
        };
        let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
        let address = listener.local_addr();
        let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
        let mut guest = join(address, &certificate, &config, 1, &loaded[0], true);
        let resumed = await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].online && snapshot.combat.is_some()
        });
        assert_eq!(resumed.players[1].inventory, 1);
        assert_eq!(resumed.taken, [pickup]);
        let restored_combat = resumed.combat.unwrap();
        assert_eq!(restored_combat.enemy_vitality, combat.enemy_vitality);
        assert_eq!(restored_combat.stamina, combat.stamina);
        let state = server.worlds.areas[&route.source].zone.state();
        assert_eq!(state.seats[1].actor, player);
        assert_eq!(state.session.state().quests[&quest], QuestStatus::Active);
    }
}

fn await_dialogue(server: &mut Server, link: &mut Link) -> DialogueOffer {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        server.advance().unwrap();
        for response in link.receive::<Response>().unwrap() {
            if let Response::Dialogue { sequence: 1, offer } = response {
                return offer.expect("eligible authored dialogue");
            }
        }
        assert!(Instant::now() < deadline, "dialogue did not arrive");
        thread::sleep(Duration::from_millis(1));
    }
}

fn approach_sentinel(server: &mut Server, guest: &mut Link, area: AreaId) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut next_motion = Instant::now();
    let mut sequence = 3;
    loop {
        let now = Instant::now();
        if now >= next_motion {
            sequence += 1;
            guest
                .queue_motion(&MotionDatagram::Input(MotionInput {
                    sequence,
                    axis: [0.0, 1.0],
                    heading: 0.0,
                    sprint: false,
                    motion_started_us: 0,
                }))
                .unwrap();
            next_motion = now + Duration::from_millis(40);
        }
        server.advance().unwrap();
        let position = server.worlds.areas[&area]
            .zone
            .state()
            .positions()
            .nth(1)
            .unwrap();
        if position.z < -0.76 {
            return sequence + 1;
        }
        assert!(
            now < deadline,
            "approach to sentinel timed out at {position:?}"
        );
        thread::sleep(Duration::from_millis(8));
    }
}
