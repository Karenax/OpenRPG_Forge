use super::*;
use crate::module_game::cooperative::zone::tests::{
    LinkedScenario, linked_fixture_for, passage_quest,
};
use crate::module_game::cooperative::{DialogueChoice, DialogueOffer};

fn scope_config(fixture: &crate::module_game::installed_fixture::Fixture) -> Config {
    Config {
        address: "127.0.0.1:0".parse().unwrap(),
        keys: (0..3).map(|seat| format!("{seat:032x}")).collect(),
        seconds: 10,
        campaign: fixture.root.join("personal-scopes"),
        stop: None,
        quic: true,
        recovery: None,
    }
}

fn await_offer(server: &mut Server, link: &mut Link, sequence: u64) -> DialogueOffer {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        server.advance().unwrap();
        for response in link.receive::<Response>().unwrap() {
            if let Response::Dialogue {
                sequence: received,
                offer,
            } = response
                && received == sequence
            {
                return offer.expect("offre de dialogue autorisée");
            }
        }
        assert!(
            Instant::now() < deadline,
            "l’offre de dialogue n’est pas arrivée"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn choose(
    server: &mut Server,
    link: &mut Link,
    talk_sequence: u64,
    choice_sequence: u64,
    speaker: EntityId,
    node: EntityId,
    choice: EntityId,
) {
    link.queue(&Request::Input(Input {
        sequence: talk_sequence,
        talk: Some(speaker),
        ..Default::default()
    }))
    .unwrap();
    let offer = await_offer(server, link, talk_sequence);
    assert!(offer.choices.contains(&choice));
    link.queue(&Request::Input(Input {
        sequence: choice_sequence,
        dialogue_choice: Some(DialogueChoice {
            speaker,
            node,
            choice,
        }),
        ..Default::default()
    }))
    .unwrap();
}

fn await_journal(server: &mut Server, link: &mut Link, index: u32) -> JournalPage {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        server.advance().unwrap();
        for response in link.receive::<Response>().unwrap() {
            if let Response::Journal(page) = response
                && page.index == index
            {
                return page;
            }
        }
        assert!(
            Instant::now() < deadline,
            "la page de journal n’est pas arrivée"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn journal_index(server: &Server, area: AreaId, quest: EntityId) -> u32 {
    let total = server.worlds.journal.total();
    (0..total)
        .find(|&index| {
            server
                .worlds
                .journal_entry(0, index)
                .is_some_and(|entry| entry.area == area && entry.quest == quest)
        })
        .expect("quête présente dans le journal")
}

fn local_index(server: &Server, area: AreaId, quest: EntityId) -> usize {
    server.worlds.areas[&area]
        .zone
        .state()
        .session
        .document()
        .quests
        .iter()
        .position(|definition| definition.id == quest)
        .expect("quête présente dans la zone")
}

fn projected_status(snapshot: &Snapshot, index: usize) -> Option<QuestStatus> {
    snapshot
        .quests
        .as_ref()?
        .clone()
        .into_statuses()?
        .get(index)
        .copied()
}

/// REC-14: a group quest stays identical for every seat, including a late
/// arrival, and cannot acquire one seat's personal status.
#[test]
fn group_quest_status_is_shared_by_every_peer_and_the_late_arrival() {
    let (fixture, route, loaded, _) = linked_fixture_for(LinkedScenario::PersonalScopes);
    fs::create_dir(fixture.root.join("personal-scopes")).unwrap();
    let config = scope_config(&fixture);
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

    let [speaker, group, node, group_choice] = passage_quest();
    assert_eq!(
        server.worlds.journal_stamp(0),
        server.worlds.journal_stamp(1),
        "une progression identique partage la même révision de journal"
    );
    let group_index = local_index(&server, route.source, group);
    choose(&mut server, &mut guest, 1, 2, speaker, node, group_choice);
    await_snapshot(&mut server, &mut guest, |snapshot| {
        projected_status(snapshot, group_index) == Some(QuestStatus::Active)
    });
    await_snapshot(&mut server, &mut host, |snapshot| {
        projected_status(snapshot, group_index) == Some(QuestStatus::Active)
    });
    assert_eq!(
        server.worlds.journal_stamp(0),
        server.worlds.journal_stamp(1),
        "une quête de groupe reste partagée par toutes les places"
    );

    let mut late = join(address, &certificate, &config, 2, &loaded[0], true);
    let late_view = await_snapshot(&mut server, &mut late, |snapshot| {
        snapshot.players[2].online
            && projected_status(snapshot, group_index) == Some(QuestStatus::Active)
    });
    assert_eq!(late_view.players[2].inventory, 0);

    let journal = journal_index(&server, route.source, group);
    for link in [&mut host, &mut guest, &mut late] {
        link.queue(&Request::Journal { index: journal }).unwrap();
        let page = await_journal(&mut server, link, journal);
        assert_eq!(page.entry.unwrap().status, QuestStatus::Active);
    }

    server.campaign.finish().unwrap();
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let state = server.worlds.areas[&route.source].zone.state();
    assert_eq!(
        state.session.quest_status_for(state.seats[1].actor, group),
        Some(QuestStatus::Active)
    );
    assert_eq!(
        state.session.quest_status_for(state.seats[0].actor, group),
        Some(QuestStatus::Active)
    );
    server.campaign.finish().unwrap();
}

/// REC-14: a personal status and its journal page reach only their seat. A
/// late arrival keeps the authored available status and no reward.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "The personal acceptance is checked on its peer, another peer, a late arrival and a reopened campaign."
)]
fn personal_status_and_journal_page_reach_only_their_peer() {
    let (fixture, route, loaded, _) = linked_fixture_for(LinkedScenario::PersonalScopes);
    fs::create_dir(fixture.root.join("personal-scopes")).unwrap();
    let config = scope_config(&fixture);
    let (listener, certificate) = quic::Listener::bind(config.address).unwrap();
    let address = listener.local_addr();
    let mut server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let personal = EntityId::deterministic("coop-worlds/personal");
    let personal_index = local_index(&server, route.source, personal);
    let mut host = join(address, &certificate, &config, 0, &loaded[0], true);
    await_snapshot(&mut server, &mut host, |snapshot| {
        projected_status(snapshot, personal_index) == Some(QuestStatus::Available)
    });
    let mut guest = join(address, &certificate, &config, 1, &loaded[0], true);
    await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[0].online && snapshot.players[1].online
    });
    await_snapshot(&mut server, &mut guest, |snapshot| {
        snapshot.players[0].online && snapshot.players[1].online
    });

    let [speaker, _group, node, _group_choice] = passage_quest();
    assert_eq!(
        server.worlds.journal_stamp(0),
        server.worlds.journal_stamp(1),
        "deux progressions identiques partagent la même révision de journal"
    );
    let personal_solution = EntityId::deterministic("coop-worlds/personal-solution");
    let personal_choice = EntityId::deterministic("coop-worlds/personal-choice");
    let personal_finish = EntityId::deterministic("coop-worlds/personal-finish");
    let personal_reward = EntityId::deterministic("coop-worlds/personal-reward");
    choose(
        &mut server,
        &mut guest,
        1,
        2,
        speaker,
        node,
        personal_choice,
    );
    await_snapshot(&mut server, &mut guest, |snapshot| {
        projected_status(snapshot, personal_index) == Some(QuestStatus::Active)
    });
    let host_after_accept = await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[1]
            .action
            .is_some_and(|action| action.sequence == 2 && action.accepted)
    });
    assert!(
        projected_status(&host_after_accept, personal_index)
            .is_none_or(|status| status == QuestStatus::Available)
    );
    choose(
        &mut server,
        &mut guest,
        3,
        4,
        speaker,
        node,
        personal_finish,
    );
    let completed = await_snapshot(&mut server, &mut guest, |snapshot| {
        projected_status(snapshot, personal_index) == Some(QuestStatus::Completed)
    });
    let host_after_completion = await_snapshot(&mut server, &mut host, |snapshot| {
        snapshot.players[1]
            .action
            .is_some_and(|action| action.sequence == 4 && action.accepted)
    });
    assert!(
        projected_status(&host_after_completion, personal_index)
            .is_none_or(|status| status == QuestStatus::Available)
    );
    assert_eq!(completed.players[1].inventory, 1);
    assert_eq!(completed.players[0].inventory, 0);
    assert_ne!(
        server.worlds.journal_stamp(0),
        server.worlds.journal_stamp(1),
        "deux progressions personnelles différentes exigent des révisions distinctes"
    );

    let journal = journal_index(&server, route.source, personal);
    guest.queue(&Request::Journal { index: journal }).unwrap();
    let guest_page = await_journal(&mut server, &mut guest, journal);
    assert_eq!(guest_page.entry.unwrap().status, QuestStatus::Completed);
    host.queue(&Request::Journal { index: journal }).unwrap();
    let host_page = await_journal(&mut server, &mut host, journal);
    assert_eq!(host_page.entry.unwrap().status, QuestStatus::Available);

    let mut late = join(address, &certificate, &config, 2, &loaded[0], true);
    let late_view = await_snapshot(&mut server, &mut late, |snapshot| {
        snapshot.players[2].online
            && projected_status(snapshot, personal_index) == Some(QuestStatus::Available)
    });
    assert_eq!(late_view.players[2].inventory, 0);

    server.campaign.finish().unwrap();
    let (listener, _) = quic::Listener::bind(config.address).unwrap();
    let server = Server::open(Listener::Quic(listener), &loaded[0], &config, None).unwrap();
    let state = server.worlds.areas[&route.source].zone.state();
    let guest_actor = state.seats[1].actor;
    assert_eq!(
        state.session.quest_status_for(guest_actor, personal),
        Some(QuestStatus::Completed)
    );
    assert_eq!(
        state.session.quest_solution_for(guest_actor, personal),
        Some(personal_solution)
    );
    assert_eq!(
        state.session.state().actors[&guest_actor]
            .inventory
            .get(&personal_reward),
        Some(&1)
    );
    assert_eq!(
        state
            .session
            .quest_status_for(state.seats[0].actor, personal),
        Some(QuestStatus::Available)
    );
    assert_eq!(
        state
            .session
            .quest_status_for(state.seats[2].actor, personal),
        Some(QuestStatus::Available)
    );
    assert!(
        !state.session.state().actors[&state.seats[0].actor]
            .inventory
            .contains_key(&personal_reward)
    );
    assert!(
        !state.session.state().actors[&state.seats[2].actor]
            .inventory
            .contains_key(&personal_reward)
    );
    server.campaign.finish().unwrap();
}
