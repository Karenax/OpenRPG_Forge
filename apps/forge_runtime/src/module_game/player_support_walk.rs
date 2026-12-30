//! Qualification-only scripted walk across a supported deck.
//!
//! This probe drives the ordinary [`PlayerControlCommand`] path and reads the
//! real `KCC` contacts; it never teleports the player or edits the pose. It
//! waits for the exact target placement to be registered, faces the fixed
//! start-to-end axis, walks forward, and feeds one observation per fixed tick
//! to [`WalkSupportAccumulator`](super::player_support_oracle::WalkSupportAccumulator).
//!
//! After the traversal (or its failure) the command stays neutral and the probe
//! waits for [`State`](super::graphics::State) to become ready. A graphics
//! timeout or error can only produce a failure report, never a pass.
#![cfg(feature = "qualification")]
#![allow(
    clippy::struct_excessive_bools,
    reason = "Qualification state exposes independent graphics/probe witnesses"
)]
#![allow(
    clippy::too_many_arguments,
    reason = "One ordered qualification driver over the shared controller"
)]
#![allow(
    clippy::too_many_lines,
    reason = "Qualification phase machine kept visible in one ordered match"
)]

use super::manual::ModuleSourceGraph;
use super::player_support_oracle::{
    WalkSupportAccumulator, WalkSupportPlan, WalkSupportRoute, WalkSupportSummary,
};
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::prelude::*;
use forge_core::EntityId;
use forge_engine::{
    ManualPlacementCollision, ManualPlacementCollisionExpected, ManualPlacementCollisionStatus,
    ManualPlacementProjection, PendingPlayerControlCommand, PlayerControlCommand,
    PlayerControllerSet, PlayerRuntimeSnapshot, amphibious_player::AmphibiousPlayerState,
    player_controller::PlayerRuntimeProfile, source_collider_projection::SourceColliderIdentity,
};
use serde::Serialize;
use std::{
    f32::consts::PI,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

/// Identifier of the emitted walk-support report.
const REPORT_SCHEMA: &str = "forge.module-game.walk-support-report";
/// Version with world-space endpoints for the longest ungrounded streak.
const REPORT_VERSION: u32 = 2;
/// Hard budget covering target wait, turn, walk and settle.
const TOTAL_TICKS: u32 = 4_800;
/// Fixed-tick budget for a no-teleport walk from the authored spawn to the plan start.
const APPROACH_TICKS: u32 = 480;
/// Maximum horizontal distance accepted for that bounded approach.
const MAX_APPROACH_DISTANCE_M: f32 = 8.0;
/// Maximum fixed ticks allowed to settle after reaching the plan start.
const APPROACH_SETTLE_TICKS: u32 = 60;
/// Maximum number of fixed ticks spent facing the route axis.
const TURN_TICKS: u32 = 240;
/// Maximum number of fixed ticks spent walking to the far bank.
const WALK_TICKS: u32 = 1_800;
/// Consecutive grounded, stationary ticks required after stopping.
const SETTLE_TICKS: u32 = 8;
/// Maximum number of fixed ticks waiting for the graphics gate.
const GRAPHICS_READY_TICKS: u32 = 1_200;
/// Bound the externally supplied plan before reading or decoding it.
const MAX_PLAN_BYTES: u64 = 64 * 1024;
/// Maximum horizontal distance to the plan start at the initial pose.
const START_TOLERANCE_M: f32 = 0.75;
/// Minimum measured distance before the first deck edge when arming the walk.
const MIN_INITIAL_DECK_CLEARANCE_M: f32 = 0.5;
/// Horizontal distance to the far bank that ends the walk.
const ARRIVAL_RADIUS_M: f32 = 0.12;
/// Maximum player movement that still counts as stationary during settle.
const STATIONARY_TOLERANCE_M: f32 = 0.001;
/// Maximum remaining yaw error before walking.
const AIM_TOLERANCE_RADIANS: f32 = 0.02;
/// Fallback look sensitivity (88 degrees per unit) when the profile is unavailable.
const FALLBACK_SENSITIVITY_RADIANS: f32 = 88.0 * std::f32::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    WaitTarget,
    ApproachTurn,
    ApproachWalk,
    ApproachSettle,
    Turn,
    Walk,
    Settle,
    GraphicsWait,
    Done,
}

impl Phase {
    const fn label(self) -> &'static str {
        match self {
            Self::WaitTarget => "wait_target",
            Self::ApproachTurn => "approach_turn",
            Self::ApproachWalk => "approach_walk",
            Self::ApproachSettle => "approach_settle",
            Self::Turn => "turn",
            Self::Walk => "walk",
            Self::Settle => "settle",
            Self::GraphicsWait => "graphics_wait",
            Self::Done => "done",
        }
    }

    const fn is_traversal(self) -> bool {
        matches!(
            self,
            Self::WaitTarget
                | Self::ApproachTurn
                | Self::ApproachWalk
                | Self::ApproachSettle
                | Self::Turn
                | Self::Walk
                | Self::Settle
        )
    }

    const fn collects_support(self) -> bool {
        matches!(self, Self::Walk)
    }
}

/// State machine of one qualification walk; owns the pure oracle accumulator.
#[derive(Debug, Resource)]
struct WalkRun {
    report: PathBuf,
    accumulator: WalkSupportAccumulator,
    phase: Phase,
    last_traversal_phase: &'static str,
    phase_ticks: u32,
    total_ticks: u32,
    graphics_ticks: u32,
    graphics_ready: bool,
    graphics_error: Option<String>,
    graphics_timed_out: bool,
    failures: Vec<String>,
    initial_position: Option<Vec3>,
    start_position: Option<Vec3>,
    approach_ticks: u32,
    approach_targets: Vec<Vec3>,
    approach_target_index: usize,
    arrived: bool,
    settled_ticks: u32,
    settle_position: Option<Vec3>,
    finished: bool,
}

/// Fresh placement admission state consumed by the fixed-tick driver.
#[derive(Debug, Default, Resource)]
struct TargetReadiness {
    ready: bool,
    failure: Option<String>,
}

impl WalkRun {
    fn new(route: WalkSupportRoute, report: PathBuf) -> Self {
        let mut approach_targets = route
            .plan()
            .approach_waypoint_m
            .map(Vec3::from_array)
            .into_iter()
            .collect::<Vec<_>>();
        approach_targets.push(Vec3::from_array(route.plan().start_m));
        Self {
            report,
            accumulator: WalkSupportAccumulator::new(route),
            phase: Phase::WaitTarget,
            last_traversal_phase: Phase::WaitTarget.label(),
            phase_ticks: 0,
            total_ticks: 0,
            graphics_ticks: 0,
            graphics_ready: false,
            graphics_error: None,
            graphics_timed_out: false,
            failures: Vec::new(),
            initial_position: None,
            start_position: None,
            approach_ticks: 0,
            approach_targets,
            approach_target_index: 0,
            arrived: false,
            settled_ticks: 0,
            settle_position: None,
            finished: false,
        }
    }

    fn record_failure(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        if !self.failures.contains(&reason) {
            self.failures.push(reason);
        }
    }

    /// Stops traversal, records a reason, and holds a neutral command.
    fn fail_to_graphics(
        &mut self,
        reason: impl Into<String>,
        pending: &mut PendingPlayerControlCommand,
    ) {
        self.record_failure(reason);
        self.begin_graphics_wait(pending);
    }

    fn begin_graphics_wait(&mut self, pending: &mut PendingPlayerControlCommand) {
        if self.phase.is_traversal() {
            self.last_traversal_phase = self.phase.label();
            self.phase = Phase::GraphicsWait;
            self.graphics_ticks = 0;
        }
        let _ = pending.submit(PlayerControlCommand::default());
    }

    fn enter_turn(&mut self) {
        self.phase = Phase::Turn;
        self.last_traversal_phase = Phase::Turn.label();
        self.phase_ticks = 0;
    }

    fn enter_approach_turn(&mut self) {
        self.phase = Phase::ApproachTurn;
        self.last_traversal_phase = Phase::ApproachTurn.label();
        self.phase_ticks = 0;
    }

    fn approach_target(&self) -> Vec3 {
        self.approach_targets[self.approach_target_index]
    }

    fn enter_approach_walk(&mut self, pending: &mut PendingPlayerControlCommand) {
        self.phase = Phase::ApproachWalk;
        self.last_traversal_phase = Phase::ApproachWalk.label();
        self.phase_ticks = 0;
        let _ = pending.submit(PlayerControlCommand {
            move_axis: Vec2::new(0.0, 1.0),
            ..PlayerControlCommand::default()
        });
    }

    fn enter_approach_settle(&mut self, position: Vec3, pending: &mut PendingPlayerControlCommand) {
        self.phase = Phase::ApproachSettle;
        self.last_traversal_phase = Phase::ApproachSettle.label();
        self.phase_ticks = 0;
        self.settled_ticks = 0;
        self.settle_position = Some(position);
        let _ = pending.submit(PlayerControlCommand::default());
    }

    fn enter_walk(&mut self, pending: &mut PendingPlayerControlCommand) {
        self.phase = Phase::Walk;
        self.last_traversal_phase = Phase::Walk.label();
        self.phase_ticks = 0;
        let _ = pending.submit(PlayerControlCommand {
            move_axis: Vec2::new(0.0, 1.0),
            ..PlayerControlCommand::default()
        });
    }

    fn enter_settle(&mut self, position: Vec3, pending: &mut PendingPlayerControlCommand) {
        self.phase = Phase::Settle;
        self.last_traversal_phase = Phase::Settle.label();
        self.phase_ticks = 0;
        self.settled_ticks = 0;
        self.settle_position = Some(position);
        let _ = pending.submit(PlayerControlCommand::default());
    }
}

/// Reads the plan, rejects invalid documents before the scene starts, and
/// installs the fixed-tick walk systems around the shared controller sets.
pub(super) fn install(
    app: &mut App,
    plan_path: PathBuf,
    report_path: PathBuf,
    package_root: &Path,
) -> Result<(), String> {
    forge_delivery::manifest::safe_chain(package_root)?;
    forge_delivery::manifest::safe_chain(&plan_path)?;
    forge_delivery::manifest::safe_chain(&report_path)?;
    let package_root = package_root
        .canonicalize()
        .map_err(|error| format!("resolve admitted package root: {error}"))?;
    let plan_path = plan_path
        .canonicalize()
        .map_err(|error| format!("resolve walk-support plan: {error}"))?;
    let plan_metadata = fs::metadata(&plan_path).map_err(|error| {
        format!(
            "inspect walk-support plan `{}`: {error}",
            plan_path.display()
        )
    })?;
    if !plan_metadata.is_file() || plan_metadata.len() > MAX_PLAN_BYTES {
        return Err(format!(
            "walk-support plan must be a regular file no larger than {MAX_PLAN_BYTES} bytes"
        ));
    }
    if plan_path.starts_with(&package_root) {
        return Err("walk-support plan cannot be inside the admitted package".into());
    }
    let report_name = report_path
        .file_name()
        .ok_or("walk-support report filename is missing")?;
    let report_parent = report_path
        .parent()
        .ok_or("walk-support report parent is missing")?
        .canonicalize()
        .map_err(|error| format!("resolve walk-support report directory: {error}"))?;
    let report_destination = report_parent.join(report_name);
    if report_destination.starts_with(&package_root) {
        return Err("walk-support report cannot be inside the admitted package".into());
    }
    if plan_path == report_destination {
        return Err("walk-support plan and report resolve to the same file".into());
    }
    if report_path.exists() {
        return Err(format!(
            "refusing to overwrite walk-support report `{}`",
            report_path.display()
        ));
    }
    let document = fs::read_to_string(&plan_path)
        .map_err(|error| format!("read walk-support plan `{}`: {error}", plan_path.display()))?;
    let route = WalkSupportPlan::from_json(&document).map_err(|error| {
        format!(
            "invalid walk-support plan `{}`: {error}",
            plan_path.display()
        )
    })?;
    app.insert_resource(WalkRun::new(route, report_path))
        .insert_resource(TargetReadiness::default())
        .add_systems(
            FixedUpdate,
            (
                update_target_readiness.before(drive),
                drive.before(PlayerControllerSet::Drive),
                observe.after(PlayerControllerSet::Observe),
            ),
        );
    Ok(())
}

#[derive(Clone, Copy)]
struct TargetRootSnapshot {
    root: Entity,
    placement_id: EntityId,
    source_physics: bool,
    visible: bool,
    expected: Option<(EntityId, usize)>,
    collision_status: Option<ManualPlacementCollisionStatus>,
}

/// Reads the actual admitted source-physics backend, rather than requiring the
/// ordinary generated-collider status that source companions intentionally do
/// not install. Ordinary module placements retain their existing readiness path.
fn update_target_readiness(world: &mut World) {
    let (target, waiting_for_target) = {
        let run = world.resource::<WalkRun>();
        (
            run.accumulator.route().target_placement_id(),
            !run.finished && run.phase == Phase::WaitTarget,
        )
    };
    if !waiting_for_target {
        *world.resource_mut::<TargetReadiness>() = TargetReadiness::default();
        return;
    }

    let roots = {
        let mut query = world.query_filtered::<(
            Entity,
            &ManualPlacementProjection,
            Option<&ManualPlacementCollisionExpected>,
            Option<&ManualPlacementCollisionStatus>,
            &Visibility,
        ), With<ModuleSourceGraph>>();
        query
            .iter(world)
            .filter(|(_, projection, ..)| projection.0.id == target)
            .map(
                |(root, projection, expected, collision_status, visibility)| TargetRootSnapshot {
                    root,
                    placement_id: projection.0.id,
                    source_physics: projection.0.physics.is_some(),
                    visible: *visibility != Visibility::Hidden,
                    expected: expected
                        .map(|expected| (expected.placement, expected.primitives.len())),
                    collision_status: collision_status.copied(),
                },
            )
            .collect::<Vec<_>>()
    };

    let readiness = match roots.as_slice() {
        [] => TargetReadiness::default(),
        [root] => {
            let source_observation = if root.source_physics {
                forge_engine::source_graph_placement::observe_manual_physics(world, root.root)
            } else {
                Ok(None)
            };
            match evaluate_target_readiness(
                target,
                root.placement_id,
                root.source_physics,
                root.visible,
                root.expected,
                root.collision_status,
                source_observation,
            ) {
                Ok(ready) => TargetReadiness {
                    ready,
                    failure: None,
                },
                Err(reason) => TargetReadiness {
                    ready: false,
                    failure: Some(reason),
                },
            }
        }
        _ => TargetReadiness {
            ready: false,
            failure: Some(format!(
                "multiple source-graph roots claim target placement `{target}`"
            )),
        },
    };
    *world.resource_mut::<TargetReadiness>() = readiness;
}

fn evaluate_target_readiness(
    target: EntityId,
    placement_id: EntityId,
    source_physics: bool,
    visible: bool,
    expected: Option<(EntityId, usize)>,
    collision_status: Option<ManualPlacementCollisionStatus>,
    source_observation: Result<
        Option<forge_engine::source_collider_scene::ColliderBackendObservation>,
        String,
    >,
) -> Result<bool, String> {
    if placement_id != target {
        return Ok(false);
    }
    if let Some(ManualPlacementCollisionStatus::Failed(reason)) = collision_status {
        return Err(format!(
            "target placement `{target}` collision failed: {reason}"
        ));
    }
    if source_physics {
        if expected.is_some() {
            return Err(format!(
                "target source-physics placement `{target}` has an ordinary generated-collider contract"
            ));
        }
        if !visible {
            return Ok(false);
        }
        return match source_observation {
            Err(reason) => Err(format!(
                "target placement `{target}` source physics failed: {reason}"
            )),
            Ok(Some(observation)) if observation.is_ready() && observation.active_solids > 0 => {
                Ok(true)
            }
            Ok(Some(_) | None) => Ok(false),
        };
    }

    if !visible {
        return Ok(false);
    }
    let Some((expected_placement, expected_primitives)) = expected else {
        return Ok(false);
    };
    if expected_placement != target || expected_primitives == 0 {
        return Ok(false);
    }
    Ok(matches!(
        collision_status,
        Some(ManualPlacementCollisionStatus::Registered { primitives }) if primitives > 0
    ))
}

/// Maps a source-collider contact through the exact root placement identity.
/// Unowned roots and roots without a source physics companion cannot contribute.
fn source_contact_placement(
    root_placement: Option<(EntityId, bool)>,
    target: EntityId,
) -> Option<EntityId> {
    let (placement, has_source_physics) = root_placement?;
    (has_source_physics && placement == target).then_some(placement)
}

fn horizontal(value: Vec3) -> Vec3 {
    Vec3::new(value.x, 0.0, value.z)
}

/// Signed clearance from the current player projection to the deck entry edge.
/// Positive values are before the deck; zero or negative values mean the player
/// has reached or passed the edge already.
fn initial_deck_clearance_m(route: &WalkSupportRoute, position: Vec3) -> f32 {
    route.deck_start_m() - route.project(position).along_m
}

/// Bounds the normal-KCC approach before the support oracle starts counting.
fn validate_approach_distance(route: &WalkSupportRoute, position: Vec3) -> Result<f32, String> {
    if !position.is_finite() {
        return Err("initial player position is not finite".into());
    }
    let mut current = horizontal(position);
    let mut distance_m = 0.0;
    if let Some(waypoint) = route.plan().approach_waypoint_m {
        let waypoint = horizontal(Vec3::from_array(waypoint));
        distance_m += (waypoint - current).length();
        current = waypoint;
    }
    let start = horizontal(Vec3::from_array(route.plan().start_m));
    distance_m += (start - current).length();
    if !distance_m.is_finite() || distance_m > MAX_APPROACH_DISTANCE_M {
        return Err(format!(
            "the bounded KCC approach is {distance_m:.3} m from the authored spawn (maximum approach is {MAX_APPROACH_DISTANCE_M:.2} m)"
        ));
    }
    Ok(distance_m)
}

/// Requires the settled player to stand before the target deck with clear margin.
fn validate_start_position(route: &WalkSupportRoute, position: Vec3) -> Result<(), String> {
    if !position.is_finite() {
        return Err("initial player position is not finite".into());
    }
    let start = Vec3::from_array(route.plan().start_m);
    let distance_m = (horizontal(position) - horizontal(start)).length();
    if distance_m > START_TOLERANCE_M {
        return Err(format!(
            "initial position is {distance_m:.3} m from the plan start (max {START_TOLERANCE_M:.2} m)"
        ));
    }
    let lateral_m = route.project(position).lateral_m;
    if lateral_m > route.corridor_half_width_m() {
        return Err(format!(
            "initial position is {lateral_m:.3} m from the route axis, beyond the {:.2} m corridor",
            route.corridor_half_width_m()
        ));
    }
    let clearance_m = initial_deck_clearance_m(route, position);
    if clearance_m <= MIN_INITIAL_DECK_CLEARANCE_M {
        return Err(format!(
            "initial position is only {clearance_m:.3} m before deck start (requires more than {MIN_INITIAL_DECK_CLEARANCE_M:.2} m)"
        ));
    }
    Ok(())
}

fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

fn look_sensitivity(profile: Option<&PlayerRuntimeProfile>) -> f32 {
    profile
        .map(|profile| {
            profile
                .0
                .camera
                .look_sensitivity_degrees_per_unit
                .to_radians()
        })
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(FALLBACK_SENSITIVITY_RADIANS)
        .max(f32::EPSILON)
}

/// Upward dot product of the best contact attributed to the exact target
/// placement. Contacts from another placement never contribute.
fn best_target_up_dot(
    contacts: impl IntoIterator<Item = (EntityId, Option<Vec3>)>,
    target: EntityId,
) -> Option<f32> {
    contacts
        .into_iter()
        .filter(|(id, _)| *id == target)
        .filter_map(|(_, normal)| normal.map(|normal| normal.dot(Vec3::Y)))
        .filter(|dot| dot.is_finite())
        .fold(None, |best: Option<f32>, dot| {
            Some(best.map_or(dot, |current| current.max(dot)))
        })
}

/// Pure graphics publication gate; a non-ready state can never pass.
#[derive(Clone, Debug, Default, PartialEq)]
struct GraphicsGate {
    passed: bool,
    reasons: Vec<String>,
}

fn graphics_gate(ready: bool, error: Option<&str>, timed_out: bool) -> GraphicsGate {
    let mut reasons = Vec::new();
    if let Some(error) = error {
        reasons.push(format!("graphics reported an error: {error}"));
    }
    if timed_out {
        reasons.push(format!(
            "graphics did not become ready within {GRAPHICS_READY_TICKS} fixed ticks"
        ));
    }
    if !ready {
        reasons.push("graphics state was not ready".to_owned());
    }
    GraphicsGate {
        passed: ready && error.is_none() && !timed_out,
        reasons,
    }
}

/// Distance needed to brake from the observed horizontal speed without changing the arrival oracle.
fn braking_distance_m(speed_mps: f32, braking_mps2: f32) -> f32 {
    if speed_mps.is_finite() && braking_mps2.is_finite() && braking_mps2 > 0.0 {
        speed_mps.max(0.0).powi(2) / (2.0 * braking_mps2)
    } else {
        0.0
    }
}

fn drive(
    mut run: ResMut<WalkRun>,
    player: Res<PlayerRuntimeSnapshot>,
    profile: Option<Res<PlayerRuntimeProfile>>,
    mut pending: ResMut<PendingPlayerControlCommand>,
    target_readiness: Res<TargetReadiness>,
    graphics: Option<Res<super::graphics::State>>,
    mut exit: MessageWriter<AppExit>,
) {
    if run.finished {
        return;
    }

    let (target, plan_start, plan_end) = {
        let route = run.accumulator.route();
        let plan = route.plan();
        (
            route.target_placement_id(),
            Vec3::from_array(plan.start_m),
            Vec3::from_array(plan.end_m),
        )
    };

    if run.phase.is_traversal() {
        run.total_ticks = run.total_ticks.saturating_add(1);
        if matches!(
            run.phase,
            Phase::ApproachTurn | Phase::ApproachWalk | Phase::ApproachSettle
        ) {
            run.approach_ticks = run.approach_ticks.saturating_add(1);
        }
        if run.total_ticks > TOTAL_TICKS {
            let reason = match run.phase {
                Phase::WaitTarget => {
                    format!("target placement `{target}` was not ready within {TOTAL_TICKS} ticks")
                }
                Phase::Settle => {
                    format!("the walk did not settle within the global {TOTAL_TICKS}-tick budget")
                }
                Phase::ApproachWalk => format!(
                    "the player did not reach the plan start within the global {TOTAL_TICKS}-tick budget"
                ),
                Phase::ApproachSettle => format!(
                    "the player did not settle at the plan start within the global {TOTAL_TICKS}-tick budget"
                ),
                _ => format!("the walk exceeded the global {TOTAL_TICKS}-tick budget"),
            };
            run.fail_to_graphics(reason, &mut pending);
            return;
        }
    }
    if run.approach_ticks > APPROACH_TICKS {
        run.fail_to_graphics(
            format!("the bounded KCC approach exceeded {APPROACH_TICKS} total ticks"),
            &mut pending,
        );
        return;
    }

    match run.phase {
        Phase::WaitTarget => {
            pending.cancel_input();
            if let Some(reason) = &target_readiness.failure {
                run.fail_to_graphics(reason.clone(), &mut pending);
                return;
            }
            if !target_readiness.ready {
                // Still loading, waiting, or hidden; the global bound applies.
                return;
            }
            if !player.grounded {
                return;
            }

            let position = player.player_position;
            run.initial_position.get_or_insert(position);
            let approach_distance_m =
                match validate_approach_distance(run.accumulator.route(), position) {
                    Ok(distance_m) => distance_m,
                    Err(reason) => {
                        run.fail_to_graphics(reason, &mut pending);
                        return;
                    }
                };
            if approach_distance_m > START_TOLERANCE_M {
                run.enter_approach_turn();
                return;
            }
            if let Err(reason) = validate_start_position(run.accumulator.route(), position) {
                run.fail_to_graphics(reason, &mut pending);
                return;
            }
            run.start_position = Some(position);
            run.enter_turn();
        }
        Phase::ApproachTurn => {
            let position = player.player_position;
            let axis = horizontal(run.approach_target() - position);
            if axis.length() <= ARRIVAL_RADIUS_M {
                run.enter_approach_settle(position, &mut pending);
                return;
            }
            run.phase_ticks = run.phase_ticks.saturating_add(1);
            let desired_yaw = (-axis.x).atan2(-axis.z);
            let error = wrap_angle(desired_yaw - player.camera_yaw_radians);
            if error.abs() <= AIM_TOLERANCE_RADIANS {
                run.enter_approach_walk(&mut pending);
                return;
            }
            if run.phase_ticks >= TURN_TICKS {
                run.fail_to_graphics(
                    format!(
                        "the player did not face the plan start within {TURN_TICKS} ticks (error {error:.3} rad)"
                    ),
                    &mut pending,
                );
                return;
            }
            let sensitivity = look_sensitivity(profile.as_deref());
            let _ = pending.submit(PlayerControlCommand {
                look_delta: Vec2::new(-error / sensitivity, 0.0),
                ..PlayerControlCommand::default()
            });
        }
        Phase::ApproachWalk => {
            let position = player.player_position;
            let distance_m = (horizontal(position) - horizontal(run.approach_target())).length();
            let braking = profile.as_deref().map_or(0.0, |profile| {
                braking_distance_m(
                    player.horizontal_velocity.length(),
                    profile.0.controller.braking_mps2,
                )
            });
            if distance_m <= ARRIVAL_RADIUS_M.max(braking) {
                run.enter_approach_settle(position, &mut pending);
                return;
            }
            run.phase_ticks = run.phase_ticks.saturating_add(1);
            if run.phase_ticks > APPROACH_TICKS {
                run.fail_to_graphics(
                    format!(
                        "the player did not reach the plan start within {APPROACH_TICKS} approach ticks"
                    ),
                    &mut pending,
                );
                return;
            }
            let _ = pending.submit(PlayerControlCommand {
                move_axis: Vec2::new(0.0, 1.0),
                ..PlayerControlCommand::default()
            });
        }
        Phase::ApproachSettle => {
            run.phase_ticks = run.phase_ticks.saturating_add(1);
            let _ = pending.submit(PlayerControlCommand::default());
            let position = player.player_position;
            let target_distance_m =
                (horizontal(position) - horizontal(run.approach_target())).length();
            let stationary = run.settle_position.is_some_and(|previous| {
                horizontal(previous - position).length() <= STATIONARY_TOLERANCE_M
            });
            if player.grounded && stationary {
                run.settled_ticks = run.settled_ticks.saturating_add(1);
            } else {
                run.settled_ticks = 0;
            }
            run.settle_position = Some(position);
            if run.settled_ticks >= SETTLE_TICKS {
                if target_distance_m > ARRIVAL_RADIUS_M {
                    run.fail_to_graphics(
                        format!(
                            "the player settled {target_distance_m:.3} m from the approach waypoint (maximum {ARRIVAL_RADIUS_M:.2} m)"
                        ),
                        &mut pending,
                    );
                    return;
                }
                if run.approach_target_index + 1 < run.approach_targets.len() {
                    run.approach_target_index += 1;
                    run.enter_approach_turn();
                    return;
                }
                if let Err(reason) = validate_start_position(run.accumulator.route(), position) {
                    run.fail_to_graphics(reason, &mut pending);
                    return;
                }
                run.start_position = Some(position);
                run.enter_turn();
                return;
            }
            if run.phase_ticks > APPROACH_SETTLE_TICKS {
                run.fail_to_graphics(
                    format!(
                        "the player did not settle at the plan start within {APPROACH_SETTLE_TICKS} approach-settle ticks"
                    ),
                    &mut pending,
                );
            }
        }
        Phase::Turn => {
            run.phase_ticks = run.phase_ticks.saturating_add(1);
            let axis = horizontal(plan_end - plan_start);
            let desired_yaw = (-axis.x).atan2(-axis.z);
            let error = wrap_angle(desired_yaw - player.camera_yaw_radians);
            if error.abs() > AIM_TOLERANCE_RADIANS {
                let sensitivity = look_sensitivity(profile.as_deref());
                let _ = pending.submit(PlayerControlCommand {
                    look_delta: Vec2::new(-error / sensitivity, 0.0),
                    ..PlayerControlCommand::default()
                });
            }
            if error.abs() <= AIM_TOLERANCE_RADIANS {
                run.enter_walk(&mut pending);
                return;
            }
            if run.phase_ticks >= TURN_TICKS {
                run.fail_to_graphics(
                    format!(
                        "the player did not face the route axis within {TURN_TICKS} ticks (error {error:.3} rad)"
                    ),
                    &mut pending,
                );
            }
        }
        Phase::Walk => {
            let distance = run
                .accumulator
                .route()
                .distance_to_bank_m(player.player_position);
            let braking = profile.as_deref().map_or(0.0, |profile| {
                braking_distance_m(
                    player.horizontal_velocity.length(),
                    profile.0.controller.braking_mps2,
                )
            });
            if run.arrived || distance <= ARRIVAL_RADIUS_M.max(braking) {
                run.enter_settle(player.player_position, &mut pending);
                return;
            }
            run.phase_ticks = run.phase_ticks.saturating_add(1);
            if run.phase_ticks > WALK_TICKS {
                run.fail_to_graphics(
                    format!(
                        "the player did not reach the far bank within {WALK_TICKS} ticks of walking"
                    ),
                    &mut pending,
                );
                return;
            }
            let _ = pending.submit(PlayerControlCommand {
                move_axis: Vec2::new(0.0, 1.0),
                ..PlayerControlCommand::default()
            });
        }
        Phase::Settle => {
            run.phase_ticks = run.phase_ticks.saturating_add(1);
            let _ = pending.submit(PlayerControlCommand::default());
            let position = player.player_position;
            let stationary = run.settle_position.is_some_and(|previous| {
                horizontal(previous - position).length() <= STATIONARY_TOLERANCE_M
            });
            if player.grounded && stationary {
                run.settled_ticks = run.settled_ticks.saturating_add(1);
            } else {
                run.settled_ticks = 0;
            }
            run.settle_position = Some(position);
            if run.settled_ticks >= SETTLE_TICKS {
                run.begin_graphics_wait(&mut pending);
            }
        }
        Phase::GraphicsWait => {
            let _ = pending.submit(PlayerControlCommand::default());
            run.graphics_ticks = run.graphics_ticks.saturating_add(1);
            let (ready, error) = graphics
                .as_ref()
                .map_or((false, None), |state| (state.ready, state.error.clone()));
            run.graphics_ready = ready;
            if let Some(error) = error {
                run.graphics_error = Some(error);
                finish(&mut run, &mut exit);
                return;
            }
            if ready {
                run.graphics_error = None;
                finish(&mut run, &mut exit);
                return;
            }
            if run.graphics_ticks > GRAPHICS_READY_TICKS {
                run.graphics_timed_out = true;
                finish(&mut run, &mut exit);
            }
        }
        Phase::Done => {
            let _ = pending.submit(PlayerControlCommand::default());
        }
    }
}

/// Reads the post-`Observe` snapshot once per walking tick and attributes only
/// exact target contacts from generated collider tags or source-root identities.
fn observe(
    mut run: ResMut<WalkRun>,
    player: Res<PlayerRuntimeSnapshot>,
    state: Res<AmphibiousPlayerState>,
    colliders: Query<&ManualPlacementCollision>,
    source_colliders: Query<&SourceColliderIdentity>,
    source_roots: Query<&ManualPlacementProjection, With<ModuleSourceGraph>>,
) {
    if run.finished || !run.phase.collects_support() {
        return;
    }
    let target = run.accumulator.route().target_placement_id();
    let support_dot = best_target_up_dot(
        state.kcc_contacts().iter().filter_map(|(entity, normal)| {
            colliders
                .get(*entity)
                .ok()
                .map(|marker| (marker.0, *normal))
                .or_else(|| {
                    let identity = source_colliders.get(*entity).ok()?;
                    let placement = source_roots.get(identity.placement_root).ok()?;
                    let id = source_contact_placement(
                        Some((placement.0.id, placement.0.physics.is_some())),
                        target,
                    )?;
                    Some((id, *normal))
                })
        }),
        target,
    );
    run.accumulator
        .observe(player.player_position, player.grounded, support_dot);
    if run
        .accumulator
        .route()
        .distance_to_bank_m(player.player_position)
        <= ARRIVAL_RADIUS_M
    {
        run.arrived = true;
    }
}

/// Report emitted once the traversal and the graphics gate have settled.
#[derive(Serialize)]
struct WalkSupportReport {
    schema: &'static str,
    version: u32,
    phase: &'static str,
    target_placement_id: EntityId,
    initial_player_position_m: Option<[f32; 3]>,
    plan_start_m: [f32; 3],
    support_start_position_m: Option<[f32; 3]>,
    approach_ticks: u32,
    graphics_ready: bool,
    graphics_error: Option<String>,
    graphics_timed_out: bool,
    passed: bool,
    summary: WalkSupportSummary,
    reasons: Vec<String>,
}

fn finish(run: &mut WalkRun, exit: &mut MessageWriter<AppExit>) {
    if run.finished {
        return;
    }
    run.phase = Phase::Done;
    run.finished = true;

    let summary = run.accumulator.summary();
    let gate = graphics_gate(
        run.graphics_ready,
        run.graphics_error.as_deref(),
        run.graphics_timed_out,
    );
    let mut reasons = run.failures.clone();
    reasons.extend(summary.failures.iter().cloned());
    reasons.extend(gate.reasons.iter().cloned());
    let passed = gate.passed && summary.passed && run.failures.is_empty();

    let report = WalkSupportReport {
        schema: REPORT_SCHEMA,
        version: REPORT_VERSION,
        phase: run.last_traversal_phase,
        target_placement_id: run.accumulator.route().target_placement_id(),
        initial_player_position_m: run.initial_position.map(|position| position.to_array()),
        plan_start_m: run.accumulator.route().plan().start_m,
        support_start_position_m: run.start_position.map(|position| position.to_array()),
        approach_ticks: run.approach_ticks,
        graphics_ready: run.graphics_ready,
        graphics_error: run.graphics_error.clone(),
        graphics_timed_out: run.graphics_timed_out,
        passed,
        summary,
        reasons,
    };

    let path = run.report.clone();
    let written = serde_json::to_vec_pretty(&report)
        .map_err(|error| error.to_string())
        .and_then(|bytes| write_report_exclusive(&path, &bytes));
    match written {
        Ok(()) => {
            tracing::info!(
                report = %path.display(),
                passed,
                graphics_ready = run.graphics_ready,
                "Walk-support report written"
            );
            if passed {
                exit.write(AppExit::Success);
            } else {
                exit.write(AppExit::error());
            }
        }
        Err(error) => {
            tracing::error!(%error, report = %path.display(), "Walk-support report write failed");
            exit.write(AppExit::error());
        }
    }
}

fn write_report_exclusive(path: &Path, bytes: &[u8]) -> Result<(), String> {
    forge_delivery::manifest::safe_chain(path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("create walk-support report `{}`: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("write walk-support report `{}`: {error}", path.display()))?;
    file.sync_all()
        .map_err(|error| format!("flush walk-support report `{}`: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_game::player_support_oracle::{
        MAX_DECK_SUPPORT_GAP_M, MAX_DECK_UNSUPPORTED_STREAK_TICKS, MAX_UNGROUNDED_TICKS,
        MIN_SUPPORT_TICKS, PLAN_SCHEMA, PLAN_VERSION, SUPPORT_EDGE_MARGIN_M,
    };
    use bevy::time::TimeUpdateStrategy;
    use bevy_rapier3d::control::KinematicCharacterControllerOutput;
    use bevy_rapier3d::prelude::{
        Collider, NoUserData, RapierPhysicsPlugin, RigidBody, TimestepMode,
    };
    use forge_engine::{ForgePlayerCharacter, PlayerControllerPlugin};
    use forge_project::PlayerControllerProfileDocument;
    use std::{
        sync::{
            Arc, Barrier,
            atomic::{AtomicU64, Ordering},
        },
        time::Duration,
    };

    const TARGET: &str = "test/support-deck";

    /// Placement used by the integrated `KCC`/Rapier fixture.
    const INTEGRATED_TARGET: &str = "test/integrated-support-deck";
    /// Half extents of both bank slabs (top face at `y = 0`).
    const BANK_HALF_EXTENTS: Vec3 = Vec3::new(3.0, 0.5, 0.75);
    /// Half width of the target deck colliders.
    const DECK_HALF_WIDTH_M: f32 = 0.8;
    /// Deck entry edge on the walk axis.
    const DECK_START_Z: f32 = -1.0;
    /// Deck exit edge on the walk axis.
    const DECK_END_Z: f32 = -4.0;
    /// Top face of the continuous lower terrain inside the trench.
    const TRENCH_FLOOR_TOP_Y: f32 = -0.25;
    /// Half length of each of the two end-only target colliders.
    const END_TARGET_HALF_LENGTH_M: f32 = 0.3;
    /// Remaining distance to the far bank where input becomes neutral.
    const STOP_TRIGGER_Z: f32 = -4.6;
    /// Bound one integrated walk to a generous fixed-tick budget.
    const MAX_FIXED_STEPS: u32 = 240;
    /// Upper bound on neutral ticks spent waiting for the walk to settle.
    const MAX_SETTLE_TICKS: u32 = 60;
    /// Horizontal speed below which the stopped player counts as settled.
    const SETTLED_SPEED_MPS: f32 = 0.001;

    /// Target collider coverage produced by the integrated fixture.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum DeckCoverage {
        /// One continuous collider spanning the whole deck segment.
        Continuous,
        /// Two colliders only at the deck extremities, no centre support.
        EndsOnly,
    }

    /// One real post-`KCC` observation returned by an integrated walk.
    #[derive(Clone, Copy, Debug)]
    struct IntegratedTick {
        position: Vec3,
        grounded: bool,
        target_up_dot: Option<f32>,
    }

    /// Measured outcome of one integrated walk.
    struct IntegratedWalk {
        summary: WalkSupportSummary,
        ticks: Vec<IntegratedTick>,
        final_grounded: bool,
    }

    /// Plan driving the oracle over the same geometry as the Rapier fixture.
    fn integrated_plan(target: EntityId) -> WalkSupportPlan {
        integrated_plan_with_deck_start(target, DECK_START_Z)
    }

    /// Plan whose entry edge can be moved close to the spawn for the start guard.
    fn integrated_plan_with_deck_start(target: EntityId, deck_start_z: f32) -> WalkSupportPlan {
        WalkSupportPlan {
            schema: PLAN_SCHEMA.to_owned(),
            version: PLAN_VERSION,
            target_placement_id: target,
            start_m: [0.0, 0.0, 0.0],
            deck_start_m: [0.0, 0.0, deck_start_z],
            deck_end_m: [0.0, 0.0, DECK_END_Z],
            end_m: [0.0, 0.0, -5.0],
            approach_waypoint_m: None,
            corridor_half_width_m: DECK_HALF_WIDTH_M,
        }
    }

    /// Walkway source-box bounds, expanded horizontally by the capsule radius
    /// and contact skin. These are derived from the pinned placement's source
    /// physics bounds, not the render mesh AABB.
    const WALKWAY_COLLIDER_MIN_X: f32 = 1.454_907_2 - 0.36;
    const WALKWAY_COLLIDER_MAX_X: f32 = 5.674_349_3 + 0.36;
    const WALKWAY_COLLIDER_MIN_Z: f32 = -2.456_153_2 - 0.36;
    const WALKWAY_COLLIDER_MAX_Z: f32 = -1.435_548_4 + 0.36;

    /// Reverse route enters from the photographed stair end (+X), then crosses
    /// the complete source collider length toward the opposite bank.
    fn walkway_reverse_plan(target: EntityId) -> WalkSupportPlan {
        WalkSupportPlan {
            schema: PLAN_SCHEMA.to_owned(),
            version: PLAN_VERSION,
            target_placement_id: target,
            start_m: [6.5, 0.875, -1.948_948_7],
            deck_start_m: [5.674_349_3, 0.5, -1.948_948_7],
            deck_end_m: [1.454_907_2, 0.5, -1.948_948_7],
            end_m: [0.4, 0.875, -1.948_948_7],
            approach_waypoint_m: Some([6.15, 0.875, -0.5]),
            corridor_half_width_m: 0.5,
        }
    }

    /// Segment-versus-expanded-source-bounds test in the horizontal plane.
    /// The slab calculation is conservative for the capsule's rounded shape.
    fn segment_intersects_walkway_bounds(start: Vec3, end: Vec3) -> bool {
        let delta = end - start;
        let mut enter = 0.0_f32;
        let mut leave = 1.0_f32;
        for (origin, direction, minimum, maximum) in [
            (
                start.x,
                delta.x,
                WALKWAY_COLLIDER_MIN_X,
                WALKWAY_COLLIDER_MAX_X,
            ),
            (
                start.z,
                delta.z,
                WALKWAY_COLLIDER_MIN_Z,
                WALKWAY_COLLIDER_MAX_Z,
            ),
        ] {
            if direction.abs() <= f32::EPSILON {
                if !(minimum..=maximum).contains(&origin) {
                    return false;
                }
                continue;
            }
            let mut near = (minimum - origin) / direction;
            let mut far = (maximum - origin) / direction;
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            enter = enter.max(near);
            leave = leave.min(far);
            if enter > leave {
                return false;
            }
        }
        true
    }

    /// Spawns one fixed support block, optionally attributed to a placement.
    fn spawn_support_block(
        app: &mut App,
        translation: Vec3,
        half_extents: Vec3,
        target: Option<EntityId>,
    ) -> Entity {
        spawn_oriented_support_box(app, translation, Quat::IDENTITY, half_extents, target)
    }

    /// Spawns a fixed box with the same transform semantics as a projected
    /// source `BoxCollider` node.  The optional marker is the sole attribution
    /// witness used by the support oracle.
    fn spawn_oriented_support_box(
        app: &mut App,
        translation: Vec3,
        rotation: Quat,
        half_extents: Vec3,
        target: Option<EntityId>,
    ) -> Entity {
        let mut entity = app.world_mut().spawn((
            RigidBody::Fixed,
            Collider::cuboid(half_extents.x, half_extents.y, half_extents.z),
            Transform {
                translation,
                rotation,
                ..Transform::IDENTITY
            },
        ));
        if let Some(id) = target {
            entity.insert(ManualPlacementCollision(id));
        }
        entity.id()
    }

    /// Spawns the shared banks and continuous lower terrain, plus the requested
    /// target coverage, all as real Rapier colliders.
    fn spawn_integrated_support_world(
        app: &mut App,
        coverage: DeckCoverage,
        target: EntityId,
        deck_start_z: f32,
    ) {
        // Start bank surface runs from z = +0.5 to the deck entry edge.
        spawn_support_block(app, Vec3::new(0.0, -0.5, -0.25), BANK_HALF_EXTENTS, None);
        // Far bank surface runs from the deck exit edge to z = -5.5.
        spawn_support_block(app, Vec3::new(0.0, -0.5, -4.75), BANK_HALF_EXTENTS, None);
        // Continuous lower terrain under the whole deck segment, top at -0.25.
        spawn_support_block(
            app,
            Vec3::new(0.0, TRENCH_FLOOR_TOP_Y - 0.5, -2.5),
            Vec3::new(3.0, 0.5, 1.5),
            None,
        );
        match coverage {
            DeckCoverage::Continuous => {
                spawn_support_block(
                    app,
                    Vec3::new(0.0, -0.5, f32::midpoint(deck_start_z, DECK_END_Z)),
                    Vec3::new(DECK_HALF_WIDTH_M, 0.5, (deck_start_z - DECK_END_Z) * 0.5),
                    Some(target),
                );
            }
            DeckCoverage::EndsOnly => {
                spawn_support_block(
                    app,
                    Vec3::new(0.0, -0.5, deck_start_z - END_TARGET_HALF_LENGTH_M),
                    Vec3::new(DECK_HALF_WIDTH_M, 0.5, END_TARGET_HALF_LENGTH_M),
                    Some(target),
                );
                spawn_support_block(
                    app,
                    Vec3::new(0.0, -0.5, DECK_END_Z + END_TARGET_HALF_LENGTH_M),
                    Vec3::new(DECK_HALF_WIDTH_M, 0.5, END_TARGET_HALF_LENGTH_M),
                    Some(target),
                );
            }
        }
    }

    /// Exact source-collider fixture for the pinned Walkway 1x4 placement.
    ///
    /// The two boxes and their node pose are copied from the admitted ORPP
    /// observations, while the lower terrain and optional raised landing are
    /// scene-owned connectors.  The landing is intentionally not attributed to
    /// the target placement: it is an environmental continuation of the
    /// one-sided source asset, not fabricated source support.
    fn spawn_source_walkway_world(app: &mut App, target: EntityId, raised_landing: bool) {
        const PLACEMENT: Vec3 = Vec3::new(1.446_945_2, 0.0, -1.446_960_4);
        const ROUTE_Z: f32 = -1.948_948_7;

        // Flat terrain is the original E2E scene: top at y = 0.
        spawn_support_block(
            app,
            Vec3::new(3.5, -0.5, ROUTE_Z),
            Vec3::new(4.0, 0.5, 2.5),
            None,
        );

        // Root source BoxCollider, local centre/size from the pinned ORPP. The
        // admitted carrier basis flips source X into target X before this
        // world-equivalent fixture is installed, hence +1.5598 here.
        spawn_oriented_support_box(
            app,
            PLACEMENT + Vec3::new(1.559_801_8, 0.259_111_76, -0.511_58),
            Quat::IDENTITY,
            Vec3::new(1.551_839_8, 0.240_888_24, 0.497_612_6),
            Some(target),
        );

        // Child source BoxCollider and its authored -13.1 degree node tilt.
        // Keeping this as an oriented box preserves the source ramp contact;
        // replacing it with an axis-aligned slab would change the qualification
        // geometry rather than repair the scene layout.
        spawn_oriented_support_box(
            app,
            PLACEMENT + Vec3::new(3.629_376_7, 0.194_614_6, -0.492_396_53),
            Quat::from_xyzw(0.0, 0.0, -0.228_252_92, 0.973_601_9),
            Vec3::new(0.621_475_95, 0.092_941_39, 0.503_808_55),
            Some(target),
        );

        if raised_landing {
            // The west end of the source mesh has no stair.  This non-target
            // palier keeps the route on the source deck's y=0.5 surface after
            // the full crossing; it is the explicit scene connector under test.
            spawn_support_block(
                app,
                Vec3::new(0.9, 0.25, ROUTE_Z),
                Vec3::new(0.55, 0.25, 0.8),
                None,
            );
        }
    }

    /// Builds the headless Rapier app, then installs the shared player controller.
    fn integrated_support_app(profile: PlayerControllerProfileDocument, spawn: Vec3) -> App {
        integrated_support_app_facing(profile, spawn, spawn + Vec3::NEG_Z)
    }

    /// Builds the same headless controller fixture with an explicit initial
    /// camera direction.  The source walkway route runs along -X, unlike the
    /// synthetic trench fixture which runs along -Z.
    fn integrated_support_app_facing(
        profile: PlayerControllerProfileDocument,
        spawn: Vec3,
        initial_camera_target: Vec3,
    ) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(TransformPlugin)
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / 60.0,
            )))
            .insert_resource(TimestepMode::Fixed {
                dt: 1.0 / 60.0,
                substeps: 1,
            })
            .add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule())
            .add_plugins(
                PlayerControllerPlugin::new(profile, spawn)
                    .with_interactive_input(false)
                    .with_initial_camera_target(initial_camera_target),
            );
        app
    }

    /// Runs one walk driven only by submitted commands, reading the real `KCC`
    /// output after every fixed tick.
    #[allow(
        clippy::too_many_lines,
        reason = "The integrated fixture keeps its geometry, command loop and observations in one auditable walk"
    )]
    fn run_integrated_support_walk(coverage: DeckCoverage) -> IntegratedWalk {
        let target = EntityId::deterministic(INTEGRATED_TARGET);
        let profile =
            forge_world::embedded_visual_valley_player_controller_profile().expect("profile");
        let capsule_half_height =
            profile.controller.capsule_radius_m + profile.controller.capsule_half_segment_m;
        let spawn = Vec3::new(0.0, capsule_half_height + 0.02, 0.0);

        let mut app = integrated_support_app(profile, spawn);
        spawn_integrated_support_world(&mut app, coverage, target, DECK_START_Z);

        let route = integrated_plan(target).validate().expect("valid walk plan");
        let mut accumulator = WalkSupportAccumulator::new(route);
        let target = accumulator.route().target_placement_id();
        let mut ticks = Vec::new();
        let mut stopping = false;
        let mut settle_ticks = 0_u32;

        for _ in 0..MAX_FIXED_STEPS {
            let command = if stopping {
                PlayerControlCommand::default()
            } else {
                PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..PlayerControlCommand::default()
                }
            };
            app.world_mut()
                .resource_mut::<PendingPlayerControlCommand>()
                .submit(command)
                .expect("finite player command");
            app.update();

            let (position, grounded, horizontal_speed) = {
                let snapshot = app.world().resource::<PlayerRuntimeSnapshot>();
                (
                    snapshot.player_position,
                    snapshot.grounded,
                    snapshot.horizontal_velocity.length(),
                )
            };

            let mut query = app
                .world_mut()
                .query_filtered::<&KinematicCharacterControllerOutput, With<ForgePlayerCharacter>>(
                );
            let collisions = query
                .iter(app.world())
                .next()
                .map(|output| {
                    output
                        .collisions
                        .iter()
                        .map(|collision| {
                            (
                                collision.entity,
                                collision.hit.details.map(|details| details.normal1),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();

            let contacts = {
                let world = app.world();
                collisions
                    .iter()
                    .filter_map(|(entity, normal)| {
                        world
                            .get::<ManualPlacementCollision>(*entity)
                            .map(|marker| (marker.0, *normal))
                    })
                    .collect::<Vec<_>>()
            };
            let target_up_dot = best_target_up_dot(contacts, target);

            accumulator.observe(position, grounded, target_up_dot);
            ticks.push(IntegratedTick {
                position,
                grounded,
                target_up_dot,
            });

            if stopping {
                settle_ticks = settle_ticks.saturating_add(1);
                if (settle_ticks >= SETTLE_TICKS
                    && horizontal_speed <= SETTLED_SPEED_MPS
                    && grounded)
                    || settle_ticks >= MAX_SETTLE_TICKS
                {
                    break;
                }
            } else if position.z <= STOP_TRIGGER_Z {
                stopping = true;
            }
        }

        let final_grounded = ticks.last().is_some_and(|tick| tick.grounded);
        IntegratedWalk {
            summary: accumulator.summary(),
            ticks,
            final_grounded,
        }
    }

    /// Runs the real KCC over the source Walkway 1x4 boxes.  This fixture starts
    /// at the already-settled +X bank so that the test isolates the deck exit;
    /// the native E2E probe separately qualifies its bounded no-teleport
    /// approach from the authored spawn.
    #[allow(
        clippy::too_many_lines,
        reason = "The source-layout fixture keeps its exact geometry and observation loop auditable"
    )]
    fn run_source_walkway_support_walk(raised_landing: bool) -> IntegratedWalk {
        let target = EntityId::deterministic("test/source-walkway");
        let profile =
            forge_world::embedded_visual_valley_player_controller_profile().expect("profile");
        let capsule_half_height =
            profile.controller.capsule_radius_m + profile.controller.capsule_half_segment_m;
        let braking_mps2 = profile.controller.braking_mps2;
        let spawn = Vec3::new(6.5, capsule_half_height + 0.02, -1.948_948_7);

        let mut app = integrated_support_app_facing(profile, spawn, spawn + Vec3::NEG_X);
        spawn_source_walkway_world(&mut app, target, raised_landing);

        let route = walkway_reverse_plan(target)
            .validate()
            .expect("source walkway route must validate");
        let mut accumulator = WalkSupportAccumulator::new(route);
        let target = accumulator.route().target_placement_id();
        let mut ticks = Vec::new();
        let mut stopping = false;
        let mut settle_ticks = 0_u32;

        for _ in 0..MAX_FIXED_STEPS {
            let command = if stopping {
                PlayerControlCommand::default()
            } else {
                PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..PlayerControlCommand::default()
                }
            };
            app.world_mut()
                .resource_mut::<PendingPlayerControlCommand>()
                .submit(command)
                .expect("finite player command");
            app.update();

            let (position, grounded, horizontal_speed) = {
                let snapshot = app.world().resource::<PlayerRuntimeSnapshot>();
                (
                    snapshot.player_position,
                    snapshot.grounded,
                    snapshot.horizontal_velocity.length(),
                )
            };

            let mut query = app
                .world_mut()
                .query_filtered::<&KinematicCharacterControllerOutput, With<ForgePlayerCharacter>>(
                );
            let collisions = query
                .iter(app.world())
                .next()
                .map(|output| {
                    output
                        .collisions
                        .iter()
                        .map(|collision| {
                            (
                                collision.entity,
                                collision.hit.details.map(|details| details.normal1),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let contacts = {
                let world = app.world();
                collisions
                    .iter()
                    .filter_map(|(entity, normal)| {
                        world
                            .get::<ManualPlacementCollision>(*entity)
                            .map(|marker| (marker.0, *normal))
                    })
                    .collect::<Vec<_>>()
            };
            let target_up_dot = best_target_up_dot(contacts, target);

            accumulator.observe(position, grounded, target_up_dot);
            ticks.push(IntegratedTick {
                position,
                grounded,
                target_up_dot,
            });

            if stopping {
                settle_ticks = settle_ticks.saturating_add(1);
                if (settle_ticks >= SETTLE_TICKS
                    && horizontal_speed <= SETTLED_SPEED_MPS
                    && grounded)
                    || settle_ticks >= MAX_SETTLE_TICKS
                {
                    break;
                }
            } else if accumulator.route().distance_to_bank_m(position)
                <= ARRIVAL_RADIUS_M.max(braking_distance_m(horizontal_speed, braking_mps2))
            {
                stopping = true;
            }
        }

        let final_grounded = ticks.last().is_some_and(|tick| tick.grounded);
        IntegratedWalk {
            summary: accumulator.summary(),
            ticks,
            final_grounded,
        }
    }

    #[test]
    fn integrated_kcc_walk_across_a_continuous_target_deck_passes() {
        let walk = run_integrated_support_walk(DeckCoverage::Continuous);
        let summary = &walk.summary;
        assert!(summary.passed, "{:?}", summary.failures);
        assert!(summary.arrived);
        assert!(walk.final_grounded);
        let target = EntityId::deterministic(INTEGRATED_TARGET);
        let route = integrated_plan(target)
            .validate()
            .expect("valid fixture route");
        let initial_position = walk.ticks.first().expect("first KCC tick").position;
        assert!(
            initial_deck_clearance_m(&route, initial_position) > MIN_INITIAL_DECK_CLEARANCE_M,
            "the positive fixture must begin before the deck with a real clearance"
        );
        validate_start_position(&route, initial_position)
            .expect("the positive KCC fixture starts within the plan gate");
        assert!(summary.support_ticks >= MIN_SUPPORT_TICKS);
        assert!(
            summary.first_support_after_deck_start_m.unwrap() <= SUPPORT_EDGE_MARGIN_M,
            "{:?}",
            summary.failures
        );
        assert!(
            summary.last_support_before_deck_end_m.unwrap() <= SUPPORT_EDGE_MARGIN_M,
            "{:?}",
            summary.failures
        );
        assert!(
            summary.max_deck_support_gap_m.unwrap() <= MAX_DECK_SUPPORT_GAP_M,
            "{:?}",
            summary.failures
        );
        assert!(
            summary.max_deck_unsupported_streak <= MAX_DECK_UNSUPPORTED_STREAK_TICKS,
            "{:?}",
            summary.failures
        );
        let support_span_m = summary.support_end_m.unwrap() - summary.support_start_m.unwrap();
        assert!(
            support_span_m > 2.5,
            "target support must be distributed across the deck, span was {support_span_m:.3} m"
        );
    }

    #[test]
    fn integrated_kcc_spawn_inside_start_tolerance_but_on_deck_is_rejected() {
        let target = EntityId::deterministic(INTEGRATED_TARGET);
        let deck_start_z = -0.6;
        let route = integrated_plan_with_deck_start(target, deck_start_z)
            .validate()
            .expect("plan retains the minimum route-side margin");
        let profile = forge_world::embedded_visual_valley_player_controller_profile()
            .expect("embedded player profile");
        let capsule_half_height =
            profile.controller.capsule_radius_m + profile.controller.capsule_half_segment_m;
        let spawn = Vec3::new(0.0, capsule_half_height + 0.02, -0.7);

        let mut app = integrated_support_app(profile, spawn);
        spawn_integrated_support_world(&mut app, DeckCoverage::Continuous, target, deck_start_z);
        for _ in 0..4 {
            app.world_mut()
                .resource_mut::<PendingPlayerControlCommand>()
                .submit(PlayerControlCommand::default())
                .expect("neutral player command is finite");
            app.update();
        }

        let position = app
            .world()
            .resource::<PlayerRuntimeSnapshot>()
            .player_position;
        assert!(
            (horizontal(position) - horizontal(Vec3::ZERO)).length() <= START_TOLERANCE_M,
            "fixture spawn must remain within the accepted start tolerance: {position:?}"
        );
        assert!(
            position.z < deck_start_z,
            "the real KCC spawn must already project onto the deck: {position:?}"
        );

        let reason = validate_start_position(&route, position)
            .expect_err("a KCC spawn on the deck must be rejected before traversal");
        assert!(
            reason.contains("requires more than"),
            "unexpected start-gate rejection: {reason}"
        );
    }

    #[test]
    fn approach_is_bounded_from_the_authored_spawn() {
        let route = integrated_plan(EntityId::deterministic(INTEGRATED_TARGET))
            .validate()
            .expect("valid fixture route");
        assert!(validate_approach_distance(&route, Vec3::new(2.0, 0.875, 0.0)).is_ok());
        let reason = validate_approach_distance(
            &route,
            Vec3::new(MAX_APPROACH_DISTANCE_M + 0.1, 0.875, 0.0),
        )
        .expect_err("unbounded spawn-to-plan travel must be refused");
        assert!(reason.contains("maximum approach"), "{reason}");
    }

    #[test]
    fn reverse_walkway_plan_uses_a_finite_bounded_detour_around_source_collider() {
        let target = EntityId::deterministic("test/walkway-reverse");
        let plan = walkway_reverse_plan(target);
        let route = plan.validate().expect("source-bounds route must validate");
        let spawn = Vec3::new(0.0, 0.875, 0.0);
        let waypoint = Vec3::from_array(plan.approach_waypoint_m.expect("waypoint"));
        let start = Vec3::from_array(plan.start_m);

        let approach_m = validate_approach_distance(&route, spawn)
            .expect("cumulative waypoint route must stay under the bound");
        assert!((7.65..7.67).contains(&approach_m), "{approach_m:.6} m");
        assert!(approach_m <= MAX_APPROACH_DISTANCE_M);
        assert!(
            route.deck_end_m() - route.deck_start_m() > 4.2,
            "reverse route should cover the complete source collider length"
        );
        assert!(
            segment_intersects_walkway_bounds(spawn, start),
            "the direct route must intersect the expanded source collider"
        );
        assert!(
            !segment_intersects_walkway_bounds(spawn, waypoint),
            "the first KCC leg must pass outside the expanded source collider"
        );
        assert!(
            !segment_intersects_walkway_bounds(waypoint, start),
            "the second KCC leg must reach the stair end outside the expanded source collider"
        );
    }

    #[test]
    fn waypoint_distance_budget_counts_the_whole_route_not_just_the_endpoint() {
        let target = EntityId::deterministic("test/walkway-overlong-approach");
        let mut plan = walkway_reverse_plan(target);
        plan.approach_waypoint_m = Some([6.0, 0.875, 0.0]);
        let route = plan.validate().expect("route geometry remains valid");
        let spawn = Vec3::new(0.0, 0.875, 0.0);
        let endpoint = Vec3::from_array(plan.start_m);
        assert!((horizontal(endpoint) - horizontal(spawn)).length() < MAX_APPROACH_DISTANCE_M);

        let reason = validate_approach_distance(&route, spawn)
            .expect_err("cumulative waypoint route exceeding 8 m must be rejected");
        assert!(reason.contains("maximum approach is 8.00 m"), "{reason}");
    }

    #[test]
    fn braking_distance_uses_the_profile_and_observed_speed() {
        assert!((braking_distance_m(5.0, 32.0) - 0.390_625).abs() < f32::EPSILON);
        assert_eq!(braking_distance_m(0.0, 32.0).to_bits(), 0);
        assert_eq!(braking_distance_m(5.0, 0.0).to_bits(), 0);
        assert_eq!(braking_distance_m(f32::NAN, 32.0).to_bits(), 0);
    }

    #[test]
    fn source_walkway_needs_an_authored_landing_at_the_flat_end() {
        let flat = run_source_walkway_support_walk(false);
        let connected = run_source_walkway_support_walk(true);
        assert!(
            !flat.summary.passed,
            "flat source exit must remain a failure"
        );
        assert!(
            flat.summary.arrived,
            "flat source exit should still reach the bank; final={:?}, ticks={}, failures={:?}; connected final={:?}, failures={:?}",
            flat.ticks.last(),
            flat.ticks.len(),
            flat.summary.failures,
            connected.ticks.last(),
            connected.summary.failures,
        );
        assert!(
            flat.summary.max_ungrounded_streak > MAX_UNGROUNDED_TICKS,
            "the unsupported west drop must be visible in the oracle: {:?}",
            flat.summary.failures
        );
        assert!(
            flat.summary
                .failures
                .iter()
                .any(|failure| failure.contains("not grounded")
                    || failure.contains("grounded ratio")),
            "unexpected flat-exit failure: {:?}",
            flat.summary.failures
        );

        assert!(
            connected.summary.passed,
            "a scene-owned y=0.5 landing should close the source exit without changing the target collider: {:?}",
            connected.summary.failures
        );
        assert!(connected.summary.arrived);
        assert!(connected.final_grounded);
        assert!(connected.summary.support_ticks >= MIN_SUPPORT_TICKS);
        assert!(
            connected
                .summary
                .first_support_after_deck_start_m
                .is_some_and(|margin| margin <= SUPPORT_EDGE_MARGIN_M)
        );
        assert!(
            connected
                .summary
                .last_support_before_deck_end_m
                .is_some_and(|margin| margin <= SUPPORT_EDGE_MARGIN_M)
        );
    }

    #[test]
    fn support_observations_begin_only_after_the_approach_and_route_turn() {
        for phase in [
            Phase::WaitTarget,
            Phase::ApproachTurn,
            Phase::ApproachWalk,
            Phase::ApproachSettle,
            Phase::Turn,
            Phase::Settle,
        ] {
            assert!(
                !phase.collects_support(),
                "support was collected during {phase:?}"
            );
        }
        assert!(Phase::Walk.collects_support());
    }

    #[test]
    fn integrated_kcc_walk_with_centre_hole_fails_target_coverage_but_stays_grounded() {
        let walk = run_integrated_support_walk(DeckCoverage::EndsOnly);
        let summary = &walk.summary;

        assert!(!summary.passed, "{:?}", summary.failures);
        assert!(summary.arrived, "{:?}", summary.failures);
        assert!(
            summary.support_ticks >= MIN_SUPPORT_TICKS,
            "both end colliders should provide enough target contacts: {:?}",
            summary.failures
        );
        assert!(
            summary.first_support_after_deck_start_m.unwrap() <= SUPPORT_EDGE_MARGIN_M,
            "the start margin alone could not explain the failure: {:?}",
            summary.failures
        );
        assert!(
            summary.last_support_before_deck_end_m.unwrap() <= SUPPORT_EDGE_MARGIN_M,
            "the end margin alone could not explain the failure: {:?}",
            summary.failures
        );
        assert!(
            summary.max_deck_support_gap_m.unwrap() > MAX_DECK_SUPPORT_GAP_M
                || summary.max_deck_unsupported_streak > MAX_DECK_UNSUPPORTED_STREAK_TICKS,
            "the missing centre must fail the coverage criteria: {:?}",
            summary.failures
        );
        assert!(
            summary.failures.iter().any(|failure| {
                failure.contains("gap between successive target supports")
                    || failure.contains("consecutive ticks inside the deck")
            }),
            "{:?}",
            summary.failures
        );

        // The trench centre has no target collider: every observed tick there must
        // be attributed to the lower terrain instead, while the player stays grounded.
        let centre: Vec<&IntegratedTick> = walk
            .ticks
            .iter()
            .filter(|tick| (-2.8_f32..=-2.2).contains(&tick.position.z))
            .collect();
        assert!(
            !centre.is_empty(),
            "the walk never crossed the trench centre"
        );
        for tick in &centre {
            assert_eq!(
                tick.target_up_dot, None,
                "a target contact was attributed at z={} although only the lower terrain exists there",
                tick.position.z
            );
        }
        assert!(
            centre.iter().any(|tick| tick.grounded),
            "the player must rest on the lower terrain inside the trench centre"
        );
    }

    #[test]
    fn graphics_gate_never_passes_when_not_ready() {
        for error in [None, Some("device lost")] {
            for timed_out in [false, true] {
                let gate = graphics_gate(false, error, timed_out);
                assert!(!gate.passed);
                assert!(
                    gate.reasons
                        .iter()
                        .any(|reason| reason.contains("not ready"))
                );
            }
        }
    }

    #[test]
    fn graphics_gate_refuses_errors_and_timeouts() {
        assert!(!graphics_gate(true, Some("device lost"), false).passed);
        assert!(!graphics_gate(true, None, true).passed);
        assert!(graphics_gate(true, None, false).passed);
    }

    #[test]
    fn only_the_exact_target_placement_attributes_support() {
        let target = EntityId::deterministic(TARGET);
        let other = EntityId::deterministic("test/other-deck");
        let contacts = [
            (other, Some(Vec3::Y)),
            (target, Some(Vec3::new(0.0, 0.8, 0.6))),
            (target, Some(Vec3::new(0.0, -1.0, 0.0))),
            (target, None),
        ];
        let dot = best_target_up_dot(contacts, target).expect("exact target contact");
        assert!((dot - 0.8).abs() < 1.0e-6);
    }

    #[test]
    fn other_entity_ids_never_contribute_support() {
        let target = EntityId::deterministic(TARGET);
        let other = EntityId::deterministic("test/other-deck");
        assert_eq!(best_target_up_dot([(other, Some(Vec3::Y))], target), None);
        assert_eq!(best_target_up_dot([(target, None)], target), None);
    }

    #[test]
    fn source_graph_target_readiness_requires_synchronised_active_solids() {
        let target = EntityId::deterministic(TARGET);
        let ready_backend = forge_engine::source_collider_scene::ColliderBackendObservation {
            active_solids: 2,
            registered_solids: 2,
            ..Default::default()
        };
        let ready = evaluate_target_readiness(
            target,
            target,
            true,
            true,
            None,
            None,
            Ok(Some(ready_backend)),
        )
        .expect("synchronised target source physics should be admitted");
        assert!(ready);

        let pending = evaluate_target_readiness(target, target, true, true, None, None, Ok(None))
            .expect("an absent backend observation is still pending");
        assert!(
            !pending,
            "an absent source companion must never pass readiness"
        );

        let unsynchronised_backend =
            forge_engine::source_collider_scene::ColliderBackendObservation {
                active_solids: 2,
                registered_solids: 1,
                ..Default::default()
            };
        let unsynchronised = evaluate_target_readiness(
            target,
            target,
            true,
            true,
            None,
            None,
            Ok(Some(unsynchronised_backend)),
        )
        .expect("a lagging backend remains pending");
        assert!(
            !unsynchronised,
            "unsynchronised source solids must not pass"
        );

        let sensor_only_backend = forge_engine::source_collider_scene::ColliderBackendObservation {
            active_sensors: 1,
            registered_sensors: 1,
            ..Default::default()
        };
        let sensor_only = evaluate_target_readiness(
            target,
            target,
            true,
            true,
            None,
            None,
            Ok(Some(sensor_only_backend)),
        )
        .expect("a sensor-only observation is not a placement error");
        assert!(
            !sensor_only,
            "sensor-only source physics cannot support a player"
        );

        let without_physics =
            evaluate_target_readiness(target, target, false, true, None, None, Ok(None))
                .expect("a source graph without collision evidence remains pending");
        assert!(
            !without_physics,
            "missing source physics must not pass readiness"
        );
    }

    #[test]
    fn source_graph_target_readiness_refuses_backend_failures_and_foreign_contracts() {
        let target = EntityId::deterministic(TARGET);
        let error = evaluate_target_readiness(
            target,
            target,
            true,
            true,
            None,
            None,
            Err("backend collider is stale".into()),
        )
        .expect_err("a source-physics error must fail the probe");
        assert!(error.contains("backend collider is stale"), "{error}");

        let error = evaluate_target_readiness(
            target,
            target,
            false,
            true,
            Some((target, 1)),
            Some(ManualPlacementCollisionStatus::Failed(
                "registration failed",
            )),
            Ok(None),
        )
        .expect_err("a failed ordinary collider status must fail the probe");
        assert!(error.contains("registration failed"), "{error}");

        let ready_backend = forge_engine::source_collider_scene::ColliderBackendObservation {
            active_solids: 1,
            registered_solids: 1,
            ..Default::default()
        };
        let error = evaluate_target_readiness(
            target,
            target,
            true,
            true,
            Some((target, 1)),
            None,
            Ok(Some(ready_backend)),
        )
        .expect_err("source physics must not accept an ordinary generated-collider owner");
        assert!(
            error.contains("ordinary generated-collider contract"),
            "{error}"
        );
    }

    #[test]
    fn ordinary_generated_colliders_keep_the_registered_readiness_path() {
        let target = EntityId::deterministic(TARGET);
        let ready = evaluate_target_readiness(
            target,
            target,
            false,
            true,
            Some((target, 2)),
            Some(ManualPlacementCollisionStatus::Registered { primitives: 2 }),
            Ok(None),
        )
        .expect("ordinary generated colliders should keep the existing path");
        assert!(ready);

        let missing = evaluate_target_readiness(target, target, false, true, None, None, Ok(None))
            .expect("missing ordinary collider contract remains pending");
        assert!(!missing);
    }

    #[test]
    fn source_graph_contacts_require_an_exact_physical_target_root() {
        let target = EntityId::deterministic(TARGET);
        let foreign = EntityId::deterministic("test/foreign-source-placement");
        assert_eq!(
            source_contact_placement(Some((target, true)), target),
            Some(target)
        );
        assert_eq!(
            source_contact_placement(Some((foreign, true)), target),
            None
        );
        assert_eq!(
            source_contact_placement(Some((target, false)), target),
            None
        );
        assert_eq!(source_contact_placement(None, target), None);
    }

    fn temporary_report_directory() -> PathBuf {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("runtime manifest is nested in workspace")
            .to_path_buf();
        let temporary_root = workspace_root.join(".build/tmp");
        fs::create_dir_all(&temporary_root).expect("workspace temp root must be available");
        let directory = temporary_root.join(format!(
            "walk-support-report-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).expect("test directory must be unique");
        directory
    }

    #[test]
    fn plan_inside_the_admitted_package_is_rejected() {
        let directory = temporary_report_directory();
        let package_root = directory.join("package");
        fs::create_dir(&package_root).expect("package fixture must be created");
        let plan = package_root.join("walk-plan.json");
        fs::write(&plan, b"{}").expect("plan fixture must be created");
        let report = directory.join("walk-report.json");
        let mut app = App::new();

        let error = install(&mut app, plan, report, &package_root)
            .expect_err("a plan inside the immutable package must be rejected");
        assert!(
            error.contains("cannot be inside the admitted package"),
            "{error}"
        );
        fs::remove_dir_all(directory).expect("test directory cleanup");
    }

    #[test]
    fn exclusive_report_write_refuses_to_overwrite_existing_data() {
        let directory = temporary_report_directory();
        let path = directory.join("report.json");
        write_report_exclusive(&path, b"original").expect("first create should succeed");
        assert!(write_report_exclusive(&path, b"replacement").is_err());
        assert_eq!(
            fs::read(&path).expect("original report remains"),
            b"original"
        );
        fs::remove_dir_all(directory).expect("test directory cleanup");
    }

    #[test]
    fn racing_report_writers_cannot_overwrite_each_other() {
        let directory = temporary_report_directory();
        let path = directory.join("report.json");
        let barrier = Arc::new(Barrier::new(3));
        let writers = [b"writer-a".as_slice(), b"writer-b".as_slice()]
            .into_iter()
            .map(|bytes| {
                let path = path.clone();
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    write_report_exclusive(&path, bytes)
                })
            })
            .collect::<Vec<_>>();
        barrier.wait();
        let results = writers
            .into_iter()
            .map(|writer| writer.join().expect("report writer thread must finish"))
            .collect::<Vec<_>>();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        let stored = fs::read(&path).expect("one writer must create the report");
        assert!(stored == b"writer-a" || stored == b"writer-b");
        fs::remove_dir_all(directory).expect("test directory cleanup");
    }
}
