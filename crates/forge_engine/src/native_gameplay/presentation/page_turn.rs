//! Flexible paper, isolated from the scene and gameplay camera.
//! Integrate unit tangents from the spine so each strip keeps its arc length.
use super::{NativeGameplayUi, Page, UiFont};
use crate::{player_controller::LocalPlayerPreferences, scene_camera::OffscreenSceneCamera};
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    mesh::Indices,
    prelude::*,
    render::render_resource::{PrimitiveTopology, TextureFormat},
};
use std::f32::consts::PI;

const SEGMENTS: u16 = 48;
const ROWS: u16 = 16;
pub(super) const SECONDS: f32 = 0.76;
#[derive(Component)]
pub(super) struct LeafSurface;
struct Turning {
    root: Entity,
    image: Handle<Image>,
    mesh: Handle<Mesh>,
    elapsed: f32,
    reverse: bool,
}
#[derive(Default)]
pub(super) struct BookState {
    current: Option<(Page, usize)>,
    turning: Option<Turning>,
}
fn paper(progress: f32, reverse: bool) -> Mesh {
    let phase = progress.clamp(0., 1.);
    let angle = PI * phase * phase * (3. - 2. * phase);
    let lift = angle.sin();
    let side = if reverse { -1. } else { 1. };
    let mut positions = Vec::new();
    let mut uv = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for row in 0..=ROWS {
        let down = f32::from(row) / f32::from(ROWS);
        let mut edge = Vec3::new(0., (0.5 - down) * 1.69 + 0.024, 0.);
        for column in 0..=SEGMENTS {
            let across = f32::from(column) / f32::from(SEGMENTS);
            // The outside corner leads the turn. The bound edge stays fixed.
            let theta = angle + lift * (0.94 * (across - 0.44) + 0.41 * (down - 0.5) * across);
            if column != 0 {
                edge +=
                    Vec3::new(side * theta.cos(), 0., theta.sin()) * (1.315 / f32::from(SEGMENTS));
            }
            positions.push(edge.to_array());
            uv.push([0.524 + 0.425 * across, 0.055 + down * 0.83]);
            let shade = (0.61 + 0.37 * theta.cos().abs()) * (0.73 + 0.27 * (across * 10.).min(1.));
            colors.push([shade, shade, shade, 1.0_f32]);
            if row != 0 && column != 0 {
                let lower = row * (SEGMENTS + 1) + column;
                let upper = lower - SEGMENTS - 1;
                indices.extend_from_slice(&[upper - 1, lower - 1, lower, upper - 1, lower, upper]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U16(indices))
    .with_computed_smooth_normals()
}

fn build_turn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
    texture: Handle<Image>,
    backwards: bool,
) -> Turning {
    let image = images.add(Image::new_target_texture(
        1056,
        704,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let layer = RenderLayers::layer(27);
    let mesh = meshes.add(paper(0., backwards));
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(texture),
        unlit: true,
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    commands.spawn((
        ChildOf(root),
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material),
        layer.clone(),
        bevy::light::NotShadowCaster,
        bevy::camera::visibility::NoFrustumCulling,
    ));
    commands.spawn((
        ChildOf(root),
        OffscreenSceneCamera,
        Camera3d::default(),
        Camera {
            order: -17,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Msaa::Off,
        Projection::Perspective(PerspectiveProjection {
            fov: 2. * (1.0_f32 / 7.).atan(),
            ..default()
        }),
        Transform::from_xyz(0., -0.8, 7.).looking_at(Vec3::ZERO, Vec3::Y),
        layer,
    ));
    Turning {
        root,
        image,
        mesh,
        elapsed: 0.,
        reverse: backwards,
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    reason = "Offscreen animation owns no gameplay state"
)]
pub(super) fn animate(
    mut commands: Commands,
    ui: Res<NativeGameplayUi>,
    font: Option<Res<UiFont>>,
    clock: Res<Time<Real>>,
    preferences: Option<Res<LocalPlayerPreferences>>,
    images: Option<ResMut<Assets<Image>>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut surfaces: Query<&mut ImageNode, With<LeafSurface>>,
    mut state: Local<BookState>,
) {
    let target = ui
        .last_view
        .as_ref()
        .and_then(|v| v.sheet.as_ref())
        .filter(|s| {
            ui.open && s.design.show_art && matches!(s.page, Page::Journal | Page::Spellbook)
        })
        .map(|s| (s.page, s.leaf));
    // Do not skip the arc if the first frame compiles a material pipeline.
    if let Some(turn) = state.turning.as_mut() {
        turn.elapsed += clock.delta_secs().min(0.06);
    }
    let changed = target != state.current;
    let backwards = target
        .zip(state.current)
        .is_some_and(|((p, i), (old, j))| p == old && i < j);
    state.current = target;
    let reduced = preferences
        .as_deref()
        .is_some_and(|p| p.get().reduce_motion);
    if (changed
        || target.is_none()
        || reduced
        || state.turning.as_ref().is_some_and(|a| a.elapsed >= SECONDS))
        && let Some(old) = state.turning.take()
    {
        commands.entity(old.root).despawn();
        for mut image in &mut surfaces {
            image.color = Color::NONE;
            image.image = Handle::default();
        }
    }
    if target.is_none() || reduced {
        return;
    }
    let Some(mut meshes) = meshes else { return };
    if changed {
        let (Some(mut images), Some(mut materials), Some(texture)) = (
            images,
            materials,
            font.as_deref().and_then(|f| f.2.as_ref()),
        ) else {
            return;
        };
        state.turning = Some(build_turn(
            &mut commands,
            &mut meshes,
            &mut images,
            &mut materials,
            texture.clone(),
            backwards,
        ));
    }
    if let Some(turn) = &state.turning {
        let t = turn.elapsed / SECONDS;
        if let Some(mut mesh) = meshes.get_mut(&turn.mesh) {
            *mesh = paper(t, turn.reverse);
        }
        for mut surface in &mut surfaces {
            surface.image = turn.image.clone();
            surface.color = Color::srgba(1., 1., 1., (t.min(1. - t) * 9.).clamp(0., 1.));
        }
    }
}
