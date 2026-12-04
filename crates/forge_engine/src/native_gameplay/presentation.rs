//! Bevy UI for normal authored commands. Range and LOS are still rechecked by simulation.
use super::{NativeGameplayCommand, NativeGameplayUi, storage::GameStorage};
use crate::{
    PlayerInputFocus,
    cell_streaming::{TerrainRetryUiStatus, retry_failed_terrain},
    gameplay::{GameplayRuntime, observe_character_target},
};
use bevy::{
    ecs::system::SystemParam,
    input::{
        keyboard::Key,
        mouse::{MouseScrollUnit, MouseWheel},
    },
    prelude::*,
    ui::UiGlobalTransform,
};
use bevy_rapier3d::prelude::{
    KinematicCharacterController, KinematicCharacterControllerOutput, QueryFilter, RapierContext,
    ReadRapierContext,
};
use forge_core::EntityId;
use forge_gameplay::{ActorRole, GameAction, GameSession, ObjectKind, QuestStatus};

mod cinematics;
mod temporal;

const PREPARING_GAME: &str = "Préparation de la partie…";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct GameView {
    summary: String,
    feedback: String,
    dialogues: Vec<(EntityId, String)>,
    pub(super) actions: Vec<(String, GameAction)>,
}
#[derive(Component)]
pub(super) struct Hud;
#[derive(Component)]
pub(super) struct Panel;
#[derive(Component)]
pub(super) struct ActionArea;
#[derive(Component)]
pub(super) struct RecoveryTerrainStatus;
#[derive(Component)]
pub(super) struct RecoveryTerrainRetry;
#[derive(Component, Clone, PartialEq)]
pub(super) enum PanelChoice {
    Command(NativeGameplayCommand),
    RetryTerrain,
}

#[derive(Default)]
pub(super) struct PanelFocus {
    choice: Option<PanelChoice>,
    revealed: Option<Entity>,
}

type PanelButtons<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static PanelChoice,
        Ref<'static, Interaction>,
        &'static Node,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static mut Outline,
    ),
>;

#[derive(SystemParam)]
pub(super) struct PanelControls<'w, 's> {
    buttons: PanelButtons<'w, 's>,
    storage: Option<Res<'w, GameStorage>>,
    action_area: Query<'w, 's, &'static Children, With<ActionArea>>,
    panel: Query<
        'w,
        's,
        (
            &'static Children,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static mut ScrollPosition,
        ),
        With<Panel>,
    >,
}

fn button_outline(focused: bool) -> Outline {
    let color = if focused {
        Color::srgb(0.95, 0.75, 0.42)
    } else {
        Color::NONE
    };
    Outline::new(Val::Px(2.0), Val::Px(-2.0), color)
}
#[derive(Resource, Default)]
pub(super) struct UiFont(FontSource);

pub(super) fn spawn(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = super::native_ui_font(&mut fonts);
    commands.insert_resource(UiFont(font.clone()));
    commands.spawn((
        Hud,
        Visibility::Visible,
        Text::new(PREPARING_GAME),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Px(17.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(48.0),
            left: Val::Px(22.0),
            max_width: Val::Percent(68.0),
            padding: UiRect::all(Val::Px(10.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.92)),
    ));
    commands.spawn((Panel, Visibility::Hidden,
        Node { position_type: PositionType::Absolute, top: Val::Px(90.0), left: Val::Px(22.0),
            width: Val::Px(510.0), max_height: Val::Percent(82.0), overflow: Overflow::scroll_y(),
            flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), padding: UiRect::all(Val::Px(18.0)), ..default() },
        BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.96)),
            ScrollPosition::default(),
    )).with_children(|panel| {
        panel.spawn((Text::new("PARTIE · G pour fermer"), TextFont { font: font.clone(), font_size: FontSize::Px(19.0), ..default() }, TextColor(Color::srgb(0.95, 0.75, 0.42))));
        panel.spawn((Text::new("Tab ou flèches pour naviguer · Entrée pour choisir"),
            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() },
            TextColor(Color::srgb(0.72, 0.78, 0.82))));
        panel.spawn((RecoveryTerrainStatus, Text::new(""),
            TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() },
            TextColor(Color::WHITE), Node { display: Display::None, ..default() }));
        panel.spawn((Button, RecoveryTerrainRetry, PanelChoice::RetryTerrain,
            bevy::ui::prelude::AccessibleLabel::new("Réessayer le terrain (R)"),
            Node { display: Display::None, padding: UiRect::all(Val::Px(10.0)), width: Val::Percent(100.0), ..default() },
            BackgroundColor(Color::srgb(0.09, 0.17, 0.19)), button_outline(false)))
            .with_child((Text::new("Réessayer le terrain (R)"),
                TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() }, TextColor(Color::WHITE)));
        panel.spawn((ActionArea, Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() }));
        button(panel, "Sauvegarder cette partie (F5)", NativeGameplayCommand::Save, &font);
        button(panel, "Reprendre au prochain lancement (F9)", NativeGameplayCommand::ResumeNextLaunch { allow_compatible_edits: false }, &font);
        button(panel, "Reprendre après des retouches compatibles", NativeGameplayCommand::ResumeNextLaunch { allow_compatible_edits: true }, &font);
        button(panel, "Nouvelle partie (conserver la sauvegarde)", NativeGameplayCommand::StartFresh, &font);
        button(panel, "Quitter le jeu", NativeGameplayCommand::Quit, &font);
        panel.spawn((Text::new("La reprise conserve la dernière sauvegarde. Fermez puis relancez le jeu après l’avoir demandée. Une nouvelle partie n’écrase rien avant votre sauvegarde explicite."),
            TextFont { font: font.clone(), font_size: FontSize::Px(14.0), ..default() }, TextColor(Color::srgb(0.72, 0.78, 0.82))));
    });
}

fn button(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    label: &str,
    command: NativeGameplayCommand,
    font: &FontSource,
) {
    parent
        .spawn((
            Button,
            PanelChoice::Command(command),
            bevy::ui::prelude::AccessibleLabel::new(label.to_owned()),
            Node {
                padding: UiRect::all(Val::Px(10.0)),
                width: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.09, 0.17, 0.19)),
            button_outline(false),
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "Bevy system parameters"
)]
pub(super) fn input(
    keys: Res<ButtonInput<KeyCode>>,
    logical_keys: Res<ButtonInput<Key>>,
    mut ui: ResMut<NativeGameplayUi>,
    mut messages: MessageWriter<NativeGameplayCommand>,
    mut focus: ResMut<PlayerInputFocus>,
    mut panel: PanelControls,
    mut selection: Local<PanelFocus>,
    graphics: Option<Res<super::NativeGraphicsStatus>>,
    terrain: Option<Res<TerrainRetryUiStatus>>,
    mut commands: Commands,
) {
    if graphics.as_ref().is_some_and(|status| status.menu_open) && ui.recovery.is_none() {
        focus.0 = false;
        *selection = PanelFocus::default();
        return;
    }
    if keys.just_pressed(KeyCode::KeyG) && ui.recovery.is_none() {
        ui.open = !ui.open;
    }
    if ui.recovery.is_some() {
        ui.open = true;
    }
    let can_retry =
        ui.recovery.is_some() && terrain.as_ref().is_some_and(|status| status.retryable);
    let choice = if ui.open {
        focus.0 = false;
        panel.choose(&keys, &logical_keys, &mut selection, can_retry)
    } else {
        *selection = PanelFocus::default();
        None
    };
    if can_retry && (keys.just_pressed(KeyCode::KeyR) || choice == Some(PanelChoice::RetryTerrain))
    {
        commands.queue(|world: &mut World| {
            let _ = retry_failed_terrain(world);
        });
        focus.0 = false;
        return;
    }
    if keys.just_pressed(KeyCode::F5) {
        messages.write(NativeGameplayCommand::Save);
    }
    if keys.just_pressed(KeyCode::F9) {
        messages.write(NativeGameplayCommand::ResumeNextLaunch {
            allow_compatible_edits: false,
        });
    }
    if let Some(PanelChoice::Command(command)) = choice {
        messages.write(command);
    }
}

impl PanelControls<'_, '_> {
    fn choose(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        logical_keys: &ButtonInput<Key>,
        focus: &mut PanelFocus,
        can_retry: bool,
    ) -> Option<PanelChoice> {
        let Ok((children, layout, transform, mut scroll)) = self.panel.single_mut() else {
            return None;
        };
        let mut order = Vec::new();
        for child in children.iter() {
            if let Ok(actions) = self.action_area.get(child) {
                order.extend(actions.iter());
            } else {
                order.push(child);
            }
        }
        let can_resume = self
            .storage
            .as_ref()
            .is_some_and(|storage| storage.has_saved_checkpoint());
        let choices: Vec<_> = order
            .into_iter()
            .filter_map(|entity| {
                let (_, choice, interaction, node, ..) = self.buttons.get(entity).ok()?;
                let available = match choice {
                    PanelChoice::RetryTerrain => can_retry,
                    PanelChoice::Command(NativeGameplayCommand::ResumeNextLaunch { .. }) => {
                        can_resume
                    }
                    PanelChoice::Command(_) => true,
                };
                (node.display != Display::None && available).then(|| {
                    (
                        entity,
                        choice.clone(),
                        interaction.is_changed() && *interaction == Interaction::Pressed,
                    )
                })
            })
            .collect();
        if choices.is_empty() {
            *focus = PanelFocus::default();
            return None;
        }
        let current = focus
            .choice
            .as_ref()
            .and_then(|choice| choices.iter().position(|(_, item, _)| item == choice))
            .unwrap_or(0);
        // A complete Shift+Tab chord can arrive between two game updates.
        let shift_keys = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
        let shift = keys.any_pressed(shift_keys) || keys.any_just_pressed(shift_keys);
        let tab = keys.just_pressed(KeyCode::Tab);
        // Windows can report a navigation arrow at a numpad position.
        let down =
            keys.just_pressed(KeyCode::ArrowDown) || logical_keys.just_pressed(Key::ArrowDown);
        let up = keys.just_pressed(KeyCode::ArrowUp) || logical_keys.just_pressed(Key::ArrowUp);
        let next = if down || tab && !shift {
            (current + 1) % choices.len()
        } else if up || tab && shift {
            (current + choices.len() - 1) % choices.len()
        } else {
            current
        };
        let clicked = choices.iter().position(|(_, _, pressed)| *pressed);
        let (entity, choice, _) = &choices[clicked.unwrap_or(next)];
        focus.choice = Some(choice.clone());
        for (candidate, _, _, _, _, _, mut outline) in &mut self.buttons {
            outline.set_if_neq(button_outline(candidate == *entity));
        }
        if clicked.is_some() {
            focus.revealed = Some(*entity);
        } else if focus.revealed != Some(*entity)
            && let Ok((_, _, _, _, button, button_transform, _)) = self.buttons.get(*entity)
            && button.size().y > 0.0
            && layout.size().y > 0.0
        {
            let top = transform.translation.y - layout.size().y * 0.5;
            let bottom = transform.translation.y + layout.size().y * 0.5;
            let button_top = button_transform.translation.y - button.size().y * 0.5;
            let button_bottom = button_transform.translation.y + button.size().y * 0.5;
            let offset = if button_top < top {
                button_top - top
            } else {
                (button_bottom - bottom).max(0.0)
            };
            let scale = layout.inverse_scale_factor();
            let maximum =
                (layout.content_size().y - layout.size().y + layout.scrollbar_size.y).max(0.0);
            scroll.y = ((layout.scroll_position.y + offset) * scale).clamp(0.0, maximum * scale);
            focus.revealed = Some(*entity);
        }
        (clicked.is_some() || keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]))
            .then(|| choice.clone())
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
pub(super) fn scroll(
    mut wheel: MessageReader<MouseWheel>,
    ui: Res<NativeGameplayUi>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<Panel>>,
) {
    let delta: f32 = wheel
        .read()
        .map(|event| {
            event.y
                * match event.unit {
                    MouseScrollUnit::Line => 42.0,
                    MouseScrollUnit::Pixel => 1.0,
                }
        })
        .sum();
    if !ui.open || delta == 0.0 {
        return;
    }
    for (mut position, layout) in &mut panels {
        let scale = layout.inverse_scale_factor();
        let max_physical =
            (layout.content_size().y - layout.size().y + layout.scrollbar_size.y).max(0.0);
        position.y = (layout.scroll_position.y * scale - delta).clamp(0.0, max_physical * scale);
    }
}

type HudQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut Visibility),
    (With<Hud>, Without<Panel>, Without<RecoveryTerrainStatus>),
>;

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "One native view reads simulation and current Rapier visibility; UI never fabricates observations"
)]
pub(super) fn refresh(
    mut commands: Commands,
    runtime: Res<GameplayRuntime>,
    mut ui: ResMut<NativeGameplayUi>,
    storage: Res<GameStorage>,
    font: Res<UiFont>,
    rapier: ReadRapierContext,
    player: Query<
        (
            Entity,
            &KinematicCharacterController,
            Option<&KinematicCharacterControllerOutput>,
        ),
        With<crate::ForgePlayerCharacter>,
    >,
    mut hud: HudQuery,
    mut panels: Query<&mut Visibility, With<Panel>>,
    area: Query<(Entity, Option<&Children>), With<ActionArea>>,
    mut session_buttons: Query<
        (&PanelChoice, &mut Node),
        (
            Without<RecoveryTerrainRetry>,
            Without<RecoveryTerrainStatus>,
        ),
    >,
    terrain: Option<Res<TerrainRetryUiStatus>>,
    mut terrain_text: Query<
        (&mut Text, &mut Node),
        (
            With<RecoveryTerrainStatus>,
            Without<Hud>,
            Without<PanelChoice>,
            Without<RecoveryTerrainRetry>,
        ),
    >,
    mut retry_buttons: Query<
        &mut Node,
        (With<RecoveryTerrainRetry>, Without<RecoveryTerrainStatus>),
    >,
) {
    let mut view = game_view(runtime.session());
    view.feedback = format!(
        "{}\n{}",
        ui.feedback,
        runtime.error().unwrap_or(runtime.feedback())
    );
    let context = rapier.single().ok();
    let player = player.single().ok();
    filter_visibility(&mut view, &runtime, context.as_ref(), player);
    let can_resume = storage.has_saved_checkpoint();
    refresh_panels(&ui, can_resume, &mut session_buttons, &mut panels);
    let terrain = terrain
        .as_deref()
        .filter(|status| ui.recovery.is_some() && status.failed);
    for (mut text, mut node) in &mut terrain_text {
        node.display = if terrain.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        text.0 = if terrain.is_some_and(|status| status.waiting) {
            "Vérification du terrain en cours. Si la partie reste bloquée, fermez puis relancez le jeu. La progression non sauvegardée peut être perdue.".into()
        } else if terrain.is_some_and(|status| status.retryable) {
            "La partie est en pause. Le terrain n’a pas pu être chargé.".into()
        } else {
            "La partie est en pause. Le terrain ne peut pas être repris ici. Fermez puis relancez le jeu. La progression non sauvegardée peut être perdue.".into()
        };
    }
    for mut node in &mut retry_buttons {
        node.display = if terrain.is_some_and(|status| status.retryable) {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let Ok((mut text, mut visibility)) = hud.single_mut() {
        *visibility = if ui.open {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        let next = readiness_caption(runtime.is_ready(), runtime.error().is_some()).map_or_else(
            || {
                let shortcuts = if can_resume {
                    "G : actions et dialogue · F5 : sauvegarder · F9 : reprise"
                } else {
                    "G : actions et dialogue · F5 : sauvegarder"
                };
                format!(
                    "{}\n{}\n{}\n{shortcuts}",
                    view.summary,
                    ui.feedback,
                    runtime.feedback()
                )
            },
            str::to_owned,
        );
        if text.0 != next {
            text.0 = next;
        }
    }
    if ui.last_view.as_ref() == Some(&view) {
        return;
    }
    let Ok((area, children)) = area.single() else {
        return;
    };
    if let Some(children) = children {
        for child in children.iter() {
            commands.entity(child).despawn();
        }
    }
    render_actions(&mut commands, area, &view, &font.0);
    ui.last_view = Some(view);
}

fn readiness_caption(ready: bool, failed: bool) -> Option<&'static str> {
    if failed {
        Some("La partie s’est arrêtée. Consultez le journal du jeu avant de relancer.")
    } else if ready {
        None
    } else {
        Some(PREPARING_GAME)
    }
}

fn filter_visibility(
    view: &mut GameView,
    runtime: &GameplayRuntime,
    context: Option<&RapierContext>,
    player: Option<(
        Entity,
        &KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
) {
    // Only current range-qualified, visible actions are shown. The gameplay adapter
    // independently rechecks LOS/contact/water when it executes each queued request.
    let visible_target = |id| {
        runtime.is_ready()
            && context.zip(player).is_some_and(|(context, (player, ..))| {
                let state = runtime.session().state();
                let origin = state.actors[&runtime.session().document().player].position;
                let destination = state
                    .actors
                    .get(&id)
                    .map(|actor| actor.position)
                    .or_else(|| state.objects.get(&id).map(|object| object.position));
                destination.is_some_and(|destination| {
                    let origin = Vec3::new(origin.x, origin.y, origin.z);
                    let delta = Vec3::new(destination.x, destination.y, destination.z) - origin;
                    let distance = delta.length();
                    distance <= 0.001
                        || context
                            .cast_ray(
                                origin,
                                delta / distance,
                                distance,
                                true,
                                QueryFilter::default().exclude_collider(player),
                            )
                            .is_none_or(|(hit, _)| runtime.entities.get(&id).copied() == Some(hit))
                })
            })
    };
    view.actions.retain(|(_, action)| {
        if !runtime.is_ready() || runtime.has_queued_actions() {
            return false;
        }
        match action {
            GameAction::Attack { target } => {
                context
                    .zip(player)
                    .is_some_and(|(context, (player, controller, output))| {
                        let Some((&enemy, actor)) = runtime
                            .entities
                            .get(target)
                            .zip(runtime.session().state().actors.get(target))
                        else {
                            return false;
                        };
                        let position = actor.position;
                        let observation = observe_character_target(
                            context,
                            player,
                            enemy,
                            Vec3::new(position.x, position.y, position.z),
                            controller,
                            output,
                        );
                        observation.line_of_sight && observation.confirmed_contact
                    })
            }
            _ => target(action).is_none_or(&visible_target),
        }
    });
    view.dialogues
        .retain(|(speaker, _)| visible_target(*speaker));
}
#[allow(
    clippy::type_complexity,
    reason = "Disjoint Bevy recovery control filters"
)]
fn refresh_panels(
    ui: &NativeGameplayUi,
    can_resume: bool,
    session_buttons: &mut Query<
        (&PanelChoice, &mut Node),
        (
            Without<RecoveryTerrainRetry>,
            Without<RecoveryTerrainStatus>,
        ),
    >,
    panels: &mut Query<&mut Visibility, With<Panel>>,
) {
    for (choice, mut node) in session_buttons.iter_mut() {
        let available = match choice {
            PanelChoice::Command(NativeGameplayCommand::StartFresh) => ui.recovery.is_some(),
            PanelChoice::Command(NativeGameplayCommand::ResumeNextLaunch { .. }) => can_resume,
            _ => continue,
        };
        let display = if available {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut visibility in panels.iter_mut() {
        visibility.set_if_neq(if ui.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}
fn render_actions(commands: &mut Commands, area: Entity, view: &GameView, font: &FontSource) {
    commands.entity(area).with_children(|parent| {
        parent.spawn((
            Text::new(format!(
                "{}\n{}\n{}",
                view.summary,
                view.feedback,
                view.dialogues
                    .iter()
                    .map(|(_, text)| text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            )),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
        if view.actions.is_empty() {
            parent.spawn((
                Text::new("Approchez une cible visible pour interagir."),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.73, 0.78, 0.82)),
            ));
        }
        for (label, action) in &view.actions {
            button(
                parent,
                label,
                NativeGameplayCommand::Action(action.clone()),
                font,
            );
        }
    });
}

pub(super) fn target(action: &GameAction) -> Option<EntityId> {
    Some(match *action {
        GameAction::UseAbility { target, .. } | GameAction::Attack { target } => target,
        GameAction::CancelEffect { .. }
        | GameAction::RunScript { .. }
        | GameAction::StartCinematic { .. }
        | GameAction::SkipCinematic
        | GameAction::InterruptCinematic => return None,
        GameAction::ChooseDialogue { speaker, .. } => speaker,
        GameAction::Pickup { object }
        | GameAction::TransferItem { object, .. }
        | GameAction::SetContainerLocked { object, .. }
        | GameAction::SetDoor { object, .. }
        | GameAction::Push { object, .. }
        | GameAction::Throw { object, .. }
        | GameAction::Ignite { object }
        | GameAction::Extinguish { object } => object,
    })
}

pub(super) fn game_view(session: &GameSession) -> GameView {
    let document = session.document();
    let state = session.state();
    let player = &state.actors[&document.player];
    let inventory = player
        .inventory
        .iter()
        .map(|(id, quantity)| {
            format!(
                "{} × {quantity}",
                document
                    .item(*id)
                    .map_or("Objet", |item| item.name.as_str())
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let quests = session
        .quest_journal()
        .into_iter()
        .map(|quest| {
            format!(
                "{} : {}{}",
                quest.name,
                quest_status_label(quest.status),
                if document.quest_flow(quest.quest).is_some() {
                    format!(" · {}", quest.text)
                } else {
                    String::new()
                }
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let mut view = GameView {
        summary: format!(
            "Vitalité {} · Endurance {}\nInventaire : {}\nQuêtes : {}",
            player.vitality,
            player.stamina,
            if inventory.is_empty() {
                "vide"
            } else {
                &inventory
            },
            if quests.is_empty() { "aucune" } else { &quests }
        ),
        ..default()
    };
    actor_actions(session, &mut view);
    object_actions(session, &mut view);
    temporal::append(session, &mut view);
    cinematics::append(session, &mut view);
    view
}
fn actor_actions(session: &GameSession, view: &mut GameView) {
    let document = session.document();
    let state = session.state();
    let player = &state.actors[&document.player];
    for actor in &document.actors {
        if actor.id == document.player
            || !state.actors[&actor.id].active
            || state.actors[&actor.id].vitality == 0
        {
            continue;
        }
        if let Ok(dialogue) = session.dialogue_view(document.player, actor.id) {
            view.dialogues
                .push((actor.id, format!("{} : {}", actor.name, dialogue.text)));
            view.actions
                .extend(dialogue.choices.into_iter().map(|choice| {
                    (
                        choice.text,
                        GameAction::ChooseDialogue {
                            speaker: actor.id,
                            node: dialogue.node,
                            choice: choice.id,
                        },
                    )
                }));
        }
        if actor.role == ActorRole::Enemy
            && player.stamina >= document.profile.attack_stamina_cost
            && distance_squared(player.position, state.actors[&actor.id].position)
                <= document.profile.attack_range_m.powi(2)
        {
            view.actions.push((
                format!("Frapper {}", actor.name),
                GameAction::Attack { target: actor.id },
            ));
        }
    }
}
fn object_actions(session: &GameSession, view: &mut GameView) {
    let document = session.document();
    let state = session.state();
    let player = &state.actors[&document.player];
    for object in &document.objects {
        let current = &state.objects[&object.id];
        if current.consumed
            || current.destroyed
            || distance_squared(player.position, current.position)
                > document.profile.interaction_range_m.powi(2)
        {
            continue;
        }
        match object.kind {
            ObjectKind::Pickup { .. } => view.actions.push((
                format!("Ramasser {}", object.name),
                GameAction::Pickup { object: object.id },
            )),
            ObjectKind::Door { .. } => view.actions.push((
                format!(
                    "{} {}",
                    if current.open { "Fermer" } else { "Ouvrir" },
                    object.name
                ),
                GameAction::SetDoor {
                    object: object.id,
                    open: !current.open,
                },
            )),
            ObjectKind::Container { .. } => {
                if let Some(summary) = session.container_summary(object.id) {
                    view.summary.push('\n');
                    view.summary.push_str(&summary);
                }
                for action in session.container_transfer_requests(document.player, object.id) {
                    if let Some(label) = session.container_action_label(&action) {
                        view.actions.push((label, action));
                    }
                }
            }
            ObjectKind::Prop => (),
        }
        let delta = Vec3::new(
            current.position.x - player.position.x,
            0.0,
            current.position.z - player.position.z,
        )
        .normalize_or_zero();
        let impulse = |speed: f32, up: f32| {
            forge_core::Vec3::new(
                delta.x * object.physics.mass_kg * speed,
                object.physics.mass_kg * up,
                delta.z * object.physics.mass_kg * speed,
            )
        };
        if object.physics.pushable {
            view.actions.push((
                format!("Pousser {}", object.name),
                GameAction::Push {
                    object: object.id,
                    impulse: impulse(2.0, 0.0),
                },
            ));
        }
        if object.physics.throwable {
            view.actions.push((
                format!("Lancer {}", object.name),
                GameAction::Throw {
                    object: object.id,
                    impulse: impulse(5.0, 3.0),
                },
            ));
        }
        if object.physics.flammable {
            view.actions.push((
                format!(
                    "{} {}",
                    if current.burning {
                        "Éteindre"
                    } else {
                        "Allumer"
                    },
                    object.name
                ),
                if current.burning {
                    GameAction::Extinguish { object: object.id }
                } else {
                    GameAction::Ignite { object: object.id }
                },
            ));
        }
    }
}
fn distance_squared(a: forge_core::Vec3, b: forge_core::Vec3) -> f32 {
    (a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)
}
fn quest_status_label(status: QuestStatus) -> &'static str {
    status.label()
}

#[cfg(test)]
mod terrain_retry_tests {
    use super::*;
    use crate::native_gameplay::{NativeGameplayUi, NativeGraphicsStatus};
    use forge_project::VisualQualityTier;

    #[test]
    fn hud_distinguishes_preparation_ready_and_failure() {
        assert_eq!(readiness_caption(false, false), Some(PREPARING_GAME));
        assert_eq!(readiness_caption(true, false), None);
        for ready in [false, true] {
            let caption = readiness_caption(ready, true).expect("game failure has a caption");
            assert!(caption.contains("journal du jeu"));
            assert_ne!(caption, PREPARING_GAME);
        }
    }

    #[test]
    fn native_ui_reuses_the_bundled_font() {
        let mut fonts = Assets::<Font>::default();
        let first = super::super::native_ui_font(&mut fonts);
        let second = super::super::native_ui_font(&mut fonts);
        let (FontSource::Handle(first), FontSource::Handle(second)) = (first, second) else {
            panic!("native UI font missing");
        };
        assert_eq!(first, second);
        assert!(fonts.contains(first.id()));
        assert_eq!(fonts.len(), 1);
    }

    #[test]
    fn unreadable_primary_uses_the_bundled_french_fallback() {
        let (_, fallback) = super::super::choose_native_ui_font(b"font unavailable");
        assert_eq!(
            fallback.data.as_ref(),
            include_bytes!("../../assets/fonts/FiraMono-Medium.ttf")
        );
        let mut font_context = bevy::text::FontCx::default();
        assert!(
            !font_context
                .collection
                .register_fonts(fallback.data, None)
                .is_empty()
        );
    }

    #[test]
    fn attack_choice_requires_current_contact_and_visibility() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy_rapier3d::prelude::{Collider, NoUserData, RapierPhysicsPlugin};

        for (separation, blocked, expected) in [
            (1.75, false, false),
            (0.68, false, true),
            (0.68, true, false),
        ] {
            let (_, mut document) = super::super::tests::fixture();
            let player_id = document.player;
            let enemy_id = EntityId::deterministic("native/menu-enemy");
            let mut enemy = document.actors[0].clone();
            enemy.id = enemy_id;
            enemy.role = ActorRole::Enemy;
            enemy.position.x = separation;
            document.actors.push(enemy);
            let mut runtime = GameplayRuntime::new(
                document,
                forge_core::ContentHash::from_bytes([4; 32]),
                None,
                false,
            )
            .unwrap();
            runtime.set_enabled(true);

            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                TransformPlugin,
                RapierPhysicsPlugin::<NoUserData>::default(),
            ));
            let world = app.world_mut();
            let player = world
                .spawn((Collider::ball(0.35), Transform::from_xyz(0.0, 1.0, 0.0)))
                .id();
            let enemy = world
                .spawn((
                    Collider::ball(0.35),
                    Transform::from_xyz(separation, 1.0, 0.0),
                ))
                .id();
            if blocked {
                world.spawn((
                    Collider::cuboid(0.04, 0.5, 0.5),
                    Transform::from_xyz(separation * 0.5, 1.0, 0.0),
                ));
            }
            runtime.entities.insert(player_id, player);
            runtime.entities.insert(enemy_id, enemy);
            app.insert_resource(runtime);
            app.update();
            app.update();

            let available = app
                .world_mut()
                .run_system_once(
                    move |rapier: ReadRapierContext, runtime: Res<GameplayRuntime>| {
                        let action = GameAction::Attack { target: enemy_id };
                        let mut view = game_view(runtime.session());
                        assert!(
                            view.actions
                                .iter()
                                .any(|(_, candidate)| *candidate == action)
                        );
                        let context = rapier.single().unwrap();
                        let controller = KinematicCharacterController::default();
                        filter_visibility(
                            &mut view,
                            &runtime,
                            Some(&context),
                            Some((player, &controller, None)),
                        );
                        view.actions
                            .iter()
                            .any(|(_, candidate)| *candidate == action)
                    },
                )
                .unwrap();
            assert_eq!(
                available, expected,
                "separation={separation}, blocked={blocked}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Both input paths exercise the same visible panel and choices."
    )]
    fn keyboard_and_pointer_use_the_same_visible_panel_choices() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .insert_resource(NativeGameplayUi {
                open: false,
                feedback: String::new(),
                last_view: None,
                recovery: None,
            })
            .insert_resource(PlayerInputFocus(true))
            .add_message::<NativeGameplayCommand>()
            .add_systems(Update, input);
        let mut save = None;
        app.world_mut()
            .spawn((Panel, Node::default(), ScrollPosition::default()))
            .with_children(|panel| {
                save = Some(
                    panel
                        .spawn((
                            Button,
                            PanelChoice::Command(NativeGameplayCommand::Save),
                            button_outline(false),
                        ))
                        .id(),
                );
                panel.spawn((
                    Button,
                    PanelChoice::Command(NativeGameplayCommand::StartFresh),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    button_outline(false),
                ));
                panel.spawn((
                    Button,
                    PanelChoice::Command(NativeGameplayCommand::Quit),
                    button_outline(false),
                ));
                panel.spawn((
                    Button,
                    PanelChoice::Command(NativeGameplayCommand::Action(GameAction::SkipCinematic)),
                    button_outline(false),
                ));
                panel.spawn((
                    Button,
                    PanelChoice::Command(NativeGameplayCommand::ResumeNextLaunch {
                        allow_compatible_edits: false,
                    }),
                    button_outline(false),
                ));
            });

        assert!(press(&mut app, &[KeyCode::KeyG]).is_empty());
        assert!(!app.world().resource::<PlayerInputFocus>().0);
        assert!(press(&mut app, &[KeyCode::Tab]).is_empty());
        assert_eq!(
            press(&mut app, &[KeyCode::Enter, KeyCode::Space]),
            [NativeGameplayCommand::Quit]
        );
        assert!(
            press_and_release(
                &mut app,
                &[KeyCode::ShiftLeft, KeyCode::Tab],
                &[KeyCode::Tab, KeyCode::ShiftLeft],
            )
            .is_empty()
        );
        assert_eq!(
            press(&mut app, &[KeyCode::Space]),
            [NativeGameplayCommand::Save]
        );
        assert!(press(&mut app, &[KeyCode::ArrowDown]).is_empty());
        assert!(press(&mut app, &[KeyCode::Tab]).is_empty());
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Action(GameAction::SkipCinematic)]
        );
        assert!(press(&mut app, &[KeyCode::ArrowDown]).is_empty());
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Save]
        );
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .press(Key::ArrowUp);
        assert!(press(&mut app, &[KeyCode::ArrowUp]).is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .reset_all();
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Action(GameAction::SkipCinematic)]
        );
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .press(Key::ArrowDown);
        assert!(press(&mut app, &[KeyCode::Numpad2]).is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .reset_all();
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Save]
        );

        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .press(Key::Character("8".into()));
        assert!(press(&mut app, &[KeyCode::Numpad8]).is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .reset_all();
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Save]
        );

        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .press(Key::ArrowUp);
        assert!(press(&mut app, &[KeyCode::Numpad8]).is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .reset_all();
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Action(GameAction::SkipCinematic)]
        );
        app.world_mut()
            .entity_mut(save.expect("save button"))
            .insert(Interaction::Pressed);
        assert_eq!(press(&mut app, &[]), [NativeGameplayCommand::Save]);
        assert!(press(&mut app, &[]).is_empty());
        assert!(press(&mut app, &[KeyCode::KeyG, KeyCode::Enter]).is_empty());
        assert!(!app.world().resource::<NativeGameplayUi>().is_open());
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "The scroll position remains untouched or reaches exact pixel offsets and bounds."
    )]
    fn wheel_scroll_respects_panel_visibility_and_content_bounds() {
        let mut app = App::new();
        app.insert_resource(NativeGameplayUi {
            open: false,
            feedback: String::new(),
            last_view: None,
            recovery: None,
        })
        .add_message::<MouseWheel>()
        .add_systems(Update, scroll);
        let window = app.world_mut().spawn_empty().id();
        let panel = app
            .world_mut()
            .spawn((
                Panel,
                ScrollPosition::default(),
                ComputedNode {
                    size: Vec2::new(510.0, 200.0),
                    content_size: Vec2::new(510.0, 350.0),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
            ))
            .id();
        let wheel = |app: &mut App, unit, y| {
            app.world_mut()
                .resource_mut::<Messages<MouseWheel>>()
                .write(MouseWheel {
                    unit,
                    x: 0.0,
                    y,
                    window,
                    phase: bevy::input::touch::TouchPhase::Moved,
                });
            app.update();
            app.world().get::<ScrollPosition>(panel).unwrap().y
        };

        assert_eq!(wheel(&mut app, MouseScrollUnit::Line, -1.0), 0.0);
        app.world_mut().resource_mut::<NativeGameplayUi>().open = true;
        assert_eq!(wheel(&mut app, MouseScrollUnit::Line, -1.0), 42.0);
        assert_eq!(wheel(&mut app, MouseScrollUnit::Pixel, -500.0), 150.0);
        app.world_mut()
            .get_mut::<ComputedNode>(panel)
            .unwrap()
            .scroll_position
            .y = 150.0;
        assert_eq!(wheel(&mut app, MouseScrollUnit::Pixel, 500.0), 0.0);
    }

    fn press(app: &mut App, pressed: &[KeyCode]) -> Vec<NativeGameplayCommand> {
        press_and_release(app, pressed, &[])
    }

    fn press_and_release(
        app: &mut App,
        pressed: &[KeyCode],
        released: &[KeyCode],
    ) -> Vec<NativeGameplayCommand> {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        for key in pressed {
            keys.press(*key);
        }
        for key in released {
            keys.release(*key);
        }
        app.update();
        app.world_mut()
            .resource_mut::<Messages<NativeGameplayCommand>>()
            .drain()
            .collect()
    }

    #[test]
    fn recovery_keeps_its_commands_while_the_graphics_panel_is_open() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .insert_resource(NativeGameplayUi {
                open: true,
                feedback: String::new(),
                last_view: None,
                recovery: Some("saved party requires a choice".into()),
            })
            .insert_resource(PlayerInputFocus(true))
            .insert_resource(TerrainRetryUiStatus {
                failed: true,
                retryable: true,
                waiting: false,
                request_queued: false,
            })
            .insert_resource(NativeGraphicsStatus {
                request_sequence: 1,
                requested: VisualQualityTier::High,
                applied: None,
                persisted: None,
                menu_open: true,
                ready: false,
                error: None,
            })
            .add_message::<NativeGameplayCommand>()
            .add_systems(Update, input);
        // A stale terrain retry is safely refused; recovery and its saved-party choice remain.
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyR);
        keys.press(KeyCode::F9);
        app.update();
        assert!(app.world().resource::<NativeGameplayUi>().is_recovering());
        assert!(
            app.world_mut()
                .resource_mut::<Messages<NativeGameplayCommand>>()
                .drain()
                .next()
                .is_none()
        );
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(KeyCode::F9);
        app.update();
        assert!(matches!(
            app.world_mut()
                .resource_mut::<Messages<NativeGameplayCommand>>()
                .drain()
                .next(),
            Some(NativeGameplayCommand::ResumeNextLaunch {
                allow_compatible_edits: false
            })
        ));
        assert!(app.world().resource::<NativeGameplayUi>().is_recovering());
    }
}
