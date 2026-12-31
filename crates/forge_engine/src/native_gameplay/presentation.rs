//! Bevy UI for normal authored commands. Range and LOS are still rechecked by simulation.
use super::{
    NativeGameplayCommand, NativeGameplayUi,
    solo_passage::{DoorRequest, PassageIssue},
    storage::GameStorage,
};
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
use std::fmt::Write as _;

mod cinematics;
mod follower_clearance;
mod inspection;
pub mod nautical;
mod navigation;
mod page_turn;
mod screen_preview;
pub use screen_preview::{render_interface_preview, render_interface_preview_at};
mod targeting;
mod temporal;
pub use inspection::{AvatarPreview, AvatarStyle, install_party_portrait};
mod party;
mod workshop;
use navigation::{Intent, Navigation, Page, Sheet};

pub fn attach_player_bookmarks(app: &mut App, root: &std::path::Path) {
    app.world_mut()
        .resource_scope(|world, mut nav: Mut<Navigation>| {
            let runtime = world.resource::<GameplayRuntime>();
            nav.attach(root, runtime.session().document());
        });
}

/// Suppress world commands while a runtime-owned modal handles input.
#[derive(Resource, Default)]
pub struct NativeOverlayFocus(pub bool);

/// Runtime adapters own the actual settings windows.
#[derive(Resource, Default)]
pub struct NativeMenuRequest {
    pub display: Option<bool>,
    pub active: bool,
}

pub(super) fn install_navigation(app: &mut App) {
    app.init_resource::<Navigation>()
        .init_resource::<NativeOverlayFocus>()
        .add_systems(PostStartup, targeting::spawn.after(spawn))
        .add_systems(
            PostUpdate,
            (
                navigation::pause,
                place_panel.before(nautical::line_frames),
                targeting::select,
                page_turn::animate,
                nautical::pose,
                nautical::update_gauges,
                nautical::line_frames,
                nautical::style::free_layers.before(nautical::chrome::apply_layout),
                nautical::mask_frame_corners
                    .after(nautical::chrome::apply_layout)
                    .before(bevy::ui::UiSystems::Layout),
                nautical::chrome::apply_layout
                    .after(nautical::line_frames)
                    .before(bevy::ui::UiSystems::Layout),
            ),
        )
        .add_systems(
            Update,
            (inspection::project, inspection::avatar)
                .after(super::NativeGameplayUiSet::Presentation),
        );
}

const PREPARING_GAME: &str = "Préparation de la partie…";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct GameView {
    sheet: Option<Sheet>,
    status_start: usize,
    summary: String,
    feedback: String,
    dialogues: Vec<(EntityId, String)>,
    narrative_label: Option<(EntityId, u64, String)>,
    pub(super) actions: Vec<(String, GameAction)>,
    pub(super) crossing: Option<(DoorRequest, String)>,
    pub(super) passage_issue: Option<(EntityId, PassageIssue)>,
    pub(super) suspended: bool,
}
impl GameView {
    fn status_text(&self) -> String {
        if self.feedback.is_empty() {
            self.summary.clone()
        } else {
            format!("{}\n{}", self.summary, self.feedback)
        }
    }

    fn refresh_feedback(
        &mut self,
        runtime: &GameplayRuntime,
        ui: &NativeGameplayUi,
        language: &str,
    ) {
        self.feedback = if self.suspended {
            ui.feedback.clone()
        } else {
            panel_feedback(runtime, &ui.feedback, self.passage_prompt(), language)
        };
    }

    fn passage_prompt(&self) -> bool {
        self.crossing.is_some() || self.passage_issue.is_some()
    }

    pub(super) fn update_passage(
        &mut self,
        linked: &super::solo_passage::LinkedSolo,
        runtime: &GameplayRuntime,
    ) {
        let visible = |door| {
            self.actions.iter().any(|(_, action)| {
                matches!(action, GameAction::SetDoor { object, open: false } if *object == door)
            })
        };
        self.crossing = linked
            .passage
            .offer(runtime)
            .filter(|(request, _)| linked.quest_ready(runtime.session()) && visible(request.door));
        if self.crossing.is_some() {
            return;
        }
        self.passage_issue = linked.issue(runtime).filter(|(door, _)| visible(*door));
        if let Some((_, issue)) = self.passage_issue {
            let message = match issue {
                PassageIssue::Quest(id) => runtime
                    .session()
                    .quest_journal()
                    .into_iter()
                    .find(|quest| quest.quest == id)
                    .map_or_else(
                        || "Terminez la quête liée à cette porte.".to_owned(),
                        |quest| format!("Terminez « {} » pour franchir cette porte.", quest.name),
                    ),
                PassageIssue::Arrival => "Passage fermé. Le point d’arrivée est bloqué.".to_owned(),
            };
            self.summary.push('\n');
            self.summary.push_str(&message);
        }
    }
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
    Navigate(Intent),
    Command(NativeGameplayCommand),
    CrossSolo(DoorRequest),
    RetryTerrain,
    RequestNarrative(EntityId, u64),
}

impl PanelChoice {
    fn depends_on_context(&self) -> bool {
        match self {
            Self::Command(NativeGameplayCommand::Action(action)) => target(action).is_some(),
            Self::Navigate(
                Intent::Shop(_)
                | Intent::Offer(_)
                | Intent::Speak(_)
                | Intent::Focus(_)
                | Intent::Inspect(_)
                | Intent::Bind(_)
                | Intent::Track(_),
            )
            | Self::CrossSolo(_)
            | Self::RequestNarrative(..) => true,
            _ => false,
        }
    }

    fn enabled(&self, storage: Option<&GameStorage>, can_retry: bool) -> bool {
        match self {
            Self::Command(NativeGameplayCommand::Quit) => true,
            _ if storage.is_some_and(GameStorage::blocked) => false,
            Self::RetryTerrain => can_retry,
            Self::Command(NativeGameplayCommand::ResumeNextLaunch {
                allow_compatible_edits,
            }) => storage.is_some_and(|s| {
                s.has_saved_checkpoint() && (!*allow_compatible_edits || s.linked().is_none())
            }),
            Self::Navigate(_)
            | Self::Command(_)
            | Self::CrossSolo(_)
            | Self::RequestNarrative(..) => true,
        }
    }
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
    nav: Option<ResMut<'w, Navigation>>,
    settings_request: Option<ResMut<'w, NativeMenuRequest>>,
    runtime: Option<Res<'w, GameplayRuntime>>,
    storage: Option<ResMut<'w, GameStorage>>,
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    passage_window: super::solo_passage::PassageWindow<'w, 's>,
    action_area: Query<'w, 's, &'static Children, With<ActionArea>>,
    nested: Query<'w, 's, &'static Children>,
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
        Color::srgb(0.23, 1., 0.93)
    } else {
        Color::NONE
    };
    Outline::new(Val::Px(2.0), Val::Px(-2.0), color)
}
#[derive(Resource, Default)]
pub(super) struct UiFont(
    FontSource,
    Option<Handle<Image>>,
    Option<Handle<Image>>,
    Option<Handle<Image>>,
    FontSource,
    Option<Handle<Image>>,
    Option<Handle<Image>>,
);

fn install_fonts(
    commands: &mut Commands,
    fonts: &mut Assets<Font>,
    mut images: Option<&mut Assets<Image>>,
) -> FontSource {
    let font = super::native_ui_font(fonts);
    let cover = images
        .as_deref_mut()
        .and_then(|images| nautical::decode(images, include_bytes!("presentation/cover.png")));
    let heading = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .and_then(|root| std::fs::read(root.join("Fonts/georgia.ttf")).ok())
        .map_or_else(
            || font.clone(),
            |b| FontSource::Handle(fonts.add(Font::from_bytes(b))),
        );
    commands.insert_resource(UiFont(
        font.clone(),
        images.as_deref_mut().and_then(nautical::load),
        images
            .as_deref_mut()
            .and_then(|images| nautical::decode(images, include_bytes!("presentation/folio.png"))),
        cover,
        heading,
        images.as_deref_mut().and_then(|images| {
            nautical::decode(images, include_bytes!("presentation/harbour.png"))
        }),
        images
            .and_then(|images| nautical::decode(images, include_bytes!("presentation/items.png"))),
    ));
    font
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameter")]
pub(super) fn spawn(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    mut images: Option<ResMut<Assets<Image>>>,
    storage: Option<Res<GameStorage>>,
) {
    nautical::gauges(&mut commands);
    let linked = storage.is_some_and(|s| s.linked().is_some());
    let font = install_fonts(&mut commands, &mut fonts, images.as_deref_mut());
    commands.spawn((
        Hud,
        nautical::chrome::LayoutPart::new(1, "hud"),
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
    commands
        .spawn((
            Panel,
            nautical::part("panel"),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(7.0),
                left: Val::Percent(3.0),
                border: UiRect::all(px(1.)),
                width: Val::Percent(33.0),
                min_width: Val::Px(405.0),
                max_width: Val::Px(760.0),
                max_height: Val::Percent(82.0),
                overflow: Overflow::scroll_y(),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(30.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.96)),
            BorderColor::all(Color::srgb(0.74, 0.58, 0.35)),
            ScrollPosition::default(),
        ))
        .with_children(|panel| {
            nautical::chrome::surround(panel, false).insert((
                PanelLining,
                nautical::part("trim-panel"),
                bevy::ui::IgnoreScroll(bevy::math::BVec2::TRUE),
            ));
            panel.spawn((
                PanelHelp,
                nautical::part("back-help"),
                Text::new("G   ·   Revenir au jeu"),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(19.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.75, 0.42)),
            ));
            panel.spawn((
                PanelHelp,
                nautical::part("keys-help"),
                Text::new("Tab ou flèches   ·   Entrée pour choisir"),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.72, 0.78, 0.82)),
            ));
            terrain_recovery_controls(panel, &font);
            panel.spawn((
                ActionArea,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    ..default()
                },
            ));
            session_rows(panel, &font, linked);
        });
}

fn terrain_recovery_controls(
    panel: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    font: &FontSource,
) {
    panel.spawn((
        RecoveryTerrainStatus,
        Text::new(""),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            display: Display::None,
            ..default()
        },
    ));
    panel
        .spawn((
            Button,
            RecoveryTerrainRetry,
            PanelChoice::RetryTerrain,
            bevy::ui::prelude::AccessibleLabel::new("Réessayer le terrain (R)"),
            Node {
                display: Display::None,
                padding: UiRect::all(Val::Px(10.0)),
                width: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.09, 0.17, 0.19)),
            button_outline(false),
        ))
        .with_child((
            Text::new("Réessayer le terrain (R)"),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

fn session_rows(
    panel: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    font: &FontSource,
    linked: bool,
) {
    button(
        panel,
        "Sauvegarder cette partie (F5)",
        NativeGameplayCommand::Save,
        font,
    );
    button(
        panel,
        "Reprendre au prochain lancement (F9)",
        NativeGameplayCommand::ResumeNextLaunch {
            allow_compatible_edits: false,
        },
        font,
    );
    if !linked {
        button(
            panel,
            "Reprendre après des retouches compatibles",
            NativeGameplayCommand::ResumeNextLaunch {
                allow_compatible_edits: true,
            },
            font,
        );
        button(
            panel,
            "Nouvelle partie (conserver la sauvegarde)",
            NativeGameplayCommand::StartFresh,
            font,
        );
    }
    button(panel, "Quitter le jeu", NativeGameplayCommand::Quit, font);
}

fn button(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    label: &str,
    command: NativeGameplayCommand,
    font: &FontSource,
) {
    choice_button(parent, label, PanelChoice::Command(command), font);
}

fn choice_button(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    label: &str,
    choice: PanelChoice,
    font: &FontSource,
) {
    let key = match &choice {
        PanelChoice::Command(NativeGameplayCommand::Save) => "save",
        PanelChoice::Command(NativeGameplayCommand::Quit) => "quit",
        PanelChoice::Command(NativeGameplayCommand::ResumeNextLaunch {
            allow_compatible_edits: false,
        }) => "resume",
        PanelChoice::Command(NativeGameplayCommand::ResumeNextLaunch {
            allow_compatible_edits: true,
        }) => "compatible",
        PanelChoice::Command(NativeGameplayCommand::StartFresh) => "fresh",
        _ => "system",
    };
    parent
        .spawn((
            Button,
            nautical::part(key),
            choice,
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
            nautical::part(format!("{key}-caption")),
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
#[expect(
    clippy::too_many_lines,
    reason = "Keyboard and pointer actions share a single ordered chain of modal input guards"
)]
pub(super) fn input(
    keys: Res<ButtonInput<KeyCode>>,
    logical_keys: Res<ButtonInput<Key>>,
    mut ui: ResMut<NativeGameplayUi>,
    mut messages: MessageWriter<NativeGameplayCommand>,
    mut focus: ResMut<PlayerInputFocus>,
    overlay: Option<Res<NativeOverlayFocus>>,
    mut panel: PanelControls,
    mut selection: Local<PanelFocus>,
    graphics: Option<Res<super::NativeGraphicsStatus>>,
    terrain: Option<Res<TerrainRetryUiStatus>>,
    settings: Option<Res<crate::player_controller::PlayerSettingsOverlay>>,
    mut commands: Commands,
    mut narrative: ResMut<super::NarrativeStage>,
) {
    if (ui.recovery.is_some()
        || keys.any_just_pressed([KeyCode::F2, KeyCode::F3])
        || overlay.as_deref().is_some_and(|v| v.0)
        || settings.as_deref().is_some_and(|v| v.0)
        || graphics.as_ref().is_some_and(|status| status.menu_open)
        || panel.storage.as_deref().is_some_and(GameStorage::blocked))
        && let Some(nav) = panel.nav.as_deref_mut()
    {
        nav.pending_save = None;
    }
    if let Some(request) = panel.settings_request.as_deref_mut() {
        if request.active {
            focus.0 = false;
            return;
        }
        if ui.open && ui.recovery.is_none() && keys.any_just_pressed([KeyCode::F2, KeyCode::F3]) {
            request.display = Some(keys.just_pressed(KeyCode::F2));
            focus.0 = false;
            return;
        }
    }
    if overlay.as_deref().is_some_and(|v| v.0)
        || settings.as_deref().is_some_and(|settings| settings.0)
        || keys.just_pressed(KeyCode::F3)
    {
        focus.0 = false;
        *selection = PanelFocus::default();
        return;
    }
    let blocked = panel.storage.as_deref().is_some_and(GameStorage::blocked);
    if graphics.as_ref().is_some_and(|status| status.menu_open) && ui.recovery.is_none() && !blocked
    {
        focus.0 = false;
        *selection = PanelFocus::default();
        return;
    }
    if ui.recovery.is_none() && !blocked {
        if keys.just_pressed(KeyCode::KeyG) {
            ui.open = !ui.open;
            if let Some(nav) = panel.nav.as_deref_mut() {
                nav.toggle();
                *selection = PanelFocus::default();
                focus.0 = false;
                return;
            }
        } else if let Some(runtime) = panel.runtime.as_deref()
            && let Some(nav) = panel.nav.as_deref_mut()
            && (nav.shortcut(&keys, &mut ui, runtime.session())
                || nav.pin_shortcut(&keys, &mut ui, runtime.session()))
        {
            *selection = PanelFocus::default();
            focus.0 = false;
            return;
        }
    }
    if ui.recovery.is_some() || blocked {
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
    if blocked {
        if choice == Some(PanelChoice::Command(NativeGameplayCommand::Quit)) {
            messages.write(NativeGameplayCommand::Quit);
        }
        return;
    }
    if let Some(PanelChoice::Navigate(Intent::Settings(display))) = &choice
        && let Some(request) = panel.settings_request.as_deref_mut()
    {
        request.display = Some(*display);
        if let Some(nav) = panel.nav.as_deref_mut() {
            nav.pending_save = None;
        }
        *selection = PanelFocus::default();
        return;
    }
    if let Some(PanelChoice::Navigate(intent)) = &choice
        && let Some(nav) = panel.nav.as_deref_mut()
    {
        nav.apply(*intent, &mut ui);
        *selection = PanelFocus::default();
        return;
    }
    let save_requested = keys.just_pressed(KeyCode::F5)
        || matches!(
            choice,
            Some(PanelChoice::Command(NativeGameplayCommand::Save))
        );
    if save_requested && ui.recovery.is_some() {
        return;
    }
    let replacing = panel
        .storage
        .as_deref()
        .is_some_and(GameStorage::has_saved_checkpoint);
    if let Some(nav) = panel.nav.as_deref_mut() {
        let runtime = panel.runtime.as_deref();
        if ui.recovery.is_some()
            || !ui.open
            || keys.just_pressed(KeyCode::F9)
            || (choice.is_some() && !save_requested)
        {
            nav.pending_save = None;
        }
        if let Some(pending) = nav.pending_save.as_mut() {
            if let Some(game) = runtime.filter(|game| {
                game.is_ready()
                    && game.session().source_hash() == pending.source
                    && replacing == pending.replacing
                    && game
                        .session()
                        .state()
                        .tick
                        .checked_sub(pending.started)
                        .is_some_and(|elapsed| elapsed <= 1800)
            }) {
                let state = game.session().state();
                if !pending.settled(state.tick, state.objects.values().any(|o| o.in_motion)) {
                    return;
                }
                messages.write(NativeGameplayCommand::Save);
            } else {
                ui.feedback = "Sauvegarde annulée. Réessayez lorsque la scène est stable.".into();
            }
            nav.pending_save = None;
            return;
        }
        if save_requested {
            if replacing && !nav.confirm_save {
                nav.apply(Intent::ConfirmSave, &mut ui);
                *selection = PanelFocus::default();
                focus.0 = false;
                return;
            }
            nav.confirm_save = false;
            if let Some(game) = runtime.filter(|game| {
                game.is_ready() && game.session().state().objects.values().any(|o| o.in_motion)
            }) {
                nav.apply(Intent::Visit(Page::Saves), &mut ui);
                nav.pending_save = Some(navigation::PendingSave {
                    source: game.session().source_hash(),
                    replacing,
                    started: game.session().state().tick,
                    still_since: None,
                });
                ui.open = true;
                ui.feedback.clear();
                focus.0 = false;
                *selection = PanelFocus::default();
                return;
            }
            if nav.page == Page::Pause {
                nav.apply(Intent::Visit(Page::Saves), &mut ui);
            }
            messages.write(NativeGameplayCommand::Save);
            return;
        }
    }
    // A native save or quit request is consumed on FixedUpdate.
    if panel
        .nav
        .as_deref()
        .is_some_and(|nav| nav.page == Page::Pause)
        && (keys.just_pressed(KeyCode::F5)
            || keys.just_pressed(KeyCode::F9)
            || matches!(&choice, Some(PanelChoice::Command(_))))
        && let Some(nav) = panel.nav.as_deref_mut()
    {
        nav.apply(Intent::Visit(Page::Saves), &mut ui);
    }
    if keys.just_pressed(KeyCode::F5) {
        messages.write(NativeGameplayCommand::Save);
    }
    if keys.just_pressed(KeyCode::F9) {
        messages.write(NativeGameplayCommand::ResumeNextLaunch {
            allow_compatible_edits: false,
        });
    }
    let deliberate = keys.any_just_pressed([KeyCode::Enter, KeyCode::Space])
        || panel
            .mouse
            .as_deref()
            .is_some_and(|mouse| mouse.just_pressed(MouseButton::Left));
    if let Some(PanelChoice::RequestNarrative(resident, generation)) = choice
        && deliberate
        && ui.open
        && narrative.resident == Some(resident)
        && narrative.generation == generation
    {
        narrative.request_serial = narrative.request_serial.wrapping_add(1);
        narrative.requested = true;
        narrative.candidate = None;
        narrative.status = super::NarrativeStatus::Local;
        return;
    }
    if let Some(PanelChoice::Command(command)) = choice {
        messages.write(command);
    } else if let Some(PanelChoice::CrossSolo(request)) = choice
        && let Some(storage) = panel.storage.as_deref_mut()
    {
        queue_passage(storage, &mut ui, request, &panel.passage_window);
    }
}

/// Both ordinary interaction and a pinned local replay must select the door
/// currently offered by the real panel. Physics and quests are checked again
/// during the same fixed-step transaction.
pub(super) fn queue_passage(
    storage: &mut GameStorage,
    ui: &mut NativeGameplayUi,
    request: DoorRequest,
    window: &super::solo_passage::PassageWindow,
) -> bool {
    if ui.open
        && window.accepts_input()
        && ui.recovery.is_none()
        && ui
            .last_view
            .as_ref()
            .and_then(|view| view.crossing.as_ref())
            .is_some_and(|(visible, _)| *visible == request)
        && let GameStorage::Linked(linked) = storage
        && linked.passage.queue(request)
    {
        ui.feedback = "Vérification du passage…".into();
        return true;
    }
    false
}

fn revealed_scroll(
    layout: &ComputedNode,
    transform: &UiGlobalTransform,
    button: &ComputedNode,
    button_transform: &UiGlobalTransform,
) -> f32 {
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
    let maximum = (layout.content_size().y - layout.size().y + layout.scrollbar_size.y).max(0.0);
    ((layout.scroll_position.y + offset) * scale).clamp(0.0, maximum * scale)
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
        let reset_scroll = self
            .nav
            .as_deref_mut()
            .is_some_and(|nav| std::mem::take(&mut nav.reset_scroll));
        if reset_scroll {
            scroll.y = 0.0;
            focus.revealed = None;
        }
        let mut order = Vec::new();
        for child in children.iter() {
            if let Ok(actions) = self.action_area.get(child) {
                let _ = actions;
                order.extend(self.nested.iter_descendants(child));
            } else {
                order.push(child);
            }
        }
        let storage = self.storage.as_deref();
        // Recreated rows can receive Pressed while the player still holds
        // the button over an old action. Never turn that into another order.
        let fresh_click = self
            .mouse
            .as_deref()
            .is_some_and(|mouse| mouse.just_pressed(MouseButton::Left));
        let choices: Vec<_> = order
            .into_iter()
            .filter_map(|entity| {
                let (_, choice, interaction, node, ..) = self.buttons.get(entity).ok()?;
                let available = choice.enabled(storage, can_retry);
                (node.display != Display::None && available).then(|| {
                    (
                        entity,
                        choice.clone(),
                        interaction.is_changed()
                            && *interaction == Interaction::Pressed
                            && fresh_click,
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
            .and_then(|choice| choices.iter().position(|(_, item, _)| item == choice));
        // Never redirect activation when the selected target or passage vanishes.
        let lost_context = current.is_none()
            && focus
                .choice
                .as_ref()
                .is_some_and(PanelChoice::depends_on_context);
        let current = current.unwrap_or(0);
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
        let stale_activation = lost_context
            || (current == 0
                && clicked.is_none()
                && choice.depends_on_context()
                && focus.choice.as_ref() != Some(choice)
                && !down
                && !up
                && !tab);
        focus.choice = Some(choice.clone());
        for (candidate, _, interaction, _, _, _, mut outline) in &mut self.buttons {
            outline.set_if_neq(button_outline(
                candidate == *entity || *interaction == Interaction::Hovered,
            ));
        }
        if clicked.is_some() {
            focus.revealed = Some(*entity);
        } else if !reset_scroll
            && focus.revealed != Some(*entity)
            && let Ok((_, _, _, _, button, button_transform, _)) = self.buttons.get(*entity)
            && button.size().y > 0.0
            && layout.size().y > 0.0
        {
            scroll.y = revealed_scroll(layout, transform, button, button_transform);
            focus.revealed = Some(*entity);
        }
        (!stale_activation
            && (clicked.is_some() || keys.any_just_pressed([KeyCode::Enter, KeyCode::Space])))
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
    (
        &'static mut Text,
        &'static mut Visibility,
        &'static mut TextFont,
    ),
    (With<Hud>, Without<Panel>, Without<RecoveryTerrainStatus>),
>;

#[derive(SystemParam)]
pub(super) struct ReadingPreferences<'w, 's> {
    navigation: ResMut<'w, Navigation>,
    preferences: Option<Res<'w, crate::player_controller::LocalPlayerPreferences>>,
    narrative: ResMut<'w, super::NarrativeStage>,
    spoken: Option<ResMut<'w, crate::gameplay::audio::SpokenLine>>,
    blockage: Res<'w, super::blockage::BlockageHint>,
    followers: Query<
        'w,
        's,
        (
            &'static crate::DomainEntityId,
            &'static crate::gameplay::DangerMotionState,
        ),
    >,
    parts: Query<
        'w,
        's,
        (
            &'static crate::authoring_buildings::BuildingPartIdentity,
            &'static Transform,
            &'static crate::authoring_buildings::ProjectionRapierColliderHandle,
        ),
    >,
    last_scale: Local<'s, Option<u16>>,
    resume: Local<'s, Option<(bool, bool, &'static str)>>,
}

impl ReadingPreferences<'_, '_> {
    fn passage_openings(&self) -> Option<Vec<follower_clearance::Opening>> {
        use crate::authoring_buildings::BuildingPartIdentity;
        use forge_world::building_layout::PartRole;
        use std::collections::BTreeMap;
        let mut parts: BTreeMap<_, (Option<Transform>, Option<Transform>)> = BTreeMap::new();
        for (BuildingPartIdentity { building, role, .. }, transform, _) in &self.parts {
            let item = parts.entry(*building).or_default();
            let slot = match role {
                PartRole::Floor => &mut item.0,
                PartRole::EntranceLintel => &mut item.1,
                _ => continue,
            };
            if slot.replace(*transform).is_some() {
                return None;
            }
        }
        parts
            .into_values()
            .map(|(floor, lintel)| {
                Some(follower_clearance::Opening {
                    floor: floor?,
                    lintel: lintel?,
                })
            })
            .collect()
    }

    fn append_waiting_followers(
        &self,
        view: &mut GameView,
        runtime: &GameplayRuntime,
        language: &str,
    ) {
        let session = runtime.session();
        let document = session.document();
        let state = session.state();
        let mut waiting: Vec<_> = self
            .followers
            .iter()
            .filter(|(_, motion)| motion.follow_status == crate::gameplay::FollowStatus::Waiting)
            .filter_map(|(id, _)| {
                Some((
                    document.actor(id.0)?.name.as_str(),
                    state.actors.get(&id.0)?,
                ))
            })
            .collect();
        if waiting.is_empty() {
            return;
        }
        let openings = self.passage_openings();
        let doors: Vec<_> = document
            .objects
            .iter()
            .filter_map(|definition| {
                if !matches!(definition.kind, ObjectKind::Door { .. }) {
                    return None;
                }
                let object = state.objects.get(&definition.id)?;
                if object.destroyed || object.consumed || object.in_motion {
                    return None;
                }
                let half = definition.physics.body_half_extents_m;
                Some(follower_clearance::Door {
                    center: crate::gameplay::engine(object.position),
                    half: Vec3::new(half.x, half.y, half.z),
                    rotation: Quat::from_array(object.rotation_xyzw),
                    open: object.open,
                })
            })
            .collect();
        let profile = crate::gameplay::npc_navigation_profile(document);
        let target = state
            .actors
            .get(&document.player)
            .filter(|actor| actor.active && actor.vitality > 0)
            .map(|actor| crate::gameplay::engine(actor.position));
        waiting.sort_unstable_by_key(|(name, _)| *name);
        for (name, actor) in waiting.into_iter().take(4) {
            view.summary.push('\n');
            let reason = openings
                .as_deref()
                .zip(target)
                .and_then(|(openings, target)| {
                    follower_clearance::explain(
                        crate::gameplay::engine(actor.position),
                        target,
                        profile.height_m,
                        profile.radius_m,
                        profile.step_m,
                        openings,
                        &doors,
                    )
                });
            view.summary.push_str(&forge_core::localization::text(
                language,
                reason.unwrap_or("passage.follower_wait"),
                &[("name", name)],
                None,
            ));
        }
    }
}

fn append_status_line(view: &mut GameView, language: &str, key: Option<&str>) {
    if let Some(key) = key {
        view.summary.push('\n');
        view.summary
            .push_str(&forge_core::localization::text(language, key, &[], None));
    }
}

fn refresh_narrative(
    narrative: &mut super::NarrativeStage,
    view: &mut GameView,
    runtime: &GameplayRuntime,
    ui: &NativeGameplayUi,
    preferences: &forge_core::player_preferences::PlayerPreferences,
) {
    let resident = if ui.open && ui.recovery.is_none() && !view.suspended {
        view.dialogues.first().map(|(actor, _)| *actor)
    } else {
        None
    };
    narrative.project(
        resident,
        runtime.session(),
        preferences,
        &mut view.dialogues,
    );
    if let Some(id) = resident
        && let Some(person) = runtime.session().document().actor(id)
        && preferences.narrative.mode != forge_core::player_preferences::NarrativeMode::Local
        && preferences.narrative.local_port.is_some()
        && !preferences.narrative.model.is_empty()
        && !runtime.session().village_choices(id).is_empty()
    {
        view.narrative_label = Some((
            id,
            narrative.generation,
            forge_core::localization::text(
                &preferences.audio.language,
                "village.service.ask",
                &[("resident", &person.name)],
                None,
            ),
        ));
    }
    let status_key = match narrative.status {
        super::NarrativeStatus::Local => None,
        super::NarrativeStatus::Pending => Some("village.service.pending"),
        super::NarrativeStatus::Fallback => Some("village.service.fallback"),
        super::NarrativeStatus::Assisted => Some("village.service.assisted"),
    };
    append_status_line(view, &preferences.audio.language, status_key);
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "One native view reads simulation and current Rapier visibility; UI never fabricates observations"
)]
#[expect(
    clippy::too_many_lines,
    reason = "One Bevy system projects a consistent session snapshot into all HUD queries"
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
    mut reading: ReadingPreferences,
) {
    let defaults = forge_core::player_preferences::PlayerPreferences::default();
    let preferences = reading
        .preferences
        .as_deref()
        .map_or(&defaults, |value| value.get());
    let scale = preferences.text_scale_percent;
    let mut view =
        game_view_with_preferences(runtime.session(), preferences, reading.spoken.as_deref());
    reading.append_waiting_followers(&mut view, &runtime, &preferences.audio.language);
    append_status_line(
        &mut view,
        &preferences.audio.language,
        reading.blockage.message(),
    );
    let context = rapier.single().ok();
    let player = player.single().ok();
    reading
        .navigation
        .append_offer(runtime.session(), &mut view);
    filter_visibility(&mut view, &runtime, context.as_ref(), player);
    if let Some(linked) = storage.linked() {
        view.suspended = linked.passage.blocked();
        if view.suspended {
            view.actions.clear();
            view.dialogues.clear();
        } else if ui.recovery.is_none() {
            view.update_passage(linked, &runtime);
        }
    }
    reading.navigation.dialogue(&mut view, &mut ui);
    // Keep nearby speakers available without starting speech before the player chooses one.
    let nearby = (reading.navigation.page != Page::Dialogue && ui.recovery.is_none())
        .then(|| std::mem::take(&mut view.dialogues));
    refresh_narrative(
        &mut reading.narrative,
        &mut view,
        &runtime,
        &ui,
        preferences,
    );
    view.refresh_feedback(&runtime, &ui, &preferences.audio.language);
    if let Some(spoken) = reading.spoken.as_deref_mut() {
        spoken.dialogue_actor = view.dialogues.first().map(|(actor, _)| *actor);
    }
    if let Some(nearby) = nearby {
        view.dialogues = nearby;
    }
    let on_saves = ui.open
        && ui.recovery.is_none()
        && !view.suspended
        && matches!(reading.navigation.page, Page::Saves | Page::Pause);
    if !on_saves {
        *reading.resume = None;
    } else if reading.resume.is_none() || storage.is_changed() {
        *reading.resume = Some(storage.resume_summary(&runtime));
    }
    let can_resume = reading.resume.as_ref().map_or_else(
        || storage.has_saved_checkpoint() && !storage.blocked(),
        |v| v.0,
    );
    if ui.recovery.is_none() && !view.suspended {
        view.sheet = Some(reading.navigation.project(
            runtime.session(),
            &view,
            ui.open,
            reading.resume.as_ref().map(|v| v.2),
            reading.preferences.is_some(),
        ));
    }
    let show_session = view
        .sheet
        .as_ref()
        .is_none_or(|sheet| matches!(sheet.page, Page::Pause | Page::Saves));
    let compatible = reading.resume.as_ref().map_or(can_resume, |v| v.1);
    refresh_panels(
        &ui,
        &storage,
        (can_resume, compatible),
        show_session,
        &mut session_buttons,
        &mut panels,
    );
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
    refresh_hud(
        &mut hud,
        &view,
        &ui,
        &runtime,
        scale,
        can_resume,
        reading.preferences.is_some(),
    );
    let scale_changed = *reading.last_scale != Some(scale);
    *reading.last_scale = Some(scale);
    if ui.last_view.as_ref() == Some(&view) && !scale_changed {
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
    render_actions(&mut commands, area, &view, &font, f32::from(scale) / 100.0);
    ui.last_view = Some(view);
}

fn panel_feedback(
    runtime: &GameplayRuntime,
    latest: &str,
    passage_prompt: bool,
    language: &str,
) -> String {
    let label = |key| forge_core::localization::text(language, key, &[], None);
    if latest == "action refused: wait for physical objects to settle before saving" {
        return label("save.moving_object");
    }
    if latest.is_empty() && runtime.error().is_none() && runtime.has_queued_actions() {
        return label("action.pending");
    }
    let notice = runtime
        .error()
        .or_else(|| runtime.interaction_notice(passage_prompt));
    let Some(notice) = notice else {
        return if latest.is_empty() && !passage_prompt {
            label("action.completed")
        } else {
            latest.into()
        };
    };
    // Preserve the exact gameplay refusal in the command receipt and diagnostics.
    let message = match notice {
        "action refused: target out of range" => label("action.too_far"),
        "action refused: target is occluded" => label("action.occluded"),
        "action refused: party combat: rest cannot start here" => label("action.rest_unavailable"),
        _ => notice.to_owned(),
    };
    if latest.is_empty() {
        message
    } else {
        format!("{latest}\n{message}")
    }
}

fn refresh_hud(
    hud: &mut HudQuery,
    view: &GameView,
    ui: &NativeGameplayUi,
    runtime: &GameplayRuntime,
    scale: u16,
    can_resume: bool,
    has_preferences: bool,
) {
    if let Ok((mut text, mut visibility, mut font)) = hud.single_mut() {
        let wanted = FontSize::Px(17.0 * f32::from(scale) / 100.0);
        if !matches!((font.font_size, wanted), (FontSize::Px(current), FontSize::Px(next)) if (current - next).abs() < f32::EPSILON)
        {
            font.font_size = wanted;
        }
        *visibility = if ui.open && view.sheet.as_ref().is_none_or(|s| s.page != Page::Dialogue) {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        let next = readiness_caption(runtime.is_ready(), runtime.error().is_some()).map_or_else(
            || {
                if let Some(sheet) = &view.sheet {
                    return sheet.hud.trim().to_owned();
                }
                let shortcuts = if can_resume {
                    "G : actions et dialogue · F5 : sauvegarder · F9 : reprise"
                } else {
                    "G : actions et dialogue · F5 : sauvegarder"
                };
                let shortcuts = if has_preferences {
                    format!("{shortcuts} · F3 : préférences")
                } else {
                    shortcuts.to_owned()
                };
                let mut status = view.status_text();
                status.push('\n');
                status.push_str(&shortcuts);
                if let Some((_, passage)) = &view.crossing {
                    status.push_str("\nG · ");
                    status.push_str(passage);
                }
                status
            },
            str::to_owned,
        );
        if text.0 != next {
            text.0 = next;
        }
    }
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

pub(super) fn visible_target(
    runtime: &GameplayRuntime,
    context: &RapierContext,
    player: Entity,
    id: EntityId,
) -> bool {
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
            && context
                .zip(player)
                .is_some_and(|(context, (player, ..))| visible_target(runtime, context, player, id))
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
    // Only offer orders for a visible follower and a target with confirmed contact.
    let companions = view
        .actions
        .iter()
        .filter_map(|(_, action)| match action {
            GameAction::SetTacticalOrder {
                companion,
                order: Some(forge_gameplay::TacticalOrder::Follow),
            } => Some(*companion),
            _ => None,
        })
        .collect::<Vec<_>>();
    let enemies = view
        .actions
        .iter()
        .filter_map(|(_, action)| match action {
            GameAction::Attack { target } => Some(*target),
            _ => None,
        })
        .collect::<Vec<_>>();
    let doc = runtime.session().document();
    for companion in companions {
        for &target in &enemies {
            if let Some((ally, foe)) = doc.actor(companion).zip(doc.actor(target)) {
                view.actions.push((
                    format!("{} · Attaquer {}", ally.name, foe.name),
                    GameAction::SetTacticalOrder {
                        companion,
                        order: Some(forge_gameplay::TacticalOrder::Attack { target }),
                    },
                ));
            }
        }
    }
}
#[allow(
    clippy::type_complexity,
    reason = "Disjoint Bevy recovery control filters"
)]
fn refresh_panels(
    ui: &NativeGameplayUi,
    storage: &GameStorage,
    (can_resume, compatible): (bool, bool),
    show_session: bool,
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
            PanelChoice::Command(NativeGameplayCommand::Quit) => true,
            _ if storage.blocked() => false,
            PanelChoice::Command(NativeGameplayCommand::Save) => ui.recovery.is_none(),
            PanelChoice::Command(NativeGameplayCommand::StartFresh) => ui.recovery.is_some(),
            PanelChoice::Command(NativeGameplayCommand::ResumeNextLaunch {
                allow_compatible_edits,
            }) => {
                if *allow_compatible_edits {
                    compatible && storage.linked().is_none()
                } else {
                    can_resume
                }
            }
            _ => continue,
        };
        let display = if available && show_session {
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
#[derive(Component)]
struct PanelHelp;
#[derive(Component)]
struct PanelLining;

fn flanks(page: Page) -> bool {
    matches!(
        page,
        Page::Techniques
            | Page::Character
            | Page::Craft
            | Page::Alchemy
            | Page::Orders
            | Page::Relations
            | Page::Party
            | Page::Trade
            | Page::Camp
            | Page::Factions
    )
}

#[allow(
    clippy::type_complexity,
    clippy::needless_pass_by_value,
    reason = "Panel geometry follows the visible page without touching world cameras"
)]
fn place_panel(
    ui: Res<NativeGameplayUi>,
    mut panels: Query<(&mut Node, &mut BackgroundColor, &mut ScrollPosition), With<Panel>>,
    mut linings: Query<&mut nautical::chrome::MarineFrame, With<PanelLining>>,
    mut headings: Query<&mut Node, (With<PanelHelp>, Without<Panel>)>,
    menus: Option<Res<NativeMenuRequest>>,
    mut visible: Query<&mut Visibility, With<Panel>>,
    mut previous: Local<Option<(Page, forge_gameplay::InterfaceStyle, u8, bool)>>,
) {
    if menus
        .as_deref()
        .is_some_and(|m| m.active || m.display.is_some())
    {
        for mut v in &mut visible {
            *v = Visibility::Hidden;
        }
    }
    let current = ui
        .last_view
        .as_ref()
        .and_then(|v| v.sheet.as_ref())
        .map(|s| (s.page, s.style, s.design.width_percent, s.design.show_art));
    if *previous == current {
        return;
    }
    *previous = current;
    let (page, style, width, ornament) = current.unwrap_or_default();
    let factor = if width == 0 {
        1.
    } else {
        f32::from(width) / 100.
    };
    let dialogue = page == Page::Dialogue;
    let shop = page == Page::Merchant;
    let spread =
        shop || flanks(page) || matches!(page, Page::Bag | Page::Journal | Page::Spellbook);
    for (mut node, mut backdrop, mut scroll) in &mut panels {
        // The next layout must start at the top even if the previous menu
        // revealed a deeply nested choice immediately before the transition.
        scroll.y = 0.;
        node.padding = UiRect::all(px(if spread { 0. } else { 38. }));
        node.border = UiRect::all(px(if spread { 0. } else { 1. }));
        for mut lining in &mut linings {
            lining.0 = ornament && !spread && style == forge_gameplay::InterfaceStyle::Marine;
        }
        node.top = if spread {
            percent(2.)
        } else if dialogue {
            Val::Auto
        } else {
            Val::Percent(7.)
        };
        node.bottom = if dialogue {
            Val::Percent(5.)
        } else {
            Val::Auto
        };
        let (base, cap) = match page {
            p if flanks(p) => (94., 5000.),
            Page::Merchant => (90., 1850.),
            Page::Bag => (96., 5000.),
            Page::Storage | Page::Trade | Page::Loot => (54., 1140.),
            Page::Journal | Page::Spellbook => (84., 5000.),
            Page::Map => (63., 1700.),
            Page::Dialogue => (43., 980.),
            Page::Pause => (23., 600.),
            Page::Saves => (54., 1500.),
            _ => (36., 850.),
        };
        node.width = percent((base * factor).min(96.));
        node.max_width = if dialogue || spread || page == Page::Saves {
            Val::Auto
        } else {
            px(cap * factor)
        };
        node.max_height = Val::Percent(if spread {
            96.
        } else if dialogue {
            45.
        } else {
            84.
        });
        backdrop.0 = if spread {
            Color::NONE
        } else {
            navigation::palette(style).0
        };
        node.left = if spread || dialogue || page == Page::Saves {
            percent((100. - (base * factor).min(96.)) * 0.5)
        } else {
            percent(3.)
        };
    }
    for mut heading in &mut headings {
        heading.display = if page == Page::Explore {
            Display::Flex
        } else {
            Display::None
        };
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Nested Bevy grid layout keeps row and cell styles with their parent"
)]
fn render_grids(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
) {
    let font = &ui.0;
    let (deep, surface, _) = navigation::palette(sheet.style);
    let accent = nautical::accent(&sheet.design);
    let face = |size: f32| TextFont {
        font: font.clone(),
        font_size: FontSize::Px(size * scale),
        ..default()
    };
    parent
        .spawn(Node {
            width: Val::Percent(100.),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Start,
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|row| {
            for (side_index, grid) in sheet.grids.iter().enumerate() {
                row.spawn((
                    nautical::part(format!("shop-{side_index}")),
                    Node {
                        width: Val::Percent(44.),
                        padding: UiRect::all(px(32.)),
                        row_gap: Val::Px(8.),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    BackgroundColor(deep),
                ))
                .with_children(|side| {
                    nautical::edging(side, ui, sheet.design.show_art, 0.26)
                        .insert(nautical::part(format!("trim-shop-{side_index}")));
                    side.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: px(12. * scale),
                        ..default()
                    })
                    .with_children(|heading| {
                        if sheet.design.show_art
                            && let Some(texture) = &ui.1
                        {
                            heading.spawn((
                                nautical::part(format!("shop-seal-{side_index}")),
                                nautical::tile(texture, if side_index == 0 { 9 } else { 0 }),
                                Node {
                                    width: px(42. * scale),
                                    height: px(42. * scale),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                            ));
                        }
                        heading.spawn((
                            nautical::part(format!("shop-title-{side_index}")),
                            Text::new(grid.title.clone()),
                            nautical::title_face(ui, 24. * scale),
                            TextColor(accent),
                        ));
                    });
                    side.spawn((
                        nautical::part(format!("shop-rule-{side_index}")),
                        Node {
                            width: Val::Percent(100.),
                            height: px(1.),
                            ..default()
                        },
                        BackgroundColor(accent),
                    ));
                    for (items, cells) in [(&grid.filters, false), (&grid.cells, true)] {
                        side.spawn(Node {
                            width: Val::Percent(100.),
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::SpaceBetween,
                            row_gap: Val::Px(5.),
                            ..default()
                        })
                        .with_children(|flow| {
                            for (item_index, (label, intent)) in items.iter().enumerate() {
                                flow.spawn((
                                    nautical::part(format!(
                                        "{}-{side_index}-{item_index}",
                                        if cells { "goods" } else { "filter" }
                                    )),
                                    Button,
                                    BorderColor::all(if !cells && label.starts_with('◆') {
                                        accent
                                    } else {
                                        Color::srgba(0.82, 0.65, 0.37, 0.46)
                                    }),
                                    PanelChoice::Navigate(*intent),
                                    button_outline(false),
                                    bevy::ui::prelude::AccessibleLabel::new(label.clone()),
                                    Node {
                                        border: UiRect::all(px(1.)),
                                        border_radius: BorderRadius::all(px(5. * scale)),
                                        width: Val::Percent(16.1),
                                        min_height: Val::Px(if cells {
                                            78. * scale
                                        } else {
                                            35. * scale
                                        }),
                                        flex_direction: FlexDirection::Column,
                                        padding: UiRect::all(Val::Px(4.)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    },
                                    BackgroundColor(surface),
                                ))
                                .with_children(|cell| {
                                    if cells && sheet.design.show_art {
                                        nautical::object_part(
                                            cell,
                                            ui,
                                            label,
                                            43. * scale,
                                            Some(format!("goods-{side_index}-{item_index}-icon")),
                                        );
                                    }
                                    cell.spawn((
                                        nautical::part(format!(
                                            "{}-{side_index}-{item_index}-caption",
                                            if cells { "goods" } else { "filter" }
                                        )),
                                        Text::new(label.clone()),
                                        face(14.),
                                        TextColor(if cells { Color::WHITE } else { accent }),
                                    ));
                                });
                            }
                            if cells {
                                for item_index in items.len()..30 {
                                    flow.spawn((
                                        nautical::part(format!("goods-{side_index}-{item_index}")),
                                        Node {
                                            border: UiRect::all(px(1.)),
                                            border_radius: BorderRadius::all(px(5. * scale)),
                                            width: Val::Percent(16.1),
                                            min_height: Val::Px(78. * scale),
                                            ..default()
                                        },
                                        BorderColor::all(Color::srgba(0.82, 0.65, 0.37, 0.27)),
                                        BackgroundColor(Color::srgba(0.65, 0.8, 0.88, 0.055)),
                                    ));
                                }
                            }
                        });
                    }
                });
            }
        });
}

#[expect(
    clippy::too_many_lines,
    reason = "Sheet layers are spawned in paint order with shared typography"
)]
fn render_sheet(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    view: &GameView,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
) {
    if flanks(sheet.page) {
        if !sheet.tabs.is_empty() {
            nautical::tabs(parent, sheet, ui, scale);
        }
        nautical::columns(parent, sheet, ui, scale, |p| {
            render_choices(p, view, sheet, ui, scale);
        });
        let notice = view
            .feedback
            .lines()
            .filter(|line| {
                !matches!(
                    *line,
                    "Nouvelle partie." | "Approchez un objet ou un personnage pour interagir."
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !notice.is_empty() {
            parent.spawn((
                nautical::part("notice"),
                Text::new(notice),
                nautical::title_face(ui, 18. * scale),
                TextColor(nautical::accent(&sheet.design)),
                BackgroundColor(navigation::palette(sheet.style).0),
            ));
        }
        return;
    }
    let font = &ui.0;
    let (deep, _, _) = navigation::palette(sheet.style);
    let accent = nautical::accent(&sheet.design);
    let face = |size: f32| TextFont {
        font: font.clone(),
        font_size: FontSize::Px(size * scale),
        ..default()
    };
    let spread = matches!(sheet.page, Page::Bag | Page::Journal | Page::Spellbook);
    if spread {
        nautical::tabs(parent, sheet, ui, scale);
    }
    let book = nautical::book(parent, sheet, ui, scale);
    if !book && sheet.page != Page::Bag {
        nautical::banner(parent, sheet, ui, scale);
    }
    if sheet.page == Page::Bag {
        nautical::inventory(parent, sheet, ui, scale);
    }
    if let Some(item) = sheet.inspect {
        parent.spawn((
            inspection::Inspect(item),
            Node {
                align_self: AlignSelf::Center,
                ..default()
            },
        ));
    }
    if !sheet.markers.is_empty() {
        parent
            .spawn((
                nautical::part("map"),
                Node {
                    width: Val::Percent(100.),
                    height: Val::Px(248. * scale),
                    flex_shrink: 0.,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(deep),
            ))
            .with_children(|map| {
                for (i, (name, x, z)) in sheet.markers.iter().enumerate() {
                    map.spawn((
                        nautical::part(format!("marker-{i}")),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(*x),
                            top: Val::Percent(*z),
                            width: Val::Px(9.),
                            height: Val::Px(9.),
                            ..default()
                        },
                        BackgroundColor(accent),
                    ));
                    map.spawn((
                        nautical::part(format!("place-{i}")),
                        Text::new(name),
                        face(13.),
                        TextColor(Color::WHITE),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(x.min(70.)),
                            top: Val::Percent(*z + 4.),
                            max_width: Val::Percent(30.),
                            ..default()
                        },
                    ));
                }
            });
    }
    let feedback = view
        .feedback
        .lines()
        .filter(|line| {
            sheet.page == Page::Explore
                || !matches!(
                    *line,
                    "Nouvelle partie." | "Approchez un objet ou un personnage pour interagir."
                )
        })
        .collect::<Vec<_>>()
        .join("\n");
    for (key, text, color) in [
        (
            "body",
            if book || sheet.page == Page::Bag {
                ""
            } else {
                sheet.text.trim()
            },
            Color::WHITE,
        ),
        ("notice", feedback.trim(), accent),
    ] {
        if !text.is_empty() {
            parent.spawn((
                nautical::part(key),
                Text::new(text),
                face(16.),
                TextColor(color),
                Node {
                    flex_shrink: 0.,
                    width: Val::Percent(100.),
                    ..default()
                },
            ));
        }
    }
    if !sheet.grids.is_empty() {
        render_grids(parent, sheet, ui, scale);
    }
    render_choices(parent, view, sheet, ui, scale);
}

fn render_choices(
    parent: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    view: &GameView,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
) {
    let spread = matches!(sheet.page, Page::Bag | Page::Journal | Page::Spellbook)
        || !sheet.tabs.is_empty() && flanks(sheet.page);
    let mut ordinal = 0;
    let mut row = |label: &str, choice: PanelChoice| {
        nautical::command(ordinal, parent, sheet, ui, scale, label, choice);
        ordinal += 1;
    };
    if sheet.page == Page::Dialogue
        && let Some((id, generation, label)) = &view.narrative_label
    {
        row(label, PanelChoice::RequestNarrative(*id, *generation));
    }
    for &index in &sheet.actions {
        let Some((label, action)) = view.actions.get(index) else {
            continue;
        };
        if let Some((request, text)) = &view.crossing
            && matches!(action,GameAction::SetDoor{object,open:false} if *object==request.door)
        {
            row(text, PanelChoice::CrossSolo(*request));
        }
        row(
            label,
            PanelChoice::Command(NativeGameplayCommand::Action(action.clone())),
        );
    }
    for (label, intent) in &sheet.choices {
        if spread && matches!(intent, Intent::Close | Intent::Visit(Page::Explore)) {
            continue;
        }
        if sheet.page == Page::Bag && matches!(intent, Intent::Inspect(_)) {
            continue;
        }
        row(label, PanelChoice::Navigate(*intent));
    }
}

fn render_actions(
    commands: &mut Commands,
    area: Entity,
    view: &GameView,
    ui_font: &UiFont,
    scale: f32,
) {
    let font = &ui_font.0;
    commands.entity(area).with_children(|parent| {
        if let Some(sheet) = &view.sheet {
            render_sheet(parent, view, sheet, ui_font, scale);
            return;
        }
        parent.spawn((
            Text::new({
                let mut text = view.status_text();
                for (_, line) in &view.dialogues {
                    text.push('\n');
                    text.push_str(line);
                }
                text
            }),
            TextFont {
                font: font.clone(),
                font_size: FontSize::Px(16.0 * scale),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
        if view.actions.is_empty() && !view.suspended {
            parent.spawn((
                Text::new("Approchez une cible visible pour interagir."),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(15.0 * scale),
                    ..default()
                },
                TextColor(Color::srgb(0.73, 0.78, 0.82)),
            ));
        }
        if let Some((id, generation, label)) = &view.narrative_label {
            choice_button(
                parent,
                label,
                PanelChoice::RequestNarrative(*id, *generation),
                font,
            );
        }
        for (label, action) in &view.actions {
            if let Some((request, text)) = &view.crossing
                && *action
                    == (GameAction::SetDoor {
                        object: request.door,
                        open: false,
                    })
            {
                choice_button(parent, text, PanelChoice::CrossSolo(*request), font);
            }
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
        GameAction::UseAbility { target, .. }
        | GameAction::Attack { target }
        | GameAction::Stabilize { target }
        | GameAction::Raise { target } => target,
        GameAction::StartWorkshop { station, .. } => station,
        GameAction::BeginLongRest { .. }
        | GameAction::FinishLongRest
        | GameAction::InterruptLongRest
        | GameAction::CancelWorkshop
        | GameAction::FinishWorkshop
        | GameAction::PrepareSpell { .. }
        | GameAction::BuyCharacterTalent { .. }
        | GameAction::RaiseCharacterAttribute { .. }
        | GameAction::ConsolidatePractice { .. }
        | GameAction::CreatePlayerCharacter { .. }
        | GameAction::SetEquipment { .. }
        | GameAction::CancelEffect { .. }
        | GameAction::AcceptTrade { .. }
        | GameAction::CancelTrade { .. }
        | GameAction::RecoverDefeated
        | GameAction::RunScript { .. }
        | GameAction::StartCinematic { .. }
        | GameAction::SkipCinematic
        | GameAction::InterruptCinematic
        | GameAction::InterruptDoorGesture => return None,
        GameAction::BuyFromShop { vendor, .. } => vendor,
        GameAction::RecruitCompanion { companion }
        | GameAction::DismissCompanion { companion }
        | GameAction::SetTacticalOrder { companion, .. } => companion,
        GameAction::ProposeTrade { recipient, .. } => recipient,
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
    game_view_with_preferences(
        session,
        &forge_core::player_preferences::PlayerPreferences::default(),
        None,
    )
}

fn journal_summary(session: &GameSession) -> String {
    let document = session.document();
    session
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
        .join(" · ")
}

fn game_view_with_preferences(
    session: &GameSession,
    preferences: &forge_core::player_preferences::PlayerPreferences,
    spoken: Option<&crate::gameplay::audio::SpokenLine>,
) -> GameView {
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
    let quests = journal_summary(session);
    let mut vitals = format!(
        "Vitalité {} · Endurance {}",
        player.vitality, player.stamina
    );
    if let Some(protection) = session.effective_attack_protection(document.player)
        && (!player.equipped.is_empty()
            || document
                .actor(document.player)
                .is_some_and(|actor| protection > actor.protection))
    {
        let _ = write!(vitals, " · Protection {protection}");
    }
    // Rank and experience are authored rules; without them the HUD is unchanged.
    let progression_enabled = document.simulation.as_ref().is_some_and(|simulation| {
        simulation.progression.is_some() || !simulation.encounter_experience.is_empty()
    });
    if progression_enabled {
        let experience = session
            .actor_experience(document.player)
            .unwrap_or_default();
        let rank = session.actor_rank(document.player).unwrap_or(1);
        let _ = write!(vitals, " · Rang {rank} · {experience} XP");
    }
    // A defeated player has no authored action until a return rule restores them.
    let defeated = !player.active || player.vitality == 0;
    if defeated {
        vitals.push_str("\nÀ terre. Sauvegardez ou quittez depuis le menu (G).");
    }
    let mut view = GameView {
        summary: format!(
            "{vitals}\nInventaire : {}\nQuêtes : {}",
            if inventory.is_empty() {
                "vide"
            } else {
                &inventory
            },
            if quests.is_empty() { "aucune" } else { &quests }
        ),
        ..default()
    };
    if !defeated {
        actor_actions(session, &mut view, preferences);
        object_actions(session, &mut view);
        workshop::expand_transfers(session, &mut view, 1);
        equipment_actions(session, &mut view);
        if let Some(config) = document
            .game_interface()
            .filter(|p| p.preparation_slots > 0)
        {
            let ready = session.prepared_spells(document.player);
            for &ability in document.ability_ids_for(document.player) {
                let Some(skill) = document
                    .simulation
                    .as_ref()
                    .and_then(|s| s.ability(ability))
                else {
                    continue;
                };
                if !config.spells.contains(&ability) {
                    continue;
                }
                let prepared = !ready.contains(&ability);
                if prepared && ready.len() >= usize::from(config.preparation_slots) {
                    continue;
                }
                let verb = if prepared {
                    "Préparer"
                } else {
                    "Libérer l’emplacement de"
                };
                view.actions.push((
                    format!("{verb} {}", skill.name),
                    GameAction::PrepareSpell { ability, prepared },
                ));
            }
        }
        party::append(session, &mut view);
        workshop::append(session, &mut view);
    }
    view.status_start = view.summary.len();
    temporal::append(session, &mut view);
    cinematics::append(session, &mut view, preferences, spoken);
    view
}
fn equipment_actions(session: &GameSession, view: &mut GameView) {
    let source = session.document();
    let player = &session.state().actors[&source.player];
    for id in player.inventory.keys() {
        let Some(item) = source.item(*id) else {
            continue;
        };
        let Some(gear) = item.equipment() else {
            continue;
        };
        let worn = player.equipped.get(&gear.slot) == Some(id);
        if !worn
            && gear
                .required_ability
                .is_some_and(|ability| !source.ability_ids_for(source.player).contains(&ability))
        {
            continue;
        }
        let label = if worn {
            format!(
                "Retirer {} (−{} en protection)",
                item.name, gear.attack_protection_bonus
            )
        } else if let Some(previous) = player
            .equipped
            .get(&gear.slot)
            .and_then(|id| source.item(*id))
        {
            format!(
                "Remplacer {} par {} ({})",
                previous.name,
                item.name,
                gear.slot.label()
            )
        } else {
            format!(
                "Équiper {} (+{} en protection)",
                item.name, gear.attack_protection_bonus
            )
        };
        view.actions.push((
            label,
            GameAction::SetEquipment {
                slot: gear.slot,
                item: (!worn).then_some(*id),
            },
        ));
    }
}

fn actor_actions(
    session: &GameSession,
    view: &mut GameView,
    preferences: &forge_core::player_preferences::PlayerPreferences,
) {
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
            let translated = document
                .audio
                .as_ref()
                .and_then(|audio| {
                    audio.binding(
                        forge_gameplay::SoundTarget::Dialogue {
                            node: dialogue.node,
                        },
                        &preferences.audio.language,
                    )
                })
                .and_then(|binding| binding.subtitle.as_deref());
            let original_node = actor
                .dialogue
                .and_then(|id| document.dialogue(id))
                .and_then(|definition| {
                    definition
                        .nodes
                        .iter()
                        .find(|node| node.id == dialogue.node)
                })
                .map(|node| node.text.as_str());
            let text = translated_dialogue(&dialogue.text, original_node, translated);
            view.dialogues.push((
                actor.id,
                if preferences.show_speaker {
                    format!("{} : {}", actor.name, text)
                } else {
                    text
                },
            ));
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

fn translated_dialogue(view: &str, source: Option<&str>, translation: Option<&str>) -> String {
    match (source, translation) {
        (Some(source), Some(translation)) if !source.is_empty() => {
            view.strip_suffix(source).map_or_else(
                || view.to_owned(),
                |prefix| format!("{prefix}{translation}"),
            )
        }
        _ => view.to_owned(),
    }
}
fn object_actions(session: &GameSession, view: &mut GameView) {
    let document = session.document();
    let state = session.state();
    let pending = state
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.door_gesture.as_ref())
        .filter(|gesture| gesture.actor == document.player);
    if pending.is_some() {
        view.summary
            .push_str("\nGeste en cours : le contact sera vérifié automatiquement.");
        view.actions.push((
            "Interrompre le geste".into(),
            GameAction::InterruptDoorGesture,
        ));
    }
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
            ObjectKind::Door { .. } if pending.is_none() => view.actions.push((
                door_action_label(&object.name, current.open),
                GameAction::SetDoor {
                    object: object.id,
                    open: !current.open,
                },
            )),
            ObjectKind::Container { .. } => container_actions(session, object.id, view),
            ObjectKind::Prop | ObjectKind::Door { .. } => (),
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

fn container_actions(session: &GameSession, object: EntityId, view: &mut GameView) {
    if let Some(summary) = session.container_summary(object) {
        view.summary.push('\n');
        view.summary.push_str(&summary);
    }
    for action in session.container_transfer_requests(session.document().player, object) {
        if let Some(label) = session.container_action_label(&action) {
            view.actions.push((label, action));
        }
    }
}

fn door_action_label(name: &str, open: bool) -> String {
    if open {
        format!("[ ] {name} — ouverte : fermer")
    } else {
        format!("[|] {name} — fermée : ouvrir")
    }
}
pub(super) fn distance_squared(a: forge_core::Vec3, b: forge_core::Vec3) -> f32 {
    (a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)
}
fn quest_status_label(status: QuestStatus) -> &'static str {
    status.label()
}

#[test]
fn native_hud_keeps_timed_protection_visible_without_an_equipped_item() {
    use forge_gameplay::{
        AbilityDefinition, AbilityEffect, AbilityTarget, ActionObservation, ActorObservation,
        Condition, EffectStacking, GameRequest, GameSession, PhysicsFrame, SimulationDefinition,
        TimedEffectDefinition,
    };
    let (_, mut document) = super::tests::fixture();
    let actor = document.player;
    document.actors[0].protection = 1;
    let ability = forge_core::EntityId::deterministic("native/shield");
    let effect = forge_core::EntityId::deterministic("native/ward");
    let document = document
        .with_simulation_definition(Some(SimulationDefinition {
            effects: vec![TimedEffectDefinition {
                id: effect,
                name: "Bouclier".into(),
                duration_ms: 100,
                attack_protection_bonus: 9,
                stacking: EffectStacking::Reject,
                exclusive_with: vec![],
            }],
            abilities: vec![AbilityDefinition {
                id: ability,
                name: "Se protéger".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 5,
                item_costs: vec![],
                effects: vec![AbilityEffect::Timed { effect }],
            }],
            actor_abilities: std::collections::BTreeMap::from([(actor, vec![ability])]),
            ..SimulationDefinition::default()
        }))
        .unwrap();
    let hash = forge_core::ContentHash::from_bytes([6; 32]);
    let mut game = GameSession::new(document.clone(), hash).unwrap();
    assert!(!game_view(&game).summary.contains("Protection"));
    game.execute(
        &GameRequest {
            command_id: forge_core::CommandId::deterministic("native/protect"),
            expected_sequence: game.state().sequence,
            actor,
            action: GameAction::UseAbility {
                ability,
                target: actor,
            },
        },
        ActionObservation {
            line_of_sight: true,
            ..ActionObservation::default()
        },
    )
    .unwrap();
    let mut game = GameSession::resume(document, hash, &game.save_bytes().unwrap(), false).unwrap();
    assert!(game.state().actors[&actor].equipped.is_empty());
    assert!(game_view(&game).summary.contains("Protection 10"));
    game.advance_frame(&PhysicsFrame {
        source_hash: hash,
        tick: game.state().tick + 1,
        simulation_step_ns: Some(100_000_000),
        actors: vec![ActorObservation {
            actor,
            position: game.state().actors[&actor].position,
        }],
        objects: vec![],
        contacts: vec![],
        heat: vec![],
        danger: vec![],
    })
    .unwrap();
    assert_eq!(game.effective_attack_protection(actor), Some(1));
    assert!(!game_view(&game).summary.contains("Protection"));
}

#[cfg(test)]
mod terrain_retry_tests {
    use super::*;
    use crate::native_gameplay::{NativeGameplayUi, NativeGraphicsStatus};
    use forge_project::VisualQualityTier;

    #[test]
    fn translation_preserves_reaction_and_falls_back_when_source_missing() {
        assert_eq!(
            translated_dialogue("Réaction\nBonjour", Some("Bonjour"), Some("Hello")),
            "Réaction\nHello"
        );
        assert_eq!(
            translated_dialogue("Bonjour", Some("Bonjour"), Some("Hello")),
            "Hello"
        );
        assert_eq!(
            translated_dialogue("Réaction\nBonjour", Some("Autre"), Some("Hello")),
            "Réaction\nBonjour"
        );
        assert_eq!(
            translated_dialogue("Bonjour", Some("Bonjour"), None),
            "Bonjour"
        );
    }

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
    fn out_of_range_action_does_not_redirect_confirmation_to_save() {
        let (_, document) = crate::native_gameplay::tests::fixture();
        let player = document.player;
        let mut runtime = GameplayRuntime::new(
            document,
            forge_core::ContentHash::from_bytes([4; 32]),
            None,
            false,
        )
        .unwrap();
        runtime.set_enabled(true);
        let (_, action) = game_view(runtime.session())
            .actions
            .into_iter()
            .find(|(_, action)| matches!(action, GameAction::SetDoor { .. }))
            .expect("nearby door");
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .init_resource::<crate::native_gameplay::NarrativeStage>()
            .insert_resource(NativeGameplayUi {
                open: false,
                feedback: String::new(),
                last_view: None,
                recovery: None,
            })
            .insert_resource(PlayerInputFocus(true))
            .add_message::<NativeGameplayCommand>()
            .add_systems(Update, input);
        let panel = app
            .world_mut()
            .spawn((Panel, Node::default(), ScrollPosition::default()))
            .id();
        let mut row = |command| {
            app.world_mut()
                .spawn((
                    ChildOf(panel),
                    Button,
                    PanelChoice::Command(command),
                    button_outline(false),
                ))
                .id()
        };
        row(NativeGameplayCommand::Save);
        let door = row(NativeGameplayCommand::Action(action));
        assert!(press(&mut app, &[KeyCode::KeyG]).is_empty());
        assert!(press(&mut app, &[KeyCode::Tab]).is_empty());
        runtime
            .session
            .observe_position(player, forge_core::Vec3::new(100., 1., 0.))
            .unwrap();
        assert!(game_view(runtime.session()).actions.is_empty());
        app.world_mut().despawn(door);
        assert!(press(&mut app, &[KeyCode::Enter]).is_empty());
        assert_eq!(
            press(&mut app, &[KeyCode::Enter]),
            [NativeGameplayCommand::Save]
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Both input paths exercise the same visible panel and choices."
    )]
    fn keyboard_and_pointer_use_the_same_visible_panel_choices() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .init_resource::<crate::native_gameplay::NarrativeStage>()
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
        let save = save.expect("save button");
        // A newly rendered row under an already held button is not a new click.
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        mouse.clear();
        app.world_mut()
            .entity_mut(save)
            .insert(Interaction::Pressed);
        assert!(press(&mut app, &[]).is_empty());
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.press(MouseButton::Left);
        app.world_mut()
            .entity_mut(save)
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

    #[test]
    fn requesting_a_village_line_requires_the_current_resident_and_an_explicit_action() {
        use crate::native_gameplay::NarrativeStage;

        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .insert_resource(NativeGameplayUi {
                open: true,
                feedback: String::new(),
                last_view: None,
                recovery: None,
            })
            .insert_resource(PlayerInputFocus(true))
            .add_message::<NativeGameplayCommand>()
            .add_systems(Update, input);
        let resident = EntityId::deterministic("market/resident");
        app.insert_resource(NarrativeStage {
            resident: Some(resident),
            generation: 1,
            ..default()
        });
        let mut action = None;
        app.world_mut()
            .spawn((Panel, Node::default(), ScrollPosition::default()))
            .with_children(|panel| {
                action = Some(
                    panel
                        .spawn((
                            Button,
                            PanelChoice::RequestNarrative(resident, 1),
                            button_outline(false),
                        ))
                        .id(),
                );
            });

        // An outstanding Enter cannot activate a newly focused choice.
        assert!(press(&mut app, &[KeyCode::Enter]).is_empty());
        assert!(!app.world().resource::<NarrativeStage>().requested);
        assert!(press(&mut app, &[]).is_empty());
        assert!(press(&mut app, &[KeyCode::Enter]).is_empty());
        let stage = app.world().resource::<NarrativeStage>();
        assert!(stage.requested);
        assert_eq!(stage.request_serial, 1);

        // A row rendered before a change of dialogue cannot request another line.
        let mut stage = app.world_mut().resource_mut::<NarrativeStage>();
        stage.generation = 2;
        stage.requested = false;
        assert!(press(&mut app, &[KeyCode::Space]).is_empty());
        assert!(!app.world().resource::<NarrativeStage>().requested);
        app.world_mut()
            .entity_mut(action.unwrap())
            .insert(PanelChoice::RequestNarrative(resident, 2));
        assert!(press(&mut app, &[KeyCode::Space]).is_empty());
        assert_eq!(app.world().resource::<NarrativeStage>().request_serial, 1);
        assert!(press(&mut app, &[KeyCode::Space]).is_empty());
        assert_eq!(app.world().resource::<NarrativeStage>().request_serial, 2);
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
            .init_resource::<crate::native_gameplay::NarrativeStage>()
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
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F5);
        app.update();
        assert!(
            app.world()
                .resource::<Messages<NativeGameplayCommand>>()
                .is_empty()
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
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

#[test]
fn an_old_action_receipt_cannot_contradict_a_later_refusal_or_save() {
    let (zone, document) = super::tests::fixture();
    let mut runtime =
        GameplayRuntime::new(document, zone.head().content_hash().unwrap(), None, false).unwrap();
    let refusal = "action refused: wait for physical objects to settle before saving";
    assert!(panel_feedback(&runtime, refusal, false, "fr").contains("Un objet bouge"));
    assert!(panel_feedback(&runtime, refusal, false, "en").contains("still moving"));
    assert_eq!(
        panel_feedback(&runtime, "Sauvegarde reprise.", true, "fr"),
        "Sauvegarde reprise."
    );
    assert!(panel_feedback(&runtime, "", false, "fr").contains("Approchez"));
    runtime.acknowledge_action(4, true);
    assert_eq!(runtime.feedback(), "Action acceptée · étape 4");
    assert_eq!(
        panel_feedback(&runtime, "", false, "fr"),
        "Action effectuée."
    );
    let mut view = GameView {
        summary: "Terminez la quête liée à cette porte.".into(),
        passage_issue: Some((
            runtime.session().document().objects[0].id,
            PassageIssue::Arrival,
        )),
        ..default()
    };
    view.feedback = panel_feedback(&runtime, "", view.passage_prompt(), "fr");
    assert_eq!(view.status_text(), view.summary);
    for latest in ["Passage fermé.", "Partie sauvegardée."] {
        assert_eq!(panel_feedback(&runtime, latest, true, "fr"), latest);
        assert_eq!(panel_feedback(&runtime, latest, false, "fr"), latest);
    }
    runtime.acknowledge_action(4, false);
    assert_eq!(runtime.feedback(), "Action déjà appliquée · étape 4");
    assert!(panel_feedback(&runtime, "", true, "fr").is_empty());
    for (diagnostic, fr, en) in [
        (
            "action refused: target out of range",
            "Rapprochez-vous pour interagir.",
            "Move closer to interact.",
        ),
        (
            "action refused: target is occluded",
            "Un obstacle bloque l’accès.",
            "An obstacle blocks the way.",
        ),
        (
            "action refused: party combat: rest cannot start here",
            "Impossible de camper ici. Éloignez-vous des ennemis puis réessayez.",
            "You can’t camp here. Move away from enemies and try again.",
        ),
    ] {
        runtime.report_interaction_error(diagnostic.into());
        assert_eq!(panel_feedback(&runtime, "", false, "fr"), fr);
        assert_eq!(panel_feedback(&runtime, "", true, "en"), en);
        assert_eq!(runtime.feedback(), diagnostic);
    }
    runtime.report_interaction_error("Un personnage occupe le passage.".into());
    for prompt in [false, true] {
        assert_eq!(
            panel_feedback(&runtime, "", prompt, "fr"),
            "Un personnage occupe le passage."
        );
        assert!(
            panel_feedback(&runtime, "Sauvegarde impossible.", prompt, "fr")
                .contains("Sauvegarde impossible.")
        );
    }
}
