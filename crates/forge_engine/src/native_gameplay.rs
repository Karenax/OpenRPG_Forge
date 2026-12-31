//! Native presentation and persistence for the existing authored gameplay adapter.
//!
//! The window supplies commands only. Rapier, `GameplayPlugin` and `GameSession`
//! remain the sole authorities for movement, observations and consequences.
use crate::gameplay::{GameplayPlugin, GameplayRuntime, GameplaySet};
use bevy::prelude::*;
use forge_core::{CommandId, ContentHash};
use forge_gameplay::{GameAction, GameRequest, GameplayDocument, native_storage::StartIntent};
use forge_project::{
    authoring::playtest::PlaytestSnapshot, zone_authoring::session::ZoneEditSession,
};
use std::path::Path;
use std::sync::OnceLock;

mod blockage;
mod graphics;
mod narrative;
mod observations;
mod presentation;
mod qualification;
mod report;
mod solo_passage;
mod storage;
pub use graphics::{NativeGraphicsCommand, NativeGraphicsStatus};
pub use narrative::{NarrativeCandidate, NarrativeStage, NarrativeStatus};
pub use presentation::{
    AvatarPreview, AvatarStyle, NativeMenuRequest, NativeOverlayFocus, attach_player_bookmarks,
    install_party_portrait,
};
pub use presentation::{nautical, render_interface_preview, render_interface_preview_at};
pub use solo_passage::{SoloAreaNames, SoloDestination, SoloTransitionError};
#[cfg(test)]
mod tests;

/// Load the shared native UI font into this game's asset collection.
#[must_use]
pub fn native_ui_font(fonts: &mut Assets<Font>) -> FontSource {
    static UI_FONT: OnceLock<(Handle<Font>, Font)> = OnceLock::new();
    let (handle, font) = UI_FONT.get_or_init(|| {
        choose_native_ui_font(include_bytes!("../assets/fonts/NotoSans-Regular.ttf"))
    });
    if let Err(error) = fonts.get_or_insert_with(handle.id(), || font.clone()) {
        tracing::warn!(%error, "Could not insert the bundled game UI font");
        return FontSource::default();
    }
    FontSource::Handle(handle.clone())
}

fn choose_native_ui_font(primary: &[u8]) -> (Handle<Font>, Font) {
    const NOTO_SANS: Handle<Font> =
        bevy::asset::uuid_handle!("478c558e-a716-533c-960c-03438f628dfa");
    const FIRA_MONO: Handle<Font> =
        bevy::asset::uuid_handle!("5f9173ce-3d05-5ade-b74c-7eed06570d54");
    let font = Font::from_bytes(primary.to_vec());
    // Font::from_bytes stores the data. Registration checks that Bevy can read it.
    let mut font_context = bevy::text::FontCx::default();
    if font_context
        .collection
        .register_fonts(font.data.clone(), None)
        .is_empty()
    {
        tracing::warn!("Using the bundled Fira Mono game UI font");
        let fallback =
            Font::from_bytes(include_bytes!("../assets/fonts/FiraMono-Medium.ttf").to_vec());
        (FIRA_MONO, fallback)
    } else {
        (NOTO_SANS, font)
    }
}

/// Inputs to normal native commands, also usable by bounded qualification harnesses.
#[derive(Message, Clone, Debug, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "Keep the public command API and avoid allocating each gameplay action in the Bevy queue"
)]
pub enum NativeGameplayCommand {
    Action(GameAction),
    Save,
    /// The next process restores this exact saved revision; the live player is not teleported.
    ResumeNextLaunch {
        allow_compatible_edits: bool,
    },
    /// Explicit recovery after a refused resume; the saved party remains intact.
    StartFresh,
    Quit,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, SystemSet)]
pub enum NativeGameplayUiSet {
    Input,
    Presentation,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, SystemSet)]
pub struct NativeGameplayReadinessSet;

/// The host's final per-frame projection observation for a bounded replay.
/// A replay may exit only after the current frame is actually observed ready.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct NativeScenarioProjection {
    pub frame: u32,
    pub ready: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, SystemSet)]
pub struct NativeScenarioEvidenceSet;

#[derive(Resource, Default)]
struct CommandResult {
    sequence: u64,
    last: Option<(NativeGameplayCommand, Result<(), String>)>,
    last_error: Option<String>,
    pending_action: Option<GameRequest>,
    completed_action: Option<(GameRequest, Result<(), String>)>,
}

#[derive(Resource)]
pub struct NativeGameplayUi {
    open: bool,
    feedback: String,
    last_view: Option<presentation::GameView>,
    recovery: Option<String>,
}
impl NativeGameplayUi {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }
    #[must_use]
    pub const fn is_recovering(&self) -> bool {
        self.recovery.is_some()
    }
    pub fn close(&mut self) {
        if self.recovery.is_none() && !self.last_view.as_ref().is_some_and(|view| view.suspended) {
            self.open = false;
        }
    }
}

/// A validated immutable launch, prepared before player startup.
pub struct PreparedNativeGameplay {
    runtime: GameplayRuntime,
    storage: storage::GameStorage,
    observations: Option<observations::ObservationSink>,
    resumed: bool,
    recovery: Option<String>,
    report: Option<report::ReportSink>,
}
impl PreparedNativeGameplay {
    /// A zone without RPG definitions stays a walk. No document or authored file is changed.
    pub fn from_archive(
        archive: &[u8],
        save_root: &Path,
        observation_path: Option<&Path>,
    ) -> Result<Option<Self>, String> {
        Self::from_archive_with_intent(archive, save_root, observation_path, StartIntent::Legacy)
    }

    /// Prepare a standalone launch while enforcing its explicit start intent.
    pub fn from_archive_with_intent(
        archive: &[u8],
        save_root: &Path,
        observation_path: Option<&Path>,
        intent: StartIntent,
    ) -> Result<Option<Self>, String> {
        let zone = ZoneEditSession::from_archive_bytes(archive)?;
        let source = zone.head().content_hash()?;
        let snapshot = PlaytestSnapshot::from_zone(zone.head(), source)?;
        let Some(document) = snapshot.gameplay().cloned() else {
            return if matches!(intent, StartIntent::Resume(_)) {
                Err("Cette carte ne contient plus de partie à reprendre.".into())
            } else {
                Ok(None)
            };
        };
        Self::from_document_with_intent(
            document,
            source,
            forge_core::bytes_sha256(archive),
            save_root,
            observation_path,
            intent,
        )
        .map(Some)
    }

    #[cfg(test)]
    fn from_document(
        document: GameplayDocument,
        source: ContentHash,
        archive_hash: ContentHash,
        save_root: &Path,
        observation_path: Option<&Path>,
    ) -> Result<Self, String> {
        Self::from_document_with_intent(
            document,
            source,
            archive_hash,
            save_root,
            observation_path,
            StartIntent::Legacy,
        )
    }

    fn from_document_with_intent(
        document: GameplayDocument,
        source: ContentHash,
        archive_hash: ContentHash,
        save_root: &Path,
        observation_path: Option<&Path>,
        intent: StartIntent,
    ) -> Result<Self, String> {
        document.validate().map_err(|e| e.to_string())?;
        let mut storage = storage::GameStorage::open(save_root, &document)?;
        let (save, compatible) = storage.requested_resume_with_intent(&document, intent)?;
        let (runtime, resumed, recovery) =
            match GameplayRuntime::new(document.clone(), source, save.as_deref(), compatible) {
                Ok(runtime) => (runtime, save.is_some(), None),
                Err(error) if save.is_some() => (
                    GameplayRuntime::new(document, source, None, false)?,
                    false,
                    Some(error),
                ),
                Err(error) => return Err(error),
            };
        Self::finish_preparation(
            runtime,
            storage,
            archive_hash,
            observation_path,
            resumed,
            recovery,
        )
    }

    fn finish_preparation(
        runtime: GameplayRuntime,
        storage: storage::GameStorage,
        archive_hash: ContentHash,
        observation_path: Option<&Path>,
        resumed: bool,
        recovery: Option<String>,
    ) -> Result<Self, String> {
        let source = runtime.session().source_hash();
        let functional = runtime
            .session()
            .document()
            .functional_hash()
            .map_err(|e| e.to_string())?;
        let mut observations = observation_path
            .map(|path| observations::ObservationSink::new(path, source, archive_hash, functional))
            .transpose()?;
        let report = std::env::var_os("FORGE_GAME_REPORT_PATH")
            .map(|path| report::ReportSink::new(Path::new(&path), source, archive_hash, functional))
            .transpose()?;
        if let Some(sink) = observations.as_mut() {
            sink.boot(
                &runtime,
                resumed,
                storage.metadata()?.as_ref(),
                recovery.as_deref(),
            )?;
        }
        Ok(Self {
            runtime,
            storage,
            observations,
            resumed,
            recovery,
            report,
        })
    }

    /// Call after configuring the existing `PlayerControllerPlugin`, before `App::run`.
    pub fn install(self, app: &mut App) -> Result<(), String> {
        if self.resumed {
            let position = self.runtime.session().state().actors
                [&self.runtime.session().document().player]
                .position;
            crate::PlayerSpawnPoint::rebase_before_start(
                app.world_mut(),
                Vec3::new(position.x, position.y, position.z),
            )?;
        }
        let feedback = if self
            .storage
            .linked()
            .is_some_and(|linked| linked.passage.arriving())
        {
            "Chargement de la partie…"
        } else if self.resumed {
            "Sauvegarde reprise."
        } else {
            "Nouvelle partie."
        };
        presentation::install_navigation(app);
        app.insert_resource(self.runtime)
            .insert_resource(self.storage)
            .insert_resource(NativeGameplayUi {
                open: self.recovery.is_some(),
                feedback: self.recovery.as_ref().map_or_else(|| feedback.into(), |error| format!("Reprise refusée : {error}. Choisissez une reprise compatible, une nouvelle partie ou Quitter. La simulation reste suspendue.")),
                last_view: None,
                recovery: self.recovery,
            })
            .add_message::<NativeGameplayCommand>()
            .init_resource::<CommandResult>()
            .init_resource::<blockage::BlockageHint>()
            .init_resource::<NarrativeStage>()
            .add_systems(
                FixedUpdate,
                blockage::observe.after(crate::PlayerControllerSet::Observe),
            )
            .add_plugins(GameplayPlugin)
            .add_systems(PostStartup, presentation::spawn)
            .add_systems(
                Update,
                presentation::input.in_set(NativeGameplayUiSet::Input),
            )
            .add_systems(
                Update,
                (presentation::scroll, presentation::refresh)
                    .chain()
                    .after(NativeGameplayUiSet::Input)
                    .in_set(NativeGameplayUiSet::Presentation),
            )
            .add_systems(
                FixedUpdate,
                readiness
                    .in_set(NativeGameplayReadinessSet)
                    .before(crate::PlayerControllerSet::Drive)
                    .before(GameplaySet::Drive),
            )
            .add_systems(
                FixedUpdate,
                process_commands
                    .after(crate::navigation::NavigationSet::Refresh)
                    .after(crate::PlayerControllerSet::Camera),
            );
        if let Some(observations) = self.observations {
            if std::env::var_os("FORGE_GAME_PURSUIT_TRACE").is_some_and(|value| value == "1") {
                app.init_resource::<crate::gameplay::PursuitSamples>()
                    .add_systems(
                        FixedUpdate,
                        observations::record_pursuit_trace
                            .after(GameplaySet::NpcDrive)
                            .before(bevy_rapier3d::prelude::PhysicsSet::SyncBackend),
                    );
            }
            if std::env::var_os("FORGE_GAME_VISUAL_CONTACTS").is_some_and(|value| value == "1") {
                app.init_resource::<crate::gameplay::visuals::VisualContactSamples>()
                    .add_systems(
                        PostUpdate,
                        crate::gameplay::visuals::collect_visual_contacts
                            .after(bevy::transform::TransformSystems::Propagate),
                    );
            }
            if std::env::var_os("FORGE_GAME_CONTACTS").is_some_and(|value| value == "1") {
                app.insert_resource(observations::ContactRecording::default())
                    .add_systems(
                        FixedUpdate,
                        observations::record_player_contacts
                            .after(crate::PlayerControllerSet::Observe),
                    );
            }
            app.insert_resource(observations).add_systems(
                FixedUpdate,
                observations::record
                    .run_if(observations::record_frames)
                    .after(process_commands)
                    .after(crate::PlayerControllerSet::Camera),
            );
        }
        install_exit_observers(app, self.report);
        qualification::install(app)?;
        Ok(())
    }
}

#[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct NativeGameplayExitReports;

fn install_exit_observers(app: &mut App, report: Option<report::ReportSink>) {
    let observations = app
        .world()
        .contains_resource::<observations::ObservationSink>();
    if !observations && report.is_none() {
        return;
    }
    // Some producers, including WindowPlugin, emit AppExit during Last. Finish
    // every Last producer before recording the exit, without another app update.
    app.init_schedule(NativeGameplayExitReports);
    app.world_mut()
        .resource_mut::<bevy::app::MainScheduleOrder>()
        .insert_after(Last, NativeGameplayExitReports);
    if observations {
        app.add_systems(NativeGameplayExitReports, observations::exit);
    }
    if let Some(report) = report {
        app.insert_resource(report)
            .add_systems(NativeGameplayExitReports, report::exit);
    }
}

// Bevy chooses an error if any producer requests one during the same update.
// A single process exit must therefore produce one consistent terminal record.
fn exit_outcome(exits: &mut MessageReader<bevy::app::AppExit>) -> Option<bool> {
    let mut seen = false;
    let mut success = true;
    for exit in exits.read() {
        seen = true;
        success &= exit.is_success();
    }
    seen.then_some(success)
}

/// Player/terrain readiness is supplied by the same walk adapter, never by the HUD.
#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn readiness(
    mut ready: ResMut<crate::PlayerSimulationReady>,
    projection: Option<Res<crate::gameplay::GameplayProjectionStatus>>,
    mut runtime: ResMut<GameplayRuntime>,
    mut storage: ResMut<storage::GameStorage>,
    ui: Res<NativeGameplayUi>,
    mut input: ResMut<crate::PendingPlayerControlCommand>,
    mut focus: ResMut<crate::PlayerInputFocus>,
) {
    let previous_enabled = runtime.enabled;
    let projection_ready = projection.is_some_and(|projection| projection.ready);
    if ui.recovery.is_some() || storage.blocked() {
        ready.0 = false;
        focus.0 = false;
        input.cancel_input();
        runtime.set_enabled(false);
    } else {
        let enabled = ready.0 && projection_ready && runtime.error().is_none();
        let session = runtime.session();
        if session
            .state()
            .actors
            .get(&session.document().player)
            .is_some_and(|actor| actor.vitality == 0)
        {
            focus.0 = false;
            input.cancel_input();
        }
        runtime.set_enabled(enabled);
        if enabled && let Err(error) = storage.consume_resume_request() {
            runtime.error = Some(error);
            runtime.set_enabled(false);
        }
    }
    if previous_enabled != runtime.enabled {
        tracing::debug!(target: "forge::gameplay", tick = runtime.session().state().tick,
            player_ready = ready.0, projection_ready, enabled = runtime.enabled,
            "native gameplay readiness changed");
    }
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "Bevy system parameters including the current fixed-step sight query"
)]
fn process_commands(
    mut messages: MessageReader<NativeGameplayCommand>,
    mut runtime: ResMut<GameplayRuntime>,
    mut storage: ResMut<storage::GameStorage>,
    mut ui: ResMut<NativeGameplayUi>,
    mut observations: Option<ResMut<observations::ObservationSink>>,
    mut last_result: ResMut<CommandResult>,
    mut exits: MessageWriter<bevy::app::AppExit>,
    sight: solo_passage::DoorSight,
) {
    observe_action_completion(&mut last_result, &runtime);
    // The host commits synchronously on this same thread, after physics
    // writeback and navigation refresh. Never drain ordinary commands to make
    // the transaction appear idle; they have priority over a competing click.
    if let storage::GameStorage::Linked(linked) = &mut *storage
        && linked.process(
            &mut runtime,
            &mut ui,
            !messages.is_empty() || last_result.pending_action.is_some(),
            &sight,
            &mut exits,
        )
    {
        return;
    }
    for command in messages.read() {
        if storage.blocked() && !matches!(command, NativeGameplayCommand::Quit) {
            continue;
        }
        let request = match command {
            NativeGameplayCommand::Action(action) => {
                request_for_action(&runtime, action.clone()).ok()
            }
            _ => None,
        };
        let result = match command {
            NativeGameplayCommand::Action(action) => queue_action(&mut runtime, action.clone()),
            NativeGameplayCommand::Save => storage.save_live_with_facing(&runtime, sight.facing()),
            NativeGameplayCommand::ResumeNextLaunch {
                allow_compatible_edits,
            } => storage.request_resume(
                runtime.session().document(),
                runtime.session().source_hash(),
                *allow_compatible_edits,
            ),
            NativeGameplayCommand::StartFresh => {
                if ui.recovery.is_some() {
                    storage
                        .cancel_resume(runtime.session().document())
                        .map(|()| {
                            ui.recovery = None;
                            ui.open = false;
                        })
                } else {
                    Err("La partie est déjà active. Une nouvelle partie se lance dans une nouvelle fenêtre.".into())
                }
            }
            NativeGameplayCommand::Quit => {
                exits.write(bevy::app::AppExit::Success);
                Ok(())
            }
        };
        if let Some(sink) = observations.as_deref_mut() {
            sink.command(command, &result, &storage.metadata(), &runtime);
        }
        last_result.sequence = last_result.sequence.saturating_add(1);
        if let Err(error) = &result {
            last_result.last_error = Some(error.clone());
        } else if let Some(request) = request {
            // A refused retry can have the same deterministic ID. Its previous
            // completion must not acknowledge or reject the newly queued action.
            last_result.completed_action = None;
            last_result.pending_action = Some(request);
        }
        last_result.last = Some((command.clone(), result.clone()));
        ui.feedback = match result {
            Ok(()) => match command {
                // The runtime supplies the acknowledgement or refusal when this action resolves.
                NativeGameplayCommand::Action(_) => String::new(),
                NativeGameplayCommand::Save => {
                    "Partie sauvegardée. F9 demande la reprise au prochain lancement.".into()
                }
                NativeGameplayCommand::ResumeNextLaunch { .. } => {
                    "Reprise demandée. Fermez puis relancez le jeu pour charger cette sauvegarde."
                        .into()
                }
                NativeGameplayCommand::StartFresh => {
                    "Nouvelle partie choisie. La sauvegarde précédente est conservée.".into()
                }
                NativeGameplayCommand::Quit => "Fermeture du jeu.".into(),
            },
            Err(error) => error,
        };
    }
}
fn observe_action_completion(result: &mut CommandResult, runtime: &GameplayRuntime) {
    if runtime.has_queued_actions() {
        return;
    }
    let Some(request) = result.pending_action.take() else {
        return;
    };
    let completion = if runtime
        .session()
        .state()
        .receipts
        .iter()
        .any(|receipt| receipt.request == request)
    {
        Ok(())
    } else {
        Err(runtime.feedback().to_owned())
    };
    if let Err(error) = &completion {
        result.last_error = Some(error.clone());
    }
    result.completed_action = Some((request, completion));
}

fn queue_action(runtime: &mut GameplayRuntime, action: GameAction) -> Result<(), String> {
    if runtime.has_queued_actions() {
        return Err("Attendez la fin de l’action précédente.".into());
    }
    let request = request_for_action(runtime, action)?;
    runtime.queue(request)
}
fn request_for_action(
    runtime: &GameplayRuntime,
    action: GameAction,
) -> Result<GameRequest, String> {
    let session = runtime.session();
    let sequence = session.state().sequence;
    let actor = session.document().player;
    let key = serde_json::to_vec(&("native-gameplay", session.source_hash(), sequence, &action))
        .map_err(|e| e.to_string())?;
    Ok(GameRequest {
        command_id: CommandId::deterministic(key),
        expected_sequence: sequence,
        actor,
        action,
    })
}
