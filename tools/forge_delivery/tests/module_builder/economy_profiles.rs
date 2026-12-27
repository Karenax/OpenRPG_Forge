//! Same transfer and contact across two project-owned economy profiles.
use super::*;
use forge_gameplay::*;

fn key(id: &str) -> EntityId {
    EntityId::deterministic(format!("shared-case/{id}"))
}

fn pickup(id: &str, item: &str, quantity: u32) -> ObjectDefinition {
    ObjectDefinition {
        id: key(id),
        name: id.into(),
        kind: ObjectKind::Pickup {
            item: key(item),
            quantity,
        },
        position: Vec3::new(0.5, 1.0, 0.0),
        physics: ObjectPhysics::default(),
    }
}

fn author(f: &mut Fixture, title: &str, fee: u32, reduced_damage: bool) {
    let mut doc = f
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    doc.module_id = ModuleId::deterministic(format!("rules/{title}"));
    doc.actors[0].inventory_capacity = fee + 1;
    doc.actors[1].role = ActorRole::Enemy;
    doc.actors[1].flees_danger = true;
    if reduced_damage {
        doc.profile = doc
            .profile
            .with_rule_text(RuleKey::ImpactDamagePercent, "50")
            .unwrap()
            .with_rule_text(RuleKey::FleeDistance, "7.25")
            .unwrap();
    }
    doc.items = vec![
        ItemDefinition {
            id: key("bread"),
            name: "Pain".into(),
            max_stack: 2,
            rules: Some(ItemRules {
                version: 1,
                equipment: None,
                unit_price: Some(TradeStack::new(key("coin"), fee)),
            }),
        },
        ItemDefinition {
            id: key("coin"),
            name: "Pièce".into(),
            max_stack: 100,
            rules: None,
        },
    ];
    doc.objects.extend([
        pickup("basket", "bread", 2),
        pickup("purse", "coin", fee + 1),
        ObjectDefinition {
            id: key("crate"),
            name: "Caisse".into(),
            kind: ObjectKind::Prop,
            position: Vec3::new(0.0, 1.0, -2.0),
            physics: ObjectPhysics {
                mass_kg: 10.0,
                pushable: true,
                throwable: true,
                ..Default::default()
            },
        },
    ]);
    let change = f
        .zone
        .head()
        .prepare_gameplay(Some(doc), CommandId::deterministic("change-rules"))
        .unwrap();
    f.zone.preview(&change).unwrap();
    f.zone.execute(&change).unwrap();
}

fn act(
    game: &mut GameSession,
    actor: EntityId,
    action: GameAction,
) -> Result<GameReceipt, GameplayError> {
    let request = GameRequest {
        command_id: CommandId::deterministic(format!("trade/{}", game.state().sequence)),
        expected_sequence: game.state().sequence,
        actor,
        action,
    };
    game.execute(
        &request,
        ActionObservation {
            line_of_sight: true,
            ..Default::default()
        },
    )
}

fn exchange(doc: &GameplayDocument, hash: forge_core::ContentHash, price: u32, foreign_price: u32) {
    let seller = doc.player;
    let buyer = key("guest");
    let new_game = || {
        GameSession::new_cooperative(doc.clone(), hash, buyer, Vec3::new(1.0, 1.0, 0.0)).unwrap()
    };
    let mut game = new_game();
    for (actor, object) in [(seller, "basket"), (buyer, "purse")] {
        act(
            &mut game,
            actor,
            GameAction::Pickup {
                object: key(object),
            },
        )
        .unwrap();
    }
    let ask = |quantity| GameAction::ProposeTrade {
        recipient: buyer,
        offered: TradeStack::new(key("bread"), 1),
        requested: Some(TradeStack::new(key("coin"), quantity)),
    };
    let before = game.save_cooperative_bytes().unwrap();
    assert!(act(&mut game, seller, ask(foreign_price)).is_err());
    assert_eq!(game.save_cooperative_bytes().unwrap(), before);
    let offer = act(&mut game, seller, ask(price)).unwrap();
    let saved = game.save_cooperative_bytes().unwrap();
    let mut resumed = new_game().resume_cooperative(&saved).unwrap();
    let accepted = act(
        &mut resumed,
        buyer,
        GameAction::AcceptTrade {
            offer: offer.request.command_id,
        },
    )
    .unwrap();
    let paid = resumed.save_cooperative_bytes().unwrap();
    assert_eq!(
        resumed
            .execute(&accepted.request, ActionObservation::default())
            .unwrap(),
        accepted
    );
    assert_eq!(resumed.save_cooperative_bytes().unwrap(), paid);
    let mut reopened = new_game().resume_cooperative(&paid).unwrap();
    assert_eq!(reopened.state(), resumed.state());
    let balance = |actor, item| reopened.state().actors[&actor].inventory[&key(item)];
    assert_eq!(
        (balance(seller, "bread"), balance(seller, "coin")),
        (1, price)
    );
    assert_eq!((balance(buyer, "bread"), balance(buyer, "coin")), (1, 1));
    assert_eq!(
        reopened
            .document()
            .actor(seller)
            .unwrap()
            .inventory_capacity,
        price + 1
    );
    let another = act(&mut reopened, seller, ask(price)).unwrap();
    let unpaid = reopened.save_cooperative_bytes().unwrap();
    let declined = act(
        &mut reopened,
        buyer,
        GameAction::AcceptTrade {
            offer: another.request.command_id,
        },
    );
    assert!(declined.is_err());
    assert_eq!(reopened.save_cooperative_bytes().unwrap(), unpaid);
    let last = new_game().resume_cooperative(&unpaid).unwrap();
    assert_eq!(last.state().actors, resumed.state().actors);
}

fn impact(doc: &GameplayDocument, hash: forge_core::ContentHash, reduced: bool) {
    let mut solo = GameSession::new(doc.clone(), hash).unwrap();
    let target = doc.actors[1].id;
    let hit = PhysicsFrame {
        source_hash: hash,
        simulation_step_ns: None,
        tick: 1,
        actors: vec![],
        objects: vec![],
        heat: vec![],
        danger: vec![],
        contacts: vec![ContactObservation {
            command_id: CommandId::deterministic("same-impact"),
            source: key("crate"),
            target,
            initiator: None,
            normal_speed_m_s: 2.0,
        }],
    };
    let receipt = solo.advance_frame(&hit).unwrap();
    assert!(
        receipt.events.iter().any(
            |e| matches!(e,GameplayEvent::Impact{energy_j,..} if (energy_j-20.0).abs()<0.0001)
        )
    );
    assert_eq!(solo.advance_frame(&hit).unwrap(), receipt);
    let expect = if reduced { 90 } else { 80 };
    assert_eq!(solo.state().actors[&target].vitality, expect);
    assert!((doc.profile.flee_distance_m() - if reduced { 7.25 } else { 4.5 }).abs() < 0.0001);
    let reopened =
        GameSession::resume(doc.clone(), hash, &solo.save_bytes().unwrap(), false).unwrap();
    assert_eq!(solo.state(), reopened.state());
}

fn exercise(
    name: &str,
    fee: u32,
    other: u32,
    reduced: bool,
) -> (ModuleId, forge_core::ContentHash) {
    let temp = Temp::new();
    let mut fixture = Fixture::new_project(name, false);
    author(&mut fixture, name, fee, reduced);
    let package = fixture.build(&temp.0.join("export")).unwrap();
    fs::rename(&package.source_root, temp.0.join("detached")).unwrap();
    let loaded = module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("player")),
    )
    .unwrap();
    let doc = loaded.zone.head().corrections.gameplay.as_deref().unwrap();
    assert_eq!(doc.module_id, loaded.manifest.module_id);
    assert_eq!(doc.profile.environment.is_some(), reduced);
    assert_eq!(
        doc.item(key("bread"))
            .unwrap()
            .unit_price()
            .unwrap()
            .quantity,
        fee
    );
    exchange(doc, package.head_hash, fee, other);
    impact(doc, package.head_hash, reduced);
    (doc.module_id, doc.functional_hash().unwrap())
}

#[test]
fn separate_exports_preserve_their_own_balances_prices_limits_and_damage_after_resume() {
    let a = exercise("port", 4, 9, false);
    let b = exercise("col", 9, 4, true);
    assert_ne!(a.0, b.0);
    assert_ne!(a.1, b.1);
    assert_eq!(a, exercise("port", 4, 9, false));
}
