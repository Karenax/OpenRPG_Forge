//! Runtime adapter for authored RPG definitions; state and consequences live in `forge_gameplay`.
use bevy::prelude::*;
use forge_core::{ContentHash, EntityId};
use forge_gameplay::{GameRequest, GameSession, GameplayDocument, GameplayEvent};
use std::collections::{BTreeMap, VecDeque};

pub mod audio;
mod cinematic_presentation;
mod danger_motion;
mod door_guard;
mod projection;
mod simulation;
pub mod visuals;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use danger_motion::PursuitSamples;
pub use danger_motion::{DangerMotionActor, DangerMotionState, FollowStatus};
pub use door_guard::{door_closures_are_clear, newly_closed_doors};
pub use projection::GameplayProjectionStatus;
pub use simulation::{actor_near_door_shape, door_shape_is_clear, observe_character_target};

/// The collider used for an authored non-player character.
#[must_use]
pub fn npc_collider() -> bevy_rapier3d::prelude::Collider {
    bevy_rapier3d::prelude::Collider::capsule_y(
        danger_motion::NPC_CAPSULE_HALF_SEGMENT_M,
        danger_motion::NPC_CAPSULE_RADIUS_M,
    )
}

/// Physical envelope selected by the validated gameplay document for its zone.
#[must_use]
pub fn npc_collider_for_document(document: &GameplayDocument) -> bevy_rapier3d::prelude::Collider {
    let profile = npc_navigation_profile(document);
    bevy_rapier3d::prelude::Collider::capsule_y(
        (profile.height_m - 2.0 * profile.radius_m) * 0.5,
        profile.radius_m,
    )
}

/// Resolve the zone's authored NPC profile, or the historical default.
#[must_use]
pub fn npc_navigation_profile(document: &GameplayDocument) -> crate::navigation::AgentProfile {
    let Some(profile) = document
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.navigation_profile)
    else {
        return crate::navigation::AgentProfile::default();
    };
    crate::navigation::AgentProfile {
        radius_m: profile.radius_m,
        height_m: profile.height_m,
        speed_mps: profile.speed_mps,
        step_m: profile.step_m,
        snap_m: profile.snap_m,
        max_slope_radians: profile.max_slope_radians,
    }
}

/// Runtime-owned identities never enter authored documents or game saves.
#[derive(Component, Default)]
pub struct GameplayBody {
    pub previous_velocity: Vec3,
}

enum InteractionFeedback {
    Hint,
    Message(String),
    Acknowledgement(String),
}

#[derive(Resource)]
pub struct GameplayRuntime {
    pub(crate) session: GameSession,
    pub(crate) entities: BTreeMap<EntityId, Entity>,
    pub(crate) pending: VecDeque<GameRequest>,
    pub(crate) last_events: Vec<GameplayEvent>,
    pub(crate) effects: Vec<GameplayEvent>,
    pub(crate) error: Option<String>,
    pub(crate) enabled: bool,
    pub(crate) player_settled: bool,
    feedback: InteractionFeedback,
}

impl GameplayRuntime {
    pub fn new(
        document: GameplayDocument,
        source_hash: ContentHash,
        save: Option<&[u8]>,
        compatible: bool,
    ) -> Result<Self, String> {
        let session = match save {
            Some(bytes) => GameSession::resume(document, source_hash, bytes, compatible),
            None => GameSession::new(document, source_hash),
        }
        .map_err(|e| e.to_string())?;
        Ok(Self::from_session(session))
    }

    /// The caller has already checked the complete save (possibly a multi-area envelope).
    pub(crate) fn from_session(session: GameSession) -> Self {
        Self {
            session,
            entities: BTreeMap::new(),
            pending: VecDeque::new(),
            last_events: Vec::new(),
            effects: Vec::new(),
            error: None,
            enabled: false,
            player_settled: false,
            feedback: InteractionFeedback::Hint,
        }
    }
    #[must_use]
    pub const fn session(&self) -> &GameSession {
        &self.session
    }
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    /// Full acknowledgement retained for playtest reports and sequence checks.
    #[must_use]
    pub fn feedback(&self) -> &str {
        match &self.feedback {
            InteractionFeedback::Hint => "Approchez un objet ou un personnage pour interagir.",
            InteractionFeedback::Message(text) | InteractionFeedback::Acknowledgement(text) => text,
        }
    }

    /// A specific passage prompt takes precedence over general guidance and acknowledgements.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub(crate) fn interaction_notice(&self, passage_prompt: bool) -> Option<&str> {
        match &self.feedback {
            InteractionFeedback::Message(text) => Some(text),
            InteractionFeedback::Hint if !passage_prompt => Some(self.feedback()),
            InteractionFeedback::Hint | InteractionFeedback::Acknowledgement(_) => None,
        }
    }

    pub(crate) fn acknowledge_action(&mut self, sequence: u64, applied: bool) {
        let status = if applied {
            "Action acceptée"
        } else {
            "Action déjà appliquée"
        };
        self.feedback =
            InteractionFeedback::Acknowledgement(format!("{status} · étape {sequence}"));
    }

    pub fn report_interaction_error(&mut self, error: String) {
        self.feedback = InteractionFeedback::Message(error);
    }
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.enabled && self.error.is_none()
    }
    #[must_use]
    pub fn has_queued_actions(&self) -> bool {
        !self.pending.is_empty()
    }
    pub fn queue(&mut self, request: GameRequest) -> Result<(), String> {
        if request.actor != self.session.document().player {
            return Err(
                "The player interaction adapter cannot supply another actor's observations".into(),
            );
        }
        if !self.enabled {
            return Err("Gameplay projection is not ready".into());
        }
        if self.pending.len() >= 32 {
            return Err("Gameplay command queue is full".into());
        }
        self.pending.push_back(request);
        Ok(())
    }
    pub fn save_bytes(&self) -> Result<Vec<u8>, String> {
        self.ensure_checkpoint_ready()?;
        self.session.save_bytes().map_err(|e| e.to_string())
    }

    /// Shared by the ordinary save and the linked solo transaction. Never serialize
    /// a transferred resident as a standalone game just to check the physics barrier.
    pub(crate) fn ensure_checkpoint_ready(&self) -> Result<(), String> {
        if !self.pending.is_empty() || !self.effects.is_empty() {
            return Err("Wait for queued actions and consequences before saving".into());
        }
        if !self.enabled || self.error.is_some() {
            return Err("Wait for a valid stable simulation before saving".into());
        }
        if !self.player_settled {
            return Err("Arrêtez le personnage sur un appui stable avant de sauvegarder.".into());
        }
        Ok(())
    }
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.pending.clear();
            self.player_settled = false;
        }
    }
    #[must_use]
    pub fn last_events(&self) -> &[GameplayEvent] {
        &self.last_events
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, SystemSet)]
pub enum GameplaySet {
    Project,
    Drive,
    NpcDrive,
    Observe,
}

pub struct GameplayPlugin;
impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        use bevy_rapier3d::prelude::PhysicsSet;
        app.add_message::<audio::SoundEffect>()
            .init_resource::<crate::navigation::NavigationRuntime>()
            .init_resource::<visuals::GameplayVisualPlan>()
            .init_resource::<visuals::GameplayVisualStatus>()
            .init_resource::<crate::navigation::NavigationPolicy>()
            .add_systems(Startup, projection::spawn)
            .add_systems(
                Startup,
                visuals::attach
                    .after(projection::spawn)
                    .after(crate::player_controller::PlayerSpawnSet),
            )
            .add_systems(PostUpdate, visuals::observe)
            .add_systems(
                FixedUpdate,
                cinematic_presentation::control.before(crate::PlayerControllerSet::Drive),
            )
            .add_systems(
                FixedUpdate,
                cinematic_presentation::project
                    .after(crate::PlayerControllerSet::Camera)
                    .after(GameplaySet::Observe),
            )
            .configure_sets(
                FixedUpdate,
                GameplaySet::Drive
                    .after(PhysicsSet::SyncBackend)
                    .before(PhysicsSet::StepSimulation),
            )
            .configure_sets(
                FixedUpdate,
                GameplaySet::Observe
                    .after(PhysicsSet::Writeback)
                    .after(crate::PlayerControllerSet::Observe)
                    .after(crate::player_motion_extension::PlayerMotionPublication),
            )
            .add_systems(
                FixedUpdate,
                simulation::remember_velocity.in_set(GameplaySet::Drive),
            )
            // NPC fleeing is a kinematic actuator.  It must publish its
            // requested translation before Rapier rebuilds its backend, and
            // therefore deliberately does not belong to the gameplay Drive
            // set (that set observes the post-backend physics state).
            .add_systems(
                FixedUpdate,
                danger_motion::drive
                    .in_set(GameplaySet::NpcDrive)
                    .after(crate::PlayerControllerSet::Drive)
                    .before(PhysicsSet::SyncBackend),
            )
            .add_systems(
                FixedUpdate,
                crate::navigation::guard
                    .in_set(crate::navigation::NavigationSet::Guard)
                    .after(crate::PlayerControllerSet::Drive)
                    .before(danger_motion::drive),
            )
            .add_systems(
                FixedUpdate,
                (
                    danger_motion::observe,
                    simulation::observe,
                    projection::synchronize,
                )
                    .chain()
                    .in_set(GameplaySet::Observe),
            )
            .add_systems(
                FixedUpdate,
                crate::navigation::refresh
                    .in_set(crate::navigation::NavigationSet::Refresh)
                    .after(GameplaySet::Observe),
            );
    }
}

pub(crate) fn neutral(v: Vec3) -> forge_core::Vec3 {
    forge_core::Vec3::new(v.x, v.y, v.z)
}
pub(crate) fn engine(v: forge_core::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}
