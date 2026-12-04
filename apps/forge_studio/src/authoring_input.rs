//! The imported editor still honors the stored ground-bounce preference.
use serde::{Deserialize, Serialize};

const GRAPHICS_PREFERENCE_KEY: &str = "forge.studio.tidewater.graphics.v1";

/// Exclusive owner of temporal jitter. FXAA remains an independent spatial pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum TemporalMode {
    #[default]
    Off,
    BevyTaa,
    SourceResolve,
}

/// Two-state surface lighting preference; stored as a boolean for compatibility.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(from = "bool", into = "bool")]
pub(super) enum UnderwaterLighting {
    #[default]
    Enabled,
    Disabled,
}

impl From<bool> for UnderwaterLighting {
    fn from(enabled: bool) -> Self {
        if enabled {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }
}

impl From<UnderwaterLighting> for bool {
    fn from(value: UnderwaterLighting) -> Self {
        value == UnderwaterLighting::Enabled
    }
}

thread_local! {
    static GRAPHICS: std::cell::Cell<PlaytestGraphics> = const { std::cell::Cell::new(PlaytestGraphics::DEFAULT) };
    static GRAPHICS_LOADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Local presentation preferences for the imported Tidewater playtest.
/// They never mutate the authored zone or its accepted source snapshot.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlaytestGraphics {
    pub(super) auto_exposure: bool,
    pub(super) fxaa: bool,
    #[serde(default)]
    pub(super) temporal_mode: TemporalMode,
    #[serde(default = "immersion_enabled_default")]
    pub(super) underwater: bool,
    #[serde(default = "shaft_strength_default")]
    pub(super) underwater_shafts: f32,
    #[serde(default)]
    pub(super) underwater_lighting: UnderwaterLighting,
    #[serde(default = "caustics_strength_default")]
    pub(super) underwater_caustics: f32,
    #[serde(default)]
    pub(super) underwater_shadow_refraction: UnderwaterLighting,
    pub(super) water_refraction_capture: UnderwaterLighting,
    pub(super) exposure_ev: f32,
    pub(super) saturation: f32,
    pub(super) contrast: f32,
    pub(super) ambient_occlusion: f32,
    pub(super) bounce_light: f32,
    pub(super) lens_flare: f32,
    pub(super) air_haze: f32,
    pub(super) sharpen: f32,
    pub(super) bloom: f32,
    pub(super) vignette: f32,
    pub(super) film_grain: f32,
    pub(super) motion_blur_degrees: f32,
}

impl PlaytestGraphics {
    pub(super) const DEFAULT: Self = Self {
        auto_exposure: true,
        fxaa: true,
        temporal_mode: TemporalMode::Off,
        underwater: true,
        underwater_shafts: 1.0,
        underwater_lighting: UnderwaterLighting::Enabled,
        underwater_caustics: 0.75,
        underwater_shadow_refraction: UnderwaterLighting::Enabled,
        water_refraction_capture: UnderwaterLighting::Enabled,
        exposure_ev: 0.1,
        saturation: 1.06,
        contrast: 1.04,
        ambient_occlusion: 1.0,
        bounce_light: 1.0,
        lens_flare: 1.0,
        air_haze: 1.6,
        sharpen: 0.2,
        bloom: 0.05,
        vignette: 0.28,
        film_grain: 0.012,
        motion_blur_degrees: 180.0,
    };

    fn valid(self) -> bool {
        (-2.0..=2.0).contains(&self.exposure_ev)
            && (0.0..=2.0).contains(&self.underwater_shafts)
            && (0.0..=4.0).contains(&self.underwater_caustics)
            && (0.0..=2.0).contains(&self.saturation)
            && (0.5..=1.5).contains(&self.contrast)
            && (0.0..=2.0).contains(&self.ambient_occlusion)
            && (0.0..=2.0).contains(&self.bounce_light)
            && (0.0..=2.0).contains(&self.lens_flare)
            && (0.0..=4.0).contains(&self.air_haze)
            && (0.0..=1.0).contains(&self.sharpen)
            && (0.0..=0.3).contains(&self.bloom)
            && (0.0..=1.0).contains(&self.vignette)
            && (0.0..=0.06).contains(&self.film_grain)
            && (0.0..=360.0).contains(&self.motion_blur_degrees)
    }
}

const fn caustics_strength_default() -> f32 {
    0.75
}

const fn immersion_enabled_default() -> bool {
    true
}

const fn shaft_strength_default() -> f32 {
    1.0
}

pub(super) fn graphics() -> PlaytestGraphics {
    GRAPHICS_LOADED.with(|loaded| {
        if !loaded.replace(true) {
            let saved = web_sys::window()
                .and_then(|window| window.local_storage().ok().flatten())
                .and_then(|storage| storage.get_item(GRAPHICS_PREFERENCE_KEY).ok().flatten())
                .and_then(|json| {
                    (json.len() <= 4096)
                        .then(|| serde_json::from_str::<PlaytestGraphics>(&json).ok())
                        .flatten()
                })
                .filter(|value| value.valid());
            if let Some(saved) = saved {
                GRAPHICS.with(|slot| slot.set(saved));
            }
        }
    });
    GRAPHICS.with(std::cell::Cell::get)
}
