//! Visual Valley presentation only. The authoring head and collision geometry stay canonical.
use super::*;
use bevy::{
    light::DirectionalLightShadowMap,
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
};
use forge_engine::{VisualValleyTerrainMaterial, scene_look::SceneMood};
use forge_project::zone_authoring::{
    ZoneAuthoringHead,
    look::{SceneAtmosphere, SceneLook, Weather},
};
mod meadow;

#[derive(Resource)]
pub struct Policy(pub forge_project::VisualValleyQualityProfileDocument);
#[derive(Default, Resource)]
pub struct Preview {
    minute: Option<f32>,
    restore: bool,
    last: i32,
    frames: Vec<f32>,
}
impl Preview {
    pub fn playing(&self) -> bool {
        self.minute.is_some() && self.last >= 0
    }
    pub fn cycle(&mut self, command: &str) {
        self.minute = command
            .split_whitespace()
            .nth(1)
            .and_then(|v| v.parse::<u16>().ok())
            .filter(|v| *v < 1440)
            .map(f32::from);
        self.restore = self.minute.is_none();
        self.last = -1;
    }
}
pub fn prepare(app: &mut App, terrain: &forge_project::TerrainDocument) -> ProbeResult<()> {
    let policy = app
        .world_mut()
        .remove_resource::<Policy>()
        .ok_or("Profil manquant")?;
    app.add_plugins(forge_engine::VisualValleyTerrainQualityPlugin::new(
        terrain,
        policy.0,
        forge_project::VisualQualityTier::High,
    )?);
    Ok(())
}
pub fn install(app: &mut App) -> ProbeResult<()> {
    app.init_resource::<Preview>()
        .insert_resource(DirectionalLightShadowMap { size: 2048 })
        .add_plugins(forge_engine::CloudLayerPreviewPlugin::new(
            forge_project::CloudLayerSettings {
                seed: 723,
                altitude_m: 620.,
                pattern_scale_m: 3600.,
                coverage: 0.43,
                opacity: 0.66,
                wind_xz_m_per_second: [5., 1.8],
            },
        )?)
        .add_systems(PostStartup, setup)
        .add_systems(Update, measure);
    meadow::install(app);
    Ok(())
}
fn setup(
    mut commands: Commands,
    views: Query<Entity, With<Camera3d>>,
    mut terrain: ResMut<Assets<VisualValleyTerrainMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    for e in &views {
        commands.entity(e).insert((
            Msaa::Off,
            ScreenSpaceAmbientOcclusion {
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
                ..default()
            },
        ));
    }
    for (_, m) in terrain.iter_mut() {
        let ext = &mut m.extension;
        ext.grass_color_roughness = Vec4::new(0.052, 0.139, 0.047, 0.85);
        ext.earth_color_roughness = Vec4::new(0.184, 0.111, 0.062, 0.82);
        ext.rock_color_roughness = Vec4::new(0.195, 0.191, 0.174, 0.69);
        ext.rock_metallic_reflectance = Vec4::new(0., 0.42, 0., 0.);
        // Repeatable band-limited fibres and pits for the common palette shader.
        let mut pixels = Vec::with_capacity(128 * 128);
        for y in 0..128u32 {
            for x in 0..128u32 {
                let grain = (x + y * 128 + 7).wrapping_mul(0x9e3779b9);
                let noise = (grain ^ (grain >> 13)).wrapping_mul(0x85ebca6b) >> 24;
                let u = x as f32 * std::f32::consts::TAU / 128.;
                let v = y as f32 * std::f32::consts::TAU / 128.;
                let veins =
                    (7. * u + 4. * v + (3. * v).cos() * 1.9).sin() * (5. * u - 3. * v).cos();
                let pores = (21. * u + 13. * v + veins * 3.).sin();
                pixels.push(
                    (47. + noise as f32 * 0.62 + veins * 46. + pores * 19.).clamp(0., 255.) as u8,
                );
            }
        }
        let mut tex = Image::new(
            bevy::render::render_resource::Extent3d {
                width: 128,
                height: 128,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            pixels,
            bevy::render::render_resource::TextureFormat::R8Unorm,
            default(),
        );
        use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
        tex.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        ext.detail_texture = images.add(tex);
        println!("N17 palette PBR · texture de relief 128²");
    }
}
fn measure(time: Res<Time<Real>>, mut preview: ResMut<Preview>) {
    if std::env::var_os("N2_CHECK").is_some() && time.elapsed_secs() > 5. {
        preview.frames.push(time.delta_secs() * 1000.);
    }
}
pub fn report(w: &World) -> Result<(), String> {
    let mut frames = w.resource::<Preview>().frames.clone();
    if frames.is_empty() {
        return Err("Aucune trame mesurée.".into());
    }
    frames.sort_by(f32::total_cmp);
    let len = frames.len();
    let tail = len.div_ceil(100);
    let lod = w.resource::<forge_engine::TerrainLodProjectionStats>();
    let cloud = w.resource::<forge_engine::CloudPreviewObservation>();
    println!(
        "N18–22 · {} trames · moyenne {:.2} ms · p95 {:.2} ms · 1 % bas {:.1} i/s · terrain {} {} maillages · nuages {} · herbe {}",
        len,
        frames.iter().sum::<f32>() / len as f32,
        frames[(len * 95).div_ceil(100) - 1],
        1000. * tail as f32 / frames[len - tail..].iter().sum::<f32>(),
        lod.status,
        lod.derived_meshes,
        cloud.status,
        meadow::count(w)
    );
    if lod.derived_meshes == 0 || cloud.visible_domes == 0 || meadow::count(w) == 0 {
        return Err("Rendu incomplet.".into());
    }
    Ok(())
}
pub fn preview(w: &mut World, h: &ZoneAuthoringHead, web: &wry::WebView) -> Result<(), String> {
    let dt = w.resource::<Time>().delta_secs();
    let mut player = w.resource_mut::<Preview>();
    if player.restore {
        player.restore = false;
        w.insert_resource(SceneMood::from_head(h)?);
        web.evaluate_script("clock24(null)")
            .map_err(|e| e.to_string())?;
    } else if let Some(value) = player.minute {
        let now = (value + dt * 24.) % 1440.;
        player.minute = Some(now);
        let minute = now as u16;
        if player.last == i32::from(minute / 3) {
            return Ok(());
        }
        player.last = i32::from(minute / 3);
        let mut view = h.clone();
        let look = view.corrections.scene_look.get_or_insert(SceneLook {
            version: 1,
            project_id: h.base.terrain.project_id,
            palette: None,
            atmosphere: None,
        });
        look.atmosphere
            .get_or_insert(SceneAtmosphere {
                minute,
                weather: Weather::Clear,
                exposure_tenths: 0,
                indoor_brightness: 700,
            })
            .minute = minute;
        w.insert_resource(SceneMood::from_head(&view)?);
        web.evaluate_script(&format!(
            "clock24('{:02} h {:02}')",
            minute / 60,
            minute % 60
        ))
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
