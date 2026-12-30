use super::*;
#[path = "village/comparison.rs"]
mod comparison;

fn person(key: &str) -> EntityId {
    EntityId::deterministic(format!("village/{key}"))
}

fn resident(doc: &mut GameplayDocument, name: &str, x: f32) {
    let mut actor = doc.actors[0].clone();
    actor.id = person(name);
    actor.role = ActorRole::Friendly;
    actor.name = name.into();
    actor.position.x = x;
    doc.actors.push(actor);
}

fn quest(doc: &mut GameplayDocument, ids: Ids) {
    let giver = person("smith");
    doc.actors
        .iter_mut()
        .find(|actor| actor.id == giver)
        .unwrap()
        .dialogue = Some(person("talk"));
    doc.quests.push(QuestDefinition {
        id: person("repair"),
        name: "Repair".into(),
        giver,
        required_item: ids.token,
        required_quantity: 1,
        reward_item: Some(ids.key),
        reward_quantity: 1,
    });
    let choice = |name: &str, effects| DialogueChoice {
        id: person(name),
        text: name.into(),
        condition: Condition::Always,
        effects,
        next: None,
    };
    doc.dialogues.push(DialogueDefinition {
        id: person("talk"),
        start: person("hello"),
        nodes: vec![DialogueNode {
            id: person("hello"),
            text: "Welcome.".into(),
            choices: vec![
                choice("leave", vec![]),
                choice(
                    "accept",
                    vec![DialogueEffect::AcceptQuest {
                        quest: person("repair"),
                    }],
                ),
                choice(
                    "finish",
                    vec![DialogueEffect::CompleteQuest {
                        quest: person("repair"),
                    }],
                ),
            ],
        }],
    });
}

fn job(produce: u16, need: u16, deliver: u16, customer: Option<EntityId>) -> VillageWork {
    VillageWork {
        occupation: "Craft".into(),
        hour: 10,
        initial: 4,
        quest_reserve: 2,
        produce,
        need,
        deliver,
        customer,
    }
}

fn settlement() -> (GameplayDocument, Ids) {
    let (mut doc, ids) = fixture();
    resident(&mut doc, "smith", 1.0);
    resident(&mut doc, "elder", 15.0);
    resident(&mut doc, "visitor", 2.0);
    resident(&mut doc, "keeper", 2.0);
    quest(&mut doc, ids);
    let common = Villager {
        taking: FactAccess::Shared,
        returning: FactAccess::Shared,
        remember_minutes: 60,
        ..Villager::default()
    };
    let village = VillageDefinition {
        version: 1,
        seed: 12,
        container: ids.chest,
        resource: ids.token,
        residents: BTreeMap::from([
            (
                person("smith"),
                Villager {
                    goal: VillageGoal::Guard,
                    work: Some(job(4, 1, 2, Some(person("elder")))),
                    ..common.clone()
                },
            ),
            (
                person("elder"),
                Villager {
                    goal: VillageGoal::Mediate,
                    hears_from: Some(person("smith")),
                    rumour_delay_minutes: 10,
                    work: Some(job(0, 3, 0, None)),
                    ..common.clone()
                },
            ),
            (
                person("visitor"),
                Villager {
                    taking: FactAccess::Forbidden,
                    returning: FactAccess::Forbidden,
                    ..common.clone()
                },
            ),
            (
                person("keeper"),
                Villager {
                    taking: FactAccess::Secret,
                    returning: FactAccess::Secret,
                    ..common
                },
            ),
        ]),
    };
    let simulation = SimulationDefinition {
        clock: SimulationClockDefinition {
            start_day: 1,
            start_minute: 0,
            milliseconds_per_minute: 1,
        },
        village: Some(village),
        ..SimulationDefinition::default()
    };
    let configured = doc.with_simulation_definition(Some(simulation)).unwrap();
    (configured, ids)
}

fn observe(
    game: &mut GameSession,
    ids: Ids,
    direction: TransferDirection,
    seen: bool,
) -> GameReceipt {
    let witnesses = ["smith", "elder", "visitor", "keeper"].map(|name| FactionWitnessObservation {
        observer: person(name),
        line_of_sight: seen,
    });
    game.execute_with_witnesses(
        &request(game, transfer(ids, 1, direction)),
        visible(),
        &witnesses,
    )
    .unwrap()
}

fn advance(game: &mut GameSession, minutes: u64) {
    let mut remaining = minutes;
    while remaining > 0 {
        let step = remaining.min(1_000);
        let frame = PhysicsFrame {
            source_hash: game.source_hash(),
            tick: game.state().tick + 1,
            simulation_step_ns: Some(step * 1_000_000),
            actors: game
                .state()
                .actors
                .iter()
                .map(|(actor, state)| ActorObservation {
                    actor: *actor,
                    position: state.position,
                })
                .collect(),
            objects: vec![],
            contacts: vec![],
            heat: vec![],
            danger: vec![],
        };
        game.advance_frame(&frame).unwrap();
        remaining -= step;
    }
}

fn reopen(game: &GameSession) -> GameSession {
    let bytes = game.save_bytes().unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["version"],
        10
    );
    GameSession::resume(game.document().clone(), game.source_hash(), &bytes, false).unwrap()
}

#[test]
fn village_direct_private_delayed_and_expired_facts_survive_reopening() {
    let (doc, ids) = settlement();
    let mut game = session(doc.clone());
    let receipt = observe(&mut game, ids, TransferDirection::Take, true);
    assert_eq!(receipt.village_witnesses.len(), 2);
    assert_eq!(
        game.villager_memory(person("smith"))[0].source,
        VillageSource::Direct
    );
    assert_eq!(
        game.villager_memory(person("smith"))[0].cause,
        receipt.request.command_id
    );
    assert!(game.villager_memory(person("keeper"))[0].secret);
    assert!(game.village_reply(person("keeper"), None).is_none());
    assert!(game.villager_memory(person("visitor")).is_empty());
    assert!(game.villager_memory(person("elder")).is_empty());
    assert!(
        game.dialogue_view(doc.player, person("smith"))
            .unwrap()
            .text
            .contains("Demandez")
    );
    advance(&mut game, 9);
    let mut game = reopen(&game);
    assert!(game.villager_memory(person("elder")).is_empty());
    advance(&mut game, 1);
    let first = game.villager_memory(person("elder"))[0];
    assert_eq!(
        first.source,
        VillageSource::Rumour {
            from: person("smith")
        }
    );
    assert_eq!(
        (first.occurred_ns, first.learned_ns, first.expires_ns),
        (0, 10_000_000, 70_000_000)
    );
    observe(&mut game, ids, TransferDirection::Put, true);
    assert_eq!(game.villager_memory(person("smith")).len(), 2);
    assert_eq!(game.villager_memory(person("elder")), [first]);
    let mut game = reopen(&game);
    advance(&mut game, 10);
    assert_eq!(game.villager_memory(person("elder")).len(), 2);
    assert_eq!(
        game.village_reply(person("elder"), None).unwrap().intent,
        VillageIntent::Reconcile
    );
    assert_eq!(contents(&game, ids.chest).items[&ids.token], 4);
    let bytes = game.save_bytes().unwrap();
    let altered = rewrite(&bytes, |state| {
        state.receipts[0].village_witnesses[0].position.x = 100.0;
    });
    assert!(GameSession::resume(doc, game.source_hash(), &altered, false).is_err());
    advance(&mut game, 40);
    assert_eq!(game.villager_memory(person("smith")).len(), 1);
    assert_eq!(game.villager_memory(person("elder")).len(), 2);
    advance(&mut game, 20);
    assert!(reopen(&game).villager_memory(person("elder")).is_empty());
    assert!(game.villager_memory(person("smith")).is_empty());
}

#[test]
fn village_unseen_transfers_create_no_knowledge_and_rumours_never_copy_secrets() {
    let (doc, ids) = settlement();
    let mut village = doc.village().unwrap().clone();
    village
        .residents
        .get_mut(&person("elder"))
        .unwrap()
        .hears_from = Some(person("keeper"));
    let mut game = session(doc.with_village(Some(village)).unwrap());
    assert!(
        observe(&mut game, ids, TransferDirection::Take, false)
            .village_witnesses
            .is_empty()
    );
    assert!(game.villager_memory(person("smith")).is_empty());
    observe(&mut game, ids, TransferDirection::Put, true);
    advance(&mut game, 15);
    assert!(game.villager_memory(person("elder")).is_empty());
    assert!(game.village_reply(person("elder"), None).is_none());
    for _ in 0..6 {
        observe(&mut game, ids, TransferDirection::Take, true);
        observe(&mut game, ids, TransferDirection::Put, true);
    }
    assert_eq!(
        reopen(&game).villager_memory(person("smith")).len(),
        MAX_VILLAGE_MEMORIES
    );
}

#[test]
fn village_three_days_account_for_all_units_and_preserve_quest_items() {
    let (doc, ids) = settlement();
    let mut uninterrupted = session(doc.clone());
    let mut paused = session(doc);
    assert_eq!(paused.village_day().unwrap().event, VillageEvent::Quiet);
    assert!(paused.village_notice().is_none());
    for day in 1..=3 {
        advance(&mut uninterrupted, 1440);
        advance(&mut paused, 630);
        paused = reopen(&paused);
        advance(&mut paused, 810);
        let report = paused.village_day().unwrap();
        assert_eq!(report, uninterrupted.village_day().unwrap());
        assert_eq!(report.closed_days, day);
        let smith = report.stocks[&person("smith")];
        let elder = report.stocks[&person("elder")];
        assert_eq!(smith.produced, 4 * day);
        assert_eq!(smith.delivered, elder.received);
        assert_eq!(smith.remaining, 4 + day);
        assert_eq!(elder.remaining, (4 - day).max(2));
        for record in [smith, elder] {
            assert_eq!(
                record.initial + record.produced + record.received,
                record.remaining + record.consumed + record.delivered
            );
            assert!(record.remaining >= record.reserved);
        }
        let expected = if day == 3 {
            VillageEvent::Shortage {
                resident: person("elder"),
            }
        } else {
            VillageEvent::Market {
                resident: person("smith"),
            }
        };
        assert_eq!(report.event, expected);
        let notice = paused.village_notice().unwrap();
        assert_eq!(uninterrupted.village_notice().as_ref(), Some(&notice));
        assert!(notice.starts_with(if day == 3 { "Pénurie" } else { "Marché" }));
    }
    assert_eq!(contents(&paused, ids.chest).items[&ids.token], 4);
    let talk = |choice| GameAction::ChooseDialogue {
        speaker: person("smith"),
        node: person("hello"),
        choice: person(choice),
    };
    execute(&mut paused, talk("accept"));
    execute(&mut paused, transfer(ids, 1, TransferDirection::Take));
    execute(&mut paused, talk("finish"));
    assert_eq!(
        paused.quest_status_for(paused.document().player, person("repair")),
        Some(QuestStatus::Completed)
    );
    let advice = paused.story_advice(person("repair")).unwrap();
    assert_eq!(advice.kind, StoryAdviceKind::DoNotReopen);
    let before = paused.save_bytes().unwrap();
    assert!(paused.review_story_advice(advice, true).is_some());
    assert!(paused.review_story_advice(advice, false).is_none());
    assert_eq!(reopen(&paused).save_bytes().unwrap(), before);
}

#[test]
fn village_shortage_quest_and_quiet_fallback_are_deterministic_without_provider() {
    let (doc, ids) = settlement();
    let mut continuous = session(doc.clone());
    let mut interrupted = session(doc.clone());
    let quests_before = continuous.state().quests.clone();
    advance(&mut continuous, 3 * 1440);
    advance(&mut interrupted, 2 * 1440 + 630);
    interrupted = reopen(&interrupted);
    advance(&mut interrupted, 810);
    let day = continuous.village_day().unwrap();
    assert_eq!(interrupted.village_day().unwrap(), day);
    assert_eq!(
        day.event,
        VillageEvent::Shortage {
            resident: person("elder")
        }
    );
    let stock = day.stocks[&person("elder")];
    assert_eq!(stock.remaining, stock.reserved);
    assert!(stock.unmet > 0);
    assert_eq!(continuous.state().quests, quests_before);
    assert_eq!(interrupted.state().quests, quests_before);
    let talk = |choice| GameAction::ChooseDialogue {
        speaker: person("smith"),
        node: person("hello"),
        choice: person(choice),
    };
    execute(&mut interrupted, talk("accept"));
    execute(&mut interrupted, transfer(ids, 1, TransferDirection::Take));
    execute(&mut interrupted, talk("finish"));
    assert_eq!(
        interrupted.quest_status_for(interrupted.document().player, person("repair")),
        Some(QuestStatus::Completed)
    );

    let mut village = doc.village().unwrap().clone();
    for resident in village.residents.values_mut() {
        resident.work = None;
    }
    let mut quiet = session(doc.with_village(Some(village)).unwrap());
    advance(&mut quiet, 3 * 1440);
    assert_eq!(quiet.village_day().unwrap().event, VillageEvent::Quiet);
    assert!(quiet.village_notice().is_none());
    assert_eq!(quiet.state().quests, quests_before);
    assert_eq!(reopen(&quiet).village_day(), quiet.village_day());
}

#[test]
fn village_discussion_cannot_create_facts_or_override_a_protected_line() {
    let (doc, ids) = settlement();
    let mut game = session(doc.clone());
    let resident = person("smith");
    let receipt = observe(&mut game, ids, TransferDirection::Take, true);
    let traditional = game.village_reply(resident, None).unwrap();
    let proposal = VillageProposal {
        resident,
        cause: receipt.request.command_id,
        sequence: game.state().sequence,
        latency_ms: 35,
        suggestion: VillageSuggestion::Intent(VillageIntent::Report),
    };
    let before = game.save_bytes().unwrap();
    let decide = |proposal| game.village_reply(resident, Some(proposal)).unwrap();
    let intent = decide(proposal);
    assert_eq!(intent.origin, ReplyOrigin::ApprovedIntent);
    let wording = decide(VillageProposal {
        suggestion: VillageSuggestion::Wording(&intent.text),
        ..proposal
    });
    assert_eq!(wording.origin, ReplyOrigin::ApprovedWording);
    assert_eq!(wording.text, intent.text);
    for invalid in [
        VillageProposal {
            latency_ms: VILLAGE_REPLY_TIMEOUT_MS + 1,
            ..proposal
        },
        VillageProposal {
            sequence: 0,
            ..proposal
        },
        VillageProposal {
            resident: person("visitor"),
            ..proposal
        },
        VillageProposal {
            suggestion: VillageSuggestion::Wording("The keeper gave me a key."),
            ..proposal
        },
        VillageProposal {
            suggestion: VillageSuggestion::Intent(VillageIntent::Reconcile),
            ..proposal
        },
    ] {
        let reply = decide(invalid);
        assert_eq!(reply.origin, ReplyOrigin::Fallback);
        assert_eq!(reply.text, traditional.text);
    }
    assert!(
        game.village_reply(person("visitor"), Some(proposal))
            .is_none()
    );
    assert_eq!(game.save_bytes().unwrap(), before);
    let mut village = doc.village().unwrap().clone();
    village.residents.get_mut(&resident).unwrap().protected_line = Some("Un outil manque.".into());
    let authored = doc.with_village(Some(village)).unwrap();
    let bytes = serde_json::to_vec(&authored).unwrap();
    let mut game = session(serde_json::from_slice(&bytes).unwrap());
    observe(&mut game, ids, TransferDirection::Take, true);
    let reply = reopen(&game)
        .village_reply(resident, Some(proposal))
        .unwrap();
    assert_eq!(reply.origin, ReplyOrigin::Protected);
    assert_eq!(reply.text, "Un outil manque.");
}

#[test]
fn village_choices_only_expose_authorized_current_fact_and_protected_text() {
    let (doc, ids) = settlement();
    let mut game = session(doc.clone());
    let resident = person("smith");
    assert!(game.village_choices(resident).is_empty());
    observe(&mut game, ids, TransferDirection::Take, true);
    let before = game.save_bytes().unwrap();
    let choices = game.village_choices(resident);
    assert!(!choices.is_empty());
    assert!(choices.len() <= 3);
    assert!(
        choices
            .iter()
            .all(|choice| choice.origin == ReplyOrigin::ApprovedIntent)
    );
    assert_eq!(game.save_bytes().unwrap(), before);
    assert!(game.village_choices(person("visitor")).is_empty());

    let mut village = doc.village().unwrap().clone();
    village.residents.get_mut(&resident).unwrap().protected_line = Some("Un outil manque.".into());
    let mut protected = session(doc.with_village(Some(village)).unwrap());
    observe(&mut protected, ids, TransferDirection::Take, true);
    let choices = protected.village_choices(resident);
    assert!(choices.is_empty());
    assert_eq!(
        protected.village_reply(resident, None).unwrap().text,
        "Un outil manque."
    );
}

#[test]
fn village_an_ignored_quest_invites_advice_but_never_forces_progress() {
    let (doc, ids) = settlement();
    let mut game = session(doc);
    let quest = person("repair");
    let talk = |choice| GameAction::ChooseDialogue {
        speaker: person("smith"),
        node: person("hello"),
        choice: person(choice),
    };
    observe(&mut game, ids, TransferDirection::Take, false);
    observe(&mut game, ids, TransferDirection::Put, false);
    execute(&mut game, talk("leave"));
    let hint = game.story_advice(quest).unwrap();
    assert_eq!(hint.kind, StoryAdviceKind::OptionalHint);
    let before = game.save_bytes().unwrap();
    assert!(game.review_story_advice(hint, true).is_some());
    assert!(reopen(&game).review_story_advice(hint, false).is_none());
    assert_eq!(game.save_bytes().unwrap(), before);
    execute(&mut game, talk("leave"));
    assert!(game.review_story_advice(hint, true).is_none());
    assert_eq!(
        game.story_advice(quest).unwrap().kind,
        StoryAdviceKind::RepeatedExchange
    );
    assert_eq!(
        game.quest_status_for(game.document().player, quest),
        Some(QuestStatus::Available)
    );
}

#[test]
fn village_invalid_rules_are_rejected_without_changing_old_content() {
    let (doc, _) = settlement();
    let mut bad = doc.village().unwrap().clone();
    let smith = person("smith");
    bad.residents.get_mut(&smith).unwrap().remember_minutes = 0;
    assert!(doc.with_village(Some(bad)).is_err());
    let mut bad = doc.village().unwrap().clone();
    bad.residents
        .get_mut(&smith)
        .unwrap()
        .work
        .as_mut()
        .unwrap()
        .deliver = 5;
    assert!(doc.with_village(Some(bad)).is_err());
    let mut bad = doc.village().unwrap().clone();
    bad.residents.get_mut(&smith).unwrap().hears_from = Some(smith);
    assert!(doc.with_village(Some(bad)).is_err());
    let old = fixture().0;
    let bytes = serde_json::to_vec(&old).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("village"));
    let upgraded = old.with_village(doc.village().cloned());
    assert!(
        upgraded.is_err(),
        "ordinary projects have no such residents"
    );
    assert_eq!(serde_json::to_vec(&old).unwrap(), bytes);
}

#[test]
fn village_forgets_an_undelivered_rumour_when_its_source_fills_all_eight_slots() {
    let (doc, ids) = settlement();
    let mut village = doc.village().unwrap().clone();
    village
        .residents
        .get_mut(&person("smith"))
        .unwrap()
        .returning = FactAccess::Secret;
    let mut game = session(doc.with_village(Some(village)).unwrap());
    let first = observe(&mut game, ids, TransferDirection::Take, true);
    for _ in 0..4 {
        observe(&mut game, ids, TransferDirection::Put, true);
        observe(&mut game, ids, TransferDirection::Take, true);
    }
    let smith = game.villager_memory(person("smith"));
    assert_eq!(smith.len(), MAX_VILLAGE_MEMORIES);
    assert!(!smith.iter().any(|m| m.cause == first.request.command_id));
    let mut reopened = reopen(&game);
    advance(&mut game, 10);
    advance(&mut reopened, 10);
    let known = game.villager_memory(person("elder"));
    assert_eq!(known.len(), 4);
    assert_eq!(reopened.villager_memory(person("elder")), known);
    assert!(known.iter().all(|m| m.cause != first.request.command_id
        && !m.secret
        && m.direction == TransferDirection::Take));
    // Removing the original after delivery does not retroactively revoke a heard fact.
    observe(&mut game, ids, TransferDirection::Put, true);
    observe(&mut game, ids, TransferDirection::Take, true);
    assert_eq!(game.villager_memory(person("elder")), known);
}

#[test]
fn village_author_trial_respects_distance_secrets_and_quest_outcomes_and_never_touches_the_source()
{
    let (doc, ids) = settlement();
    let before = serde_json::to_vec(&doc).unwrap();
    let witness = person("smith");
    let quest = person("repair");
    let shown = doc.rehearse_village(witness, true).unwrap();
    assert_eq!(shown.villager_memory(witness).len(), 3);
    assert_eq!(
        shown.village_reply(witness, None).unwrap().intent,
        VillageIntent::Warn
    );
    let hint = shown.story_advice(quest).unwrap();
    let saved = shown.save_bytes().unwrap();
    assert!(shown.review_story_advice(hint, true).is_some());
    assert!(reopen(&shown).review_story_advice(hint, false).is_none());
    assert_eq!(shown.save_bytes().unwrap(), saved);
    for (name, visible, count) in [
        ("smith", false, 0),
        ("visitor", true, 0),
        ("elder", true, 0),
        ("keeper", true, 3),
    ] {
        let actor = person(name);
        let simulation = doc.rehearse_village(actor, visible).unwrap();
        assert_eq!(simulation.villager_memory(actor).len(), count);
        assert!(simulation.village_reply(actor, None).is_none());
        assert_eq!(simulation.state().quests, shown.state().quests);
    }
    assert!(doc.rehearse_village(doc.player, true).is_err());
    let mut locked = doc.container_definition(ids.chest).unwrap().clone();
    locked.key = Some(ids.key);
    let other = doc.with_container_definition(ids.chest, locked).unwrap();
    assert!(other.rehearse_village(witness, true).is_err());
    assert_eq!(serde_json::to_vec(&doc).unwrap(), before);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn village_solo_slot_reopens_the_written_version_with_a_pinned_resume() {
    use forge_gameplay::{
        linked_solo::is_linked_slot,
        native_storage::{GameStorage, StartIntent},
    };

    let (doc, ids) = settlement();
    let mut game = session(doc.clone());
    observe(&mut game, ids, TransferDirection::Take, true);
    let bytes = game.save_bytes().unwrap();
    let hash = forge_core::bytes_sha256(&bytes);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["version"],
        10
    );
    let root = std::env::temp_dir().join(format!("forge-village-slot-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut slot = GameStorage::open(&root, &doc).unwrap();
    slot.save(&bytes).unwrap();
    slot.request_pinned_resume(&doc, game.source_hash(), false, hash)
        .unwrap();
    drop(slot);

    assert_eq!(
        is_linked_slot(&root, doc.module_id, doc.area_id),
        Ok(Some(false))
    );
    let mut slot = GameStorage::open_existing(&root, &doc).unwrap().unwrap();
    let (saved, compatible) = slot
        .requested_resume_with_intent(&doc, StartIntent::Resume(hash))
        .unwrap();
    assert!(!compatible);
    assert_eq!(saved.as_ref(), Some(&bytes));
    let resumed =
        GameSession::resume(doc, game.source_hash(), &saved.unwrap(), compatible).unwrap();
    assert_eq!(resumed.state(), game.state());
    assert_eq!(resumed.save_bytes().unwrap(), bytes);
    slot.consume_resume_request().unwrap();
    drop(slot);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn village_protected_reaction_and_secret_survive_new_proposals_and_resume() {
    let (doc, ids) = settlement();
    let smith = person("smith");
    let keeper = person("keeper");
    let line = "La cloche a sonné au retrait.";
    let mut village = doc.village().unwrap().clone();
    village.residents.get_mut(&smith).unwrap().protected_line = Some(line.into());
    let configured = doc.with_village(Some(village)).unwrap();
    let mut original = session(configured);
    let cause = observe(&mut original, ids, TransferDirection::Take, true)
        .request
        .command_id;
    for game in [&original, &reopen(&original)] {
        let before = game.save_bytes().unwrap();
        let reply = game.village_reply(smith, None).unwrap();
        assert_eq!(reply.origin, ReplyOrigin::Protected);
        assert_eq!(reply.text, line);
        assert_eq!(reply.cause, cause);
        assert!(game.villager_memory(keeper)[0].secret);
        for actor in [smith, keeper] {
            assert!(game.village_choices(actor).is_empty());
            for suggestion in [
                VillageSuggestion::Wording("Tout le monde a vu le retrait."),
                VillageSuggestion::Intent(VillageIntent::Report),
            ] {
                let proposal = VillageProposal {
                    resident: actor,
                    cause,
                    sequence: game.state().sequence,
                    latency_ms: 0,
                    suggestion,
                };
                let result = game.village_reply(actor, Some(proposal));
                if actor == smith {
                    assert_eq!(result.as_ref(), Some(&reply));
                } else {
                    assert!(result.is_none());
                }
            }
        }
        assert_eq!(game.save_bytes().unwrap(), before);
    }
}
