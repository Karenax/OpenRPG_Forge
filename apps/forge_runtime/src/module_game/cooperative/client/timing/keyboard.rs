//! Latency qualification for ordinary keyboard movement, without replay input.
use super::super::wall_us;
use bevy::{
    input::{ButtonState, InputSystems, keyboard::KeyboardInput},
    prelude::*,
    window::ExitSystems,
};
use forge_engine::{PlayerControllerSet, PlayerInputFocus, PlayerRuntimeSnapshot};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

const MAX_SAMPLES: u32 = 256;
const MAX_PRESENTATIONS: usize = 32_768;

#[derive(Default)]
struct Observations {
    samples: Vec<Sample>,
    presentation_queue_unix_us: Vec<u64>,
    presentations_truncated: bool,
}

type Output = Arc<Mutex<Observations>>;

#[derive(Clone, Copy)]
struct Motion {
    ordinal: u32,
    scan: u8,
    axis: Vec2,
    read_unix_us: u64,
    read_at: Instant,
    prior_tick: u64,
    first_step: Option<(Instant, f32)>,
}

#[derive(Serialize)]
struct Sample {
    ordinal: u32,
    scan: u8,
    read_unix_us: u64,
    read_to_step_ms: f64,
    step_m: f32,
    step_to_present_queue_ms: f64,
}

#[derive(Resource)]
struct Timeline {
    target: PathBuf,
    output: Output,
    ordinal: u32,
    current: Option<Motion>,
}

#[derive(Default)]
pub(super) struct Presentation {
    output: Output,
    last_sampled: u32,
    candidate: Option<Motion>,
}

pub(super) fn install(app: &mut App) -> Option<Presentation> {
    let target = std::env::var_os("FORGE_COOP_QUALIFY_KEYBOARD_TIMING")?;
    let output = Output::default();
    app.insert_resource(Timeline {
        target: target.into(),
        output: output.clone(),
        ordinal: 0,
        current: None,
    })
    .add_systems(PreUpdate, read_keyboard.after(InputSystems))
    .add_systems(
        FixedUpdate,
        observe_first_step.after(PlayerControllerSet::Observe),
    )
    .add_systems(Last, write_report.after(ExitSystems));
    Some(Presentation {
        output,
        ..default()
    })
}

fn read_keyboard(
    mut events: MessageReader<KeyboardInput>,
    focus: Res<PlayerInputFocus>,
    player: Res<PlayerRuntimeSnapshot>,
    mut timeline: ResMut<Timeline>,
) {
    for event in events.read() {
        if !focus.0
            || event.repeat
            || event.state != ButtonState::Pressed
            || timeline.ordinal == MAX_SAMPLES
        {
            continue;
        }
        let (scan, axis) = match event.key_code {
            KeyCode::KeyW => (0x11, Vec2::Y),
            KeyCode::KeyS => (0x1f, Vec2::NEG_Y),
            _ => continue,
        };
        let read_at = Instant::now();
        timeline.ordinal += 1;
        timeline.current = Some(Motion {
            ordinal: timeline.ordinal,
            scan,
            axis,
            read_unix_us: wall_us(),
            read_at,
            prior_tick: player.fixed_tick,
            first_step: None,
        });
    }
}

fn observe_first_step(player: Res<PlayerRuntimeSnapshot>, mut timeline: ResMut<Timeline>) {
    if let Some(motion) = &mut timeline.current
        && motion.first_step.is_none()
        && player.fixed_tick > motion.prior_tick
        && player.applied_command.move_axis.dot(motion.axis) > 0.0
    {
        let distance = player.effective_translation.xz().length();
        if distance > 0.0001 {
            motion.first_step = Some((Instant::now(), distance));
        }
    }
}

impl Presentation {
    pub(super) fn extract(&mut self, main: &World) {
        self.candidate = main
            .get_resource::<Timeline>()
            .and_then(|timeline| timeline.current)
            .filter(|motion| motion.ordinal > self.last_sampled && motion.first_step.is_some());
    }

    pub(super) fn record(&mut self, queued: Instant) {
        let queued_unix_us = wall_us();
        let mut output = self.output.lock().expect("keyboard observations");
        if output.presentation_queue_unix_us.len() == MAX_PRESENTATIONS {
            output.presentations_truncated = true;
        } else {
            output.presentation_queue_unix_us.push(queued_unix_us);
        }
        if let Some(motion) = self.candidate.take()
            && let Some((first_step, step_m)) = motion.first_step
        {
            self.last_sampled = motion.ordinal;
            output.samples.push(Sample {
                ordinal: motion.ordinal,
                scan: motion.scan,
                read_unix_us: motion.read_unix_us,
                read_to_step_ms: first_step.duration_since(motion.read_at).as_secs_f64() * 1000.0,
                step_m,
                step_to_present_queue_ms: queued.duration_since(first_step).as_secs_f64() * 1000.0,
            });
        }
    }
}

fn write_report(mut exits: MessageReader<AppExit>, timeline: Res<Timeline>) {
    if exits.read().next().is_none() {
        return;
    }
    let output = timeline.output.lock().expect("keyboard observations");
    let report = serde_json::json!({
        "schema": "forge.gate8.keyboard-to-render.v1",
        "inputs_observed": timeline.ordinal,
        "samples": output.samples,
        "presentation_queue_unix_us": output.presentation_queue_unix_us,
        "presentations_truncated": output.presentations_truncated,
    });
    if let Err(error) = std::fs::write(&timeline.target, report.to_string()) {
        error!(%error, path = %timeline.target.display(), "Could not write keyboard timing");
    }
}
