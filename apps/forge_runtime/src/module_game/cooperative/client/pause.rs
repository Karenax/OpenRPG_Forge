//! Local pause overlay for a cooperative client.
//!
//! The overlay never pauses the authoritative simulation. It only takes local
//! input ownership; snapshots, remote players and server ticks continue.
use super::Client;
use crate::module_game::{
    graphics::{GraphicsUi, State},
    player_preferences::Settings,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use forge_engine::{
    PendingPlayerControlCommand, PlayerInputFocus, native_gameplay::NativeGameplayUi,
    player_controller::PlayerSettingsOverlay,
};

const ACTIONS: [PauseAction; 4] = [
    PauseAction::Resume,
    PauseAction::PlayerSettings,
    PauseAction::Graphics,
    PauseAction::Quit,
];

#[derive(Default)]
pub(super) struct Pause {
    pub(super) open: bool,
    focus: usize,
}

impl Pause {
    pub(super) fn open(&mut self) {
        self.open = true;
        self.focus = 0;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.focus = 0;
    }
}

#[derive(Component, Clone, Copy)]
pub(super) enum PauseAction {
    Resume,
    PlayerSettings,
    Graphics,
    Quit,
}

impl PauseAction {
    fn index(self) -> usize {
        match self {
            Self::Resume => 0,
            Self::PlayerSettings => 1,
            Self::Graphics => 2,
            Self::Quit => 3,
        }
    }
}

#[derive(Component)]
pub(super) struct PausePanel;

pub(super) fn spawn_panel(commands: &mut Commands, font: FontSource) {
    commands
        .spawn((
            PausePanel,
            Node {
                position_type: PositionType::Absolute,
                top: percent(10.0),
                left: percent(4.0),
                width: px(340.0),
                max_width: percent(44.0),
                max_height: percent(80.0),
                padding: UiRect::all(px(18.0)),
                border: UiRect::all(px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(10.0),
                ..default()
            },
            BorderColor::all(Color::srgb(0.56, 0.46, 0.29)),
            BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.97)),
            Visibility::Hidden,
            GlobalZIndex(10),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Pause"),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.85, 0.58)),
            ));
            panel.spawn((
                Text::new("Menu local · les autres joueurs continuent"),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.76, 0.83, 0.88)),
            ));
            for (label, action) in [
                ("Reprendre", PauseAction::Resume),
                ("Préférences joueur", PauseAction::PlayerSettings),
                ("Réglages graphiques", PauseAction::Graphics),
                ("Fermer la fenêtre", PauseAction::Quit),
            ] {
                pause_button(panel, label, action, &font);
            }
            panel.spawn((
                Text::new("Échap : reprendre · Tab ou flèches : naviguer"),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.76, 0.83, 0.88)),
            ));
        });
}

fn pause_button(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    label: &str,
    action: PauseAction,
    font: &FontSource,
) {
    parent
        .spawn((
            Button,
            bevy::ui::prelude::AccessibleLabel::new(label),
            action,
            Node {
                width: Val::Percent(100.0),
                min_height: px(36.0),
                padding: UiRect::all(px(10.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.09, 0.17, 0.19)),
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

#[derive(SystemParam)]
pub(super) struct PauseInput<'w, 's> {
    client: ResMut<'w, Client>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    graphics: Option<ResMut<'w, GraphicsUi>>,
    graphics_state: Option<Res<'w, State>>,
    preferences: Option<ResMut<'w, Settings>>,
    overlay: Option<ResMut<'w, PlayerSettingsOverlay>>,
    gameplay: Option<Res<'w, NativeGameplayUi>>,
    focus: ResMut<'w, PlayerInputFocus>,
    pending: ResMut<'w, PendingPlayerControlCommand>,
    exit: MessageWriter<'w, AppExit>,
    buttons: Query<'w, 's, (&'static PauseAction, &'static Interaction), Changed<Interaction>>,
}

pub(super) fn input(mut input: PauseInput) {
    if input.client.session_end.is_some() {
        input.client.pause.close();
    }
    let other_open = input
        .preferences
        .as_ref()
        .is_some_and(|settings| settings.open)
        || input
            .graphics
            .as_ref()
            .is_some_and(|graphics| graphics.open)
        || input
            .gameplay
            .as_ref()
            .is_some_and(|gameplay| gameplay.is_open());
    if other_open {
        input.client.pause.close();
        return;
    }

    if input.client.pause.open {
        if input.keys.just_pressed(KeyCode::F2) || input.keys.just_pressed(KeyCode::F3) {
            // Let the existing F2/F3 owner open its panel later in Update.
            input.client.pause.close();
            input.focus.0 = false;
            input.pending.cancel_input();
            return;
        }
        if input.keys.just_pressed(KeyCode::Escape) {
            input.client.pause.close();
            input.focus.0 = false;
            input.pending.cancel_input();
            return;
        }

        let mut action = keyboard_action(&input.keys, &mut input.client.pause);
        for (button, interaction) in &input.buttons {
            if *interaction == Interaction::Hovered {
                input.client.pause.focus = button.index();
            }
            if *interaction == Interaction::Pressed {
                action = Some(*button);
            }
        }
        if let Some(action) = action {
            dispatch(&mut input, action);
        }
        return;
    }

    if input.keys.just_pressed(KeyCode::Escape)
        && input.client.config.replay.is_none()
        && input.client.session_end.is_none()
        && input.client.is_admitted()
        && !input.client.story.blocks_movement()
        && !input.client.party.is_open()
        && !input.client.commerce.is_open()
        && !input
            .gameplay
            .as_ref()
            .is_some_and(|gameplay| gameplay.is_open())
    {
        input.client.pause.open();
        input.client.story.close();
        input.client.party.close();
        input.focus.0 = false;
        input.pending.cancel_input();
    }
}

fn keyboard_action(keys: &ButtonInput<KeyCode>, pause: &mut Pause) -> Option<PauseAction> {
    let backwards = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
        || keys.any_just_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::ArrowRight])
        || keys.just_pressed(KeyCode::Tab) && !backwards
    {
        pause.focus = (pause.focus + 1) % ACTIONS.len();
    }
    if keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::ArrowLeft])
        || keys.just_pressed(KeyCode::Tab) && backwards
    {
        pause.focus = (pause.focus + ACTIONS.len() - 1) % ACTIONS.len();
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        return ACTIONS.get(pause.focus).copied();
    }
    None
}

fn dispatch(input: &mut PauseInput, action: PauseAction) {
    match action {
        PauseAction::Resume => {
            input.client.pause.close();
            input.focus.0 = false;
            input.pending.cancel_input();
        }
        PauseAction::PlayerSettings => {
            if let Some(preferences) = input.preferences.as_deref_mut() {
                input.client.pause.close();
                input.client.story.close();
                input.client.party.close();
                preferences.open_menu();
                if let Some(overlay) = input.overlay.as_deref_mut() {
                    overlay.0 = true;
                }
                input.focus.0 = false;
                input.pending.cancel_input();
            }
        }
        PauseAction::Graphics => {
            if let (Some(graphics), Some(state)) = (
                input.graphics.as_deref_mut(),
                input.graphics_state.as_deref(),
            ) {
                input.client.pause.close();
                input.client.story.close();
                input.client.party.close();
                graphics.open_menu(state);
                input.focus.0 = false;
                input.pending.cancel_input();
            }
        }
        PauseAction::Quit => {
            input.exit.write(AppExit::Success);
        }
    }
}

pub(super) fn render(
    client: Res<Client>,
    mut panels: Query<&mut Visibility, With<PausePanel>>,
    mut buttons: Query<(&PauseAction, &mut BackgroundColor)>,
) {
    let visible = client.pause.open;
    for mut visibility in &mut panels {
        let wanted = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
    for (action, mut color) in &mut buttons {
        let wanted = if visible && action.index() == client.pause.focus {
            Color::srgb(0.20, 0.30, 0.30)
        } else {
            Color::srgb(0.09, 0.17, 0.19)
        };
        if color.0 != wanted {
            color.0 = wanted;
        }
    }
}
