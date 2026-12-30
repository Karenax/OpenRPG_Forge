//! Opt-in, pinned application-level replay. No OS automation or direct state edits.
mod route;

use super::{CommandResult, NativeGameplayCommand, observations::ObservationSink};
use crate::{
    PendingPlayerControlCommand, PlayerControlCommand, PlayerRuntimeSnapshot,
    gameplay::GameplayRuntime, player_camera::PlayerCameraMode,
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use forge_core::{CommandId, ContentHash};
use forge_gameplay::{GameAction, GameRequest};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Instant};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    version: u32,
    source_hash: ContentHash,
    archive_hash: ContentHash,
    max_duration_s: u32,
    steps: Vec<Step>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    WaitReady {
        timeout_s: u32,
    },
    WaitTicks {
        ticks: u32,
        timeout_s: u32,
    },
    SetCamera {
        first_person: bool,
        timeout_s: u32,
    },
    Move {
        axis: [f32; 2],
        look_delta: [f32; 2],
        sprint: bool,
        jump: bool,
        ticks: u32,
        timeout_s: u32,
    },
    SwimVertical {
        direction: SwimDirection,
        ticks: u32,
        timeout_s: u32,
    },
    MoveTo {
        position_xz: [f32; 2],
        tolerance_m: f32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sprint: bool,
        timeout_s: u32,
    },
    Passage {
        door: forge_core::EntityId,
        expect: route::Expect,
        timeout_s: u32,
    },
    Action {
        action: GameAction,
        timeout_s: u32,
    },
    /// A qualification-only out-of-range request; never changes the game rules.
    RefusedDoorOutOfRange {
        door: forge_core::EntityId,
        timeout_s: u32,
    },
    Save {
        timeout_s: u32,
    },
    ResumeNextLaunch {
        allow_compatible_edits: bool,
        timeout_s: u32,
    },
    Capture {
        name: String,
        timeout_s: u32,
    },
    Menu {
        open: bool,
        timeout_s: u32,
    },
    GraphicsTier {
        tier: forge_project::VisualQualityTier,
        timeout_s: u32,
    },
    GraphicsMenu {
        open: bool,
        timeout_s: u32,
    },
    Exit,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum SwimDirection {
    Down,
    Up,
}

impl SwimDirection {
    const fn key(self) -> KeyCode {
        match self {
            Self::Down => KeyCode::KeyC,
            Self::Up => KeyCode::Space,
        }
    }

    const fn sampled(self, input: crate::amphibious_player::AmphibiousPlayerInput) -> bool {
        match self {
            Self::Down => input.descend,
            Self::Up => input.ascend,
        }
    }
}
impl Step {
    fn timeout(&self) -> u32 {
        match *self {
            Self::WaitReady { timeout_s }
            | Self::WaitTicks { timeout_s, .. }
            | Self::SetCamera { timeout_s, .. }
            | Self::Move { timeout_s, .. }
            | Self::SwimVertical { timeout_s, .. }
            | Self::MoveTo { timeout_s, .. }
            | Self::Passage { timeout_s, .. }
            | Self::Action { timeout_s, .. }
            | Self::RefusedDoorOutOfRange { timeout_s, .. }
            | Self::Save { timeout_s }
            | Self::ResumeNextLaunch { timeout_s, .. }
            | Self::Capture { timeout_s, .. }
            | Self::Menu { timeout_s, .. } => timeout_s,
            Self::GraphicsTier { timeout_s, .. } | Self::GraphicsMenu { timeout_s, .. } => {
                timeout_s
            }
            Self::Exit => 1,
        }
    }
}
#[derive(Resource)]
struct Scenario {
    plan: Plan,
    hash: ContentHash,
    output: PathBuf,
    started: Instant,
    step_started: Instant,
    step: usize,
    step_ticks: u32,
    motion_start_frame: Option<u32>,
    motion_start_tick: Option<u64>,
    motion_waiting_fixed_ticks: u32,
    motion_submitted_fixed_ticks: u32,
    motion_last_submitted_sequence: Option<u64>,
    submitted: bool,
    command_sequence: u64,
    expected_command: Option<NativeGameplayCommand>,
    expected_action: Option<CommandId>,
    expected_camera_sequence: Option<u64>,
    expected_graphics_sequence: Option<u64>,
    action_sequence: u64,
    captured: bool,
    finished: bool,
    sensitivity: f32,
    walk_speed: f32,
    braking: f32,
}

pub(super) fn install(app: &mut App) -> Result<(), String> {
    let Some(path) = std::env::var_os("FORGE_NATIVE_GAMEPLAY_SCENARIO_PATH") else {
        return Ok(());
    };
    let expected = std::env::var("FORGE_NATIVE_GAMEPLAY_SCENARIO_SHA256")
        .map_err(|_| "Scenario hash required")?
        .parse::<ContentHash>()
        .map_err(|e| e.to_string())?;
    let path = PathBuf::from(path);
    if path.metadata().map_err(|e| e.to_string())?.len() > 128 * 1024 {
        return Err("Scenario exceeds input quota".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if forge_core::bytes_sha256(&bytes) != expected {
        return Err("Scenario hash mismatch".into());
    }
    let leg = route::leg_index()?;
    let plan = route::select(&bytes, leg)?;
    let runtime = app.world().resource::<GameplayRuntime>();
    if runtime.session().source_hash() != plan.source_hash {
        return Err("Scenario source differs from native launch".into());
    }
    let markers_only = std::env::var_os("FORGE_NATIVE_GAMEPLAY_SCENARIO_MARKERS_ONLY")
        .is_some_and(|value| value == "1");
    let mut sink = app
        .world_mut()
        .get_resource_mut::<ObservationSink>()
        .ok_or("Scenario requires native observations")?;
    if !sink.matches_archive(plan.archive_hash) {
        return Err("Scenario archive differs from native launch".into());
    }
    if markers_only {
        if std::env::var_os("FORGE_GAME_VISUAL_CONTACTS").is_some_and(|value| value == "1") {
            return Err("Visual contact qualification requires frame observations".into());
        }
        sink.use_scenario_markers_only();
    }
    let output = PathBuf::from(
        std::env::var_os("FORGE_NATIVE_GAMEPLAY_OUTPUT_ROOT")
            .ok_or("Scenario output root required")?,
    )
    .canonicalize()
    .map_err(|e| e.to_string())?;
    let sensitivity = crate::player_controller::look_sensitivity_radians(app.world())?;
    let walk_speed = crate::player_controller::walk_speed_mps(app.world())?;
    let braking = crate::player_controller::braking_mps2(app.world())?;
    app.world_mut().resource_mut::<ObservationSink>().scenario(
        expected,
        0,
        "prepared",
        &serde_json::json!({"steps":plan.steps.len(),"max_duration_s":plan.max_duration_s,"leg":leg,
                           "frame_observations":!markers_only}),
    )?;
    let now = Instant::now();
    app.insert_resource(Scenario {
        plan,
        hash: expected,
        output,
        started: now,
        step_started: now,
        step: 0,
        step_ticks: 0,
        motion_start_frame: None,
        motion_start_tick: None,
        motion_waiting_fixed_ticks: 0,
        motion_submitted_fixed_ticks: 0,
        motion_last_submitted_sequence: None,
        submitted: false,
        command_sequence: 0,
        expected_command: None,
        expected_action: None,
        expected_camera_sequence: None,
        expected_graphics_sequence: None,
        action_sequence: 0,
        captured: false,
        finished: false,
        sensitivity,
        walk_speed,
        braking,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous());
    install_driver(app);
    Ok(())
}

fn install_driver(app: &mut App) {
    app.add_systems(
        PreUpdate,
        focus_swim_input
            .after(bevy::input::InputSystems)
            .before(crate::amphibious_player::AmphibiousInputSampleSet),
    );
    app.add_systems(
        FixedUpdate,
        drive
            .before(crate::PlayerControllerSet::Drive)
            .after(super::readiness),
    );
    app.add_systems(
        Last,
        (route::observe_handoff, finish_exit)
            .chain()
            .after(super::NativeScenarioEvidenceSet)
            .before(bevy::diagnostic::update_frame_count),
    );
}

fn focus_swim_input(
    scenario: Option<Res<Scenario>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut focus: ResMut<crate::PlayerInputFocus>,
) {
    let Some(scenario) = scenario else { return };
    if scenario.finished || !scenario.submitted {
        return;
    }
    if let Some(Step::SwimVertical { direction, .. }) = scenario.plan.steps.get(scenario.step)
        && keys.is_some_and(|keys| keys.pressed(direction.key()))
    {
        focus.0 = true;
    }
}

fn is_terminal(step: &Step) -> bool {
    matches!(
        step,
        Step::Exit
            | Step::Passage {
                expect: route::Expect::Cross,
                ..
            }
    )
}

fn validate(plan: &Plan) -> Result<(), String> {
    if plan.schema != "forge.native-gameplay.scenario"
        || plan.version != 1
        || !(1..=600).contains(&plan.max_duration_s)
        || plan.steps.is_empty()
        || plan.steps.len() > 128
        || !plan.steps.last().is_some_and(is_terminal)
    {
        return Err("Invalid bounded native scenario".into());
    }
    for (index, step) in plan.steps.iter().enumerate() {
        if !(1..=300).contains(&step.timeout())
            || is_terminal(step) && index + 1 != plan.steps.len()
        {
            return Err("Invalid scenario step budget".into());
        }
        match step {
            Step::Move {
                axis,
                look_delta,
                ticks,
                ..
            } if !Vec2::from_array(*axis).is_finite()
                || !Vec2::from_array(*look_delta).is_finite()
                || !(1..=36_000).contains(ticks) =>
            {
                return Err("Invalid scenario input".into());
            }
            Step::WaitTicks { ticks, .. } | Step::SwimVertical { ticks, .. }
                if !(1..=36_000).contains(ticks) =>
            {
                return Err("Invalid scenario tick budget".into());
            }
            Step::MoveTo {
                position_xz,
                tolerance_m,
                ..
            } if !Vec2::from_array(*position_xz).is_finite()
                || !tolerance_m.is_finite()
                || !(0.01..=2.0).contains(tolerance_m) =>
            {
                return Err("Invalid scenario destination".into());
            }
            Step::Capture { name, .. }
                if !std::path::Path::new(name)
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
                    || name.len() > 128
                    || name.starts_with('.')
                    || name.contains(['/', '\\', ':']) =>
            {
                return Err("Invalid scenario capture basename".into());
            }
            _ => (),
        }
    }
    Ok(())
}

#[allow(
    clippy::too_many_lines,
    reason = "The pinned replay executes one bounded typed step through the existing input and gameplay command paths"
)]
fn drive(world: &mut World) {
    world.resource_scope(|world, mut scenario: Mut<Scenario>| {
        if scenario.finished {
            return;
        }
        let result = execute_step(world, &mut scenario);
        match result {
            Ok(false) => (),
            Ok(true) => {
                let step = serde_json::to_value(&scenario.plan.steps[scenario.step])
                    .unwrap_or(serde_json::Value::Null);
                let timing = scenario_timing(world, &scenario);
                if let Err(error) = world.resource_mut::<ObservationSink>().scenario_timed(
                    scenario.hash,
                    scenario.step,
                    "completed",
                    &step,
                    Some(&timing),
                ) {
                    fail(world, &mut scenario, &error);
                    return;
                }
                scenario.step += 1;
                scenario.submitted = false;
                scenario.expected_command = None;
                scenario.expected_action = None;
                scenario.expected_camera_sequence = None;
                scenario.expected_graphics_sequence = None;
                scenario.step_ticks = 0;
                scenario.motion_start_frame = None;
                scenario.motion_start_tick = None;
                scenario.motion_waiting_fixed_ticks = 0;
                scenario.motion_submitted_fixed_ticks = 0;
                scenario.motion_last_submitted_sequence = None;
                scenario.captured = false;
                scenario.step_started = Instant::now();
                if scenario.step == scenario.plan.steps.len() {
                    scenario.finished = true;
                    world.write_message(bevy::app::AppExit::Success);
                }
            }
            Err(error) => fail(world, &mut scenario, &error),
        }
    });
}

/// Finish only after the host's observation of this same frame, so a later
/// `PostUpdate` publication cannot invalidate an already-recorded successful exit.
fn finish_exit(world: &mut World) {
    if !world.contains_resource::<Scenario>() {
        return;
    }
    world.resource_scope(|world, mut scenario: Mut<Scenario>| {
        if scenario.finished || !matches!(scenario.plan.steps.get(scenario.step), Some(Step::Exit))
        {
            return;
        }
        if scenario.started.elapsed().as_secs_f64() > f64::from(scenario.plan.max_duration_s)
            || scenario.step_started.elapsed().as_secs_f64() > f64::from(Step::Exit.timeout())
        {
            fail(
                world,
                &mut scenario,
                "Native scenario exit readiness deadline exceeded",
            );
            return;
        }
        let current_evidence = world
            .get_resource::<super::NativeScenarioProjection>()
            .is_none_or(|status| {
                status.ready
                    && world
                        .get_resource::<bevy::diagnostic::FrameCount>()
                        .is_some_and(|frame| frame.0 == status.frame)
            });
        let graphics_ready = world
            .get_resource::<super::NativeGraphicsStatus>()
            .is_none_or(|status| status.ready && status.error.is_none());
        if !current_evidence
            || !graphics_ready
            || !world.resource::<GameplayRuntime>().is_ready()
            || !installed_scene_dependencies_ready(world)
            || !crate::static_hlod::selection_is_ready(world)
        {
            return;
        }
        let step = serde_json::to_value(Step::Exit).unwrap_or(serde_json::Value::Null);
        if let Err(error) = world.resource_mut::<ObservationSink>().scenario(
            scenario.hash,
            scenario.step,
            "completed",
            &step,
        ) {
            fail(world, &mut scenario, &error);
            return;
        }
        scenario.step += 1;
        scenario.finished = true;
        world.write_message(bevy::app::AppExit::Success);
    });
}

fn release_swim_input(world: &mut World, scenario: &Scenario) {
    if !scenario.submitted {
        return;
    }
    let Some(Step::SwimVertical { direction, .. }) = scenario.plan.steps.get(scenario.step) else {
        return;
    };
    if let Some(mut keys) = world.get_resource_mut::<ButtonInput<KeyCode>>() {
        keys.release(direction.key());
    }
    if let Some(mut input) =
        world.get_resource_mut::<crate::amphibious_player::AmphibiousPlayerInput>()
    {
        match direction {
            SwimDirection::Down => input.descend = false,
            SwimDirection::Up => input.ascend = false,
        }
    }
}

fn fail(world: &mut World, scenario: &mut Scenario, error: &str) {
    scenario.finished = true;
    release_swim_input(world, scenario);
    world
        .resource_mut::<PendingPlayerControlCommand>()
        .cancel_input();
    let _ = world.resource_mut::<ObservationSink>().scenario(
        scenario.hash,
        scenario.step,
        "failed",
        &serde_json::json!({"error":error}),
    );
    tracing::error!(%error, step=scenario.step, "native gameplay scenario failed closed");
    world.write_message(bevy::app::AppExit::error());
}

#[allow(
    clippy::too_many_lines,
    reason = "One typed step dispatch never modifies gameplay state or physical observations"
)]
fn execute_step(world: &mut World, scenario: &mut Scenario) -> Result<bool, String> {
    if scenario.started.elapsed().as_secs_f64() > f64::from(scenario.plan.max_duration_s) {
        return Err("Native scenario overall deadline exceeded".into());
    }
    let step = scenario.plan.steps[scenario.step].clone();
    if scenario.step_started.elapsed().as_secs_f64() > f64::from(step.timeout()) {
        return Err("Native scenario step deadline exceeded".into());
    }
    world.resource_mut::<crate::PlayerInputFocus>().0 = true;
    if let Some(error) = world.resource::<GameplayRuntime>().error() {
        return Err(error.into());
    }
    match step {
        Step::WaitReady { .. } => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            Ok(world.resource::<GameplayRuntime>().is_ready()
                && installed_scene_dependencies_ready(world)
                && crate::static_hlod::selection_is_ready(world))
        }
        Step::Exit => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            // The final decision is made after the host's current-frame evidence.
            Ok(false)
        }
        Step::WaitTicks { ticks, .. } => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            if !world.resource::<GameplayRuntime>().is_ready() {
                return Ok(false);
            }
            scenario.step_ticks += 1;
            Ok(scenario.step_ticks >= ticks)
        }
        Step::SetCamera { first_person, .. } => {
            if !world.resource::<GameplayRuntime>().is_ready() {
                return Ok(false);
            }
            let mode = if first_person {
                PlayerCameraMode::FirstPerson
            } else {
                PlayerCameraMode::ThirdPerson
            };
            set_camera(world, scenario, mode)
        }
        Step::Move {
            axis,
            look_delta,
            sprint,
            jump,
            ticks,
            ..
        } => {
            observe_motion_start(world, scenario);
            if !world.resource::<GameplayRuntime>().is_ready() {
                scenario.motion_waiting_fixed_ticks =
                    scenario.motion_waiting_fixed_ticks.saturating_add(1);
                return Ok(false);
            }
            if scenario.step_ticks >= ticks {
                world
                    .resource_mut::<PendingPlayerControlCommand>()
                    .cancel_input();
                return Ok(true);
            }
            let command = PlayerControlCommand {
                move_axis: Vec2::from_array(axis),
                look_delta: if scenario.step_ticks == 0 {
                    Vec2::from_array(look_delta)
                } else {
                    Vec2::ZERO
                },
                sprint,
                jump: jump && scenario.step_ticks == 0,
                toggle_camera: false,
            };
            let sequence = submit_input(world, scenario, command)?;
            scenario.motion_submitted_fixed_ticks =
                scenario.motion_submitted_fixed_ticks.saturating_add(1);
            scenario.motion_last_submitted_sequence = Some(sequence);
            scenario.step_ticks += 1;
            Ok(false)
        }
        Step::SwimVertical {
            direction, ticks, ..
        } => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            if !world.contains_resource::<crate::amphibious_player::AmphibiousPlayerInput>()
                || !world.contains_resource::<ButtonInput<KeyCode>>()
            {
                return Err("Swim input requires the interactive amphibious controller".into());
            }
            if scenario.step_ticks >= ticks {
                release_swim_input(world, scenario);
                return Ok(true);
            }
            if !scenario.submitted {
                let keys = world.resource::<ButtonInput<KeyCode>>();
                let input = world.resource::<crate::amphibious_player::AmphibiousPlayerInput>();
                if [KeyCode::Space, KeyCode::KeyC, KeyCode::ControlLeft]
                    .into_iter()
                    .any(|key| keys.pressed(key))
                    || input.ascend
                    || input.descend
                    || input.control_descend
                {
                    return Err("Swim key is already held by another input".into());
                }
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(direction.key());
                scenario.submitted = true;
                world.resource_mut::<ObservationSink>().scenario(
                    scenario.hash,
                    scenario.step,
                    "input_submitted",
                    &serde_json::json!({"swim_direction": direction}),
                )?;
                return Ok(false);
            }
            let keys = world.resource::<ButtonInput<KeyCode>>();
            if !keys.pressed(direction.key())
                || [KeyCode::Space, KeyCode::KeyC, KeyCode::ControlLeft]
                    .into_iter()
                    .any(|key| key != direction.key() && keys.pressed(key))
            {
                return Err("Swim key changed during the scenario step".into());
            }
            if world.resource::<GameplayRuntime>().is_ready()
                && direction
                    .sampled(*world.resource::<crate::amphibious_player::AmphibiousPlayerInput>())
            {
                scenario.step_ticks += 1;
            }
            Ok(false)
        }
        Step::MoveTo {
            position_xz,
            tolerance_m,
            sprint,
            ..
        } => {
            observe_motion_start(world, scenario);
            if !world.resource::<GameplayRuntime>().is_ready() {
                scenario.motion_waiting_fixed_ticks =
                    scenario.motion_waiting_fixed_ticks.saturating_add(1);
                return Ok(false);
            }
            let player = world.resource::<PlayerRuntimeSnapshot>();
            let delta = Vec2::from_array(position_xz) - player.player_position.xz();
            if delta.length() <= tolerance_m {
                world
                    .resource_mut::<PendingPlayerControlCommand>()
                    .cancel_input();
                return Ok(true);
            }
            let yaw = (-delta.x).atan2(-delta.y);
            let turn = (yaw - player.camera_yaw_radians + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            let timestep = world.resource::<Time<Fixed>>().timestep().as_secs_f32();
            let near = delta.length()
                <= (player.horizontal_velocity.length_squared() / (2.0 * scenario.braking)
                    + scenario.walk_speed * timestep * 4.0)
                    .max(1.0);
            // The real controller normalizes non-zero axes. Near the target,
            // use one fixed-tick pulse then brake fully before the next pulse.
            let axis = move_to_axis(near, player.horizontal_velocity.length());
            let sequence = submit_input(
                world,
                scenario,
                PlayerControlCommand {
                    move_axis: axis,
                    look_delta: Vec2::new(-turn / scenario.sensitivity, 0.0),
                    sprint,
                    ..default()
                },
            )?;
            scenario.motion_submitted_fixed_ticks =
                scenario.motion_submitted_fixed_ticks.saturating_add(1);
            scenario.motion_last_submitted_sequence = Some(sequence);
            Ok(false)
        }
        Step::Passage { door, expect, .. } => route::drive(world, scenario, door, expect),
        Step::RefusedDoorOutOfRange { door, .. } => {
            let action = GameAction::SetDoor {
                object: door,
                open: true,
            };
            if !scenario.submitted {
                let runtime = world.resource::<GameplayRuntime>();
                if !runtime.is_ready() {
                    return Ok(false);
                }
                let state = runtime.session().state();
                let current = state
                    .objects
                    .get(&door)
                    .ok_or("Qualification door absent")?;
                if current.open || current.destroyed || current.in_motion {
                    return Err("Qualification requires a closed, intact stationary door".into());
                }
                scenario.action_sequence = state.sequence;
                send_command(world, scenario, NativeGameplayCommand::Action(action))?;
                return Ok(false);
            }
            check_refused_door(world, scenario, door)
        }
        Step::Action { action, .. } => {
            if !scenario.submitted {
                if !world.resource::<GameplayRuntime>().is_ready() {
                    return Ok(false);
                }
                scenario.action_sequence = world
                    .resource::<GameplayRuntime>()
                    .session()
                    .state()
                    .sequence;
                send_command(
                    world,
                    scenario,
                    NativeGameplayCommand::Action(action.clone()),
                )?;
                return Ok(false);
            }
            check_action(world, scenario, &action)
        }
        Step::Save { .. } => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            if !scenario.submitted {
                let runtime = world.resource::<GameplayRuntime>();
                let storage = world.resource::<super::storage::GameStorage>();
                if !checkpoint_ready(runtime, storage.linked().is_some(), storage.blocked()) {
                    return Ok(false);
                }
                send_command(world, scenario, NativeGameplayCommand::Save)?;
                return Ok(false);
            }
            if !check_command(world, scenario)? {
                return Ok(false);
            }
            let saved = world
                .resource::<super::storage::GameStorage>()
                .copy_committed_save(&scenario.output)?;
            world.resource_mut::<ObservationSink>().scenario(
                scenario.hash,
                scenario.step,
                "save_copied",
                &saved,
            )?;
            Ok(true)
        }
        Step::ResumeNextLaunch {
            allow_compatible_edits,
            ..
        } => {
            if !scenario.submitted {
                send_command(
                    world,
                    scenario,
                    NativeGameplayCommand::ResumeNextLaunch {
                        allow_compatible_edits,
                    },
                )?;
                return Ok(false);
            }
            check_command(world, scenario)
        }
        Step::Capture { name, .. } => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            let path = scenario.output.join(&name);
            if !scenario.submitted {
                if !installed_scene_dependencies_ready(world)
                    || !crate::static_hlod::selection_is_ready(world)
                {
                    return Ok(false);
                }
                if path.exists() {
                    return Err("Scenario capture already exists".into());
                }
                if let Some(frame) = world
                    .get_resource::<bevy::diagnostic::FrameCount>()
                    .map(|frame| frame.0)
                {
                    world.insert_resource(crate::ScenarioCaptureMarker {
                        frame,
                        step: scenario.step,
                        name: name.clone(),
                        scenario_hash: scenario.hash,
                    });
                }
                world
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path.clone()))
                    .observe(
                        |_: On<ScreenshotCaptured>, mut scenario: ResMut<Scenario>| {
                            scenario.captured = true;
                        },
                    );
                scenario.submitted = true;
                return Ok(false);
            }
            if !scenario.captured {
                return Ok(false);
            }
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            if bytes.len() < 32 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Native screenshot export is invalid".into());
            }
            Ok(true)
        }
        Step::GraphicsTier { tier, .. } => {
            let status = world
                .get_resource::<super::NativeGraphicsStatus>()
                .ok_or("This host has no graphics controller")?;
            if scenario.submitted {
                let expected = scenario
                    .expected_graphics_sequence
                    .ok_or("Graphics request identity absent")?;
                if status.request_sequence < expected {
                    return Ok(false);
                }
                if status.request_sequence != expected {
                    return Err("The graphics request was replaced during qualification".into());
                }
                if let Some(error) = &status.error {
                    return Err(format!("Graphics settings failed: {error}"));
                }
                return Ok(status.ready
                    && status.requested == tier
                    && status.applied == Some(tier)
                    && status.persisted == Some(tier));
            }
            scenario.expected_graphics_sequence = Some(
                status
                    .request_sequence
                    .checked_add(1)
                    .ok_or("Graphics request identity overflow")?,
            );
            world.write_message(super::NativeGraphicsCommand(tier));
            scenario.submitted = true;
            Ok(false)
        }
        Step::GraphicsMenu { open, .. } => {
            let status = world
                .get_resource::<super::NativeGraphicsStatus>()
                .ok_or("This host has no graphics controls")?;
            if status.menu_open == open {
                if scenario.submitted {
                    world
                        .resource_mut::<ButtonInput<KeyCode>>()
                        .release(KeyCode::F2);
                }
                return Ok(true);
            }
            if !scenario.submitted {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::F2);
                scenario.submitted = true;
            }
            Ok(false)
        }
        Step::Menu { open, .. } => {
            world
                .resource_mut::<PendingPlayerControlCommand>()
                .cancel_input();
            if world.resource::<super::NativeGameplayUi>().is_open() == open {
                if scenario.submitted {
                    world
                        .resource_mut::<ButtonInput<KeyCode>>()
                        .release(KeyCode::KeyG);
                }
                return Ok(true);
            }
            if !open
                && world
                    .resource::<super::NativeGameplayUi>()
                    .recovery
                    .is_some()
            {
                return Err(
                    "A refused resume requires an explicit recovery choice before closing its menu"
                        .into(),
                );
            }
            if !scenario.submitted {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::KeyG);
                scenario.submitted = true;
            }
            Ok(false)
        }
    }
}

fn installed_scene_dependencies_ready(world: &World) -> bool {
    world
        .get_resource::<crate::source_environment::host::Status>()
        .is_none_or(|environment| environment.ready && environment.error.is_none())
        && (!world.contains_resource::<crate::VegetationPrototypeRuntimeStatus>()
            || crate::governed_forest_runtime_status(world).ready)
}

fn move_to_axis(near: bool, speed: f32) -> Vec2 {
    if near && speed > 0.01 {
        Vec2::ZERO
    } else {
        Vec2::Y
    }
}
// A linked resident with transferred inventory is deliberately not a valid
// standalone save. The real linked Save still performs all ledger validation.
fn checkpoint_ready(runtime: &GameplayRuntime, linked: bool, blocked: bool) -> bool {
    if blocked {
        return false;
    }
    if !linked {
        return runtime.save_bytes().is_ok();
    }
    let state = runtime.session().state();
    runtime.ensure_checkpoint_ready().is_ok()
        && !state.requires_physics_revalidation
        && !state.objects.values().any(|object| object.in_motion)
}

fn send_command(
    world: &mut World,
    scenario: &mut Scenario,
    command: NativeGameplayCommand,
) -> Result<(), String> {
    scenario.expected_action = match &command {
        NativeGameplayCommand::Action(action) => Some(
            super::request_for_action(world.resource::<GameplayRuntime>(), action.clone())?
                .command_id,
        ),
        _ => None,
    };
    scenario.expected_command = Some(command.clone());
    scenario.command_sequence = world.resource::<CommandResult>().sequence;
    scenario.submitted = true;
    world.write_message(command);
    Ok(())
}
fn check_command(world: &World, scenario: &Scenario) -> Result<bool, String> {
    let result = world.resource::<CommandResult>();
    if result.sequence <= scenario.command_sequence {
        return Ok(false);
    }
    if result.sequence != scenario.command_sequence.saturating_add(1) {
        return Err("A concurrent command cannot acknowledge this scenario step".into());
    }
    match result.last.as_ref() {
        Some((command, result)) if scenario.expected_command.as_ref() == Some(command) => {
            result.as_ref().map(|()| true).map_err(Clone::clone)
        }
        Some(_) => Err("A concurrent command cannot acknowledge this scenario step".into()),
        None => Ok(false),
    }
}
fn check_action(world: &World, scenario: &Scenario, action: &GameAction) -> Result<bool, String> {
    if !check_command(world, scenario)? {
        return Ok(false);
    }
    let runtime = world.resource::<GameplayRuntime>();
    let matches = |request: &GameRequest| {
        Some(request.command_id) == scenario.expected_action
            && request.expected_sequence == scenario.action_sequence
            && request.actor == runtime.session().document().player
            && &request.action == action
    };
    if let Some((request, completion)) = world.resource::<CommandResult>().completed_action.as_ref()
        && matches(request)
    {
        completion.as_ref().map_err(Clone::clone)?;
    }
    Ok(action_receipt_matches(
        runtime.session(),
        scenario.action_sequence,
        matches,
    ))
}

fn check_refused_door(
    world: &World,
    scenario: &Scenario,
    door: forge_core::EntityId,
) -> Result<bool, String> {
    if !check_command(world, scenario)? {
        return Ok(false);
    }
    let runtime = world.resource::<GameplayRuntime>();
    let Some((request, result)) = world.resource::<CommandResult>().completed_action.as_ref()
    else {
        return Ok(false);
    };
    if Some(request.command_id) != scenario.expected_action
        || request.expected_sequence != scenario.action_sequence
        || request.actor != runtime.session().document().player
        || request.action
            != (GameAction::SetDoor {
                object: door,
                open: true,
            })
    {
        return Err("Qualification refusal belongs to another request".into());
    }
    if result.as_ref().err().map(String::as_str) != Some("action refused: target out of range") {
        return Err("Qualification expected the actual out-of-range refusal".into());
    }
    let state = runtime.session().state();
    let current = state
        .objects
        .get(&door)
        .ok_or("Qualification door absent")?;
    if state.sequence != scenario.action_sequence
        || current.open
        || current.destroyed
        || current.in_motion
    {
        return Err("Qualification refusal changed the door or action sequence".into());
    }
    Ok(true)
}

fn action_receipt_matches(
    session: &forge_gameplay::GameSession,
    base: u64,
    matches: impl Fn(&GameRequest) -> bool,
) -> bool {
    let Some((last, previous)) = session.state().receipts.split_last() else {
        return false;
    };
    let expected = |receipt: &forge_gameplay::GameReceipt| {
        receipt.sequence.checked_sub(1) == Some(base) && matches(&receipt.request)
    };
    // Skipping can synchronously commit a second receipt. Only look one
    // entry back, and only for the exact finale caused by that termination.
    expected(last)
        || previous.last().is_some_and(|skip| {
            expected(skip)
                && matches!(skip.request.action, GameAction::SkipCinematic)
                && last.sequence.checked_sub(1) == Some(skip.sequence)
                && !session.finale_events(&skip.events).is_empty()
        })
}
fn set_camera(
    world: &mut World,
    scenario: &mut Scenario,
    mode: PlayerCameraMode,
) -> Result<bool, String> {
    let snapshot = world
        .get_resource::<PlayerRuntimeSnapshot>()
        .ok_or("Scenario camera requires a player controller")?;
    if let Some(sequence) = scenario.expected_camera_sequence {
        if snapshot
            .last_applied_sequence
            .is_none_or(|applied| applied < sequence)
        {
            return Ok(false);
        }
        return if snapshot.camera_mode == mode {
            Ok(true)
        } else {
            Err("Player controller acknowledged the camera command without applying the requested mode".into())
        };
    }
    if snapshot.camera_mode == mode {
        return Ok(true);
    }
    let sequence = submit_input(
        world,
        scenario,
        PlayerControlCommand {
            toggle_camera: true,
            ..default()
        },
    )?;
    scenario.expected_camera_sequence = Some(sequence);
    Ok(false)
}

fn observe_motion_start(world: &World, scenario: &mut Scenario) {
    if scenario.motion_start_tick.is_none() {
        scenario.motion_start_frame = world
            .get_resource::<bevy::diagnostic::FrameCount>()
            .map(|frame| frame.0);
        scenario.motion_start_tick =
            Some(world.resource::<GameplayRuntime>().session().state().tick);
    }
}

fn scenario_timing(world: &World, scenario: &Scenario) -> serde_json::Value {
    serde_json::json!({
        "frame": world.get_resource::<bevy::diagnostic::FrameCount>().map(|frame| frame.0),
        "game_tick": world.resource::<GameplayRuntime>().session().state().tick,
        "motion_start_frame": scenario.motion_start_frame,
        "motion_start_tick": scenario.motion_start_tick,
        "motion_waiting_fixed_ticks": scenario.motion_waiting_fixed_ticks,
        "motion_submitted_fixed_ticks": scenario.motion_submitted_fixed_ticks,
        "motion_last_submitted_sequence": scenario.motion_last_submitted_sequence,
        "last_applied_sequence": world.get_resource::<PlayerRuntimeSnapshot>().and_then(|snapshot| snapshot.last_applied_sequence),
    })
}

fn submit_input(
    world: &mut World,
    scenario: &mut Scenario,
    command: PlayerControlCommand,
) -> Result<u64, String> {
    let submitted = world
        .resource_mut::<PendingPlayerControlCommand>()
        .submit(command)
        .map_err(|e| e.to_string())?;
    if !scenario.submitted {
        let timing = scenario_timing(world, scenario);
        world.resource_mut::<ObservationSink>().scenario_timed(scenario.hash, scenario.step, "input_submitted", &serde_json::json!({"submitted_sequence":submitted,"move_axis":command.move_axis.to_array(),"look_delta":command.look_delta.to_array()}), Some(&timing))?;
        scenario.submitted = true;
    }
    Ok(submitted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_gameplay::{ActionObservation, ObjectKind};

    fn exit_app(
        directory: &super::super::tests::Directory,
        player_ready: bool,
        projection_ready: bool,
    ) -> (App, PathBuf, PathBuf) {
        let (zone, document) = super::super::tests::fixture();
        let source = zone.head().content_hash().unwrap();
        let archive = forge_core::bytes_sha256(&zone.archive_bytes().unwrap());
        let functional = document.functional_hash().unwrap();
        let action = GameAction::Push {
            object: document.objects[0].id,
            impulse: forge_core::Vec3::new(0.0, 0.0, 1.0),
        };
        let storage = super::super::storage::GameStorage::open(&directory.root, &document).unwrap();
        let mut runtime = GameplayRuntime::new(document, source, None, false).unwrap();
        // Reproduce the preceding fixed tick's readiness, not the current one.
        runtime.set_enabled(true);
        let observation_path = directory.root.join("observations.jsonl");
        let report_path = directory.root.join("game-report.json");
        let mut observations =
            ObservationSink::new(&observation_path, source, archive, functional).unwrap();
        observations.boot(&runtime, false, None, None).unwrap();
        let report =
            super::super::report::ReportSink::new(&report_path, source, archive, functional)
                .unwrap();
        let mut scenario = action_scenario(&action);
        scenario.plan.source_hash = source;
        scenario.plan.archive_hash = archive;
        scenario.plan.steps = vec![Step::Exit];
        scenario.output.clone_from(&directory.root);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_micros(15_625),
            ))
            .insert_resource(runtime)
            .insert_resource(storage)
            .insert_resource(observations)
            .insert_resource(super::super::NativeGameplayUi {
                open: false,
                feedback: String::new(),
                last_view: None,
                recovery: None,
            })
            .insert_resource(crate::PlayerSimulationReady(player_ready))
            .insert_resource(crate::gameplay::GameplayProjectionStatus {
                ready: projection_ready,
            })
            .insert_resource(crate::PlayerInputFocus(true))
            .init_resource::<PendingPlayerControlCommand>()
            .init_resource::<CommandResult>()
            .add_message::<bevy::app::AppExit>();
        // Initialize the injected clock before installing the scenario.
        app.update();
        app.insert_resource(scenario)
            .add_systems(FixedUpdate, super::super::readiness);
        install_driver(&mut app);
        super::super::install_exit_observers(&mut app, Some(report));
        (app, observation_path, report_path)
    }

    fn assert_exit_waits_for_current_readiness(player_ready: bool, projection_ready: bool) {
        let directory = super::super::tests::Directory::new();
        let (mut app, observation_path, report_path) =
            exit_app(&directory, player_ready, projection_ready);
        assert!(app.world().resource::<GameplayRuntime>().is_ready());
        assert_eq!(
            app.world().resource::<Scenario>().plan.steps[0].timeout(),
            1
        );
        app.update();
        assert!(!app.world().resource::<GameplayRuntime>().is_ready());
        assert!(app.should_exit().is_none());
        assert_eq!(app.world().resource::<Scenario>().step, 0);
        assert!(!app.world().resource::<Scenario>().finished);
        assert!(std::fs::read(&report_path).unwrap().is_empty());

        app.world_mut()
            .resource_mut::<crate::PlayerSimulationReady>()
            .0 = true;
        app.world_mut()
            .resource_mut::<crate::gameplay::GameplayProjectionStatus>()
            .ready = true;
        app.update();
        assert_eq!(app.should_exit(), Some(bevy::app::AppExit::Success));
        assert!(app.world().resource::<Scenario>().finished);
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&report_path).unwrap()).unwrap();
        let observations = std::fs::read_to_string(observation_path).unwrap();
        let terminal: serde_json::Value =
            serde_json::from_str(observations.lines().last().unwrap()).unwrap();
        assert_eq!(report["ready"], true);
        assert_eq!(report["exit_success"], true);
        assert_eq!(terminal["kind"], "exit");
        assert_eq!(terminal["exit_success"], true);
        assert_eq!(report["pid"], std::process::id());
        assert_eq!(report["tick"], terminal["tick"]);
        assert_eq!(report["sequence"], terminal["sequence"]);
        assert_eq!(report["simulation_error"], serde_json::Value::Null);
    }

    #[test]
    fn required_species_block_both_scenario_capture_and_exit_without_gpu_evidence() {
        let directory = super::super::tests::Directory::new();
        let (mut app, _, _) = exit_app(&directory, true, true);
        app.insert_resource(crate::VegetationPrototypeRuntimeStatus::default());
        app.update();
        assert!(app.should_exit().is_none());
        assert!(!app.world().resource::<Scenario>().finished);
        app.world_mut().resource_mut::<Scenario>().plan.steps = vec![
            Step::Capture {
                name: "blocked.png".into(),
                timeout_s: 30,
            },
            Step::Exit,
        ];
        app.update();
        assert!(!app.world().resource::<Scenario>().submitted);
        assert!(!directory.root.join("blocked.png").exists());
        app.world_mut()
            .remove_resource::<crate::VegetationPrototypeRuntimeStatus>();
        app.world_mut().resource_mut::<Scenario>().plan.steps = vec![Step::Exit];
        app.update();
        assert_eq!(app.should_exit(), Some(bevy::app::AppExit::Success));
    }

    #[test]
    fn native_exit_waits_for_current_projection_readiness() {
        assert_exit_waits_for_current_readiness(true, false);
    }

    #[test]
    fn native_exit_waits_for_current_player_readiness() {
        assert_exit_waits_for_current_readiness(false, true);
    }

    #[test]
    fn scenario_exit_waits_for_the_current_host_observation_after_fixed_update() {
        let directory = super::super::tests::Directory::new();
        let (mut app, observation_path, _) = exit_app(&directory, true, true);
        app.insert_resource(bevy::diagnostic::FrameCount(20));
        app.insert_resource(super::super::NativeScenarioProjection {
            frame: 20,
            ready: false,
        });
        app.update();
        assert!(app.should_exit().is_none());
        assert!(!app.world().resource::<Scenario>().finished);
        let current = app.world().resource::<bevy::diagnostic::FrameCount>().0;
        *app.world_mut()
            .resource_mut::<super::super::NativeScenarioProjection>() =
            super::super::NativeScenarioProjection {
                frame: current.saturating_sub(1),
                ready: true,
            };
        app.update();
        assert!(
            app.should_exit().is_none(),
            "a stale ready observation cannot finish the replay"
        );
        let current = app.world().resource::<bevy::diagnostic::FrameCount>().0;
        *app.world_mut()
            .resource_mut::<super::super::NativeScenarioProjection>() =
            super::super::NativeScenarioProjection {
                frame: current,
                ready: true,
            };
        app.update();
        assert_eq!(app.should_exit(), Some(bevy::app::AppExit::Success));
        let lines = std::fs::read_to_string(observation_path).unwrap();
        assert_eq!(
            lines
                .lines()
                .filter(|line| line.contains("\"status\":\"completed\""))
                .count(),
            1
        );
    }

    #[test]
    fn native_exit_readiness_deadline_remains_a_failure() {
        let directory = super::super::tests::Directory::new();
        let (mut app, observation_path, report_path) = exit_app(&directory, true, false);
        app.world_mut().resource_mut::<Scenario>().step_started = Instant::now()
            .checked_sub(std::time::Duration::from_secs(2))
            .unwrap();
        app.update();
        assert!(matches!(
            app.should_exit(),
            Some(bevy::app::AppExit::Error(_))
        ));
        assert!(app.world().resource::<Scenario>().finished);
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(report_path).unwrap()).unwrap();
        assert_eq!(report["exit_success"], false);
        let observations = std::fs::read_to_string(observation_path).unwrap();
        assert!(observations.lines().any(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            row["kind"] == "scenario"
                && row["status"] == "failed"
                && row["detail"]["error"] == "Native scenario step deadline exceeded"
        }));
    }

    pub(super) fn action_scenario(action: &GameAction) -> Scenario {
        let now = Instant::now();
        Scenario {
            plan: Plan {
                schema: "forge.native-gameplay.scenario".into(),
                version: 1,
                source_hash: ContentHash::from_bytes([4; 32]),
                archive_hash: ContentHash::from_bytes([4; 32]),
                max_duration_s: 60,
                steps: vec![
                    Step::Action {
                        action: action.clone(),
                        timeout_s: 10,
                    },
                    Step::Exit,
                ],
            },
            hash: ContentHash::from_bytes([3; 32]),
            output: PathBuf::new(),
            started: now,
            step_started: now,
            step: 0,
            step_ticks: 0,
            motion_start_frame: None,
            motion_start_tick: None,
            motion_waiting_fixed_ticks: 0,
            motion_submitted_fixed_ticks: 0,
            motion_last_submitted_sequence: None,
            submitted: false,
            command_sequence: 0,
            expected_command: None,
            expected_action: None,
            expected_camera_sequence: None,
            expected_graphics_sequence: None,
            action_sequence: 0,
            captured: false,
            finished: false,
            sensitivity: 0.01,
            walk_speed: 3.0,
            braking: 12.0,
        }
    }

    fn action_app(directory: &super::super::tests::Directory) -> (App, Scenario, GameAction) {
        let (_, mut document) = super::super::tests::fixture();
        let object = document.objects[0].id;
        document.objects[0].kind = ObjectKind::Prop;
        document.objects[0].physics.mass_kg = 1.0;
        document.objects[0].physics.pushable = true;
        let storage = super::super::storage::GameStorage::open(&directory.root, &document).unwrap();
        let mut runtime =
            GameplayRuntime::new(document, ContentHash::from_bytes([4; 32]), None, false).unwrap();
        runtime.set_enabled(true);
        let mut app = App::new();
        app.insert_resource(runtime)
            .insert_resource(storage)
            .insert_resource(super::super::NativeGameplayUi {
                open: false,
                feedback: String::new(),
                last_view: None,
                recovery: None,
            })
            .init_resource::<CommandResult>()
            .add_message::<NativeGameplayCommand>()
            .add_message::<bevy::app::AppExit>()
            .add_systems(Update, super::super::process_commands);
        let action = GameAction::Push {
            object,
            impulse: forge_core::Vec3::new(0.0, 0.0, 1.0),
        };
        let mut scenario = action_scenario(&action);
        send_command(
            app.world_mut(),
            &mut scenario,
            NativeGameplayCommand::Action(action.clone()),
        )
        .unwrap();
        (app, scenario, action)
    }

    // Exercise the real domain refusal/receipt; only the adapter observation is
    // supplied by this unit fixture. No qualification observation is fabricated.
    fn resolve_queued_action(
        app: &mut App,
        confirmed_contact: bool,
    ) -> (GameRequest, Result<(), String>) {
        let mut runtime = app.world_mut().resource_mut::<GameplayRuntime>();
        let request = runtime.pending.pop_front().unwrap();
        let before = runtime.session.state().clone();
        let document = runtime.session.document().clone();
        let result = runtime.session.execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                confirmed_contact,
                water_contact: false,
            },
        );
        match &result {
            Ok(receipt) => runtime.acknowledge_action(receipt.sequence, true),
            Err(error) => runtime.report_interaction_error(error.to_string()),
        }
        if result.is_err() {
            assert_eq!(runtime.session.state(), &before);
        }
        assert_eq!(runtime.session.document(), &document);
        (
            request,
            result.map(|_| ()).map_err(|error| error.to_string()),
        )
    }

    #[test]
    fn distant_door_refusal_is_real_and_bound_to_the_exact_request() {
        let directory = super::super::tests::Directory::new();
        let (_, mut document) = super::super::tests::fixture();
        document.actors[0].position.z = -9.0;
        let door = document.objects[0].id;
        let storage = super::super::storage::GameStorage::open(&directory.root, &document).unwrap();
        let mut runtime =
            GameplayRuntime::new(document, ContentHash::from_bytes([4; 32]), None, false).unwrap();
        runtime.set_enabled(true);
        let mut app = App::new();
        app.insert_resource(runtime)
            .insert_resource(storage)
            .insert_resource(super::super::NativeGameplayUi {
                open: false,
                feedback: String::new(),
                last_view: None,
                recovery: None,
            })
            .init_resource::<CommandResult>()
            .add_message::<NativeGameplayCommand>()
            .add_message::<bevy::app::AppExit>()
            .add_systems(Update, super::super::process_commands);
        let action = GameAction::SetDoor {
            object: door,
            open: true,
        };
        let mut scenario = action_scenario(&action);
        send_command(
            app.world_mut(),
            &mut scenario,
            NativeGameplayCommand::Action(action.clone()),
        )
        .unwrap();
        app.update();
        assert_eq!(check_refused_door(app.world(), &scenario, door), Ok(false));
        let (_, refusal) = resolve_queued_action(&mut app, false);
        assert_eq!(refusal.unwrap_err(), "action refused: target out of range");
        app.update();
        assert_eq!(check_refused_door(app.world(), &scenario, door), Ok(true));
        let other = forge_core::EntityId::deterministic("different-door");
        assert!(check_refused_door(app.world(), &scenario, other).is_err());
        {
            let mut command_result = app.world_mut().resource_mut::<CommandResult>();
            command_result.completed_action.as_mut().unwrap().1 = Ok(());
        }
        assert!(check_refused_door(app.world(), &scenario, door).is_err());
    }

    #[test]
    fn door_occlusion_is_not_misreported_as_range_refusal() {
        let (_, document) = super::super::tests::fixture();
        let source = ContentHash::from_bytes([4; 32]);
        let mut game = forge_gameplay::GameSession::new(document.clone(), source).unwrap();
        let before = game.state().clone();
        let request = GameRequest {
            command_id: CommandId::deterministic("qualification/occlusion"),
            expected_sequence: before.sequence,
            actor: document.player,
            action: GameAction::SetDoor {
                object: document.objects[0].id,
                open: true,
            },
        };
        let error = game
            .execute(&request, ActionObservation::default())
            .unwrap_err();
        assert_eq!(error.to_string(), "action refused: target is occluded");
        assert_eq!(&before, game.state());
    }

    #[test]
    fn native_scenario_action_pending_ignores_historical_errors() {
        let directory = super::super::tests::Directory::new();
        let (mut app, scenario, action) = action_app(&directory);
        assert_eq!(check_action(app.world(), &scenario, &action), Ok(false));
        app.update();
        app.world_mut().resource_mut::<CommandResult>().last_error =
            Some("an earlier unrelated command failed".into());
        assert!(
            app.world()
                .resource::<GameplayRuntime>()
                .has_queued_actions()
        );
        assert!(
            app.world()
                .resource::<CommandResult>()
                .completed_action
                .is_none()
        );
        assert_eq!(check_action(app.world(), &scenario, &action), Ok(false));
    }

    #[test]
    fn native_scenario_action_refusal_is_exact_and_preserves_state() {
        let directory = super::super::tests::Directory::new();
        let (mut app, scenario, action) = action_app(&directory);
        app.update();
        let completion = resolve_queued_action(&mut app, false);
        assert!(
            completion
                .1
                .as_ref()
                .unwrap_err()
                .contains("confirmed contact")
        );
        app.update();
        assert_eq!(
            app.world()
                .resource::<CommandResult>()
                .completed_action
                .as_ref(),
            Some(&completion)
        );
        assert_eq!(
            check_action(app.world(), &scenario, &action),
            completion.1.map(|()| true)
        );
    }

    #[test]
    fn native_scenario_action_ignores_stale_or_foreign_completions() {
        let directory = super::super::tests::Directory::new();
        let (mut app, scenario, action) = action_app(&directory);
        app.update();
        let (request, rejection) = resolve_queued_action(&mut app, false);
        app.update();
        let mut foreign = vec![request.clone(); 4];
        foreign[0].command_id = CommandId::deterministic("native/foreign-action");
        foreign[1].expected_sequence += 1;
        foreign[2].actor = forge_core::EntityId::deterministic("native/foreign-actor");
        foreign[3].action = GameAction::Throw {
            object: match &action {
                GameAction::Push { object, .. } => *object,
                _ => unreachable!(),
            },
            impulse: forge_core::Vec3::new(0.0, 0.0, 1.0),
        };
        for request in foreign {
            app.world_mut()
                .resource_mut::<CommandResult>()
                .completed_action = Some((request, rejection.clone()));
            assert_eq!(check_action(app.world(), &scenario, &action), Ok(false));
        }
        app.world_mut()
            .resource_mut::<CommandResult>()
            .completed_action = Some((request, rejection.clone()));
        assert_eq!(
            check_action(app.world(), &scenario, &action),
            rejection.map(|()| true)
        );
    }

    #[test]
    fn native_scenario_action_retry_clears_the_same_id_rejection() {
        let directory = super::super::tests::Directory::new();
        let (mut app, scenario, action) = action_app(&directory);
        app.update();
        let (first, rejection) = resolve_queued_action(&mut app, false);
        app.update();
        assert_eq!(
            check_action(app.world(), &scenario, &action),
            rejection.map(|()| true)
        );
        let mut retry = action_scenario(&action);
        send_command(
            app.world_mut(),
            &mut retry,
            NativeGameplayCommand::Action(action.clone()),
        )
        .unwrap();
        assert_eq!(retry.expected_action, Some(first.command_id));
        app.update();
        assert!(
            app.world()
                .resource::<CommandResult>()
                .completed_action
                .is_none()
        );
        assert!(app.world().resource::<CommandResult>().last_error.is_some());
        assert_eq!(check_action(app.world(), &retry, &action), Ok(false));
        let (second, success) = resolve_queued_action(&mut app, true);
        assert_eq!(second, first);
        assert_eq!(success, Ok(()));
        app.update();
        assert_eq!(check_action(app.world(), &retry, &action), Ok(true));
    }

    #[test]
    fn native_scenario_skip_acknowledges_only_its_immediate_finale() {
        use forge_core::EntityId;
        use forge_gameplay::{
            CinematicCue, CinematicDefinition, GameSession, ScriptDefinition, ScriptInstruction,
            ScriptOperation, ScriptPermissions,
        };
        let (_, document) = super::super::tests::fixture();
        let sequence = EntityId::deterministic("scenario/sequence");
        let script = EntityId::deterministic("scenario/finale");
        let document = document
            .with_script_definition(ScriptDefinition {
                id: script,
                name: "Ouverture".into(),
                permissions: ScriptPermissions {
                    read_variables: default(),
                    write_variables: default(),
                    doors: default(),
                },
                steps: vec![ScriptInstruction {
                    id: EntityId::deterministic("scenario/message"),
                    operation: ScriptOperation::Message {
                        text: "Le marché est ouvert.".into(),
                    },
                }],
            })
            .unwrap()
            .with_cinematic_definition(CinematicDefinition {
                id: sequence,
                name: "Arrivée".into(),
                finish_script: Some(script),
                cues: vec![CinematicCue {
                    id: EntityId::deterministic("scenario/cue"),
                    duration_ms: 1000,
                    speaker: None,
                    text: Some("Le marché".into()),
                    camera: None,
                }],
            })
            .unwrap();
        let mut game = GameSession::new(document, ContentHash::from_bytes([4; 32])).unwrap();
        let execute = |game: &mut GameSession, action| {
            let request = GameRequest {
                command_id: CommandId::deterministic(format!("scenario/{}", game.state().sequence)),
                actor: game.document().player,
                action,
                expected_sequence: game.state().sequence,
            };
            game.execute(
                &request,
                ActionObservation {
                    line_of_sight: true,
                    ..default()
                },
            )
            .unwrap();
            request
        };
        let start = execute(&mut game, GameAction::StartCinematic { sequence });
        let skip = execute(&mut game, GameAction::SkipCinematic);
        assert_eq!(game.state().sequence, 3);
        assert!(action_receipt_matches(&game, 1, |r| r == &skip));
        assert!(!action_receipt_matches(&game, 0, |r| r == &start));
        assert!(!action_receipt_matches(&game, 2, |r| r == &skip));
        execute(&mut game, GameAction::StartCinematic { sequence });
        assert!(!action_receipt_matches(&game, 1, |r| r == &skip));
    }

    #[test]
    fn native_scenario_action_refuses_concurrent_identical_or_different_commands() {
        for identical in [false, true] {
            let directory = super::super::tests::Directory::new();
            let (mut app, scenario, action) = action_app(&directory);
            app.update();
            assert!(resolve_queued_action(&mut app, true).1.is_ok());
            app.update();
            assert_eq!(check_action(app.world(), &scenario, &action), Ok(true));
            let intervening = if identical {
                NativeGameplayCommand::Action(action.clone())
            } else {
                NativeGameplayCommand::Save
            };
            app.world_mut().write_message(intervening);
            app.update();
            assert!(
                check_action(app.world(), &scenario, &action)
                    .unwrap_err()
                    .contains("concurrent command")
            );
        }
    }

    #[test]
    fn native_scenario_rejects_unbounded_plans_and_capture_path_escape() {
        let mut plan = Plan {
            schema: "forge.native-gameplay.scenario".into(),
            version: 1,
            source_hash: ContentHash::from_bytes([1; 32]),
            archive_hash: ContentHash::from_bytes([2; 32]),
            max_duration_s: 60,
            steps: vec![Step::WaitReady { timeout_s: 30 }, Step::Exit],
        };
        assert!(validate(&plan).is_ok());
        plan.steps.insert(
            1,
            Step::Capture {
                name: "../outside.png".into(),
                timeout_s: 30,
            },
        );
        assert!(validate(&plan).is_err());
        plan.steps.remove(1);
        plan.max_duration_s = 601;
        assert!(validate(&plan).is_err());
        plan.max_duration_s = 60;
        plan.steps.insert(
            1,
            Step::Move {
                axis: [f32::NAN, 0.0],
                look_delta: [0.0, 0.0],
                sprint: false,
                jump: false,
                ticks: 1,
                timeout_s: 1,
            },
        );
        assert!(validate(&plan).is_err());
    }

    #[test]
    fn native_scenario_camera_waits_for_the_controller_to_apply_the_requested_mode() {
        let directory = super::super::tests::Directory::new();
        let (mut app, mut scenario, _) = action_app(&directory);
        let hash = ContentHash::from_bytes([4; 32]);
        app.insert_resource(
            ObservationSink::new(&directory.root.join("camera.jsonl"), hash, hash, hash).unwrap(),
        )
        .init_resource::<PlayerRuntimeSnapshot>()
        .init_resource::<PendingPlayerControlCommand>();
        let world = app.world_mut();
        assert_eq!(
            set_camera(world, &mut scenario, PlayerCameraMode::ThirdPerson),
            Ok(true)
        );
        for _ in 0..2 {
            assert_eq!(
                set_camera(world, &mut scenario, PlayerCameraMode::FirstPerson),
                Ok(false)
            );
        }
        let (sequence, command) = world
            .resource_mut::<PendingPlayerControlCommand>()
            .drain_tick();
        assert_eq!(sequence, Some(1));
        assert!(command.toggle_camera);
        world
            .resource_mut::<PlayerRuntimeSnapshot>()
            .last_applied_sequence = sequence;
        assert!(set_camera(world, &mut scenario, PlayerCameraMode::FirstPerson).is_err());
        world.resource_mut::<PlayerRuntimeSnapshot>().camera_mode = PlayerCameraMode::FirstPerson;
        assert_eq!(
            set_camera(world, &mut scenario, PlayerCameraMode::FirstPerson),
            Ok(true)
        );
    }

    #[test]
    fn movement_observation_counts_waits_and_keeps_historical_detail() {
        let directory = super::super::tests::Directory::new();
        let (mut app, mut scenario, _) = action_app(&directory);
        let path = directory.root.join("movement-observations.jsonl");
        let hash = ContentHash::from_bytes([4; 32]);
        app.insert_resource(ObservationSink::new(&path, hash, hash, hash).unwrap())
            .insert_resource(bevy::diagnostic::FrameCount(55))
            .init_resource::<crate::PlayerInputFocus>()
            .init_resource::<PendingPlayerControlCommand>();
        scenario.plan.steps = vec![
            Step::Move {
                axis: [0.06, 0.0],
                look_delta: [0.0, 0.0],
                sprint: false,
                jump: false,
                ticks: 2,
                timeout_s: 10,
            },
            Step::Exit,
        ];
        scenario.submitted = false;
        app.insert_resource(scenario);
        app.world_mut()
            .resource_mut::<GameplayRuntime>()
            .set_enabled(false);
        drive(app.world_mut());
        drive(app.world_mut());
        assert_eq!(
            app.world()
                .resource::<Scenario>()
                .motion_waiting_fixed_ticks,
            2
        );
        assert_eq!(app.world().resource::<Scenario>().step_ticks, 0);
        app.world_mut()
            .resource_mut::<GameplayRuntime>()
            .set_enabled(true);
        app.world_mut()
            .resource_mut::<bevy::diagnostic::FrameCount>()
            .0 = 56;
        drive(app.world_mut());
        app.world_mut()
            .resource_mut::<PendingPlayerControlCommand>()
            .drain_tick();
        drive(app.world_mut());
        app.world_mut()
            .resource_mut::<PendingPlayerControlCommand>()
            .drain_tick();
        app.world_mut()
            .resource_mut::<bevy::diagnostic::FrameCount>()
            .0 = 57;
        drive(app.world_mut());
        assert_eq!(app.world().resource::<Scenario>().step, 1);
        let rows: Vec<serde_json::Value> = std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["status"], "input_submitted");
        assert_eq!(rows[0]["qualification_timing"]["frame"], 56);
        assert_eq!(rows[0]["qualification_timing"]["motion_start_frame"], 55);
        assert_eq!(rows[1]["status"], "completed");
        assert_eq!(rows[1]["qualification_timing"]["frame"], 57);
        assert_eq!(
            rows[1]["qualification_timing"]["motion_waiting_fixed_ticks"],
            2
        );
        assert_eq!(
            rows[1]["qualification_timing"]["motion_submitted_fixed_ticks"],
            2
        );
        assert_eq!(
            rows[1]["qualification_timing"]["motion_last_submitted_sequence"],
            2
        );
        assert!(serde_json::from_value::<Step>(rows[1]["detail"].clone()).is_ok());
        assert_eq!(rows[1]["version"], 1);
    }

    #[test]
    fn vertical_swim_waits_for_sampled_input_and_releases_it() {
        let directory = super::super::tests::Directory::new();
        let (mut app, mut scenario, _) = action_app(&directory);
        let observation_path = directory.root.join("vertical-observations.jsonl");
        let hash = ContentHash::from_bytes([4; 32]);
        app.insert_resource(ObservationSink::new(&observation_path, hash, hash, hash).unwrap())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::PlayerInputFocus>()
            .init_resource::<PendingPlayerControlCommand>()
            .init_resource::<crate::amphibious_player::AmphibiousPlayerInput>();
        scenario.plan.steps = vec![
            Step::SwimVertical {
                direction: SwimDirection::Down,
                ticks: 2,
                timeout_s: 10,
            },
            Step::Exit,
        ];
        scenario.submitted = false;
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::KeyC)
        );
        // A fixed tick before the real PreUpdate keyboard sampler cannot count.
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        assert_eq!(scenario.step_ticks, 0);
        app.world_mut()
            .resource_mut::<crate::amphibious_player::AmphibiousPlayerInput>()
            .descend = true;
        app.world_mut()
            .resource_mut::<GameplayRuntime>()
            .set_enabled(false);
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        assert_eq!(scenario.step_ticks, 0);
        app.world_mut()
            .resource_mut::<GameplayRuntime>()
            .set_enabled(true);
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        assert_eq!(scenario.step_ticks, 2);
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(true));
        assert!(
            !app.world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::KeyC)
        );
        assert!(
            !app.world()
                .resource::<crate::amphibious_player::AmphibiousPlayerInput>()
                .descend
        );
    }

    #[test]
    fn vertical_swim_rejects_bad_bounds_and_does_not_take_an_existing_key() {
        let directory = super::super::tests::Directory::new();
        let (mut app, mut scenario, _) = action_app(&directory);
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::PlayerInputFocus>()
            .init_resource::<PendingPlayerControlCommand>()
            .init_resource::<crate::amphibious_player::AmphibiousPlayerInput>();
        scenario.plan.steps = vec![
            Step::SwimVertical {
                direction: SwimDirection::Up,
                ticks: 0,
                timeout_s: 10,
            },
            Step::Exit,
        ];
        assert!(validate(&scenario.plan).is_err());
        scenario.plan.steps[0] = Step::SwimVertical {
            direction: SwimDirection::Up,
            ticks: 1,
            timeout_s: 10,
        };
        assert!(validate(&scenario.plan).is_ok());
        scenario.submitted = false;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        assert!(execute_step(app.world_mut(), &mut scenario).is_err());
        release_swim_input(app.world_mut(), &scenario);
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::Space)
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::Space);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        assert!(execute_step(app.world_mut(), &mut scenario).is_err());
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::ControlLeft)
        );
        assert!(
            serde_json::from_str::<Step>(
                r#"{"kind":"swim_vertical","direction":"sideways","ticks":1,"timeout_s":10}"#
            )
            .is_err()
        );
    }
    #[test]
    fn scenario_focus_reaches_the_real_keyboard_sampler_without_bypassing_readiness() {
        let action = GameAction::Push {
            object: forge_core::EntityId::deterministic("swim-sampler-test"),
            impulse: forge_core::Vec3::new(0.0, 0.0, 1.0),
        };
        for direction in [SwimDirection::Down, SwimDirection::Up] {
            let mut scenario = action_scenario(&action);
            scenario.plan.steps[0] = Step::SwimVertical {
                direction,
                ticks: 2,
                timeout_s: 10,
            };
            scenario.submitted = true;
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(scenario)
                .insert_resource(crate::PlayerSimulationReady(true))
                .init_resource::<crate::PlayerInputFocus>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<crate::amphibious_player::AmphibiousPlayerInput>()
                .add_systems(
                    PreUpdate,
                    focus_swim_input.before(crate::amphibious_player::AmphibiousInputSampleSet),
                )
                .add_systems(
                    PreUpdate,
                    crate::amphibious_player::sample_input
                        .in_set(crate::amphibious_player::AmphibiousInputSampleSet),
                );
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(direction.key());
            app.world_mut().run_schedule(PreUpdate);
            assert!(
                direction.sampled(
                    *app.world()
                        .resource::<crate::amphibious_player::AmphibiousPlayerInput>()
                )
            );
            app.world_mut()
                .resource_mut::<crate::PlayerSimulationReady>()
                .0 = false;
            app.world_mut().run_schedule(PreUpdate);
            assert!(
                !direction.sampled(
                    *app.world()
                        .resource::<crate::amphibious_player::AmphibiousPlayerInput>()
                )
            );
            app.world_mut().resource_mut::<crate::PlayerInputFocus>().0 = false;
            app.world_mut().resource_mut::<Scenario>().finished = true;
            app.world_mut()
                .resource_mut::<crate::PlayerSimulationReady>()
                .0 = true;
            app.world_mut().run_schedule(PreUpdate);
            assert!(!app.world().resource::<crate::PlayerInputFocus>().0);
            assert!(
                !direction.sampled(
                    *app.world()
                        .resource::<crate::amphibious_player::AmphibiousPlayerInput>()
                )
            );
        }
    }

    #[test]
    fn linked_transferred_inventory_can_reach_real_checkpoint_validation() {
        use crate::native_gameplay::solo_passage::tests::rules;
        use forge_core::EntityId;
        use forge_gameplay::{
            ActionObservation, GameAction, GameRequest, GameSession, ItemDefinition,
            ObjectDefinition, ObjectKind, ObjectPhysics, linked_solo::Decision,
        };
        let mut rules = rules();
        let item = EntityId::deterministic("scenario/linked-proof");
        let pickup = EntityId::deterministic("scenario/linked-pickup");
        let definition = ItemDefinition {
            id: item,
            name: "Preuve".into(),
            max_stack: 1,
            rules: None,
        };
        rules.from.items.push(definition.clone());
        rules.to.items.push(definition);
        rules.from.objects.push(ObjectDefinition {
            id: pickup,
            name: "Preuve".into(),
            position: rules.from.actors[0].position,
            kind: ObjectKind::Pickup { item, quantity: 1 },
            physics: ObjectPhysics::default(),
        });
        let mut entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
        entry
            .execute(
                &GameRequest {
                    command_id: CommandId::deterministic("scenario/pickup"),
                    expected_sequence: 0,
                    actor: rules.from.player,
                    action: GameAction::Pickup { object: pickup },
                },
                ActionObservation {
                    line_of_sight: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let saved = rules.checkpoint(entry).unwrap();
        let crossing = rules.prepare(&saved).unwrap();
        let Decision::Commit(committed) = rules.plan(&saved, &crossing, |_, _| Ok(())).unwrap()
        else {
            panic!("expected a new crossing")
        };
        let resident = rules.read(&committed).unwrap().resident().clone();
        let mut runtime = GameplayRuntime::from_session(resident);
        runtime.set_enabled(true);
        runtime.player_settled = true;
        assert!(runtime.save_bytes().is_err());
        assert!(!checkpoint_ready(&runtime, false, false));
        assert!(!checkpoint_ready(&runtime, true, true));
        assert!(checkpoint_ready(&runtime, true, false));
        assert!(
            rules
                .checkpoint_live(&committed, runtime.session().clone())
                .is_ok()
        );
        runtime.player_settled = false;
        assert!(!checkpoint_ready(&runtime, true, false));
    }

    #[test]
    fn native_scenario_ack_refuses_a_concurrent_different_command() {
        let mut app = App::new();
        app.insert_resource(CommandResult {
            sequence: 1,
            last: Some((
                NativeGameplayCommand::ResumeNextLaunch {
                    allow_compatible_edits: false,
                },
                Ok(()),
            )),
            last_error: None,
            pending_action: None,
            completed_action: None,
        });
        let now = Instant::now();
        let scenario = Scenario {
            plan: Plan {
                schema: "forge.native-gameplay.scenario".into(),
                version: 1,
                source_hash: ContentHash::from_bytes([1; 32]),
                archive_hash: ContentHash::from_bytes([2; 32]),
                max_duration_s: 60,
                steps: vec![Step::Save { timeout_s: 10 }, Step::Exit],
            },
            hash: ContentHash::from_bytes([3; 32]),
            output: PathBuf::new(),
            started: now,
            step_started: now,
            step: 0,
            step_ticks: 0,
            motion_start_frame: None,
            motion_start_tick: None,
            motion_waiting_fixed_ticks: 0,
            motion_submitted_fixed_ticks: 0,
            motion_last_submitted_sequence: None,
            submitted: true,
            command_sequence: 0,
            expected_command: Some(NativeGameplayCommand::Save),
            expected_action: None,
            expected_camera_sequence: None,
            expected_graphics_sequence: None,
            action_sequence: 0,
            captured: false,
            finished: false,
            sensitivity: 0.01,
            walk_speed: 3.0,
            braking: 12.0,
        };
        assert!(check_command(app.world(), &scenario).is_err());
        app.world_mut().resource_mut::<CommandResult>().last =
            Some((NativeGameplayCommand::Save, Ok(())));
        assert_eq!(check_command(app.world(), &scenario), Ok(true));
    }

    #[test]
    fn graphics_replay_waits_for_its_exact_request_including_a_same_tier_retry() {
        let directory = super::super::tests::Directory::new();
        let (mut app, _, _) = exit_app(&directory, true, true);
        app.add_message::<super::super::NativeGraphicsCommand>();
        let mut scenario = app.world_mut().remove_resource::<Scenario>().unwrap();
        let tier = forge_project::VisualQualityTier::High;
        scenario.plan.steps[0] = Step::GraphicsTier {
            tier,
            timeout_s: 30,
        };
        assert!(execute_step(app.world_mut(), &mut scenario).is_err());
        app.insert_resource(super::super::NativeGraphicsStatus {
            request_sequence: 6,
            requested: tier,
            applied: Some(tier),
            persisted: Some(tier),
            menu_open: false,
            ready: true,
            error: Some("old preference error".into()),
        });
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        assert_eq!(scenario.expected_graphics_sequence, Some(7));
        // Multiple Fixed ticks before the host consumes the new message must not
        // accept the previous ready tier or mistake its old error for this request.
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        let mut status = app
            .world_mut()
            .resource_mut::<super::super::NativeGraphicsStatus>();
        status.request_sequence = 7;
        status.error = None;
        status.ready = false;
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        app.world_mut()
            .resource_mut::<super::super::NativeGraphicsStatus>()
            .ready = true;
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(true));
        app.world_mut()
            .resource_mut::<super::super::NativeGraphicsStatus>()
            .persisted = None;
        assert_eq!(execute_step(app.world_mut(), &mut scenario), Ok(false));
        app.world_mut()
            .resource_mut::<super::super::NativeGraphicsStatus>()
            .error = Some("write refused".into());
        assert!(
            execute_step(app.world_mut(), &mut scenario)
                .unwrap_err()
                .contains("write refused")
        );
        app.world_mut()
            .resource_mut::<super::super::NativeGraphicsStatus>()
            .request_sequence = 8;
        assert!(
            execute_step(app.world_mut(), &mut scenario)
                .unwrap_err()
                .contains("replaced")
        );
    }
    #[test]
    fn native_replay_reads_the_configured_input_profile_instead_of_scene_constants() {
        let mut app = App::new();
        assert!(crate::player_controller::look_sensitivity_radians(app.world()).is_err());
        let mut profile = forge_world::embedded_visual_valley_player_controller_profile().unwrap();
        profile.camera.look_sensitivity_degrees_per_unit = 0.75;
        profile.controller.walk_speed_mps = 4.25;
        profile.controller.braking_mps2 = 12.5;
        app.add_plugins(crate::PlayerControllerPlugin::new(profile, Vec3::ZERO));
        assert!(
            (crate::player_controller::look_sensitivity_radians(app.world()).unwrap()
                - 0.75_f32.to_radians())
            .abs()
                < f32::EPSILON
        );
        assert_eq!(
            crate::player_controller::walk_speed_mps(app.world())
                .unwrap()
                .to_bits(),
            4.25_f32.to_bits()
        );
        assert_eq!(
            crate::player_controller::braking_mps2(app.world())
                .unwrap()
                .to_bits(),
            12.5_f32.to_bits()
        );
    }
}
