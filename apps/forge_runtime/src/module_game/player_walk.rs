//! Qualification-only scripted walk through the ordinary player controller.
//!
//! The probe never teleports or edits the player pose: it submits the same
//! [`PlayerControlCommand`](forge_engine::PlayerControlCommand) samples the
//! keyboard adapter submits, waits for the real KCC contacts, and records the
//! observed effective translation. Contacts are read from the last Rapier
//! `KinematicCharacterControllerOutput`, then attributed to an admitted module
//! placement by ancestor identity. It does not qualify native Unity simulation.
use super::manual::ModuleSourceGraph;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::prelude::*;
use bevy_rapier3d::prelude::{Collider, RapierContext, ReadRapierContext};
use forge_engine::{
    ManualPlacementProjection, PendingPlayerControlCommand, PlayerControlCommand,
    PlayerControllerSet, PlayerRuntimeSnapshot, amphibious_player::AmphibiousPlayerState,
    player_controller::PlayerRuntimeProfile,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::PI,
    fs,
    path::PathBuf,
};

const MAX_APPROACH_TICKS: u32 = 480;
const MAX_RETURN_TICKS: u32 = 480;
const RETURN_RADIUS_M: f32 = 1.5;
const TURN_TICKS: u32 = 18;
const SETTLE_TICKS: u32 = 24;
const WARMUP_TICKS: u32 = 120;
const CONTACT_MIN_PROGRESS_M: f32 = 0.001;
const CONTACT_BEFORE_CENTER_MARGIN_M: f32 = 0.05;
const CONSTRAINED_REDUCTION: f32 = 0.1;
const AIM_TOLERANCE_RADIANS: f32 = 0.02;

#[derive(Clone, Serialize)]
struct WalkTarget {
    entity: Entity,
    id: String,
    name: String,
    position: [f32; 3],
    collider_count: usize,
    collider_center: Option<[f32; 3]>,
}

#[derive(Default, Clone, Serialize)]
struct WalkRecord {
    id: String,
    name: String,
    placement_origin: [f32; 3],
    aim: [f32; 3],
    collider_count: usize,
    collider_center: Option<[f32; 3]>,
    placement_entity: String,
    approach_start: [f32; 3],
    final_position: [f32; 3],
    contact: bool,
    contact_ticks: u32,
    first_contact_distance_m: Option<f32>,
    contact_before_center: bool,
    max_forward_reduction: f32,
    approach_ticks: u32,
    final_center_distance_m: f32,
    deepest_contact_m: Option<f32>,
    grounded_at_rest: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Warmup,
    Turn,
    Approach,
    Return,
    Settle,
}

#[derive(Resource)]
struct WalkRun {
    report: PathBuf,
    targets: Vec<WalkTarget>,
    records: Vec<WalkRecord>,
    seen_contacts: BTreeSet<String>,
    index: usize,
    phase: Phase,
    phase_ticks: u32,
    warmup_ticks: u32,
    start: Vec3,
    contact_ticks: u32,
    first_contact_distance: Option<f32>,
    max_forward_reduction: f32,
    approach_ticks: u32,
    finished: bool,
}

impl WalkRun {
    fn new(report: PathBuf) -> Self {
        Self {
            report,
            targets: Vec::new(),
            records: Vec::new(),
            seen_contacts: BTreeSet::new(),
            index: 0,
            phase: Phase::Warmup,
            phase_ticks: 0,
            warmup_ticks: 0,
            start: Vec3::ZERO,
            contact_ticks: 0,
            first_contact_distance: None,
            max_forward_reduction: 0.0,
            approach_ticks: 0,
            finished: false,
        }
    }

    fn reset_target(&mut self) {
        self.phase_ticks = 0;
        self.contact_ticks = 0;
        self.first_contact_distance = None;
        self.max_forward_reduction = 0.0;
        self.approach_ticks = 0;
    }
}

pub(super) fn install(app: &mut App, report: PathBuf) {
    app.insert_resource(WalkRun::new(report))
        .add_systems(FixedUpdate, drive.before(PlayerControllerSet::Drive));
}

fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

fn horizontal(value: Vec3) -> Vec3 {
    Vec3::new(value.x, 0.0, value.z)
}

fn root_of(parents: &Query<&ChildOf>, roots: &Query<&ModuleSourceGraph>, entity: Entity) -> Option<Entity> {
    let mut current = entity;
    for _ in 0..64 {
        if roots.get(current).is_ok() {
            return Some(current);
        }
        current = parents.get(current).ok()?.parent();
    }
    None
}

#[allow(
    clippy::too_many_arguments,
    reason = "One ordered qualification driver over the shared controller"
)]
fn drive(
    mut run: ResMut<WalkRun>,
    player: Res<PlayerRuntimeSnapshot>,
    state: Res<AmphibiousPlayerState>,
    profile: Option<Res<PlayerRuntimeProfile>>,
    mut pending: ResMut<PendingPlayerControlCommand>,
    roots_query: Query<(Entity, &ManualPlacementProjection, &Visibility), With<ModuleSourceGraph>>,
    root_marker: Query<&ModuleSourceGraph>,
    parents: Query<&ChildOf>,
    players: Query<Entity, With<forge_engine::ForgePlayerCharacter>>,
    colliders: Query<(Entity, &GlobalTransform), With<Collider>>,
    rapier: ReadRapierContext,
    mut exit: MessageWriter<AppExit>,
) {
    if run.finished {
        return;
    }
    let sensitivity = profile
        .as_ref()
        .map(|profile| profile.0.camera.look_sensitivity_degrees_per_unit.to_radians())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or_else(|| 88.0_f32.to_radians());
    let contacts = state.kcc_contacts().to_vec();
    let now = player.player_position;
    let roots = roots_query.iter().count();
    let admitted = roots_query
        .iter()
        .filter(|(_, _, visibility)| **visibility != Visibility::Hidden)
        .map(|(entity, placement, _)| WalkTarget {
            entity,
            id: placement.0.id.to_string(),
            name: placement.0.name.clone(),
            position: {
                let translation = placement.0.transform.translation_m;
                [translation.x, translation.y, translation.z]
            },
            collider_count: 0,
            collider_center: None,
        })
        .collect::<Vec<_>>();

    if run.targets.is_empty() {
        if roots == 0 || admitted.len() != roots || !player.grounded {
            run.warmup_ticks = 0;
            pending.cancel_input();
            return;
        }
        let mut by_root: BTreeMap<Entity, Vec<Vec3>> = BTreeMap::new();
        for (entity, transform) in colliders.iter() {
            if let Some(root) = root_of(&parents, &root_marker, entity) {
                by_root.entry(root).or_default().push(transform.translation());
            }
        }
        run.targets = admitted
            .into_iter()
            .map(|mut target| {
                if let Some(points) = by_root.get(&target.entity) {
                    target.collider_count = points.len();
                    let sum = points.iter().copied().sum::<Vec3>();
                    let center = sum / points.len() as f32;
                    target.collider_center = Some([center.x, center.y, center.z]);
                }
                target
            })
            .collect();
        run.targets.sort_by(|left, right| left.id.cmp(&right.id));
        tracing::info!(
            placements = run.targets.len(),
            colliders = run.targets.iter().map(|target| target.collider_count).sum::<usize>(),
            "Placement walk probe admitted every source placement"
        );
    }
    if run.phase == Phase::Warmup {
        if !player.grounded {
            run.warmup_ticks = 0;
            return;
        }
        run.warmup_ticks += 1;
        if run.warmup_ticks < WARMUP_TICKS {
            return;
        }
        run.start = now;
        run.reset_target();
        run.phase = Phase::Turn;
        tracing::info!(targets = run.targets.len(), ?now, "Placement walk started");
    }

    let Some(target) = run.targets.get(run.index).cloned() else {
        run.finished = true;
        let report = WalkReport {
            schema: "forge.module-game.placement-walk.v1",
            scope: "real AmphibiousPlayerController KCC driven by PlayerControlCommand; contacts from KinematicCharacterControllerOutput; no teleport, no pose edit; native Unity simulation unqualified",
            placements: run.records.clone(),
            seen_contacts: run.seen_contacts.iter().cloned().collect(),
            summary: summarize(&run.records),
        };
        let summary = report.summary.clone();
        let written = serde_json::to_vec_pretty(&report)
            .map_err(|error| error.to_string())
            .and_then(|bytes| fs::write(&run.report, bytes).map_err(|error| error.to_string()));
        match written {
            Ok(()) => tracing::info!(
                report = %run.report.display(),
                ?summary,
                "Placement walk report written"
            ),
            Err(error) => {
                tracing::error!(%error, "Placement walk report write failed");
                exit.write(AppExit::error());
                return;
            }
        }
        if summary.passed {
            exit.write(AppExit::Success);
        } else {
            exit.write(AppExit::error());
        }
        return;
    };

    run.phase_ticks += 1;
    let aim = target
        .collider_center
        .map(Vec3::from_array)
        .unwrap_or(Vec3::from_array(target.position));
    let delta = horizontal(aim - now);
    let distance = delta.length();

    let face = |pending: &mut PendingPlayerControlCommand, delta: Vec3, yaw: f32| -> bool {
        let desired_yaw = (-delta.x).atan2(-delta.z);
        let error = wrap_angle(desired_yaw - yaw);
        if error.abs() > AIM_TOLERANCE_RADIANS {
            let _ = pending.submit(PlayerControlCommand {
                look_delta: Vec2::new(-error / sensitivity, 0.0),
                ..default()
            });
            return false;
        }
        true
    };

    match run.phase {
        Phase::Warmup => {}
        Phase::Turn => {
            let aimed = face(&mut pending, delta, player.camera_yaw_radians);
            if aimed || run.phase_ticks >= TURN_TICKS {
                run.reset_target();
                run.phase = Phase::Approach;
                run.start = now;
                if let Err(error) = pending.submit(PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..default()
                }) {
                    tracing::error!(%error, "placement walk command refused");
                }
            }
        }
        Phase::Approach => {
            run.approach_ticks += 1;
            let desired_h = horizontal(player.desired_translation);
            let effective_h = horizontal(player.effective_translation);
            let direction = horizontal(aim - now).normalize_or_zero();
            for (entity, _) in &contacts {
                if root_of(&parents, &root_marker, *entity) == Some(target.entity) {
                    if run.first_contact_distance.is_none() {
                        run.first_contact_distance = Some(distance);
                    }
                    run.contact_ticks += 1;
                    if let Ok((_, placement, _)) = roots_query.get(target.entity) {
                        run.seen_contacts.insert(placement.0.name.clone());
                    }
                    let desired_progress = desired_h.dot(direction);
                    if desired_progress >= CONTACT_MIN_PROGRESS_M {
                        let effective_progress = effective_h.dot(direction);
                        let reduction =
                            ((desired_progress - effective_progress) / desired_progress)
                                .clamp(0.0, 1.0);
                        run.max_forward_reduction = run.max_forward_reduction.max(reduction);
                    }
                    break;
                }
            }
            if run.approach_ticks >= MAX_APPROACH_TICKS {
                let deepest = deepest_contact(&rapier, &players);
                let approach_start = run.start.to_array();
                let contact = run.contact_ticks > 0;
                let contact_before_center = run
                    .first_contact_distance
                    .is_some_and(|value| value > CONTACT_BEFORE_CENTER_MARGIN_M);
                let record = WalkRecord {
                    id: target.id.clone(),
                    name: target.name.clone(),
                    placement_origin: target.position,
                    aim: aim.to_array(),
                    collider_count: target.collider_count,
                    collider_center: target.collider_center,
                    placement_entity: format!("{:?}", target.entity),
                    approach_start,
                    final_position: now.to_array(),
                    contact,
                    contact_ticks: run.contact_ticks,
                    first_contact_distance_m: run.first_contact_distance,
                    contact_before_center,
                    max_forward_reduction: run.max_forward_reduction,
                    approach_ticks: run.approach_ticks,
                    final_center_distance_m: distance,
                    deepest_contact_m: deepest,
                    grounded_at_rest: player.grounded,
                };
                run.records.push(record);
                tracing::info!(
                    name = %target.name,
                    contact,
                    contact_before_center,
                    reduction = run.max_forward_reduction,
                    ticks = run.approach_ticks,
                    "Placement walk target settled"
                );
                run.reset_target();
                run.phase = Phase::Return;
                if let Err(error) = pending.submit(PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..default()
                }) {
                    tracing::error!(%error, "placement walk return refused");
                }
                return;
            }
            if let Err(error) = pending.submit(PlayerControlCommand {
                move_axis: Vec2::new(0.0, 1.0),
                ..default()
            }) {
                tracing::error!(%error, "placement walk command refused");
            }
        }
        Phase::Return => {
            let center = Vec3::new(0.0, now.y, 0.0);
            let to_center = horizontal(center - now);
            let arrived = to_center.length() <= RETURN_RADIUS_M || run.phase_ticks >= MAX_RETURN_TICKS;
            if arrived {
                run.reset_target();
                run.phase = Phase::Settle;
                run.index += 1;
                if let Err(error) = pending.submit(PlayerControlCommand::default()) {
                    tracing::error!(%error, "placement walk idle refused");
                }
                return;
            }
            let aimed = face(&mut pending, to_center, player.camera_yaw_radians);
            if aimed {
                if let Err(error) = pending.submit(PlayerControlCommand {
                    move_axis: Vec2::new(0.0, 1.0),
                    ..default()
                }) {
                    tracing::error!(%error, "placement walk return refused");
                }
            }
        }
        Phase::Settle => {
            if run.phase_ticks >= SETTLE_TICKS {
                run.reset_target();
                run.phase = Phase::Turn;
            }
            if let Err(error) = pending.submit(PlayerControlCommand::default()) {
                tracing::error!(%error, "placement walk idle refused");
            }
        }
    }
}

/// Deepest signed contact on the player collider; negative means interpenetration.
fn deepest_contact(
    rapier: &ReadRapierContext,
    player: &Query<Entity, With<forge_engine::ForgePlayerCharacter>>,
) -> Option<f32> {
    let player = player.iter().next()?;
    let context: RapierContext = rapier.single().ok()?;
    context
        .contact_pairs_with(player)
        .filter_map(|pair| pair.find_deepest_contact().map(|(_, contact)| contact.dist()))
        .fold(None, |deepest: Option<f32>, distance| {
            Some(deepest.map_or(distance, |current| current.min(distance)))
        })
}

#[derive(Default, Clone, Debug, Serialize)]
struct WalkSummary {
    requested: usize,
    contacted: usize,
    constrained: usize,
    contact_before_center: usize,
    penetrated: usize,
    missed: Vec<String>,
    unconstrained: Vec<String>,
    tunneled: Vec<String>,
    passed: bool,
}

fn summarize(records: &[WalkRecord]) -> WalkSummary {
    let contacted = records.iter().filter(|record| record.contact).count();
    let constrained = records
        .iter()
        .filter(|record| record.max_forward_reduction >= CONSTRAINED_REDUCTION)
        .count();
    let contact_before_center = records
        .iter()
        .filter(|record| record.contact_before_center)
        .count();
    let penetrated = records
        .iter()
        .filter(|record| record.deepest_contact_m.is_some_and(|depth| depth < -0.001))
        .count();
    WalkSummary {
        requested: records.len(),
        contacted,
        constrained,
        contact_before_center,
        penetrated,
        missed: records
            .iter()
            .filter(|record| !record.contact)
            .map(|record| record.name.clone())
            .collect(),
        unconstrained: records
            .iter()
            .filter(|record| record.max_forward_reduction < CONSTRAINED_REDUCTION)
            .map(|record| record.name.clone())
            .collect(),
        tunneled: records
            .iter()
            .filter(|record| !record.contact_before_center)
            .map(|record| record.name.clone())
            .collect(),
        passed: !records.is_empty()
            && contacted == records.len()
            && constrained == records.len()
            && contact_before_center == records.len()
            && penetrated == 0,
    }
}

#[derive(Serialize)]
struct WalkReport {
    schema: &'static str,
    scope: &'static str,
    placements: Vec<WalkRecord>,
    seen_contacts: Vec<String>,
    summary: WalkSummary,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(
        name: &str,
        contact: bool,
        reduction: f32,
        before: bool,
        deepest: Option<f32>,
    ) -> WalkRecord {
        WalkRecord {
            id: name.into(),
            name: name.into(),
            contact,
            contact_ticks: u32::from(contact),
            max_forward_reduction: reduction,
            contact_before_center: before,
            deepest_contact_m: deepest,
            ..default()
        }
    }

    #[test]
    fn summary_requires_contact_constraint_and_no_tunneling() {
        let passed = summarize(&[
            record("a", true, 0.4, true, Some(0.0)),
            record("b", true, 0.1, true, None),
        ]);
        assert!(passed.passed);
        assert_eq!((passed.contacted, passed.constrained), (2, 2));

        let tunneled = summarize(&[
            record("a", true, 0.4, true, None),
            record("b", true, 0.4, false, None),
        ]);
        assert!(!tunneled.passed);
        assert_eq!(tunneled.tunneled, vec!["b".to_owned()]);

        let penetration = summarize(&[record("a", true, 0.4, true, Some(-0.002))]);
        assert!(!penetration.passed);
        assert_eq!(penetration.penetrated, 1);

        let missed = summarize(&[record("a", false, 0.0, false, None)]);
        assert!(!missed.passed);
        assert_eq!(missed.missed, vec!["a".to_owned()]);
    }

    #[test]
    fn angles_wrap_to_the_short_way_round() {
        assert!((wrap_angle(3.0 * PI) + PI).abs() < 1.0e-6);
        assert!((wrap_angle(-3.0 * PI) + PI).abs() < 1.0e-6);
        assert!((wrap_angle(0.25) - 0.25).abs() < 1.0e-6);
    }
}
