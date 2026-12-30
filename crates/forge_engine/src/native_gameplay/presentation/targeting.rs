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
use bevy_rapier3d::prelude::RapierContext;
use forge_core::EntityId;
use forge_gameplay::{ActorState, GameState, GameplayDocument};

#[derive(Component)]
pub(super) struct Mark;
#[derive(Component)]
pub(super) struct Ring;

#[derive(Clone, Copy)]
struct Candidate<'a> {
    id: EntityId,
    point: Vec2,
    distance: f32,
    name: &'a str,
    vitality: u32,
}

#[derive(Clone, Copy)]
enum Aim {
    Click(Option<Vec2>),
    Cycle { backwards: bool },
    Keep,
}

struct Sight<'a> {
    document: &'a GameplayDocument,
    state: &'a GameState,
    runtime: &'a GameplayRuntime,
    context: RapierContext<'a>,
    player: Entity,
    camera: &'a Camera,
    transform: &'a GlobalTransform,
    window: &'a Window,
    hero: &'a ActorState,
    range: f32,
}

impl<'a> Sight<'a> {
    fn candidates(&self) -> Vec<Candidate<'a>> {
        let mut visible = Vec::new();
        for enemy in self
            .document
            .actors
            .iter()
            .filter(|actor| actor.role == ActorRole::Enemy)
        {
            let Some(actor) = self
                .state
                .actors
                .get(&enemy.id)
                .filter(|actor| actor.active && actor.vitality > 0)
            else {
                continue;
            };
            let distance = distance_squared(self.hero.position, actor.position).sqrt();
            if distance > self.range {
                continue;
            }
            let Some(point) = self.viewport_point(actor.position) else {
                continue;
            };
            if !visible_target(self.runtime, &self.context, self.player, enemy.id) {
                continue;
            }
            visible.push(Candidate {
                id: enemy.id,
                point,
                distance,
                name: enemy.name.as_str(),
                vitality: actor.vitality,
            });
        }
        visible
    }

    fn viewport_point(&self, position: forge_core::Vec3) -> Option<Vec2> {
        let point = self
            .camera
            .world_to_viewport(
                self.transform,
                Vec3::new(position.x, position.y, position.z),
            )
            .ok()?;
        (point.x >= 0.
            && point.y >= 0.
            && point.x <= self.window.width()
            && point.y <= self.window.height())
        .then_some(point)
    }
}

fn combat_key(bindings: [char; 3], index: usize) -> KeyCode {
    match bindings[index] {
        'T' => KeyCode::KeyT,
        'X' => KeyCode::KeyX,
        'H' => KeyCode::KeyH,
        'Y' => KeyCode::KeyY,
        _ => KeyCode::KeyF,
    }
}

fn selection_intent(
    click: bool,
    cycling: bool,
    delta: f32,
    keys: &ButtonInput<KeyCode>,
    window: &Window,
    cursor: &CursorOptions,
) -> Aim {
    if click {
        Aim::Click(if cursor.grab_mode == CursorGrabMode::Locked {
            Some(Vec2::new(window.width(), window.height()) * 0.5)
        } else {
            window.cursor_position()
        })
    } else if cycling {
        Aim::Cycle {
            backwards: delta > 0. || keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
        }
    } else {
        Aim::Keep
    }
}

fn choose(visible: &[Candidate<'_>], current: Option<usize>, aim: Aim) -> Option<usize> {
    match aim {
        Aim::Click(point) => point.and_then(|point| {
            visible
                .iter()
                .enumerate()
                .filter(|(_, candidate)| candidate.point.distance(point) <= 42.)
                .min_by(|(_, a), (_, b)| {
                    a.point
                        .distance_squared(point)
                        .total_cmp(&b.point.distance_squared(point))
                })
                .map(|(index, _)| index)
        }),
        Aim::Cycle { backwards } if !visible.is_empty() => {
            let count = visible.len();
            Some(if backwards {
                (current.unwrap_or(0) + count - 1) % count
            } else {
                current.map_or(0, |index| (index + 1) % count)
            })
        }
        Aim::Cycle { .. } | Aim::Keep => current,
    }
}

fn attack_reason(
    distance: f32,
    attack_range: f32,
    stamina: u32,
    stamina_cost: u32,
    available: bool,
    key: char,
) -> String {
    if distance > attack_range {
        "Hors de portée".to_owned()
    } else if stamina < stamina_cost {
        "Endurance insuffisante".into()
    } else if !available {
        "Contact nécessaire".into()
    } else {
        format!("{key} · Attaquer")
    }
}

fn attack_available(ui: &NativeGameplayUi, id: EntityId) -> bool {
    ui.last_view.as_ref().is_some_and(|view| {
        view.actions
            .iter()
            .any(|(_, action)| matches!(action, GameAction::Attack { target } if *target == id))
    })
}

fn place_markers(
    marks: &mut Query<(&mut Node, &mut Text, &mut Visibility, Has<Ring>), With<Mark>>,
    point: Vec2,
    width: f32,
    target: Candidate<'_>,
    reason: &str,
) {
    for (mut node, mut text, mut visibility, ring) in marks.iter_mut() {
        *visibility = Visibility::Visible;
        node.left = Val::Px(
            (point.x - if ring { 16. } else { 112. })
                .clamp(0., (width - if ring { 36. } else { 234. }).max(0.)),
        );
        node.top = Val::Px((point.y - if ring { 21. } else { 95. }).max(0.));
        text.0 = if ring {
            "◎".to_owned()
        } else {
            format!(
                "▼ {}   ·   {} PV   ·   {:.1} m\n{}",
                target.name, target.vitality, target.distance, reason
            )
        };
    }
}

pub(super) fn spawn(mut commands: Commands, font: Res<UiFont>) {
    let ui_font = font.into_inner();
    for ring in [false, true] {
        let mut marker = commands.spawn((
            Mark,
            Visibility::Hidden,
            Text::new(""),
            TextFont {
                font: ui_font.0.clone(),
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
    let profile = doc.game_interface();
    let keys_for = profile.map_or(['T', 'X', 'F'], |p| p.combat_keys);
    let cycling = keys.just_pressed(combat_key(keys_for, 0))
        || (delta != 0. && keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]));
    let click = mouse.just_pressed(MouseButton::Left);
    if keys.just_pressed(combat_key(keys_for, 1)) {
        nav.enemy = None;
        return;
    }
    if nav.enemy.is_none() && !cycling && !click {
        return;
    }
    let sight = Sight {
        document: doc,
        state,
        runtime: &runtime,
        context,
        player,
        camera,
        transform,
        window,
        hero,
        range: profile.map_or(35., |p| f32::from(p.target_range_m)),
    };
    let mut visible = sight.candidates();
    visible.sort_by_key(|row| row.id);
    let current = nav
        .enemy
        .and_then(|id| visible.iter().position(|row| row.id == id));
    let chosen = choose(
        &visible,
        current,
        selection_intent(click, cycling, delta, &keys, window, cursor),
    );
    let Some(candidate) = chosen.and_then(|index| visible.get(index)) else {
        nav.enemy = None;
        return;
    };
    let Candidate {
        id,
        point,
        distance,
        ..
    } = *candidate;
    nav.enemy = Some(id);
    let available = attack_available(&ui, id);
    let reason = attack_reason(
        distance,
        doc.profile.attack_range_m,
        hero.stamina,
        doc.profile.attack_stamina_cost,
        available,
        keys_for[2],
    );
    place_markers(&mut marks, point, window.width(), *candidate, &reason);
    if !cycling
        && !click
        && available
        && hero.stamina >= doc.profile.attack_stamina_cost
        && keys.just_pressed(combat_key(keys_for, 2))
    {
        messages.write(NativeGameplayCommand::Action(GameAction::Attack {
            target: id,
        }));
    }
}
