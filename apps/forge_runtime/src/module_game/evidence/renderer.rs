use super::{Bridge, RendererObservation};
use bevy::{
    prelude::*,
    render::view::{ExtractedWindows, screenshot::ScreenshotToScreenPipeline},
    render::{
        MainWorld,
        render_resource::{
            CachedPipelineState, PipelineCache, PipelineDescriptor, SpecializedRenderPipelines,
        },
    },
    shader::ShaderCacheError,
};

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy borrows extraction resources"
)]
pub(super) fn observe(
    main: Res<MainWorld>,
    cache: Res<PipelineCache>,
    bridge: Res<Bridge>,
    mut previous: Local<usize>,
) {
    let mut observation = RendererObservation {
        observed: true,
        frame: main
            .get_resource::<bevy::diagnostic::FrameCount>()
            .map_or(0, |frame| frame.0),
        ..default()
    };
    for pipeline in cache.pipelines() {
        observation.pipelines += 1;
        if observation.pipelines > *previous
            && tracing::enabled!(target: "forge::pipeline", tracing::Level::DEBUG)
        {
            let label = match &pipeline.descriptor {
                PipelineDescriptor::RenderPipelineDescriptor(d) => d.label.as_deref(),
                PipelineDescriptor::ComputePipelineDescriptor(d) => d.label.as_deref(),
            };
            tracing::debug!(target: "forge::pipeline", frame = observation.frame, label, index = observation.pipelines, "new pipeline");
        }
        match &pipeline.state {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Queued
            | CachedPipelineState::Creating(_)
            | CachedPipelineState::Err(
                ShaderCacheError::ShaderNotLoaded(_)
                | ShaderCacheError::ShaderImportNotYetAvailable,
            ) => {
                observation.pending += 1;
                if tracing::enabled!(target: "forge::pipeline", tracing::Level::DEBUG) {
                    let label = match &pipeline.descriptor {
                        PipelineDescriptor::RenderPipelineDescriptor(d) => d.label.as_deref(),
                        PipelineDescriptor::ComputePipelineDescriptor(d) => d.label.as_deref(),
                    };
                    tracing::debug!(target: "forge::pipeline", frame = observation.frame, label, "pending");
                }
            }
            CachedPipelineState::Err(_) => observation.failed += 1,
        }
    }
    *previous = observation.pipelines;
    if let Ok(mut shared) = bridge.0.lock() {
        shared.renderer = observation;
    }
}

/// Request exactly the Bevy pipeline used by `Screenshot::primary_window`.
/// No image is captured, and all pipeline readiness checks remain in force.
#[allow(clippy::needless_pass_by_value, reason = "Bevy render-world resources")]
pub(super) fn prewarm_capture(
    windows: Res<ExtractedWindows>,
    cache: Res<PipelineCache>,
    pipeline: Res<ScreenshotToScreenPipeline>,
    mut variants: ResMut<SpecializedRenderPipelines<ScreenshotToScreenPipeline>>,
    mut last: Local<Option<bevy::render::render_resource::TextureFormat>>,
) {
    let Some(format) = windows
        .primary
        .and_then(|id| windows.get(&id))
        .and_then(|window| window.swap_chain_texture_view_format)
    else {
        return;
    };
    if *last != Some(format) {
        variants.specialize(&cache, &pipeline, format);
        *last = Some(format);
        tracing::debug!(target: "forge::pipeline", ?format, "prewarmed screenshot-to-screen");
    }
}
