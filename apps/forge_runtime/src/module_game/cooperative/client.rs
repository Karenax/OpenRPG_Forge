use super::{
    ActionResult, CampaignQuest, CombatView, DialogueChoice, DialogueOffer, DoorIntent,
    HOST_DISCONNECTED_REASON, Identity, Input, Intent, JournalPage, JournalStamp, Link, PartyClose,
    Player, ProgressionView, Request, Response, Snapshot, default_player_count, identity,
    motion::{MotionDatagram, MotionInput},
    quic, valid_key, wall_us,
};
use bevy::{
    input::InputSystems,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use bevy_rapier3d::prelude::{
    Collider, ColliderDisabled, KinematicCharacterController, PhysicsSet,
};
use forge_core::EntityId;
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::gameplay::npc_collider;
use forge_engine::{
    PendingPlayerControlCommand, PlayerControlCommand, PlayerControllerSet, PlayerRuntimeSnapshot,
    PlayerSimulationReady,
    player_controller::{ForgePlayerCharacter, PlayerMotionState, PlayerRuntimeProfile},
};
use forge_gameplay::{
    ActorRole, MAX_COOPERATIVE_PLAYERS, MIN_COOPERATIVE_PLAYERS, ObjectKind, QuestStatus,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fmt::Write as _,
    fs::OpenOptions,
    io::Write,
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    time::{Duration, Instant},
};

mod avatars;
mod commerce;
mod party_actions;
mod pause;
mod story;
mod timing;

use super::scene_switch::Destination;

const MAX_REMOTE_PROJECTIONS: usize = 256;
const MAX_LOCAL_CORRECTIONS: usize = 256;
const MAX_LOCAL_DIVERGENCES: usize = 8192;
const MAX_NETWORK_SAMPLES: usize = 192;
/// Accepted trajectory error. The raw pose delta includes the network input
/// lead, so only the residual against the sent input's pose, rebased on
/// corrections already resolved, is compared here.
const LOCAL_DIVERGENCE_THRESHOLD_M: f32 = 0.25;
/// Start reconciliation before the accepted trajectory error is reached.
const LOCAL_CORRECTION_START_M: f32 = 0.14;
/// A gap this large is no longer a trajectory lead; the authoritative pose is
/// restored at once and the reason is recorded (resync, recovery or a return).
const LOCAL_RESYNC_THRESHOLD_M: f32 = 4.0;
/// Upper bound for one collision-resolved reconciliation step (about 4.8 m/s at
/// the 60 Hz fixed tick). Corrections are spread over successive ticks instead
/// of teleporting through a wall.
const LOCAL_RECONCILE_STEP_M: f32 = 0.08;
const LOCAL_RECONCILE_EPSILON_M: f32 = 0.02;
const MAX_SENT_POSES: usize = 512;
/// Physical margin applied to the profile speed when bounding how far the
/// authority can travel between two samples of a repeated input sequence.
const AUTHORITY_RETURN_MARGIN: f32 = 1.5;
/// Fixed allowance for acceleration and collision steps, so ordinary movement
/// on a repeated sequence is never mistaken for an authoritative return.
const AUTHORITY_RETURN_SLACK_M: f32 = 0.1;
/// Goal tolerance shared by the replay steering and the motion trigger. At or
/// below this distance no move axis is submitted, so a `MoveTo` must not start
/// a new measurement there.
const REPLAY_GOAL_TOLERANCE_M: f32 = 0.12;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    address: SocketAddr,
    seat: usize,
    key: String,
    replay: Option<Replay>,
    #[serde(default)]
    replay_by_area: std::collections::BTreeMap<forge_core::AreaId, Replay>,
    quic_certificate: Option<String>,
    quic_certificate_pin: Option<[u8; 16]>,
    #[serde(default = "default_player_count")]
    player_count: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replay {
    report: PathBuf,
    capture: Option<PathBuf>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Step {
    Move {
        at_ms: u64,
        world_axis: [f32; 2],
    },
    MoveTo {
        at_ms: u64,
        position_xz: [f32; 2],
    },
    Pickup {
        at_ms: u64,
    },
    Cross {
        at_ms: u64,
    },
    Attack {
        at_ms: u64,
    },
    Talk {
        at_ms: u64,
    },
    ChooseDialogue {
        at_ms: u64,
        choice: usize,
    },
    Journal {
        at_ms: u64,
        #[serde(default)]
        index: usize,
    },
    Reconnect {
        at_ms: u64,
    },
    Capture {
        at_ms: u64,
    },
    Exit {
        at_ms: u64,
    },
}

impl Step {
    fn at(&self) -> u64 {
        match self {
            Self::Move { at_ms, .. }
            | Self::MoveTo { at_ms, .. }
            | Self::Pickup { at_ms }
            | Self::Cross { at_ms }
            | Self::Attack { at_ms }
            | Self::Talk { at_ms }
            | Self::ChooseDialogue { at_ms, .. }
            | Self::Journal { at_ms, .. }
            | Self::Reconnect { at_ms }
            | Self::Capture { at_ms }
            | Self::Exit { at_ms } => *at_ms,
        }
    }
}

#[derive(Clone, Copy)]
struct Object {
    id: EntityId,
    position: Vec3,
    half_extents: Vec3,
}

struct Door {
    id: EntityId,
    name: String,
    position: Vec3,
    half_extents: Vec3,
    passage: bool,
    authored_visual: bool,
}

fn has_governed_door(
    bindings: &[forge_project::module_gameplay_visuals::GameplayVisualBinding],
    area: forge_core::AreaId,
    door: EntityId,
) -> bool {
    bindings
        .iter()
        .any(|binding| binding.area_id == area && binding.entity_id == door)
}

struct Npc {
    id: EntityId,
    name: String,
    position: Vec3,
    enemy_index: Option<usize>,
    max_vitality: u32,
    dialogue: Option<EntityId>,
}

enum SessionEnd {
    DisconnectedByHost,
    Closed,
}

#[derive(Resource)]
pub(in crate::module_game) struct Client {
    config: Config,
    identity: Identity,
    link: Option<Link>,
    quic: Option<quic::Client>,
    attempt: Option<quic::Attempt>,
    next_connect: Instant,
    last_snapshot_at: Instant,
    snapshot: Option<Snapshot>,
    sequence: u64,
    joined: u32,
    pending_action: Option<(Intent, Instant)>,
    awaiting_action: Option<(u64, Instant)>,
    awaiting_door: Option<DoorIntent>,
    last_action: Option<ActionResult>,
    objects: Vec<Object>,
    doors: Vec<Door>,
    door_states: Vec<bool>,
    door_revision: Option<u64>,
    interaction_range_squared: f32,
    destination: Option<Destination>,
    replay_in_area: bool,
    npcs: Vec<Npc>,
    avatar_models: Vec<Option<super::gesture_profile::AvatarModel>>,
    avatar_gestures: Vec<Option<forge_project::module_gameplay_visuals::GameplayAnimationProfile>>,
    avatar_hands: Vec<
        Option<(
            EntityId,
            forge_project::module_gameplay_visuals::VisualContactAnchor,
        )>,
    >,
    visual_contacts: Option<forge_engine::gameplay::visuals::VisualContactSamples>,
    gestures: Vec<super::gesture_phase::Tracker<EntityId>>,
    gesture_rules: std::collections::BTreeMap<EntityId, forge_gameplay::DoorGestureDefinition>,
    governed_player: Option<EntityId>,
    enemy_count: usize,
    attack_range_squared: f32,
    combat: Option<CombatView>,
    progression: Option<ProgressionView>,
    story: story::Story,
    party: party_actions::PartyActions,
    commerce: commerce::Commerce,
    pause: pause::Pause,
    own_max_vitality: u32,
    status: String,
    session_end: Option<SessionEnd>,
    started: Instant,
    replay_started: Option<Instant>,
    network_samples: Vec<NetworkSample>,
    network_samples_truncated: bool,
    step: usize,
    replay_axis: Vec2,
    replay_goal: Option<Vec2>,
    local_motion: Option<Motion>,
    motion_started_us: u64,
    samples: Vec<Measurement>,
    motion_confirmations: Vec<MotionConfirmation>,
    remote_projections: Vec<RemoteProjection>,
    remote_projections_truncated: bool,
    sent_poses: SentPoses,
    last_authority: Option<u64>,
    authority_pose: Option<AuthorityPose>,
    reconciliation: Reconciliation,
    corrections: LocalCorrections,
    presentation_times: Option<timing::PresentationTimes>,
    events: Vec<Event>,
}

#[derive(Serialize)]
struct NetworkSample {
    replay_elapsed_ms: f64,
    rtt_ms: f64,
    udp_rx_bytes: u64,
    udp_tx_bytes: u64,
}

fn sample_replay_network(client: &mut Client, final_sample: bool) {
    let Some(started) = client.replay_started else {
        return;
    };
    let Some(Link::Quic(wire)) = client.link.as_ref() else {
        return;
    };
    let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
    if !final_sample
        && client
            .network_samples
            .last()
            .is_some_and(|last| elapsed_ms - last.replay_elapsed_ms < 1_000.0)
    {
        return;
    }
    if client.network_samples.len() >= MAX_NETWORK_SAMPLES {
        client.network_samples_truncated = true;
        return;
    }
    let connection = wire.connection();
    let stats = connection.stats();
    client.network_samples.push(NetworkSample {
        replay_elapsed_ms: elapsed_ms,
        rtt_ms: connection.rtt().as_secs_f64() * 1_000.0,
        udp_rx_bytes: stats.udp_rx.bytes,
        udp_tx_bytes: stats.udp_tx.bytes,
    });
}

struct Motion {
    replay_step: usize,
    at: Instant,
    anchor: Vec3,
    sequence: Option<u64>,
    input_queued_at: Option<Instant>,
    displaced: bool,
    projected: bool,
    confirmed: bool,
}

#[derive(Serialize)]
struct Measurement {
    kind: &'static str,
    milliseconds: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    replay_step: Option<usize>,
}

impl Measurement {
    fn motion(kind: &'static str, motion: &Motion) -> Self {
        Self {
            kind,
            milliseconds: motion.at.elapsed().as_secs_f64() * 1000.0,
            replay_step: Some(motion.replay_step),
        }
    }
}

#[derive(Serialize)]
struct MotionConfirmation {
    replay_step: usize,
    input_sequence: u64,
    zone_tick: u64,
    applied_input: u64,
    elapsed_ms: f64,
    quic_rtt_ms: Option<f64>,
}

#[derive(Serialize)]
struct RemoteProjection {
    source_seat: usize,
    tick: u64,
    motion_started_unix_us: u64,
    projection_unix_us: u64,
}

impl RemoteProjection {
    fn elapsed_on_shared_clock_us(&self) -> Option<u32> {
        u32::try_from(
            self.projection_unix_us
                .checked_sub(self.motion_started_unix_us)?,
        )
        .ok()
        .filter(|elapsed| *elapsed < 2_000_000)
    }
}

#[derive(Default, Serialize)]
struct LocalCorrections {
    /// Qualification-only counters to distinguish receive scheduling from
    /// transport delivery and presence/version rejection.
    receive_frames: u64,
    motion_datagrams_seen: u64,
    motion_datagrams_applied: u64,
    /// Effective, positive gameplay corrections. Each entry is one completed
    /// correction episode measured from the collision-resolved controller
    /// displacement, never from the requested offset. Teleports never enter
    /// this list, so the qualified p95 stays a gameplay budget.
    applied: Vec<LocalCorrection>,
    /// Authoritative placements (join, recovery, area change, resync). They are
    /// recorded by reason and deliberately kept out of `applied`.
    relocations: Vec<LocalRelocation>,
    /// Every fresh authority sequence that could be compared, whether it was
    /// below or above the 0.25 m threshold. Repeated sequences are counted
    /// separately because the server may legitimately replay the last input.
    divergences: Vec<LocalDivergence>,
    truncated: bool,
    relocations_truncated: bool,
    divergences_truncated: bool,
    repeated_authority_samples: u64,
    /// Totals stay exact after the bounded traces fill, so a large gap is
    /// never hidden by trace truncation.
    divergence_samples: u64,
    divergence_max_trajectory_error_m: f32,
    divergence_trajectory_error_sum_m: f64,
}

impl LocalCorrections {
    fn push_applied(&mut self, correction: LocalCorrection) {
        if self.applied.len() >= MAX_LOCAL_CORRECTIONS {
            self.truncated = true;
            return;
        }
        self.applied.push(correction);
    }

    fn push_relocation(&mut self, relocation: LocalRelocation) {
        if self.relocations.len() >= MAX_LOCAL_CORRECTIONS {
            self.relocations_truncated = true;
            return;
        }
        self.relocations.push(relocation);
    }

    fn push_divergence(&mut self, divergence: LocalDivergence) {
        self.divergence_samples = self.divergence_samples.saturating_add(1);
        if let Some(error) = divergence.trajectory_error_m {
            self.divergence_max_trajectory_error_m =
                self.divergence_max_trajectory_error_m.max(error);
            self.divergence_trajectory_error_sum_m += f64::from(error);
        }
        if self.divergences.len() >= MAX_LOCAL_DIVERGENCES {
            self.divergences_truncated = true;
            return;
        }
        self.divergences.push(divergence);
    }
}

#[derive(Serialize)]
struct LocalCorrection {
    replay_elapsed_ms: f64,
    zone_tick: u64,
    applied_input: u64,
    displacement_m: f32,
    reason: &'static str,
}

#[derive(Serialize)]
struct LocalRelocation {
    replay_elapsed_ms: f64,
    zone_tick: u64,
    applied_input: u64,
    displacement_m: f32,
    reason: &'static str,
}

#[derive(Serialize)]
struct LocalDivergence {
    replay_elapsed_ms: f64,
    zone_tick: u64,
    applied_input: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    sent_tick: Option<u64>,
    /// Authoritative pose against the current local pose. This contains the
    /// normal input lead and is reported for diagnosis, never used alone.
    raw_displacement_m: f32,
    /// Remaining trajectory error after rebasing the sent pose on the
    /// collision-resolved corrections applied since it was captured. This is
    /// the actionable error; the raw sent-pose delta is not.
    #[serde(skip_serializing_if = "Option::is_none")]
    trajectory_error_m: Option<f32>,
    action: &'static str,
}

/// Local pose at the fixed tick whose command was sent under `sequence`.
/// The server applies that same command on its next tick, so this pose is the
/// expected authoritative pose for `sequence`; the current local pose is not.
#[derive(Clone, Copy, Debug)]
struct SentPose {
    sequence: u64,
    fixed_tick: u64,
    position: Vec3,
    /// Collision-resolved correction accumulated when this pose was sent.
    corrections: Vec3,
}

#[derive(Default)]
struct SentPoses {
    entries: VecDeque<SentPose>,
}

impl SentPoses {
    fn record(&mut self, sequence: u64, fixed_tick: u64, position: Vec3, corrections: Vec3) {
        if self.entries.len() == MAX_SENT_POSES {
            self.entries.pop_front();
        }
        self.entries.push_back(SentPose {
            sequence,
            fixed_tick,
            position,
            corrections,
        });
    }

    fn pose(&self, sequence: u64) -> Option<SentPose> {
        self.entries
            .iter()
            .rev()
            .find(|pose| pose.sequence == sequence)
            .copied()
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Last authoritative pose accepted for this client, with the zone tick that
/// produced it. A repeated applied sequence may keep moving the server-side
/// body, so the guard compares two successive authority poses rather than the
/// local prediction or an extra wire field.
#[derive(Clone, Copy, Debug)]
struct AuthorityPose {
    position: Vec3,
    tick: u64,
}

/// One horizontal step submitted to the kinematic controller. It is not
/// consumed by the command: only Rapier's resolved output updates the ledger.
#[derive(Clone, Copy, Debug)]
struct PendingReconciliation {
    direction: Vec3,
    requested_m: f32,
}

/// How much of one submitted step Rapier's output can actually attribute to the
/// correction. Absolute `effective - desired` is not a counterfactual when the
/// input movement is itself obstructed, so only two unambiguous shapes are
/// credited and everything else closes the target.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CorrectionAttribution {
    /// The controller moved by the input plus the whole step (or, with no
    /// input, the projected correction distance). The distance is effective.
    Applied(f32),
    /// No input movement and the correction was fully blocked: retry the step.
    Blocked,
    /// Input and correction cannot be separated in the resolved output.
    Ambiguous,
}

/// Result of one reconciliation observation.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SettleOutcome {
    /// Progress was credited and the target remains active.
    Progress,
    /// The target was reached and its episode must be reported.
    Depleted,
    /// The output could not be attributed; the target is closed until a fresh
    /// authority sample provides a new target. No distance is credited.
    Suspended,
}

#[derive(Clone, Copy, Debug)]
struct CorrectionEpisode {
    zone_tick: u64,
    applied_input: u64,
    applied_m: f32,
}

/// Offset still to submit to the kinematic controller. Driving the controller
/// (instead of assigning `Transform.translation`) keeps every step resolved
/// against walls, doors and terrain. A blocked step stays pending instead of
/// being counted as applied.
#[derive(Default)]
struct Reconciliation {
    remaining: Vec3,
    pending: Option<PendingReconciliation>,
    /// Collision-resolved correction accumulated since this ledger was reset.
    /// Sent poses snapshot it to rebase delayed authority samples.
    applied: Vec3,
    /// Current gameplay correction episode, reported once its target is
    /// reached so a large gap is never hidden by the 8 cm step cap.
    episode: Option<CorrectionEpisode>,
}

impl Reconciliation {
    /// Refresh an in-flight episode below the entry threshold. Return true
    /// when the caller must close it and record its resolved distance.
    fn refresh_active_target(
        &mut self,
        authoritative: Vec3,
        sent: Option<SentPose>,
        zone_tick: u64,
        applied_input: u64,
    ) -> bool {
        if self.episode.is_none() {
            return false;
        }
        match sent.map(|sent| correction_target(authoritative, sent, self.applied)) {
            Some(CorrectionTarget::Progressive(target)) => {
                self.set_target(target, zone_tick, applied_input);
                false
            }
            _ => true,
        }
    }

    fn set_target(&mut self, target: Vec3, zone_tick: u64, applied_input: u64) {
        self.remaining = Vec3::new(target.x, 0.0, target.z);
        if let Some(episode) = &mut self.episode {
            episode.zone_tick = zone_tick;
            episode.applied_input = applied_input;
        } else {
            self.episode = Some(CorrectionEpisode {
                zone_tick,
                applied_input,
                applied_m: 0.0,
            });
        }
    }

    /// Closes the current target and returns its episode. The caller records
    /// the effective positive distance before authority state is reset.
    fn finish_target(&mut self) -> Option<CorrectionEpisode> {
        self.remaining = Vec3::ZERO;
        self.episode.take()
    }

    /// Applies one collision-resolved controller result. Only a full step
    /// matched against the input, or a pure correction without input movement,
    /// credits distance. An unattributable result closes the target instead of
    /// double-counting the input movement.
    fn settle(&mut self, effective: Vec3, desired: Vec3) -> SettleOutcome {
        let Some(pending) = self.pending.take() else {
            return SettleOutcome::Progress;
        };
        match correction_attribution(pending, effective, desired) {
            CorrectionAttribution::Applied(resolved_m) if resolved_m > 0.0 => {
                let step = pending.direction * resolved_m;
                self.applied += step;
                self.remaining -= step;
                if let Some(episode) = &mut self.episode {
                    episode.applied_m += resolved_m;
                }
            }
            CorrectionAttribution::Applied(_) | CorrectionAttribution::Blocked => {
                return SettleOutcome::Progress;
            }
            CorrectionAttribution::Ambiguous => {
                // Suspending the target is the only safe answer: the ACK that
                // produced it can no longer be trusted for evidence, and a
                // retry would replay a step whose effect may be an artifact of
                // the obstructed input movement.
                self.remaining = Vec3::ZERO;
                return SettleOutcome::Suspended;
            }
        }
        if self.remaining.length_squared() <= LOCAL_RECONCILE_EPSILON_M.powi(2) {
            self.remaining = Vec3::ZERO;
            SettleOutcome::Depleted
        } else {
            SettleOutcome::Progress
        }
    }

    fn reset(&mut self) {
        self.remaining = Vec3::ZERO;
        self.pending = None;
        self.applied = Vec3::ZERO;
        self.episode = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AuthorityDecision {
    /// A physically implausible authority jump, heuristically treated as a return.
    AuthorityReturn,
    /// The server republished the last applied sequence. It may have run more
    /// ticks with that same input, so its pose is allowed to move away from the
    /// historical pose without being a divergence. An implausible jump is still
    /// an authoritative return and is handled separately.
    Repeated,
    /// An older authority sample arrived after a newer one. Ignore it.
    Stale,
    /// The applied sequence predates the retained history. No safe comparison.
    HistoryMissing,
    WithinDeadband {
        residual_m: f32,
    },
    /// A delayed ack whose trajectory error is already explained by corrections
    /// resolved after its pose was sent. Keep the current target untouched.
    Compensated {
        residual_m: f32,
    },
    Progressive {
        residual_m: f32,
    },
    Resync {
        residual_m: Option<f32>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CorrectionTarget {
    /// The residual is vertical only: no horizontal correction may survive.
    VerticalOnly,
    /// Corrections already resolved since the sent pose explain the error.
    Settled,
    Progressive(Vec3),
}

#[derive(Serialize)]
struct Event {
    kind: &'static str,
    tick: u64,
    local: [f32; 3],
    remote: [f32; 3],
    inventory: Vec<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party_positions: Option<Vec<[f32; 3]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party_online: Option<Vec<bool>>,
    taken: usize,
    accepted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    combat: Option<CombatView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quests: Option<Vec<QuestStatus>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_quest: Option<CampaignQuest>,
}

#[derive(Component)]
struct RemotePlayer {
    seat: usize,
    motion_started_us: u64,
    anchor: Vec3,
    measured: bool,
}
#[derive(Component)]
struct SharedObject(EntityId);
#[derive(Component)]
struct SharedDoor(usize);
#[derive(Component)]
struct SharedEnemy(usize);
#[derive(Component)]
struct Status;

impl Client {
    #[expect(
        clippy::too_many_lines,
        reason = "Admission validates connection, replay and presentation configuration before inserting state."
    )]
    pub(in crate::module_game) fn open(
        config: &[u8],
        module: &LoadedModuleZone,
        destination: Option<Destination>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut config: Config = serde_json::from_slice(config)?;
        let identity = identity(module)?;
        let replay_in_area = !config.replay_by_area.is_empty();
        if replay_in_area {
            if config.replay.is_some() || destination.is_none() {
                return Err("Le rejeu par carte exige une partie avec passages.".into());
            }
            config.replay = Some(
                config
                    .replay_by_area
                    .remove(&identity.area)
                    .ok_or("Scénario coopératif absent pour cette carte.")?,
            );
        }
        if (config.quic_certificate.is_none()
            && config.quic_certificate_pin.is_none()
            && !config.address.ip().is_loopback())
            || (config.quic_certificate.is_some() && config.quic_certificate_pin.is_some())
            || config.address.ip().is_unspecified()
            || config.address.port() == 0
            || !(MIN_COOPERATIVE_PLAYERS..=MAX_COOPERATIVE_PLAYERS).contains(&config.player_count)
            || config.seat >= config.player_count
            || !valid_key(&config.key)
        {
            return Err("Adresse, place et clé valides requises. Une adresse hors boucle locale exige un certificat de partie.".into());
        }
        let quic = match config.quic_certificate_pin {
            Some(pin) => Some(quic::Client::with_pin(pin)?),
            None => config
                .quic_certificate
                .as_deref()
                .map(quic::Client::new)
                .transpose()?,
        };
        if let Some(replay) = &config.replay {
            if !cfg!(feature = "qualification")
                || std::env::var_os("FORGE_COOPERATIVE_ROLE").is_some()
            {
                return Err("Le rejeu instrumenté est réservé aux essais du runtime.".into());
            }
            validate_replay(replay)?;
        }
        let document = module
            .zone
            .head()
            .corrections
            .gameplay
            .as_deref()
            .ok_or("La zone coopérative exige des règles de jeu.")?;
        let vec3 = |value: forge_core::Vec3| Vec3::new(value.x, value.y, value.z);
        let objects = document
            .objects
            .iter()
            .filter_map(|object| {
                matches!(object.kind, ObjectKind::Pickup { .. }).then_some(Object {
                    id: object.id,
                    position: vec3(object.position),
                    half_extents: vec3(object.physics.body_half_extents_m),
                })
            })
            .collect();
        let mut door_states = Vec::new();
        let doors = document
            .objects
            .iter()
            .filter_map(|object| {
                let ObjectKind::Door { initially_open } = &object.kind else {
                    return None;
                };
                door_states.push(*initially_open);
                Some(Door {
                    id: object.id,
                    name: object.name.clone(),
                    position: vec3(object.position),
                    half_extents: vec3(object.physics.body_half_extents_m),
                    authored_visual: has_governed_door(
                        &module.manifest.gameplay_visuals,
                        identity.area,
                        object.id,
                    ),
                    passage: module.manifest.passages.iter().any(|passage| {
                        passage.source == identity.area && passage.door == object.id
                    }),
                })
            })
            .collect::<Vec<_>>();
        let mut enemy_count = 0;
        let npcs = document
            .actors
            .iter()
            .filter(|actor| actor.role != ActorRole::Player)
            .map(|actor| {
                let enemy_index = (actor.role == ActorRole::Enemy).then(|| {
                    let index = enemy_count;
                    enemy_count += 1;
                    index
                });
                Npc {
                    id: actor.id,
                    name: actor.name.clone(),
                    position: vec3(actor.position),
                    enemy_index,
                    max_vitality: actor.max_vitality,
                    dialogue: actor.dialogue,
                }
            })
            .collect();
        let avatar_models = super::gesture_profile::models(
            &module.manifest.assets,
            &module.manifest.gameplay_visuals,
            identity.area,
            document.player,
            config.player_count,
        );
        let mut checked = std::collections::BTreeSet::new();
        for model in avatar_models.iter().flatten() {
            let path = &model.path;
            if !checked.insert(path) {
                continue;
            }
            let mut matching = module
                .manifest
                .assets
                .iter()
                .filter(|asset| asset.file_path == *path);
            let asset = matching
                .next()
                .ok_or("Cooperative avatar is absent from module inventory")?;
            if matching.next().is_some() {
                return Err("Cooperative avatar inventory is ambiguous".into());
            }
            super::super::scene::validate_gameplay_visual_model(module, asset)?;
        }
        let avatar_gestures = avatar_models
            .iter()
            .map(|model| {
                let model = model.as_ref()?;
                super::gesture_profile::select(
                    &module.manifest.assets,
                    &model.path,
                    &module.manifest.gameplay_visuals,
                    identity.area,
                    document.player,
                )
                .cloned()
            })
            .collect();
        let avatar_hands = avatar_models
            .iter()
            .map(|model| {
                let model = model.as_ref()?;
                super::gesture_profile::hand(
                    &module.manifest.assets,
                    &model.path,
                    &module.manifest.gameplay_visuals,
                    identity.area,
                    document.player,
                )
            })
            .collect();
        let gestures = (0..config.player_count)
            .map(|_| super::gesture_phase::Tracker::default())
            .collect();
        let gesture_rules = document
            .simulation
            .as_ref()
            .map_or_else(Default::default, |simulation| {
                simulation.door_gestures.clone()
            });
        let governed_player = module
            .manifest
            .gameplay_visuals
            .iter()
            .any(|binding| binding.area_id == identity.area && binding.entity_id == document.player)
            .then_some(document.player);
        Ok(Self {
            config,
            identity,
            link: None,
            quic,
            attempt: None,
            next_connect: Instant::now(),
            last_snapshot_at: Instant::now(),
            snapshot: None,
            sequence: 0,
            joined: 0,
            pending_action: None,
            awaiting_action: None,
            awaiting_door: None,
            last_action: None,
            objects,
            doors,
            door_states,
            door_revision: None,
            interaction_range_squared: document.profile.interaction_range_m.powi(2),
            destination,
            replay_in_area,
            npcs,
            avatar_models,
            avatar_gestures,
            avatar_hands,
            visual_contacts: None,
            gestures,
            gesture_rules,
            governed_player,
            enemy_count,
            attack_range_squared: document.profile.attack_range_m.powi(2),
            combat: None,
            progression: None,
            story: story::Story::new(document),
            party: party_actions::PartyActions::new(document),
            commerce: commerce::Commerce::new(document),
            pause: pause::Pause::default(),
            own_max_vitality: document
                .actor(document.player)
                .map_or(0, |actor| actor.max_vitality),
            status: "Connexion…".into(),
            session_end: None,
            started: Instant::now(),
            replay_started: None,
            network_samples: Vec::new(),
            network_samples_truncated: false,
            step: 0,
            replay_axis: Vec2::ZERO,
            replay_goal: None,
            local_motion: None,
            motion_started_us: 0,
            samples: Vec::new(),
            motion_confirmations: Vec::new(),
            remote_projections: Vec::new(),
            remote_projections_truncated: false,
            sent_poses: SentPoses::default(),
            last_authority: None,
            authority_pose: None,
            reconciliation: Reconciliation::default(),
            corrections: LocalCorrections::default(),
            presentation_times: None,
            events: Vec::new(),
        })
    }

    pub(in crate::module_game) fn install(mut self, app: &mut App) {
        self.presentation_times = timing::install(app, self.config.replay.is_some());
        forge_engine::gameplay::visuals::project_replicas(app);
        if cfg!(feature = "qualification")
            && self.config.replay.is_some()
            && std::env::var_os("FORGE_GAME_VISUAL_CONTACTS").is_some_and(|value| value == "1")
        {
            let trace = forge_engine::gameplay::visuals::VisualContactSamples::default();
            self.visual_contacts = Some(trace.clone());
            app.insert_resource(trace)
                .init_resource::<forge_engine::gameplay::visuals::ReplicaGestureTargets>()
                .add_systems(
                    PostUpdate,
                    forge_engine::gameplay::visuals::collect_visual_contacts
                        .after(bevy::transform::TransformSystems::Propagate),
                );
        }
        if self.avatar_models.iter().any(Option::is_some) {
            avatars::install(app);
        }
        app.insert_resource(forge_engine::gameplay::visuals::ReplicaGesturePhases::default());
        app.insert_resource(self)
            .add_systems(Startup, spawn)
            .add_systems(
                PreUpdate,
                (
                    receive_state,
                    project_combat,
                    project_doors,
                    publish_local_gesture,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    project_remote,
                    show_status,
                    story::render_story,
                    party_actions::render_party,
                    commerce::render_commerce,
                    pause::render,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                replay_input
                    .after(super::super::scene::cancel_blocked_player_input)
                    .before(PlayerControllerSet::Drive),
            )
            .add_systems(FixedUpdate, send_input.after(PlayerControllerSet::Observe))
            .add_systems(
                FixedUpdate,
                settle_reconciliation
                    .after(PlayerControllerSet::Observe)
                    .before(send_input),
            )
            .add_systems(
                FixedUpdate,
                reconcile_local_motion
                    .after(PlayerControllerSet::Drive)
                    .before(PhysicsSet::SyncBackend),
            );
        if cfg!(feature = "qualification")
            && std::env::var_os("FORGE_COOP_QUALIFY_LATE_CONTROLS").as_deref()
                == Some(std::ffi::OsStr::new("1"))
        {
            app.add_systems(
                Update,
                (pause::input, commerce::pointer, controls)
                    .chain()
                    .before(project_remote),
            );
        } else {
            app.add_systems(
                PreUpdate,
                (pause::input, commerce::pointer, controls)
                    .chain()
                    .after(InputSystems)
                    .after(project_combat)
                    .after(bevy::ui::UiSystems::Focus),
            );
        }
    }

    fn connect(&mut self, now: Instant) -> std::io::Result<Option<Link>> {
        if self.session_end.is_some() {
            return Ok(None);
        }
        let mut link = if let Some(attempt) = self.attempt.as_mut() {
            match attempt.try_recv() {
                Ok(link) => {
                    self.attempt = None;
                    Link::Quic(link)
                }
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => return Ok(None),
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                    self.attempt = None;
                    return Err(std::io::Error::other("Connexion QUIC indisponible"));
                }
            }
        } else {
            if now < self.next_connect {
                return Ok(None);
            }
            self.next_connect = now + Duration::from_millis(400);
            if let Some(quic) = &self.quic {
                self.attempt = Some(quic.connect(self.config.address)?);
                return Ok(None);
            }
            let socket =
                TcpStream::connect_timeout(&self.config.address, Duration::from_millis(20))?;
            Link::new(socket)?
        };
        link.queue(&Request::Join {
            identity: self.identity.on_wire(self.config.player_count),
            seat: self.config.seat,
            key: self.config.key.clone(),
            player_count: (self.config.player_count > 2).then_some(self.config.player_count),
            follow_passages: self.destination.is_some(),
            campaign_journal: self.destination.is_some(),
        })?;
        self.last_snapshot_at = Instant::now();
        Ok(Some(link))
    }

    fn pickup_nearest(&mut self) {
        if self.pending_action.is_some() || self.awaiting_action.is_some() {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        let pickup = self
            .objects
            .iter()
            .filter(|object| self.config.replay.is_some() || !snapshot.taken.contains(&object.id))
            .filter(|object| {
                position.distance_squared(object.position) <= self.interaction_range_squared
            })
            .min_by(|a, b| {
                position
                    .distance_squared(a.position)
                    .total_cmp(&position.distance_squared(b.position))
            })
            .map(|object| object.id);
        if let Some(object) = pickup {
            self.pending_action = Some((Intent::Pickup(object), Instant::now()));
        } else {
            self.status = "Aucun objet à portée.".into();
        }
    }

    fn nearest_passage(&self) -> Option<EntityId> {
        let snapshot = self.snapshot.as_ref()?;
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        self.doors
            .iter()
            .filter(|door| door.passage)
            .map(|door| (door.id, position.distance_squared(door.position)))
            .filter(|(_, distance)| *distance <= self.interaction_range_squared)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(door, _)| door)
    }

    fn nearest_door(&self) -> Option<(&Door, bool)> {
        let snapshot = self.snapshot.as_ref()?;
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        self.doors
            .iter()
            .enumerate()
            .filter_map(|(index, door)| {
                let open = *self.door_states.get(index)?;
                let distance = position.distance_squared(door.position);
                (distance <= self.interaction_range_squared).then_some((door, open, distance))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(door, open, _)| (door, open))
    }

    fn door_index(&self, object: EntityId) -> Option<usize> {
        self.doors.iter().position(|door| door.id == object)
    }

    fn toggle_nearest_door(&mut self) {
        if self.pending_action.is_some() {
            return;
        }
        let pending = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.players.get(self.config.seat))
            .and_then(|player| player.pending_door)
            .or(self.awaiting_door);
        if let Some(door) = pending {
            self.pending_action = Some((
                Intent::CancelDoor {
                    door: door.object,
                    open: door.open,
                },
                Instant::now(),
            ));
            self.status = "Interruption du geste…".into();
            return;
        }
        if self.awaiting_action.is_some() {
            return;
        }
        let Some((door, open)) = self.nearest_door() else {
            self.status = "Aucune porte à portée.".into();
            return;
        };
        let (object, name) = (door.id, door.name.clone());
        self.pending_action = Some((
            Intent::SetDoor {
                door: object,
                open: !open,
            },
            Instant::now(),
        ));
        self.status = if open {
            format!("Fermeture de {name}…")
        } else {
            format!("Ouverture de {name}…")
        };
    }

    fn cross_nearest(&mut self) {
        if self.destination.is_none()
            || !self.doors.iter().any(|door| door.passage)
            || self.pending_action.is_some()
            || self.awaiting_action.is_some()
        {
            return;
        }
        if let Some(door) = self.nearest_passage() {
            self.replay_axis = Vec2::ZERO;
            self.replay_goal = None;
            self.pending_action = Some((Intent::Cross(door), Instant::now()));
            self.status = "Passage en cours…".into();
        } else {
            self.status = "Approchez-vous d’une porte de passage.".into();
        }
    }

    fn nearest_enemy(&self) -> Option<(&Npc, u32)> {
        let combat = self.combat.as_ref()?;
        let snapshot = self.snapshot.as_ref()?;
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        self.npcs
            .iter()
            .filter_map(|npc| {
                let vitality = *combat.enemy_vitality.get(npc.enemy_index?)?;
                let distance = npc.position.distance_squared(position);
                (vitality > 0 && distance <= self.attack_range_squared)
                    .then_some((npc, vitality, distance))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(npc, vitality, _)| (npc, vitality))
    }

    fn attack_nearest(&mut self) {
        if self.pending_action.is_some() || self.awaiting_action.is_some() || self.combat.is_none()
        {
            return;
        }
        if let Some((npc, _)) = self.nearest_enemy() {
            self.pending_action = Some((Intent::Attack(npc.id), Instant::now()));
            self.status = "Attaque en cours…".into();
        } else {
            self.status = "Aucun adversaire à portée.".into();
        }
    }

    fn event(&mut self, kind: &'static str, accepted: Option<bool>) {
        if self.config.replay.is_none() || self.events.len() >= 256 {
            return;
        }
        if let Some(snapshot) = &self.snapshot {
            self.events.push(Event {
                kind,
                tick: snapshot.tick,
                local: snapshot.players[self.config.seat].position,
                remote: snapshot.players[(self.config.seat + 1) % self.config.player_count]
                    .position,
                inventory: snapshot
                    .players
                    .iter()
                    .map(|player| player.inventory)
                    .collect(),
                party_positions: (self.config.player_count > 2).then(|| {
                    snapshot
                        .players
                        .iter()
                        .map(|player| player.position)
                        .collect()
                }),
                party_online: (self.config.player_count > 2).then(|| {
                    snapshot
                        .players
                        .iter()
                        .map(|player| player.online)
                        .collect()
                }),
                taken: snapshot.taken.len(),
                accepted,
                combat: self.combat.clone(),
                quests: self.story.states.clone(),
                campaign_quest: if kind == "campaign_quest" {
                    self.story.campaign_entry.clone()
                } else {
                    None
                },
            });
        }
    }
}

impl Client {
    pub(in crate::module_game) fn is_admitted(&self) -> bool {
        // The scene input capture uses this predicate to release the cursor for
        // local overlays. The transport snapshot and server remain live.
        self.snapshot.is_some() && !self.pause.open
    }

    pub(in crate::module_game) fn local_menu_open(&self) -> bool {
        self.pause.open || self.commerce.is_open()
    }

    pub(in crate::module_game) fn blocks_player_movement(
        &self,
        keys: &ButtonInput<KeyCode>,
    ) -> bool {
        !self.is_admitted()
            || self.story.blocks_movement()
            || self.party.blocks_movement()
            || self.commerce.blocks_movement()
            || (keys.just_pressed(KeyCode::KeyT) && self.has_speakers())
            || (keys.just_pressed(KeyCode::KeyJ) && self.story.quest_count() > 0)
            || (keys.just_pressed(KeyCode::KeyK) && !self.party.is_open())
            || (keys.just_pressed(KeyCode::KeyC) && !self.commerce.is_open())
    }

    fn commerce_input(&mut self, keys: &ButtonInput<KeyCode>) -> bool {
        if self.commerce.is_open() {
            if keys.just_pressed(KeyCode::KeyC) {
                self.commerce.close();
            } else {
                let _ = self.commerce.input(keys);
            }
            return true;
        }
        if !keys.just_pressed(KeyCode::KeyC) {
            return false;
        }
        if self.story.blocks_movement() {
            return true;
        }
        if self.pending_action.is_none() && self.awaiting_action.is_none() {
            self.party.close();
            self.commerce.open();
        } else {
            self.status = "Terminez l’action en cours avant d’ouvrir le commerce.".into();
        }
        true
    }

    fn party_input(&mut self, keys: &ButtonInput<KeyCode>) -> bool {
        if self.party.is_open() {
            if keys.just_pressed(KeyCode::KeyK) {
                self.party.close();
            } else {
                let _ = self.party.input(keys);
            }
            return true;
        }
        if !keys.just_pressed(KeyCode::KeyK) {
            return false;
        }
        if self.story.blocks_movement() {
            return true;
        }
        if self.pending_action.is_none() && self.awaiting_action.is_none() {
            self.party.open();
        } else {
            self.status = "Terminez l’action en cours avant d’ouvrir la coopération.".into();
        }
        true
    }
}

fn validate_replay(replay: &Replay) -> Result<(), &'static str> {
    if replay.steps.is_empty()
        || replay.steps.len() > 100
        || !replay.report.is_absolute()
        || replay.report.exists()
        || replay
            .capture
            .as_ref()
            .is_some_and(|path| !path.is_absolute() || path.exists())
        || replay
            .steps
            .windows(2)
            .any(|pair| pair[0].at() > pair[1].at())
        || !matches!(replay.steps.last(), Some(Step::Exit { at_ms: 1..=120_000 }))
        || replay.steps.iter().any(|step| match step {
            Step::Move { world_axis, .. } => {
                let axis = Vec2::from_array(*world_axis);
                !axis.is_finite() || axis.length_squared() > 1.01
            }
            Step::MoveTo { position_xz, .. } => !Vec2::from_array(*position_xz).is_finite(),
            _ => false,
        })
    {
        return Err("Scénario coopératif invalide.");
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "Spawns the whole cooperative scene in one ordered pass so every entity stays visible together."
)]
fn spawn(
    mut commands: Commands,
    client: Res<Client>,
    profile: Res<PlayerRuntimeProfile>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fonts: ResMut<Assets<Font>>,
) {
    let capsule = meshes.add(Capsule3d::new(0.35, 1.10));
    let player_height =
        2.0 * (profile.0.controller.capsule_radius_m + profile.0.controller.capsule_half_segment_m);
    let remote_capsule =
        if player_height.to_bits() == forge_engine::amphibious_locomotion::WALK_HEIGHT.to_bits() {
            capsule.clone()
        } else {
            meshes.add(Capsule3d::new(
                profile.0.controller.capsule_radius_m,
                2.0 * profile.0.controller.capsule_half_segment_m,
            ))
        };
    let material = |materials: &mut Assets<StandardMaterial>, color| {
        materials.add(StandardMaterial {
            base_color: color,
            unlit: true,
            ..default()
        })
    };
    let remote = material(&mut materials, Color::srgb(0.14, 0.72, 0.55));
    for seat in (0..client.config.player_count).filter(|seat| *seat != client.config.seat) {
        let body = commands
            .spawn((
                RemotePlayer {
                    seat,
                    motion_started_us: 0,
                    anchor: Vec3::ZERO,
                    measured: true,
                },
                Mesh3d(remote_capsule.clone()),
                MeshMaterial3d(remote.clone()),
                Visibility::Hidden,
            ))
            .id();
        if let Some(Some(model)) = client.avatar_models.get(seat) {
            avatars::spawn(
                &mut commands,
                body,
                &asset_server,
                model,
                seat,
                client.avatar_gestures.get(seat).cloned().flatten(),
                client.avatar_hands.get(seat).cloned().flatten(),
            );
        }
    }
    let friendly = material(&mut materials, Color::srgb(0.31, 0.57, 0.90));
    let enemy = material(&mut materials, Color::srgb(0.70, 0.20, 0.16));
    for npc in &client.npcs {
        let material = if npc.enemy_index.is_some() {
            &enemy
        } else {
            &friendly
        };
        let mut body = commands.spawn((
            forge_engine::DomainEntityId(npc.id),
            forge_engine::gameplay::GameplayBody::default(),
            Mesh3d(capsule.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(npc.position),
        ));
        if let Some(index) = npc.enemy_index {
            body.insert((
                SharedEnemy(index),
                npc_collider(),
                ColliderDisabled,
                Visibility::Hidden,
            ));
        }
    }
    let stone = material(&mut materials, Color::srgb(0.90, 0.69, 0.25));
    for object in &client.objects {
        commands.spawn((
            SharedObject(object.id),
            forge_engine::DomainEntityId(object.id),
            forge_engine::gameplay::GameplayBody::default(),
            Mesh3d(meshes.add(Cuboid::from_size(object.half_extents * 2.0))),
            MeshMaterial3d(stone.clone()),
            Transform::from_translation(object.position),
        ));
    }
    if !client.doors.is_empty() {
        let timber = material(&mut materials, Color::srgb(0.35, 0.20, 0.10));
        for (index, door) in client.doors.iter().enumerate() {
            let open = client.door_states.get(index).copied().unwrap_or(false);
            let half = door.half_extents;
            let visual_depth = if door.authored_visual {
                half.z
            } else {
                forge_engine::gameplay::visuals::fallback_door_dimensions(half).0
            };
            let entity = {
                let mut body = commands.spawn((
                    SharedDoor(index),
                    forge_engine::DomainEntityId(door.id),
                    forge_engine::gameplay::GameplayBody::default(),
                    Mesh3d(meshes.add(Cuboid::new(half.x * 2.0, half.y * 2.0, visual_depth * 2.0))),
                    MeshMaterial3d(timber.clone()),
                    Transform::from_translation(door.position),
                    Collider::cuboid(half.x, half.y, half.z),
                    Visibility::Visible,
                ));
                if open {
                    body.insert((Visibility::Hidden, ColliderDisabled));
                }
                body.id()
            };
            if !door.authored_visual {
                forge_engine::gameplay::visuals::spawn_fallback_door_handles(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    entity,
                    half,
                );
            }
        }
    }
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    commands.spawn((
        Status,
        Text::new("Connexion…"),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Px(17.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: px(18.0),
            left: px(18.0),
            padding: UiRect::all(px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.92)),
    ));
    story::spawn_panel(&mut commands, font.clone());
    party_actions::spawn_panel(&mut commands, font.clone());
    commerce::spawn_panel(&mut commands, font.clone());
    pause::spawn_panel(&mut commands, font);
}

fn controls(
    mut commands: Commands,
    mut client: ResMut<Client>,
    keys: Res<ButtonInput<KeyCode>>,
    player: Res<PlayerRuntimeSnapshot>,
    graphics: Option<Res<super::super::graphics::GraphicsUi>>,
    (preferences, gameplay): (
        Option<Res<super::super::player_preferences::Settings>>,
        Option<Res<forge_engine::native_gameplay::NativeGameplayUi>>,
    ),
    mut exit: MessageWriter<AppExit>,
) {
    if client.pause.open {
        replay_controls(&mut client, &player, &mut commands, &mut exit);
        return;
    }
    if preferences.as_ref().is_some_and(|settings| settings.open)
        || gameplay.as_ref().is_some_and(|panel| panel.is_open())
    {
        client.story.close();
        client.party.close();
        client.commerce.close();
        return;
    }
    if keys.just_pressed(KeyCode::F2) || graphics.as_ref().is_some_and(|graphics| graphics.open) {
        client.story.close();
        client.party.close();
        client.commerce.close();
    } else if client.is_admitted()
        && !client.commerce_input(&keys)
        && !client.party_input(&keys)
        && !client.story_input(&keys)
    {
        if keys.just_pressed(KeyCode::KeyE) {
            client.pickup_nearest();
        }
        if keys.just_pressed(KeyCode::KeyF) {
            client.attack_nearest();
        }
        if keys.just_pressed(KeyCode::KeyO) {
            client.toggle_nearest_door();
        }
        if keys.just_pressed(KeyCode::KeyP) {
            client.cross_nearest();
        }
    }
    if keys.just_pressed(KeyCode::KeyR) && client.session_end.is_none() {
        reconnect(&mut client);
    }
    replay_controls(&mut client, &player, &mut commands, &mut exit);
}

fn replay_controls(
    client: &mut Client,
    player: &PlayerRuntimeSnapshot,
    commands: &mut Commands,
    exit: &mut MessageWriter<AppExit>,
) {
    if client.config.replay.is_none() {
        return;
    }
    if client.started.elapsed() > Duration::from_secs(160) {
        error!("Cooperative replay deadline reached");
        exit.write(AppExit::error());
        return;
    }
    if client.replay_started.is_none()
        && client.snapshot.as_ref().is_some_and(|s| {
            if client.replay_in_area {
                s.players[client.config.seat].online
            } else {
                s.players.iter().all(|p| p.online)
            }
        })
    {
        client.replay_started = Some(Instant::now());
        if !client.replay_in_area {
            client.event("both_online", None);
        }
    }
    let Some(start) = client.replay_started else {
        return;
    };
    sample_replay_network(client, false);
    let index = client.step;
    let replay = client.config.replay.as_ref().expect("checked replay");
    let Some(step) = replay.steps.get(index) else {
        return;
    };
    if start.elapsed().as_millis() < u128::from(step.at()) {
        return;
    }
    match *step {
        Step::Move { world_axis, .. } => {
            let axis = Vec2::from_array(world_axis);
            client.replay_goal = None;
            if axis != Vec2::ZERO && client.replay_axis == Vec2::ZERO {
                begin_replay_motion(client, index, player.player_position);
            }
            client.replay_axis = axis;
        }
        Step::MoveTo { position_xz, .. } => {
            let goal = Vec2::from_array(position_xz);
            // A repeated goal, or one already inside the steering tolerance,
            // must not restart the measurement: the axis would stay zero and a
            // fresh `motion_started_us` would only skew the remote projection.
            let remaining_squared = player.player_position.xz().distance_squared(goal);
            if client.replay_goal != Some(goal)
                && remaining_squared > REPLAY_GOAL_TOLERANCE_M.powi(2)
            {
                begin_replay_motion(client, index, player.player_position);
            }
            client.replay_goal = Some(goal);
            client.replay_axis = Vec2::ZERO;
        }
        Step::Pickup { .. } => client.pickup_nearest(),
        Step::Cross { .. } => client.cross_nearest(),
        Step::Attack { .. } => client.attack_nearest(),
        Step::Talk { .. } => client.open_dialogue(),
        Step::ChooseDialogue { choice, .. } => client.choose_dialogue(choice),
        Step::Journal { index, .. } => client.open_journal(index),
        Step::Reconnect { .. } => reconnect(client),
        Step::Capture { .. } => {
            if let Some(path) = replay.capture.clone() {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
            }
        }
        Step::Exit { .. } => {
            client.event("exit", None);
            if let Err(error) = write_report(client) {
                error!(%error, "Could not write cooperative replay");
                exit.write(AppExit::error());
            } else {
                exit.write(AppExit::Success);
            }
        }
    }
    client.step += 1;
}

/// Starts one replay motion measurement from the pose observed when the step
/// fires. `Step::Move` and `Step::MoveTo` share it so both report the same
/// `first_fixed_step`, `local_projection` and remote projection samples. The
/// sequence is still stamped by `track_local` on the first fixed step that
/// actually submits an axis, so confirmation keeps its existing path.
fn begin_replay_motion(client: &mut Client, replay_step: usize, anchor: Vec3) {
    client.local_motion = Some(Motion {
        replay_step,
        at: Instant::now(),
        anchor,
        sequence: None,
        input_queued_at: None,
        displaced: false,
        projected: false,
        confirmed: false,
    });
    client.motion_started_us = wall_us();
}

fn reconnect(client: &mut Client) {
    close_correction_episode(client);
    client.event("disconnect", None);
    client.link = None;
    client.attempt = None;
    client.snapshot = None;
    for gesture in &mut client.gestures {
        gesture.reset();
    }
    client.next_connect = Instant::now() + Duration::from_millis(400);
    client.status = "Reconnexion…".into();
    client.combat = None;
    client.progression = None;
    client.story.reset_connection();
    client.party.reset_connection();
    client.commerce.reset_connection();
    client.pause.close();
    client.door_revision = None;
    client.pending_action = None;
    client.awaiting_action = None;
    client.awaiting_door = None;
    client.sent_poses.clear();
    client.last_authority = None;
    client.authority_pose = None;
    client.reconciliation.reset();
}

fn replay_input(
    client: Res<Client>,
    snapshot: Res<PlayerRuntimeSnapshot>,
    mut pending: ResMut<PendingPlayerControlCommand>,
) {
    if client.config.replay.is_none()
        || client.snapshot.is_none()
        || client.pause.open
        || client.story.blocks_movement()
        || client.party.blocks_movement()
        || client.commerce.blocks_movement()
    {
        return;
    }
    let axis = client.replay_goal.map_or(client.replay_axis, |goal| {
        let delta = goal - snapshot.player_position.xz();
        if delta.length_squared() > REPLAY_GOAL_TOLERANCE_M.powi(2) {
            delta.normalize_or_zero()
        } else {
            Vec2::ZERO
        }
    });
    let local =
        Quat::from_rotation_y(-snapshot.camera_yaw_radians) * Vec3::new(axis.x, 0.0, axis.y);
    let _ = pending.submit(PlayerControlCommand {
        move_axis: Vec2::new(local.x, -local.z),
        ..default()
    });
}

// Extract the most recent authority state before this frame's fixed steps.
// Reading only in FixedUpdate makes a rendered frame wait for the next tick
// even when the transport already holds a newer snapshot.
#[expect(
    clippy::too_many_lines,
    reason = "Preserve the order of reliable state, motion datagrams and scene transitions within one receive pass."
)]
fn receive_state(
    mut client: ResMut<Client>,
    ready: Res<PlayerSimulationReady>,
    player: Res<PlayerRuntimeSnapshot>,
    profile: Res<PlayerRuntimeProfile>,
    visuals: Res<forge_engine::gameplay::visuals::GameplayVisualStatus>,
    mut local: Query<(&mut Transform, &mut PlayerMotionState), With<ForgePlayerCharacter>>,
    mut exit: MessageWriter<AppExit>,
) {
    let client = &mut *client;
    if !ready.0 || player.fixed_tick == 0 || visuals.ready < visuals.expected {
        return;
    }
    if client.config.replay.is_some() {
        client.corrections.receive_frames = client.corrections.receive_frames.saturating_add(1);
    }
    // The authority runs the same configured profile at its own fixed rate. Its
    // sprint target is the physical ceiling used to recognise a return.
    let authority_speed_mps =
        profile.0.controller.walk_speed_mps * profile.0.controller.sprint_multiplier;
    let now = Instant::now();
    let Some(mut link) = client.link.take() else {
        match client.connect(now) {
            Ok(link) => client.link = link,
            Err(error) => {
                debug!(%error, "Cooperative connection attempt failed");
                if matches!(client.status.as_str(), "Connexion…" | "Reconnexion…") {
                    client.status =
                        "Serveur injoignable. Vérifiez le réseau et le code d’invitation.".into();
                }
            }
        }
        return;
    };
    let Ok(replies) = link.receive::<Response>() else {
        reconnect(client);
        return;
    };
    let mut last = None;
    let mut combat = None;
    let mut quests = None;
    let mut journal_stamp = None;
    let mut journal_page = None;
    let mut dialogue = None;
    let mut doors = None;
    let mut party = None;
    for response in replies {
        match response {
            Response::Snapshot(mut snapshot) => {
                if snapshot.players.len() != client.config.player_count {
                    reconnect(client);
                    client.status =
                        "Le nombre de places ne correspond pas à cette invitation.".into();
                    return;
                }
                if snapshot.combat.is_some() {
                    combat = snapshot.combat.take();
                }
                if snapshot.quests.is_some() {
                    quests = snapshot.quests.take();
                }
                if snapshot.journal.is_some() {
                    journal_stamp = snapshot.journal.take();
                }
                last = Some(snapshot);
            }
            Response::Dialogue { sequence, offer } => dialogue = Some((sequence, offer)),
            Response::Journal(page) => journal_page = Some(page),
            Response::Party(reply) => party = Some(reply),
            Response::Doors { revision, states } => doors = Some((revision, states)),
            Response::Passage {
                sequence,
                destination,
            } => {
                if let Some(destination) = destination
                    && destination.manifest == client.identity.manifest
                    && destination.area != client.identity.area
                    && [
                        super::feature_wire_version(client.config.player_count, false),
                        super::feature_wire_version(client.config.player_count, true),
                        super::feature_wire_version(client.config.player_count, false) + 256,
                        super::feature_wire_version(client.config.player_count, true) + 256,
                    ]
                    .contains(&destination.version)
                    && let Some(change) = client.destination.clone()
                {
                    if client.config.replay.is_some() && client.snapshot.is_some() {
                        client.event("passage", Some(true));
                        if let Err(error) = write_report(client) {
                            error!(%error, "Cooperative passage report failed");
                            exit.write(AppExit::error());
                            return;
                        }
                    }
                    change.select(destination);
                    exit.write(AppExit::Success);
                    return;
                }
                if client
                    .awaiting_action
                    .is_some_and(|(pending, _)| pending == sequence)
                {
                    client.awaiting_action = None;
                    client.status = "Passage refusé. Réessayez.".into();
                }
            }
            Response::Refused { reason } => {
                let session_end = if PartyClose::from_reason(&reason).is_some() {
                    Some(SessionEnd::Closed)
                } else if reason == HOST_DISCONNECTED_REASON {
                    Some(SessionEnd::DisconnectedByHost)
                } else {
                    None
                };
                reconnect(client);
                client.session_end = session_end;
                client.status = reason;
                return;
            }
        }
    }
    let quests_changed = quests.is_some();
    if let Some(states) = quests {
        let Some(states) = states
            .into_statuses()
            .filter(|states| states.len() == client.story.local_quest_count())
        else {
            reconnect(client);
            client.status = "Journal incompatible avec cette zone.".into();
            return;
        };
        client.story.states = Some(states);
    }
    let motion = match link.receive_motion() {
        Some(MotionDatagram::State(state)) => Some(state),
        _ => None,
    };
    if motion.is_some() && client.config.replay.is_some() {
        client.corrections.motion_datagrams_seen =
            client.corrections.motion_datagrams_seen.saturating_add(1);
    }
    if let Some((revision, states)) = doors
        && client
            .door_revision
            .is_none_or(|current| revision >= current)
    {
        let Some(states) = states
            .into_states()
            .filter(|states| states.len() == client.doors.len())
        else {
            reconnect(client);
            client.status = "État des portes incompatible avec cette zone.".into();
            return;
        };
        client.door_states = states;
        client.door_revision = Some(revision);
    }
    if let Some(mut snapshot) = last {
        if !snapshot.players[client.config.seat].online {
            reconnect(client);
            return;
        }
        if apply_gesture_snapshot(client, &snapshot).is_err() {
            reconnect(client);
            client.status = "État du geste incompatible avec cette zone.".into();
            return;
        }
        if combat.as_ref().is_some_and(|view| {
            view.enemy_vitality.len() != client.enemy_count
                || view.stamina.len() != client.config.player_count
                || view.vitality.len() != client.config.player_count
                || view.targets.len() != client.config.player_count
        }) || (client.combat.is_none() && combat.is_none())
            || client.story.states.is_none()
        {
            reconnect(client);
            client.status = "État du combat incompatible avec cette zone.".into();
            return;
        }
        let changed = combat.is_some();
        if let Some(view) = combat {
            client.combat = Some(view);
        }
        if let Some(previous) = client.snapshot.as_ref().and_then(Snapshot::motion_state) {
            snapshot.apply_motion(&previous);
        }
        if let Some(motion) = motion
            && snapshot.apply_motion(&motion)
            && client.config.replay.is_some()
        {
            client.corrections.motion_datagrams_applied = client
                .corrections
                .motion_datagrams_applied
                .saturating_add(1);
        }
        if let Some(progress) = snapshot.progression {
            client.progression = Some(progress);
        }
        client.last_snapshot_at = now;
        accept_snapshot(client, snapshot, &link, authority_speed_mps, &mut local);
        if changed {
            client.event("combat_state", None);
        }
    } else if let Some(motion) = motion
        && let Some(snapshot) = client.snapshot.as_mut()
        && snapshot.apply_motion(&motion)
    {
        let own = snapshot.players[client.config.seat];
        let tick = snapshot.tick;
        if client.config.replay.is_some() {
            client.corrections.motion_datagrams_applied = client
                .corrections
                .motion_datagrams_applied
                .saturating_add(1);
        }
        client.last_snapshot_at = now;
        apply_authoritative_motion(
            client,
            own,
            tick,
            false,
            authority_speed_mps,
            &link,
            &mut local,
        );
    }
    if quests_changed {
        client.event("quest_state", None);
    }
    if let Some(stamp) = journal_stamp {
        client.story.receive_stamp(stamp);
    }
    if let Some(page) = journal_page
        && client.story.receive_journal(page)
    {
        client.event("campaign_quest", None);
    }
    if let Some((sequence, offer)) = dialogue {
        client.receive_dialogue(sequence, offer);
    }
    if let Some(reply) = party {
        if !reply.view.actors.iter().any(|actor| {
            actor.actor == reply.view.viewer && usize::from(actor.slot) == client.config.seat + 1
        }) {
            reconnect(client);
            client.status = "Équipe incompatible avec votre place.".into();
            return;
        }
        if let Err(error) = client.commerce.receive(reply.clone()) {
            warn!(%error, "Cooperative commerce reply refused");
            reconnect(client);
            client.status = "État d’échange incompatible avec cette zone.".into();
            return;
        }
        if let Err(error) = client.party.receive(reply) {
            warn!(%error, "Cooperative party reply refused");
            reconnect(client);
            client.status = "État d’équipe incompatible avec cette zone.".into();
            return;
        }
    }
    if client.last_snapshot_at.elapsed() > Duration::from_secs(3) {
        reconnect(client);
        return;
    }
    client.link = Some(link);
}

fn publish_local_gesture(
    mut client: ResMut<Client>,
    mut phases: ResMut<forge_engine::gameplay::visuals::ReplicaGesturePhases>,
    mut targets: Option<ResMut<forge_engine::gameplay::visuals::ReplicaGestureTargets>>,
) {
    phases.0.clear();
    if let Some(targets) = targets.as_deref_mut() {
        targets.0.clear();
    }
    let Some(player) = client.governed_player else {
        return;
    };
    if !client.identity.gesture {
        return;
    }
    let seat = client.config.seat;
    let now = client.started.elapsed();
    if let Some(projection) = client
        .gestures
        .get_mut(seat)
        .and_then(|tracker| tracker.project(now))
    {
        phases.0.insert(player, projection.fraction);
        if let Some(targets) = targets.as_deref_mut() {
            targets.0.insert(player, projection.target);
        }
    }
}

fn apply_gesture_snapshot(client: &mut Client, snapshot: &Snapshot) -> Result<(), ()> {
    let Some(revision) = snapshot.gesture_revision else {
        return if client.identity.gesture
            || snapshot
                .players
                .iter()
                .any(|player| player.gesture.is_some())
        {
            Err(())
        } else {
            Ok(())
        };
    };
    if !client.identity.gesture || snapshot.players.len() != client.gestures.len() {
        return Err(());
    }
    let now = client.started.elapsed();
    let mut next = client.gestures.clone();
    for (tracker, player) in next.iter_mut().zip(&snapshot.players) {
        if let Some(sample) = player.gesture {
            let rule = client.gesture_rules.get(&sample.target).ok_or(())?;
            if !player.online
                || sample.revision != revision
                || sample.duration_ms != rule.duration_ms
                || sample.contact_ms != rule.contact_ms
            {
                return Err(());
            }
            tracker.accept(sample, now).map_err(|_| ())?;
        } else {
            tracker.clear(revision);
        }
    }
    client.gestures = next;
    Ok(())
}

fn send_input(
    mut client: ResMut<Client>,
    ready: Res<PlayerSimulationReady>,
    player: Res<PlayerRuntimeSnapshot>,
    visuals: Res<forge_engine::gameplay::visuals::GameplayVisualStatus>,
) {
    let client = &mut *client;
    if client.snapshot.is_none()
        || !ready.0
        || player.fixed_tick == 0
        || visuals.ready < visuals.expected
    {
        return;
    }
    let Some(mut link) = client.link.take() else {
        return;
    };
    if let Some(index) = client.story.journal_request.take()
        && link.queue(&Request::Journal { index }).is_err()
    {
        reconnect(client);
        return;
    }
    let next_party = client.sequence.saturating_add(1);
    let party_request = if let Some(request) = client.commerce.take_request(next_party) {
        Some(request)
    } else {
        client.party.take_request(next_party)
    };
    if let Some(request) = party_request {
        if link.queue(&Request::Party(request)).is_err() {
            reconnect(client);
            return;
        }
        client.sequence = next_party;
    }
    let command = if client.pause.open {
        // A local menu must not move the authoritative avatar. Other seats
        // continue to receive and apply their own inputs.
        PlayerControlCommand::default()
    } else {
        player.applied_command
    };
    client.sequence += 1;
    if client.config.replay.is_some() {
        track_local(client, &player);
    }
    let pending = client.pending_action.take();
    let mut input = Input {
        sequence: client.sequence,
        axis: command.move_axis.to_array(),
        heading: player.camera_yaw_radians,
        sprint: command.sprint,
        jump: command.jump,
        motion_started_us: client.motion_started_us,
        ..default()
    };
    let (crossing, cancellation) = apply_pending_intent(client, &mut input, pending);
    let queued = if let Some((door, open)) = cancellation {
        link.queue(&Request::CancelDoor {
            sequence: input.sequence,
            door,
            open,
        })
    } else if let Some(door) = crossing {
        link.queue(&Request::Cross {
            sequence: input.sequence,
            door,
        })
    } else if link.supports_motion_datagrams() && pending.is_none() && !input.jump {
        link.queue_motion(&MotionDatagram::Input(MotionInput {
            sequence: input.sequence,
            axis: input.axis,
            heading: input.heading,
            sprint: input.sprint,
            motion_started_us: input.motion_started_us,
        }))
    } else {
        link.queue(&Request::Input(input))
    };
    if queued.is_ok() {
        // The command just applied locally is the one the server will apply for
        // this sequence. Keep its post-tick pose so later authority can be
        // compared against the matching trajectory point, not the current one.
        client.sent_poses.record(
            input.sequence,
            player.fixed_tick,
            player.player_position,
            client.reconciliation.applied,
        );
        if let Some((_, requested)) = pending {
            client.awaiting_action = Some((input.sequence, requested));
            if client.config.replay.is_some() {
                client.samples.push(Measurement {
                    kind: "action_intent_to_queue",
                    milliseconds: requested.elapsed().as_secs_f64() * 1000.0,
                    replay_step: None,
                });
            }
        }
        if let Some(motion) = &mut client.local_motion
            && motion.sequence == Some(input.sequence)
        {
            motion.input_queued_at = Some(Instant::now());
        }
        client.link = Some(link);
    } else {
        reconnect(client);
    }
}

fn apply_pending_intent(
    client: &mut Client,
    input: &mut Input,
    pending: Option<(Intent, Instant)>,
) -> (Option<EntityId>, Option<(EntityId, bool)>) {
    let mut crossing = None;
    let mut cancellation = None;
    if let Some((intent, _)) = pending {
        match intent {
            Intent::Pickup(object) => input.pickup = Some(object),
            Intent::Attack(target) => input.attack = Some(target),
            Intent::Talk(speaker) => input.talk = Some(speaker),
            Intent::ChooseDialogue(choice) => input.dialogue_choice = Some(choice),
            Intent::SetDoor { door, open } => {
                input.door = Some(DoorIntent { object: door, open });
                client.awaiting_door = input.door;
            }
            Intent::CancelDoor { door, open } => {
                cancellation = Some((door, open));
            }
            Intent::Cross(door) => crossing = Some(door),
            // Party mutations travel as their own reliable request.
            Intent::Party(_) => (),
        }
    }
    (crossing, cancellation)
}

#[expect(
    clippy::too_many_lines,
    reason = "Applies one authoritative snapshot atomically across motion, party, story and revision state."
)]
fn accept_snapshot(
    client: &mut Client,
    snapshot: Snapshot,
    link: &Link,
    authority_speed_mps: f32,
    local: &mut Query<(&mut Transform, &mut PlayerMotionState), With<ForgePlayerCharacter>>,
) {
    let own = snapshot.players[client.config.seat];
    let joined = client.snapshot.is_none();
    let remote_transition = client.snapshot.as_ref().and_then(|previous| {
        previous
            .players
            .iter()
            .zip(&snapshot.players)
            .enumerate()
            .find_map(|(seat, (before, after))| {
                (seat != client.config.seat && before.online != after.online).then_some(
                    if after.online {
                        "remote_online"
                    } else {
                        "remote_offline"
                    },
                )
            })
    });
    apply_authoritative_motion(
        client,
        own,
        snapshot.tick,
        joined,
        authority_speed_mps,
        link,
        local,
    );
    client.snapshot = Some(snapshot);
    if let Some(event) = remote_transition {
        client.event(event, None);
    }
    if joined {
        #[cfg(feature = "qualification")]
        if client.destination.is_some() {
            println!("FORGE_COOP_AREA_READY {}", client.identity.area);
        }
        client.joined += 1;
        if client.joined == 1 {
            client.last_action = own.action;
        }
        client.status = "Partie rejointe".into();
        info!(
            seat = client.config.seat + 1,
            "Cooperative server admitted player"
        );
        client.event(if client.joined == 1 { "join" } else { "resume" }, None);
    }
    if let Some(action) = own.action
        && client
            .last_action
            .is_none_or(|previous| action.sequence > previous.sequence)
    {
        client.last_action = Some(action);
        let (kind, confirmation, message) = if action.dialogue_speaker.is_some() {
            (
                "dialogue_choice",
                "dialogue_confirmation",
                if action.accepted {
                    "Choix enregistré."
                } else {
                    "Choix indisponible. Parlez de nouveau au personnage."
                },
            )
        } else if action.attack_target.is_some() {
            (
                "attack",
                "attack_confirmation",
                if action.accepted {
                    "Coup porté."
                } else {
                    "Attaque refusée."
                },
            )
        } else if let Some(door) = own.door {
            let open = client
                .door_index(door.object)
                .and_then(|index| client.door_states.get(index).copied())
                .unwrap_or(door.open);
            (
                "door",
                "door_confirmation",
                if action.accepted && door.cancelled {
                    "Geste interrompu."
                } else if action.accepted {
                    if open {
                        "Porte ouverte."
                    } else {
                        "Porte fermée."
                    }
                } else if door.open {
                    "Ouverture refusée."
                } else {
                    "Fermeture refusée."
                },
            )
        } else {
            (
                "pickup",
                "pickup_confirmation",
                if action.accepted {
                    "Objet ramassé"
                } else {
                    "Ramassage refusé"
                },
            )
        };
        if let Some((sequence, requested)) = client.awaiting_action
            && action.sequence == sequence
        {
            client.awaiting_action = None;
            client.awaiting_door = None;
            if action.dialogue_speaker.is_some() {
                client.story.confirm_choice();
            }
            if client.config.replay.is_some() {
                client.samples.push(Measurement {
                    kind: confirmation,
                    milliseconds: requested.elapsed().as_secs_f64() * 1000.0,
                    replay_step: None,
                });
            }
        }
        client.status = message.into();
        client.event(kind, Some(action.accepted));
    }
}

/// Classify one authoritative sample against the input that produced it.
///
/// `applied` is the last input sequence the server received, not necessarily a
/// new one: the server republishes it on every snapshot and may keep simulating
/// that same held input for several ticks. Only a fresh sequence is compared,
/// and the reference is the pose captured when that sequence was sent, rebased
/// on the collision-resolved corrections applied after that capture. The raw
/// pose delta is deliberately not the decision input because it also contains
/// the normal network lead between prediction and authority. A coalesced,
/// rejected or skipped input is what produces a real residual.
///
/// A delayed ACK whose error is fully explained by corrections already resolved
/// is reported as `Compensated` instead of re-snapping the body or dropping the
/// in-flight target that newer samples established.
fn authority_decision(
    applied: u64,
    last_applied: Option<u64>,
    authoritative: Vec3,
    current: Vec3,
    sent: Option<SentPose>,
    applied_corrections: Vec3,
) -> AuthorityDecision {
    if let Some(last) = last_applied {
        if applied < last {
            return AuthorityDecision::Stale;
        }
        if applied == last {
            return AuthorityDecision::Repeated;
        }
    }
    let raw_displacement = authoritative.distance(current);
    let Some(sent) = sent else {
        return if raw_displacement > LOCAL_RESYNC_THRESHOLD_M {
            AuthorityDecision::Resync { residual_m: None }
        } else {
            AuthorityDecision::HistoryMissing
        };
    };
    let sent_residual_m = authoritative.distance(sent.position);
    let residual_m = rebased_error(authoritative, sent, applied_corrections).length();
    if residual_m > LOCAL_RESYNC_THRESHOLD_M {
        AuthorityDecision::Resync {
            residual_m: Some(residual_m),
        }
    } else if sent_residual_m > LOCAL_DIVERGENCE_THRESHOLD_M
        && residual_m <= LOCAL_DIVERGENCE_THRESHOLD_M
    {
        // A delayed ACK explained by resolved corrections must not replace
        // the in-flight target, even above the early entry threshold.
        AuthorityDecision::Compensated { residual_m }
    } else if residual_m > LOCAL_CORRECTION_START_M {
        AuthorityDecision::Progressive { residual_m }
    } else {
        AuthorityDecision::WithinDeadband { residual_m }
    }
}

/// A repeated applied sequence may keep moving the server-side body at the
/// profile speed, and a pause or packet loss only stretches the tick delta.
/// Compare two successive authoritative poses over the elapsed zone ticks and
/// flag only a jump the profile could not have produced. Vertical travel is not
/// part of the budget: a fall or a jump changes height legitimately, while an
/// authoritative return moves horizontally. A small return that fits the
/// movement budget remains indistinguishable from held input; this guard only
/// restores the unmistakable jumps.
fn implausible_authority_jump(
    previous: AuthorityPose,
    next: AuthorityPose,
    max_horizontal_speed_mps: f32,
    tick_seconds: f32,
) -> bool {
    if next.tick <= previous.tick
        || !max_horizontal_speed_mps.is_finite()
        || max_horizontal_speed_mps <= 0.0
        || !tick_seconds.is_finite()
        || tick_seconds <= 0.0
    {
        return false;
    }
    let ticks = next.tick.saturating_sub(previous.tick).max(1);
    // `f32::from(u16)` is exact and avoids a lossy wide cast for a bound that
    // only needs the first minutes of elapsed ticks.
    let elapsed_s = f32::from(u16::try_from(ticks).unwrap_or(u16::MAX)) * tick_seconds;
    let travel_budget = max_horizontal_speed_mps * elapsed_s * AUTHORITY_RETURN_MARGIN;
    let budget = travel_budget + AUTHORITY_RETURN_SLACK_M;
    let horizontal = Vec3::new(
        next.position.x - previous.position.x,
        0.0,
        next.position.z - previous.position.z,
    )
    .length();
    horizontal.is_finite() && horizontal > budget
}

/// Check fresh and repeated ACKs against the same physical bound. Stale ACKs
/// cannot move the body. Short returns and long gaps remain ambiguous.
fn classify_authority_return(
    decision: AuthorityDecision,
    previous: Option<AuthorityPose>,
    next: AuthorityPose,
    speed: f32,
    tick_seconds: f32,
) -> AuthorityDecision {
    if !matches!(decision, AuthorityDecision::Stale)
        && previous
            .is_some_and(|previous| implausible_authority_jump(previous, next, speed, tick_seconds))
    {
        AuthorityDecision::AuthorityReturn
    } else {
        decision
    }
}

fn reconciliation_step(remaining: Vec3) -> Option<Vec3> {
    // Vertical divergence stays with the local floor solver; only horizontal
    // steering is submitted here.
    let horizontal = Vec3::new(remaining.x, 0.0, remaining.z);
    if horizontal.length_squared() <= LOCAL_RECONCILE_EPSILON_M.powi(2) {
        return None;
    }
    Some(horizontal.clamp_length_max(LOCAL_RECONCILE_STEP_M))
}

/// Rapier resolves the input-only desired translation and the submitted step
/// together. The raw extra translation is not a truthful counterfactual when
/// the input itself was blocked: an input exactly opposite to the step can
/// cancel it and look like a full correction. Credit only the two unambiguous
/// shapes, otherwise report the result as ambiguous.
fn correction_attribution(
    pending: PendingReconciliation,
    effective: Vec3,
    desired: Vec3,
) -> CorrectionAttribution {
    let direction = Vec3::new(pending.direction.x, 0.0, pending.direction.z);
    let requested_m = pending.requested_m;
    if !direction.is_finite()
        || !requested_m.is_finite()
        || requested_m <= 0.0
        || direction.length_squared() <= f32::EPSILON
        || !effective.is_finite()
        || !desired.is_finite()
    {
        return CorrectionAttribution::Ambiguous;
    }
    let direction = direction.normalize_or_zero();
    let desired_h = Vec3::new(desired.x, 0.0, desired.z);
    let effective_h = Vec3::new(effective.x, 0.0, effective.z);
    let step = direction * requested_m;
    if effective_h.distance(desired_h + step) <= LOCAL_RECONCILE_EPSILON_M
        && desired_h.dot(direction) >= -LOCAL_RECONCILE_EPSILON_M
    {
        return CorrectionAttribution::Applied(requested_m);
    }
    if desired_h.length_squared() <= LOCAL_RECONCILE_EPSILON_M.powi(2) {
        // Without input movement, the correction is the only source of
        // horizontal travel. A wall can shorten it or turn it into a slide,
        // so only the projection (bounded by the request) is credited.
        let projection = effective_h.dot(direction).clamp(0.0, requested_m);
        return if projection > 0.0 {
            CorrectionAttribution::Applied(projection)
        } else {
            CorrectionAttribution::Blocked
        };
    }
    CorrectionAttribution::Ambiguous
}

/// Trajectory error rebased on the collision-resolved corrections that were
/// already applied after the sent pose was captured. A delayed ACK must be
/// compared against the body state its correction produced, not against the
/// historical pose alone.
fn rebased_error(authoritative: Vec3, sent: SentPose, applied: Vec3) -> Vec3 {
    let error = authoritative - sent.position;
    let compensated = applied - sent.corrections;
    Vec3::new(error.x - compensated.x, error.y, error.z - compensated.z)
}

fn correction_target(authoritative: Vec3, sent: SentPose, applied: Vec3) -> CorrectionTarget {
    let error = authoritative - sent.position;
    let horizontal = Vec3::new(error.x, 0.0, error.z);
    if horizontal.length_squared() <= LOCAL_RECONCILE_EPSILON_M.powi(2) {
        return CorrectionTarget::VerticalOnly;
    }
    // A delayed ack was sent before newer corrections were resolved. Those
    // moves are already in the body and must not be requested a second time.
    let rebased = rebased_error(authoritative, sent, applied);
    let target = Vec3::new(rebased.x, 0.0, rebased.z);
    if target.length_squared() <= LOCAL_RECONCILE_EPSILON_M.powi(2) {
        CorrectionTarget::Settled
    } else {
        CorrectionTarget::Progressive(target)
    }
}

fn record_divergence(
    client: &mut Client,
    zone_tick: u64,
    applied_input: u64,
    sent: Option<SentPose>,
    raw_displacement_m: f32,
    trajectory_error_m: Option<f32>,
    action: &'static str,
) {
    let Some(started) = client.replay_started else {
        return;
    };
    client.corrections.push_divergence(LocalDivergence {
        replay_elapsed_ms: started.elapsed().as_secs_f64() * 1_000.0,
        zone_tick,
        applied_input,
        sent_tick: sent.map(|pose| pose.fixed_tick),
        raw_displacement_m,
        trajectory_error_m,
        action,
    });
}

/// A placement change is not a gameplay correction: zero displacement is a
/// legitimate join, so it stays here and never enters `applied`.
fn record_relocation(
    client: &mut Client,
    reason: &'static str,
    zone_tick: u64,
    applied_input: u64,
    displacement_m: f32,
) {
    let Some(started) = client.replay_started else {
        return;
    };
    client.corrections.push_relocation(LocalRelocation {
        replay_elapsed_ms: started.elapsed().as_secs_f64() * 1_000.0,
        zone_tick,
        applied_input,
        displacement_m,
        reason,
    });
}

/// Records one effective gameplay correction once, with the distance Rapier
/// actually resolved. Joins and resyncs never reach this list.
fn close_correction_episode(client: &mut Client) {
    let Some(episode) = client.reconciliation.finish_target() else {
        return;
    };
    if !episode.applied_m.is_finite() || episode.applied_m <= 0.0 {
        return;
    }
    let Some(started) = client.replay_started else {
        return;
    };
    client.corrections.push_applied(LocalCorrection {
        replay_elapsed_ms: started.elapsed().as_secs_f64() * 1_000.0,
        zone_tick: episode.zone_tick,
        applied_input: episode.applied_input,
        displacement_m: episode.applied_m,
        reason: "progressive",
    });
}

/// Clears the delayed-ACK history together with the collision-resolved ledger
/// it is rebased on. Both are one base: a pose captured before a reset can no
/// longer be rebased against a ledger that started over, and keeping the ledger
/// total without its matching captures would credit the same distance twice.
/// No pose is written here, so re-anchoring never relocates the body and never
/// hides a correction.
fn reanchor_reconciliation(sent_poses: &mut SentPoses, reconciliation: &mut Reconciliation) {
    sent_poses.clear();
    reconciliation.reset();
}

#[expect(
    clippy::too_many_lines,
    reason = "One authority sample is classified, corrected and recorded in a single ordered pass."
)]
fn apply_authoritative_motion(
    client: &mut Client,
    own: Player,
    zone_tick: u64,
    joined: bool,
    authority_speed_mps: f32,
    link: &Link,
    local: &mut Query<(&mut Transform, &mut PlayerMotionState), With<ForgePlayerCharacter>>,
) {
    client.sequence = client.sequence.max(own.applied);
    let authoritative = Vec3::from_array(own.position);
    if let Ok((mut transform, mut motion)) = local.single_mut() {
        if joined {
            // Session start, reconnect and the per-area worker all take this
            // path. The authoritative pose is the placement, not a divergence;
            // it is recorded with a distinct reason so a recovery or area
            // change cannot be mistaken for a gameplay correction.
            let reason = if client.joined == 0 { "join" } else { "resume" };
            let displacement = authoritative - transform.translation;
            transform.translation = authoritative;
            motion.horizontal_velocity = Vec3::ZERO;
            motion.vertical_velocity_mps = 0.0;
            close_correction_episode(client);
            client.sent_poses.clear();
            client.reconciliation.reset();
            client.last_authority = Some(own.applied);
            client.authority_pose = Some(AuthorityPose {
                position: authoritative,
                tick: zone_tick,
            });
            record_relocation(
                client,
                reason,
                zone_tick,
                own.applied,
                displacement.length(),
            );
        } else {
            // Reliable snapshots are ordered, but motion state datagrams are
            // replaceable and can race them. `Snapshot::apply_motion` only
            // accepts a newer tick, and the decision below only accepts a
            // newer applied sequence, so a delayed sample cannot undo one that
            // was already compared.
            let sent = client.sent_poses.pose(own.applied);
            let current = transform.translation;
            let decision = authority_decision(
                own.applied,
                client.last_authority,
                authoritative,
                current,
                sent,
                client.reconciliation.applied,
            );
            let decision = classify_authority_return(
                decision,
                client.authority_pose,
                AuthorityPose {
                    position: authoritative,
                    tick: zone_tick,
                },
                authority_speed_mps,
                super::zone::PERIOD.as_secs_f32(),
            );
            let raw_displacement_m = authoritative.distance(current);
            match decision {
                AuthorityDecision::Repeated => {
                    // The server keeps simulating the same input; this is not
                    // a fresh comparison point. Any in-flight target and its
                    // resolved progress stay active across repeated acks.
                    if client.config.replay.is_some() {
                        client.corrections.repeated_authority_samples = client
                            .corrections
                            .repeated_authority_samples
                            .saturating_add(1);
                    }
                }
                AuthorityDecision::AuthorityReturn => {
                    close_correction_episode(client);
                    let displacement = authoritative - transform.translation;
                    transform.translation = authoritative;
                    motion.horizontal_velocity = Vec3::ZERO;
                    motion.vertical_velocity_mps = 0.0;
                    client.sent_poses.clear();
                    client.reconciliation.reset();
                    record_relocation(
                        client,
                        "authority_return",
                        zone_tick,
                        own.applied,
                        displacement.length(),
                    );
                }
                AuthorityDecision::Stale => {}
                AuthorityDecision::HistoryMissing => {
                    close_correction_episode(client);
                    record_divergence(
                        client,
                        zone_tick,
                        own.applied,
                        None,
                        raw_displacement_m,
                        None,
                        "history_missing",
                    );
                }
                AuthorityDecision::WithinDeadband { residual_m } => {
                    // Finish an active episode against the latest valid target.
                    // The lower entry threshold must not split an episode.
                    if client.reconciliation.refresh_active_target(
                        authoritative,
                        sent,
                        zone_tick,
                        own.applied,
                    ) {
                        close_correction_episode(client);
                    }
                    record_divergence(
                        client,
                        zone_tick,
                        own.applied,
                        sent,
                        raw_displacement_m,
                        Some(residual_m),
                        "within_deadband",
                    );
                }
                AuthorityDecision::Compensated { residual_m } => {
                    // The ACK is fresh, but corrections already resolved after
                    // its pose was sent explain its error. Keep the in-flight
                    // target and its progress: re-snapping or closing here
                    // would erase work that this sample cannot judge.
                    record_divergence(
                        client,
                        zone_tick,
                        own.applied,
                        sent,
                        raw_displacement_m,
                        Some(residual_m),
                        "compensated",
                    );
                }
                AuthorityDecision::Progressive { residual_m } => {
                    let action = if let Some(sent) = sent {
                        match correction_target(authoritative, sent, client.reconciliation.applied)
                        {
                            CorrectionTarget::Progressive(target) => {
                                client
                                    .reconciliation
                                    .set_target(target, zone_tick, own.applied);
                                "progressive_request"
                            }
                            CorrectionTarget::VerticalOnly => {
                                // No horizontal target may survive a vertical
                                // error: drop the old remainder explicitly.
                                close_correction_episode(client);
                                "vertical_only"
                            }
                            CorrectionTarget::Settled => {
                                close_correction_episode(client);
                                "progressive_settled"
                            }
                        }
                    } else {
                        close_correction_episode(client);
                        "history_missing"
                    };
                    record_divergence(
                        client,
                        zone_tick,
                        own.applied,
                        sent,
                        raw_displacement_m,
                        Some(residual_m),
                        action,
                    );
                }
                AuthorityDecision::Resync { residual_m } => {
                    // Beyond the safety bound this is no longer a trajectory
                    // nudge: recovery return, area re-entry or a rejected input
                    // stream. Restore authority at once and record the reason.
                    close_correction_episode(client);
                    let displacement = authoritative - transform.translation;
                    transform.translation = authoritative;
                    motion.horizontal_velocity = Vec3::ZERO;
                    motion.vertical_velocity_mps = 0.0;
                    client.sent_poses.clear();
                    client.reconciliation.reset();
                    record_divergence(
                        client,
                        zone_tick,
                        own.applied,
                        sent,
                        raw_displacement_m,
                        residual_m,
                        "resync",
                    );
                    record_relocation(
                        client,
                        "resync",
                        zone_tick,
                        own.applied,
                        displacement.length(),
                    );
                }
            }
            if !matches!(decision, AuthorityDecision::Stale) {
                client.authority_pose = Some(AuthorityPose {
                    position: authoritative,
                    tick: zone_tick,
                });
            }
            if !matches!(
                decision,
                AuthorityDecision::Repeated | AuthorityDecision::Stale
            ) {
                client.last_authority = Some(own.applied);
            }
        }
    }
    if let Some(motion) = &mut client.local_motion
        && !motion.confirmed
        && let Some(input_sequence) = motion.sequence
        && own.applied >= input_sequence
    {
        motion.confirmed = true;
        let confirmed = Instant::now();
        let elapsed_ms = confirmed.duration_since(motion.at).as_secs_f64() * 1_000.0;
        client.samples.push(Measurement {
            kind: "server_confirmation",
            milliseconds: elapsed_ms,
            replay_step: Some(motion.replay_step),
        });
        let quic_rtt_ms = match link {
            Link::Quic(wire) => Some(wire.connection().rtt().as_secs_f64() * 1_000.0),
            Link::Tcp(_) => None,
        };
        client.motion_confirmations.push(MotionConfirmation {
            replay_step: motion.replay_step,
            input_sequence,
            zone_tick,
            applied_input: own.applied,
            elapsed_ms,
            quic_rtt_ms,
        });
        if let Some(queued) = motion.input_queued_at {
            client.samples.push(Measurement {
                kind: "input_queue_to_confirmation",
                milliseconds: confirmed.duration_since(queued).as_secs_f64() * 1_000.0,
                replay_step: Some(motion.replay_step),
            });
        }
    }
}

fn reconcile_local_motion(
    mut client: ResMut<Client>,
    ready: Res<PlayerSimulationReady>,
    mut players: Query<&mut KinematicCharacterController, With<ForgePlayerCharacter>>,
) {
    let client = &mut *client;
    if client.snapshot.is_none() {
        client.reconciliation.remaining = Vec3::ZERO;
        client.reconciliation.pending = None;
        return;
    }
    if !ready.0
        || client.story.blocks_movement()
        || client.party.blocks_movement()
        || client.commerce.blocks_movement()
    {
        return;
    }
    let Ok(mut controller) = players.single_mut() else {
        return;
    };
    let Some(step) = reconciliation_step(client.reconciliation.remaining) else {
        return;
    };
    let requested_m = step.length();
    if requested_m <= 0.0 {
        return;
    }
    client.reconciliation.pending = Some(PendingReconciliation {
        direction: step / requested_m,
        requested_m,
    });
    // Submitted to the kinematic controller so Rapier resolves obstacles
    // before the pose changes; never assigned to Transform.translation.
    controller.translation = Some(controller.translation.unwrap_or(Vec3::ZERO) + step);
}

/// Keeps only what Rapier actually resolved. The pending command stays in
/// `Reconciliation` until this post-writeback observation, so a wall-blocked
/// step is retried and never counted as an applied correction.
fn settle_reconciliation(mut client: ResMut<Client>, player: Res<PlayerRuntimeSnapshot>) {
    let client = &mut *client;
    if client.reconciliation.pending.is_none() {
        return;
    }
    match client
        .reconciliation
        .settle(player.effective_translation, player.desired_translation)
    {
        SettleOutcome::Progress => {}
        SettleOutcome::Depleted => close_correction_episode(client),
        SettleOutcome::Suspended => {
            // The unattributable step may have moved the body without being
            // credited, so every pose captured before it is no longer a valid
            // rebasing base: its residual would silently absorb that unknown
            // displacement. Record the episode that did resolve, then re-anchor
            // history and ledger together. The pose stays where Rapier left it
            // (no relocation) and `last_authority`/`authority_pose` are kept,
            // so the next sample is still compared against the last accepted
            // authority. Acks whose poses were just dropped have no history and
            // stay `HistoryMissing` until a new pose is captured.
            close_correction_episode(client);
            reanchor_reconciliation(&mut client.sent_poses, &mut client.reconciliation);
        }
    }
}

fn project_combat(
    mut commands: Commands,
    client: Res<Client>,
    mut enemies: Query<(Entity, &SharedEnemy, &mut Visibility, Has<ColliderDisabled>)>,
) {
    for (entity, enemy, mut visibility, disabled) in &mut enemies {
        let alive = client
            .combat
            .as_ref()
            .and_then(|view| view.enemy_vitality.get(enemy.0))
            .is_some_and(|vitality| *vitality > 0);
        let state = if alive {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != state {
            *visibility = state;
        }
        if alive && disabled {
            commands.entity(entity).remove::<ColliderDisabled>();
        } else if !alive && !disabled {
            commands.entity(entity).insert(ColliderDisabled);
        }
    }
}

fn project_doors(
    mut commands: Commands,
    client: Res<Client>,
    mut doors: Query<(Entity, &SharedDoor, &mut Visibility, Has<ColliderDisabled>)>,
) {
    for (entity, door, mut visibility, disabled) in &mut doors {
        let open = client.door_states.get(door.0).copied().unwrap_or(false);
        let state = if open {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if *visibility != state {
            *visibility = state;
        }
        if open && !disabled {
            commands.entity(entity).insert(ColliderDisabled);
        } else if !open && disabled {
            commands.entity(entity).remove::<ColliderDisabled>();
        }
    }
}

fn track_local(client: &mut Client, player: &PlayerRuntimeSnapshot) {
    let Some(motion) = &mut client.local_motion else {
        return;
    };
    if player.applied_command.move_axis != Vec2::ZERO && motion.sequence.is_none() {
        motion.sequence = Some(client.sequence);
        client
            .samples
            .push(Measurement::motion("first_fixed_step", motion));
    }
    if motion.sequence.is_none() {
        return;
    }
    let displacement = player.player_position - motion.anchor;
    if !motion.displaced && displacement.xz().length_squared() >= 0.0005_f32.powi(2) {
        motion.displaced = true;
        client
            .samples
            .push(Measurement::motion("first_horizontal_displacement", motion));
    }
    if !motion.projected && displacement.length_squared() >= 0.015_f32.powi(2) {
        motion.projected = true;
        client
            .samples
            .push(Measurement::motion("local_projection", motion));
    }
}

fn project_remote(
    mut client: ResMut<Client>,
    time: Res<Time>,
    mut remote: Query<(
        &mut RemotePlayer,
        &mut Transform,
        &mut Visibility,
        Option<&mut avatars::Motion>,
    )>,
    mut objects: Query<(&SharedObject, &mut Visibility), Without<RemotePlayer>>,
) {
    let client = &mut *client;
    let Some(snapshot) = client.snapshot.as_ref() else {
        for (_, _, mut visible, motion) in &mut remote {
            *visible = Visibility::Hidden;
            if let Some(mut motion) = motion {
                *motion = avatars::Motion::default();
            }
        }
        return;
    };
    for (object, mut visibility) in &mut objects {
        *visibility = if snapshot.taken.contains(&object.0) {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
    let weight = (time.delta_secs() * 30.0).clamp(0.0, 1.0);
    for (mut observation, mut transform, mut visible, motion) in &mut remote {
        let player = snapshot.players[observation.seat];
        if !player.online {
            *visible = Visibility::Hidden;
            if let Some(mut motion) = motion {
                *motion = avatars::Motion::default();
            }
            continue;
        }
        let position = Vec3::from_array(player.position);
        let entering_view = *visible == Visibility::Hidden;
        if *visible == Visibility::Hidden {
            transform.translation = position;
            observation.motion_started_us = player.motion_started_us;
            observation.anchor = position;
            observation.measured = true;
        }
        if player.motion_started_us != observation.motion_started_us
            && player.motion_started_us != 0
        {
            observation.motion_started_us = player.motion_started_us;
            observation.anchor = transform.translation;
            observation.measured = false;
        }
        *visible = Visibility::Visible;
        let previous = transform.translation;
        let distance_squared = previous.distance_squared(position);
        if distance_squared > 4.0 {
            // A canonical return is a teleport: converge at once instead of
            // traversing the world before the confirmation reached the client.
            transform.translation = position;
            observation.anchor = position;
            observation.measured = true;
            if let Some(mut motion) = motion {
                *motion = avatars::Motion::default();
            }
        } else {
            transform.translation = previous.lerp(position, weight);
            if let Some(mut motion) = motion {
                motion.update(transform.translation - previous, time.delta_secs());
            }
        }
        let heading = Quat::from_rotation_y(player.heading);
        transform.rotation = if entering_view || distance_squared > 4.0 {
            heading
        } else {
            transform.rotation.slerp(heading, weight)
        };
        if !observation.measured
            && transform.translation.distance_squared(observation.anchor) >= 0.015_f32.powi(2)
        {
            if client.config.replay.is_some() {
                let projection_unix_us = wall_us();
                if projection_unix_us != 0 {
                    if client.remote_projections.len() == MAX_REMOTE_PROJECTIONS {
                        client.remote_projections_truncated = true;
                    } else {
                        let projection = RemoteProjection {
                            source_seat: observation.seat,
                            tick: snapshot.tick,
                            motion_started_unix_us: observation.motion_started_us,
                            projection_unix_us,
                        };
                        if let Some(elapsed) = projection.elapsed_on_shared_clock_us() {
                            client.samples.push(Measurement {
                                kind: "remote_projection",
                                milliseconds: f64::from(elapsed) / 1_000.0,
                                replay_step: None,
                            });
                        }
                        client.remote_projections.push(projection);
                    }
                }
            }
            observation.measured = true;
        }
    }
}

fn show_status(client: Res<Client>, mut label: Query<&mut Text, With<Status>>) {
    let Ok(mut label) = label.single_mut() else {
        return;
    };
    let Some(snapshot) = &client.snapshot else {
        let mut value = format!("Multijoueur · Hors connexion\n{}", client.status);
        if matches!(client.session_end, Some(SessionEnd::Closed)) {
            value.push_str("\nFermez la fenêtre pour revenir au lanceur.");
        } else if client.session_end.is_none() {
            value.push_str("\nR Réessayer");
        }
        if label.0 != value {
            label.0 = value;
        }
        return;
    };
    let online = snapshot
        .players
        .iter()
        .filter(|player| player.online)
        .count();
    let inventory = snapshot.players[client.config.seat].inventory;
    let mut value = if client.destination.is_some() {
        let players = if online > 1 { "joueurs" } else { "joueur" };
        format!("{online} {players} dans la zone · Inventaire {inventory}")
    } else {
        format!(
            "Multijoueur · Connecté · {online}/{} · Inventaire {inventory}",
            client.config.player_count
        )
    };
    if let Some(progression) = client.progression
        && (progression.experience > 0 || progression.rank > 1)
    {
        let _ = write!(
            value,
            " · Expérience {} · Rang {}",
            progression.experience, progression.rank
        );
    }
    if let Some(combat) = &client.combat {
        if client.enemy_count > 0 {
            let _ = write!(value, " · Endurance {}", combat.stamina[client.config.seat]);
        }
        if let Some(vitality) = combat.vitality.get(client.config.seat) {
            let _ = write!(value, " · Vitalité {vitality}/{}", client.own_max_vitality);
        }
        if let Some(target) = combat.targets.get(client.config.seat).copied().flatten()
            && let Some(npc) = client
                .npcs
                .iter()
                .find(|npc| npc.id == target && npc.enemy_index.is_some())
        {
            let _ = write!(value, "\nMenace : {} vous vise", npc.name);
        }
        if client.enemy_count > 0
            && let Some((enemy, vitality)) = client.nearest_enemy()
        {
            let _ = write!(
                value,
                "\n{} · Vitalité {vitality}/{}",
                enemy.name, enemy.max_vitality
            );
        }
    }
    let _ = write!(value, "\n{} · E Ramasser", client.status);
    if let Some((door, open)) = client.nearest_door() {
        let _ = write!(
            value,
            "\nO {} {}",
            if open { "Fermer" } else { "Ouvrir" },
            door.name
        );
    }
    if client.nearest_passage().is_some() {
        value.push_str(" · P Franchir");
    }
    if client.enemy_count > 0 {
        value.push_str(" · F Attaquer");
    }
    if let Some(npc) = client.nearest_speaker() {
        let _ = write!(value, "\nT Parler à {}", npc.name);
    }
    if client.story.quest_count() > 0 {
        value.push_str(" · J Journal");
    }
    value.push_str(" · K Coopération · R Reconnecter");
    if let Some(notice) = client.party.exchange_notice() {
        let _ = write!(value, "\n{notice}");
    }
    if label.0 != value {
        label.0 = value;
    }
}

fn write_report(client: &mut Client) -> std::io::Result<()> {
    sample_replay_network(client, true);
    // A report boundary closes the current episode so a correction still in
    // progress is not silently dropped from the evidence.
    close_correction_episode(client);
    let replay = client.config.replay.as_ref().expect("checked replay");
    let presentations = client
        .presentation_times
        .as_ref()
        .map(timing::PresentationTimes::take);
    let samples: Vec<_> = client
        .samples
        .iter()
        .chain(presentations.iter().flatten())
        .collect();
    let mut stream = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&replay.report)?;
    let mut report = serde_json::json!({
        "schema": "forge.cooperative-client-replay.v1",
        "pid": std::process::id(),
        "seat": client.config.seat,
        "identity": client.identity,
        "wire_version": client.identity.on_wire(client.config.player_count).version,
        "joins": client.joined,
        "events": client.events,
        "samples": samples,
        "motion_confirmations": client.motion_confirmations,
        "remote_projections": client.remote_projections,
        "remote_projections_truncated": client.remote_projections_truncated,
        "network_samples": client.network_samples,
        "network_samples_truncated": client.network_samples_truncated,
        "replay_elapsed_ms": client.replay_started.map(|started| started.elapsed().as_secs_f64() * 1_000.0),
        "local_corrections": client.corrections,
    });
    if let Some(trace) = &client.visual_contacts {
        report["visual_contacts"] = trace.take();
    }
    serde_json::to_writer_pretty(&mut stream, &report)?;
    stream.write_all(b"\n")
}

#[cfg(test)]
mod tests {
    use super::{
        AuthorityDecision, AuthorityPose, CorrectionAttribution, CorrectionEpisode,
        CorrectionTarget, LOCAL_CORRECTION_START_M, LOCAL_DIVERGENCE_THRESHOLD_M,
        LOCAL_RECONCILE_EPSILON_M, LocalCorrection, LocalCorrections, LocalRelocation,
        MAX_SENT_POSES, PendingReconciliation, Reconciliation, RemoteProjection, SentPose,
        SentPoses, SettleOutcome, authority_decision, correction_attribution, correction_target,
        implausible_authority_jump, reanchor_reconciliation, reconciliation_step,
    };
    use bevy::prelude::Vec3;

    #[test]
    fn fallback_only_yields_to_a_governed_model_for_the_same_area_and_door() {
        use forge_core::{AreaId, AssetId, ContentHash, EntityId};
        use forge_project::module_gameplay_visuals::{GameplayVisualBinding, VisualAssetPin};
        let area = AreaId::deterministic("art13/area");
        let door = EntityId::deterministic("art13/door");
        let binding = GameplayVisualBinding {
            contact_anchor: None,
            area_id: area,
            entity_id: door,
            asset: VisualAssetPin {
                asset_id: AssetId::deterministic("art13/asset"),
                sha256: ContentHash::from_bytes([7; 32]),
            },
            local_transform: forge_core::Transform::IDENTITY,
            animation: None,
        };
        assert!(super::has_governed_door(
            std::slice::from_ref(&binding),
            area,
            door
        ));
        assert!(!super::has_governed_door(
            std::slice::from_ref(&binding),
            AreaId::deterministic("other"),
            door
        ));
        assert!(!super::has_governed_door(
            std::slice::from_ref(&binding),
            area,
            EntityId::deterministic("other")
        ));
        assert!(!super::has_governed_door(&[], area, door));
    }

    #[test]
    fn remote_projection_with_ahead_source_clock_does_not_report_zero_latency() {
        let mut projection = RemoteProjection {
            source_seat: 1,
            tick: 124,
            motion_started_unix_us: 2_000_000,
            projection_unix_us: 1_990_000,
        };
        assert_eq!(projection.elapsed_on_shared_clock_us(), None);
        projection.projection_unix_us = 2_039_203;
        assert_eq!(projection.elapsed_on_shared_clock_us(), Some(39_203));
        projection.projection_unix_us = 4_000_000;
        assert_eq!(projection.elapsed_on_shared_clock_us(), None);
    }

    fn sent(sequence: u64, position: Vec3) -> SentPose {
        SentPose {
            sequence,
            fixed_tick: sequence,
            position,
            corrections: Vec3::ZERO,
        }
    }

    #[test]
    fn repeated_authority_sequence_is_not_a_divergence() {
        // The server may keep simulating the last received input for several
        // ticks; a large pose delta on a repeated sequence is not actionable.
        assert_eq!(
            authority_decision(
                12,
                Some(12),
                Vec3::new(10.0, 0.0, 0.0),
                Vec3::ZERO,
                Some(sent(12, Vec3::ZERO)),
                Vec3::ZERO,
            ),
            AuthorityDecision::Repeated
        );
    }

    #[test]
    fn stale_authority_is_ignored() {
        assert_eq!(
            authority_decision(
                11,
                Some(12),
                Vec3::new(4.0, 0.0, 0.0),
                Vec3::ZERO,
                Some(sent(11, Vec3::ZERO)),
                Vec3::ZERO,
            ),
            AuthorityDecision::Stale
        );
    }

    #[test]
    fn input_lead_is_excluded_from_the_trajectory_error() {
        // This reproduces the 0.75-0.79 m raw gap: the local pose leads the
        // authority by the network delay, but the sent pose matches it.
        let authoritative = Vec3::new(0.78, 0.0, 0.0);
        let decision = authority_decision(
            13,
            Some(12),
            authoritative,
            Vec3::new(1.53, 0.0, 0.0),
            Some(sent(13, Vec3::new(0.75, 0.0, 0.0))),
            Vec3::ZERO,
        );
        let AuthorityDecision::WithinDeadband { residual_m } = decision else {
            panic!("input lead must not request a correction: {decision:?}");
        };
        assert!((residual_m - 0.03).abs() < 1e-6);
    }

    #[test]
    fn real_trajectory_error_is_corrected_gradually() {
        let decision = authority_decision(
            13,
            Some(12),
            Vec3::new(0.78, 0.0, 0.0),
            Vec3::new(1.53, 0.0, 0.0),
            Some(sent(13, Vec3::ZERO)),
            Vec3::ZERO,
        );
        let AuthorityDecision::Progressive { residual_m } = decision else {
            panic!("a real error must be progressive: {decision:?}");
        };
        assert!((residual_m - 0.78).abs() < 1e-6);
    }

    #[test]
    fn large_trajectory_error_resyncs_at_once() {
        assert_eq!(
            authority_decision(
                13,
                Some(12),
                Vec3::new(5.0, 0.0, 0.0),
                Vec3::ZERO,
                Some(sent(13, Vec3::ZERO)),
                Vec3::ZERO,
            ),
            AuthorityDecision::Resync {
                residual_m: Some(5.0)
            }
        );
    }

    #[test]
    fn delayed_ack_already_compensated_is_not_a_resync() {
        // The ACK is 4.5 m away from its sent pose, but 4.3 m were already
        // resolved after that pose was sent. The remaining 0.2 m is inside the
        // deadband, so it must not re-snap the body nor request a new target.
        let decision = authority_decision(
            30,
            Some(29),
            Vec3::X * 4.5,
            Vec3::ZERO,
            Some(sent(30, Vec3::ZERO)),
            Vec3::X * 4.3,
        );
        let AuthorityDecision::Compensated { residual_m } = decision else {
            panic!("a compensated delayed ack must not resync: {decision:?}");
        };
        assert!((residual_m - 0.2).abs() < 1e-6);
    }

    #[test]
    fn rebasing_happens_before_the_divergence_threshold() {
        // 0.6 m against the sent pose would be progressive alone, but 0.55 m
        // were already resolved: only 0.05 m remains and no target is needed.
        let decision = authority_decision(
            30,
            Some(29),
            Vec3::X * 0.6,
            Vec3::ZERO,
            Some(sent(30, Vec3::ZERO)),
            Vec3::X * 0.55,
        );
        let AuthorityDecision::Compensated { residual_m } = decision else {
            panic!("a residual explained by compensation must not request a target: {decision:?}");
        };
        assert!((residual_m - 0.05).abs() < 1e-5);
    }

    #[test]
    fn a_real_remaining_error_is_still_progressive_after_rebasing() {
        // Compensation does not hide a genuine 0.3 m remainder.
        let decision = authority_decision(
            30,
            Some(29),
            Vec3::X * 1.0,
            Vec3::ZERO,
            Some(sent(30, Vec3::ZERO)),
            Vec3::X * 0.7,
        );
        let AuthorityDecision::Progressive { residual_m } = decision else {
            panic!("a real remainder must stay progressive: {decision:?}");
        };
        assert!((residual_m - 0.3).abs() < 1e-6);
    }

    #[test]
    fn correction_starts_before_the_accepted_error_budget() {
        for error in [0.12_f32, 0.14, 0.16, 0.18, 0.20, 0.25, 0.26] {
            let decision = authority_decision(
                13,
                Some(12),
                Vec3::X * error,
                Vec3::ZERO,
                Some(sent(13, Vec3::ZERO)),
                Vec3::ZERO,
            );
            if error > LOCAL_CORRECTION_START_M {
                assert!(matches!(decision, AuthorityDecision::Progressive { .. }));
            } else {
                assert!(matches!(decision, AuthorityDecision::WithinDeadband { .. }));
            }
        }
        assert_eq!(LOCAL_DIVERGENCE_THRESHOLD_M.to_bits(), 0.25_f32.to_bits());
    }

    #[test]
    fn active_episode_survives_the_entry_threshold_until_settled() {
        let mut reconciliation = Reconciliation::default();
        let pose = Some(sent(13, Vec3::ZERO));
        // A small residual alone must not open an episode.
        assert!(!reconciliation.refresh_active_target(Vec3::X * 0.10, pose, 1, 13));
        assert!(reconciliation.episode.is_none());
        reconciliation.set_target(Vec3::X * 0.18, 1, 13);
        reconciliation.pending = Some(PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        });
        reconciliation.settle(Vec3::X * 0.08, Vec3::ZERO);
        assert!(!reconciliation.refresh_active_target(Vec3::X * 0.18, pose, 2, 14));
        assert!((reconciliation.remaining.x - 0.10).abs() < 1e-6);
        assert!((reconciliation.episode.expect("active episode").applied_m - 0.08).abs() < 1e-6);
        // A fresh authority may reverse the target without splitting the episode.
        assert!(!reconciliation.refresh_active_target(-Vec3::X * 0.04, pose, 3, 15));
        assert!(reconciliation.remaining.x < 0.0);
        assert!((reconciliation.episode.expect("active episode").applied_m - 0.08).abs() < 1e-6);
        assert!(reconciliation.refresh_active_target(Vec3::X * 0.08, pose, 4, 16));
    }

    #[test]
    fn missing_history_does_not_invent_a_correction() {
        assert_eq!(
            authority_decision(
                13,
                Some(12),
                Vec3::new(0.78, 0.0, 0.0),
                Vec3::new(0.79, 0.0, 0.0),
                None,
                Vec3::ZERO,
            ),
            AuthorityDecision::HistoryMissing
        );
        // A huge raw gap remains a safety resync even without history.
        assert_eq!(
            authority_decision(
                13,
                Some(12),
                Vec3::new(5.0, 0.0, 0.0),
                Vec3::ZERO,
                None,
                Vec3::ZERO,
            ),
            AuthorityDecision::Resync { residual_m: None }
        );
    }

    #[test]
    fn sent_poses_are_bounded_and_looked_up_by_sequence() {
        let mut poses = SentPoses::default();
        for sequence in 1..=MAX_SENT_POSES as u64 + 1 {
            poses.record(
                sequence,
                sequence,
                Vec3::new(f32::from(u16::try_from(sequence).unwrap()), 0.0, 0.0),
                Vec3::ZERO,
            );
        }
        assert!(poses.pose(1).is_none());
        assert!(poses.pose(2).is_some());
        let latest = poses.pose(MAX_SENT_POSES as u64 + 1).expect("latest pose");
        assert_eq!(latest.fixed_tick, MAX_SENT_POSES as u64 + 1);
        poses.record(
            MAX_SENT_POSES as u64 + 2,
            MAX_SENT_POSES as u64 + 2,
            Vec3::ZERO,
            Vec3::ZERO,
        );
        assert!(poses.pose(2).is_none());
        assert!(poses.pose(3).is_some());
    }

    #[test]
    fn reconciliation_steps_are_capped_and_depleted() {
        let mut remaining = Vec3::new(1.0, 0.0, 0.0);
        let mut total = 0.0;
        for _ in 0..20 {
            let Some(step) = reconciliation_step(remaining) else {
                break;
            };
            assert!(step.length() <= 0.08 + 1e-6);
            assert_eq!(step.y.to_bits(), 0.0_f32.to_bits());
            total += step.length();
            remaining -= step;
        }
        assert!((total - 1.0).abs() < 0.021);
        assert!(remaining.length() <= LOCAL_RECONCILE_EPSILON_M);
    }

    #[test]
    fn reconciliation_ignores_vertical_only_error() {
        assert_eq!(reconciliation_step(Vec3::new(0.0, 3.0, 0.0)), None);
    }

    #[test]
    fn delayed_acks_rebase_on_the_correction_already_resolved() {
        // First ack: 0.4 m trajectory error against a pose sent before any
        // correction was resolved.
        let first = sent(20, Vec3::ZERO);
        let CorrectionTarget::Progressive(target) =
            correction_target(Vec3::X * 0.4, first, Vec3::ZERO)
        else {
            panic!("a 0.4 m error must be progressive");
        };
        assert!((target.length() - 0.4).abs() < 1e-6);

        let mut reconciliation = Reconciliation::default();
        reconciliation.set_target(target, 10, 20);
        reconciliation.pending = Some(PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        });
        assert_eq!(
            reconciliation.settle(Vec3::X * 0.08, Vec3::ZERO),
            SettleOutcome::Progress
        );
        assert!((reconciliation.remaining.length() - 0.32).abs() < 1e-6);

        // Second delayed ack: same 0.4 m error, but its sent pose also predates
        // the 0.08 m already resolved. The remainder is 0.32 m, not another
        // 0.4 m, so the correction cannot oscillate by double-counting.
        let second = sent(21, Vec3::ZERO);
        let CorrectionTarget::Progressive(target) =
            correction_target(Vec3::X * 0.4, second, reconciliation.applied)
        else {
            panic!("a 0.4 m error must remain progressive");
        };
        assert!((target.length() - 0.32).abs() < 1e-6);
    }

    #[test]
    fn blocked_wall_keeps_the_correction_pending() {
        let mut reconciliation = Reconciliation {
            remaining: Vec3::X * 0.08,
            episode: Some(CorrectionEpisode {
                zone_tick: 4,
                applied_input: 9,
                applied_m: 0.0,
            }),
            ..Default::default()
        };
        reconciliation.pending = Some(PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        });
        // Rapier reports no translation beyond the input-only desired move:
        // the wall blocked the correction, so nothing is applied or consumed.
        assert_eq!(
            reconciliation.settle(Vec3::ZERO, Vec3::ZERO),
            SettleOutcome::Progress
        );
        assert_eq!(reconciliation.remaining, Vec3::X * 0.08);
        assert_eq!(reconciliation.applied, Vec3::ZERO);
        let episode = reconciliation.episode.expect("episode stays open");
        assert_eq!(episode.applied_m.to_bits(), 0.0_f32.to_bits());
    }

    #[test]
    fn opposite_input_with_zero_effective_credits_no_correction() {
        let pending = PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        };
        // The input runs exactly opposite to the step and the controller
        // resolved no translation at all. `effective - desired` would be +X,
        // but the correction was not applied: this is ambiguous, not credit.
        assert_eq!(
            correction_attribution(pending, Vec3::ZERO, Vec3::X * -0.08),
            CorrectionAttribution::Ambiguous
        );
        let mut reconciliation = Reconciliation {
            remaining: Vec3::X * 0.08,
            episode: Some(CorrectionEpisode {
                zone_tick: 6,
                applied_input: 11,
                applied_m: 0.0,
            }),
            ..Default::default()
        };
        reconciliation.pending = Some(pending);
        assert_eq!(
            reconciliation.settle(Vec3::ZERO, Vec3::X * -0.08),
            SettleOutcome::Suspended
        );
        assert_eq!(reconciliation.applied, Vec3::ZERO);
        assert_eq!(reconciliation.remaining, Vec3::ZERO);
        let episode = reconciliation
            .finish_target()
            .expect("the caller closes the suspended episode");
        assert_eq!(episode.applied_m.to_bits(), 0.0_f32.to_bits());
    }

    #[test]
    fn suspended_attribution_reanchors_ledger_and_history_together() {
        // These poses were captured while the ledger already credited 0.16 m.
        let mut sent_poses = SentPoses::default();
        let mut reconciliation = Reconciliation {
            applied: Vec3::X * 0.16,
            episode: Some(CorrectionEpisode {
                zone_tick: 21,
                applied_input: 40,
                applied_m: 0.16,
            }),
            ..Default::default()
        };
        reconciliation.set_target(Vec3::X * 0.3, 21, 40);
        sent_poses.record(40, 40, Vec3::ZERO, reconciliation.applied);
        sent_poses.record(41, 41, Vec3::X * 0.04, reconciliation.applied);

        reconciliation.pending = Some(PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        });
        assert_eq!(
            reconciliation.settle(Vec3::ZERO, Vec3::X * -0.08),
            SettleOutcome::Suspended
        );
        // The episode that did resolve is closed and kept whole before the
        // re-anchor, so the qualified total is neither split nor dropped.
        let episode = reconciliation.finish_target().expect("suspended episode");
        assert!((episode.applied_m - 0.16).abs() < 1e-6);

        reanchor_reconciliation(&mut sent_poses, &mut reconciliation);
        assert_eq!(reconciliation.applied, Vec3::ZERO);
        assert!(reconciliation.episode.is_none());
        assert_eq!(reconciliation.remaining, Vec3::ZERO);
        assert!(sent_poses.pose(40).is_none());
        assert!(sent_poses.pose(41).is_none());
        // An ack that was already in flight now has no history: it is recorded
        // as missing and never used to invent a target or a relocation.
        assert_eq!(
            authority_decision(
                42,
                Some(41),
                Vec3::X * 0.05,
                Vec3::X * 0.02,
                sent_poses.pose(42),
                reconciliation.applied,
            ),
            AuthorityDecision::HistoryMissing
        );
        // The next captured pose rebases from the cleared ledger instead of
        // carrying the offset of the suspended one.
        sent_poses.record(42, 42, Vec3::X * 0.06, reconciliation.applied);
        assert_eq!(
            sent_poses.pose(42).expect("fresh pose").corrections,
            Vec3::ZERO
        );
        // A later target opens its own episode from zero: the 0.16 m already
        // recorded above is never carried into, or counted twice by, a new one.
        reconciliation.set_target(Vec3::X * 0.1, 43, 44);
        assert_eq!(
            reconciliation
                .episode
                .expect("new episode")
                .applied_m
                .to_bits(),
            0.0_f32.to_bits()
        );
    }

    #[test]
    fn sliding_along_a_wall_does_not_credit_the_blocked_correction() {
        let pending = PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        };
        // The input slides along -Z while the correction pushes +X into the
        // wall. The resolved output only contains the slide, which is not a
        // correction contribution.
        assert_eq!(
            correction_attribution(pending, Vec3::Z * -0.08, Vec3::Z * -0.08),
            CorrectionAttribution::Ambiguous
        );
        let mut reconciliation = Reconciliation {
            remaining: Vec3::X * 0.3,
            episode: Some(CorrectionEpisode {
                zone_tick: 7,
                applied_input: 12,
                applied_m: 0.0,
            }),
            ..Default::default()
        };
        reconciliation.pending = Some(pending);
        assert_eq!(
            reconciliation.settle(Vec3::Z * -0.08, Vec3::Z * -0.08),
            SettleOutcome::Suspended
        );
        assert_eq!(reconciliation.remaining, Vec3::ZERO);
        assert_eq!(reconciliation.applied, Vec3::ZERO);
    }

    #[test]
    fn an_unobstructed_step_is_credited_with_its_requested_distance() {
        let pending = PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        };
        let desired = Vec3::Z * -0.05;
        assert_eq!(
            correction_attribution(pending, desired + Vec3::X * 0.08, desired),
            CorrectionAttribution::Applied(0.08)
        );
    }

    #[test]
    fn a_pure_correction_credits_only_the_bounded_projection() {
        let pending = PendingReconciliation {
            direction: Vec3::X,
            requested_m: 0.08,
        };
        assert_eq!(
            correction_attribution(pending, Vec3::X * 0.05, Vec3::ZERO),
            CorrectionAttribution::Applied(0.05)
        );
        // A blocked or sideways step credits nothing and stays pending.
        assert_eq!(
            correction_attribution(pending, Vec3::Z * -0.08, Vec3::ZERO),
            CorrectionAttribution::Blocked
        );
    }

    #[test]
    fn repeated_sequence_movement_within_the_profile_speed_is_normal() {
        let previous = AuthorityPose {
            position: Vec3::ZERO,
            tick: 100,
        };
        let next = AuthorityPose {
            position: Vec3::X * 0.12,
            tick: 102,
        };
        assert!(!implausible_authority_jump(previous, next, 8.0, 1.0 / 60.0));
    }

    #[test]
    fn pause_or_packet_loss_is_not_an_authority_return() {
        let previous = AuthorityPose {
            position: Vec3::ZERO,
            tick: 100,
        };
        // A long pause leaves the pose unchanged.
        assert!(!implausible_authority_jump(
            previous,
            AuthorityPose {
                position: Vec3::ZERO,
                tick: 900,
            },
            8.0,
            1.0 / 60.0
        ));
        // A long loss gap may legitimately travel at the profile speed.
        assert!(!implausible_authority_jump(
            previous,
            AuthorityPose {
                position: Vec3::X * 10.0,
                tick: 300,
            },
            8.0,
            1.0 / 60.0
        ));
    }

    #[test]
    fn an_improbable_jump_on_a_repeated_sequence_is_an_authority_return() {
        let previous = AuthorityPose {
            position: Vec3::ZERO,
            tick: 100,
        };
        assert!(implausible_authority_jump(
            previous,
            AuthorityPose {
                position: Vec3::X * 3.0,
                tick: 101,
            },
            8.0,
            1.0 / 60.0
        ));
        // Vertical travel alone is left to the floor solver; a jump is not a
        // horizontal authoritative return.
        assert!(!implausible_authority_jump(
            previous,
            AuthorityPose {
                position: Vec3::Y * 3.0,
                tick: 101,
            },
            8.0,
            1.0 / 60.0
        ));
    }

    #[test]
    fn authority_return_guard_checks_fresh_and_repeated_acks() {
        let previous = AuthorityPose {
            position: Vec3::ZERO,
            tick: 100,
        };
        let next = AuthorityPose {
            position: Vec3::X * 0.6,
            tick: 101,
        };
        let classify = |decision, pose| {
            super::classify_authority_return(decision, Some(previous), pose, 8.0, 1.0 / 60.0)
        };
        for decision in [
            AuthorityDecision::Repeated,
            AuthorityDecision::Progressive { residual_m: 0.6 },
        ] {
            assert_eq!(classify(decision, next), AuthorityDecision::AuthorityReturn);
        }
        assert_eq!(
            classify(AuthorityDecision::Stale, next),
            AuthorityDecision::Stale
        );
        for tick in [99, 100, 200] {
            // Non-increasing ticks and a plausible move over a long gap.
            assert_eq!(
                classify(AuthorityDecision::Repeated, AuthorityPose { tick, ..next }),
                AuthorityDecision::Repeated
            );
        }
        let compensated = AuthorityDecision::Compensated { residual_m: 0.1 };
        assert_eq!(
            classify(
                compensated,
                AuthorityPose {
                    position: Vec3::X * 0.1,
                    ..next
                }
            ),
            compensated
        );
        let resync = AuthorityDecision::Resync {
            residual_m: Some(5.0),
        };
        assert_eq!(
            classify(
                resync,
                AuthorityPose {
                    position: Vec3::ZERO,
                    ..next
                }
            ),
            resync
        );
    }

    #[test]
    fn zero_displacement_join_is_not_a_gameplay_correction() {
        let mut corrections = LocalCorrections::default();
        corrections.push_relocation(LocalRelocation {
            replay_elapsed_ms: 0.0,
            zone_tick: 1,
            applied_input: 1,
            displacement_m: 0.0,
            reason: "join",
        });
        assert!(corrections.applied.is_empty());
        assert_eq!(corrections.relocations.len(), 1);
        assert_eq!(
            corrections.relocations[0].displacement_m.to_bits(),
            0.0_f32.to_bits()
        );
    }

    #[test]
    fn vertical_only_authority_discards_stale_horizontal_remaining() {
        let target = correction_target(Vec3::Y * 0.8, sent(22, Vec3::ZERO), Vec3::ZERO);
        assert_eq!(target, CorrectionTarget::VerticalOnly);

        let mut reconciliation = Reconciliation {
            remaining: Vec3::X * 0.3,
            ..Default::default()
        };
        let _ = reconciliation.finish_target();
        assert_eq!(reconciliation.remaining, Vec3::ZERO);
    }

    #[test]
    fn completed_episode_reports_the_resolved_distance_once() {
        let mut reconciliation = Reconciliation {
            remaining: Vec3::X * 0.4,
            ..Default::default()
        };
        reconciliation.set_target(Vec3::X * 0.4, 12, 24);
        for _ in 0..5 {
            reconciliation.pending = Some(PendingReconciliation {
                direction: Vec3::X,
                requested_m: 0.08,
            });
            reconciliation.settle(Vec3::X * 0.08, Vec3::ZERO);
        }
        let episode = reconciliation.finish_target().expect("completed episode");
        assert!((episode.applied_m - 0.4).abs() < 1e-6);
        let mut corrections = LocalCorrections::default();
        corrections.push_applied(LocalCorrection {
            replay_elapsed_ms: 10.0,
            zone_tick: episode.zone_tick,
            applied_input: episode.applied_input,
            displacement_m: episode.applied_m,
            reason: "progressive",
        });
        assert_eq!(corrections.applied.len(), 1);
        assert!((corrections.applied[0].displacement_m - 0.4).abs() < 1e-6);
    }
}
