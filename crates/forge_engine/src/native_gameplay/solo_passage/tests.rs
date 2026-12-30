//! These tests deliberately use no Winit, renderer, socket or installed game.
use super::*;
use crate::native_gameplay::{
    CommandResult, NativeGameplayCommand, process_commands,
    tests::{Directory, fixture},
};
use bevy_rapier3d::prelude::{Collider, NoUserData, RapierPhysicsPlugin};
use forge_core::{AreaId, CommandId};
use forge_gameplay::{
    GameAction, GameRequest, GameplayEvent,
    linked_solo::{Rules, Scope},
    native_storage::StartIntent,
};

pub(in crate::native_gameplay) fn rules() -> Rules {
    let (_, mut from) = fixture();
    from.objects[0].kind = ObjectKind::Door {
        initially_open: true,
    };
    let mut to = from.clone();
    to.area_id = AreaId::deterministic("native/linked/target");
    Rules {
        scope: Scope {
            game: "private".into(),
            profile: "temporary".into(),
            campaign: "linked".into(),
            module: from.module_id,
            package_manifest_sha256: ContentHash::from_bytes([1; 32]),
            entry_archive_sha256: ContentHash::from_bytes([2; 32]),
            target_archive_sha256: ContentHash::from_bytes([3; 32]),
            entry: from.area_id,
            door: from.objects[0].id,
            target: to.area_id,
            entry_head: ContentHash::from_bytes([4; 32]),
            target_head: ContentHash::from_bytes([5; 32]),
        },
        from,
        to,
        required_quest: None,
    }
}

fn new_game(
    dir: &Directory,
    rules: &Rules,
    door: Option<EntityId>,
    transition: impl Fn(&mut Storage, &GameSession, EntityId) -> Result<(), SoloTransitionError>
    + Send
    + Sync
    + 'static,
) -> PreparedNativeGameplay {
    let (slot, game) = Storage::open(&dir.root, rules, StartIntent::Fresh).unwrap();
    PreparedNativeGameplay::from_linked_solo(
        game,
        slot,
        door,
        "Cour".into(),
        rules.scope.entry_archive_sha256,
        transition,
    )
    .unwrap()
}

fn no_transition(_: &mut Storage, _: &GameSession, _: EntityId) -> Result<(), SoloTransitionError> {
    panic!("a refused or unselected passage must not reach the host")
}

fn ready(runtime: &mut GameplayRuntime) {
    runtime.set_enabled(true);
    runtime.player_settled = true;
}

#[test]
fn offer_is_read_only_and_respects_the_exact_3d_boundary_and_pending_effects() {
    let dir = Directory::new();
    let mut rules = rules();
    let door = rules.scope.door;
    rules.from.objects[0].position = forge_core::Vec3::new(0.0, 4.0, 0.0);
    let mut game = new_game(&dir, &rules, Some(door), no_transition);
    let linked = game.storage.linked().unwrap();
    let runtime = &mut game.runtime;
    let before = runtime.session().state().clone();
    assert!(linked.passage.offer(runtime).is_none());
    ready(runtime);
    for _ in 0..5 {
        let (request, label) = linked.passage.offer(runtime).unwrap();
        assert_eq!(request.door, door);
        assert_eq!(
            label,
            "Franchir « Porte » vers Cour · sauvegarde automatique"
        );
    }
    assert_eq!(runtime.session().state(), &before);
    assert_eq!(linked.slot.hash(), None);
    assert!(linked.slot.metadata().unwrap().is_none());
    runtime.effects.push(GameplayEvent::ScriptMessage {
        script: door,
        text: "attente".into(),
    });
    assert!(linked.passage.offer(runtime).is_none());
    runtime.effects.clear();
    runtime
        .queue(GameRequest {
            command_id: CommandId::deterministic("close"),
            expected_sequence: 0,
            actor: rules.from.player,
            action: GameAction::SetDoor {
                object: door,
                open: false,
            },
        })
        .unwrap();
    assert!(linked.passage.offer(runtime).is_none());
    assert!(runtime.has_queued_actions());
    drop(game);

    rules.from.objects[0].position.y = 4.0_f32.next_up();
    let mut game = new_game(&dir, &rules, Some(door), no_transition);
    ready(&mut game.runtime);
    assert!(
        game.storage
            .linked()
            .unwrap()
            .passage
            .offer(&game.runtime)
            .is_none()
    );
    drop(game);

    rules.from.objects[0].position.y = 1.0;
    rules.from.objects[0].kind = ObjectKind::Door {
        initially_open: false,
    };
    let mut game = new_game(&dir, &rules, Some(door), no_transition);
    ready(&mut game.runtime);
    assert!(
        game.storage
            .linked()
            .unwrap()
            .passage
            .offer(&game.runtime)
            .is_none()
    );
}

#[test]
fn inspecting_a_link_after_simulation_never_advances_the_committed_tick() {
    let dir = Directory::new();
    let rules = rules();
    let mut game = new_game(&dir, &rules, Some(rules.scope.door), no_transition);
    ready(&mut game.runtime);
    game.storage.save_live(&game.runtime).unwrap();
    let GameStorage::Linked(linked) = &mut game.storage else {
        panic!("linked slot absent")
    };
    let before = linked.slot.hash().unwrap();
    let initial = linked.slot.resident().unwrap();
    let tick = initial.state().tick + 1;
    game.runtime
        .session
        .advance_frame(&forge_gameplay::PhysicsFrame {
            source_hash: rules.scope.entry_head,
            tick,
            simulation_step_ns: None,
            actors: vec![],
            objects: vec![],
            contacts: vec![],
            danger: vec![],
            heat: vec![],
        })
        .unwrap();
    for _ in 0..5 {
        let (mut order, _) = linked.passage.offer(&game.runtime).unwrap();
        order.sequence += 1;
        assert!(matches!(
            linked.cross(&game.runtime, order, false, None, |_| true),
            Err(SoloTransitionError::Refused(_))
        ));
    }
    assert_eq!(game.runtime.session().state().tick, tick);
    assert_eq!(linked.slot.hash(), Some(before));
    assert_eq!(linked.slot.resident().unwrap().state(), initial.state());
}

#[test]
fn admitted_archive_door_and_residency_cannot_be_substituted() {
    let dir = Directory::new();
    let rules = rules();
    for (door, archive) in [
        (
            Some(EntityId::deterministic("other")),
            rules.scope.entry_archive_sha256,
        ),
        (Some(rules.scope.door), rules.scope.target_archive_sha256),
    ] {
        let (slot, session) = Storage::open(&dir.root, &rules, StartIntent::Fresh).unwrap();
        assert!(
            PreparedNativeGameplay::from_linked_solo(
                session,
                slot,
                door,
                "Cour".into(),
                archive,
                no_transition
            )
            .is_err()
        );
    }
    let mut origin = new_game(&dir, &rules, None, no_transition);
    ready(&mut origin.runtime);
    let linked = origin.storage.linked().unwrap();
    assert!(!linked.passage.arriving());
    assert!(linked.passage.offer(&origin.runtime).is_none());
    assert_eq!(
        linked.issue(&origin.runtime),
        Some((rules.scope.door, PassageIssue::Arrival))
    );
    assert!(linked.slot.hash().is_none());
}

fn focused_window(app: &mut App) -> Entity {
    // ECS data only. No window plugin, backend or runner.
    app.world_mut()
        .spawn((
            bevy::window::PrimaryWindow,
            Window {
                focused: true,
                ..default()
            },
        ))
        .id()
}

fn panel_fixture(mut game: PreparedNativeGameplay) -> (App, Entity) {
    use crate::native_gameplay::presentation::{Panel, PanelChoice};
    ready(&mut game.runtime);
    let mut view = presentation::game_view(game.runtime.session());
    view.crossing = game.storage.linked().unwrap().passage.offer(&game.runtime);
    let request = view.crossing.as_ref().unwrap().0;
    let mut app = App::new();
    focused_window(&mut app);
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<bevy::input::keyboard::Key>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<crate::native_gameplay::NarrativeStage>()
        .insert_resource(game.storage)
        .insert_resource(NativeGameplayUi {
            open: true,
            feedback: String::new(),
            last_view: Some(view),
            recovery: None,
        })
        .insert_resource(crate::PlayerInputFocus(true))
        .add_message::<NativeGameplayCommand>()
        .add_systems(Update, presentation::input);
    let mut row = None;
    app.world_mut()
        .spawn((Panel, Node::default(), ScrollPosition::default()))
        .with_children(|panel| {
            row = Some(
                panel
                    .spawn((Button, PanelChoice::CrossSolo(request), Outline::default()))
                    .id(),
            );
            panel.spawn((
                Button,
                PanelChoice::Command(NativeGameplayCommand::Save),
                Outline::default(),
            ));
        });
    app.update();
    (app, row.unwrap())
}

#[test]
fn disappearing_passage_focus_does_not_accidentally_save() {
    let dir = Directory::new();
    let rules = rules();
    let (mut app, row) = panel_fixture(new_game(
        &dir,
        &rules,
        Some(rules.scope.door),
        no_transition,
    ));
    app.world_mut().get_mut::<Node>(row).unwrap().display = Display::None;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();
    assert!(
        app.world()
            .resource::<Messages<NativeGameplayCommand>>()
            .is_empty()
    );
    assert!(slot(&app).passage.available());
    assert_eq!(slot(&app).slot.hash(), None);
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(KeyCode::Space);
    app.update();
    assert_eq!(
        app.world_mut()
            .resource_mut::<Messages<NativeGameplayCommand>>()
            .drain()
            .collect::<Vec<_>>(),
        [NativeGameplayCommand::Save]
    );
}

#[test]
fn only_fresh_keyboard_or_pointer_activation_requests_a_crossing() {
    for pointer in [false, true] {
        let dir = Directory::new();
        let rules = rules();
        let (mut app, row) = panel_fixture(new_game(
            &dir,
            &rules,
            Some(rules.scope.door),
            no_transition,
        ));
        for key in [KeyCode::F2, KeyCode::Escape, KeyCode::KeyG] {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(key);
            keys.press(KeyCode::Enter);
            app.update();
            assert!(slot(&app).passage.available());
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            app.world_mut().resource_mut::<NativeGameplayUi>().open = true;
            app.update();
        }
        if pointer {
            *app.world_mut().get_mut::<Interaction>(row).unwrap() = Interaction::Pressed;
            app.update();
            assert!(slot(&app).passage.available());
            *app.world_mut().get_mut::<Interaction>(row).unwrap() = Interaction::None;
            app.update();
            *app.world_mut().get_mut::<Interaction>(row).unwrap() = Interaction::Pressed;
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
        } else {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Enter);
        }
        app.update();
        assert!(
            matches!(slot(&app).passage.phase, Phase::Queued(order) if order.door == rules.scope.door)
        );
        assert!(
            app.world()
                .resource::<Messages<NativeGameplayCommand>>()
                .is_empty()
        );
        assert_eq!(slot(&app).slot.hash(), None);
    }
}

pub(in crate::native_gameplay) fn app_for(mut game: PreparedNativeGameplay, blocked: bool) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        RapierPhysicsPlugin::<NoUserData>::default(),
    ));
    focused_window(&mut app);
    let player = app
        .world_mut()
        .spawn((
            crate::ForgePlayerCharacter,
            Collider::ball(0.1),
            Transform::from_xyz(0.0, 1.0, 0.0),
        ))
        .id();
    let door = app
        .world_mut()
        .spawn(Transform::from_xyz(0.0, 1.0, 1.0))
        .id();
    if blocked {
        app.world_mut().spawn((
            Collider::cuboid(0.5, 0.5, 0.05),
            Transform::from_xyz(0.0, 1.0, 0.5),
        ));
    }
    let doc = game.runtime.session().document();
    let (hero, object) = (doc.player, doc.objects[0].id);
    game.runtime.entities.insert(hero, player);
    game.runtime.entities.insert(object, door);
    ready(&mut game.runtime);
    app.add_message::<NativeGameplayCommand>()
        .init_resource::<CommandResult>()
        .insert_resource(game.runtime)
        .insert_resource(game.storage)
        .insert_resource(NativeGameplayUi {
            open: true,
            feedback: String::new(),
            last_view: None,
            recovery: None,
        });
    app.update();
    app.update();
    // Drive the same fixed-step consumer explicitly. The test only supplies
    // motion readiness; Rapier visibility and both checked stores are real.
    app.add_systems(Update, process_commands);
    app
}

#[test]
fn v2_native_save_captures_and_reopens_live_camera_heading() {
    use forge_gameplay::linked_solo_v2::{RulesV2, StorageV2};
    let dir = Directory::new();
    let forward = rules();
    let rules = RulesV2 {
        return_door: forward.scope.door,
        return_required_quest: None,
        arrivals: [None, None],
        forward,
    };
    let (storage, session) = StorageV2::open(&dir.root, &rules, StartIntent::Fresh).unwrap();
    let game = PreparedNativeGameplay::from_linked_solo_v2(
        session,
        storage,
        Some(rules.forward.scope.door),
        SoloAreaNames {
            current: "Camp".into(),
            destination: "Cour".into(),
        },
        rules.forward.scope.entry_archive_sha256,
        |_, _, _, _| panic!("the save must not execute a passage"),
    )
    .unwrap();
    let mut app = app_for(game, false);
    app.insert_resource(crate::PlayerRuntimeSnapshot {
        camera_yaw_radians: 1.0,
        ..Default::default()
    });
    app.world_mut().write_message(NativeGameplayCommand::Save);
    app.update();
    let saved = slot(&app).slot.hash().expect("V2 save committed");
    let LinkedSlot::RoundTrip(storage) = &slot(&app).slot else {
        panic!("expected V2")
    };
    assert!((storage.arrival_facing_degrees().unwrap().unwrap() - 57.296).abs() < 0.001);
    drop(app);
    let (storage, _) = StorageV2::reopen(&dir.root, &rules, saved).unwrap();
    assert!((storage.arrival_facing_degrees().unwrap().unwrap() - 57.296).abs() < 0.001);
}

#[test]
fn round_trip_shows_the_resident_area_after_settling_and_the_other_area_in_the_offer() {
    use forge_gameplay::linked_solo_v2::{RulesV2, StorageV2};
    let dir = Directory::new();
    let forward = rules();
    let rules = RulesV2 {
        return_door: forward.scope.door,
        return_required_quest: None,
        arrivals: [None, None],
        forward,
    };
    let scope = &rules.forward.scope;
    let (mut slot_v2, mut live) = StorageV2::open(&dir.root, &rules, StartIntent::Fresh).unwrap();
    for (current, destination, archive) in [
        ("Cour", "Camp", scope.target_archive_sha256),
        ("Camp", "Cour", scope.entry_archive_sha256),
    ] {
        let preview = slot_v2
            .preview_with_facing(&live, Some(0), |_, _| Ok(()))
            .unwrap();
        slot_v2
            .commit_live_with_facing(&live, &preview, Some(0), |_, _| Ok(()))
            .unwrap();
        let hash = slot_v2.hash().unwrap();
        drop(slot_v2);
        let (stored, session) = StorageV2::reopen(&dir.root, &rules, hash).unwrap();
        let game = PreparedNativeGameplay::from_linked_solo_v2(
            session,
            stored,
            Some(scope.door),
            SoloAreaNames {
                current: current.into(),
                destination: destination.into(),
            },
            archive,
            |_, _, _, _| panic!("the arrival must not cross again"),
        )
        .unwrap();
        let mut app = app_for(game, false);
        app.update();
        assert_eq!(
            app.world().resource::<NativeGameplayUi>().feedback,
            format!("Zone actuelle : {current}")
        );
        let runtime = app.world().resource::<GameplayRuntime>();
        assert!(
            slot(&app)
                .passage
                .offer(runtime)
                .unwrap()
                .1
                .contains(destination)
        );
        drop(app);
        (slot_v2, live) = StorageV2::reopen(&dir.root, &rules, hash).unwrap();
    }
}

fn queue(app: &mut App) {
    let world = app.world_mut();
    let request = world
        .resource::<GameStorage>()
        .linked()
        .unwrap()
        .passage
        .offer(world.resource::<GameplayRuntime>())
        .unwrap()
        .0;
    let mut storage = world.resource_mut::<GameStorage>();
    let GameStorage::Linked(linked) = &mut *storage else {
        panic!("linked slot absent")
    };
    assert!(linked.passage.queue(request));
    assert!(!linked.passage.queue(request));
}

fn slot(app: &App) -> &LinkedSolo {
    app.world().resource::<GameStorage>().linked().unwrap()
}

#[test]
fn wall_or_competing_command_prevents_host_admission() {
    let rules = rules();
    for wall in [false, true] {
        let dir = Directory::new();
        let mut app = app_for(
            new_game(&dir, &rules, Some(rules.scope.door), no_transition),
            wall,
        );
        queue(&mut app);
        if !wall {
            app.world_mut().write_message(NativeGameplayCommand::Save);
        }
        app.update();
        assert!(slot(&app).passage.available());
        assert_eq!(slot(&app).slot.has_saved_checkpoint(), !wall);
        if !wall {
            assert_eq!(
                slot(&app).slot.resident().unwrap().document().area_id,
                rules.scope.entry
            );
        }
        assert!(app.world().resource::<GameplayRuntime>().is_ready());
    }
}

#[test]
fn refusal_is_retryable_but_ambiguous_commit_blocks_actions_and_saves() {
    let rules = rules();
    for case in 0..3 {
        let dir = Directory::new();
        let mut app = app_for(
            new_game(
                &dir,
                &rules,
                Some(rules.scope.door),
                move |_, _, _| match case {
                    0 => Err(SoloTransitionError::Refused("Destination occupée.".into())),
                    1 => Err(SoloTransitionError::Uncertain("Lecture impossible.".into())),
                    _ => Ok(()), // A callback announcement without a committed target is not success.
                },
            ),
            false,
        );
        queue(&mut app);
        app.update();
        assert_eq!(slot(&app).passage.blocked(), case != 0);
        assert_eq!(
            app.world().resource::<GameplayRuntime>().is_ready(),
            case == 0
        );
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
        if case != 0 {
            app.world_mut().resource_mut::<NativeGameplayUi>().close();
            assert!(app.world().resource::<NativeGameplayUi>().is_open());
            app.world_mut().write_message(NativeGameplayCommand::Save);
            app.world_mut()
                .write_message(NativeGameplayCommand::ResumeNextLaunch {
                    allow_compatible_edits: false,
                });
            app.update();
            assert!(slot(&app).slot.hash().is_none());
            assert!(
                app.world()
                    .resource::<NativeGameplayUi>()
                    .feedback
                    .contains("Quittez")
            );
            app.world_mut().write_message(NativeGameplayCommand::Quit);
            app.update();
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
        }
    }
}

#[test]
fn restored_disk_after_failed_final_read_and_quit_never_starts_another_scene() {
    let rules = rules();
    let dir = Directory::new();
    let saved = dir
        .root
        .join(rules.scope.module.to_string())
        .join(rules.scope.entry.to_string())
        .join("authoring.json");
    let missing = dir.root.join("unavailable-until-quit");
    let (active, unavailable) = (saved.clone(), missing.clone());
    let game = new_game(
        &dir,
        &rules,
        Some(rules.scope.door),
        move |slot, live, _| {
            let order = slot.prepare(live).unwrap();
            slot.commit(&order, |_, _| Ok(())).unwrap();
            assert_eq!(
                slot.resident().unwrap().document().area_id,
                order.scope.target
            );
            // Only the isolated fixture is moved, between host acknowledgement
            // and the engine's last checked read. No physical device is required.
            std::fs::rename(&active, &unavailable).unwrap();
            Ok(())
        },
    );
    let signal = game.linked_destination().unwrap();
    let mut app = app_for(game, false);
    queue(&mut app);
    app.update();
    assert!(slot(&app).passage.blocked());
    assert!(signal.get().is_none());
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    std::fs::rename(&missing, &saved).unwrap();
    assert_eq!(
        slot(&app).slot.resident().unwrap().document().area_id,
        rules.scope.target
    );
    app.world_mut().write_message(NativeGameplayCommand::Quit);
    app.update();
    assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
    assert!(signal.get().is_none());
}

#[test]
fn departure_requires_commit_and_reloaded_target_before_exit_and_linked_resume() {
    let rules = rules();
    let dir = Directory::new();
    let game = new_game(&dir, &rules, Some(rules.scope.door), |slot, live, door| {
        let command = slot.prepare(live).unwrap();
        assert_eq!(door, command.scope.door);
        slot.commit(&command, |_, _| Ok(())).unwrap();
        Ok(())
    });
    let signal = game.linked_destination().unwrap();
    let mut app = app_for(game, false);
    queue(&mut app);
    assert!(signal.get().is_none());
    app.update();
    assert!(slot(&app).passage.blocked());
    assert!(
        app.world()
            .resource::<NativeGameplayUi>()
            .feedback
            .starts_with("Chargement")
    );
    assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
    let hash = slot(&app).slot.hash().unwrap();
    assert_eq!(signal.get(), Some(&hash));
    assert_eq!(
        slot(&app).slot.resident().unwrap().document().area_id,
        rules.scope.target
    );
    drop(app);
    let (storage, session) = Storage::reopen(&dir.root, &rules, hash).unwrap();
    let game = PreparedNativeGameplay::from_linked_solo(
        session,
        storage,
        None,
        "Cour".into(),
        rules.scope.target_archive_sha256,
        no_transition,
    )
    .unwrap();
    let next = game.linked_destination().unwrap();
    let mut app = app_for(game, false);
    app.world_mut()
        .resource_mut::<GameplayRuntime>()
        .player_settled = false;
    app.update();
    assert!(slot(&app).passage.arriving());
    app.world_mut()
        .resource_mut::<GameplayRuntime>()
        .player_settled = true;
    app.update();
    assert_eq!(
        app.world().resource::<NativeGameplayUi>().feedback,
        "Zone actuelle : Cour"
    );
    app.world_mut().write_message(NativeGameplayCommand::Save);
    app.update();
    app.world_mut()
        .write_message(NativeGameplayCommand::ResumeNextLaunch {
            allow_compatible_edits: false,
        });
    app.update();
    let expected = slot(&app).slot.hash().unwrap();
    assert!(next.get().is_none());
    assert_eq!(signal.get(), Some(&hash));
    drop(app);
    let (mut slot, resumed) =
        Storage::open(&dir.root, &rules, StartIntent::Resume(expected)).unwrap();
    assert_eq!(resumed.document().area_id, rules.scope.target);
    slot.consume_resume_request().unwrap();
}
