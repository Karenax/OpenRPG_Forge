//! Governed model children share their existing gameplay body's identity and physics.
use super::GameplayBody;
use crate::DomainEntityId;
use bevy::{
    asset::LoadState,
    gltf::GltfAssetLabel,
    prelude::*,
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstance, WorldInstanceSpawner},
};
use forge_core::EntityId;
use forge_gameplay::GameplayDocument;
use forge_project::module_gameplay_visuals::{GameplayVisualBinding, VisualAssetPin};
use std::collections::BTreeMap;

mod animation;
pub(crate) mod equipment;
pub use animation::{
    ReplicaGestureTargets, ReplicaVisualHand, VisualContactSamples, collect_visual_contacts,
    unique_joint_owners,
};

/// Visible fallback cue only; physical shape and game state remain on the parent.
#[derive(Component)]
pub(super) struct FallbackDoorHandle;

/// Geometry for a fallback door, confined to its authored physical bounds.
#[must_use]
pub fn fallback_door_dimensions(half: Vec3) -> (f32, f32, f32) {
    let leaf_half_depth = (half.z * 0.65).min(half.x * 0.08);
    let handle_radius = (half.x.min(half.y) * 0.14).min(half.z * 0.2).min(0.09);
    let handle_z = leaf_half_depth + handle_radius * 0.4;
    (leaf_half_depth, handle_radius, handle_z)
}

/// Add two inherited, non-colliding cues to an unmodelled door body.
pub fn spawn_fallback_door_handles(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    body: Entity,
    half: Vec3,
) {
    let (_, radius, z) = fallback_door_dimensions(half);
    let mesh = meshes.add(Sphere::new(radius));
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.95, 0.95),
        unlit: true,
        ..default()
    });
    for side in [-1.0, 1.0] {
        commands.spawn((
            Name::new("Fallback door handle"),
            FallbackDoorHandle,
            Visibility::Inherited,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(half.x * 0.55, 0.0, side * z),
            ChildOf(body),
        ));
    }
}

/// Local heading only. The controller capsule and authored child pose stay unchanged.
#[derive(Component)]
pub struct PlayerVisualPivot;

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy borrows system parameters"
)]
fn follow_player_heading(
    snapshot: Option<Res<crate::player_controller::PlayerRuntimeSnapshot>>,
    mut pivots: Query<&mut Transform, With<PlayerVisualPivot>>,
) {
    let Some(yaw) = snapshot
        .map(|s| s.camera_yaw_radians)
        .filter(|y| y.is_finite())
    else {
        return;
    };
    for mut pivot in &mut pivots {
        pivot.rotation = Quat::from_rotation_y(yaw);
    }
}

pub struct GameplayVisualModel {
    pub pin: VisualAssetPin,
    pub asset_path: String,
}

#[derive(Component, Clone, Debug)]
pub struct GovernedGameplayVisual {
    pub target: EntityId,
    pub pin: VisualAssetPin,
}

#[derive(Resource, Default)]
pub struct GameplayVisualStatus {
    pub expected: usize,
    pub spawned: usize,
    pub ready: usize,
    pub error: Option<String>,
    /// Animation failures retain the model's static pose.
    pub animation_issues: Vec<String>,
}

/// Confirmed visual phases supplied by a replica adapter, keyed by governed actor.
/// This resource never changes gameplay or collision state.
#[derive(Resource, Default)]
pub struct ReplicaGesturePhases(pub BTreeMap<EntityId, f32>);

#[derive(Resource, Default)]
pub(super) struct GameplayVisualPlan {
    entries: BTreeMap<EntityId, ProjectedVisual>,
    player: Option<EntityId>,
}

impl GameplayVisualPlan {
    pub(super) fn contains(&self, id: EntityId) -> bool {
        self.entries.contains_key(&id)
    }
}

struct ProjectedVisual {
    pin: VisualAssetPin,
    contact_anchor: Option<forge_project::module_gameplay_visuals::VisualContactAnchor>,
    scene: Handle<WorldAsset>,
    transform: Transform,
    animation: Option<(
        Handle<bevy::gltf::Gltf>,
        forge_project::module_gameplay_visuals::GameplayAnimationProfile,
    )>,
}

/// Configure `AssetPlugin.file_path` to the admitted package root before this call.
/// Model paths are relative GLBs; only the module adapter supplies them.
pub fn install(
    app: &mut App,
    document: &GameplayDocument,
    bindings: &[GameplayVisualBinding],
    models: &[GameplayVisualModel],
) -> Result<(), String> {
    let pins = models.iter().map(|model| model.pin).collect::<Vec<_>>();
    forge_project::module_gameplay_visuals::validate_for_document(bindings, document, &pins)?;
    let mut plan = GameplayVisualPlan {
        player: Some(document.player),
        ..default()
    };
    if !bindings.is_empty() {
        let server = app
            .world()
            .get_resource::<AssetServer>()
            .ok_or("AssetPlugin is required for governed gameplay models")?;
        for binding in bindings {
            let mut matching = models.iter().filter(|model| model.pin == binding.asset);
            let model = matching.next().ok_or("Governed gameplay model is absent")?;
            if matching.next().is_some() {
                return Err("Duplicate governed gameplay model pin".into());
            }
            let path = &model.asset_path;
            if !path.is_ascii()
                || path.contains(['\\', ':'])
                || path.chars().any(char::is_control)
                || path
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
                || !std::path::Path::new(path)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("glb"))
            {
                return Err("Governed gameplay model requires a relative GLB path".into());
            }
            let local = binding.local_transform;
            plan.entries.insert(
                binding.entity_id,
                ProjectedVisual {
                    pin: binding.asset,
                    contact_anchor: binding.contact_anchor.clone(),
                    scene: server.load(GltfAssetLabel::Scene(0).from_asset(path.clone())),
                    transform: Transform {
                        translation: Vec3::new(
                            local.translation_m.x,
                            local.translation_m.y,
                            local.translation_m.z,
                        ),
                        rotation: Quat::from_xyzw(
                            local.rotation.x,
                            local.rotation.y,
                            local.rotation.z,
                            local.rotation.w,
                        ),
                        scale: Vec3::new(local.scale.x, local.scale.y, local.scale.z),
                    },
                    animation: binding
                        .animation
                        .as_ref()
                        .map(|profile| (server.load(path.clone()), profile.clone())),
                },
            );
        }
    }
    equipment::install(app);
    app.insert_resource(GameplayVisualStatus {
        expected: plan.entries.len(),
        ..default()
    })
    .insert_resource(plan);
    if bindings.iter().any(|binding| binding.animation.is_some()) {
        app.add_systems(
            Update,
            (follow_player_heading, animation::bind, animation::drive).chain(),
        );
    }
    Ok(())
}

/// Attach admitted visuals to replica bodies without starting a local simulation.
pub fn project_replicas(app: &mut App) {
    app.add_systems(PostStartup, attach)
        .add_systems(PostUpdate, observe);
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy borrows system parameters"
)]
pub(super) fn attach(
    mut commands: Commands,
    plan: Res<GameplayVisualPlan>,
    mut status: ResMut<GameplayVisualStatus>,
    bodies: Query<(Entity, &DomainEntityId), With<GameplayBody>>,
    player: Query<Entity, With<crate::player_controller::ForgePlayerCharacter>>,
) {
    status.expected = plan.entries.len();
    let mut targets = BTreeMap::new();
    for (entity, id) in &bodies {
        if plan.entries.contains_key(&id.0) && targets.insert(id.0, entity).is_some() {
            status.error = Some(format!("Duplicate gameplay body for visual: {}", id.0));
            return;
        }
    }
    let mut local_player = None;
    if let Some(id) = plan.player.filter(|id| plan.entries.contains_key(id))
        && !targets.contains_key(&id)
    {
        let Ok(entity) = player.single() else {
            status.error =
                Some("The player body for the governed visual is absent or ambiguous".into());
            return;
        };
        local_player = Some(entity);
        targets.insert(id, entity);
    }
    if targets.len() != plan.entries.len() {
        status.error = Some("A governed visual has no projected gameplay body".into());
        return;
    }
    for (id, visual) in &plan.entries {
        let body = targets[id];
        // Keep identity, material, collider and physical pose on the authoritative body.
        if let Some(forge_project::module_gameplay_visuals::VisualContactAnchor {
            anchor:
                forge_project::module_gameplay_visuals::VisualContactAnchorKind::Handle {
                    local_offset_m,
                },
            ..
        }) = &visual.contact_anchor
        {
            commands.entity(body).insert(animation::VisualHandle {
                target: *id,
                offset: Vec3::new(local_offset_m.x, local_offset_m.y, local_offset_m.z),
            });
        }
        commands
            .entity(body)
            .queue(crate::mesh_visibility::remove_mesh3d);
        let pivot = if local_player == Some(body) && visual.animation.is_some() {
            commands
                .spawn((
                    PlayerVisualPivot,
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(body),
                ))
                .id()
        } else {
            body
        };
        let mut entity = commands.spawn((
            Name::new(format!("Governed gameplay visual · {id}")),
            WorldAssetRoot(visual.scene.clone()),
            // Route skinned descendants through the same native caster as animated avatars.
            crate::source_shadows::casters::scene::NativeSkinnedShadowRoot,
            visual.transform,
            ChildOf(pivot),
            GovernedGameplayVisual {
                target: *id,
                pin: visual.pin,
            },
        ));
        if let Some((gltf, profile)) = &visual.animation {
            entity.insert(animation::Pending {
                gltf: gltf.clone(),
                profile: profile.clone(),
                body: pivot,
                target: *id,
                contact_anchor: visual.contact_anchor.clone(),
            });
        }
        status.spawned += 1;
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy borrows system parameters"
)]
pub(super) fn observe(
    mut status: ResMut<GameplayVisualStatus>,
    server: Option<Res<AssetServer>>,
    spawner: Option<Res<WorldInstanceSpawner>>,
    visuals: Query<(&WorldAssetRoot, Option<&WorldInstance>), With<GovernedGameplayVisual>>,
    meshes: Query<(), With<Mesh3d>>,
) {
    if status.expected == 0 || status.error.is_some() {
        return;
    }
    let (Some(server), Some(spawner)) = (server, spawner) else {
        status.error = Some("Governed gameplay scene services are absent".into());
        return;
    };
    let mut ready = 0;
    for (root, instance) in &visuals {
        if let Some(LoadState::Failed(error)) = server.get_load_state(root.0.id()) {
            status.error = Some(format!("Governed gameplay model load failed: {error}"));
            return;
        }
        let Some(instance) = instance else {
            continue;
        };
        if spawner.instance_is_ready(**instance) && server.is_loaded_with_dependencies(root.0.id())
        {
            if !spawner
                .iter_instance_entities(**instance)
                .any(|entity| meshes.contains(entity))
            {
                status.error = Some("Governed gameplay model contains no rendered mesh".into());
                return;
            }
            ready += 1;
        }
    }
    status.ready = ready;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_rapier3d::prelude::Collider;

    fn fixture(bound: bool) -> (App, Entity, EntityId, VisualAssetPin) {
        let id = EntityId::deterministic("governed-body");
        let pin = VisualAssetPin {
            asset_id: forge_core::AssetId::deterministic("governed-model"),
            sha256: forge_core::bytes_sha256(b"model"),
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut classes = bevy::camera::visibility::VisibilityClass::default();
        classes.push(std::any::TypeId::of::<Mesh3d>());
        classes.push(std::any::TypeId::of::<Mesh2d>());
        let body = app
            .world_mut()
            .spawn((
                DomainEntityId(id),
                GameplayBody::default(),
                Mesh3d(Handle::default()),
                MeshMaterial3d::<StandardMaterial>(Handle::default()),
                classes,
                Collider::cuboid(0.4, 0.5, 0.6),
                Transform::from_xyz(2.0, 3.0, 4.0),
            ))
            .id();
        let mut plan = GameplayVisualPlan::default();
        if bound {
            plan.entries.insert(
                id,
                ProjectedVisual {
                    pin,
                    contact_anchor: None,
                    scene: Handle::default(),
                    transform: Transform::from_xyz(0.0, -0.5, 0.0),
                    animation: None,
                },
            );
        }
        app.insert_resource(plan)
            .init_resource::<GameplayVisualStatus>()
            .add_systems(Startup, attach);
        (app, body, id, pin)
    }

    #[test]
    fn explicitly_bound_player_uses_the_existing_controller_body() {
        let (mut app, body, id, _) = fixture(true);
        app.world_mut().entity_mut(body).remove::<GameplayBody>();
        app.world_mut()
            .entity_mut(body)
            .insert(crate::player_controller::ForgePlayerCharacter);
        app.world_mut().resource_mut::<GameplayVisualPlan>().player = Some(id);
        app.update();
        assert!(
            app.world()
                .resource::<GameplayVisualStatus>()
                .error
                .is_none()
        );
        let mut visuals = app
            .world_mut()
            .query::<(&ChildOf, &GovernedGameplayVisual)>();
        assert!(
            visuals
                .iter(app.world())
                .any(|(parent, visual)| parent.parent() == body && visual.target == id)
        );
    }

    #[test]
    fn governed_child_replaces_only_marker_mesh_preserving_gameplay_body_and_transform() {
        let (mut app, body, id, pin) = fixture(true);
        app.update();
        let entity = app.world().entity(body);
        assert_eq!(entity.get::<DomainEntityId>().unwrap().0, id);
        assert!(entity.get::<GameplayBody>().is_some());
        assert!(entity.get::<Collider>().is_some());
        assert_eq!(
            entity.get::<Transform>().unwrap().translation,
            Vec3::new(2.0, 3.0, 4.0)
        );
        assert!(entity.get::<Mesh3d>().is_none());
        assert!(entity.get::<MeshMaterial3d<StandardMaterial>>().is_some());
        assert_eq!(
            entity
                .get::<bevy::camera::visibility::VisibilityClass>()
                .unwrap()
                .as_slice(),
            &[std::any::TypeId::of::<Mesh2d>()]
        );
        let mut query = app.world_mut().query::<(
            &GovernedGameplayVisual,
            &ChildOf,
            &Transform,
            &WorldAssetRoot,
        )>();
        let (visual, parent, transform, _) = query.single(app.world()).unwrap();
        assert_eq!(visual.target, id);
        assert_eq!(visual.pin, pin);
        assert_eq!(parent.parent(), body);
        assert_eq!(transform.translation, Vec3::new(0.0, -0.5, 0.0));
    }

    #[test]
    fn unbound_gameplay_body_keeps_its_existing_marker() {
        let (mut app, body, _, _) = fixture(false);
        app.update();
        assert!(app.world().entity(body).get::<Mesh3d>().is_some());
        assert!(
            app.world()
                .get::<bevy::camera::visibility::VisibilityClass>(body)
                .unwrap()
                .contains(&std::any::TypeId::of::<Mesh3d>())
        );
    }

    #[test]
    fn missing_gameplay_projection_is_an_error_instead_of_an_unbound_model() {
        let (mut app, body, _, _) = fixture(true);
        app.world_mut().despawn(body);
        app.update();
        assert!(
            app.world()
                .resource::<GameplayVisualStatus>()
                .error
                .is_some()
        );
    }
}

#[cfg(test)]
mod heading_tests {
    use super::*;
    use crate::player_controller::PlayerRuntimeSnapshot;

    #[test]
    fn only_visual_pivot_turns_and_invalid_heading_keeps_last_pose() {
        let mut app = App::new();
        app.add_systems(Update, follow_player_heading);
        let body = Transform::from_xyz(3., 1., 5.);
        let root = app.world_mut().spawn(body).id();
        let pivot = app
            .world_mut()
            .spawn((PlayerVisualPivot, Transform::IDENTITY, ChildOf(root)))
            .id();
        let authored = Transform::from_xyz(0., -0.9, 0.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI));
        let model = app.world_mut().spawn((authored, ChildOf(pivot))).id();
        for yaw in [std::f32::consts::PI, f32::NAN] {
            app.insert_resource(PlayerRuntimeSnapshot {
                camera_yaw_radians: yaw,
                ..default()
            });
            app.update();
            assert_eq!(app.world().get::<Transform>(root), Some(&body));
            assert_eq!(app.world().get::<Transform>(model), Some(&authored));
            let transform = app.world().get::<Transform>(pivot).unwrap();
            assert_eq!(transform.translation, Vec3::ZERO);
            assert!((transform.rotation * Vec3::NEG_Z - Vec3::Z).length() < 1e-5);
        }
    }
}
