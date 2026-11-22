//! Observe frames submitted for presentation by the cooperative client.
use super::{Client, Measurement};
use bevy::{
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems,
        view::window::ExtractedWindows,
    },
};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

#[cfg(feature = "qualification")]
mod keyboard;

#[derive(Clone, Default)]
pub(super) struct PresentationTimes(Arc<Mutex<Vec<Measurement>>>);

impl PresentationTimes {
    pub(super) fn take(&self) -> Vec<Measurement> {
        std::mem::take(&mut *self.0.lock().expect("presentation observations"))
    }
}

#[derive(Resource, Default)]
struct Probe {
    output: PresentationTimes,
    candidate: Option<(usize, Instant)>,
    last_sampled: Option<usize>,
    window_with_texture: Option<Entity>,
    #[cfg(feature = "qualification")]
    keyboard: Option<keyboard::Presentation>,
}

pub(super) fn install(app: &mut App, replay: bool) -> Option<PresentationTimes> {
    app.get_sub_app(RenderApp)?;
    #[cfg(feature = "qualification")]
    let keyboard = keyboard::install(app);
    #[cfg(feature = "qualification")]
    let enabled = replay || keyboard.is_some();
    #[cfg(not(feature = "qualification"))]
    let enabled = replay;
    if !enabled {
        return None;
    }
    let render = app.sub_app_mut(RenderApp);
    let output = PresentationTimes::default();
    render
        .insert_resource(Probe {
            output: output.clone(),
            #[cfg(feature = "qualification")]
            keyboard,
            ..default()
        })
        .add_systems(ExtractSchedule, extract_motion)
        .add_systems(
            Render,
            (
                before_present
                    .after(RenderSystems::Prepare)
                    .before(RenderSystems::Render),
                after_present.in_set(RenderSystems::Cleanup),
            ),
        );
    replay.then_some(output)
}

fn extract_motion(main: Res<MainWorld>, mut probe: ResMut<Probe>) {
    probe.candidate = main
        .get_resource::<Client>()
        .and_then(|client| client.local_motion.as_ref())
        .filter(|motion| {
            motion.displaced
                && probe
                    .last_sampled
                    .is_none_or(|sampled| sampled < motion.replay_step)
        })
        .map(|motion| (motion.replay_step, motion.at));
    #[cfg(feature = "qualification")]
    if let Some(keyboard) = &mut probe.keyboard {
        keyboard.extract(&main);
    }
}

fn before_present(windows: Res<ExtractedWindows>, mut probe: ResMut<Probe>) {
    let has_candidate = probe.candidate.is_some();
    #[cfg(feature = "qualification")]
    let has_candidate = has_candidate || probe.keyboard.is_some();
    probe.window_with_texture = windows
        .primary
        .and_then(|entity| windows.get(&entity))
        .filter(|window| {
            has_candidate && !window.needs_initial_present && window.swap_chain_texture.is_some()
        })
        .map(|window| window.entity);
}

fn after_present(windows: Res<ExtractedWindows>, mut probe: ResMut<Probe>) {
    // Bevy consumed the primary surface texture in its present stage.
    // This describes when the image was queued for presentation.
    if !probe
        .window_with_texture
        .and_then(|entity| windows.get(&entity))
        .is_some_and(|window| window.swap_chain_texture.is_none())
    {
        return;
    }
    let queued = Instant::now();
    #[cfg(feature = "qualification")]
    if let Some(keyboard) = &mut probe.keyboard {
        keyboard.record(queued);
    }
    if let Some((step, started)) = probe.candidate
        && probe.last_sampled.is_none_or(|sampled| sampled < step)
    {
        probe.last_sampled = Some(step);
        probe
            .output
            .0
            .lock()
            .expect("presentation observations")
            .push(Measurement {
                kind: "first_motion_present_queued",
                milliseconds: queued.duration_since(started).as_secs_f64() * 1000.0,
                replay_step: Some(step),
            });
    }
}
