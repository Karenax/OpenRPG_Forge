use super::*;
use crate::module_game::cooperative::DialogueChoice;
use crate::module_game::cooperative::zone::tests::{
    LinkedScenario, delivery_quest, linked_fixture_for,
};

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Checks the disconnect, durable reward and acknowledgement ordering together."
)]
fn guest_disconnects_after_reward_is_written_and_before_acknowledgement() {
    let reward = EntityId::deterministic("coop-worlds/delivery-medal");
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let item = EntityId::deterministic("coop-worlds/item");
    let (fixture, route, loaded, _) = linked_fixture_for(LinkedScenario::DeliveryReward(reward));
    let [speaker, quest, node, choice] = delivery_quest();
    let config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: vec!["a".repeat(32), "b".repeat(32)],
        seconds: 10,
        campaign: fixture.root.join("delivery-reward-disconnect"),
        stop: None,
        quic: true,
        recovery: None,
    };
    write_candidate(
        &config.campaign,
        &config.keys,
        &loaded,
        vec![route.source, route.destination],
        pickup,
    );
    let (actor, receipts) = {
        let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
        let address = listener.local_addr();
        let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
        let mut host = join(address, &certificate, &config, 0, &loaded[0], true);
        let mut guest = join(address, &certificate, &config, 1, &loaded[1], true);
        await_snapshot(&mut server, &mut host, |snapshot| {
            snapshot.players[0].online
        });
        await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].online
        });
        guest
            .queue(&Request::Input(Input {
                sequence: 1,
                pickup: Some(pickup),
                ..Default::default()
            }))
            .unwrap();
        await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].inventory == 1
        });
        let before = fs::read(config.campaign.join("authoring.json")).unwrap();

        let turn_in = Input {
            sequence: 2,
            dialogue_choice: Some(DialogueChoice {
                speaker,
                node,
                choice,
            }),
            ..Default::default()
        };
        guest.queue(&Request::Input(turn_in)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            server.advance().unwrap();
            if server.worlds.areas[&route.destination]
                .zone
                .state()
                .session
                .state()
                .quests[&quest]
                == QuestStatus::Completed
            {
                break;
            }
            assert!(Instant::now() < deadline, "valid reward was not staged");
            thread::sleep(Duration::from_millis(1));
        }
        assert!(server.staged.is_some());
        server.campaign.wait().unwrap();
        assert_ne!(
            fs::read(config.campaign.join("authoring.json")).unwrap(),
            before
        );
        let responses = guest.receive::<Response>().unwrap();
        assert!(responses.iter().all(|response| !matches!(response, Response::Snapshot(snapshot)
            if snapshot.players[1].action.is_some_and(|action| action.sequence == turn_in.sequence))));
        let Link::Quic(wire) = &guest else {
            unreachable!("authenticated QUIC fixture")
        };
        wire.connection()
            .close(0u32.into(), b"Guest connection interrupted");
        drop(guest);

        server.confirm_checkpoint().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while server.worlds.online().nth(1).unwrap() {
            server.advance().unwrap();
            assert!(
                Instant::now() < deadline,
                "previous guest link did not clear"
            );
            thread::sleep(Duration::from_millis(1));
        }
        assert!(server.worlds.online().next().unwrap());
        let mut guest = join(address, &certificate, &config, 1, &loaded[1], true);
        let resumed = await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].online
        });
        assert_eq!(resumed.players[1].applied, turn_in.sequence);
        let confirmation = resumed.players[1].action.unwrap();
        assert_eq!(confirmation.sequence, turn_in.sequence);
        assert!(confirmation.accepted);
        assert_eq!(
            resumed.quests.unwrap().into_statuses().unwrap(),
            [QuestStatus::Completed]
        );
        let state = server.worlds.areas[&route.destination].zone.state();
        let actor = state.seats[1].actor;
        let receipts = state.session.state().receipts.clone();
        assert_eq!(receipts.len(), 2);
        assert_eq!(
            state.session.state().actors[&actor].inventory.get(&reward),
            Some(&1)
        );

        guest.queue(&Request::Input(turn_in)).unwrap();
        guest
            .queue(&Request::Input(Input {
                sequence: 3,
                ..turn_in
            }))
            .unwrap();
        let retry = await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1]
                .action
                .is_some_and(|action| action.sequence == 3)
        });
        assert!(!retry.players[1].action.unwrap().accepted);
        assert_eq!(retry.players[1].inventory, 1);
        server.campaign.finish().unwrap();
        (actor, receipts)
    };

    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let restored = server.worlds.areas[&route.destination].zone.state();
    assert_eq!(restored.seats[1].actor, actor);
    let game = restored.session.state();
    assert_eq!(game.quests[&quest], QuestStatus::Completed);
    assert_eq!(game.receipts, receipts);
    assert_eq!(game.actors[&actor].inventory.get(&reward), Some(&1));
    assert!(!game.actors[&actor].inventory.contains_key(&item));
    server.campaign.finish().unwrap();
}
