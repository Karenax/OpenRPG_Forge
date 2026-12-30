use super::{
    State,
    policy::{TIERS, label},
};
use bevy::ecs::{change_detection::Tick, system::SystemParam};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use forge_engine::{
    PendingPlayerControlCommand, PlayerInputFocus,
    cell_streaming::{
        CellStreamingObserver, CellStreamingStats, PlayerCellStreamingStatus,
        TerrainRetryAvailability, TerrainRetryUiStatus, retry_failed_terrain,
        terrain_retry_availability,
    },
    gameplay::GameplayRuntime,
    native_gameplay::{NativeGameplayUi, NativeGraphicsCommand},
    source_graphics::{Control, Settings},
};
use forge_project::VisualQualityTier;

const CONTROLS_PER_PAGE: usize = 4;
const CONTROL_PAGES: usize = Control::ALL.len() / CONTROLS_PER_PAGE;

use forge_engine::native_gameplay::nautical::chrome::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TerrainNotice {
    #[default]
    None,
    Retryable,
    Unavailable,
    Waiting,
}

/// Last display acknowledged as ready, retained for recovery after a refused trial.
#[derive(Clone, Copy)]
struct AppliedSettings {
    tier: VisualQualityTier,
    settings: Settings,
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "The menu, input and terrain retry track independent UI state"
)]
#[derive(Resource)]
pub struct GraphicsUi {
    pub open: bool,
    pub consumed_pointer: bool,
    selected: VisualQualityTier,
    draft: Option<Settings>,
    advanced: bool,
    page: usize,
    pub(super) focus: usize,
    pub(super) terrain: TerrainNotice,
    seen_terrain_error: Option<(String, u64)>,
    saw_stream_error: bool,
    awaiting_player_tick: Option<Tick>,
    pub(super) retrying: bool,
    retry_grace: bool,
    applied: Option<AppliedSettings>,
    restore_available: bool,
}
impl GraphicsUi {
    pub fn new(selected: VisualQualityTier, open: bool) -> Self {
        Self {
            open,
            consumed_pointer: false,
            selected,
            draft: None,
            advanced: false,
            page: 0,
            focus: 0,
            terrain: TerrainNotice::None,
            seen_terrain_error: None,
            saw_stream_error: false,
            awaiting_player_tick: None,
            retrying: false,
            retry_grace: false,
            applied: None,
            restore_available: false,
        }
    }

    /// Open the same graphics dialog from the cooperative pause menu.
    pub(in crate::module_game) fn open_menu(&mut self, state: &State) {
        self.selected = state.requested;
        self.draft = state
            .policy
            .resolve(state.requested, state.requested_custom)
            .ok()
            .map(|effective| effective.settings);
        self.advanced = false;
        self.page = 0;
        self.focus = TIERS
            .iter()
            .position(|tier| *tier == self.selected)
            .unwrap_or(0);
        self.open = true;
        self.consumed_pointer = true;
        self.capture_applied(state);
    }

    fn capture_applied(&mut self, state: &State) {
        if state.error.is_some() || !state.ready || state.applied != Some(state.requested) {
            return;
        }
        if let Ok(effective) = state
            .policy
            .resolve(state.requested, state.requested_custom)
        {
            self.applied = Some(AppliedSettings {
                tier: state.requested,
                settings: effective.settings,
            });
        }
    }
}
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GraphicsUiInput;
#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct Status;
#[derive(Component)]
pub(super) struct Title;
#[derive(Component)]
pub(super) struct TerrainStatus;
#[derive(Component)]
pub(super) struct ScrollPanel;
#[derive(Component)]
pub(super) struct Ornament;
#[derive(Component)]
pub(super) enum Section {
    Profiles,
    Advanced,
    ControlRow(usize),
}
#[derive(Component)]
pub(super) struct PageLabel;
#[derive(Component)]
pub(super) struct ControlValue(usize);
#[derive(Component, Clone, Copy)]
pub(super) enum Action {
    Choose(usize),
    Apply,
    Close,
    RetryTerrain,
    Advanced,
    PreviousPage,
    NextPage,
    Adjust(usize, bool),
    Restore,
}
impl Action {
    fn index(self) -> usize {
        match self {
            Self::Choose(index) => index,
            Self::Apply => 4,
            Self::Close => 5,
            Self::RetryTerrain => 6,
            Self::Advanced => 7,
            Self::PreviousPage => 8,
            Self::NextPage => 9,
            Self::Adjust(index, increase) => {
                10 + (index % CONTROLS_PER_PAGE) * 2 + usize::from(increase)
            }
            Self::Restore => 18,
        }
    }
}

/// Observe the shared failure before publishing the graphics menu state.
/// The raw diagnostic is kept only for deduplication, never rendered.
pub(super) fn sync_terrain(world: &mut World) {
    let retry = terrain_retry_availability(world);
    let stream_error = world
        .get_resource::<CellStreamingStats>()
        .and_then(|stats| stats.last_error.clone());
    let player = world.get_resource_ref::<PlayerCellStreamingStatus>();
    let player_ready = player.as_ref().map(|status| status.ready);
    let player_tick = player.as_ref().map(DetectChanges::last_changed);
    let error = stream_error
        .clone()
        .or_else(|| player.and_then(|status| status.error.clone()));
    let sequence = world
        .get_resource::<CellStreamingObserver>()
        .map_or(0, |observer| observer.retry_sequence);
    let recovering = world
        .get_resource::<NativeGameplayUi>()
        .is_some_and(NativeGameplayUi::is_recovering);
    let queued = world
        .get_resource::<TerrainRetryUiStatus>()
        .is_some_and(|status| status.request_queued);
    let mut ui = world.resource_mut::<GraphicsUi>();
    if stream_error.is_some() {
        ui.saw_stream_error = true;
        ui.awaiting_player_tick = None;
    } else if ui.saw_stream_error {
        // Update can admit a retry after the previous FixedUpdate.  A stale player
        // error is not a fresh refusal until the guard has run again.
        ui.saw_stream_error = false;
        ui.awaiting_player_tick = player_tick;
    }
    let awaiting_player = ui
        .awaiting_player_tick
        .is_some_and(|old| Some(old) == player_tick);
    if ui.awaiting_player_tick.is_some() && !awaiting_player {
        ui.awaiting_player_tick = None;
    }
    if queued {
        ui.retrying = true;
        ui.retry_grace = true;
    }
    let mut notice = match retry {
        TerrainRetryAvailability::NoFailure if error.is_none() => {
            if ui.terrain == TerrainNotice::None || player_ready == Some(true) {
                TerrainNotice::None
            } else if player_ready == Some(false) {
                // Admission is not enough: the fixed-step physics guard has not yet resumed.
                TerrainNotice::Waiting
            } else {
                TerrainNotice::Unavailable
            }
        }
        TerrainRetryAvailability::NoFailure | TerrainRetryAvailability::Unavailable => {
            TerrainNotice::Unavailable
        }
        TerrainRetryAvailability::Retryable => TerrainNotice::Retryable,
        TerrainRetryAvailability::Waiting => TerrainNotice::Waiting,
    };
    if ui.retrying {
        if error.is_none() {
            ui.retrying = false;
            ui.retry_grace = false;
        } else if ui.retry_grace {
            ui.retry_grace = false;
            notice = TerrainNotice::Waiting;
        } else if retry == TerrainRetryAvailability::Waiting {
            notice = TerrainNotice::Waiting;
        } else {
            ui.retrying = false;
        }
    }
    if awaiting_player {
        notice = TerrainNotice::Waiting;
    }
    ui.terrain = notice;
    if notice == TerrainNotice::None || recovering {
        // Show a still-active issue again after the higher-priority recovery choice.
        ui.seen_terrain_error = None;
    } else {
        let identity = (
            error.unwrap_or_else(|| "terrain verification".into()),
            sequence,
        );
        if ui.seen_terrain_error.as_ref() != Some(&identity) {
            ui.seen_terrain_error = Some(identity);
            ui.open = true;
            ui.focus = if notice == TerrainNotice::Retryable {
                6
            } else {
                5
            };
        }
    }
    world.insert_resource(TerrainRetryUiStatus {
        failed: notice != TerrainNotice::None,
        retryable: notice == TerrainNotice::Retryable,
        waiting: notice == TerrainNotice::Waiting,
        request_queued: false,
    });
}

#[expect(
    clippy::too_many_lines,
    reason = "One Bevy hierarchy builds the existing graphics dialog and its controls."
)]
pub(super) fn spawn(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    mut images: Option<ResMut<Assets<Image>>>,
    runtime: Option<Res<GameplayRuntime>>,
) {
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    let theme = screen_theme(runtime.as_deref());
    let panel_width = 480.0 * theme.width_percent / 100.0;
    commands
        .spawn((
            Root,
            GlobalZIndex(100),
            Visibility::Hidden,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(PETROLEUM_BACKDROP),
        ))
        .with_children(|root| {
            root.spawn((
                LayoutPart::new(14, "graphics-panel"),
                ScrollPanel,
                ScrollPosition::default(),
                Node {
                    width: Val::Px(panel_width),
                    max_width: Val::Percent(94.0),
                    max_height: Val::Percent(94.0),
                    overflow: Overflow::scroll_y(),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::all(px(33.)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(PETROLEUM_DEEP),
                BorderColor::all(theme.accent),
            ))
            .with_children(|panel| {
                surround(panel, theme.show_art).insert(LayoutPart::new(14, "graphics-rim"));
                panel
                    .spawn((
                        LayoutPart::new(14, "graphics-heading"),
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: px(13.),
                            padding: UiRect::axes(px(9.), px(6.)),
                            ..default()
                        },
                        BackgroundColor(PETROLEUM_ROW),
                    ))
                    .with_children(|bar| {
                        if theme.show_art
                            && let Some(images) = images.as_deref_mut()
                            && let Some(atlas) =
                                forge_engine::native_gameplay::nautical::load(images)
                        {
                            bar.spawn((
                                LayoutPart::new(14, "graphics-emblem"),
                                forge_engine::native_gameplay::nautical::tile(&atlas, 1),
                                Node {
                                    width: px(38.),
                                    height: px(38.),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                            ));
                        }
                        bar.spawn((
                            LayoutPart::new(14, "graphics-title"),
                            Title,
                            Text::new("Réglages graphiques"),
                            TextFont {
                                font: font.clone(),
                                font_size: FontSize::Px(22.0),
                                ..default()
                            },
                            TextColor(theme.accent),
                            Node {
                                margin: UiRect::bottom(Val::Px(2.0)),
                                ..default()
                            },
                        ));
                    });
                if theme.show_art {
                    panel.spawn((
                        LayoutPart::new(14, "graphics-top"),
                        Ornament,
                        Node {
                            height: Val::Px(1.0),
                            width: Val::Percent(100.0),
                            margin: UiRect::bottom(Val::Px(10.0)),
                            ..default()
                        },
                        BackgroundColor(BRASS_DIM),
                    ));
                }
                panel.spawn((
                    LayoutPart::new(14, "graphics-terrain"),
                    TerrainStatus,
                    Text::new(""),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(IVORY_DIM),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ));
                button(panel, "Réessayer le terrain", Action::RetryTerrain, &font);
                panel
                    .spawn((
                        Section::Profiles,
                        LayoutPart::new(14, "graphics-profiles"),
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                        Visibility::Visible,
                    ))
                    .with_children(|profiles| {
                        for (index, tier) in TIERS.into_iter().enumerate() {
                            button(profiles, label(tier), Action::Choose(index), &font);
                        }
                        profiles.spawn((
                            LayoutPart::new(14, "graphics-advice"),
                            Text::new(
                                "Choisir un profil réinitialise les réglages avancés en attente.",
                            ),
                            TextFont {
                                font: font.clone(),
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(IVORY_DIM),
                            Node {
                                margin: UiRect::top(Val::Px(4.0)),
                                ..default()
                            },
                        ));
                    });
                button(panel, "Réglages avancés", Action::Advanced, &font);
                panel
                    .spawn((
                        Section::Advanced,
                        LayoutPart::new(14, "graphics-advanced"),
                        Node {
                            display: Display::None,
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                        Visibility::Hidden,
                    ))
                    .with_children(|advanced| {
                        advanced.spawn((
                            LayoutPart::new(14, "graphics-page"),
                            PageLabel,
                            Text::new("Réglages 1/5"),
                            TextFont {
                                font: font.clone(),
                                font_size: FontSize::Px(14.0),
                                ..default()
                            },
                            TextColor(TURQUOISE_ACCENT),
                            Node {
                                margin: UiRect::bottom(Val::Px(4.0)),
                                ..default()
                            },
                        ));
                        for (index, control) in Control::ALL.into_iter().enumerate() {
                            advanced
                                .spawn((
                                    LayoutPart::new(14, format!("adjust-{index}")),
                                    Section::ControlRow(index),
                                    Visibility::Hidden,
                                    Node {
                                        display: Display::None,
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::SpaceBetween,
                                        column_gap: Val::Px(8.0),
                                        min_height: Val::Px(32.0),
                                        padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                                        ..default()
                                    },
                                    BackgroundColor(if index % 2 == 0 {
                                        PETROLEUM_ROW
                                    } else {
                                        PETROLEUM_ROW_ALT
                                    }),
                                ))
                                .with_children(|row| {
                                    row.spawn((
                                        LayoutPart::new(14, format!("adjust-{index}-caption")),
                                        Text::new(control.label()),
                                        TextFont {
                                            font: font.clone(),
                                            font_size: FontSize::Px(14.0),
                                            ..default()
                                        },
                                        TextColor(IVORY),
                                        Node {
                                            flex_grow: 1.0,
                                            ..default()
                                        },
                                    ));
                                    control_button(row, control, index, false, &font);
                                    row.spawn((
                                        LayoutPart::new(14, format!("adjust-{index}-value")),
                                        ControlValue(index),
                                        Text::new(""),
                                        TextFont {
                                            font: font.clone(),
                                            font_size: FontSize::Px(14.0),
                                            ..default()
                                        },
                                        TextColor(TURQUOISE_ACCENT),
                                        Node {
                                            min_width: Val::Px(80.0),
                                            justify_content: JustifyContent::Center,
                                            ..default()
                                        },
                                    ));
                                    control_button(row, control, index, true, &font);
                                });
                        }
                        advanced
                            .spawn((
                                LayoutPart::new(14, "graphics-pages"),
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(8.0),
                                    margin: UiRect::top(Val::Px(6.0)),
                                    ..default()
                                },
                            ))
                            .with_children(|pages| {
                                button(pages, "Page précédente", Action::PreviousPage, &font);
                                button(pages, "Page suivante", Action::NextPage, &font);
                            });
                    });
                if theme.show_art {
                    panel.spawn((
                        LayoutPart::new(14, "graphics-bottom"),
                        Ornament,
                        Node {
                            height: Val::Px(1.0),
                            width: Val::Percent(100.0),
                            margin: UiRect::vertical(Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(BRASS_DIM),
                    ));
                }
                panel.spawn((
                    LayoutPart::new(14, "graphics-status"),
                    Status,
                    Text::new("Préparation du rendu…"),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(IVORY_DIM),
                    Node {
                        min_height: Val::Px(20.0),
                        margin: UiRect::bottom(Val::Px(4.0)),
                        ..default()
                    },
                ));
                panel
                    .spawn((
                        LayoutPart::new(14, "graphics-actions"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(8.0),
                            ..default()
                        },
                    ))
                    .with_children(|actions| {
                        button(actions, "Appliquer", Action::Apply, &font);
                        button(actions, "Restaurer l’affichage", Action::Restore, &font);
                        button(actions, "Fermer", Action::Close, &font);
                    });
                panel.spawn((
                    LayoutPart::new(14, "graphics-help"),
                    Text::new("Tab ou flèches : naviguer · Entrée : choisir · Échap : fermer"),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(IVORY_DIM),
                    Node {
                        margin: UiRect::top(Val::Px(8.0)),
                        ..default()
                    },
                ));
            });
        });
}

pub(super) fn scroll(
    mut wheel: MessageReader<MouseWheel>,
    ui: Res<GraphicsUi>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<ScrollPanel>>,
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
        let maximum =
            (layout.content_size().y - layout.size().y + layout.scrollbar_size.y).max(0.0);
        let current = layout.scroll_position.y * scale;
        position.y = (current - delta).clamp(0.0, maximum * scale);
    }
}

fn action_is_active(action: Action, ui: &GraphicsUi) -> bool {
    match action {
        Action::RetryTerrain => ui.terrain == TerrainNotice::Retryable,
        Action::Choose(_) => !ui.advanced,
        Action::PreviousPage | Action::NextPage => ui.advanced,
        Action::Adjust(index, _) => ui.advanced && index / CONTROLS_PER_PAGE == ui.page,
        Action::Restore => ui.restore_available,
        _ => true,
    }
}

/// Keep keyboard focus visible in a small window without overriding wheel scrolling.
pub(super) fn keep_focus_visible(
    ui: Res<GraphicsUi>,
    buttons: Query<(&Action, &ComputedNode, &bevy::ui::UiGlobalTransform), Without<ScrollPanel>>,
    mut panels: Query<
        (
            &ComputedNode,
            &bevy::ui::UiGlobalTransform,
            &mut ScrollPosition,
        ),
        With<ScrollPanel>,
    >,
    mut last_focus: Local<Option<(usize, usize, bool)>>,
) {
    if !ui.open {
        *last_focus = None;
        return;
    }
    let key = (ui.focus, ui.page, ui.advanced);
    if *last_focus == Some(key) {
        return;
    }
    let Some((_, button, button_transform)) = buttons
        .iter()
        .find(|(action, _, _)| action.index() == ui.focus && action_is_active(**action, &ui))
    else {
        return;
    };
    let Ok((panel, panel_transform, mut position)) = panels.single_mut() else {
        return;
    };
    let top = panel_transform.translation.y - panel.size().y * 0.5;
    let bottom = panel_transform.translation.y + panel.size().y * 0.5;
    let button_top = button_transform.translation.y - button.size().y * 0.5;
    let button_bottom = button_transform.translation.y + button.size().y * 0.5;
    let offset = if button_top < top {
        button_top - top
    } else if button_bottom > bottom {
        button_bottom - bottom
    } else {
        0.0
    };
    let scale = panel.inverse_scale_factor();
    let maximum = (panel.content_size().y - panel.size().y + panel.scrollbar_size.y).max(0.0);
    position.y = (panel.scroll_position.y * scale + offset * scale).clamp(0.0, maximum * scale);
    *last_focus = Some(key);
}

fn control_button(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    control: Control,
    index: usize,
    increase: bool,
    font: &FontSource,
) {
    let direction = if increase { "up" } else { "down" };
    let action = if increase { "Augmenter" } else { "Diminuer" };
    parent
        .spawn((
            Button,
            bevy::ui::prelude::AccessibleLabel::new(format!("{action} {}", control.label())),
            LayoutPart::new(14, format!("adjust-{index}-{direction}")),
            Action::Adjust(index, increase),
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(PETROLEUM_ROW),
            BorderColor::all(BRASS_DIM),
        ))
        .with_child((
            LayoutPart::new(14, format!("adjust-{index}-{direction}-caption")),
            Text::new(if increase { "+" } else { "−" }),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(BRASS),
        ));
}

fn button(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    text: &str,
    action: Action,
    font: &FontSource,
) {
    let page_button = matches!(action, Action::PreviousPage | Action::NextPage);
    parent
        .spawn((
            Button,
            LayoutPart::new(14, format!("graphics-{}", action.index())),
            bevy::ui::prelude::AccessibleLabel::new(text),
            action,
            if matches!(action, Action::RetryTerrain | Action::Restore) {
                Visibility::Hidden
            } else {
                Visibility::Visible
            },
            Node {
                border_radius: BorderRadius::all(px(7.)),
                display: if matches!(action, Action::RetryTerrain | Action::Restore) {
                    Display::None
                } else {
                    Display::Flex
                },
                width: if page_button {
                    Val::Auto
                } else {
                    Val::Percent(100.0)
                },
                flex_grow: if page_button { 1.0 } else { 0.0 },
                padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(if matches!(action, Action::Apply) {
                TURQUOISE_SELECT
            } else {
                PETROLEUM_ROW
            }),
            BorderColor::all(BRASS_DIM),
        ))
        .with_child((
            LayoutPart::new(14, format!("graphics-{}-caption", action.index())),
            Text::new(text),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(IVORY),
        ));
}

#[derive(SystemParam)]
pub(super) struct Input<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    ui: ResMut<'w, GraphicsUi>,
    state: Res<'w, State>,
    game: Option<ResMut<'w, NativeGameplayUi>>,
    local_menu: Option<Res<'w, forge_engine::native_gameplay::NativeMenuRequest>>,
    focus: ResMut<'w, PlayerInputFocus>,
    pending: ResMut<'w, PendingPlayerControlCommand>,
    requests: MessageWriter<'w, NativeGraphicsCommand>,
    commands: Commands<'w, 's>,
    buttons: Query<'w, 's, (&'static Interaction, &'static Action), Changed<Interaction>>,
}

#[derive(SystemParam)]
pub(super) struct OptionalEffects<'w> {
    materials: Option<Res<'w, Assets<forge_engine::source_surface::SourceSurfaceMaterial>>>,
    underwater: Option<Res<'w, forge_engine::source_underwater::SourceUnderwaterControl>>,
    lighting: Option<Res<'w, forge_engine::source_underwater_lighting::Control>>,
    refraction: Option<Res<'w, forge_engine::source_refraction_capture::Control>>,
}

#[expect(
    clippy::too_many_lines,
    reason = "The existing dialog actions are handled against one coherent UI and game state."
)]
pub(super) fn input(mut input: Input) {
    input.ui.consumed_pointer = false;
    // Recovery owns input and stays visible even if this panel was already open.
    if input.game.as_ref().is_some_and(|game| game.is_recovering()) {
        return;
    }
    input.ui.capture_applied(&input.state);
    if input.keys.just_pressed(KeyCode::F2) {
        if !input.ui.open
            && input.local_menu.is_some()
            && input.game.as_deref().is_some_and(NativeGameplayUi::is_open)
        {
            // The solo pause menu opens the dialog after this frame's input.
            return;
        }
        if input.ui.open {
            input.ui.open = false;
        } else {
            if let Some(game) = &mut input.game {
                game.close();
                if game.is_open() {
                    return;
                }
            }
            input.ui.open_menu(&input.state);
        }
        input.ui.consumed_pointer = true;
    }
    if !input.ui.open {
        return;
    }
    if input.ui.draft.is_none() {
        let custom = (input.ui.selected == input.state.requested)
            .then_some(input.state.requested_custom)
            .flatten();
        input.ui.draft = input
            .state
            .policy
            .resolve(input.ui.selected, custom)
            .ok()
            .map(|effective| effective.settings);
    }
    input.focus.0 = false;
    input.pending.cancel_input();
    if input.keys.just_pressed(KeyCode::Escape) || input.keys.just_pressed(KeyCode::KeyG) {
        input.ui.open = false;
        input.ui.consumed_pointer = true;
        return;
    }
    let mut focus_order = if input.ui.advanced {
        let mut order = vec![7, 8];
        order.extend(10..18);
        order.extend([9, 4, 5]);
        order
    } else {
        vec![0, 1, 2, 3, 4, 5, 7]
    };
    if input.ui.terrain == TerrainNotice::Retryable {
        focus_order.push(6);
    }
    if input.ui.restore_available {
        focus_order.push(18);
    }
    if !focus_order.contains(&input.ui.focus) {
        input.ui.focus = 5;
    }
    let index = focus_order
        .iter()
        .position(|focus| *focus == input.ui.focus)
        .unwrap_or(0);
    let shift_keys = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
    let backwards = input.keys.any_pressed(shift_keys) || input.keys.any_just_pressed(shift_keys);
    if input.keys.just_pressed(KeyCode::ArrowDown)
        || input.keys.just_pressed(KeyCode::ArrowRight)
        || input.keys.just_pressed(KeyCode::Tab) && !backwards
    {
        input.ui.focus = focus_order[(index + 1) % focus_order.len()];
    }
    if input.keys.just_pressed(KeyCode::ArrowUp)
        || input.keys.just_pressed(KeyCode::ArrowLeft)
        || input.keys.just_pressed(KeyCode::Tab) && backwards
    {
        input.ui.focus = focus_order[(index + focus_order.len() - 1) % focus_order.len()];
    }
    let mut action = None;
    if input.keys.just_pressed(KeyCode::Enter) || input.keys.just_pressed(KeyCode::Space) {
        action = Some(match input.ui.focus {
            0..=3 => Action::Choose(input.ui.focus),
            4 => Action::Apply,
            5 => Action::Close,
            6 => Action::RetryTerrain,
            7 => Action::Advanced,
            8 => Action::PreviousPage,
            9 => Action::NextPage,
            18 => Action::Restore,
            index => Action::Adjust(
                input.ui.page * CONTROLS_PER_PAGE + (index - 10) / 2,
                (index - 10) % 2 == 1,
            ),
        });
    }
    for (interaction, button) in &input.buttons {
        let active = action_is_active(*button, &input.ui);
        if active && *interaction == Interaction::Hovered {
            input.ui.focus = button.index();
        }
        if active && *interaction == Interaction::Pressed {
            action = Some(*button);
        }
    }
    if let Some(action) = action {
        dispatch_action(&mut input, action);
    }
}

fn dispatch_action(input: &mut Input, action: Action) {
    input.ui.consumed_pointer = true;
    match action {
        Action::Choose(index) => {
            input.ui.selected = TIERS[index];
            input.ui.focus = index;
            input.ui.draft = input
                .state
                .policy
                .resolve(input.ui.selected, None)
                .ok()
                .map(|effective| effective.settings);
        }
        Action::Apply => {
            input.ui.restore_available = false;
            let tier = input.ui.selected;
            let baseline = input.state.policy.resolve(tier, None).ok();
            if let (Some(settings), Some(baseline)) = (input.ui.draft, baseline)
                && settings != baseline.settings
            {
                input.commands.queue(move |world: &mut World| {
                    world.write_message(super::CustomSettingsCommand { tier, settings });
                });
            } else {
                input.requests.write(NativeGraphicsCommand(tier));
            }
        }
        Action::Close => input.ui.open = false,
        Action::Advanced => {
            input.ui.advanced = !input.ui.advanced;
            input.ui.focus = 7;
        }
        Action::PreviousPage if input.ui.advanced => {
            input.ui.page = (input.ui.page + CONTROL_PAGES - 1) % CONTROL_PAGES;
        }
        Action::NextPage if input.ui.advanced => {
            input.ui.page = (input.ui.page + 1) % CONTROL_PAGES;
        }
        Action::Adjust(index, increase) if input.ui.advanced => {
            if let (Some(control), Some(settings)) = (Control::ALL.get(index), &mut input.ui.draft)
            {
                let direction = if increase { 1.0 } else { -1.0 };
                if let Err(error) = control.step(settings, direction) {
                    tracing::warn!(%error, "Graphics control rejected");
                }
            }
        }
        Action::Restore if input.ui.restore_available => {
            if let Some(applied) = input.ui.applied {
                input.ui.selected = applied.tier;
                input.ui.draft = Some(applied.settings);
                input.ui.advanced = false;
                input.ui.page = 0;
                input.ui.focus = 4;
                input.ui.restore_available = false;
                let baseline = input.state.policy.resolve(applied.tier, None).ok();
                if baseline
                    .as_ref()
                    .is_some_and(|effective| effective.settings == applied.settings)
                {
                    input.requests.write(NativeGraphicsCommand(applied.tier));
                } else {
                    input.commands.queue(move |world: &mut World| {
                        world.write_message(super::CustomSettingsCommand {
                            tier: applied.tier,
                            settings: applied.settings,
                        });
                    });
                }
            }
        }
        Action::RetryTerrain if input.ui.terrain == TerrainNotice::Retryable => {
            input.commands.queue(|world: &mut World| {
                let accepted = retry_failed_terrain(world);
                if accepted {
                    let mut ui = world.resource_mut::<GraphicsUi>();
                    ui.retrying = true;
                    ui.retry_grace = true;
                    ui.terrain = TerrainNotice::Waiting;
                }
            });
        }
        Action::PreviousPage
        | Action::NextPage
        | Action::Adjust(_, _)
        | Action::RetryTerrain
        | Action::Restore => {}
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy UI state and disjoint text queries"
)]
#[expect(
    clippy::too_many_lines,
    reason = "Existing dialog text and controls observe the same current graphics transaction."
)]
pub(super) fn update(
    mut ui: ResMut<GraphicsUi>,
    state: Res<State>,
    session: (
        Option<Res<GameplayRuntime>>,
        Option<Res<forge_engine::native_display::InitialDisplayStatus>>,
        Option<Res<NativeGameplayUi>>,
        Local<bool>,
    ),
    mut commands: Commands,
    mut root: Query<
        (&mut Node, &mut Visibility, &mut BackgroundColor),
        (With<Root>, Without<Action>, Without<TerrainStatus>),
    >,
    mut panel: Query<
        (&mut Node, &mut BorderColor),
        (
            With<ScrollPanel>,
            Without<Root>,
            Without<Action>,
            Without<TerrainStatus>,
            Without<Section>,
        ),
    >,
    mut buttons: Query<
        (
            &Action,
            Entity,
            &mut BackgroundColor,
            &mut BorderColor,
            &Children,
            &mut Node,
            &mut Visibility,
            Option<&bevy::ui::prelude::AccessibleLabel>,
        ),
        (Without<Root>, Without<TerrainStatus>, Without<ScrollPanel>),
    >,
    mut texts: Query<&mut Text>,
    mut text_colors: Query<&mut TextColor>,
    captions: (
        Query<Entity, With<Status>>,
        Query<Entity, With<Title>>,
        Query<Entity, With<PageLabel>>,
    ),
    mut terrain_statuses: Query<
        (Entity, &mut Node),
        (With<TerrainStatus>, Without<Root>, Without<Action>),
    >,
    mut sections: Query<
        (&Section, &mut Node, &mut Visibility),
        (Without<Root>, Without<Action>, Without<TerrainStatus>),
    >,
    values: Query<(Entity, &ControlValue)>,
    effects: OptionalEffects,
) {
    let (runtime, display, game, mut display_reported) = session;
    let (statuses, titles, pages) = captions;
    let theme = screen_theme(runtime.as_deref());
    let display_warning = display
        .as_deref()
        .and_then(forge_engine::native_display::InitialDisplayStatus::fallback_message);
    if display_warning.is_some() && !*display_reported {
        ui.open = true;
        *display_reported = true;
    }
    ui.capture_applied(&state);
    ui.restore_available = state.error.is_some() && ui.applied.is_some();
    let visible_panel = ui.open && !game.as_ref().is_some_and(|game| game.is_recovering());
    for (mut node, mut visible, mut bg) in &mut root {
        let display = if visible_panel {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let visibility = if visible_panel {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visible != visibility {
            *visible = visibility;
        }
        if bg.0 != PETROLEUM_BACKDROP {
            bg.0 = PETROLEUM_BACKDROP;
        }
    }
    for (mut node, mut border) in &mut panel {
        let panel_width = 480.0 * theme.width_percent / 100.0;
        let wanted_width = Val::Px(panel_width);
        if node.width != wanted_width {
            node.width = wanted_width;
        }
        if *border != BorderColor::all(theme.accent) {
            *border = BorderColor::all(theme.accent);
        }
    }
    if !visible_panel {
        return;
    }
    for (section, mut node, mut visible) in &mut sections {
        let shown = match section {
            Section::Profiles => !ui.advanced,
            Section::Advanced => ui.advanced,
            Section::ControlRow(index) => ui.advanced && *index / CONTROLS_PER_PAGE == ui.page,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let visibility = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visible != visibility {
            *visible = visibility;
        }
    }
    for (action, entity, mut color, mut border, children, mut node, mut visibility, accessible) in
        &mut buttons
    {
        if matches!(action, Action::RetryTerrain | Action::Restore) {
            let visible = match action {
                Action::RetryTerrain => ui.terrain == TerrainNotice::Retryable,
                Action::Restore => ui.restore_available,
                _ => false,
            };
            let display = if visible {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
            let wanted = if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if *visibility != wanted {
                *visibility = wanted;
            }
        }
        if !action_is_active(*action, &ui) {
            continue;
        }
        let selected = matches!(action, Action::Choose(index) if TIERS[*index] == ui.selected);
        let focused = action.index() == ui.focus;
        let wanted = if focused {
            TURQUOISE_FOCUS
        } else if selected || matches!(action, Action::Apply) {
            TURQUOISE_SELECTED
        } else {
            PETROLEUM_ROW
        };
        if color.0 != wanted {
            color.0 = wanted;
        }
        let wanted_border = if focused { theme.accent } else { BRASS_DIM };
        if *border != BorderColor::all(wanted_border) {
            *border = BorderColor::all(wanted_border);
        }
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                match action {
                    Action::Choose(index) => {
                        let value = format!(
                            "{}{}",
                            label(TIERS[*index]),
                            if selected { " · sélectionné" } else { "" }
                        );
                        if text.0 != value {
                            text.0 = value;
                        }
                        if accessible.is_some_and(|accessible| accessible.0 != text.0) {
                            commands
                                .entity(entity)
                                .insert(bevy::ui::prelude::AccessibleLabel::new(text.0.clone()));
                        }
                    }
                    Action::Advanced => {
                        let value = if ui.advanced {
                            "Retour aux profils"
                        } else {
                            "Réglages avancés"
                        };
                        if text.0 != value {
                            text.0 = value.into();
                        }
                        if accessible.is_some_and(|accessible| accessible.0 != text.0) {
                            commands
                                .entity(entity)
                                .insert(bevy::ui::prelude::AccessibleLabel::new(text.0.clone()));
                        }
                    }
                    _ => {}
                }
            }
            if let Ok(mut text_color) = text_colors.get_mut(*child) {
                let wanted_color = if focused { theme.accent } else { IVORY };
                if text_color.0 != wanted_color {
                    text_color.0 = wanted_color;
                }
            }
        }
    }
    if ui.open && ui.advanced {
        for entity in &pages {
            if let Ok(mut text) = texts.get_mut(entity) {
                let value = format!("Réglages {}/{}", ui.page + 1, CONTROL_PAGES);
                if text.0 != value {
                    text.0 = value;
                }
            }
        }
    }
    let bounce_page = Control::ALL
        .iter()
        .position(|control| *control == Control::BounceLight)
        .is_some_and(|index| index / CONTROLS_PER_PAGE == ui.page);
    let has_bounce = ui.open
        && ui.advanced
        && bounce_page
        && effects.materials.as_ref().is_some_and(|materials| {
            materials
                .iter()
                .any(|(_, material)| material.ground_bounce.is_some())
        });
    for (entity, value) in &values {
        if !ui.open || !ui.advanced || value.0 / CONTROLS_PER_PAGE != ui.page {
            continue;
        }
        let Some(settings) = ui.draft else { continue };
        let control = Control::ALL[value.0];
        let unavailable = match control {
            Control::UnderwaterShafts => effects.underwater.is_none(),
            Control::UnderwaterLighting
            | Control::UnderwaterCaustics
            | Control::UnderwaterShadowRefraction => effects.lighting.is_none(),
            Control::WaterRefractionCapture => effects.refraction.is_none(),
            Control::BounceLight => !has_bounce,
            _ => false,
        };
        if let Ok(mut text) = texts.get_mut(entity) {
            let mut value = control.display(settings);
            if unavailable {
                value.push_str(" · sans effet ici");
            }
            if text.0 != value {
                text.0 = value;
            }
        }
    }
    let mut messages = Vec::new();
    if state.error.is_some() {
        messages.push(
            if ui.restore_available {
                "Impossible d’appliquer ce profil. Restaurez l’affichage ou réessayez."
            } else {
                "Impossible d’appliquer ce profil. Réessayez."
            }
            .to_owned(),
        );
    }
    if state.preference_error.is_some() {
        if state
            .preference_error
            .as_deref()
            .is_some_and(|error| error.contains("Legacy graphics preferences changed"))
        {
            messages.push(
                "Une autre version a modifié les réglages. Choisissez et appliquez un profil pour confirmer."
                    .to_owned(),
            );
        } else {
            messages
                .push("Réglages non enregistrés. Réappliquez un profil pour réessayer.".to_owned());
        }
    }
    if messages.is_empty() {
        let name = if state.requested_custom.is_some() {
            format!("Personnalisé ({})", label(state.requested))
        } else {
            label(state.requested).to_owned()
        };
        let pending = ui.draft.is_some_and(|settings| {
            state
                .policy
                .resolve(state.requested, state.requested_custom)
                .is_ok_and(|current| ui.selected != state.requested || settings != current.settings)
        });
        messages.push(if pending {
            "Modifications en attente. Appliquez pour les enregistrer.".into()
        } else if !state.ready {
            format!("Application de {name}…")
        } else if state.saved == Some(state.requested)
            && state.saved_custom == state.requested_custom
        {
            if state.requested_custom.is_some() {
                format!("{name} · enregistré")
            } else {
                format!("{name} · appliqué et enregistré")
            }
        } else {
            format!("{name} · appliqué")
        });
    }
    if ui.draft.is_some_and(|settings| {
        settings.temporal_aa <= 0.5
            && state
                .policy
                .preset(ui.selected)
                .shadows
                .contact_shadows_enabled
    }) {
        messages.push("Sans TAA, les ombres de contact sont désactivées.".into());
    }
    let mut message = messages.join("\n");
    if let Some(warning) = display_warning {
        message.push('\n');
        message.push_str(warning);
    }
    for entity in &statuses {
        if let Ok(mut text) = texts.get_mut(entity)
            && text.0 != message
        {
            text.0.clone_from(&message);
        }
    }
    update_terrain_presentation(
        &ui,
        &theme,
        &titles,
        &mut terrain_statuses,
        &mut texts,
        &mut text_colors,
    );
}

#[allow(
    clippy::type_complexity,
    reason = "Disjoint Bevy terrain presentation queries"
)]
fn update_terrain_presentation(
    ui: &GraphicsUi,
    theme: &ScreenTheme,
    titles: &Query<Entity, With<Title>>,
    terrain_statuses: &mut Query<
        (Entity, &mut Node),
        (With<TerrainStatus>, Without<Root>, Without<Action>),
    >,
    texts: &mut Query<&mut Text>,
    text_colors: &mut Query<&mut TextColor>,
) {
    for entity in titles.iter() {
        if let Ok(mut text) = texts.get_mut(entity) {
            let title = if ui.terrain == TerrainNotice::None {
                theme
                    .title
                    .clone()
                    .unwrap_or_else(|| "Réglages graphiques".into())
            } else {
                "Chargement du terrain".into()
            };
            if text.0 != title {
                text.0 = title;
            }
        }
        if let Ok(mut color) = text_colors.get_mut(entity) {
            let wanted = if ui.terrain == TerrainNotice::None {
                theme.accent
            } else {
                TURQUOISE_ACCENT
            };
            if color.0 != wanted {
                color.0 = wanted;
            }
        }
    }
    let terrain_message = match ui.terrain {
        TerrainNotice::None => "",
        TerrainNotice::Waiting => {
            "Vérification du terrain en cours. Si la partie reste bloquée, fermez puis relancez le jeu. La progression non sauvegardée peut être perdue."
        }
        TerrainNotice::Retryable => "La partie est en pause. Le terrain n’a pas pu être chargé.",
        TerrainNotice::Unavailable => {
            "La partie est en pause. Le terrain ne peut pas être repris ici. Fermez puis relancez le jeu. La progression non sauvegardée peut être perdue."
        }
    };
    for (entity, mut node) in terrain_statuses.iter_mut() {
        let display = if terrain_message.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        if let Ok(mut text) = texts.get_mut(entity)
            && text.0 != terrain_message
        {
            text.0 = terrain_message.into();
        }
    }
}

type PreviewTexts<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        Option<&'static ControlValue>,
        Has<Status>,
        Has<PageLabel>,
        Has<Title>,
    ),
>;

// Read-only panel preview. No graphics state, device changes or settings I/O.
pub(in crate::module_game) fn preview(app: &mut App, band: usize) {
    let advanced = band > 1;
    let page = band.saturating_sub(2).min(CONTROL_PAGES - 1);
    app.add_systems(Startup, spawn).add_systems(
        PostStartup,
        move |mut sections: Query<(Has<Root>, Option<&Section>, &mut Node, &mut Visibility)>,
              mut texts: PreviewTexts,
              runtime: Option<Res<GameplayRuntime>>| {
            let theme = screen_theme(runtime.as_deref());
            for (root, section, mut node, mut visible) in &mut sections {
                let shown = match section {
                    Some(Section::Profiles) => !advanced,
                    Some(Section::Advanced) => advanced,
                    Some(Section::ControlRow(index)) => {
                        advanced && *index / CONTROLS_PER_PAGE == page
                    }
                    None if root => true,
                    _ => continue,
                };
                node.display = if shown { Display::Flex } else { Display::None };
                *visible = if shown {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
            let values = Settings::default();
            for (mut text, control, status, number, title) in &mut texts {
                if let Some(index) = control {
                    text.0 = Control::ALL[index.0].display(values);
                } else if number {
                    text.0 = format!("Réglages {} / {CONTROL_PAGES}", page + 1);
                } else if status {
                    "Profil élevé".clone_into(&mut text.0);
                } else if title {
                    if let Some(name) = theme.title.as_ref() {
                        text.0.clone_from(name);
                    }
                } else if advanced && text.0 == "Réglages avancés" {
                    "Retour aux profils".clone_into(&mut text.0);
                }
            }
        },
    );
}
