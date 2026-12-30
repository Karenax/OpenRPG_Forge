//! A local hand-off, not a `GameAction`. `Update` queues the selected identity.
//! `FixedUpdate` re-observes the live player after physics. Pending ordinary
//! commands take priority; only an idle scene can call the admitted host.
use super::{NativeGameplayUi, PreparedNativeGameplay, presentation, storage::GameStorage};
#[cfg(test)]
pub(super) mod tests;
use crate::gameplay::GameplayRuntime;
use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_rapier3d::prelude::ReadRapierContext;
use forge_core::{ContentHash, EntityId};
use forge_gameplay::{GameSession, ObjectKind, linked_solo::Storage, linked_solo_v2::StorageV2};
use std::sync::{Arc, OnceLock};

/// Read-only handle retained by the host across scene shutdown. A durable
/// revision alone is not consent to launch: the engine must also request exit.
#[derive(Clone)]
pub struct SoloDestination(Arc<OnceLock<ContentHash>>);

impl SoloDestination {
    #[must_use]
    pub fn get(&self) -> Option<&ContentHash> {
        self.0.get()
    }
}

/// A refusal guarantees that the source still owns play. If the commit cannot
/// be ruled out, the source must neither retry nor save over the destination.
#[derive(Debug)]
pub enum SoloTransitionError {
    Refused(String),
    Uncertain(String),
}

type TransitionV1 =
    dyn Fn(&mut Storage, &GameSession, EntityId) -> Result<(), SoloTransitionError> + Send + Sync;
type TransitionV2 = dyn Fn(&mut StorageV2, &GameSession, EntityId, Option<i32>) -> Result<(), SoloTransitionError>
    + Send
    + Sync;
enum Transition {
    OneWay(Box<TransitionV1>),
    RoundTrip(Box<TransitionV2>),
}

pub(super) enum LinkedSlot {
    OneWay(Box<Storage>),
    RoundTrip(Box<StorageV2>),
}
impl LinkedSlot {
    pub(super) fn scope(&self) -> &forge_gameplay::linked_solo::Scope {
        match self {
            Self::OneWay(slot) => slot.scope(),
            Self::RoundTrip(slot) => slot.scope(),
        }
    }
    pub(super) fn hash(&self) -> Option<ContentHash> {
        match self {
            Self::OneWay(slot) => slot.hash(),
            Self::RoundTrip(slot) => slot.hash(),
        }
    }
    pub(super) fn has_saved_checkpoint(&self) -> bool {
        match self {
            Self::OneWay(slot) => slot.has_saved_checkpoint(),
            Self::RoundTrip(slot) => slot.has_saved_checkpoint(),
        }
    }
    pub(super) fn resident(&self) -> Result<GameSession, String> {
        match self {
            Self::OneWay(slot) => slot.resident(),
            Self::RoundTrip(slot) => slot.resident(),
        }
    }
    pub(super) fn save_with_facing(
        &mut self,
        live: &GameSession,
        facing: Option<i32>,
    ) -> Result<ContentHash, String> {
        match self {
            Self::OneWay(slot) => slot.save(live),
            Self::RoundTrip(slot) => slot.save_with_facing(
                live,
                Some(facing.ok_or("La direction du joueur est indisponible.")?),
            ),
        }
    }
    pub(super) fn metadata(&self) -> Result<Option<serde_json::Value>, String> {
        match self {
            Self::OneWay(slot) => slot.metadata(),
            Self::RoundTrip(slot) => slot.metadata(),
        }
    }
    pub(super) fn copy_committed_save(
        &self,
        output: &std::path::Path,
    ) -> Result<serde_json::Value, String> {
        match self {
            Self::OneWay(slot) => slot.copy_committed_save(output),
            Self::RoundTrip(slot) => slot.copy_committed_save(output),
        }
    }
    pub(super) fn consume_resume_request(&mut self) -> Result<(), String> {
        match self {
            Self::OneWay(slot) => slot.consume_resume_request(),
            Self::RoundTrip(slot) => slot.consume_resume_request(),
        }
    }
    pub(super) fn request_resume(&mut self) -> Result<(), String> {
        match self {
            Self::OneWay(slot) => slot.request_resume(),
            Self::RoundTrip(slot) => slot.request_resume(),
        }
    }
}

pub(super) struct LinkedSolo {
    pub(super) slot: LinkedSlot,
    pub(super) passage: Passage,
    transition: Transition,
    destination: SoloDestination,
}

/// The door belongs to the immutable route validated for this scene. Movement
/// advances tick, not this action sequence. Never accept a stale menu activation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct DoorRequest {
    pub(super) door: EntityId,
    sequence: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Queued(DoorRequest),
    Arriving,
    Leaving,
    Uncertain,
}

/// The two names come from the resident and destination archives respectively.
pub struct SoloAreaNames {
    pub current: String,
    pub destination: String,
}

pub(super) struct Passage {
    door: Option<EntityId>,
    target_name: String,
    // V1 can only arrive at its unique target.
    resident_name: Option<String>,
    phase: Phase,
}

impl Passage {
    pub(super) fn blocked(&self) -> bool {
        matches!(self.phase, Phase::Leaving | Phase::Uncertain)
    }

    pub(super) fn arriving(&self) -> bool {
        self.phase == Phase::Arriving
    }

    pub(super) fn available(&self) -> bool {
        self.phase == Phase::Idle
    }

    pub(super) fn queue(&mut self, request: DoorRequest) -> bool {
        if self.available() && self.door == Some(request.door) {
            self.phase = Phase::Queued(request);
            return true;
        }
        false
    }

    /// The caller checks line of sight; this shared predicate is pure. In
    /// particular, viewing the menu never calls `prepare()`, which writes a checkpoint.
    pub(super) fn offer(&self, runtime: &GameplayRuntime) -> Option<(DoorRequest, String)> {
        let door = self.door?;
        if !self.available() || !eligible(runtime, door) {
            return None;
        }
        let name = &runtime.session().document().object(door)?.name;
        Some((
            DoorRequest {
                door,
                sequence: runtime.session().state().sequence,
            },
            format!(
                "Franchir « {name} » vers {} · sauvegarde automatique",
                self.target_name
            ),
        ))
    }
}

fn eligible(runtime: &GameplayRuntime, door: EntityId) -> bool {
    let session = runtime.session();
    let doc = session.document();
    let state = session.state();
    let Some(player) = state.actors.get(&doc.player) else {
        return false;
    };
    let Some(object) = state.objects.get(&door) else {
        return false;
    };
    let range = doc.profile.interaction_range_m;
    let distance = presentation::distance_squared(player.position, object.position);
    runtime.is_ready()
        && runtime.player_settled
        && !runtime.has_queued_actions()
        && runtime.effects.is_empty()
        && state.cinematic.is_none()
        && !state.requires_physics_revalidation
        && player.active
        && player.vitality > 0
        && matches!(
            doc.object(door).map(|d| &d.kind),
            Some(ObjectKind::Door { .. })
        )
        && object.open
        && !object.consumed
        && !object.destroyed
        && !object.in_motion
        && range.is_finite()
        && range > 0.0
        && distance.is_finite()
        && distance <= range * range
}

#[derive(SystemParam)]
pub(super) struct PassageWindow<'w, 's> {
    primary: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    closing: Option<Res<'w, Messages<bevy::window::WindowCloseRequested>>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
}

impl PassageWindow<'_, '_> {
    pub(super) fn accepts_input(&self) -> bool {
        self.primary.single().is_ok_and(|window| window.focused)
            && self.closing.as_deref().is_none_or(Messages::is_empty)
            && self.keys.as_ref().is_none_or(|keys| {
                !keys.any_just_pressed([
                    KeyCode::Escape,
                    KeyCode::F2,
                    KeyCode::KeyG,
                    KeyCode::F5,
                    KeyCode::F9,
                ])
            })
    }
}

#[derive(SystemParam)]
pub(super) struct DoorSight<'w, 's> {
    window: PassageWindow<'w, 's>,
    rapier: ReadRapierContext<'w, 's>,
    player: Query<'w, 's, Entity, With<crate::ForgePlayerCharacter>>,
    snapshot: Option<Res<'w, crate::PlayerRuntimeSnapshot>>,
}

impl DoorSight<'_, '_> {
    pub(super) fn facing(&self) -> Option<i32> {
        let angle = self.snapshot.as_ref()?.camera_yaw_radians;
        if !angle.is_finite() {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        Some((angle.to_degrees().rem_euclid(360.0) * 1000.0).round() as i32)
    }
    fn visible(&self, runtime: &GameplayRuntime, door: EntityId) -> bool {
        let (Ok(context), Ok(player)) = (self.rapier.single(), self.player.single()) else {
            return false;
        };
        runtime.entities.get(&runtime.session().document().player) == Some(&player)
            && runtime.entities.contains_key(&door)
            && presentation::visible_target(runtime, &context, player, door)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PassageIssue {
    Quest(EntityId),
    Arrival,
}

impl LinkedSolo {
    fn required_quest(&self, session: &GameSession) -> Option<EntityId> {
        match &self.slot {
            LinkedSlot::OneWay(slot) => slot.required_quest(),
            LinkedSlot::RoundTrip(slot) => slot.required_quest(session.document().area_id),
        }
    }

    /// The host omits a door if the destination failed physical admission.
    /// Recover its identity for the reason only, never for a crossing request.
    pub(super) fn issue(&self, runtime: &GameplayRuntime) -> Option<(EntityId, PassageIssue)> {
        if !self.passage.available() {
            return None;
        }
        let session = runtime.session();
        let door = match &self.slot {
            LinkedSlot::OneWay(slot) => {
                let scope = slot.scope();
                if session.document().area_id != scope.entry {
                    return None;
                }
                scope.door
            }
            LinkedSlot::RoundTrip(slot) => {
                let scope = self.slot.scope();
                if session.document().area_id == scope.entry {
                    scope.door
                } else if session.document().area_id == scope.target {
                    slot.return_door()
                } else {
                    return None;
                }
            }
        };
        if !eligible(runtime, door) {
            return None;
        }
        if !self.quest_ready(session) {
            return Some((door, PassageIssue::Quest(self.required_quest(session)?)));
        }
        self.passage
            .door
            .is_none()
            .then_some((door, PassageIssue::Arrival))
    }

    pub(super) fn committed_destination(&self) -> Option<ContentHash> {
        self.destination.get().copied()
    }

    pub(super) fn quest_ready(&self, session: &GameSession) -> bool {
        self.required_quest(session).is_none_or(|quest| {
            session.quest_status_for(session.document().player, quest)
                == Some(forge_gameplay::QuestStatus::Completed)
        })
    }

    fn cross(
        &mut self,
        runtime: &GameplayRuntime,
        request: DoorRequest,
        concurrent: bool,
        facing: Option<i32>,
        visible: impl FnOnce(EntityId) -> bool,
    ) -> Result<ContentHash, SoloTransitionError> {
        let live = runtime.session();
        if matches!(&self.slot, LinkedSlot::RoundTrip(_)) && facing.is_none() {
            return Err(SoloTransitionError::Refused(
                "La direction du joueur est indisponible.".into(),
            ));
        }
        if !self.quest_ready(live) {
            return Err(SoloTransitionError::Refused(
                "Terminez la quête nécessaire avant ce passage.".into(),
            ));
        }
        if concurrent
            || self.passage.door != Some(request.door)
            || request.sequence != live.state().sequence
            || !eligible(runtime, request.door)
            || !visible(request.door)
        {
            return Err(SoloTransitionError::Refused(
                "Passage indisponible. Arrêtez-vous près de la porte ouverte, en vue directe."
                    .into(),
            ));
        }
        // The authorized runtime rechecks both archives, the route and the arrival
        // before committing the envelope. A successful callback alone is not proof.
        match (&self.transition, &mut self.slot) {
            (Transition::OneWay(transition), LinkedSlot::OneWay(slot)) => {
                transition(slot, live, request.door)?;
            }
            (Transition::RoundTrip(transition), LinkedSlot::RoundTrip(slot)) => {
                transition(slot, live, request.door, facing)?;
            }
            _ => {
                return Err(SoloTransitionError::Uncertain(
                    "Contrat de passage incohérent.".into(),
                ));
            }
        }
        let resident = self
            .slot
            .resident()
            .map_err(SoloTransitionError::Uncertain)?;
        let scope = self.slot.scope();
        let (expected_area, expected_head) = if live.document().area_id == scope.entry {
            (scope.target, scope.target_head)
        } else {
            (scope.entry, scope.entry_head)
        };
        if resident.document().area_id != expected_area || resident.source_hash() != expected_head {
            return Err(SoloTransitionError::Uncertain(
                "Résidence non confirmée.".into(),
            ));
        }
        self.slot.hash().ok_or_else(|| {
            SoloTransitionError::Uncertain("Empreinte de destination absente.".into())
        })
    }

    pub(super) fn process(
        &mut self,
        runtime: &mut GameplayRuntime,
        ui: &mut NativeGameplayUi,
        concurrent: bool,
        sight: &DoorSight,
        exits: &mut MessageWriter<AppExit>,
    ) -> bool {
        if self.passage.phase == Phase::Arriving && runtime.ensure_checkpoint_ready().is_ok() {
            self.passage.phase = Phase::Idle;
            let current = self
                .passage
                .resident_name
                .as_ref()
                .unwrap_or(&self.passage.target_name);
            ui.feedback = format!("Zone actuelle : {current}");
        }
        let Phase::Queued(request) = self.passage.phase else {
            return false;
        };
        let outcome = self.cross(
            runtime,
            request,
            concurrent || ui.recovery.is_some() || !ui.open || !sight.window.accepts_input(),
            sight.facing(),
            |door| sight.visible(runtime, door),
        );
        self.finish(runtime, ui, outcome, exits)
    }

    fn finish(
        &mut self,
        runtime: &mut GameplayRuntime,
        ui: &mut NativeGameplayUi,
        outcome: Result<ContentHash, SoloTransitionError>,
        exits: &mut MessageWriter<AppExit>,
    ) -> bool {
        match outcome {
            Ok(revision) => {
                self.passage.phase = Phase::Leaving;
                runtime.set_enabled(false);
                ui.feedback = format!("Chargement de {}…", self.passage.target_name);
                // Only this exit can arm the worker. A later Quit, even if a
                // transient read failure clears, can never run this branch.
                exits.write(AppExit::Success);
                self.destination.0.get_or_init(|| revision);
                true
            }
            Err(SoloTransitionError::Refused(reason)) => {
                self.passage.phase = Phase::Idle;
                ui.feedback = reason;
                false
            }
            Err(SoloTransitionError::Uncertain(reason)) => {
                self.passage.phase = Phase::Uncertain;
                tracing::warn!(target: "forge::save", %reason, "Solo passage requires a disk recheck");
                runtime.set_enabled(false);
                ui.open = true;
                ui.last_view.get_or_insert_with(Default::default).suspended = true;
                ui.feedback = "Passage à vérifier. Quittez puis choisissez Reprendre dans le lanceur. La partie est suspendue.".into();
                false
            }
        }
    }
}

impl PreparedNativeGameplay {
    /// Retain this handle before installing the scene. The host can inspect
    /// it after a successful exit, but cannot arm it on its own.
    #[must_use]
    pub fn linked_destination(&self) -> Option<SoloDestination> {
        self.storage
            .linked()
            .map(|linked| linked.destination.clone())
    }

    /// Heading from an admitted versioned arrival, if the resident has crossed.
    pub fn arrival_facing_degrees(&self) -> Result<Option<f32>, String> {
        match self.storage.linked().map(|linked| &linked.slot) {
            Some(LinkedSlot::RoundTrip(slot)) => slot.arrival_facing_degrees(),
            _ => Ok(None),
        }
    }

    /// Install only the resident of an admitted two-area solo campaign. The
    /// runtime owns the route and the next scene. No alternate solo decoder.
    pub fn from_linked_solo(
        session: GameSession,
        storage: Storage,
        door: Option<EntityId>,
        target_name: String,
        archive_hash: ContentHash,
        transition: impl Fn(&mut Storage, &GameSession, EntityId) -> Result<(), SoloTransitionError>
        + Send
        + Sync
        + 'static,
    ) -> Result<Self, String> {
        let scope = storage.scope();
        let resumed = storage.hash().is_some();
        let doc = session.document();
        // An unavailable arrival may suppress the link without making the
        // origin unplayable. Absence of a button is never proof of residence.
        let arriving = doc.area_id == scope.target;
        let (area, head, archive) = if arriving && resumed && door.is_none() {
            (scope.target, scope.target_head, scope.target_archive_sha256)
        } else if !arriving && door.is_none_or(|id| id == scope.door) {
            (scope.entry, scope.entry_head, scope.entry_archive_sha256)
        } else {
            return Err("Porte ou destination non admise pour cette campagne.".into());
        };
        if doc.module_id != scope.module
            || doc.area_id != area
            || session.source_hash() != head
            || archive_hash != archive
            || target_name.trim().is_empty()
            || door.is_some_and(|id| {
                !matches!(
                    doc.object(id).map(|obj| &obj.kind),
                    Some(ObjectKind::Door { .. })
                )
            })
        {
            return Err("La scène ne correspond pas au parcours vérifié.".into());
        }
        let expected = if resumed {
            storage.resident()?
        } else {
            GameSession::new(doc.clone(), head).map_err(|error| error.to_string())?
        };
        if session.document() != expected.document() || session.state() != expected.state() {
            return Err("La partie ne correspond plus à la scène enregistrée.".into());
        }
        let linked = LinkedSolo {
            slot: LinkedSlot::OneWay(Box::new(storage)),
            passage: Passage {
                door,
                target_name,
                resident_name: None,
                phase: if arriving {
                    Phase::Arriving
                } else {
                    Phase::Idle
                },
            },
            transition: Transition::OneWay(Box::new(transition)),
            destination: SoloDestination(Arc::new(OnceLock::new())),
        };
        Self::finish_preparation(
            GameplayRuntime::from_session(session),
            GameStorage::Linked(Box::new(linked)),
            archive_hash,
            std::env::var_os("FORGE_GAME_OBSERVATIONS")
                .as_deref()
                .map(std::path::Path::new),
            resumed,
            None,
        )
    }
    /// Install only a V2 resident admitted by the installed route and archive.
    pub fn from_linked_solo_v2(
        session: GameSession,
        storage: StorageV2,
        door: Option<EntityId>,
        names: SoloAreaNames,
        archive_hash: ContentHash,
        transition: impl Fn(
            &mut StorageV2,
            &GameSession,
            EntityId,
            Option<i32>,
        ) -> Result<(), SoloTransitionError>
        + Send
        + Sync
        + 'static,
    ) -> Result<Self, String> {
        let scope = storage.scope();
        let resumed = storage.hash().is_some();
        let doc = session.document();
        let (area, head, archive, allowed_door) = if doc.area_id == scope.entry {
            (
                scope.entry,
                scope.entry_head,
                scope.entry_archive_sha256,
                scope.door,
            )
        } else if doc.area_id == scope.target {
            (
                scope.target,
                scope.target_head,
                scope.target_archive_sha256,
                storage.return_door(),
            )
        } else {
            return Err("Carte absente du parcours vérifié.".into());
        };
        if doc.module_id != scope.module
            || session.source_hash() != head
            || archive_hash != archive
            || names.current.trim().is_empty()
            || names.destination.trim().is_empty()
            || door.is_some_and(|id| {
                id != allowed_door
                    || !matches!(
                        doc.object(id).map(|object| &object.kind),
                        Some(ObjectKind::Door { .. })
                    )
            })
        {
            return Err("La scène ne correspond pas au parcours vérifié.".into());
        }
        let expected = if resumed {
            storage.resident()?
        } else {
            if area != scope.entry {
                return Err("Départ de campagne invalide.".into());
            }
            GameSession::new(doc.clone(), head).map_err(|error| error.to_string())?
        };
        if session.document() != expected.document() || session.state() != expected.state() {
            return Err("La partie ne correspond plus à la scène enregistrée.".into());
        }
        let linked = LinkedSolo {
            slot: LinkedSlot::RoundTrip(Box::new(storage)),
            passage: Passage {
                door,
                target_name: names.destination,
                resident_name: Some(names.current),
                phase: if resumed {
                    Phase::Arriving
                } else {
                    Phase::Idle
                },
            },
            transition: Transition::RoundTrip(Box::new(transition)),
            destination: SoloDestination(Arc::new(OnceLock::new())),
        };
        Self::finish_preparation(
            GameplayRuntime::from_session(session),
            GameStorage::Linked(Box::new(linked)),
            archive_hash,
            std::env::var_os("FORGE_GAME_OBSERVATIONS")
                .as_deref()
                .map(std::path::Path::new),
            resumed,
            None,
        )
    }
}
