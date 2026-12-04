use super::super::motion::MotionInput;
use super::super::zone::tests::{linked_fixture, passage_quest};
use super::*;
use forge_core::{CommandId, EntityId, bytes_sha256, canonical_json_bytes, canonical_json_sha256};
use forge_delivery::cooperative_status::{invitations::InvitationCommand, polling::StatusReader};
use forge_delivery::module_runtime::prepare_cooperative_party;
use forge_gameplay::{ActionObservation, GameAction, GameRequest, QuestStatus};
use serde_json::{Value, json};
use std::{fs, thread};

mod narrative;
mod reward;

#[test]
fn unbounded_host_requires_the_launcher_stop_command() {
    let fixture = json!({
        "address": "127.0.0.1:0",
        "keys": [],
        "seconds": 3600,
        "campaign": "state",
        "stop": "cooperative-stop"
    });
    let mut config: Config = serde_json::from_value(fixture).unwrap();
    assert_eq!(config.time_limit(true, true), Ok(None));
    assert!(config.time_limit(false, true).is_err());
    config.stop = None;
    assert!(config.time_limit(true, true).is_err());
    for managed in [false, true] {
        assert_eq!(
            config.time_limit(managed, false),
            Ok(Some(Duration::from_secs(3600)))
        );
    }
    for seconds in [0, 3601] {
        config.seconds = seconds;
        assert!(config.time_limit(true, true).is_err());
        assert!(config.time_limit(false, false).is_err());
    }
}

fn write_candidate(
    path: &Path,
    keys: &[String],
    loaded: &[LoadedModuleZone; 2],
    residence: Vec<AreaId>,
    pickup: EntityId,
) -> Vec<u8> {
    fs::create_dir(path).unwrap();
    let entry = identity(&loaded[0]).unwrap();
    let (initial, roster) =
        prepare_cooperative_party(loaded[0].zone.head(), entry.head, keys.len()).unwrap();
    let player = roster[0];
    let (campaign, mut state) =
        Campaign::open(path, entry, keys, roster, initial, None, |_| unreachable!()).unwrap();
    let destination = identity(&loaded[1]).unwrap();
    let (second, _) =
        prepare_cooperative_party(loaded[1].zone.head(), destination.head, keys.len()).unwrap();
    state.residence = residence;
    state.sessions.insert(destination.area, second);
    state
        .sessions
        .get_mut(&entry.area)
        .unwrap()
        .execute(
            &GameRequest {
                actor: player,
                command_id: CommandId::deterministic("two-zone-resume/pickup"),
                expected_sequence: 0,
                action: GameAction::Pickup { object: pickup },
            },
            ActionObservation {
                line_of_sight: true,
                ..Default::default()
            },
        )
        .unwrap();
    campaign.stage(state).unwrap();
    campaign.finish().unwrap();
    fs::read(path.join("authoring.json")).unwrap()
}

fn join(
    address: SocketAddr,
    certificate: &str,
    config: &Config,
    seat: usize,
    area: &LoadedModuleZone,
    follow_passages: bool,
) -> Link {
    join_with_identity(
        address,
        certificate,
        &config.keys,
        seat,
        identity(area).unwrap().on_wire(config.keys.len()),
        follow_passages,
    )
}

fn join_with_identity(
    address: SocketAddr,
    certificate: &str,
    keys: &[String],
    seat: usize,
    offered: Identity,
    follow_passages: bool,
) -> Link {
    let mut pending = quic::Client::new(certificate)
        .unwrap()
        .connect(address)
        .unwrap();
    let started = Instant::now();
    let mut link = loop {
        if let Ok(link) = pending.try_recv() {
            break Link::Quic(link);
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "QUIC handshake timed out"
        );
        thread::sleep(Duration::from_millis(1));
    };
    link.queue(&Request::Join {
        identity: offered,
        seat,
        key: keys[seat].clone(),
        player_count: None,
        follow_passages,
        campaign_journal: follow_passages,
    })
    .unwrap();
    link
}

fn expect_rejected(server: &mut Server, mut link: Link) {
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        match link.receive::<Response>() {
            Ok(replies) => {
                assert!(
                    !replies
                        .iter()
                        .any(|reply| matches!(reply, Response::Snapshot(_)))
                );
                if replies
                    .iter()
                    .any(|reply| matches!(reply, Response::Refused { .. }))
                {
                    return;
                }
            }
            Err(_) => return,
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "Join was not refused"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn await_snapshot(
    server: &mut Server,
    link: &mut Link,
    accept: impl Fn(&Snapshot) -> bool,
) -> Snapshot {
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        for reply in link.receive::<Response>().unwrap() {
            match reply {
                Response::Snapshot(snapshot) if accept(&snapshot) => return snapshot,
                Response::Refused { reason } => panic!("Join refused: {reason}"),
                _ => {}
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "Cooperative snapshot timed out"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Follows the original and replaced invitations across one campaign recovery."
)]
fn previous_session_invitation_cannot_claim_the_restored_guest() {
    let (fixture, route, loaded, _) = linked_fixture();
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: vec!["a".repeat(32), "b".repeat(32)],
        seconds: 10,
        campaign: fixture.root.join("invitation-restart"),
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
    let offered = identity(&loaded[1]).unwrap().on_wire(2);
    let old = vec!["c".repeat(32), "d".repeat(32)];
    let saved_actor = {
        let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
        let address = listener.local_addr();
        let mut server =
            Server::open(Listener::Quic(listener), &loaded[0], &config, Some(&old)).unwrap();
        let mut guest = join_with_identity(address, &certificate, &old, 1, offered, false);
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
        let picked = await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].inventory == 1
        });
        assert_eq!(picked.taken, [pickup]);
        let actor = server.worlds.area_mut(1).zone.state().seats[1].actor;
        server.campaign.finish().unwrap();
        actor
    };

    let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
    let address = listener.local_addr();
    let fresh = vec!["e".repeat(32), "f".repeat(32)];
    let live = LiveInvitations::new(fresh.clone(), Duration::from_secs(30), true).unwrap();
    let control = StatusServer::bind_with_invitations([8; 16], live.clone()).unwrap();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    server.live_invitations = Some(live);
    for invalid in [&old, &config.keys] {
        let rejected = join_with_identity(address, &certificate, invalid, 1, offered, false);
        expect_rejected(&mut server, rejected);
        assert!(!server.worlds.online().nth(1).unwrap());
    }
    let mut guest = join_with_identity(address, &certificate, &fresh, 1, offered, false);
    let restored = await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players[1].online
    });
    assert_eq!(restored.players[1].inventory, 1);
    assert_eq!(restored.taken, [pickup]);
    assert_eq!(
        server.worlds.area_mut(1).zone.state().seats[1].actor,
        saved_actor
    );
    let mut admin = StatusReader::connect(control.address(), [8; 16]).unwrap();
    let replacement = vec![fresh[0].clone(), "7".repeat(32)];
    admin
        .invitation(
            [9; 16],
            &InvitationCommand::Replace {
                seat: 1,
                expected: fresh[1].clone(),
                key: replacement[1].clone(),
            },
        )
        .unwrap();
    server.advance().unwrap();
    assert!(server.worlds.online().nth(1).unwrap());
    let after_disconnect = vec![fresh[0].clone(), "8".repeat(32)];
    let disconnect = InvitationCommand::Disconnect {
        seat: 1,
        expected: replacement[1].clone(),
        key: after_disconnect[1].clone(),
    };
    admin.invitation([10; 16], &disconnect).unwrap();
    server.advance().unwrap();
    assert!(!server.worlds.online().nth(1).unwrap());
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let replies = guest.receive::<Response>().unwrap();
        if replies.iter().any(|reply| matches!(reply, Response::Refused { reason } if reason == super::super::HOST_DISCONNECTED_REASON)) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "host disconnect did not reach guest"
        );
        thread::sleep(Duration::from_millis(1));
    }
    drop(guest);
    expect_rejected(
        &mut server,
        join_with_identity(address, &certificate, &fresh, 1, offered, false),
    );
    expect_rejected(
        &mut server,
        join_with_identity(address, &certificate, &replacement, 1, offered, false),
    );
    let mut guest = join_with_identity(address, &certificate, &after_disconnect, 1, offered, false);
    let restored = await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players[1].online
    });
    assert_eq!(restored.players[1].inventory, 1);
    admin.invitation([11; 16], &disconnect).unwrap();
    server.advance().unwrap();
    assert!(server.worlds.online().nth(1).unwrap());
    assert_eq!(
        server.worlds.area_mut(1).zone.state().seats[1].actor,
        saved_actor
    );
    server.campaign.finish().unwrap();
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::float_cmp,
    reason = "Both peers share a single reconnection and routing scenario."
)]
fn split_party_resumes_one_physical_body_and_one_network_route_per_seat() {
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("two-zone-campaign");
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let keys = vec!["a".repeat(64), "b".repeat(64)];
    let committed = write_candidate(
        &campaign,
        &keys,
        &loaded,
        vec![route.source, route.destination],
        pickup,
    );
    let interrupted = write_candidate(
        &fixture.root.join("interrupted-candidate"),
        &keys,
        &loaded,
        vec![route.source; 2],
        pickup,
    );
    let pending = campaign.join("authoring.pending");
    fs::write(&pending, &interrupted).unwrap();
    let undisputed = campaign.join("authoring.json");
    let mut config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys,
        seconds: 10,
        campaign,
        stop: None,
        quic: true,
        recovery: None,
    };
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    assert!(Server::open(Listener::Quic(listener), &loaded[0], &config, None).is_err());
    assert_eq!(fs::read(&undisputed).unwrap(), committed);
    assert_eq!(fs::read(&pending).unwrap(), interrupted);
    config.recovery = Some(CampaignRecovery {
        committed: bytes_sha256(&committed),
        interrupted: bytes_sha256(&interrupted),
    });
    let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
    let address = listener.local_addr();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    assert!(!pending.exists());
    assert_eq!(fs::read(&undisputed).unwrap(), committed);
    assert_eq!(server.worlds.residence, [route.source, route.destination]);
    for (id, host) in &server.worlds.areas {
        for (index, seat) in host.zone.state().seats.iter().enumerate() {
            assert_eq!(seat.body.is_some(), *id == server.worlds.residence[index]);
        }
    }

    expect_rejected(
        &mut server,
        join(address, &certificate, &config, 1, &loaded[0], false),
    );
    let legacy = Identity {
        version: 3,
        ..identity(&loaded[1]).unwrap()
    };
    expect_rejected(
        &mut server,
        join_with_identity(address, &certificate, &config.keys, 1, legacy, true),
    );
    assert_eq!(server.worlds.online().collect::<Vec<_>>(), [false, false]);

    let mut host = join(address, &certificate, &config, 0, &loaded[0], false);
    let mut guest = join(address, &certificate, &config, 1, &loaded[1], false);
    let first = await_snapshot(&mut server, &mut host, |_| true);
    let second = await_snapshot(&mut server, &mut guest, |_| true);
    assert_eq!(first.taken, [pickup]);
    assert!(second.taken.is_empty());
    assert_eq!(
        first
            .players
            .iter()
            .map(|player| player.online)
            .collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(
        second
            .players
            .iter()
            .map(|player| player.online)
            .collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(first.players[0].inventory, 1);
    assert_eq!(second.players[1].inventory, 0);
    assert_eq!(first.players[1].position, [0.0; 3]);
    assert_eq!(second.players[0].position, [0.0; 3]);

    guest
        .queue(&Request::Input(Input {
            sequence: 1,
            pickup: Some(pickup),
            ..Default::default()
        }))
        .unwrap();
    let accepted = await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players[1]
            .action
            .is_some_and(|action| action.sequence == 1 && action.accepted)
    });
    assert_eq!(accepted.taken, [pickup]);
    assert_eq!(accepted.players[1].inventory, 1);
    guest
        .queue_motion(&MotionDatagram::Input(MotionInput {
            sequence: 2,
            axis: [1.0, 0.0],
            heading: 0.0,
            sprint: false,
            motion_started_us: 0,
        }))
        .unwrap();
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        if let Some(MotionDatagram::State(update)) = guest.receive_motion()
            && (update.players()[1].position[0] - accepted.players[1].position[0]).abs() > 0.25
        {
            assert_eq!(update.players()[0].position, [0.0; 3]);
            assert_eq!(update.players()[1].applied, 2);
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "Routed motion timed out"
        );
        thread::sleep(Duration::from_millis(1));
    }
    let origin = server.worlds.areas[&route.source].zone.state();
    assert_eq!(origin.seats[0].input.sequence, 0);
    assert!((origin.positions().next().unwrap().x - first.players[0].position[0]).abs() < 0.02);
    assert_eq!(
        server.worlds.areas[&route.source]
            .zone
            .state()
            .session
            .state()
            .receipts
            .len(),
        1
    );
    assert_eq!(
        server.worlds.areas[&route.destination]
            .zone
            .state()
            .session
            .state()
            .receipts
            .len(),
        1
    );
    println!(
        "Campagne QUIC répartie entre {} et {}, point de reprise {} et écriture interrompue {}",
        route.source,
        route.destination,
        bytes_sha256(&committed),
        bytes_sha256(&interrupted)
    );
}

fn await_passage(server: &mut Server, link: &mut Link, sequence: u64) -> Option<Identity> {
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        for reply in link.receive::<Response>().unwrap() {
            if let Response::Passage {
                sequence: received,
                destination,
            } = reply
                && received == sequence
            {
                return destination;
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "Passage reply timed out"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn refuse_unpaired_inventory_save(
    path: PathBuf,
    loaded: &LoadedModuleZone,
    config: &Config,
    saved: &[u8],
) {
    let mut checkpoint: Value = serde_json::from_slice(saved).unwrap();
    let area = loaded.zone.head().base.terrain.area_id.to_string();
    let origin = &mut checkpoint["checkpoint"]["world"]["sessions"][area];
    let state = &mut origin["state"];
    let transfers = state
        .as_object_mut()
        .unwrap()
        .remove("inventory_transfers")
        .unwrap();
    let transfer = &transfers[0]["transfer"];
    let actor = transfer["departing_actor"].as_str().unwrap();
    state["actors"][actor]["inventory"] = transfer["items"].clone();
    origin["state_hash"] = json!(canonical_json_sha256(&origin["state"]).unwrap());
    checkpoint["sha256"] = json!(canonical_json_sha256(&checkpoint["checkpoint"]).unwrap());
    fs::create_dir(&path).unwrap();
    fs::write(
        path.join("authoring.json"),
        canonical_json_bytes(&checkpoint).unwrap(),
    )
    .unwrap();
    let invalid = Config {
        campaign: path,
        keys: config.keys.clone(),
        stop: config.stop.clone(),
        ..*config
    };
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    match Server::open(Listener::Quic(listener), loaded, &invalid, None) {
        Ok(_) => panic!("An unpaired transfer opened the campaign"),
        Err(error) => assert!(error.contains("transferts d’inventaire"), "{error}"),
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Checks durable state, body movement and the client notification in order."
)]
fn crossing_persists_before_moving_the_body_or_notifying_the_client() {
    for interrupt in [false, true] {
        let (fixture, route, loaded, _) = linked_fixture();
        let campaign = fixture.root.join("travel-campaign");
        fs::create_dir(&campaign).unwrap();
        let config = Config {
            address: "127.0.0.1:0".parse().unwrap(),
            keys: vec!["a".repeat(64), "b".repeat(64)],
            seconds: 10,
            campaign,
            stop: None,
            quic: true,
            recovery: None,
        };
        let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
        let address = listener.local_addr();
        let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
        let mut host = join(address, &certificate, &config, 0, &loaded[0], true);
        let mut guest = join(address, &certificate, &config, 1, &loaded[0], true);
        await_snapshot(&mut server, &mut host, |snapshot| {
            snapshot.players.iter().all(|p| p.online)
        });
        await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players.iter().all(|p| p.online)
        });

        guest
            .queue(&Request::Cross {
                sequence: 1,
                door: route.door,
            })
            .unwrap();
        assert_eq!(await_passage(&mut server, &mut guest, 1), None);
        assert_eq!(server.worlds.residence, [route.source; 2]);
        assert_eq!(server.worlds.areas.len(), 1);
        let pickup = EntityId::deterministic("coop-worlds/pickup");
        guest
            .queue(&Request::Input(Input {
                sequence: 2,
                pickup: Some(pickup),
                ..Default::default()
            }))
            .unwrap();
        await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].inventory == 1
        });
        let [speaker, quest, node, choice] = passage_quest();
        guest
            .queue(&Request::Input(Input {
                sequence: 3,
                dialogue_choice: Some(super::super::DialogueChoice {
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
        let old_save = fs::read(config.campaign.join("authoring.json")).unwrap();

        let started = Instant::now();
        let mut next_motion = started;
        let mut input_sequence = 3;
        loop {
            let now = Instant::now();
            if now >= next_motion {
                input_sequence += 1;
                guest
                    .queue_motion(&MotionDatagram::Input(MotionInput {
                        sequence: input_sequence,
                        axis: [0.0, 1.0],
                        heading: 0.0,
                        sprint: false,
                        motion_started_us: 0,
                    }))
                    .unwrap();
                next_motion = now + Duration::from_millis(40);
            }
            server.advance().unwrap();
            let zone = server.worlds.areas[&route.source].zone.state();
            if zone.positions().nth(1).unwrap().z < -2.0 {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(3),
                "Approach to the door timed out"
            );
            thread::sleep(Duration::from_millis(8));
        }
        guest
            .queue(&Request::Input(Input {
                sequence: input_sequence + 1,
                ..Default::default()
            }))
            .unwrap();
        let crossing_sequence = input_sequence + 2;
        let crossing = Request::Cross {
            sequence: crossing_sequence,
            door: route.door,
        };
        guest.queue(&crossing).unwrap();
        guest.queue(&crossing).unwrap();
        let started = Instant::now();
        loop {
            server.advance().unwrap();
            if server
                .staged
                .as_ref()
                .is_some_and(|state| state.crossing.is_some())
            {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(4),
                "Passage was not staged"
            );
            thread::sleep(Duration::from_millis(8));
        }
        assert_eq!(server.worlds.residence, [route.source; 2]);
        assert!(
            server.worlds.areas[&route.source].zone.state().seats[1]
                .body
                .is_some()
        );
        assert!(
            server.worlds.areas[&route.destination].zone.state().seats[1]
                .body
                .is_none()
        );
        let item = EntityId::deterministic("coop-worlds/item");
        for (area, expected) in [(route.source, 1), (route.destination, 0)] {
            let state = server.worlds.areas[&area].zone.state();
            assert_eq!(
                state.session.state().actors[&state.seats[1].actor]
                    .inventory
                    .get(&item)
                    .copied()
                    .unwrap_or_default(),
                expected
            );
        }
        let destination = identity(&loaded[1]).unwrap().on_wire(2);

        if interrupt {
            server.campaign.wait().unwrap();
            let committed = fs::read(config.campaign.join("authoring.json")).unwrap();
            assert_ne!(committed, old_save);
            assert_eq!(server.worlds.residence, [route.source; 2]);
            assert!(
                !guest
                    .receive::<Response>()
                    .unwrap()
                    .iter()
                    .any(|reply| matches!(reply, Response::Passage { sequence, .. } if *sequence == crossing_sequence))
            );
            drop(guest);
            drop(host);
            let Server {
                campaign,
                listener,
                peers,
                worlds,
                ..
            } = server;
            drop((listener, peers, worlds));
            campaign.finish().unwrap();
            let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
            let address = listener.local_addr();
            server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
            host = join(address, &certificate, &config, 0, &loaded[0], true);
            guest = join(address, &certificate, &config, 1, &loaded[0], true);
            assert_eq!(await_passage(&mut server, &mut guest, 0), Some(destination));
            drop(guest);
            guest = join(address, &certificate, &config, 1, &loaded[1], true);
        } else {
            assert_eq!(
                await_passage(&mut server, &mut guest, crossing_sequence),
                Some(destination)
            );
            drop(guest);
            guest = join(address, &certificate, &config, 1, &loaded[1], true);
        }

        let remaining = await_snapshot(&mut server, &mut host, |snapshot| {
            snapshot.players[0].online && !snapshot.players[1].online
        });
        let arrived = await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].online
        });
        assert_eq!(server.worlds.residence, [route.source, route.destination]);
        assert!(
            server.worlds.areas[&route.source].zone.state().seats[1]
                .body
                .is_none()
        );
        assert!(
            server.worlds.areas[&route.destination].zone.state().seats[1]
                .body
                .is_some()
        );
        assert_eq!(remaining.taken, [pickup]);
        assert!(arrived.taken.is_empty());
        assert_eq!(arrived.players[1].inventory, 1);
        assert_eq!(arrived.players[1].applied, crossing_sequence);
        for (area, expected) in [(route.source, 0), (route.destination, 1)] {
            let state = server.worlds.areas[&area].zone.state();
            assert_eq!(
                state.session.state().actors[&state.seats[1].actor]
                    .inventory
                    .get(&item)
                    .copied()
                    .unwrap_or_default(),
                expected
            );
        }
        assert_eq!(
            server.worlds.areas[&route.source]
                .zone
                .state()
                .session
                .state()
                .quests[&quest],
            QuestStatus::Active,
        );
        assert!((arrived.players[1].position[0] - 1.5).abs() < 0.02);
        assert!(arrived.players[1].position[2].abs() < 0.02);
        let saved = fs::read(config.campaign.join("authoring.json")).unwrap();
        if !interrupt {
            refuse_unpaired_inventory_save(
                fixture.root.join("unpaired-inventory"),
                &loaded[0],
                &config,
                &saved,
            );
        }
        println!(
            "Passage QUIC de {} vers {} confirmé, interruption après écriture {} et campagne {}",
            route.source,
            route.destination,
            interrupt,
            bytes_sha256(&saved),
        );
    }
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The retained wire input must preserve its exact axis values."
)]
fn reliable_action_after_newer_motion_is_retained_once() {
    let now = Instant::now();
    let actor = EntityId::deterministic("cooperative-player");
    let mut seat = Seat {
        actor,
        body: None,
        online: true,
        input: Input::default(),
        action: None,
        pending_action: None,
        dialogue_reply: None,
        seen: now,
        arrival: false,
        frozen: false,
        passage: None,
    };
    assert!(apply_motion_input(
        &mut seat,
        Input {
            sequence: 5,
            axis: [1.0, 0.0],
            ..default()
        },
        now,
    ));
    let object = EntityId::deterministic("cooperative-object");
    let command = Input {
        sequence: 4,
        jump: true,
        pickup: Some(object),
        ..default()
    };
    let mut last_reliable = 3;
    assert!(apply_reliable_input(
        &mut seat,
        &mut last_reliable,
        true,
        command,
        now
    ));
    assert_eq!(seat.input.sequence, 5);
    assert_eq!(seat.input.axis, [1.0, 0.0]);
    assert!(seat.input.jump);
    assert!(matches!(
        seat.pending_action.take(),
        Some((4, Intent::Pickup(target))) if target == object
    ));
    assert!(!apply_reliable_input(
        &mut seat,
        &mut last_reliable,
        true,
        command,
        now
    ));
    assert!(seat.pending_action.is_none());
}
