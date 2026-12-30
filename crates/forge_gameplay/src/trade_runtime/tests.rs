use super::*;
use crate::{
    ActionObservation, ActorDefinition, ActorRole, GAMEPLAY_SCHEMA, GAMEPLAY_VERSION,
    ItemDefinition, ObjectDefinition, ObjectKind, ObjectPhysics, RulesProfile,
};
use forge_core::{AreaId, CommandId, EntityId, ModuleId, Vec3};
use std::collections::BTreeMap;

struct Ids {
    sender: EntityId,
    recipient: EntityId,
    token: EntityId,
    coin: EntityId,
    filler: EntityId,
    token_pickup: EntityId,
    coin_pickup: EntityId,
}

fn fixture() -> (GameplayDocument, Ids) {
    let ids = Ids {
        sender: EntityId::deterministic("trade-tests/sender"),
        recipient: EntityId::deterministic("trade-tests/recipient"),
        token: EntityId::deterministic("trade-tests/token"),
        coin: EntityId::deterministic("trade-tests/coin"),
        filler: EntityId::deterministic("trade-tests/filler"),
        token_pickup: EntityId::deterministic("trade-tests/token-pickup"),
        coin_pickup: EntityId::deterministic("trade-tests/coin-pickup"),
    };
    let document = GameplayDocument {
        schema: GAMEPLAY_SCHEMA.into(),
        version: GAMEPLAY_VERSION,
        module_id: ModuleId::deterministic("trade-tests/module"),
        area_id: AreaId::deterministic("trade-tests/area"),
        profile: RulesProfile {
            id: "forge.trade-tests".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 10,
            attack_stamina_cost: 1,
            max_stamina: 100,
            max_action_receipts: 128,
            max_events_per_tick: 64,
            environment: None,
        },
        creator: None,
        narrative: None,
        factions: None,
        simulation: None,
        scripting: None,
        cinematics: None,
        audio: None,
        player: ids.sender,
        actors: vec![ActorDefinition {
            id: ids.sender,
            name: "Sender".into(),
            role: ActorRole::Player,
            position: Vec3::ZERO,
            max_vitality: 100,
            protection: 0,
            inventory_capacity: 6,
            dialogue: None,
            patrol: vec![],
            flees_danger: false,
        }],
        items: vec![
            ItemDefinition {
                rules: None,
                id: ids.token,
                name: "Token".into(),
                max_stack: 10,
            },
            ItemDefinition {
                rules: None,
                id: ids.coin,
                name: "Coin".into(),
                max_stack: 100,
            },
            ItemDefinition {
                rules: None,
                id: ids.filler,
                name: "Filler".into(),
                max_stack: 10,
            },
        ],
        objects: vec![
            ObjectDefinition {
                id: ids.token_pickup,
                name: "Token pickup".into(),
                position: Vec3::new(0.5, 0.0, 0.0),
                kind: ObjectKind::Pickup {
                    item: ids.token,
                    quantity: 3,
                },
                physics: ObjectPhysics::default(),
            },
            ObjectDefinition {
                id: ids.coin_pickup,
                name: "Coin pickup".into(),
                position: Vec3::new(0.6, 0.0, 0.0),
                kind: ObjectKind::Pickup {
                    item: ids.coin,
                    quantity: 5,
                },
                physics: ObjectPhysics::default(),
            },
        ],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    };
    (document, ids)
}

fn session() -> (GameSession, Ids) {
    let (document, ids) = fixture();
    let hash = forge_core::canonical_json_sha256(&document).unwrap();
    let game = GameSession::new_cooperative_party(
        document,
        hash,
        &[(ids.recipient, Vec3::new(1.0, 0.0, 0.0))],
    )
    .unwrap();
    (game, ids)
}

fn visible() -> ActionObservation {
    ActionObservation {
        line_of_sight: true,
        ..ActionObservation::default()
    }
}

fn next_request(game: &GameSession, actor: EntityId, action: GameAction) -> GameRequest {
    GameRequest {
        command_id: CommandId::deterministic(format!(
            "trade-tests/{}/{}",
            game.state().sequence,
            actor
        )),
        expected_sequence: game.state().sequence,
        actor,
        action,
    }
}

fn execute(game: &mut GameSession, actor: EntityId, action: GameAction) -> GameReceipt {
    let request = next_request(game, actor, action);
    game.execute(&request, visible()).unwrap()
}

fn stock(game: &mut GameSession, actor: EntityId, item: EntityId, quantity: u32) {
    game.state
        .actors
        .get_mut(&actor)
        .unwrap()
        .inventory
        .insert(item, quantity);
}

fn inventory(game: &GameSession, actor: EntityId, item: EntityId) -> u32 {
    game.state()
        .actors
        .get(&actor)
        .unwrap()
        .inventory
        .get(&item)
        .copied()
        .unwrap_or(0)
}

fn offer_from(receipt: &GameReceipt) -> TradeOffer {
    let [GameplayEvent::TradeProposed { offer }] = receipt.events.as_slice() else {
        panic!("expected one trade proposal");
    };
    offer.clone()
}

#[test]
fn proposal_is_consensual_and_leaves_inventories_untouched() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    stock(&mut game, ids.recipient, ids.coin, 5);
    let before = game.state().clone();
    let request = next_request(
        &game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let receipt = game.execute(&request, visible()).unwrap();
    assert_eq!(
        game.state().actors[&ids.sender].inventory,
        before.actors[&ids.sender].inventory
    );
    assert_eq!(
        game.state().actors[&ids.recipient].inventory,
        before.actors[&ids.recipient].inventory
    );
    let offer = offer_from(&receipt);
    assert_eq!(offer.id, request.command_id);
    assert_eq!(
        game.trade_offer(offer.id).unwrap(),
        Some(TradeOfferView {
            offer: offer.clone(),
            status: TradeStatus::Open,
        })
    );
    let after = game.state().clone();
    assert_eq!(game.execute(&request, visible()).unwrap(), receipt);
    assert_eq!(game.state(), &after);
    let intruder = next_request(
        &game,
        ids.sender,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(game.execute(&intruder, visible()).is_err());
    assert_eq!(game.state(), &after);
}

#[test]
fn acceptance_settles_both_stacks_once() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    stock(&mut game, ids.recipient, ids.coin, 5);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    let acceptance = execute(
        &mut game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(matches!(
        &acceptance.events[..],
        [GameplayEvent::TradeAccepted { offer: accepted }] if accepted == &offer
    ));
    assert_eq!(inventory(&game, ids.sender, ids.token), 1);
    assert_eq!(inventory(&game, ids.sender, ids.coin), 3);
    assert_eq!(inventory(&game, ids.recipient, ids.token), 2);
    assert_eq!(inventory(&game, ids.recipient, ids.coin), 2);
    assert_eq!(
        inventory(&game, ids.sender, ids.token) + inventory(&game, ids.recipient, ids.token),
        3
    );
    let after = game.state().clone();
    let retry = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(game.execute(&retry, visible()).is_err());
    assert_eq!(game.state(), &after);
    game.validate_trade_journal().unwrap();
    assert_eq!(
        game.trade_offers().unwrap()[0].status,
        TradeStatus::Accepted {
            acceptance: acceptance.request.command_id,
        }
    );
}

#[test]
fn only_the_sender_cancels_and_cancelled_offers_cannot_settle() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    stock(&mut game, ids.recipient, ids.coin, 5);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    let before = game.state().clone();
    let recipient_cancel = next_request(
        &game,
        ids.recipient,
        GameAction::CancelTrade { offer: offer.id },
    );
    assert!(game.execute(&recipient_cancel, visible()).is_err());
    assert_eq!(game.state(), &before);
    let cancellation = execute(
        &mut game,
        ids.sender,
        GameAction::CancelTrade { offer: offer.id },
    );
    assert!(matches!(
        &cancellation.events[..],
        [GameplayEvent::TradeCancelled { .. }]
    ));
    assert_eq!(
        game.trade_offers().unwrap()[0].status,
        TradeStatus::Cancelled {
            cancellation: cancellation.request.command_id,
        }
    );
    let before_accept = game.state().clone();
    let late = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(game.execute(&late, visible()).is_err());
    assert_eq!(game.state(), &before_accept);
    assert_eq!(inventory(&game, ids.sender, ids.token), 3);
}

#[test]
fn missing_payment_or_capacity_is_refused_without_moving_items() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    let before = game.state().clone();
    let accept = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(game.execute(&accept, visible()).is_err());
    assert_eq!(game.state(), &before);
    assert_eq!(inventory(&game, ids.recipient, ids.token), 0);

    let capacity_offer = TradeOffer {
        id: CommandId::deterministic("trade-tests/capacity"),
        sender: ids.sender,
        recipient: ids.recipient,
        offered: TradeStack::new(ids.token, 2),
        requested: Some(TradeStack::new(ids.coin, 1)),
    };
    let sender = BTreeMap::from([(ids.token, 2)]);
    let recipient = BTreeMap::from([(ids.coin, 1), (ids.filler, 5)]);
    assert!(settled_inventories(&game.document, &capacity_offer, &sender, &recipient).is_err());
    assert_eq!(sender[&ids.token], 2);
    assert_eq!(recipient[&ids.filler], 5);
}

#[test]
fn gifts_and_stale_offers_follow_current_presence() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: None,
        },
    );
    let offer = offer_from(&proposal);
    execute(
        &mut game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert_eq!(inventory(&game, ids.recipient, ids.token), 2);
    assert_eq!(inventory(&game, ids.sender, ids.token), 1);

    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 1);
    let before = game.state().clone();
    let too_large = next_request(
        &game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: None,
        },
    );
    assert!(game.execute(&too_large, visible()).is_err());
    assert_eq!(game.state(), &before);

    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 2);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: None,
        },
    );
    let offer = offer_from(&proposal);
    game.state
        .actors
        .get_mut(&ids.sender)
        .unwrap()
        .inventory
        .remove(&ids.token);
    let before = game.state().clone();
    let accept = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(game.execute(&accept, visible()).is_err());
    assert_eq!(game.state(), &before);
}

#[test]
fn acceptance_requires_range_and_execute_still_requires_line_of_sight() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    stock(&mut game, ids.recipient, ids.coin, 5);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    game.observe_position(ids.recipient, Vec3::new(20.0, 0.0, 0.0))
        .unwrap();
    let before = game.state().clone();
    let accept = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    assert!(game.execute(&accept, visible()).is_err());
    assert_eq!(game.state(), &before);
    let hidden_cancel = next_request(
        &game,
        ids.sender,
        GameAction::CancelTrade { offer: offer.id },
    );
    assert!(
        game.execute(&hidden_cancel, ActionObservation::default())
            .is_err()
    );
    assert_eq!(game.state(), &before);
}

#[test]
fn cooperative_save_replays_trade_stacks_and_status() {
    let (mut game, ids) = session();
    execute(
        &mut game,
        ids.sender,
        GameAction::Pickup {
            object: ids.token_pickup,
        },
    );
    execute(
        &mut game,
        ids.recipient,
        GameAction::Pickup {
            object: ids.coin_pickup,
        },
    );
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    let acceptance = execute(
        &mut game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    let bytes = game.save_cooperative_bytes().unwrap();
    let template = game.clone();
    let resumed = template.resume_cooperative(&bytes).unwrap();
    assert_eq!(inventory(&resumed, ids.sender, ids.token), 1);
    assert_eq!(inventory(&resumed, ids.sender, ids.coin), 3);
    assert_eq!(inventory(&resumed, ids.recipient, ids.token), 2);
    assert_eq!(inventory(&resumed, ids.recipient, ids.coin), 2);
    assert_eq!(
        resumed.trade_offers().unwrap()[0].status,
        TradeStatus::Accepted {
            acceptance: acceptance.request.command_id,
        }
    );
}

#[test]
fn replay_rejects_duplicate_or_mismatched_trade_events() {
    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    stock(&mut game, ids.recipient, ids.coin, 5);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    execute(
        &mut game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    game.validate_trade_journal().unwrap();

    let mut duplicate = game.state().receipts.last().unwrap().clone();
    duplicate.request.command_id = CommandId::deterministic("trade-tests/duplicate-acceptance");
    duplicate.sequence += 1;
    game.state.receipts.push(duplicate);
    assert!(game.validate_trade_journal().is_err());

    let (mut game, ids) = session();
    stock(&mut game, ids.sender, ids.token, 3);
    stock(&mut game, ids.recipient, ids.coin, 5);
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 3)),
        },
    );
    let offer = offer_from(&proposal);
    execute(
        &mut game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    let index = game.state.receipts.len() - 1;
    let GameplayEvent::TradeAccepted { offer } = &mut game.state.receipts[index].events[0] else {
        panic!("expected a trade acceptance");
    };
    offer.offered.quantity += 1;
    assert!(game.validate_trade_journal().is_err());
}

fn module_trade_fixture(strict: bool) -> (GameplayDocument, Ids) {
    let (mut document, ids) = fixture();
    document.module_id = ModuleId::deterministic(if strict {
        "trade-tests/module-strict"
    } else {
        "trade-tests/module-open"
    });
    document.area_id = AreaId::deterministic(if strict {
        "trade-tests/area-strict"
    } else {
        "trade-tests/area-open"
    });
    document.profile.id = if strict { "trade.strict" } else { "trade.open" }.into();
    document.profile.interaction_range_m = if strict { 1.5 } else { 3.0 };
    document.actors[0].inventory_capacity = if strict { 3 } else { 6 };
    document
        .items
        .iter_mut()
        .find(|item| item.id == ids.token)
        .unwrap()
        .max_stack = if strict { 3 } else { 10 };
    document
        .objects
        .iter_mut()
        .find(|object| object.id == ids.coin_pickup)
        .unwrap()
        .kind = ObjectKind::Pickup {
        item: ids.coin,
        quantity: 3,
    };
    (document, ids)
}

fn run_profile(strict: bool) -> (forge_core::ContentHash, bool, u32, u32) {
    let (document, ids) = module_trade_fixture(strict);
    let hash = forge_core::canonical_json_sha256(&document).unwrap();
    let mut game = GameSession::new_cooperative_party(
        document,
        hash,
        &[(ids.recipient, Vec3::new(1.0, 0.0, 0.0))],
    )
    .unwrap();
    execute(
        &mut game,
        ids.sender,
        GameAction::Pickup {
            object: ids.token_pickup,
        },
    );
    execute(
        &mut game,
        ids.recipient,
        GameAction::Pickup {
            object: ids.coin_pickup,
        },
    );
    let proposal = execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 1)),
        },
    );
    let offer = offer_from(&proposal);
    let before = game.state().clone();
    let acceptance = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    let result = game.execute(&acceptance, visible());
    if strict {
        assert!(result.is_err());
        assert_eq!(game.state(), &before);
        let smaller = execute(
            &mut game,
            ids.sender,
            GameAction::ProposeTrade {
                recipient: ids.recipient,
                offered: TradeStack::new(ids.token, 1),
                requested: Some(TradeStack::new(ids.coin, 1)),
            },
        );
        let smaller_offer = offer_from(&smaller);
        execute(
            &mut game,
            ids.recipient,
            GameAction::AcceptTrade {
                offer: smaller_offer.id,
            },
        );
        let too_large = next_request(
            &game,
            ids.sender,
            GameAction::ProposeTrade {
                recipient: ids.recipient,
                offered: TradeStack::new(ids.token, 3),
                requested: None,
            },
        );
        let before_refusal = game.state().clone();
        assert!(game.execute(&too_large, visible()).is_err());
        assert_eq!(game.state(), &before_refusal);
    } else {
        assert!(matches!(
            result.unwrap().events.as_slice(),
            [GameplayEvent::TradeAccepted { .. }]
        ));
    }
    game.validate_trade_journal().unwrap();
    let bytes = game.save_cooperative_bytes().unwrap();
    let resumed = game.clone().resume_cooperative(&bytes).unwrap();
    assert_eq!(resumed.state(), game.state());
    assert_eq!(inventory(&resumed, ids.sender, ids.coin), 1);
    assert_eq!(inventory(&resumed, ids.recipient, ids.coin), 2);
    (
        hash,
        !strict,
        inventory(&resumed, ids.sender, ids.token),
        inventory(&resumed, ids.recipient, ids.token),
    )
}

#[test]
fn separate_module_profiles_govern_trade_capacity_without_leaking_state() {
    let a = run_profile(false);
    let b = run_profile(true);
    let a_again = run_profile(false);
    assert_ne!(a.0, b.0);
    assert_eq!((a.1, a.2, a.3), (true, 1, 2));
    assert_eq!((b.1, b.2, b.3), (false, 2, 1));
    assert_eq!(a, a_again);
}

#[test]
fn module_prices_apply_in_both_directions_and_survive_reopening() {
    fn run(price: u32) -> (forge_core::ContentHash, u32, u32) {
        let (mut document, ids) = fixture();
        document.module_id = ModuleId::deterministic(format!("economy/{price}"));
        let mut token = document.item(ids.token).unwrap().clone();
        token.rules = Some(crate::ItemRules {
            version: 1,
            equipment: None,
            unit_price: Some(TradeStack::new(ids.coin, price)),
        });
        document = document.with_item_definition(token.clone()).unwrap();
        assert!(document.without_item_definition(ids.coin).is_err());
        let hash = forge_core::canonical_json_sha256(&document).unwrap();
        let mut game = GameSession::new_cooperative_party(
            document,
            hash,
            &[(ids.recipient, Vec3::new(1.0, 0.0, 0.0))],
        )
        .unwrap();
        execute(
            &mut game,
            ids.sender,
            GameAction::Pickup {
                object: ids.token_pickup,
            },
        );
        execute(
            &mut game,
            ids.recipient,
            GameAction::Pickup {
                object: ids.coin_pickup,
            },
        );
        let single = TradeStack::new(ids.token, 1);
        let wrong = TradeStack::new(ids.coin, if price == 1 { 2 } else { 1 });
        let before = game.state().clone();
        for (offered, requested) in [(single, None), (single, Some(wrong)), (wrong, Some(single))] {
            let req = next_request(
                &game,
                ids.sender,
                GameAction::ProposeTrade {
                    recipient: ids.recipient,
                    offered,
                    requested,
                },
            );
            assert!(game.execute(&req, visible()).is_err());
            assert_eq!(game.state(), &before);
        }
        let proposal = execute(
            &mut game,
            ids.sender,
            GameAction::ProposeTrade {
                recipient: ids.recipient,
                offered: TradeStack::new(ids.token, 2),
                requested: Some(TradeStack::new(ids.coin, 2 * price)),
            },
        );
        let offer = offer_from(&proposal);
        execute(
            &mut game,
            ids.recipient,
            GameAction::AcceptTrade { offer: offer.id },
        );
        let bytes = game.save_cooperative_bytes().unwrap();
        let resumed = game.clone().resume_cooperative(&bytes).unwrap();
        assert_eq!(resumed.state(), game.state());
        assert_eq!(inventory(&resumed, ids.sender, ids.token), 1);
        assert_eq!(inventory(&resumed, ids.recipient, ids.token), 2);
        (
            hash,
            inventory(&resumed, ids.sender, ids.coin),
            inventory(&resumed, ids.recipient, ids.coin),
        )
    }
    let a = run(1);
    let b = run(2);
    assert_ne!(a.0, b.0);
    assert_eq!((a.1, a.2), (2, 3));
    assert_eq!((b.1, b.2), (4, 1));
    assert_eq!(run(1), a);
}

fn pending_capacity_profile(capacity: u32) -> (GameSession, Ids, TradeOffer) {
    let (mut document, ids) = fixture();
    document.module_id =
        ModuleId::deterministic(format!("trade-tests/pending-capacity/{capacity}"));
    document.area_id = AreaId::deterministic(format!("trade-tests/pending-area/{capacity}"));
    document.actors[0].inventory_capacity = capacity;
    let filler_pickup = EntityId::deterministic("trade-tests/pending-filler");
    document.objects.push(ObjectDefinition {
        id: filler_pickup,
        name: "Filler pickup".into(),
        position: Vec3::new(1.0, 0.0, 0.0),
        kind: ObjectKind::Pickup {
            item: ids.filler,
            quantity: 1,
        },
        physics: ObjectPhysics::default(),
    });
    let hash = forge_core::canonical_json_sha256(&document).unwrap();
    let mut game = GameSession::new_cooperative_party(
        document,
        hash,
        &[(ids.recipient, Vec3::new(1.0, 0.0, 0.0))],
    )
    .unwrap();
    execute(
        &mut game,
        ids.sender,
        GameAction::Pickup {
            object: ids.token_pickup,
        },
    );
    execute(
        &mut game,
        ids.recipient,
        GameAction::Pickup {
            object: ids.coin_pickup,
        },
    );
    let offer = offer_from(&execute(
        &mut game,
        ids.sender,
        GameAction::ProposeTrade {
            recipient: ids.recipient,
            offered: TradeStack::new(ids.token, 2),
            requested: Some(TradeStack::new(ids.coin, 1)),
        },
    ));
    assert_eq!(
        game.trade_offer(offer.id).unwrap().unwrap().status,
        TradeStatus::Open
    );
    // The pending buyer fills their bag with a real, journalled pickup.
    execute(
        &mut game,
        ids.recipient,
        GameAction::Pickup {
            object: filler_pickup,
        },
    );
    let bytes = game.save_cooperative_bytes().unwrap();
    let resumed = game.clone().resume_cooperative(&bytes).unwrap();
    assert_eq!(resumed.state(), game.state());
    assert_eq!(
        resumed.trade_offer(offer.id).unwrap().unwrap().status,
        TradeStatus::Open
    );
    (resumed, ids, offer)
}

fn run_pending_capacity_profile(capacity: u32) -> (bool, u32, u32, u32, u32) {
    let (mut game, ids, offer) = pending_capacity_profile(capacity);
    let before = game.state().clone();
    let request = next_request(
        &game,
        ids.recipient,
        GameAction::AcceptTrade { offer: offer.id },
    );
    let accepted = game.execute(&request, visible()).is_ok();
    if capacity == 6 {
        assert!(!accepted);
        assert_eq!(game.state(), &before);
        assert_eq!(
            game.trade_offer(offer.id).unwrap().unwrap().status,
            TradeStatus::Open
        );
        // Transfer one filler through the normal trade protocol; the initial offer remains pending.
        let gift = offer_from(&execute(
            &mut game,
            ids.recipient,
            GameAction::ProposeTrade {
                recipient: ids.sender,
                offered: TradeStack::new(ids.filler, 1),
                requested: None,
            },
        ));
        execute(
            &mut game,
            ids.sender,
            GameAction::AcceptTrade { offer: gift.id },
        );
        assert_eq!(
            game.trade_offer(offer.id).unwrap().unwrap().status,
            TradeStatus::Open
        );
        execute(
            &mut game,
            ids.recipient,
            GameAction::AcceptTrade { offer: offer.id },
        );
    } else {
        assert!(accepted);
    }
    game.validate_trade_journal().unwrap();
    let saved = game.save_cooperative_bytes().unwrap();
    let resumed = game.clone().resume_cooperative(&saved).unwrap();
    assert_eq!(resumed.state(), game.state());
    assert!(matches!(
        resumed.trade_offer(offer.id).unwrap().unwrap().status,
        TradeStatus::Accepted { .. }
    ));
    (
        accepted,
        inventory(&resumed, ids.sender, ids.token),
        inventory(&resumed, ids.sender, ids.coin),
        inventory(&resumed, ids.recipient, ids.token),
        inventory(&resumed, ids.recipient, ids.coin),
    )
}

#[test]
fn pending_offer_rechecks_module_capacity_after_buyer_fills_inventory_and_resume() {
    let first = run_pending_capacity_profile(7);
    let strict = run_pending_capacity_profile(6);
    assert_eq!(first, (true, 1, 1, 2, 4));
    assert_eq!(strict, (false, 1, 1, 2, 4));
    assert_eq!(run_pending_capacity_profile(7), first);
}
