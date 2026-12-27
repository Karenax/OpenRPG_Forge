use super::*;
use crate::module_game::cooperative::zone::tests::{
    LinkedScenario, linked_fixture_for, place_seat_near_passage,
};
use forge_gameplay::{ActionObservation, GameAction, GameRequest};
use std::path::PathBuf;

fn progression_config(
    fixture: &crate::module_game::installed_fixture::Fixture,
    keys: usize,
) -> Config {
    Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: (0..keys).map(|seat| format!("{seat:032x}")).collect(),
        seconds: 10,
        campaign: fixture.root.join("progression-crossing"),
        stop: None,
        quic: true,
        recovery: None,
    }
}

fn await_ready_encounter(server: &mut Server, area: AreaId, enemy: EntityId) {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        server.advance().unwrap();
        let staged = server.staged.is_none();
        let ready = {
            let state = server.worlds.areas[&area].zone.state();
            staged
                && state.session.state().actors[&enemy].active
                && !state.awaits_physics_revalidation()
        };
        if ready {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "l’encounter de progression ne s’est pas activé"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn defeat_encounter(server: &mut Server, area: AreaId, enemy: EntityId) {
    for attack in 0..2 {
        let hosted = server.worlds.areas.get_mut(&area).unwrap();
        let mut state = hosted.zone.state_mut();
        let actor = state.seats[0].actor;
        let sequence = state.session.state().sequence;
        state
            .session
            .execute(
                &GameRequest {
                    actor,
                    command_id: CommandId::deterministic(format!("progression-crossing/{attack}")),
                    expected_sequence: sequence,
                    action: GameAction::Attack { target: enemy },
                },
                ActionObservation {
                    line_of_sight: true,
                    confirmed_contact: true,
                    ..Default::default()
                },
            )
            .unwrap();
    }
}

/// RPG-24: a three-player party splits the reward between the two online
/// residents. The offline seat stays at zero, the traveller carries only its
/// own share across the passage, and reopening the campaign duplicates neither
/// the award nor the cross-zone transfer.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Checks the award, the crossing, both peer projections and the reopened campaign as one transaction."
)]
fn crossing_moves_only_the_traveller_experience_and_reopens_without_duplication() {
    let enemy = EntityId::deterministic("coop-worlds/progression-enemy");
    let (fixture, route, loaded, _) = linked_fixture_for(LinkedScenario::Progression(enemy));
    fs::create_dir(fixture.root.join("progression-crossing")).unwrap();
    let config = progression_config(&fixture, 3);
    let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
    let address = listener.local_addr();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let mut host = join(address, &certificate, &config, 0, &loaded[0], true);
    let mut guest = join(address, &certificate, &config, 1, &loaded[0], true);
    await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[0].online && snapshot.players[1].online
    });
    await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players[0].online && snapshot.players[1].online
    });
    let actors = server.worlds.areas[&route.source]
        .zone
        .state()
        .seats
        .iter()
        .map(|seat| seat.actor)
        .collect::<Vec<_>>();

    await_ready_encounter(&mut server, route.source, enemy);
    defeat_encounter(&mut server, route.source, enemy);
    let session = &server.worlds.areas[&route.source].zone.state().session;
    assert_eq!(session.actor_experience(actors[0]), Some(2));
    assert_eq!(session.actor_experience(actors[1]), Some(2));
    assert_eq!(session.actor_experience(actors[2]), Some(0));
    assert_eq!(session.actor_rank(actors[0]), Some(2));

    let deadline = Instant::now() + Duration::from_secs(4);
    while server.staged.is_some() {
        server.advance().unwrap();
        assert!(
            Instant::now() < deadline,
            "le partage d’expérience n’a pas été confirmé"
        );
        thread::sleep(Duration::from_millis(2));
    }

    place_seat_near_passage(
        &mut server.worlds.areas.get_mut(&route.source).unwrap().zone,
        0,
    );
    host.queue(&Request::Cross {
        sequence: 1,
        door: route.door,
    })
    .unwrap();
    let destination = identity(&loaded[1]).unwrap().on_wire(3);
    assert_eq!(await_passage(&mut server, &mut host, 1), Some(destination));

    let origin = &server.worlds.areas[&route.source].zone.state().session;
    assert_eq!(origin.actor_experience(actors[0]), Some(0));
    assert_eq!(origin.actor_experience(actors[1]), Some(2));
    assert_eq!(origin.actor_experience(actors[2]), Some(0));
    let transfers = origin
        .campaign_progression_transfers()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(transfers.len(), 1);
    assert_eq!(transfers[0].experience, 2);
    let destination_session = &server.worlds.areas[&route.destination].zone.state().session;
    assert_eq!(destination_session.actor_experience(actors[0]), Some(2));
    assert_eq!(destination_session.actor_experience(actors[1]), Some(0));
    assert_eq!(destination_session.actor_experience(actors[2]), Some(0));
    assert_eq!(
        destination_session
            .campaign_progression_transfers()
            .cloned()
            .collect::<Vec<_>>(),
        transfers
    );

    drop(host);
    let mut host = join(address, &certificate, &config, 0, &loaded[1], true);
    let arrived = await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[0].online
            && snapshot
                .progression
                .is_some_and(|progress| progress.experience == 2 && progress.rank == 2)
    });
    assert_eq!(arrived.players[0].inventory, 0);

    let mut late = join(address, &certificate, &config, 2, &loaded[0], true);
    let late_view = await_snapshot(&mut server, &mut late, |snapshot| {
        snapshot.players[2].online
            && snapshot
                .progression
                .is_some_and(|progress| progress.experience == 0 && progress.rank == 1)
    });
    assert_eq!(
        late_view
            .quests
            .as_ref()
            .and_then(|quests| quests.clone().into_statuses())
            .map(|quests| quests.len()),
        Some(1)
    );

    let saved = fs::read(config.campaign.join("authoring.json")).unwrap();
    refuse_unpaired_progression_save(
        fixture.root.join("unpaired-progression"),
        &loaded[0],
        &config,
        &saved,
        actors[0],
        route.destination,
    );
    server.campaign.finish().unwrap();
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let restored = &server.worlds.areas[&route.destination].zone.state().session;
    assert_eq!(restored.actor_experience(actors[0]), Some(2));
    assert_eq!(
        restored
            .campaign_progression_transfers()
            .cloned()
            .collect::<Vec<_>>(),
        transfers
    );
    let origin = &server.worlds.areas[&route.source].zone.state().session;
    assert_eq!(origin.actor_experience(actors[0]), Some(0));
    assert_eq!(origin.actor_experience(actors[1]), Some(2));
    server.campaign.finish().unwrap();
}

fn refuse_unpaired_progression_save(
    path: PathBuf,
    loaded: &LoadedModuleZone,
    config: &Config,
    saved: &[u8],
    actor: EntityId,
    destination: AreaId,
) {
    let mut checkpoint: Value = serde_json::from_slice(saved).unwrap();
    let session = &mut checkpoint["checkpoint"]["world"]["sessions"][destination.to_string()];
    let state = &mut session["state"];
    let transfers = state
        .as_object_mut()
        .expect("état de destination")
        .remove("progression_transfers")
        .expect("transfert de progression");
    assert_eq!(transfers.as_array().unwrap().len(), 1);
    state["actors"][actor.to_string()]
        .as_object_mut()
        .unwrap()
        .remove("experience")
        .expect("expérience de destination");
    session["state_hash"] = json!(canonical_json_sha256(&session["state"]).unwrap());
    checkpoint["sha256"] = json!(canonical_json_sha256(&checkpoint["checkpoint"]).unwrap());
    fs::create_dir(&path).unwrap();
    fs::write(
        path.join("authoring.json"),
        canonical_json_bytes(&checkpoint).unwrap(),
    )
    .unwrap();
    let invalid = Config {
        address: config.address,
        keys: config.keys.clone(),
        seconds: config.seconds,
        campaign: path,
        stop: config.stop.clone(),
        quic: config.quic,
        recovery: config.recovery,
    };
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    match Server::open(Listener::Quic(listener), loaded, &invalid, None) {
        Ok(_) => panic!("un transfert de progression non apparié a ouvert la campagne"),
        Err(error) => assert!(error.contains("transferts de progression"), "{error}"),
    }
}
