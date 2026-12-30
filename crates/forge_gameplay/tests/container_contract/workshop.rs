use super::*;

fn shop(document: &mut GameplayDocument, ids: Ids) -> ShopDefinition {
    let vendor = EntityId::deterministic("workshop/vendor");
    let mut actor = document.actors[0].clone();
    actor.id = vendor;
    actor.name = "Marchand".into();
    actor.role = ActorRole::Friendly;
    document.actors.push(actor);
    ShopDefinition {
        version: 1,
        vendor,
        capacity_units: 20,
        initial_stock: BTreeMap::from([(ids.token, 4), (ids.other, 4)]),
        offers: vec![ShopOffer {
            item: ids.token,
            currency: ids.other,
            unit_price: 2,
            buyback_price: Some(1),
        }],
    }
}

fn recipe(ids: Ids) -> WorkshopRecipe {
    WorkshopRecipe {
        id: EntityId::deterministic("workshop/recipe"),
        name: "Réparation".into(),
        kind: RecipeKind::Repair,
        station: ids.chest,
        tools: vec![ids.key],
        ingredients: vec![TradeStack::new(ids.other, 2)],
        result: TradeStack::new(ids.token, 2),
        quality_result: Some(QualityResult {
            minimum_skill: 8,
            result: TradeStack::new(ids.token, 3),
        }),
        duration_ns: 100,
        difficulty: 4,
        skill: None,
        discoveries: vec![EntityId::deterministic("workshop/discovery")],
    }
}

#[test]
fn shop_stale_quote_and_capacity_refuse_without_debit_then_repurchase_is_atomic() {
    let (mut document, ids) = fixture();
    let shop = shop(&mut document, ids);
    let mut stock = ShopState {
        revision: 0,
        stock: shop.initial_stock.clone(),
    };
    let mut bag = BTreeMap::from([(ids.other, 5)]);
    let quote = shop.quote(&document, &stock, ids.token, 2).unwrap();
    let before = (stock.clone(), bag.clone());
    assert!(
        shop.purchase(&document, &mut stock, &mut bag, 1, &quote)
            .is_err()
    );
    assert_eq!((stock.clone(), bag.clone()), before);
    shop.purchase(&document, &mut stock, &mut bag, 6, &quote)
        .unwrap();
    assert_eq!(bag[&ids.token], 2);
    assert_eq!(bag[&ids.other], 1);
    let after_buy = (stock.clone(), bag.clone());
    assert!(
        shop.purchase(&document, &mut stock, &mut bag, 6, &quote)
            .is_err()
    );
    assert_eq!((stock.clone(), bag.clone()), after_buy);
    let sale = shop.sale_quote(&document, &stock, ids.token, 1).unwrap();
    shop.purchase(&document, &mut stock, &mut bag, 6, &sale)
        .unwrap();
    assert_eq!(bag[&ids.token], 1);
    assert_eq!(bag[&ids.other], 2);
    assert_eq!(stock.revision, 2);
}

#[test]
fn workshop_reservation_survives_roundtrip_cancel_and_quality_finish_once() {
    let (document, ids) = fixture();
    let recipe = recipe(ids);
    let discovery = recipe.discoveries[0];
    let definition = WorkshopDefinition {
        version: 1,
        recipes: vec![recipe.clone()],
    };
    let original = BTreeMap::from([(ids.other, 2), (ids.key, 1)]);
    let mut bag = original.clone();
    let mut state = WorkshopState::default();
    definition
        .start(&document, &mut state, &mut bag, recipe.id, ids.chest, 10, 8)
        .unwrap();
    assert!(!bag.contains_key(&ids.other));
    let bytes = serde_json::to_vec(&state).unwrap();
    let mut state: WorkshopState = serde_json::from_slice(&bytes).unwrap();
    let reserved = (state.clone(), bag.clone());
    assert!(
        definition
            .finish(&document, &mut state, &mut bag, 6, 109)
            .is_err()
    );
    assert_eq!((state.clone(), bag.clone()), reserved);
    definition
        .cancel(&document, &mut state, &mut bag, 6)
        .unwrap();
    assert_eq!(bag, original);
    assert!(
        definition
            .cancel(&document, &mut state, &mut bag, 6)
            .is_err()
    );
    definition
        .start(&document, &mut state, &mut bag, recipe.id, ids.chest, 20, 8)
        .unwrap();
    assert!(
        definition
            .finish(&document, &mut state, &mut bag, 6, 120)
            .unwrap()
    );
    assert_eq!(bag[&ids.token], 3);
    assert_eq!(bag[&ids.key], 1);
    assert!(state.discoveries.contains(&discovery));
    assert!(
        definition
            .finish(&document, &mut state, &mut bag, 6, 120)
            .is_err()
    );
    assert_eq!(bag[&ids.token], 3);
}

#[test]
fn workshop_missing_inputs_and_full_result_keep_the_job_and_inventory_intact() {
    let (document, ids) = fixture();
    let recipe = recipe(ids);
    let definition = WorkshopDefinition {
        version: 1,
        recipes: vec![recipe.clone()],
    };
    let mut state = WorkshopState::default();
    let mut bag = BTreeMap::from([(ids.other, 2)]);
    let before = (state.clone(), bag.clone());
    assert!(
        definition
            .start(&document, &mut state, &mut bag, recipe.id, ids.chest, 0, 8)
            .is_err()
    );
    assert_eq!((state.clone(), bag.clone()), before);
    bag.insert(ids.key, 1);
    bag.insert(ids.other, 1);
    let before = (state.clone(), bag.clone());
    assert!(
        definition
            .start(&document, &mut state, &mut bag, recipe.id, ids.chest, 0, 8)
            .is_err()
    );
    assert_eq!((state.clone(), bag.clone()), before);
    bag.insert(ids.other, 2);
    definition
        .start(&document, &mut state, &mut bag, recipe.id, ids.chest, 0, 8)
        .unwrap();
    let before = (state.clone(), bag.clone());
    assert!(
        definition
            .finish(&document, &mut state, &mut bag, 3, 100)
            .is_err()
    );
    assert_eq!((state.clone(), bag.clone()), before);
    assert!(
        definition
            .finish(&document, &mut state, &mut bag, 4, 100)
            .unwrap()
    );
}

#[test]
fn removing_the_key_after_unlocking_hides_and_refuses_the_contents() {
    let (document, ids) = fixture();
    let mut definition = document.container_definition(ids.chest).unwrap().clone();
    definition.key = Some(ids.key);
    let document = document
        .with_container_definition(ids.chest, definition)
        .unwrap();
    let mut game = session(document.clone());
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.key_pickup,
        },
    );
    execute(
        &mut game,
        GameAction::SetContainerLocked {
            object: ids.chest,
            locked: false,
        },
    );
    execute(
        &mut game,
        GameAction::TransferItem {
            object: ids.chest,
            item: ids.key,
            quantity: 1,
            direction: TransferDirection::Put,
        },
    );
    assert!(
        game.container_content_view(document.player, ids.chest)
            .is_err()
    );
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Take),
        visible(),
    );
    let saved = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, game.source_hash(), &saved, false).unwrap();
    assert!(
        resumed
            .container_content_view(resumed.document().player, ids.chest)
            .is_err()
    );
}

#[test]
fn session_workshop_receipts_and_reserved_items_survive_save_resume() {
    let (mut document, ids) = fixture();
    let shop = shop(&mut document, ids);
    let mut recipe = recipe(ids);
    recipe.difficulty = 0;
    recipe.quality_result = None;
    let discovery = recipe.discoveries[0];
    let catalog = WorkshopCatalog {
        version: 1,
        shops: vec![shop],
        workshop: WorkshopDefinition {
            version: 1,
            recipes: vec![recipe.clone()],
        },
        potions: BTreeMap::new(),
        properties: BTreeMap::from([(
            discovery,
            AlchemyProperty {
                name: "Propriété".into(),
                description: "Découverte".into(),
            },
        )]),
    };
    let simulation = SimulationDefinition {
        workshop: Some(catalog),
        ..SimulationDefinition::default()
    };
    let document = document
        .with_simulation_definition(Some(simulation))
        .unwrap();
    let mut game = session(document.clone());
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.other_pickup,
        },
    );
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.key_pickup,
        },
    );
    execute(
        &mut game,
        GameAction::StartWorkshop {
            recipe: recipe.id,
            station: ids.chest,
        },
    );
    assert!(
        !game.state().actors[&document.player]
            .inventory
            .contains_key(&ids.other)
    );
    let saved = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document.clone(), game.source_hash(), &saved, false).unwrap();
    assert_eq!(resumed.state(), game.state());
    let frame = PhysicsFrame {
        source_hash: game.source_hash(),
        tick: game.state().tick + 1,
        simulation_step_ns: Some(100),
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
    execute(&mut game, GameAction::FinishWorkshop);
    assert_eq!(
        game.state().actors[&document.player].inventory[&ids.token],
        2
    );
    assert_eq!(game.alchemy_discoveries(document.player).len(), 1);
    let saved = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, game.source_hash(), &saved, false).unwrap();
    assert_eq!(resumed.state(), game.state());
}

#[test]
fn session_shop_purchase_is_idempotent_and_replays_its_inventory_ledger() {
    let (mut document, ids) = fixture();
    let shop = shop(&mut document, ids);
    let vendor = shop.vendor;
    let catalog = WorkshopCatalog {
        version: 1,
        shops: vec![shop],
        workshop: WorkshopDefinition {
            version: 1,
            recipes: vec![],
        },
        potions: BTreeMap::new(),
        properties: BTreeMap::new(),
    };
    let simulation = SimulationDefinition {
        workshop: Some(catalog),
        ..SimulationDefinition::default()
    };
    let document = document
        .with_simulation_definition(Some(simulation))
        .unwrap();
    let mut game = session(document.clone());
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.other_pickup,
        },
    );
    let quote = game
        .shop_quotes_for(document.player, 1)
        .into_iter()
        .find(|(seller, quote)| {
            *seller == vendor && quote.item == ids.token && quote.direction == ShopDirection::Buy
        })
        .map(|(_, quote)| quote)
        .unwrap();
    let purchase = request(&game, GameAction::BuyFromShop { vendor, quote });
    let receipt = game.execute(&purchase, visible()).unwrap();
    assert_eq!(game.execute(&purchase, visible()).unwrap(), receipt);
    assert_eq!(
        game.state().actors[&document.player].inventory[&ids.token],
        1
    );
    assert!(
        !game.state().actors[&document.player]
            .inventory
            .contains_key(&ids.other)
    );
    let saved = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, game.source_hash(), &saved, false).unwrap();
    assert_eq!(resumed.state(), game.state());
}
