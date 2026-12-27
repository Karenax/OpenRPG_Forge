//! Read-only overlays of rendered meshes, synchronized Rapier shapes and published navigation.
use crate::{
    DomainEntityId,
    navigation::{NavigationRuntime, NavigationStatus},
};
use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use bevy_rapier3d::{
    prelude::{RapierContextColliders, RapierContextEntityLink},
    rapier::parry::shape::Shape,
};

const MAX_LAYER_LINES: usize = 12_000;
const MAX_LAYER_TRIANGLES: usize = 20_000;
const MAX_LAYER_OBJECTS: usize = 2_048;
const RADIUS_M: f32 = 160.0;

pub type DiagnosticCameraFilter = (
    crate::source_sky::preview::SceneCameraFilter,
    Without<crate::ForgePlayerCamera>,
);

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct SceneGeometryDiagnostics {
    pub visible_mesh: bool,
    pub colliders: bool,
    pub navigation: bool,
    pub selected: Option<forge_core::EntityId>,
}

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct SceneGeometryObservation {
    pub visible_meshes: usize,
    pub solid_colliders: usize,
    pub navigation_triangles: usize,
    pub navigation_available: bool,
    pub navigation_status: Option<NavigationStatus>,
    pub lines: usize,
    pub truncated: bool,
}

pub struct SceneGeometryDiagnosticsPlugin;
impl Plugin for SceneGeometryDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneGeometryDiagnostics>()
            .init_resource::<SceneGeometryObservation>()
            .add_systems(Last, draw);
    }
}

fn near(point: Vec3, center: Vec3) -> bool {
    point.distance_squared(center) <= RADIUS_M * RADIUS_M
}

struct Lines<'a, 'w, 's> {
    gizmos: &'a mut Gizmos<'w, 's>,
    observation: &'a mut SceneGeometryObservation,
    center: Vec3,
    examined: usize,
    emitted: usize,
}
impl Lines<'_, '_, '_> {
    fn reset_layer(&mut self) {
        self.examined = 0;
        self.emitted = 0;
    }

    fn triangle(&mut self, points: [Vec3; 3], color: Color) -> bool {
        if self.examined >= MAX_LAYER_TRIANGLES || self.emitted + 3 > MAX_LAYER_LINES {
            self.observation.truncated = true;
            return false;
        }
        self.examined += 1;
        if !points.iter().any(|point| near(*point, self.center)) {
            return true;
        }
        for i in 0..3 {
            self.gizmos.line(points[i], points[(i + 1) % 3], color);
        }
        self.observation.lines += 3;
        self.emitted += 3;
        true
    }
}

#[must_use]
pub fn diagnostic_camera(
    cameras: &Query<
        (
            Entity,
            &GlobalTransform,
            &Camera,
            Option<&bevy::camera::RenderTarget>,
        ),
        DiagnosticCameraFilter,
    >,
) -> Option<GlobalTransform> {
    cameras
        .iter()
        .filter(|(_, _, camera, target)| {
            camera.is_active
                && target
                    .is_none_or(|target| matches!(target, bevy::camera::RenderTarget::Window(_)))
        })
        .max_by_key(|(entity, _, camera, _)| (camera.order, std::cmp::Reverse(entity.to_bits())))
        .map(|(_, transform, _, _)| *transform)
}

type OwnerComponents = (
    Option<&'static DomainEntityId>,
    Option<&'static crate::physics::ManualPlacementProjection>,
    Option<&'static crate::physics::PathSurfaceColliderIdentity>,
    Option<&'static ChildOf>,
);

#[derive(bevy::ecs::system::SystemParam)]
struct GeometrySource<'w, 's> {
    settings: Res<'w, SceneGeometryDiagnostics>,
    camera: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            &'static Camera,
            Option<&'static bevy::camera::RenderTarget>,
        ),
        DiagnosticCameraFilter,
    >,
    meshes: Res<'w, Assets<Mesh>>,
    visible: Query<
        'w,
        's,
        (
            Entity,
            &'static Mesh3d,
            &'static GlobalTransform,
            Option<&'static InheritedVisibility>,
        ),
    >,
    colliders: Query<'w, 's, (Entity, &'static RapierContextEntityLink)>,
    contexts: Query<'w, 's, &'static RapierContextColliders>,
    owners: Query<'w, 's, OwnerComponents>,
    navigation: Option<Res<'w, NavigationRuntime>>,
}

fn draw(
    source: GeometrySource,
    mut observation: ResMut<SceneGeometryObservation>,
    mut gizmos: Gizmos,
) {
    let settings = &source.settings;
    let navigation_status = source
        .navigation
        .as_deref()
        .and_then(NavigationRuntime::inspection_status);
    *observation = SceneGeometryObservation {
        navigation_available: matches!(
            navigation_status,
            Some(NavigationStatus::Ready | NavigationStatus::EmptySource)
        ),
        navigation_status,
        ..default()
    };
    if !settings.visible_mesh && !settings.colliders && !settings.navigation {
        return;
    }
    let Some(camera) = diagnostic_camera(&source.camera) else {
        return;
    };
    let center = camera.translation();
    let mut lines = Lines {
        gizmos: &mut gizmos,
        observation: &mut observation,
        center,
        examined: 0,
        emitted: 0,
    };
    if settings.visible_mesh {
        source.draw_meshes(&mut lines);
    }
    if settings.colliders {
        source.draw_colliders(&mut lines);
    }
    if settings.navigation
        && let Some(navigation) = source.navigation
    {
        lines.reset_layer();
        for (_, _, triangle) in navigation.diagnostic_triangles() {
            let completed =
                lines.triangle(triangle.map(Vec3::from_array), Color::srgb(0.25, 1.0, 0.4));
            lines.observation.navigation_triangles += 1;
            if !completed {
                break;
            }
        }
    }
}

impl GeometrySource<'_, '_> {
    fn owner(&self, mut entity: Entity) -> Option<forge_core::EntityId> {
        for _ in 0..64 {
            let Ok((id, placement, path, parent)) = self.owners.get(entity) else {
                break;
            };
            if let Some(id) = id {
                return Some(id.0);
            }
            if let Some(placement) = placement {
                return Some(placement.0.id);
            }
            if let Some(path) = path {
                return Some(path.0);
            }
            let Some(parent) = parent else { break };
            entity = parent.parent();
        }
        None
    }

    fn color(&self, entity: Entity, normal: Color) -> Color {
        if self.settings.selected.is_some() && self.owner(entity) == self.settings.selected {
            Color::srgb(1.0, 1.0, 1.0)
        } else {
            normal
        }
    }

    fn draw_meshes(&self, lines: &mut Lines) {
        let center = lines.center;
        lines.reset_layer();
        for (index, (entity, handle, transform, visibility)) in self.visible.iter().enumerate() {
            if index >= MAX_LAYER_OBJECTS {
                lines.observation.truncated = true;
                break;
            }
            if visibility.is_some_and(|visibility| !visibility.get()) {
                continue;
            }
            let Some(mesh) = self.meshes.get(&handle.0) else {
                continue;
            };
            if mesh.primitive_topology() != bevy::mesh::PrimitiveTopology::TriangleList {
                continue;
            }
            let Some(VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            if !near(transform.translation(), center) {
                continue;
            }
            let tint = self.color(entity, Color::srgb(0.35, 0.75, 1.0));
            let mut emit = |indices: [usize; 3]| {
                if let [Some(a), Some(b), Some(c)] = indices.map(|i| vertices.get(i)) {
                    lines.triangle(
                        [a, b, c].map(|p| transform.transform_point(Vec3::from_array(*p))),
                        tint,
                    )
                } else {
                    // Invalid indices still consume the inspection budget.
                    lines.triangle([Vec3::splat(f32::INFINITY); 3], tint)
                }
            };
            match mesh.indices() {
                Some(Indices::U16(indices)) => {
                    for tri in indices.as_chunks::<3>().0 {
                        if !emit([
                            usize::from(tri[0]),
                            usize::from(tri[1]),
                            usize::from(tri[2]),
                        ]) {
                            break;
                        }
                    }
                }
                Some(Indices::U32(indices)) => {
                    for tri in indices.as_chunks::<3>().0 {
                        if !emit([tri[0] as usize, tri[1] as usize, tri[2] as usize]) {
                            break;
                        }
                    }
                }
                None => {
                    for i in (0..vertices.len().saturating_sub(2)).step_by(3) {
                        if !emit([i, i + 1, i + 2]) {
                            break;
                        }
                    }
                }
            }
            lines.observation.visible_meshes += 1;
            if lines.examined >= MAX_LAYER_TRIANGLES || lines.emitted + 3 > MAX_LAYER_LINES {
                break;
            }
        }
    }

    fn draw_colliders(&self, lines: &mut Lines) {
        let center = lines.center;
        lines.reset_layer();
        let mut shape_budget = MAX_LAYER_OBJECTS;
        for (index, (entity, link)) in self.colliders.iter().enumerate() {
            if index >= MAX_LAYER_OBJECTS {
                lines.observation.truncated = true;
                break;
            }
            let Ok(context) = self.contexts.get(link.0) else {
                continue;
            };
            let Some(handle) = context.entity2collider().get(&entity) else {
                continue;
            };
            let Some(collider) = context.colliders.get(*handle) else {
                continue;
            };
            if !collider.is_enabled() || collider.is_sensor() {
                continue;
            }
            let bounds = collider.compute_aabb();
            let closest = center.clamp(bounds.mins, bounds.maxs);
            if !near(closest, center) {
                continue;
            }
            let transform = bevy_rapier3d::utils::iso_to_transform(collider.position());
            let tint = self.color(entity, Color::srgb(1.0, 0.55, 0.15));
            let completed = collider_triangles(
                collider.shape(),
                transform,
                &mut |points| lines.triangle(points, tint),
                0,
                &mut shape_budget,
            );
            lines.observation.solid_colliders += 1;
            if !completed {
                lines.observation.truncated = true;
                break;
            }
        }
    }
}

fn collider_triangles(
    shape: &dyn Shape,
    transform: Transform,
    emit: &mut impl FnMut([Vec3; 3]) -> bool,
    depth: usize,
    shape_budget: &mut usize,
) -> bool {
    if depth > 16 || *shape_budget == 0 {
        return false;
    }
    *shape_budget -= 1;
    let triangle = |points: [[f32; 3]; 3], emit: &mut dyn FnMut([Vec3; 3]) -> bool| {
        emit(points.map(|p| transform.transform_point(Vec3::from_array(p))))
    };
    let indexed = |(vertices, indices): (Vec<Vec3>, Vec<[u32; 3]>),
                   emit: &mut dyn FnMut([Vec3; 3]) -> bool| {
        for [a, b, c] in indices {
            if !triangle(
                [
                    vertices[a as usize].to_array(),
                    vertices[b as usize].to_array(),
                    vertices[c as usize].to_array(),
                ],
                emit,
            ) {
                return false;
            }
        }
        true
    };
    if let Some(mesh) = shape.as_trimesh() {
        for tri in mesh.triangles() {
            if !triangle([tri.a.to_array(), tri.b.to_array(), tri.c.to_array()], emit) {
                return false;
            }
        }
    } else if let Some(field) = shape.as_heightfield() {
        for tri in field.triangles() {
            if !triangle([tri.a.to_array(), tri.b.to_array(), tri.c.to_array()], emit) {
                return false;
            }
        }
    } else if let Some(shape) = shape.as_cuboid() {
        return indexed(shape.to_trimesh(), emit);
    } else if let Some(shape) = shape.as_convex_polyhedron() {
        return indexed(shape.to_trimesh(), emit);
    } else if let Some(shape) = shape.as_ball() {
        return indexed(shape.to_trimesh(12, 8), emit);
    } else if let Some(shape) = shape.as_capsule() {
        return indexed(shape.to_trimesh(12, 8), emit);
    } else if let Some(shape) = shape.as_cylinder() {
        return indexed(shape.to_trimesh(12), emit);
    } else if let Some(shape) = shape.as_cone() {
        return indexed(shape.to_trimesh(12), emit);
    } else if let Some(compound) = shape.as_compound() {
        for (pose, child) in compound.shapes() {
            let local = bevy_rapier3d::utils::iso_to_transform(pose);
            if !collider_triangles(
                child.as_ref(),
                transform.mul_transform(local),
                emit,
                depth + 1,
                shape_budget,
            ) {
                return false;
            }
        }
    } else if let Some(tri) = shape.as_triangle() {
        return triangle([tri.a.to_array(), tri.b.to_array(), tri.c.to_array()], emit);
    } else {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_rapier3d::prelude::Collider;

    #[test]
    fn hollow_arch_uses_each_installed_shape_without_filling_the_opening() {
        let arch = Collider::compound(vec![
            (
                Vec3::new(-2.0, 1.0, 0.0),
                Quat::IDENTITY,
                Collider::cuboid(0.5, 1.0, 0.5),
            ),
            (
                Vec3::new(2.0, 1.0, 0.0),
                Quat::IDENTITY,
                Collider::cuboid(0.5, 1.0, 0.5),
            ),
            (
                Vec3::new(0.0, 2.5, 0.0),
                Quat::IDENTITY,
                Collider::cuboid(2.5, 0.5, 0.5),
            ),
        ]);
        let mut triangles = Vec::new();
        let mut budget = MAX_LAYER_OBJECTS;
        collider_triangles(
            arch.raw.as_ref(),
            Transform::IDENTITY,
            &mut |tri| {
                triangles.push(tri);
                true
            },
            0,
            &mut budget,
        );
        assert_eq!(triangles.len(), 36);
        assert!(
            triangles
                .iter()
                .flatten()
                .all(|p| p.x.abs() >= 1.5 || p.y >= 2.0)
        );
    }

    #[test]
    fn visible_geometry_alone_never_creates_navigation() {
        let navigation = NavigationRuntime::default();
        assert_eq!(navigation.diagnostic_triangles().count(), 0);
        let mut world = World::new();
        let entity = world.spawn(Transform::IDENTITY).id();
        assert!(world.get::<Collider>(entity).is_none());
        assert_eq!(navigation.diagnostic_triangles().count(), 0);
    }
}
