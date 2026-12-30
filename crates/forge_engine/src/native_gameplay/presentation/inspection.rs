//! Inventory inspection reuses authorized static mesh and material handles.
//! No world camera, body, physics component or source transform is modified.
use super::{GameSession, GameplayRuntime, NativeGameplayUi};
use crate::{gameplay::visuals::GovernedGameplayVisual, scene_camera::OffscreenSceneCamera};
use bevy::{
    camera::{RenderTarget, primitives::Aabb, visibility::RenderLayers},
    light::NotShadowCaster,
    mesh::skinning::SkinnedMesh,
    prelude::*,
    render::render_resource::TextureFormat,
    ui::widget::ImageNode,
};
use forge_core::EntityId;
use forge_gameplay::{AvatarFit, ObjectKind};

const INSPECTION_LAYER: usize = 29;
const SIZE: u32 = 448;

#[derive(Component)]
pub(super) struct Inspect(pub EntityId);

#[derive(Component)]
struct PreviewRoot;

#[derive(Default)]
pub(super) struct Preview {
    root: Option<(Entity, EntityId, Handle<Image>)>,
}

fn preview_node() -> Node {
    Node {
        align_self: AlignSelf::Center,
        width: Val::Px(204.),
        height: Val::Px(204.),
        flex_shrink: 0.,
        ..default()
    }
}

fn pickup(session: &GameSession, item: EntityId, object: EntityId) -> bool {
    session
        .document()
        .object(object)
        .is_some_and(|o| matches!(&o.kind,ObjectKind::Pickup{item:id,..} if *id==item))
}

struct PreviewScene {
    parent: Entity,
    texture: Handle<Image>,
}

fn build_preview(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    node: Entity,
    parts: Vec<(Mesh3d, MeshMaterial3d<StandardMaterial>, Transform)>,
    center: Vec3,
    extent: f32,
) -> PreviewScene {
    let texture = images.add(Image::new_target_texture(
        SIZE,
        SIZE,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let layer = RenderLayers::layer(INSPECTION_LAYER);
    let parent = commands
        .spawn((PreviewRoot, Transform::default(), Visibility::Inherited))
        .id();
    for (mesh, material, mut pose) in parts {
        pose.translation = (pose.translation - center) / extent;
        pose.scale /= extent;
        commands.spawn((
            ChildOf(parent),
            mesh,
            material,
            pose,
            NotShadowCaster,
            layer.clone(),
        ));
    }
    commands.spawn((
        ChildOf(parent),
        OffscreenSceneCamera,
        Camera3d::default(),
        Camera {
            order: -19,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(texture.clone().into()),
        Msaa::Off,
        Transform::from_xyz(0.72, 0.47, 1.29).looking_at(Vec3::ZERO, Vec3::Y),
        layer.clone(),
    ));
    commands.spawn((
        ChildOf(parent),
        PointLight {
            intensity: 270_000.,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(1.0, 2.0, 2.0).looking_at(Vec3::ZERO, Vec3::Y),
        layer,
    ));
    commands
        .entity(node)
        .insert((ImageNode::new(texture.clone()), preview_node()));
    PreviewScene { parent, texture }
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_pass_by_value,
    reason = "Inventory only mirrors the renderable descendants of an authorized pickup"
)]
pub(super) fn project(
    mut commands: Commands,
    runtime: Res<GameplayRuntime>,
    ui: Res<NativeGameplayUi>,
    mut preview: Local<Preview>,
    mut panels: Query<(Entity, &Inspect, Option<&ImageNode>)>,
    roots: Query<(Entity, &GovernedGameplayVisual)>,
    children: Query<&Children>,
    meshes: Query<
        (
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            &GlobalTransform,
            &Aabb,
        ),
        Without<SkinnedMesh>,
    >,
    images: Option<ResMut<Assets<Image>>>,
) {
    let request = panels.single_mut().ok().filter(|_| ui.is_open());
    if let Some((entity, item, handle)) = &preview.root {
        if let Some((node, selection, image)) = request
            && selection.0 == *item
        {
            if image.is_none() {
                commands
                    .entity(node)
                    .insert((ImageNode::new(handle.clone()), preview_node()));
            }
            return;
        }
        commands.entity(*entity).despawn();
        preview.root = None;
    }
    let Some((node, selection, _)) = request else {
        return;
    };
    let Some(mut images) = images else {
        return;
    };
    let session = runtime.session();
    let Some((root, _)) = roots
        .iter()
        .filter(|(_, visual)| pickup(session, selection.0, visual.target))
        .min_by_key(|(_, visual)| visual.target)
    else {
        return;
    };
    let mut lower = Vec3::splat(f32::INFINITY);
    let mut upper = Vec3::splat(f32::NEG_INFINITY);
    let mut parts = Vec::new();
    for child in children.iter_descendants(root) {
        let Ok((mesh, material, global, bounds)) = meshes.get(child) else {
            continue;
        };
        let center = Vec3::from(bounds.center);
        let half = Vec3::from(bounds.half_extents);
        for x in [-half.x, half.x] {
            for y in [-half.y, half.y] {
                for z in [-half.z, half.z] {
                    let v = global.transform_point(center + Vec3::new(x, y, z));
                    lower = lower.min(v);
                    upper = upper.max(v);
                }
            }
        }
        parts.push((mesh.clone(), material.clone(), global.compute_transform()));
    }
    let extent = (upper - lower).length();
    if parts.is_empty() || !extent.is_finite() || extent < 0.0001 {
        return;
    }
    let scene = build_preview(
        &mut commands,
        &mut images,
        node,
        parts,
        (lower + upper) * 0.5,
        extent,
    );
    preview.root = Some((scene.parent, selection.0, scene.texture));
}

// The angle belongs to the viewer. This camera never writes back to the avatar.
#[derive(Component, Default)]
pub struct AvatarPreview(pub f32);

#[derive(Component, Default, Clone, PartialEq, Eq)]
pub struct AvatarStyle(pub String, pub Option<String>);

#[derive(Component)]
pub(super) struct PortraitCamera;

#[derive(Component)]
pub(super) struct PortraitLamp(f32);

#[derive(Default)]
struct Turntable {
    subject: Option<(Entity, u8)>,
    angle: f32,
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct PortraitControls<'w, 's> {
    ui: Option<Res<'w, NativeGameplayUi>>,
    time: Res<'w, Time<Real>>,
    layouts: Query<'w, 's, &'static super::nautical::chrome::LayoutPart>,
    lights: Query<'w, 's, (&'static PortraitLamp, &'static mut PointLight)>,
    turntable: Local<'s, Turntable>,
}

struct Framing {
    rotation: Quat,
    fov: f32,
    light: f32,
}

impl Framing {
    fn projection(&self) -> Projection {
        Projection::Perspective(PerspectiveProjection {
            fov: self.fov,
            ..default()
        })
    }

    fn set_zoom(&self, projection: &mut Mut<'_, Projection>) {
        if let Projection::Perspective(lens) = &**projection
            && lens.fov.total_cmp(&self.fov).is_ne()
        {
            **projection = self.projection();
        }
    }
}

impl PortraitControls<'_, '_> {
    fn framing(&mut self, runtime: &GameplayRuntime, node: Entity, yaw: f32) -> Framing {
        let screen = self
            .layouts
            .get(node)
            .ok()
            .map(|p| p.screen)
            .filter(|s| *s != 0)
            .or_else(|| {
                self.ui
                    .as_deref()?
                    .last_view
                    .as_ref()?
                    .sheet
                    .as_ref()
                    .map(|s| s.screen)
            })
            .unwrap_or_default();
        let defaults = forge_gameplay::ScreenPart::default();
        let part = runtime
            .session()
            .document()
            .game_interface()
            .and_then(|cfg| cfg.screen(screen))
            .and_then(|design| design.parts.get("avatar"))
            .unwrap_or(&defaults);
        // Keep the player's manual rotation independent of the authored turntable.
        if self.turntable.subject != Some((node, screen)) || part.spin == 0 {
            self.turntable.subject = Some((node, screen));
            self.turntable.angle = 0.;
        } else {
            self.turntable.angle = (self.turntable.angle
                + f32::from(part.spin).to_radians() * self.time.delta_secs())
            .rem_euclid(std::f32::consts::TAU);
        }
        let light = f32::from(part.light) / 100.;
        for (base, mut lamp) in &mut self.lights {
            let intensity = base.0 * light;
            if lamp.intensity.total_cmp(&intensity).is_ne() {
                lamp.intensity = intensity;
            }
        }
        // Zoom with the lens so that even a close portrait cannot cross the mesh.
        let base = PerspectiveProjection::default().fov;
        let fov = if part.zoom == 100 {
            base
        } else {
            2. * ((base * 0.5).tan() * 100. / f32::from(part.zoom)).atan()
        };
        Framing {
            rotation: Quat::from_rotation_y(
                yaw + f32::from(part.yaw).to_radians() + self.turntable.angle,
            ) * Quat::from_rotation_x(-f32::from(part.pitch).to_radians()),
            fov,
            light,
        }
    }
}

#[derive(Default)]
pub(super) struct Portrait {
    root: Option<(Entity, Entity, Handle<Image>, Vec<Entity>)>,
    style: AvatarStyle,
}

impl Portrait {
    fn reuse(
        &self,
        commands: &mut Commands,
        cameras: &mut Query<(&mut Transform, &mut Projection), With<PortraitCamera>>,
        framing: &Framing,
        pose: Transform,
        destination: (Entity, Option<&ImageNode>),
        parts: &[Entity],
    ) -> bool {
        let Some((_, camera, texture, previous)) = &self.root else {
            return false;
        };
        if previous.as_slice() != parts {
            return false;
        }
        if let Ok((mut transform, mut projection)) = cameras.get_mut(*camera) {
            framing.set_zoom(&mut projection);
            *transform = pose;
        }
        let (node, image) = destination;
        if image.is_none() {
            commands
                .entity(node)
                .insert(ImageNode::new(texture.clone()));
        }
        true
    }
}

fn portrait_fit(runtime: &GameplayRuntime, style: &AvatarStyle) -> AvatarFit {
    runtime
        .session()
        .document()
        .game_interface()
        .and_then(|cfg| cfg.avatar_fit(&style.0, style.1.as_deref()))
        .cloned()
        .unwrap_or_default()
}

type PortraitMeshes<'w, 's> = Query<
    'w,
    's,
    (
        &'static Mesh3d,
        &'static MeshMaterial3d<StandardMaterial>,
        &'static GlobalTransform,
        &'static Aabb,
        Option<&'static SkinnedMesh>,
    ),
>;

fn measure(meshes: &PortraitMeshes, parts: &[Entity]) -> Option<(Vec3, f32)> {
    let mut lower = Vec3::splat(f32::INFINITY);
    let mut upper = Vec3::splat(f32::NEG_INFINITY);
    for &child in parts {
        let Ok((_, _, transform, bounds, _)) = meshes.get(child) else {
            continue;
        };
        let half = Vec3::from(bounds.half_extents);
        let center = Vec3::from(bounds.center);
        for x in [-half.x, half.x] {
            for y in [-half.y, half.y] {
                for z in [-half.z, half.z] {
                    let point = transform.transform_point(center + Vec3::new(x, y, z));
                    lower = lower.min(point);
                    upper = upper.max(point);
                }
            }
        }
    }
    let size = upper - lower;
    let height = size.y.max(size.x.max(size.z) * 1.44);
    (height.is_finite() && height >= 0.01).then_some(((lower + upper) * 0.5, height))
}

fn subject_material(
    materials: Option<&mut Assets<StandardMaterial>>,
    names: &Query<&Name>,
    fit: &AvatarFit,
    child: Entity,
    material: &MeshMaterial3d<StandardMaterial>,
) -> MeshMaterial3d<StandardMaterial> {
    if fit.mesh_name.is_empty()
        || !names
            .get(child)
            .is_ok_and(|name| name.as_str() == fit.mesh_name)
    {
        return material.clone();
    }
    materials
        .and_then(|cache| crate::gameplay::visuals::equipment::tint(cache, material, fit.tint))
        .unwrap_or_else(|| material.clone())
}

fn finish_portrait(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    parent: Entity,
    node: Entity,
    pose: Transform,
    framing: &Framing,
    layer: RenderLayers,
) -> (Entity, Handle<Image>) {
    let texture = images.add(Image::new_target_texture(
        736,
        1056,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let camera = commands
        .spawn((
            ChildOf(parent),
            PortraitCamera,
            OffscreenSceneCamera,
            Camera3d::default(),
            framing.projection(),
            Camera {
                order: -18,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(texture.clone().into()),
            Msaa::Off,
            pose,
            layer.clone(),
        ))
        .id();
    commands.spawn((
        ChildOf(parent),
        PortraitLamp(400_000.),
        PointLight {
            intensity: 400_000. * framing.light,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.75, 1.3, 1.).looking_at(Vec3::ZERO, Vec3::Y),
        layer,
    ));
    commands
        .entity(node)
        .insert(ImageNode::new(texture.clone()));
    (camera, texture)
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_pass_by_value,
    reason = "Frame only the current player on a separate layer with shared skinning data"
)]
pub(super) fn avatar(
    mut commands: Commands,
    runtime: Res<GameplayRuntime>,
    mut portrait: Local<Portrait>,
    panels: Query<(
        Entity,
        &AvatarPreview,
        &Visibility,
        Option<&ImageNode>,
        Option<&AvatarStyle>,
    )>,
    names: Query<&Name>,
    joints: Query<&GlobalTransform>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    roots: Query<(Entity, &GovernedGameplayVisual, &GlobalTransform)>,
    children: Query<&Children>,
    meshes: PortraitMeshes,
    mut cameras: Query<(&mut Transform, &mut Projection), With<PortraitCamera>>,
    mut controls: PortraitControls,
    images: Option<ResMut<Assets<Image>>>,
) {
    let request = panels
        .iter()
        .find(|(_, _, visibility, _, _)| **visibility != Visibility::Hidden);
    let player = runtime.session().document().player;
    let source = roots.iter().find(|(_, visual, _)| visual.target == player);
    let Some(((node, angle, _, image, style), (root, _, global))) = request.zip(source) else {
        if let Some((parent, ..)) = portrait.root.take() {
            commands.entity(parent).despawn();
        }
        return;
    };
    let style = style.cloned().unwrap_or_default();
    let fit = portrait_fit(&runtime, &style);
    let parts = children
        .iter_descendants(root)
        .filter(|child| meshes.contains(*child))
        .collect::<Vec<_>>();
    if parts.is_empty() {
        return;
    }
    let Some((center, height)) = measure(&meshes, &parts) else {
        return;
    };
    let forward = global.compute_transform().rotation * Vec3::Z;
    let framing = controls.framing(&runtime, node, angle.0 + forward.x.atan2(forward.z));
    let pose = Transform::from_translation(center + framing.rotation * Vec3::Z * height * 1.52)
        .looking_at(center, Vec3::Y);
    if portrait.style == style
        && portrait.reuse(
            &mut commands,
            &mut cameras,
            &framing,
            pose,
            (node, image),
            &parts,
        )
    {
        return;
    }
    if let Some((parent, ..)) = portrait.root.take() {
        commands.entity(parent).despawn();
    }
    let Some(mut images) = images else {
        return;
    };
    let layer = RenderLayers::layer(28);
    let parent = commands
        .spawn((PreviewRoot, Transform::default(), Visibility::Inherited))
        .id();
    let width = f32::from(fit.build_percent) / 100.;
    let proportions = Vec3::new(width, f32::from(fit.height_percent) / 100., width);
    let framed = |world: &GlobalTransform| {
        let mut pose = world.compute_transform();
        pose.translation = center + (pose.translation - center) * proportions;
        pose.scale *= proportions;
        pose
    };
    let mut skeleton = std::collections::BTreeMap::new();
    for &child in &parts {
        let Ok((mesh, material, world, _, skin)) = meshes.get(child) else {
            continue;
        };
        let color = subject_material(materials.as_deref_mut(), &names, &fit, child, material);
        let mut mirror = skin.cloned();
        if let Some(skin) = mirror.as_mut() {
            for joint in &mut skin.joints {
                if let Ok(transform) = joints.get(*joint) {
                    *joint = *skeleton.entry(*joint).or_insert_with(|| {
                        commands.spawn((ChildOf(parent), framed(transform))).id()
                    });
                }
            }
        }
        let mut entity = commands.spawn((
            ChildOf(parent),
            mesh.clone(),
            color,
            framed(world),
            NotShadowCaster,
            layer.clone(),
        ));
        if let Some(skin) = mirror {
            entity.insert(skin);
        }
    }
    let (camera, texture) = finish_portrait(
        &mut commands,
        &mut images,
        parent,
        node,
        pose,
        &framing,
        layer,
    );
    portrait.style = style;
    portrait.root = Some((parent, camera, texture, parts));
}

// A seat model can dress a portrait only. It never becomes a gameplay placement.
#[derive(Resource)]
struct Wardrobe(Handle<bevy::gltf::Gltf>);
pub fn install_party_portrait(app: &mut App) {
    let handle = app
        .world()
        .resource::<AssetServer>()
        .load("avatars/party-01.glb");
    app.insert_resource(Wardrobe(handle))
        .add_systems(Update, party_portrait);
}
#[derive(Component)]
struct DressingCamera;
#[derive(Default)]
struct DressingRoom(Option<(Entity, Entity, Handle<Image>)>);
#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    reason = "Offscreen wardrobe scene and its render target follow the preview node"
)]
fn party_portrait(
    mut commands: Commands,
    wardrobe: Res<Wardrobe>,
    models: Res<Assets<bevy::gltf::Gltf>>,
    mut images: ResMut<Assets<Image>>,
    mut state: Local<DressingRoom>,
    panels: Query<(Entity, &AvatarPreview, &Visibility, Has<ImageNode>)>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<DressingCamera>>,
    runtime: Res<GameplayRuntime>,
    mut controls: PortraitControls,
) {
    use bevy::world_serialization::WorldAssetRoot;
    let Some((panel, angle, _, ready)) =
        panels.iter().find(|(_, _, v, _)| **v != Visibility::Hidden)
    else {
        if let Some((root, ..)) = state.0.take() {
            commands.entity(root).despawn();
        }
        return;
    };
    let center = Vec3::Y * 1.15;
    let framing = controls.framing(&runtime, panel, angle.0);
    let pose = Transform::from_translation(center + framing.rotation * Vec3::Z * 3.74)
        .looking_at(center, Vec3::Y);
    if let Some((_, camera, target)) = &state.0 {
        if let Ok((mut camera, mut projection)) = cameras.get_mut(*camera) {
            framing.set_zoom(&mut projection);
            *camera = pose;
        }
        if !ready {
            commands
                .entity(panel)
                .insert(ImageNode::new(target.clone()));
        }
        return;
    }
    let Some(model) = models.get(&wardrobe.0) else {
        return;
    };
    let Some(scene) = model.scenes.first() else {
        return;
    };
    let target = images.add(Image::new_target_texture(
        736,
        1056,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let layer = RenderLayers::layer(28);
    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    commands
        .spawn((
            ChildOf(root),
            WorldAssetRoot(scene.clone()),
            Transform::default(),
            Visibility::Hidden,
        ))
        .observe(dress);
    let camera = commands
        .spawn((
            ChildOf(root),
            DressingCamera,
            OffscreenSceneCamera,
            Camera3d::default(),
            framing.projection(),
            Camera {
                order: -18,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            Msaa::Off,
            pose,
            layer.clone(),
        ))
        .id();
    for (from, lux, color) in [
        (Vec3::new(1.2, 1.3, 1.), 8300., Color::srgb(1., 0.88, 0.70)),
        (Vec3::new(-1., 1., -1.), 11500., Color::srgb(0.39, 0.85, 1.)),
    ] {
        commands.spawn((
            ChildOf(root),
            PortraitLamp(lux * 67.),
            PointLight {
                intensity: lux * 67. * framing.light,
                color,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(center + from * 1.25),
            layer.clone(),
        ));
    }
    commands
        .entity(panel)
        .insert(ImageNode::new(target.clone()));
    state.0 = Some((root, camera, target));
}
#[allow(
    clippy::needless_pass_by_value,
    reason = "Isolate the whole glTF instance before making it visible"
)]
fn dress(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    wardrobe: Res<Wardrobe>,
    models: Res<Assets<bevy::gltf::Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut players: Query<&mut AnimationPlayer>,
) {
    for child in children.iter_descendants(ready.entity) {
        commands
            .entity(child)
            .insert((RenderLayers::layer(28), NotShadowCaster));
        if let Ok(mut player) = players.get_mut(child)
            && let Some(clip) = models
                .get(&wardrobe.0)
                .and_then(|model| model.named_animations.get("Idle"))
        {
            let (graph, node) = AnimationGraph::from_clip(clip.clone());
            player.play(node).repeat();
            commands
                .entity(child)
                .insert(AnimationGraphHandle(graphs.add(graph)));
        }
    }
    commands.entity(ready.entity).insert(Visibility::Inherited);
}
