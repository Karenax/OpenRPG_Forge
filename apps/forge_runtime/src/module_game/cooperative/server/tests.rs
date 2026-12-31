use super::super::motion::MotionInput;
#[cfg(feature = "qualification")]
use super::super::zone::tests::step_script;
use super::super::zone::tests::{linked_fixture, passage_quest};
use super::*;
use crate::module_game::cooperative::party_wire::{
    PartyIntent, PartyOutcome, PartyReply, PartyRequest,
};
use forge_core::{CommandId, EntityId, bytes_sha256, canonical_json_bytes, canonical_json_sha256};
use forge_delivery::cooperative_status::{invitations::InvitationCommand, polling::StatusReader};
use forge_delivery::module_runtime::prepare_cooperative_party;
use forge_gameplay::{ActionObservation, GameAction, GameRequest, QuestStatus, TradeStack};
use serde_json::{Value, json};
use std::{fs, thread};

mod narrative;
mod progression;
mod reward;
mod scope;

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

#[test]
fn bind_status_is_classified_from_error_kind_only() {
    for (kind, status) in [
        (std::io::ErrorKind::AddrInUse, "address-in-use"),
        (std::io::ErrorKind::AddrNotAvailable, "address-unavailable"),
        (std::io::ErrorKind::NetworkDown, "network-unavailable"),
        (
            std::io::ErrorKind::NetworkUnreachable,
            "network-unavailable",
        ),
        (std::io::ErrorKind::PermissionDenied, "permission-denied"),
    ] {
        assert_eq!(bind_status(kind), Some(status));
    }
    for kind in [
        std::io::ErrorKind::InvalidInput,
        std::io::ErrorKind::ConnectionRefused,
        std::io::ErrorKind::TimedOut,
    ] {
        assert_eq!(bind_status(kind), None);
    }
}

#[cfg(feature = "qualification")]
#[test]
fn scripted_authority_is_window_and_cadence_independent() {
    use super::qualification::{AuthorityTick, Script, ScriptStep};

    let (fixture, passage, loaded, _) = linked_fixture();
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let steps = step_script(pickup)
        .into_iter()
        .map(|input| ScriptStep {
            tick: input.sequence,
            seat: 0,
            sequence: input.sequence,
            axis: input.axis,
            heading: input.heading,
            sprint: input.sprint,
            jump: input.jump,
            pickup: input.pickup,
            attack: input.attack,
            talk: input.talk,
            dialogue_choice: input.dialogue_choice,
            party: super::qualification::PartyField::default(),
        })
        .collect::<Vec<_>>();
    let script = Script {
        schema: "forge.cooperative-script.v1".into(),
        module: loaded[0].manifest.module_id,
        area: passage.source,
        first_tick: 1,
        cursor: 0,
        steps,
    };
    let config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: vec!["a".repeat(32), "b".repeat(32)],
        seconds: 10,
        campaign: fixture.root.join("scripted-authority"),
        stop: None,
        quic: true,
        recovery: None,
    };
    fs::create_dir(&config.campaign).unwrap();
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    server.install_script(Some(script.clone()));

    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut reference = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    reference.prime_qualification_clock();
    let start = reference.state().positions().next().unwrap();
    let mut expected = Vec::new();
    for step in &script.steps {
        server.advance().unwrap();
        super::qualification::apply_step(&mut reference, step, Instant::now()).unwrap();
        reference.step(true).unwrap();
        assert_eq!(reference.state().tick(), step.tick);
        expected.push(AuthorityTick::single(step.tick, passage.source, &reference));
    }

    assert_eq!(server.authority_trace.len(), script.steps.len());
    // Save timing is host-dependent; only the authoritative state is compared.
    for (authoritative, reference) in server.authority_trace.iter().zip(&expected) {
        assert_eq!(authoritative.tick, reference.tick);
        assert_eq!(
            authoritative.areas, reference.areas,
            "la trace autoritaire diverge au tick {}",
            authoritative.tick
        );
    }
    let last = server.authority_trace.last().unwrap();
    assert_eq!(last.areas.len(), 1);
    assert_eq!(last.areas[0].inventory, [1, 0]);
    assert!(last.areas[0].taken.contains(&pickup));
    let end = f32::from_bits(last.areas[0].positions[0][0]);
    assert!(
        (end - start.x).abs() > 0.25,
        "le script n’a pas déplacé la place autoritaire: {start:?} → x={end}"
    );

    if server.staged.is_some() {
        server.campaign.wait().unwrap();
        server.confirm_checkpoint().unwrap();
    }
    server.campaign.stage(server.worlds.checkpoint()).unwrap();
    server.campaign.finish().unwrap();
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
    join_request(
        address,
        certificate,
        config.keys[seat].clone(),
        seat,
        identity(area).unwrap().on_wire(config.keys.len()),
        Some(config.keys.len()),
        follow_passages,
    )
}

fn connect(address: SocketAddr, certificate: &str) -> Link {
    let mut pending = quic::Client::new(certificate)
        .unwrap()
        .connect(address)
        .unwrap();
    let started = Instant::now();
    loop {
        if let Ok(link) = pending.try_recv() {
            return Link::Quic(link);
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "QUIC handshake timed out"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn join_request(
    address: SocketAddr,
    certificate: &str,
    key: String,
    seat: usize,
    offered: Identity,
    player_count: Option<usize>,
    follow_passages: bool,
) -> Link {
    let mut link = connect(address, certificate);
    link.queue(&Request::Join {
        identity: offered,
        seat,
        key,
        player_count,
        follow_passages,
        campaign_journal: follow_passages,
    })
    .unwrap();
    link
}

fn join_with_identity(
    address: SocketAddr,
    certificate: &str,
    keys: &[String],
    seat: usize,
    offered: Identity,
    follow_passages: bool,
) -> Link {
    join_request(
        address,
        certificate,
        keys[seat].clone(),
        seat,
        offered,
        None,
        follow_passages,
    )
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

fn refused_reason(server: &mut Server, mut link: Link) -> String {
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        match link.receive::<Response>() {
            Ok(replies) => {
                for reply in replies {
                    match reply {
                        Response::Refused { reason } => return reason,
                        Response::Snapshot(_) => panic!("A refused join received a snapshot"),
                        _ => {}
                    }
                }
            }
            Err(error) => panic!("Join closed before its refusal: {error}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "Join was not refused"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "One server proves the neutral refusals, the authenticated causes and the preserved reroute."
)]
fn join_refusals_name_the_cause_only_after_the_invitation_is_authenticated() {
    let (fixture, route, loaded, _) = linked_fixture();
    let config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: vec!["a".repeat(32), "b".repeat(32)],
        seconds: 10,
        campaign: fixture.root.join("admission-refusals"),
        stop: None,
        quic: true,
        recovery: None,
    };
    write_candidate(
        &config.campaign,
        &config.keys,
        &loaded,
        vec![route.source, route.destination],
        EntityId::deterministic("coop-worlds/pickup"),
    );
    let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
    let address = listener.local_addr();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    // The live table rotates the guest code, so the former campaign key is stale.
    let fresh = vec!["e".repeat(32), "f".repeat(32)];
    server.live_invitations =
        Some(LiveInvitations::new(fresh.clone(), Duration::from_secs(30), true).unwrap());
    let home = identity(&loaded[1]).unwrap().on_wire(config.keys.len());
    let elsewhere = identity(&loaded[0]).unwrap().on_wire(config.keys.len());
    let legacy = Identity { version: 3, ..home };
    let other_module = Identity {
        manifest: bytes_sha256(b"another module"),
        ..home
    };

    // Before the code is valid, every cause gets the same neutral answer.
    for key in [config.keys[1].clone(), "c".repeat(32)] {
        assert_eq!(
            refused_reason(
                &mut server,
                join_request(address, &certificate, key, 1, home, None, false),
            ),
            JOIN_CODE_REFUSED_REASON
        );
    }
    assert_eq!(
        refused_reason(
            &mut server,
            join_request(
                address,
                &certificate,
                "c".repeat(32),
                1,
                legacy,
                None,
                false,
            ),
        ),
        JOIN_CODE_REFUSED_REASON
    );
    assert_eq!(
        refused_reason(
            &mut server,
            join_request(
                address,
                &certificate,
                fresh[1].clone(),
                2,
                home,
                None,
                false
            ),
        ),
        JOIN_CODE_REFUSED_REASON
    );
    assert!(!server.worlds.online().nth(1).unwrap());
    assert_eq!(server.presence_revision, 0);

    // A valid code keeps the normal passage reroute.
    let mut redirected = join_request(
        address,
        &certificate,
        fresh[1].clone(),
        1,
        elsewhere,
        None,
        true,
    );
    assert_eq!(await_passage(&mut server, &mut redirected, 0), Some(home));
    assert!(!server.worlds.online().nth(1).unwrap());

    // Only an authenticated seat learns why it cannot enter.
    for offered in [legacy, other_module] {
        assert_eq!(
            refused_reason(
                &mut server,
                join_request(
                    address,
                    &certificate,
                    fresh[1].clone(),
                    1,
                    offered,
                    None,
                    false
                ),
            ),
            JOIN_COMPATIBILITY_REFUSED_REASON
        );
    }
    assert_eq!(
        refused_reason(
            &mut server,
            join_request(
                address,
                &certificate,
                fresh[1].clone(),
                1,
                home,
                Some(3),
                false,
            ),
        ),
        JOIN_COMPATIBILITY_REFUSED_REASON
    );

    let mut guest = join_request(
        address,
        &certificate,
        fresh[1].clone(),
        1,
        home,
        None,
        false,
    );
    let admitted = await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players[1].online
    });
    assert!(!admitted.players[0].online);
    assert_eq!(server.presence_revision, 1);

    assert_eq!(
        refused_reason(
            &mut server,
            join_request(
                address,
                &certificate,
                fresh[1].clone(),
                1,
                home,
                None,
                false
            ),
        ),
        JOIN_SEAT_TAKEN_REASON
    );
    assert_eq!(
        refused_reason(
            &mut server,
            join_request(
                address,
                &certificate,
                config.keys[1].clone(),
                1,
                home,
                None,
                false,
            ),
        ),
        JOIN_CODE_REFUSED_REASON
    );
    assert_eq!(
        refused_reason(
            &mut server,
            join_request(
                address,
                &certificate,
                fresh[1].clone(),
                1,
                legacy,
                None,
                false
            ),
        ),
        JOIN_COMPATIBILITY_REFUSED_REASON
    );
    for reason in [
        JOIN_CODE_REFUSED_REASON,
        JOIN_COMPATIBILITY_REFUSED_REASON,
        JOIN_SEAT_TAKEN_REASON,
    ] {
        assert!(!reason.contains(fresh[1].as_str()));
        assert!(!reason.contains(address.to_string().as_str()));
    }
    assert!(server.worlds.online().nth(1).unwrap());
    server.campaign.finish().unwrap();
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
        assert_eq!(
            refused_reason(
                &mut server,
                join_with_identity(address, &certificate, invalid, 1, offered, false),
            ),
            JOIN_CODE_REFUSED_REASON
        );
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
    assert_eq!(
        refused_reason(
            &mut server,
            join_with_identity(address, &certificate, &fresh, 1, offered, false),
        ),
        JOIN_CODE_REFUSED_REASON
    );
    assert_eq!(
        refused_reason(
            &mut server,
            join_with_identity(address, &certificate, &replacement, 1, offered, false),
        ),
        JOIN_CODE_REFUSED_REASON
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
        restore: forge_delivery::cooperative_status::CampaignRestore::Committed,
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

fn await_doors(server: &mut Server, link: &mut Link, after: u64) -> (u64, Vec<bool>) {
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        for reply in link.receive::<Response>().unwrap() {
            if let Response::Doors { revision, states } = reply
                && revision > after
            {
                let states = states.into_states().expect("admitted door states");
                return (revision, states);
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "Door state timed out"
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
fn party_close_notifies_admitted_quic_peers() {
    for outcome in [PartyClose::Saved, PartyClose::Unconfirmed] {
        let (fixture, _, loaded, _) = linked_fixture();
        let campaign = fixture.root.join("party-close");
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
        let mut guest = join(address, &certificate, &config, 1, &loaded[0], true);
        await_snapshot(&mut server, &mut guest, |snapshot| {
            snapshot.players[1].online
        });
        announce_party_close(&mut server.peers, outcome);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if guest.receive::<Response>().unwrap().iter().any(
                |reply| matches!(reply, Response::Refused { reason } if reason == outcome.reason()),
            ) {
                break;
            }
            assert!(Instant::now() < deadline, "close notice timed out");
            thread::sleep(Duration::from_millis(2));
        }
        server.campaign.finish().unwrap();
    }
}

#[test]
fn simultaneous_valid_crossings_are_serialized_and_confirmed_once() {
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("concurrent-passages");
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
    let zone = &mut server.worlds.areas.get_mut(&route.source).unwrap().zone;
    for index in 0..2 {
        super::super::zone::tests::place_seat_near_passage(zone, index);
        let mut state = zone.state_mut();
        state.seats[index].input.sequence = 1;
        state.seats[index].pending_action = Some((1, Intent::Cross(route.door)));
    }
    let destination = identity(&loaded[1]).unwrap().on_wire(2);
    assert_eq!(await_passage(&mut server, &mut host, 1), Some(destination));
    assert_eq!(await_passage(&mut server, &mut guest, 1), Some(destination));
    assert_eq!(server.worlds.residence, [route.destination; 2]);
    assert!(
        server.worlds.areas[&route.source]
            .zone
            .state()
            .seats
            .iter()
            .all(|seat| seat.body.is_none())
    );
    assert!(
        server.worlds.areas[&route.destination]
            .zone
            .state()
            .seats
            .iter()
            .all(|seat| seat.body.is_some())
    );
    server.campaign.finish().unwrap();
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Checks both door orders, the campaign confirmation and the reopened state as one transaction."
)]
fn opposing_door_orders_publish_one_state_only_after_the_campaign_confirm() {
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("door-durable");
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
    let door = route.door;
    let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
    let address = listener.local_addr();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let mut host = join(address, &certificate, &config, 0, &loaded[0], false);
    let mut guest = join(address, &certificate, &config, 1, &loaded[0], false);
    await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players.iter().all(|player| player.online)
    });
    await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players.iter().all(|player| player.online)
    });

    {
        let zone = &mut server.worlds.areas.get_mut(&route.source).unwrap().zone;
        super::super::zone::tests::place_seat_near_passage(zone, 0);
        super::super::zone::tests::place_seat_near_passage(zone, 1);
        let mut state = zone.state_mut();
        state.seats[0].input.sequence = 1;
        state.seats[0].pending_action = Some((1, Intent::SetDoor { door, open: false }));
        state.seats[1].input.sequence = 1;
        state.seats[1].pending_action = Some((1, Intent::SetDoor { door, open: true }));
    }
    server.advance().unwrap();
    let published = server.worlds.areas[&route.source].published.doors.clone();
    assert_eq!(
        published,
        super::super::DoorStates::from_states([false].into_iter()),
        "the closed door must stay published until the campaign write confirms"
    );
    assert!(
        server.staged.is_some(),
        "both door orders must stage one campaign checkpoint"
    );
    assert_eq!(
        server.worlds.areas[&route.source]
            .zone
            .door_collider_disabled(door),
        Some(false)
    );
    let early = host.receive::<Response>().unwrap();
    assert!(
        !early
            .iter()
            .any(|reply| matches!(reply, Response::Doors { revision, .. } if *revision > 0)),
        "a door state cannot be acknowledged before the campaign write"
    );

    server.campaign.wait().unwrap();
    server.confirm_checkpoint().unwrap();
    assert_eq!(
        server.worlds.areas[&route.source]
            .zone
            .door_collider_disabled(door),
        Some(true)
    );
    assert_eq!(
        server.worlds.areas[&route.source].published.doors,
        super::super::DoorStates::from_states([true].into_iter())
    );
    let (revision, states) = await_doors(&mut server, &mut host, 0);
    assert_eq!((revision, states), (1, vec![true]));
    let (_, states) = await_doors(&mut server, &mut guest, 0);
    assert_eq!(states, vec![true]);
    let receipts = server.worlds.areas[&route.source]
        .zone
        .state()
        .session
        .state()
        .receipts
        .len();
    for peer in &mut server.peers {
        if peer.seat.is_some() {
            peer.reliable_input_sequence = 1;
        }
    }
    host.queue(&Request::Input(Input {
        sequence: 1,
        door: Some(super::super::DoorIntent {
            object: door,
            open: false,
        }),
        ..default()
    }))
    .unwrap();
    for _ in 0..3 {
        server.advance().unwrap();
    }
    let state = server.worlds.areas[&route.source].zone.state();
    assert!(state.session.state().objects[&door].open);
    assert_eq!(state.session.state().receipts.len(), receipts);
    drop(host);
    drop(guest);
    let Server {
        campaign,
        listener,
        peers,
        worlds,
        ..
    } = server;
    drop((listener, peers, worlds));
    campaign.finish().unwrap();
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let reopened = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    assert!(
        reopened.worlds.areas[&route.source]
            .zone
            .state()
            .session
            .state()
            .objects[&door]
            .open
    );
    assert_eq!(
        reopened.worlds.areas[&route.source]
            .zone
            .door_collider_disabled(door),
        Some(true)
    );
    reopened.campaign.finish().unwrap();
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
fn door_intent_is_reliable_and_a_stale_sequence_is_ignored() {
    let now = Instant::now();
    let door = EntityId::deterministic("cooperative-door");
    let mut seat = Seat {
        actor: EntityId::deterministic("cooperative-player"),
        body: None,
        online: true,
        input: Input {
            sequence: 1,
            ..default()
        },
        action: None,
        last_door: None,
        pending_door: None,
        pending_action: None,
        dialogue_reply: None,
        seen: now,
        arrival: false,
        frozen: false,
        passage: None,
        party: None,
        return_pending: None,
    };
    let mut last_reliable = 1;
    let stale = Input {
        sequence: 1,
        door: Some(super::super::DoorIntent {
            object: door,
            open: true,
        }),
        ..default()
    };
    assert!(!apply_reliable_input(
        &mut seat,
        &mut last_reliable,
        false,
        stale,
        now
    ));
    assert!(seat.pending_action.is_none());

    let fresh = Input {
        sequence: 2,
        door: Some(super::super::DoorIntent {
            object: door,
            open: false,
        }),
        ..default()
    };
    assert!(apply_reliable_input(
        &mut seat,
        &mut last_reliable,
        false,
        fresh,
        now
    ));
    assert!(matches!(
        seat.pending_action.take(),
        Some((
            2,
            Intent::SetDoor {
                door: target,
                open: false
            }
        )) if target == door
    ));
    assert!(!apply_reliable_input(
        &mut seat,
        &mut last_reliable,
        false,
        fresh,
        now
    ));
    assert!(seat.pending_action.is_none());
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
        last_door: None,
        pending_door: None,
        pending_action: None,
        dialogue_reply: None,
        seen: now,
        arrival: false,
        frozen: false,
        passage: None,
        party: None,
        return_pending: None,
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

fn await_party(server: &mut Server, link: &mut Link, sequence: u64) -> PartyReply {
    let started = Instant::now();
    loop {
        server.advance().unwrap();
        for reply in link.receive::<Response>().unwrap() {
            match reply {
                Response::Party(reply) if reply.sequence == sequence => return reply,
                Response::Refused { reason } => panic!("Party refused: {reason}"),
                _ => {}
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "party reply timed out"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

/// RPG-32: a trade proposal and its acceptance are answered only after the
/// campaign checkpoint, the recipient learns about the offer while its overlay
/// stays closed, and replaying a request cannot move the stack twice.
#[test]
fn party_trade_outcomes_wait_for_the_checkpoint_and_replay_once() {
    trade_checkpoint(false);
}

#[test]
fn party_trade_reconnect_with_two_offers_for_the_last_unit() {
    trade_checkpoint(true);
}

#[expect(
    clippy::too_many_lines,
    reason = "The same two QUIC clients exercise checkpoint, reconnect, settlement and replays."
)]
fn trade_checkpoint(competing: bool) {
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("party-trade");
    fs::create_dir(&campaign).unwrap();
    let config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: vec!["a".repeat(64), "b".repeat(64)],
        seconds: 10,
        campaign: campaign.clone(),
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
        snapshot.players.iter().all(|player| player.online)
    });
    await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players.iter().all(|player| player.online)
    });

    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let item = EntityId::deterministic("coop-worlds/item");
    host.queue(&Request::Input(Input {
        sequence: 1,
        pickup: Some(pickup),
        ..Default::default()
    }))
    .unwrap();
    await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[0].inventory == 1
    });
    let host_actor = server.worlds.area_mut(0).zone.state().seats[0].actor;
    let guest_actor = server.worlds.area_mut(1).zone.state().seats[1].actor;
    let proposal = PartyIntent::ProposeTrade {
        recipient: guest_actor,
        offered: TradeStack::new(item, 1),
        requested: None,
    };
    host.queue(&Request::Party(PartyRequest {
        sequence: 1,
        page: 0,
        intent: Some(proposal),
    }))
    .unwrap();
    let proposed = await_party(&mut server, &mut host, 1);
    assert_eq!(proposed.outcome, Some(PartyOutcome::Accepted));
    assert_eq!(proposed.view.offers_total, 1);
    let offer = proposed.view.offers[0].id;

    // The recipient sees the offer without ever opening its panel.
    let notified = await_party(&mut server, &mut guest, 0);
    assert_eq!(notified.outcome, None);
    assert_eq!(notified.view.offers_total, 1);
    assert_eq!(notified.view.offers[0].id, offer);
    assert!(fs::read(campaign.join("authoring.json")).is_ok());

    // Replaying the exact proposal sequence is ignored before any second offer.
    host.queue(&Request::Party(PartyRequest {
        sequence: 1,
        page: 0,
        intent: Some(proposal),
    }))
    .unwrap();
    for _ in 0..6 {
        server.advance().unwrap();
    }
    assert_eq!(
        server.worlds.areas[&route.source]
            .zone
            .state()
            .session
            .trade_offers_for(host_actor)
            .unwrap()
            .iter()
            .filter(|view| view.status == forge_gameplay::TradeStatus::Open)
            .count(),
        1
    );

    let mut competing_offer = None;
    if competing {
        host.queue(&Request::Party(PartyRequest {
            sequence: 2,
            page: 0,
            intent: Some(proposal),
        }))
        .unwrap();
        let other = await_party(&mut server, &mut host, 2);
        assert_eq!(other.outcome, Some(PartyOutcome::Accepted));
        assert_eq!(other.view.offers_total, 2);
        let id = other.view.offers.iter().find(|o| o.id != offer).unwrap().id;
        competing_offer = Some(id);
        drop(guest);
        await_snapshot(&mut server, &mut host, |s| !s.players[1].online);
        guest = join(address, &certificate, &config, 1, &loaded[0], true);
        await_snapshot(&mut server, &mut guest, |s| s.players[1].online);
        guest
            .queue(&Request::Party(PartyRequest {
                sequence: 1,
                page: 0,
                intent: None,
            }))
            .unwrap();
        // Read-only refreshes push the view on sequence zero. Only
        // mutations echo the request sequence with a settlement outcome.
        let restored = await_party(&mut server, &mut guest, 0);
        assert_eq!(restored.outcome, None);
        assert_eq!(restored.view.offers_total, 2);
        for expected in [offer, id] {
            assert!(restored.view.offers.iter().any(|o| o.id == expected));
        }
        // The player can browse another page and return without a game action.
        for (sequence, page) in [(2, 1), (3, 0)] {
            guest
                .queue(&Request::Party(PartyRequest {
                    sequence,
                    page,
                    intent: None,
                }))
                .unwrap();
            let reply = await_party(&mut server, &mut guest, 0);
            assert_eq!(reply.view.page, page);
            assert_eq!(reply.view.revision, restored.view.revision);
            assert_eq!(reply.view.offers.len(), if page == 0 { 2 } else { 0 });
        }
    }

    guest
        .queue(&Request::Party(PartyRequest {
            sequence: 4,
            page: 0,
            intent: Some(PartyIntent::AcceptTrade { offer }),
        }))
        .unwrap();
    let accepted = await_party(&mut server, &mut guest, 4);
    assert_eq!(accepted.outcome, Some(PartyOutcome::Accepted));
    assert_eq!(
        accepted
            .view
            .inventory
            .iter()
            .filter(|stack| stack.item == item)
            .map(|stack| stack.quantity)
            .sum::<u32>(),
        1
    );
    let host_view = await_party(&mut server, &mut host, 0);
    assert_eq!(host_view.outcome, None);
    assert_eq!(host_view.view.inventory_total, 0);

    // Replaying the exact acceptance sequence cannot move the stack again.
    guest
        .queue(&Request::Party(PartyRequest {
            sequence: 4,
            page: 0,
            intent: Some(PartyIntent::AcceptTrade { offer }),
        }))
        .unwrap();
    for _ in 0..6 {
        server.advance().unwrap();
    }
    if let Some(offer) = competing_offer {
        guest
            .queue(&Request::Party(PartyRequest {
                sequence: 5,
                page: 0,
                intent: Some(PartyIntent::AcceptTrade { offer }),
            }))
            .unwrap();
        let denied = await_party(&mut server, &mut guest, 5);
        assert_eq!(denied.outcome, Some(PartyOutcome::Refused));
        host.queue(&Request::Party(PartyRequest {
            sequence: 5,
            page: 0,
            intent: Some(PartyIntent::CancelTrade { offer }),
        }))
        .unwrap();
        let cancelled = await_party(&mut server, &mut host, 5);
        assert_eq!(cancelled.outcome, Some(PartyOutcome::Accepted));
        assert_eq!(cancelled.view.offers_total, 0);
    }
    let session = &server.worlds.areas[&route.source].zone.state().session;
    assert_eq!(session.state().actors[&guest_actor].inventory[&item], 1);
    assert_eq!(
        session.state().actors[&host_actor]
            .inventory
            .get(&item)
            .copied()
            .unwrap_or_default(),
        0
    );
    assert!(
        session
            .trade_offers_for(guest_actor)
            .unwrap()
            .iter()
            .all(|view| view.status != forge_gameplay::TradeStatus::Open)
    );
    assert!(fs::read(campaign.join("authoring.json")).is_ok());
    server.campaign.finish().unwrap();
}

#[test]
fn idle_guest_keeps_its_seat_without_freezing_the_authoritative_encounter_clock() {
    // RPG-25 study only. No pause packet or collective pause rule is added.
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("guest-decision-time");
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
    await_snapshot(&mut server, &mut host, |s| {
        s.players.iter().all(|p| p.online)
    });
    let admission = await_snapshot(&mut server, &mut guest, |s| {
        s.players.iter().all(|p| p.online)
    });
    let guest_sequence = admission.players[1].applied;
    let start_server = server.tick;
    let start_zone = server.worlds.areas[&route.source].zone.state().tick();
    let started = Instant::now();
    for _ in 0..30 {
        server.advance().unwrap();
        // Keep the host responsive. The guest makes no choice and does not
        // poll its own application queue during these authoritative steps.
        for reply in host.receive::<Response>().unwrap() {
            assert!(!matches!(reply, Response::Refused { .. }));
        }
        thread::sleep(Duration::from_millis(2));
    }
    let elapsed = started.elapsed();
    let zone = server.worlds.areas[&route.source].zone.state();
    assert_eq!(server.tick - start_server, 30);
    assert_eq!(zone.tick() - start_zone, 30);
    assert!(zone.seats.iter().take(2).all(|s| s.online));
    assert_eq!(zone.seats[1].input.sequence, guest_sequence);
    // The QUIC link only retransmits a durable snapshot on change. Movement
    // and the current tick are transported separately even at rest.
    let wait = Instant::now();
    loop {
        server.advance().unwrap();
        for reply in guest.receive::<Response>().unwrap() {
            assert!(!matches!(reply, Response::Refused { .. }));
        }
        if let Some(MotionDatagram::State(current)) = guest.receive_motion()
            && current.tick >= start_zone + 30
        {
            assert_eq!(current.players()[1].applied, guest_sequence);
            break;
        }
        assert!(
            wait.elapsed() < Duration::from_secs(3),
            "Guest never received the new tick"
        );
        thread::sleep(Duration::from_millis(1));
    }
    eprintln!(
        "RPG-25 guest idle, authority advanced 30 steps in {elapsed:?}, guest still online, guest input {guest_sequence}"
    );
    server.campaign.finish().unwrap();
}

/// RPG-25 study only: an idle guest does not stop a timed encounter on the authority.
/// The two prospective attacks run on clones: no attack is injected into the server.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "One loopback encounter observes input, elapsed time, expiry and both prospective attacks."
)]
fn idle_guest_keeps_encounter_effect_clock_advancing_and_changes_attack_outcome() {
    use super::super::zone::tests::{LinkedScenario, linked_fixture_for};
    use forge_gameplay::{EffectEndReason, GameSession, GameplayEvent};
    let enemy = EntityId::deterministic("coop-worlds/encounter-enemy");
    let ability = EntityId::deterministic("rpg25/ward");
    let (fixture, route, loaded, _) = linked_fixture_for(LinkedScenario::CampEncounterTimed(enemy));
    let campaign = fixture.root.join("guest-timed-encounter");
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
    await_snapshot(&mut server, &mut host, |s| {
        s.players.iter().all(|p| p.online)
    });
    let admission = await_snapshot(&mut server, &mut guest, |s| {
        s.players.iter().all(|p| p.online)
    });
    let guest_sequence = admission.players[1].applied;
    for _ in 0..60 {
        let state = server.worlds.areas[&route.source].zone.state();
        if state.session.state().actors[&enemy].active
            && !state.session.state().requires_physics_revalidation
        {
            break;
        }
        server.advance().unwrap();
    }
    let host_actor = server.worlds.areas[&route.source].zone.state().seats[0].actor;
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let item = EntityId::deterministic("coop-worlds/item");
    host.queue(&Request::Input(Input {
        sequence: 1,
        pickup: Some(pickup),
        ..Default::default()
    }))
    .unwrap();
    // Motion acknowledgement can be visible before the reliable action.
    let picked = await_snapshot(&mut server, &mut host, |s| {
        s.players[0]
            .action
            .is_some_and(|result| result.sequence == 1)
    });
    let owner = server.worlds.areas[&route.source].zone.state();
    assert!(
        picked.players[0]
            .action
            .is_some_and(|result| result.accepted),
        "pickup refused at tick {}: player {:?}, token {:?}, projected actors {:?}",
        owner.session.state().tick,
        owner.session.state().actors[&host_actor].position,
        owner.session.state().objects[&pickup].position,
        owner
            .session
            .state()
            .actors
            .values()
            .map(|a| a.position)
            .collect::<Vec<_>>(),
    );
    assert_eq!(picked.taken, [pickup]);
    assert_eq!(
        picked.players[0].inventory, 1,
        "host must collect the ward cost"
    );
    host.queue(&Request::Party(PartyRequest {
        sequence: 1,
        page: 0,
        intent: Some(PartyIntent::UseAbility {
            ability,
            target: host_actor,
        }),
    }))
    .unwrap();
    let reply = await_party(&mut server, &mut host, 1);
    assert_eq!(reply.outcome, Some(PartyOutcome::Accepted));
    let initial = server.worlds.areas[&route.source]
        .zone
        .state()
        .session
        .clone();
    let time = initial.state().simulation.as_ref().unwrap();
    assert!(initial.state().actors[&enemy].active);
    assert_eq!(time.activations.len(), 1);
    assert_eq!(initial.effective_attack_protection(host_actor), Some(13));
    assert_eq!(initial.state().actors[&host_actor].stamina, 95);
    assert_eq!(
        initial.state().actors[&host_actor].inventory.get(&item),
        None
    );
    let active = time
        .effects
        .values()
        .find(|e| e.target == host_actor)
        .expect("active ward");
    let instance = active.id;
    let start_time = time.elapsed_ns;
    let expiry = active.expires_at_ns;
    assert!(expiry > start_time);
    let start_tick = server.tick;
    let mut ended = 0;
    let mut observed_tick = initial.state().tick;
    let started = Instant::now();
    for _ in 0..150 {
        server.advance().unwrap();
        for response in host.receive::<Response>().unwrap() {
            assert!(!matches!(response, Response::Refused { .. }));
        }
        let state = server.worlds.areas[&route.source].zone.state();
        if state.session.state().tick > observed_tick {
            observed_tick = state.session.state().tick;
            if let Some(frame) = &state.session.state().last_frame {
                ended += frame.events.iter().filter(|event| matches!(event, GameplayEvent::TimedEffectEnded { instance: id, reason: EffectEndReason::Expired } if *id == instance)).count();
            }
        }
        if state
            .session
            .state()
            .simulation
            .as_ref()
            .unwrap()
            .elapsed_ns
            >= expiry
        {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let current = server.worlds.areas[&route.source].zone.state();
    let continuous = current.session.clone();
    let now = continuous.state().simulation.as_ref().unwrap();
    assert!(now.elapsed_ns >= expiry && now.elapsed_ns > start_time);
    let elapsed_ns = now.elapsed_ns - start_time;
    assert_eq!(ended, 1);
    assert_eq!(continuous.effective_attack_protection(host_actor), Some(3));
    assert_eq!(continuous.state().actors[&host_actor].stamina, 95);
    assert_eq!(
        continuous.state().actors[&host_actor].inventory.get(&item),
        None
    );
    assert!(current.seats.iter().take(2).all(|seat| seat.online));
    assert_eq!(current.seats[1].input.sequence, guest_sequence);
    let strike = |mut session: GameSession| {
        let request = GameRequest {
            command_id: CommandId::deterministic("rpg25/prospective-attack"),
            expected_sequence: session.state().sequence,
            actor: enemy,
            action: GameAction::Attack { target: host_actor },
        };
        let receipt = session
            .execute(
                &request,
                ActionObservation {
                    line_of_sight: true,
                    confirmed_contact: true,
                    water_contact: false,
                },
            )
            .unwrap();
        (receipt.events, session.state().actors[&host_actor].vitality)
    };
    let (guarded_events, guarded_vitality) = strike(initial);
    let (expired_events, expired_vitality) = strike(continuous);
    assert_eq!((guarded_vitality, expired_vitality), (93, 83));
    eprintln!(
        "RPG-25 real QUIC: ticks={}, simulation_ns={}, elapsed_wall={:?}, guarded={guarded_events:?}, expired={expired_events:?}",
        server.tick - start_tick,
        elapsed_ns,
        started.elapsed()
    );
    server.campaign.finish().unwrap();
}

#[cfg(feature = "qualification")]
fn scripted_party_step(
    server: &Server,
    loaded: &LoadedModuleZone,
    area: forge_core::AreaId,
    seat: usize,
    sequence: u64,
    intent: PartyIntent,
) -> super::qualification::Script {
    use super::qualification::{Script, ScriptStep};
    let tick = server.worlds.areas[&area].zone.state().tick() + 1;
    Script {
        schema: "forge.cooperative-script.v2".into(),
        module: loaded.manifest.module_id,
        area,
        first_tick: tick,
        cursor: 0,
        steps: vec![ScriptStep {
            tick,
            seat,
            sequence,
            axis: [0.0, 0.0],
            heading: 0.0,
            sprint: false,
            jump: false,
            pickup: None,
            attack: None,
            talk: None,
            dialogue_choice: None,
            party: super::qualification::PartyField::new(intent),
        }],
    }
}

#[cfg(feature = "qualification")]
fn confirm_scripted_proposal(
    server: &mut Server,
    area: forge_core::AreaId,
    guest: EntityId,
) -> CommandId {
    assert!(
        server.staged.is_some(),
        "accepted proposal must stage campaign"
    );
    assert!(
        server
            .authority_trace
            .last()
            .unwrap()
            .party_results
            .as_ref()
            .unwrap()
            .iter()
            .any(|value| value["seat"] == 0 && value["outcome"]["kind"] == "accepted")
    );
    server.campaign.wait().unwrap();
    server.confirm_checkpoint().unwrap();
    server.worlds.areas[&area]
        .zone
        .state()
        .session
        .trade_offers_for(guest)
        .unwrap()
        .iter()
        .find(|view| view.status == forge_gameplay::TradeStatus::Open)
        .unwrap()
        .offer
        .id
}

#[cfg(feature = "qualification")]
fn assert_scripted_offer_open(
    server: &Server,
    area: forge_core::AreaId,
    guest: EntityId,
    offer: CommandId,
) {
    assert!(
        server.worlds.areas[&area]
            .zone
            .state()
            .session
            .trade_offers_for(guest)
            .unwrap()
            .iter()
            .any(|view| view.offer.id == offer && view.status == forge_gameplay::TradeStatus::Open)
    );
}

#[cfg(feature = "qualification")]
fn assert_scripted_inventory(
    server: &Server,
    area: forge_core::AreaId,
    seller: EntityId,
    buyer: EntityId,
    item: EntityId,
) {
    let state = server.worlds.areas[&area].zone.state().session.state();
    assert_eq!(state.actors[&buyer].inventory.get(&item), Some(&1));
    assert_eq!(state.actors[&seller].inventory.get(&item), None);
}

#[cfg(feature = "qualification")]
#[test]
fn scripted_party_uses_authenticated_seats_and_survives_checkpoint() {
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("scripted-party");
    fs::create_dir(&campaign).unwrap();
    let config = Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: vec!["a".repeat(64), "b".repeat(64)],
        seconds: 10,
        campaign: campaign.clone(),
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
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let item = EntityId::deterministic("coop-worlds/item");
    host.queue(&Request::Input(Input {
        sequence: 1,
        pickup: Some(pickup),
        ..Default::default()
    }))
    .unwrap();
    await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[0].inventory == 1
    });
    let host_actor = server.worlds.area_mut(0).zone.state().seats[0].actor;
    let guest_actor = server.worlds.area_mut(1).zone.state().seats[1].actor;
    let proposal = scripted_party_step(
        &server,
        &loaded[0],
        route.source,
        0,
        10_000,
        PartyIntent::ProposeTrade {
            recipient: guest_actor,
            offered: TradeStack::new(item, 1),
            requested: None,
        },
    );
    server.install_script(Some(proposal));
    server.advance().unwrap();
    let offer = confirm_scripted_proposal(&mut server, route.source, guest_actor);
    server.campaign.stage(server.worlds.checkpoint()).unwrap();
    drop(host);
    drop(guest);
    let Server { campaign, .. } = server;
    campaign.finish().unwrap();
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
    assert_scripted_offer_open(&server, route.source, guest_actor, offer);
    let acceptance = scripted_party_step(
        &server,
        &loaded[0],
        route.source,
        1,
        10_001,
        PartyIntent::AcceptTrade { offer },
    );
    server.install_script(Some(acceptance));
    server.advance().unwrap();
    assert!(
        server.staged.is_some(),
        "accepted trade must stage campaign"
    );
    server.campaign.wait().unwrap();
    server.confirm_checkpoint().unwrap();
    assert_scripted_inventory(&server, route.source, host_actor, guest_actor, item);
    server.campaign.stage(server.worlds.checkpoint()).unwrap();
    drop(host);
    drop(guest);
    let Server { campaign, .. } = server;
    campaign.finish().unwrap();
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let reopened = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    assert_scripted_inventory(&reopened, route.source, host_actor, guest_actor, item);
}

#[cfg(feature = "qualification")]
#[test]
fn scripted_party_rejects_an_unauthenticated_seat_without_mutation() {
    use super::qualification::{Script, ScriptStep};
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("scripted-party-no-peer");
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
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let before = server.worlds.areas[&route.source]
        .zone
        .state()
        .session
        .save_cooperative_bytes()
        .unwrap();
    server.install_script(Some(Script {
        schema: "forge.cooperative-script.v2".into(),
        module: loaded[0].manifest.module_id,
        area: route.source,
        first_tick: 1,
        cursor: 0,
        steps: vec![ScriptStep {
            tick: 1,
            seat: 0,
            sequence: 1,
            axis: [0.0, 0.0],
            heading: 0.0,
            sprint: false,
            jump: false,
            pickup: None,
            attack: None,
            talk: None,
            dialogue_choice: None,
            party: super::qualification::PartyField::new(PartyIntent::AcceptTrade {
                offer: CommandId::deterministic("absent-offer"),
            }),
        }],
    }));
    assert!(server.advance().is_err());
    assert!(server.staged.is_none());
    assert_eq!(
        before,
        server.worlds.areas[&route.source]
            .zone
            .state()
            .session
            .save_cooperative_bytes()
            .unwrap()
    );
}

#[cfg(feature = "qualification")]
#[test]
fn scripted_party_rejects_unconnected_counterparty() {
    let (fixture, route, loaded, _) = linked_fixture();
    let campaign = fixture.root.join("scripted-party-offline-target");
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
    await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[0].online
    });
    let guest = server.worlds.area_mut(1).zone.state().seats[1].actor;
    let before = server.worlds.areas[&route.source]
        .zone
        .state()
        .session
        .save_cooperative_bytes()
        .unwrap();
    let script = scripted_party_step(
        &server,
        &loaded[0],
        route.source,
        0,
        100,
        PartyIntent::ProposeTrade {
            recipient: guest,
            offered: TradeStack::new(EntityId::deterministic("coop-worlds/item"), 1),
            requested: None,
        },
    );
    server.install_script(Some(script));
    assert!(server.advance().is_err());
    assert!(server.staged.is_none());
    assert_eq!(
        before,
        server.worlds.areas[&route.source]
            .zone
            .state()
            .session
            .save_cooperative_bytes()
            .unwrap()
    );
}
