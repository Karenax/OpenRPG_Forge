//! Projection réversible de l’ambiance. Aucune incidence sur l’horloge de jeu.
use bevy::prelude::*;
use forge_project::{
    module_package::ModuleSolarClock,
    zone_authoring::{
        ZoneAuthoringHead,
        look::{SceneAtmosphere, Weather},
    },
};
use forge_world::building_layout::RoomLayout;

#[derive(Clone, Debug)]
struct Interior {
    origin: Vec3,
    inverse: Quat,
    min: Vec3,
    max: Vec3,
}

impl Interior {
    fn sample(&self, position: Vec3) -> Option<(Vec3, f32, f32)> {
        let local = self.inverse * (position - self.origin);
        let distance = (local - self.min).min(self.max - local).min_element();
        if !local.is_finite() || distance <= 0.0 {
            return None;
        }
        let centre = self.min.midpoint(self.max);
        let radius = (self.max - centre).min_element();
        let k = (distance / 0.45).min(1.0);
        Some((
            self.origin + self.inverse.inverse() * centre,
            radius,
            k * k * (3.0 - 2.0 * k),
        ))
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct SceneMood {
    settings: Option<SceneAtmosphere>,
    rooms: Vec<Interior>,
    solar: Option<crate::source_sky::solar::Frame>,
}

impl SceneMood {
    /// The fixed daylight meter otherwise loses all surface detail near the
    /// horizon. Fade in the terrain preview's diffuse night sky through dusk.
    fn twilight(&self) -> f32 {
        self.solar.map_or(0.0, |frame| {
            let altitude = frame.sun.as_vec3().y;
            let x = ((0.09 - altitude) / 0.1).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        })
    }

    pub(crate) fn exposure_offset(&self) -> f32 {
        self.settings.map_or(0.0, exposure_offset)
    }

    /// Only accepted heads reach the host. Geometry uses the same dimensions,
    /// rotation and doorway override as the building projection.
    pub fn from_head(head: &ZoneAuthoringHead) -> Result<Self, String> {
        let Some(look) = &head.corrections.scene_look else {
            return Ok(Self::default());
        };
        look.validate(head.base.terrain.project_id)?;
        let Some(settings) = look.atmosphere else {
            return Ok(Self::default());
        };
        let clock = crate::source_sky::solar::Clock::new(crate::source_sky::solar::Settings {
            hours: f64::from(settings.minute) / 60.0,
            ..default()
        })?;
        let mut rooms = Vec::new();
        if settings.indoor_brightness > 0 {
            for b in head.corrections.buildings.as_deref().unwrap_or_default() {
                let bounds = RoomLayout::generate(b.effective_dimensions()?, b.id)?.interior;
                rooms.push(Interior {
                    origin: Vec3::new(b.origin_m.x, b.origin_m.y, b.origin_m.z),
                    inverse: Quat::from_rotation_y(-b.yaw_degrees.to_radians()),
                    min: Vec3::from_array(bounds.min),
                    max: Vec3::from_array(bounds.max),
                });
            }
        }
        Ok(Self {
            settings: Some(settings),
            rooms,
            solar: Some(*clock.frame()),
        })
    }
}

fn override_clock(
    source: Option<ModuleSolarClock>,
    settings: Option<SceneAtmosphere>,
) -> Option<ModuleSolarClock> {
    let mut clock = source?;
    if let Some(value) = settings {
        clock.start_minutes = value.minute;
        clock.day_length_seconds = None;
    }
    Some(clock)
}

/// Keep the module binding unchanged and declare the exact clock expected at execution.
#[must_use]
pub fn expected_clock(
    head: &ZoneAuthoringHead,
    source: Option<ModuleSolarClock>,
) -> Option<ModuleSolarClock> {
    override_clock(
        source,
        head.corrections
            .scene_look
            .as_ref()
            .and_then(|v| v.atmosphere),
    )
}

pub(crate) fn project_clock(
    world: &World,
    source: Option<ModuleSolarClock>,
) -> Option<ModuleSolarClock> {
    override_clock(
        source,
        world.get_resource::<SceneMood>().and_then(|v| v.settings),
    )
}

use crate::{source_environment::host::Status, source_sky::preview::SceneCameraFilter};
use bevy::{
    camera::Exposure,
    pbr::{DistanceFog, FogFalloff},
    post_process::auto_exposure::AutoExposure,
};

/// The optional fallback sun spawned by the editor in a scene with no other key.
#[derive(Component)]
pub struct InspectionSun;

#[derive(Component)]
struct BaselineSun {
    rotation: Quat,
    illuminance: f32,
    color: Color,
}

#[derive(Component, Clone)]
struct BaselineCamera {
    ev100: f32,
    applied_ev: f32,
    fog: Option<DistanceFog>,
    atmosphere: SceneAtmosphere,
}

#[derive(Component)]
struct RoomLamp;

#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct ApplySceneLook;

pub fn install(app: &mut App, mood: SceneMood) {
    app.insert_resource(mood)
        .add_systems(
            PostUpdate,
            (sun, terrain_daylight, terrain_horizon)
                .chain()
                .before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            cameras
                .in_set(ApplySceneLook)
                .after(bevy::transform::TransformSystems::Propagate),
        );
}

/// Default camera tint outside an authored scene. The terrain daylight system
/// only owns this fallback, never an acquired sky or a custom inspection light.
pub(crate) fn terrain_camera_ambient() -> AmbientLight {
    AmbientLight {
        color: Color::srgb(0.48, 0.58, 0.72),
        brightness: 95.0,
        ..default()
    }
}

/// 55 klx direct sunlight at noon, metered for a neutral outdoor scene.
pub const TERRAIN_DAYLIGHT_EV100: f32 = 13.8;

#[derive(Component)]
struct SkyFill {
    original: Option<AmbientLight>,
    applied: AmbientLight,
}

fn same_ambient(a: &AmbientLight, b: &AmbientLight) -> bool {
    a.brightness.to_bits() == b.brightness.to_bits()
        && a.color == b.color
        && a.affects_lightmapped_meshes == b.affects_lightmapped_meshes
}

type TerrainCameras<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static AmbientLight>,
        Option<&'static SkyFill>,
        &'static mut Exposure,
        Has<AutoExposure>,
        Has<BaselineCamera>,
    ),
    (
        SceneCameraFilter,
        Without<crate::source_refraction::CaptureCamera>,
    ),
>;

type TerrainSuns<'w, 's> = Query<
    'w,
    's,
    &'static DirectionalLight,
    Or<(
        With<crate::visual_valley::VisualValleySun>,
        With<InspectionSun>,
    )>,
>;

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn terrain_daylight(
    mut commands: Commands,
    mood: Res<SceneMood>,
    host: Option<Res<Status>>,
    suns: TerrainSuns<'_, '_>,
    mut views: TerrainCameras<'_, '_>,
) {
    // The projected sun already accounts for time, cloud cover and mist.
    // Approximate a diffuse sky of 25% of direct irradiance. Bevy's ambient
    // input is radiance in cd/m², not the directional illuminance in lux.
    let key = suns.single().ok().filter(|_| host.is_none());
    for (entity, current, previous, mut exposure, auto, authored) in &mut views {
        let mut view = commands.entity(entity);
        let owned = previous.filter(|fill| current.is_some_and(|v| same_ambient(v, &fill.applied)));
        // A temporary work light can replace, then restore, our exact value.
        // Keep its ownership record while the inspection override is active.
        let Some(sun) = key else {
            if let Some(fill) = owned {
                if let Some(original) = &fill.original {
                    view.insert(original.clone());
                } else {
                    view.remove::<AmbientLight>();
                }
                view.remove::<SkyFill>();
            }
            continue;
        };
        if !auto && !authored && exposure.ev100.to_bits() == Exposure::default().ev100.to_bits() {
            exposure.ev100 = TERRAIN_DAYLIGHT_EV100;
        }
        if owned.is_none() && current.is_some_and(|v| !same_ambient(v, &terrain_camera_ambient())) {
            continue;
        }
        let applied = terrain_fill(sun, &mood);
        if current.is_some_and(|v| same_ambient(v, &applied)) {
            continue;
        }
        let original = owned.map_or_else(|| current.cloned(), |fill| fill.original.clone());
        view.insert((applied.clone(), SkyFill { original, applied }));
    }
}

fn terrain_fill(sun: &DirectionalLight, mood: &SceneMood) -> AmbientLight {
    let dusk = mood.twilight();
    let weather = match mood.settings.map(|value| value.weather) {
        Some(Weather::Mist) => 0.78,
        Some(Weather::Overcast) => 0.65,
        _ => 1.0,
    };
    // These are artistic fill values for the procedural sky at the fixed
    // terrain meter. Do not amplify the authored sun or the interior lamps.
    let diffuse = sun.illuminance * 0.25 / std::f32::consts::PI;
    AmbientLight {
        color: Color::srgb(0.82 - 0.33 * dusk, 0.89 - 0.21 * dusk, 1.0),
        brightness: diffuse.max(680.0 * dusk * weather),
        ..default()
    }
}

#[derive(Component)]
struct NightHorizon(Color);

type TerrainBackdrop<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Camera,
        Option<&'static NightHorizon>,
        Option<&'static AmbientLight>,
        Option<&'static SkyFill>,
    ),
    (
        SceneCameraFilter,
        Without<crate::source_refraction::CaptureCamera>,
    ),
>;

/// Only replace the default backdrop of a camera using our procedural fill.
/// Never replace an authored clear colour or clear an overlaid camera.
#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn terrain_horizon(
    mut commands: Commands,
    mood: Res<SceneMood>,
    clear: Option<Res<ClearColor>>,
    mut views: TerrainBackdrop,
) {
    use bevy::camera::ClearColorConfig;
    let dusk = mood.twilight();
    for (entity, mut camera, previous, current, fill) in &mut views {
        let ours = matches!((camera.clear_color, previous),
            (ClearColorConfig::Custom(c), Some(previous)) if c == previous.0);
        let procedural = current
            .zip(fill)
            .is_some_and(|(light, sky)| same_ambient(light, &sky.applied));
        if !procedural
            || dusk <= 0.0
            || !(ours || matches!(camera.clear_color, ClearColorConfig::Default))
        {
            if ours {
                camera.clear_color = ClearColorConfig::Default;
            }
            if previous.is_some() {
                commands.entity(entity).remove::<NightHorizon>();
            }
            continue;
        }
        let base = clear
            .as_deref()
            .map_or_else(ClearColor::default, Clone::clone)
            .0
            .to_srgba();
        let color = Color::srgba(
            base.red + (0.075 - base.red) * dusk,
            base.green + (0.125 - base.green) * dusk,
            base.blue + (0.205 - base.blue) * dusk,
            base.alpha,
        );
        if !ours || previous.is_none_or(|v| v.0 != color) {
            camera.clear_color = ClearColorConfig::Custom(color);
            commands.entity(entity).insert(NightHorizon(color));
        }
    }
}

type Suns<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut DirectionalLight,
        &'static mut Transform,
        Option<&'static BaselineSun>,
    ),
    Or<(
        With<crate::visual_valley::VisualValleySun>,
        With<InspectionSun>,
    )>,
>;

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn sun(
    mut commands: Commands,
    mood: Res<SceneMood>,
    host: Option<Res<Status>>,
    mut suns: Suns<'_, '_>,
) {
    // The acquired sky alone publishes the sun when a source clock exists.
    let acquired = host.is_some_and(|status| status.solar_start_minutes.is_some());
    for (entity, mut light, mut transform, baseline) in &mut suns {
        let Some((frame, climate)) = mood.solar.zip(mood.settings).filter(|_| !acquired) else {
            if let Some(base) = baseline {
                transform.rotation = base.rotation;
                light.illuminance = base.illuminance;
                light.color = base.color;
                commands.entity(entity).remove::<BaselineSun>();
            }
            continue;
        };
        if baseline.is_some() && !mood.is_changed() {
            continue;
        }
        let base_lux = baseline.map_or(light.illuminance, |v| v.illuminance);
        if baseline.is_none() {
            commands.entity(entity).insert(BaselineSun {
                rotation: transform.rotation,
                color: light.color,
                illuminance: base_lux,
            });
        }
        let sun_height = frame.sun.y.clamp(0.0, 1.0);
        #[allow(
            clippy::cast_possible_truncation,
            reason = "The normalized solar height is in [0,1]"
        )]
        let daylight = sun_height as f32;
        light.illuminance = (base_lux * daylight.sqrt()).max(24.0)
            * match climate.weather {
                Weather::Clear => 1.0,
                Weather::Overcast => 0.32,
                Weather::Mist => 0.6,
            };
        light.color = if frame.night > 0.5 {
            Color::srgb(0.50, 0.64, 0.96)
        } else if climate.weather == Weather::Overcast {
            Color::srgb(0.78, 0.86, 0.95)
        } else {
            Color::srgb(1.0, 0.55 + 0.4 * daylight, 0.32 + 0.56 * daylight)
        };
        transform.look_to(-frame.key.as_vec3(), Vec3::Y);
    }
}

fn exposure_offset(settings: SceneAtmosphere) -> f32 {
    f32::from(settings.exposure_tenths) / 10.0
        + match settings.weather {
            Weather::Clear => 0.0,
            Weather::Overcast => -0.5,
            Weather::Mist => -0.15,
        }
}

/// Auto exposure meters the lit image. Apply the authored offset to grading,
/// after metering, to avoid the meter cancelling it a few frames later.
pub(crate) fn grade_offset(world: &World, auto: bool) -> f32 {
    if auto {
        world
            .get_resource::<SceneMood>()
            .map_or(0.0, SceneMood::exposure_offset)
    } else {
        0.0
    }
}

fn mist(climate: SceneAtmosphere, night: bool) -> Option<DistanceFog> {
    let (start, end, opacity) = match climate.weather {
        Weather::Clear => return None,
        Weather::Overcast => (35.0, 430.0, 0.36),
        Weather::Mist => (3.0, 70.0, 0.83),
    };
    Some(DistanceFog {
        color: if night {
            Color::srgba(0.09, 0.12, 0.18, opacity)
        } else {
            Color::srgba(0.67, 0.74, 0.78, opacity)
        },
        falloff: FogFalloff::Linear { start, end },
        directional_light_color: Color::NONE,
        ..default()
    })
}

fn set_fog(commands: &mut Commands, entity: Entity, fog: Option<DistanceFog>) {
    if let Some(value) = fog {
        commands.entity(entity).insert(value);
    } else {
        commands.entity(entity).remove::<DistanceFog>();
    }
}

type Cameras<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Camera,
        &'static GlobalTransform,
        &'static mut Exposure,
        Option<&'static DistanceFog>,
        Option<&'static BaselineCamera>,
        Has<AutoExposure>,
    ),
    SceneCameraFilter,
>;

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn cameras(
    mut commands: Commands,
    mood: Res<SceneMood>,
    mut views: Cameras<'_, '_>,
    mut lamps: Query<(Entity, &mut PointLight, &mut Transform), With<RoomLamp>>,
) {
    let mut lamp = None;
    for (entity, camera, at, mut exposure, fog, cache, auto) in &mut views {
        let current = exposure.ev100;
        let base = cache
            .filter(|v| current.to_bits() == v.applied_ev.to_bits())
            .map_or(current, |v| v.ev100);
        let Some(climate) = mood.settings.filter(|_| camera.is_active) else {
            if let Some(saved) = cache {
                exposure.ev100 = base;
                set_fog(&mut commands, entity, saved.fog.clone());
                commands.entity(entity).remove::<BaselineCamera>();
            }
            continue;
        };
        let ev = if auto {
            base
        } else {
            base - exposure_offset(climate)
        };
        if cache.is_none_or(|v| {
            v.atmosphere != climate
                || v.applied_ev.to_bits() != ev.to_bits()
                || v.ev100.to_bits() != base.to_bits()
        }) {
            let original = cache.map_or_else(|| fog.cloned(), |v| v.fog.clone());
            let night = mood.solar.is_some_and(|v| v.night > 0.5);
            set_fog(
                &mut commands,
                entity,
                mist(climate, night).or_else(|| original.clone()),
            );
            exposure.ev100 = ev;
            commands.entity(entity).insert(BaselineCamera {
                ev100: base,
                applied_ev: ev,
                fog: original,
                atmosphere: climate,
            });
        }
        if lamp.is_none() {
            lamp = mood
                .rooms
                .iter()
                .find_map(|r| r.sample(at.translation()))
                .map(|(pos, radius, k)| (pos, radius, k * f32::from(climate.indoor_brightness)));
        }
    }
    // One finite-range lamp, inscribed in the selected room. Never an
    // unbounded ambient light which would leak across walls and outside.
    let mut existing = lamps.iter_mut();
    if let Some((pos, radius, intensity)) = lamp {
        let lumens = intensity * 4.0 * std::f32::consts::PI;
        if let Some((_, mut light, mut transform)) = existing.next() {
            if light.intensity.to_bits() != lumens.to_bits() {
                light.intensity = lumens;
            }
            if light.range.to_bits() != radius.to_bits() {
                light.range = radius;
            }
            if transform.translation != pos {
                transform.translation = pos;
            }
        } else {
            commands.spawn((
                RoomLamp,
                Name::new("Interior fill"),
                PointLight {
                    intensity: lumens,
                    range: radius,
                    color: Color::srgb(1.0, 0.85, 0.63),
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(pos),
            ));
        }
    }
    for (entity, _, _) in existing {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests;
