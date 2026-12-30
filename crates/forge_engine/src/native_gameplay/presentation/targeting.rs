//! Selection is independent of spending. Only the normal contact-checked command
//! may attack. Rebuild the visible set before handling a click, cycle or strike.
use super::{
    ActorRole, GameAction, GameplayRuntime, MouseWheel, NativeGameplayCommand, NativeGameplayUi,
    Navigation, PlayerInputFocus, ReadRapierContext, UiFont, distance_squared, visible_target,
};
use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

#[derive(Component)]
pub(super) struct Mark;
#[derive(Component)]
pub(super) struct Ring;

pub(super) fn spawn(mut commands: Commands, font: Res<UiFont>) {
    for ring in [false, true] {
        let mut marker = commands.spawn((
            Mark,
            Visibility::Hidden,
            Text::new(""),
            TextFont {
                font: font.0.clone(),
                font_size: FontSize::Px(if ring { 32. } else { 16. }),
                ..default()
            },
            TextColor(Color::srgb(1., 0.87, 0.59)),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::all(Val::Px(4.)),
                ..default()
            },
            BackgroundColor(if ring {
                Color::NONE
            } else {
                Color::srgba(0.03, 0.07, 0.11, 0.92)
            }),
        ));
        if ring {
            marker.insert(Ring);
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_pass_by_value,
    reason = "The active player's sight, cursor, selection and command sink must agree on one frame"
)]
pub(super) fn select(
    runtime: Res<GameplayRuntime>,
    ui: Res<NativeGameplayUi>,
    focus: Res<PlayerInputFocus>,
    mut nav: ResMut<Navigation>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    mut messages: MessageWriter<NativeGameplayCommand>,
    cameras: Query<
        (&Camera, &GlobalTransform),
        (
            With<Camera3d>,
            Without<crate::scene_camera::OffscreenSceneCamera>,
        ),
    >,
    windows: Query<(&Window, &CursorOptions), With<PrimaryWindow>>,
    players: Query<Entity, With<crate::ForgePlayerCharacter>>,
    rapier: ReadRapierContext,
    mut marks: Query<(&mut Node, &mut Text, &mut Visibility, Has<Ring>), With<Mark>>,
) {
    let delta = wheel.read().map(|event| event.y).sum::<f32>();
    for (_, _, mut visible, _) in &mut marks {
        *visible = Visibility::Hidden;
    }
    if ui.open || !focus.0 || !runtime.is_ready() {
        return;
    }
    let (Ok((camera, transform)), Ok((window, cursor)), Ok(player), Ok(context)) = (
        cameras.single(),
        windows.single(),
        players.single(),
        rapier.single(),
    ) else {
        nav.enemy = None;
        return;
    };
    let doc = runtime.session().document();
    let state = runtime.session().state();
    let hero = &state.actors[&doc.player];
    if !hero.active || hero.vitality == 0 || state.cinematic.is_some() {
        nav.enemy = None;
        return;
    }
    let mut visible = Vec::new();
    let profile = doc.game_interface();
    let keys_for = profile.map_or(['T', 'X', 'F'], |p| p.combat_keys);
    let key = |i: usize| match keys_for[i] {
        'T' => KeyCode::KeyT,
        'X' => KeyCode::KeyX,
        'H' => KeyCode::KeyH,
        'Y' => KeyCode::KeyY,
        _ => KeyCode::KeyF,
    };
    let cycling = keys.just_pressed(key(0))
        || (delta != 0. && keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]));
    let click = mouse.just_pressed(MouseButton::Left);
    if keys.just_pressed(key(1)) {
        nav.enemy = None;
        return;
    }
    if nav.enemy.is_none() && !cycling && !click {
        return;
    }
    for enemy in doc.actors.iter().filter(|a| a.role == ActorRole::Enemy) {
        let Some(actor) = state
            .actors
            .get(&enemy.id)
            .filter(|a| a.active && a.vitality > 0)
        else {
            continue;
        };
        let distance = distance_squared(hero.position, actor.position).sqrt();
        if distance > profile.map_or(35., |p| f32::from(p.target_range_m)) {
            continue;
        }
        let pos = Vec3::new(actor.position.x, actor.position.y, actor.position.z);
        let Ok(point) = camera.world_to_viewport(transform, pos) else {
            continue;
        };
        if point.x < 0.
            || point.y < 0.
            || point.x > window.width()
            || point.y > window.height()
            || !visible_target(&runtime, &context, player, enemy.id)
        {
            continue;
        }
        visible.push((
            enemy.id,
            point,
            distance,
            enemy.name.as_str(),
            actor.vitality,
        ));
    }
    visible.sort_by_key(|row| row.0);
    let current = nav
        .enemy
        .and_then(|id| visible.iter().position(|v| v.0 == id));
    let chosen = if click {
        let point = if cursor.grab_mode == CursorGrabMode::Locked {
            Some(Vec2::new(window.width(), window.height()) * 0.5)
        } else {
            window.cursor_position()
        };
        point.and_then(|aim| {
            visible
                .iter()
                .enumerate()
                .filter(|(_, v)| v.1.distance(aim) <= 42.)
                .min_by(|(_, a), (_, b)| {
                    a.1.distance_squared(aim)
                        .total_cmp(&b.1.distance_squared(aim))
                })
                .map(|(i, _)| i)
        })
    } else if cycling && !visible.is_empty() {
        let n = visible.len();
        let back = delta > 0. || keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        Some(if back {
            (current.unwrap_or(0) + n - 1) % n
        } else {
            current.map_or(0, |i| (i + 1) % n)
        })
    } else {
        current
    };
    let Some(&(id, point, distance, name, vitality)) = chosen.and_then(|index| visible.get(index))
    else {
        nav.enemy = None;
        return;
    };
    nav.enemy = Some(id);
    let available = ui.last_view.as_ref().is_some_and(|v| {
        v.actions
            .iter()
            .any(|(_, a)| matches!(a,GameAction::Attack{target} if *target==id))
    });
    let reason = if distance > doc.profile.attack_range_m {
        "Hors de portée".to_owned()
    } else if hero.stamina < doc.profile.attack_stamina_cost {
        "Endurance insuffisante".into()
    } else if !available {
        "Contact nécessaire".into()
    } else {
        format!("{} · Attaquer", keys_for[2])
    };
    for (mut node, mut text, mut visibility, ring) in &mut marks {
        *visibility = Visibility::Visible;
        node.left = Val::Px(
            (point.x - if ring { 16. } else { 112. })
                .clamp(0., (window.width() - if ring { 36. } else { 234. }).max(0.)),
        );
        node.top = Val::Px((point.y - if ring { 21. } else { 95. }).max(0.));
        text.0 = if ring {
            "◎".to_owned()
        } else {
            format!("▼ {name}   ·   {vitality} PV   ·   {distance:.1} m\n{reason}")
        };
    }
    if !cycling
        && !click
        && available
        && hero.stamina >= doc.profile.attack_stamina_cost
        && keys.just_pressed(key(2))
    {
        messages.write(NativeGameplayCommand::Action(GameAction::Attack {
            target: id,
        }));
    }
}
