//! Temporary render policy for editing. It never changes authored content.
pub(crate) mod frame_pressure;
use bevy::{
    camera::Exposure,
    ecs as bevy_ecs,
    pbr::ContactShadows,
    prelude::*,
    winit::{UpdateMode, WinitSettings},
};
use std::time::Duration;

#[derive(Resource)]
pub(crate) struct FastEditing;

pub(crate) fn install(app: &mut App) {
    crate::authoring_viewport::npc_markers::install(app);
    let shared_environment = crate::authoring_module_resources::owns_source()
        && crate::authoring_module_resources::environment().is_some();
    app.insert_resource(WinitSettings {
        focused_mode: UpdateMode::reactive(Duration::from_millis(16)),
        unfocused_mode: UpdateMode::reactive_low_power(Duration::from_millis(250)),
    })
    .add_systems(Last, crate::authoring_render_metrics::observe)
    .add_systems(Last, crate::authoring_render_metrics::observe_materials)
    .add_systems(
        PostUpdate,
        lighten_cameras
            .before(forge_engine::scene_look::ApplySceneLook)
            .before(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(bevy::light::SimulationLightSystems::UpdateLightFrusta),
    );
    frame_pressure::install(app);
    if shared_environment {
        if let Some(canvas) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id("forge-authoring-canvas"))
        {
            let _ = canvas.set_attribute("data-forge-editing-quality", "module");
        }
        return;
    }
    app.insert_resource(FastEditing)
        .add_systems(Update, ensure_daylight)
        .add_systems(
            PostUpdate,
            lighten_lights
                .before(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
                .before(bevy::light::SimulationLightSystems::UpdateLightFrusta),
        );
    // The editor samples the verified environment seed and fixed lighting.
    // Cloud/atmosphere bootstrap belongs to the separate game renderer.
    app.sub_app_mut(bevy::render::RenderApp).configure_sets(
        bevy::render::renderer::RenderGraph,
        (
            forge_engine::source_atmosphere::AtmosphereCompute.run_if(|| false),
            forge_engine::source_clouds::CloudCompute.run_if(|| false),
        ),
    );
    if let Some(canvas) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("forge-authoring-canvas"))
    {
        let _ = canvas.set_attribute("data-forge-editing-quality", "fast");
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn ensure_daylight(
    mut commands: Commands,
    lights: Query<(), With<DirectionalLight>>,
    mut initialized: Local<bool>,
) {
    if *initialized {
        return;
    }
    *initialized = true;
    if lights.is_empty() {
        // Calibrated for the inspection exposure (EV100 13.8): a 55 klx key
        // matches the sampled-terrain sun and keeps a 0.65-albedo surface below
        // the tonemap shoulder. The source-graph fill is supplied by the
        // reversible work light, so it is not duplicated here.
        commands.spawn((
            Name::new("Temporary editor daylight"),
            forge_engine::scene_look::InspectionSun,
            DirectionalLight {
                color: Color::srgb(1.0, 0.96, 0.9),
                illuminance: 55_000.0,
                shadow_maps_enabled: false,
                contact_shadows_enabled: false,
                ..default()
            },
            Transform::IDENTITY.looking_at(Vec3::new(-0.45, -1.0, -0.28), Vec3::Y),
        ));
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn lighten_cameras(
    mut commands: Commands,
    fast_editing: Option<Res<FastEditing>>,
    cameras: Query<(Entity, Option<&Exposure>), Added<Camera3d>>,
) {
    for (entity, exposure) in &cameras {
        commands
            .entity(entity)
            .insert(Msaa::Off)
            .remove::<ContactShadows>();
        // The sampled-terrain host always installs a 55 klx terrain sun. Bevy's
        // default EV100 9.7 is calibrated for a much dimmer scene and clips that
        // sun to flat white; 13.8 EV100 is the same exposure as the diagnostic
        // probe's 3.2 klx key at EV100 9.7. Bevy registers Exposure as a
        // required Camera3d component, so an "absent" component is not
        // observable: calibrate only the untouched default and preserve any
        // authored environment exposure.
        let default_ev = Exposure::default().ev100;
        let needs_calibration =
            exposure.is_none_or(|value| (value.ev100 - default_ev).abs() < 0.001);
        // A shared module environment publishes its own sun. Applying the
        // inspection calibration there darkened the live scene by 4.1 stops.
        if fast_editing.is_some() && needs_calibration {
            commands.entity(entity).insert(Exposure {
                ev100: forge_engine::scene_look::TERRAIN_DAYLIGHT_EV100,
            });
        }
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn lighten_lights(
    mut directional: Query<&mut DirectionalLight, Changed<DirectionalLight>>,
    mut point: Query<&mut PointLight, Changed<PointLight>>,
    mut spot: Query<&mut SpotLight, Changed<SpotLight>>,
) {
    for mut light in &mut directional {
        if light.shadow_maps_enabled || light.contact_shadows_enabled {
            light.shadow_maps_enabled = false;
            light.contact_shadows_enabled = false;
        }
    }
    for mut light in &mut point {
        if light.shadow_maps_enabled || light.contact_shadows_enabled {
            light.shadow_maps_enabled = false;
            light.contact_shadows_enabled = false;
        }
    }
    for mut light in &mut spot {
        if light.shadow_maps_enabled || light.contact_shadows_enabled {
            light.shadow_maps_enabled = false;
            light.contact_shadows_enabled = false;
        }
    }
}
