//! Optional component snapshot shared by the editor and an installed game.
//! Captures the selected camera, not an arbitrary active 3D or reflection camera.
use bevy::{
    camera::{Exposure, Hdr},
    core_pipeline::tonemapping::Tonemapping,
    ecs::system::SystemParam,
    light::GlobalAmbientLight,
    post_process::auto_exposure::AutoExposure,
    prelude::*,
    render::view::ColorGrading,
};
use serde_json::{Value, json};

type CameraLight<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static Exposure>,
        Option<&'static Tonemapping>,
        Option<&'static ColorGrading>,
        Option<&'static AmbientLight>,
        Has<Hdr>,
        Has<AutoExposure>,
    ),
    With<Camera3d>,
>;

#[derive(SystemParam)]
pub struct LightingProbe<'w, 's> {
    cameras: CameraLight<'w, 's>,
    ambient: Option<Res<'w, GlobalAmbientLight>>,
    directions: Query<
        'w,
        's,
        (
            &'static DirectionalLight,
            &'static GlobalTransform,
            Option<&'static InheritedVisibility>,
        ),
    >,
    points: Query<'w, 's, &'static PointLight>,
    spots: Query<'w, 's, &'static SpotLight>,
}

impl LightingProbe<'_, '_> {
    /// Diagnostics only. Component presence cannot establish the value adapted
    /// on the GPU or whether a particular draw call reached the display.
    #[must_use]
    pub fn camera(&self, camera: Entity) -> Value {
        let Ok((exposure, tone, grading, ambient, hdr, auto)) = self.cameras.get(camera) else {
            return json!({"error":"missing 3D camera"});
        };
        let light = ambient
            .map(|light| (light.brightness, light.color))
            .or_else(|| {
                self.ambient
                    .as_ref()
                    .map(|light| (light.brightness, light.color))
            });
        let directions: Vec<_> = self
            .directions
            .iter()
            .take(8)
            .map(|(sun, transform, visibility)| {
                json!({
                    "lux":sun.illuminance,
                    "linear_rgba":sun.color.to_linear().to_f32_array(),
                    "forward":transform.forward().to_array(),
                    "shadows":sun.shadow_maps_enabled,
                    "contact_shadows":sun.contact_shadows_enabled,
                    "inherited_visibility":visibility.copied().map(InheritedVisibility::get)
                })
            })
            .collect();
        json!({
            "scope":"observed_main_world_components",
            "ev100":exposure.map(|value|value.ev100),
            "hdr":hdr,
            "automatic_exposure":auto,
            "tonemapping":tone.map(|value| format!("{value:?}")),
            "grading_ev":grading.map(|value| value.global.exposure),
            "ambient_override":ambient.is_some(),
            "ambient_cd_m2":light.map(|(brightness,_)|brightness),
            "ambient_linear_rgba":light.map(|(_,color)|color.to_linear().to_f32_array()),
            "directional_count":self.directions.iter().count(),
            "directional":directions,
            "point_count":self.points.iter().count(),
            "spot_count":self.spots.iter().count(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    #[test]
    fn selected_lighting_is_read_only_and_respects_the_camera_override() {
        let mut world = World::new();
        world.insert_resource(GlobalAmbientLight {
            brightness: 78.,
            ..default()
        });
        let main = world
            .spawn((Camera3d::default(), Exposure { ev100: 9.7 }))
            .id();
        let other = world
            .spawn((
                Camera3d::default(),
                Exposure { ev100: 13.8 },
                AmbientLight {
                    brightness: 150.,
                    ..default()
                },
                Tonemapping::AcesFitted,
            ))
            .id();
        world.spawn((
            DirectionalLight {
                illuminance: 55_000.,
                ..default()
            },
            GlobalTransform::IDENTITY,
        ));
        let mut state = SystemState::<LightingProbe>::new(&mut world);
        let before = state.get(&world).unwrap().camera(main);
        let editing = state.get(&world).unwrap().camera(other);
        assert_eq!(before["ambient_cd_m2"], 78.);
        assert_eq!(before["ambient_override"], false);
        assert_eq!(editing["ambient_cd_m2"], 150.);
        assert_eq!(editing["tonemapping"], "AcesFitted");
        assert_ne!(before["ev100"], editing["ev100"]);
        assert_eq!(editing["directional"][0]["lux"], 55_000.);
        assert_eq!(before, state.get(&world).unwrap().camera(main));
        world.entity_mut(other).remove::<AmbientLight>();
        assert_eq!(
            state.get(&world).unwrap().camera(other)["ambient_cd_m2"],
            78.
        );
    }
}
