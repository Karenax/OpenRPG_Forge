//! One hidden source-scene host shared by preview and persisted placements.
//! Frames and ordinary primitive bindings are explicit host inputs. Admission
//! does not reveal the scene or qualify its GPU passes, camera or render queue.
use super::{
    source_graph_context,
    source_graph_intake::{self, SceneIntake},
    source_graph_lights, source_graph_state,
};
use crate::{
    source_graph::{
        SourceGraphDerivedRecordAnchor, SourceGraphSamplerSettings, SourceGraphUniforms,
    },
    source_graph_frame,
    source_graph_resources::{self, RegisteredScene},
    source_graph_scene_attachment::{
        self as source_graph_scene, AttachedScene, OrdinaryPrimitive, SourceSceneAttached,
    },
    source_graph_scene_geometry::SourcePrimitiveKey,
};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "../../forge_assets/tests/support/source_graph_fixture.rs"]
pub(crate) mod source_graph_test_fixture;

/// Explicit admission policy for one source-scene mount transaction.
/// `Legacy` keeps every existing caller on the unchanged assembly route.
#[derive(Clone, Copy)]
enum SourceProgramAdmission<'a> {
    Legacy,
    DerivedAnchors {
        anchors: &'a [SourceGraphDerivedRecordAnchor],
        mask_sampler: Option<SourceGraphSamplerSettings>,
    },
}

pub struct SourceSceneHost {
    pub root: Entity,
    pub attached: AttachedScene,
    pub registered: RegisteredScene,
    pub original_state: Option<source_graph_state::StatePlan>,
    pub object_basis: Option<source_graph_context::ObjectBasis>,
    pub source_document: serde_json::Value,
    pub carrier_sha256: forge_core::ContentHash,
    pub particle_instances: Vec<crate::source_particle_host::HostedSourceParticle>,
    pub collider_projection: Option<crate::source_collider_projection::ColliderProjection>,
    pub collider_scene_projection: Option<crate::source_collider_scene::ColliderSceneProjection>,
}

#[derive(Component)]
struct ShadowLayer(usize);

impl SourceSceneHost {
    /// Highest-detail declared LOD primitives for a one-shot render probe.
    /// The current camera LOD decision remains authoritative for the visible
    /// scene; this selection only prevents a distant object from having no
    /// enabled level when its projection is first qualified.
    #[must_use]
    pub fn probe_primitives(&self, world: &World) -> Vec<Entity> {
        let Some(state) = &self.original_state else {
            return self.attached.primitives.clone();
        };
        if state.lod_groups.is_empty() {
            return self.attached.primitives.clone();
        }
        let Some(indices) = state.first_lod_level_nodes() else {
            return self.attached.primitives.clone();
        };
        let nodes: BTreeSet<Entity> = indices
            .iter()
            .filter_map(|index| self.attached.nodes.get(index).copied())
            .collect();
        let selected: Vec<Entity> = self
            .attached
            .primitives
            .iter()
            .copied()
            .filter(|primitive| {
                world
                    .get::<ChildOf>(*primitive)
                    .is_some_and(|parent| nodes.contains(&parent.parent()))
            })
            .collect();
        if selected.is_empty() {
            self.attached.primitives.clone()
        } else {
            selected
        }
    }

    /// Roll back a just-mounted, unpublished host while preserving its root.
    /// The caller must not attach foreign children before this transaction ends.
    pub fn rollback_unpublished(mut self, world: &mut World) {
        self.remove_colliders(world);
        self.release_particle_instances(world);
        for entity in self
            .attached
            .nodes
            .values()
            .copied()
            .chain(self.attached.primitives.iter().copied())
        {
            if entity != self.root && world.get_entity(entity).is_ok() {
                world.despawn(entity);
            }
        }
        if let Ok(mut root) = world.get_entity_mut(self.root) {
            root.remove::<(
                SourceSceneAttached,
                ShadowLayer,
                source_graph_state::OriginalLodDriverPending,
            )>();
        }
    }

    pub fn invalidate_particle_frames(&self, world: &mut World) {
        for instance in &self.particle_instances {
            instance.invalidate_current_frame(world);
        }
    }
    pub fn cancel_particle_frames(&self, world: &mut World) {
        for instance in &self.particle_instances {
            instance.cancel_current_frame(world);
        }
    }
    pub fn update_particle_frames(
        &self,
        world: &mut World,
        source_world: Mat4,
        camera_world: Mat4,
        clip_from_view: Mat4,
    ) -> Result<(), String> {
        self.update_particle_frames_inner(world, source_world, camera_world, clip_from_view, false)
    }

    pub(crate) fn update_particle_frames_for_camera(
        &self,
        world: &mut World,
        source_world: Mat4,
        camera_world: Mat4,
        clip_from_view: Mat4,
    ) -> Result<(), String> {
        self.update_particle_frames_inner(world, source_world, camera_world, clip_from_view, true)
    }

    fn update_particle_frames_inner(
        &self,
        world: &mut World,
        source_world: Mat4,
        camera_world: Mat4,
        clip_from_view: Mat4,
        scene_bound: bool,
    ) -> Result<(), String> {
        if self.particle_instances.is_empty() {
            return Ok(());
        }
        let basis = self
            .object_basis
            .ok_or("Declared source object basis unavailable")?;
        if scene_bound {
            crate::source_particle_host::HostedSourceParticle::update_scene_frames_for_camera(
                world,
                &self.particle_instances,
                source_world,
                basis.target_from_source,
                camera_world,
                clip_from_view,
            )
        } else {
            crate::source_particle_host::HostedSourceParticle::update_scene_frames(
                world,
                &self.particle_instances,
                source_world,
                basis.target_from_source,
                camera_world,
                clip_from_view,
            )
        }
    }
    pub fn install_particle_package(
        &mut self,
        world: &mut World,
        carrier: &[u8],
        package: &forge_assets::source_particle_transport::ResolvedSourceParticleTransport,
        slots: &[(u64, u64)],
    ) -> Result<(), String> {
        if !self.particle_instances.is_empty() {
            return Err("Source host already owns particle instances".into());
        }
        if forge_core::bytes_sha256(carrier) != self.carrier_sha256 {
            return Err("Particle carrier differs from attached host".into());
        }
        self.particle_instances = crate::source_particle_host::HostedSourceParticle::install_batch(
            world,
            package,
            self.carrier_sha256,
            &self.attached.nodes,
            &self.registered.bindings.source_materials,
            slots,
        )?;
        let materials: std::collections::BTreeSet<_> = package
            .contract
            .owners
            .iter()
            .filter_map(|owner| {
                self.registered
                    .bindings
                    .source_materials
                    .get(&(owner.source_node, owner.source_material))
                    .map(Handle::id)
            })
            .collect();
        for &entity in &self.attached.primitives {
            if world
                .get::<MeshMaterial3d<crate::source_graph::SourceGraphMaterial>>(entity)
                .is_some_and(|material| materials.contains(&material.0.id()))
            {
                // GPU particle positions are not bounded by the static carrier
                // vertices. Source activation and LOD still govern these draws.
                world
                    .entity_mut(entity)
                    .insert(bevy::camera::visibility::NoFrustumCulling);
            }
        }
        Ok(())
    }

    pub fn release_particle_instances(&mut self, world: &mut World) {
        for instance in &mut self.particle_instances {
            instance.release(world);
        }
        self.particle_instances.clear();
    }

    /// Resolve measured contacts only with explicit target-scene settings.
    /// The source offset and original observations remain distinct from target
    /// skin; success does not qualify native simulation or reveal the scene.
    pub fn install_physics_package_with_settings(
        &mut self,
        world: &mut World,
        carrier: &[u8],
        wire: &[u8],
        expected_manifest: forge_core::ContentHash,
        settings: &crate::source_physics_contacts::ContactSceneSettings,
    ) -> Result<usize, String> {
        let package = forge_assets::source_physics_package::SourcePhysicsPackage::decode(
            wire,
            self.carrier_sha256,
            expected_manifest,
        )?;
        self.install_decoded_physics_package_with_settings(world, carrier, &package, settings)
    }

    fn resolve_physics_package<'a>(
        &self,
        carrier: &'a [u8],
        package: &forge_assets::source_physics_package::SourcePhysicsPackage,
    ) -> Result<forge_assets::source_physics_package::ResolvedSourcePhysics<'a>, String> {
        if self.carrier_sha256 != package.carrier_sha256 {
            return Err("Physics package or carrier differs from the attached host".into());
        }
        package.resolve_for_carrier(carrier, super::source_graph_route::carrier_budget())
    }

    pub(crate) fn install_decoded_physics_package_with_settings(
        &mut self,
        world: &mut World,
        carrier: &[u8],
        package: &forge_assets::source_physics_package::SourcePhysicsPackage,
        settings: &crate::source_physics_contacts::ContactSceneSettings,
    ) -> Result<usize, String> {
        let (glb, components) = self.resolve_physics_package(carrier, package)?;
        let contacts =
            crate::source_physics_contacts::contacts_from_transport(&components, settings)?;
        let cooking = crate::source_physics_transport::cooking_from_transport(
            &glb,
            components,
            &settings.evidence,
        )?;
        self.install_source_colliders(world, &glb, &cooking, &contacts)
    }

    /// Consume a binary package only with the manifest pin from the governed
    /// library revision. The carrier pin is recomputed from the model bytes.
    pub fn install_physics_package(
        &mut self,
        world: &mut World,
        carrier: &[u8],
        wire: &[u8],
        expected_manifest: forge_core::ContentHash,
        contacts: &BTreeMap<(String, String), crate::source_collider_projection::ContactPolicy>,
    ) -> Result<usize, String> {
        let package = forge_assets::source_physics_package::SourcePhysicsPackage::decode(
            wire,
            self.carrier_sha256,
            expected_manifest,
        )?;
        let (glb, components) = self.resolve_physics_package(carrier, &package)?;
        let evidence = format!(
            "source-physics-transport SHA-256 {expected_manifest}; native equivalence unqualified"
        );
        let cooking =
            crate::source_physics_transport::cooking_from_transport(&glb, components, &evidence)?;
        self.install_source_colliders(world, &glb, &cooking, contacts)
    }

    /// Read a pinned transport for the full carrier and install its shapes with
    /// caller-supplied contact policy. The resolver never receives provenance
    /// paths, only validated relative candidate paths.
    pub fn install_physics_transport(
        &mut self,
        world: &mut World,
        carrier: &[u8],
        manifest: &[u8],
        expected_manifest: forge_core::ContentHash,
        resolve: impl FnMut(&str) -> Result<Vec<u8>, String>,
        contacts: &BTreeMap<(String, String), crate::source_collider_projection::ContactPolicy>,
    ) -> Result<usize, String> {
        let carrier_sha256 = forge_core::bytes_sha256(carrier);
        if self.carrier_sha256 != carrier_sha256 {
            return Err("Physics carrier differs from the attached host".into());
        }
        let glb = super::source_graph_route::read(carrier)?
            .ok_or("Source physics carrier declaration absent")?;
        let components = forge_assets::source_physics_transport::read_source_physics_transport(
            manifest,
            expected_manifest,
            carrier_sha256,
            &glb,
            resolve,
        )?;
        let evidence = format!(
            "source-physics-transport SHA-256 {expected_manifest}; native equivalence unqualified"
        );
        let cooking =
            crate::source_physics_transport::cooking_from_transport(&glb, components, &evidence)?;
        self.install_source_colliders(world, &glb, &cooking, contacts)
    }

    /// Install the declared collision batch under the same source node entities.
    /// The caller supplies resolved physical policy with provenance. Render
    /// visibility and LOD decisions do not enable or disable these colliders.
    pub fn install_colliders(
        &mut self,
        world: &mut World,
        policies: &BTreeMap<(String, String), crate::source_collider_projection::ContactPolicy>,
    ) -> Result<usize, String> {
        if self.collider_projection.is_some()
            || self.collider_scene_projection.is_some()
            || world.get::<SourceSceneAttached>(self.root).is_none()
        {
            return Err("Source collision host missing or already owns a projection".into());
        }
        let basis = self
            .object_basis
            .ok_or("Source collider object basis absent")?;
        let projection = crate::source_collider_projection::attach(
            world,
            self.root,
            &self.source_document,
            basis.target_from_source,
            &self.attached.nodes,
            policies,
        )?;
        let count = projection.entities.len();
        self.collider_projection = Some(projection);
        Ok(count)
    }

    /// Mount the complete box/mesh batch for this exact admitted source carrier.
    /// Caller-supplied cooking/contact evidence never implies render admission.
    pub fn install_source_colliders(
        &mut self,
        world: &mut World,
        glb: &forge_assets::source_graph_glb::SourceGraphGlb<'_>,
        cooking: &BTreeMap<(String, String), crate::source_mesh_colliders::MeshCookingPolicy>,
        contacts: &BTreeMap<(String, String), crate::source_collider_projection::ContactPolicy>,
    ) -> Result<usize, String> {
        if self.collider_projection.is_some()
            || self.collider_scene_projection.is_some()
            || world.get::<SourceSceneAttached>(self.root).is_none()
            || glb.document() != &self.source_document
        {
            return Err("Source collision host missing, occupied or carrier differs".into());
        }
        let basis = self
            .object_basis
            .ok_or("Source collider object basis absent")?;
        let projection = crate::source_collider_scene::attach(
            world,
            self.root,
            glb,
            basis.target_from_source,
            &self.attached.nodes,
            cooking,
            contacts,
        )?;
        let count = projection.observation_count();
        self.collider_scene_projection = Some(projection);
        Ok(count)
    }

    /// Remove owned collision children without changing source nodes or draws.
    pub fn remove_colliders(&mut self, world: &mut World) -> usize {
        let mut count = 0;
        if let Some(projection) = self.collider_projection.take() {
            count += projection.entities.len();
            projection.clear(world);
        }
        if let Some(projection) = self.collider_scene_projection.take() {
            count += projection.observation_count();
            projection.clear(world);
        }
        count
    }

    /// Select source LODs from the caller's current perspective camera.
    /// Success does not reveal this host or qualify its GPU passes.
    pub fn update_lod(
        &self,
        world: &mut World,
        camera: &super::source_graph_lod::LodCamera,
    ) -> Result<Vec<super::source_graph_lod::LodDecision>, String> {
        let result = (|| {
            let state = self
                .original_state
                .as_ref()
                .ok_or("Source renderer state absent")?;
            let basis = self.object_basis.ok_or("Source object basis absent")?;
            super::source_graph_lod::update(
                world,
                self.root,
                &self.attached.nodes,
                &self.attached.primitives,
                state,
                basis.target_from_source,
                camera,
            )
        })();
        if result.is_err()
            && let Ok(mut root) = world.get_entity_mut(self.root)
        {
            root.insert(Visibility::Hidden);
        }
        result
    }

    /// The caller reserves a private layer; no asset or pack selects it.
    /// Source disabled shadows are preserved. A failed batch stays hidden and
    /// rolls back only newly created routes, never a previously borrowed route.
    pub fn install_shadow_routes(&self, world: &mut World, layer: usize) -> Result<usize, String> {
        use crate::source_graph::{
            SourceGraphMaterial, SourceGraphShadowRoute, install_source_graph_shadow_route,
            uninstall_source_graph_shadow_route,
        };
        let mut installed = Vec::new();
        let result = (|| {
            if world.get::<SourceSceneAttached>(self.root).is_none() {
                return Err("Source shadow host is no longer attached".to_owned());
            }
            if world
                .get::<ShadowLayer>(self.root)
                .is_some_and(|old| old.0 != layer)
            {
                return Err("Source host already owns a different shadow layer".to_owned());
            }
            let mut count = 0;
            for draw in &self.attached.primitives {
                if world
                    .get::<MeshMaterial3d<SourceGraphMaterial>>(*draw)
                    .is_none()
                {
                    continue;
                }
                let original = world
                    .get::<source_graph_state::OriginalRendererState>(*draw)
                    .ok_or("Source shadow route requires original renderer state")?;
                match original.shadow_casting_mode {
                    0 => continue,
                    1 => {}
                    _ => return Err("Source shadow mode is not admitted".to_owned()),
                }
                let existed = world.get::<SourceGraphShadowRoute>(*draw).is_some();
                install_source_graph_shadow_route(world, *draw, layer).map_err(str::to_owned)?;
                if !existed {
                    installed.push(*draw);
                }
                count += 1;
            }
            Ok(count)
        })();
        match result {
            Ok(count) => {
                world.entity_mut(self.root).insert(ShadowLayer(layer));
                Ok(count)
            }
            Err(mut error) => {
                for draw in installed.into_iter().rev() {
                    if let Err(reason) = uninstall_source_graph_shadow_route(world, draw) {
                        use std::fmt::Write as _;
                        let _ = write!(error, "; shadow rollback refused: {reason}");
                    }
                }
                if let Ok(mut root) = world.get_entity_mut(self.root) {
                    root.insert(Visibility::Hidden);
                }
                Err(error)
            }
        }
    }

    fn validate_shadow_routes(&self, world: &World) -> Result<(), String> {
        use crate::source_graph::{
            SourceGraphMaterial, SourceGraphShadowRoute, SourceGraphShadowRouteStatus,
        };
        let Some(layer) = world.get::<ShadowLayer>(self.root) else {
            return Ok(());
        };
        for draw in &self.attached.primitives {
            if world
                .get::<MeshMaterial3d<SourceGraphMaterial>>(*draw)
                .is_none()
            {
                continue;
            }
            let original = world
                .get::<source_graph_state::OriginalRendererState>(*draw)
                .ok_or("Original source renderer state disappeared")?;
            if original.shadow_casting_mode == 0 {
                if world.get::<SourceGraphShadowRoute>(*draw).is_some() {
                    return Err("Disabled source renderer acquired a shadow route".into());
                }
                continue;
            }
            let route = world
                .get::<SourceGraphShadowRoute>(*draw)
                .ok_or("Expected source shadow route disappeared")?;
            let expected_status = if route.enabled {
                SourceGraphShadowRouteStatus::Ready
            } else {
                SourceGraphShadowRouteStatus::Disabled
            };
            if let Some(SourceGraphShadowRouteStatus::Refused(reason)) =
                world.get::<SourceGraphShadowRouteStatus>(*draw)
            {
                return Err(format!("Source shadow route refused: {reason}"));
            }
            if original.shadow_casting_mode != 1
                || route.private_layer != layer.0
                || world.get::<SourceGraphShadowRouteStatus>(*draw) != Some(&expected_status)
            {
                return Err("Source shadow route is not ready on its reserved layer".into());
            }
        }
        Ok(())
    }
    /// Called after transform propagation. Decoder modes remain owned by the
    /// admitted resident material; no captured time or old scale is reused.
    pub fn update_runtime_frame(
        &self,
        world: &mut World,
        frame: &source_graph_context::HostFrame,
    ) -> Result<usize, String> {
        let contexts = (|| {
            let basis = self
                .object_basis
                .ok_or("Source scene has no declared object basis")?;
            let materials = world
                .get_resource::<Assets<crate::source_graph::SourceGraphMaterial>>()
                .ok_or("Admitted source materials unavailable")?;
            let mut contexts = BTreeMap::new();
            for (key, handle) in &self.registered.bindings.source_materials {
                let entity = self
                    .attached
                    .nodes
                    .get(&key.0)
                    .ok_or("Current source node absent")?;
                let matrix = world
                    .get::<GlobalTransform>(*entity)
                    .ok_or("Current composed source transform absent")?
                    .to_matrix();
                let modes = materials
                    .get(handle)
                    .ok_or("Current source material absent")?
                    .extension
                    .source
                    .normal_decode_modes;
                contexts.insert(*key, frame.uniform(basis, matrix, modes)?);
            }
            Ok::<_, String>(contexts)
        })();
        match contexts {
            Ok(contexts) => self.update_frame(world, &contexts),
            Err(error) => {
                if let Ok(mut root) = world.get_entity_mut(self.root) {
                    root.insert(Visibility::Hidden);
                }
                Err(error)
            }
        }
    }
    /// The host supplies the current source frame after transform composition.
    /// An invalid frame keeps this root hidden rather than displaying old data.
    pub fn update_frame(
        &self,
        world: &mut World,
        contexts: &BTreeMap<(usize, usize), SourceGraphUniforms>,
    ) -> Result<usize, String> {
        if world.get::<SourceSceneAttached>(self.root).is_none() {
            return Err("Source scene host is no longer attached".into());
        }
        let result = self
            .validate_shadow_routes(world)
            .and_then(|()| {
                let current = world
                    .get::<source_graph_resources::SceneSampling>(self.root)
                    .map(|context| context.0)
                    .unwrap_or_default();
                if current != self.registered.sampling {
                    return Err("Source sampling changed; remount required before reveal".into());
                }
                Ok(())
            })
            .and_then(|()| source_graph_frame::update(world, &self.registered.bindings, contexts));
        if result.is_err() {
            world.entity_mut(self.root).insert(Visibility::Hidden);
        }
        result
    }
}

/// None selects the existing ordinary glTF route. Malformed source declarations
/// are errors, never a reason to replace the source programs with ordinary PBR.
/// The caller owns root identity, placement persistence and eventual reveal.
pub fn mount(
    world: &mut World,
    root: Entity,
    bytes: &[u8],
    selected_scene: Option<usize>,
    contexts: &BTreeMap<(usize, usize), SourceGraphUniforms>,
    ordinary: BTreeMap<SourcePrimitiveKey, OrdinaryPrimitive>,
) -> Result<Option<SourceSceneHost>, String> {
    let intake = source_graph_intake::prepare(bytes, selected_scene)?;
    let SceneIntake::SourceGraph { glb, geometry } = intake else {
        return Ok(None);
    };
    mount_prepared(
        world,
        root,
        bytes,
        &glb,
        &geometry,
        contexts,
        ordinary,
        SourceProgramAdmission::Legacy,
    )
    .map(Some)
}

/// Mount a source scene whose derived records are attested by the caller.
///
/// This path is deliberately separate from [`mount`]: every used material must
/// declare schema 8, and the supplied anchors are passed unchanged to the
/// dedicated assembly. Nothing is read or inferred from the GLB to replace a
/// missing anchor. An ordinary glTF carrier is refused instead of selecting the
/// ordinary loader. GPU support, sampling, orientation, material parity and the
/// revealed result remain unqualified host responsibilities.
#[allow(
    clippy::too_many_arguments,
    reason = "Mount context plus the caller-authenticated schema 8 anchors and mask sampler"
)]
pub fn mount_with_derived_anchors(
    world: &mut World,
    root: Entity,
    bytes: &[u8],
    selected_scene: Option<usize>,
    contexts: &BTreeMap<(usize, usize), SourceGraphUniforms>,
    ordinary: BTreeMap<SourcePrimitiveKey, OrdinaryPrimitive>,
    anchors: &[SourceGraphDerivedRecordAnchor],
    mask_sampler: Option<SourceGraphSamplerSettings>,
) -> Result<Option<SourceSceneHost>, String> {
    let intake = source_graph_intake::prepare(bytes, selected_scene)?;
    let SceneIntake::SourceGraph { glb, geometry } = intake else {
        return Err("Attested derived mounting requires a SourceGraph carrier".into());
    };
    mount_prepared(
        world,
        root,
        bytes,
        &glb,
        &geometry,
        contexts,
        ordinary,
        SourceProgramAdmission::DerivedAnchors {
            anchors,
            mask_sampler,
        },
    )
    .map(Some)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Keep the mount transaction and its explicit admission policy together"
)]
fn mount_prepared(
    world: &mut World,
    root: Entity,
    bytes: &[u8],
    glb: &forge_assets::source_graph_glb::SourceGraphGlb<'_>,
    geometry: &crate::source_graph_scene_geometry::SourceGraphSceneGeometry,
    contexts: &BTreeMap<(usize, usize), SourceGraphUniforms>,
    ordinary: BTreeMap<SourcePrimitiveKey, OrdinaryPrimitive>,
    admission: SourceProgramAdmission<'_>,
) -> Result<SourceSceneHost, String> {
    if world.get::<Visibility>(root) != Some(&Visibility::Hidden)
        || world.get::<Transform>(root).is_none()
        || world.get::<GlobalTransform>(root).is_none()
        || world.get::<SourceSceneAttached>(root).is_some()
    {
        return Err("Source host requires an existing hidden unattached transform root".into());
    }
    let parents = geometry
        .hierarchy
        .nodes
        .iter()
        .map(|n| (n.source_node, n.parent_source_node))
        .collect();
    let draw_nodes: Vec<_> = geometry.instances.iter().map(|p| p.source_node).collect();
    let object_basis = source_graph_context::ObjectBasis::from_document(glb.document())?;
    let original_state = source_graph_state::prepare(glb.document(), &parents, &draw_nodes)?;
    let light_nodes = geometry
        .hierarchy
        .nodes
        .iter()
        .map(|node| node.source_node)
        .collect();
    let lights = source_graph_lights::prepare(
        glb.document(),
        &light_nodes,
        world
            .get::<source_graph_lights::NativeSourceLightTransport>(root)
            .is_some(),
    )?;
    let sampling = world
        .get::<source_graph_resources::SceneSampling>(root)
        .map(|context| context.0)
        .unwrap_or_default();
    let registered = match admission {
        SourceProgramAdmission::Legacy => source_graph_resources::register_with_sampling(
            world, glb, geometry, contexts, ordinary, sampling,
        ),
        SourceProgramAdmission::DerivedAnchors {
            anchors,
            mask_sampler,
        } => source_graph_resources::register_with_derived_anchors(
            world,
            glb,
            geometry,
            contexts,
            ordinary,
            sampling,
            anchors,
            mask_sampler,
        ),
    }?;
    let attachment = source_graph_scene::attach(world, root, geometry, &registered.bindings)
        .and_then(|attached| {
            if let Err(error) = lights.apply(world, &attached.nodes) {
                for entity in attached.nodes.values().chain(attached.primitives.iter()) {
                    if world.get_entity(*entity).is_ok() {
                        world.despawn(*entity);
                    }
                }
                world.entity_mut(root).remove::<SourceSceneAttached>();
                return Err(error);
            }
            if let Some(state) = &original_state {
                state.apply(world, root, &attached.nodes, &attached.primitives);
            }
            Ok(attached)
        });
    match attachment {
        Ok(attached) => Ok(SourceSceneHost {
            root,
            attached,
            registered,
            original_state,
            object_basis,
            source_document: glb.document().clone(),
            carrier_sha256: forge_core::bytes_sha256(bytes),
            particle_instances: Vec::new(),
            collider_projection: None,
            collider_scene_projection: None,
        }),
        Err(error) => {
            // Remove only allocations owned by this registration. Borrowed
            // ordinary resources and the shared shader registry stay intact.
            let mut images = world.resource_mut::<Assets<Image>>();
            for id in &registered.owned_image_ids {
                images.remove(*id);
            }
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            for handle in registered.bindings.source_meshes.values() {
                meshes.remove(handle.id());
            }
            let mut materials =
                world.resource_mut::<Assets<crate::source_graph::SourceGraphMaterial>>();
            for handle in registered.bindings.source_materials.values() {
                materials.remove(handle.id());
            }
            Err(error)
        }
    }
}

/// Build initial frames from the admitted scene and an explicit composed root.
/// The caller owns world-coordinate and clock policy; no captured frame is used.
pub fn mount_initial(
    world: &mut World,
    root: Entity,
    bytes: &[u8],
    selected_scene: Option<usize>,
    target_world_from_root: Mat4,
    frame: &source_graph_context::HostFrame,
    ordinary: BTreeMap<SourcePrimitiveKey, OrdinaryPrimitive>,
) -> Result<Option<SourceSceneHost>, String> {
    let intake = source_graph_intake::prepare(bytes, selected_scene)?;
    let SceneIntake::SourceGraph { glb, geometry } = intake else {
        return Ok(None);
    };
    let contexts = super::source_graph_bootstrap::initial_contexts(
        &glb,
        &geometry,
        target_world_from_root,
        frame,
    )?;
    mount_prepared(
        world,
        root,
        bytes,
        &glb,
        &geometry,
        &contexts,
        ordinary,
        SourceProgramAdmission::Legacy,
    )
    .map(Some)
}

/// Build initial frames from the admitted scene, then mount through the
/// caller-attested schema 8 route. The anchors are transmitted exactly as
/// supplied; an ordinary carrier or any non-schema-8 material is refused rather
/// than diverted to the legacy loader. The caller still owns world-coordinate
/// and clock policy, and this grants no GPU or rendered qualification.
#[allow(
    clippy::too_many_arguments,
    reason = "Initial frame context plus the caller-authenticated schema 8 anchors and mask sampler"
)]
pub fn mount_initial_with_derived_anchors(
    world: &mut World,
    root: Entity,
    bytes: &[u8],
    selected_scene: Option<usize>,
    target_world_from_root: Mat4,
    frame: &source_graph_context::HostFrame,
    ordinary: BTreeMap<SourcePrimitiveKey, OrdinaryPrimitive>,
    anchors: &[SourceGraphDerivedRecordAnchor],
    mask_sampler: Option<SourceGraphSamplerSettings>,
) -> Result<Option<SourceSceneHost>, String> {
    let intake = source_graph_intake::prepare(bytes, selected_scene)?;
    let SceneIntake::SourceGraph { glb, geometry } = intake else {
        return Err("Attested derived mounting requires a SourceGraph carrier".into());
    };
    let contexts = super::source_graph_bootstrap::initial_contexts(
        &glb,
        &geometry,
        target_world_from_root,
        frame,
    )?;
    mount_prepared(
        world,
        root,
        bytes,
        &glb,
        &geometry,
        &contexts,
        ordinary,
        SourceProgramAdmission::DerivedAnchors {
            anchors,
            mask_sampler,
        },
    )
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_physics_host(world: &mut World, carrier: &[u8]) -> SourceSceneHost {
        let root = world.spawn(SourceSceneAttached).id();
        let document = crate::source_graph_route::read(carrier)
            .unwrap()
            .unwrap()
            .document()
            .clone();
        SourceSceneHost {
            root,
            attached: AttachedScene {
                nodes: BTreeMap::new(),
                primitives: Vec::new(),
            },
            registered: RegisteredScene {
                owned_image_ids: std::collections::BTreeSet::new(),
                sampling: crate::source_graph::SourceGraphSceneSampling::default(),
                bindings: crate::source_graph_scene_attachment::SceneBindings::default(),
                original_passes: BTreeMap::new(),
            },
            original_state: None,
            object_basis: None,
            source_document: document,
            carrier_sha256: forge_core::bytes_sha256(carrier),
            particle_instances: Vec::new(),
            collider_projection: None,
            collider_scene_projection: None,
        }
    }

    #[test]
    fn physics_package_refuses_unowned_candidates_before_scene_mutation() {
        use forge_assets::source_physics_package::SourcePhysicsPackage;

        let carrier = source_graph_test_fixture::fixture().unwrap();
        let carrier_sha256 = forge_core::bytes_sha256(&carrier);
        let manifest = serde_json::to_vec(&serde_json::json!({
            "schema":"openrpg.source-physics-transport.v1",
            "rows":[{"carrier_sha256":carrier_sha256,"components":[]}]
        }))
        .unwrap();
        let manifest_sha256 = forge_core::bytes_sha256(&manifest);
        let mut package = SourcePhysicsPackage {
            carrier_sha256,
            manifest_sha256,
            manifest,
            candidates: BTreeMap::from([("unused.bin".into(), b"unowned".to_vec())]),
        };
        let mut world = World::new();
        let mut host = synthetic_physics_host(&mut world, &carrier);
        let settings = crate::source_physics_contacts::ContactSceneSettings {
            layer_matrix: [0; 32],
            contact_skin_m: 0.0,
            evidence: "Synthetic target contacts".into(),
        };
        let count = world.entities().len();
        let error = host
            .install_decoded_physics_package_with_settings(
                &mut world, &carrier, &package, &settings,
            )
            .unwrap_err();
        assert!(
            error.contains("Physics package candidate without declared owner"),
            "{error}"
        );
        let wire = package.encode().unwrap();
        let error = host
            .install_physics_package(
                &mut world,
                &carrier,
                &wire,
                manifest_sha256,
                &BTreeMap::new(),
            )
            .unwrap_err();
        assert!(
            error.contains("Physics package candidate without declared owner"),
            "{error}"
        );
        assert_eq!(world.entities().len(), count);
        assert!(host.collider_projection.is_none());
        assert!(host.collider_scene_projection.is_none());

        // A carrier with the same JSON but different geometry is not the
        // carrier attached to this host, even if its own manifest is repinned.
        let mut changed_carrier = carrier.clone();
        let json_length = usize::try_from(u32::from_le_bytes(
            changed_carrier[12..16].try_into().unwrap(),
        ))
        .unwrap();
        changed_carrier[20 + json_length + 8] ^= 1;
        let changed_hash = forge_core::bytes_sha256(&changed_carrier);
        let changed_manifest = serde_json::to_vec(&serde_json::json!({
            "schema":"openrpg.source-physics-transport.v1",
            "rows":[{"carrier_sha256":changed_hash,"components":[]}]
        }))
        .unwrap();
        assert_eq!(
            crate::source_graph_route::read(&changed_carrier)
                .unwrap()
                .unwrap()
                .document(),
            &host.source_document
        );
        let error = host
            .install_physics_transport(
                &mut world,
                &changed_carrier,
                &changed_manifest,
                forge_core::bytes_sha256(&changed_manifest),
                |_| panic!("No candidate should be read"),
                &BTreeMap::new(),
            )
            .unwrap_err();
        assert!(
            error.contains("carrier differs from the attached host"),
            "{error}"
        );
        assert_eq!(world.entities().len(), count);

        package.candidates.clear();
        let error = host
            .install_decoded_physics_package_with_settings(
                &mut world, &carrier, &package, &settings,
            )
            .unwrap_err();
        assert!(error.contains("object basis absent"), "{error}");
    }

    #[test]
    fn rollback_removes_only_unpublished_scene_and_preserves_root_and_foreign_sibling() {
        use crate::source_collider_projection::{ColliderProjection, SourceColliderIdentity};

        let mut world = World::new();
        let root = world
            .spawn((
                Name::new("retained root"),
                Visibility::Hidden,
                SourceSceneAttached,
                ShadowLayer(31),
                source_graph_state::OriginalLodDriverPending,
            ))
            .id();
        let node = world.spawn(ChildOf(root)).id();
        let draw = world.spawn(ChildOf(node)).id();
        let foreign = world
            .spawn((ChildOf(root), Name::new("foreign sibling")))
            .id();
        let physical = world
            .spawn((
                ChildOf(node),
                SourceColliderIdentity {
                    placement_root: root,
                    guid: "fixture".into(),
                    file_id: "1".into(),
                    original: serde_json::json!({}),
                    policy_evidence: "test".into(),
                },
            ))
            .id();
        let host = SourceSceneHost {
            root,
            attached: AttachedScene {
                nodes: BTreeMap::from([(0, node)]),
                primitives: vec![draw],
            },
            registered: RegisteredScene {
                owned_image_ids: std::collections::BTreeSet::new(),
                sampling: crate::source_graph::SourceGraphSceneSampling::default(),
                bindings: crate::source_graph_scene_attachment::SceneBindings::default(),
                original_passes: BTreeMap::new(),
            },
            original_state: None,
            object_basis: None,
            source_document: serde_json::json!({}),
            carrier_sha256: forge_core::bytes_sha256(b"fixture"),
            particle_instances: Vec::new(),
            collider_projection: Some(ColliderProjection {
                root,
                entities: vec![physical],
            }),
            collider_scene_projection: None,
        };
        host.rollback_unpublished(&mut world);
        assert_eq!(world.get::<Name>(root).unwrap().as_str(), "retained root");
        assert_eq!(
            world.get::<Name>(foreign).unwrap().as_str(),
            "foreign sibling"
        );
        assert!(world.get_entity(node).is_err());
        assert!(world.get_entity(draw).is_err());
        assert!(world.get_entity(physical).is_err());
        assert!(world.get::<SourceSceneAttached>(root).is_none());
        assert!(world.get::<ShadowLayer>(root).is_none());
        assert!(
            world
                .get::<source_graph_state::OriginalLodDriverPending>(root)
                .is_none()
        );
    }

    fn ordinary_glb(extra: &str) -> Vec<u8> {
        let json = format!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"buffers\":[{{\"byteLength\":0}}],\"scenes\":[{{\"nodes\":[]}}],\"scene\":0{extra}}}"
        );
        let mut encoded = json.into_bytes();
        while !encoded.len().is_multiple_of(4) {
            encoded.push(b' ');
        }
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2u32.to_le_bytes());
        bytes.extend(u32::try_from(28 + encoded.len()).unwrap().to_le_bytes());
        bytes.extend(u32::try_from(encoded.len()).unwrap().to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(encoded);
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(b"BIN\0");
        bytes
    }

    #[test]
    fn ordinary_gltf_keeps_the_existing_loader_and_root_without_source_allocations() {
        let mut world = World::new();
        let root = world
            .spawn(Name::new("Existing ordinary preview root"))
            .id();
        let before = world.entities().len();
        let result = mount(
            &mut world,
            root,
            &ordinary_glb(""),
            None,
            &BTreeMap::new(),
            BTreeMap::new(),
        )
        .unwrap();
        assert!(result.is_none());
        assert_eq!(world.entities().len(), before);
        assert_eq!(
            world.get::<Name>(root).unwrap().as_str(),
            "Existing ordinary preview root"
        );
        assert!(!world.contains_resource::<Assets<crate::source_graph::SourceGraphMaterial>>());
    }

    #[test]
    fn malformed_source_program_cannot_fall_back_to_ordinary_gltf_or_mutate_the_root() {
        let mut world = World::new();
        let pose = Transform::from_xyz(11.0, 3.0, -4.0);
        let root = world.spawn((pose, Visibility::Hidden)).id();
        let bytes = ordinary_glb(",\"materials\":[{\"extensions\":{\"OPENRPG_source_graph\":{}}}]");
        let before = world.entities().len();
        assert!(
            mount(
                &mut world,
                root,
                &bytes,
                None,
                &BTreeMap::new(),
                BTreeMap::new()
            )
            .is_err()
        );
        assert_eq!(world.entities().len(), before);
        assert_eq!(*world.get::<Transform>(root).unwrap(), pose);
        assert_eq!(*world.get::<Visibility>(root).unwrap(), Visibility::Hidden);
        assert!(world.get::<SourceSceneAttached>(root).is_none());
    }

    fn attested_frame() -> source_graph_context::HostFrame {
        source_graph_context::HostFrame {
            source_world_from_target_world: Mat4::IDENTITY,
            source_absolute_world_from_target_world: Mat4::IDENTITY,
            time_parameters: Vec4::ZERO,
            previous_time_parameters: Vec4::ZERO,
            global_mip_bias: 0.0,
            source_float_min: f32::MIN_POSITIVE,
        }
    }

    fn attested_mask_sampler() -> SourceGraphSamplerSettings {
        SourceGraphSamplerSettings {
            filter_mode: 1,
            wrap_u: 1,
            wrap_v: 1,
            wrap_w: 1,
            anisotropy: 1,
            mip_bias: 0.0,
            source_mipmaps_enabled: true,
        }
    }

    #[test]
    fn attested_derived_mount_refuses_a_legacy_carrier_before_scene_mutation() {
        let bytes = source_graph_test_fixture::fixture().unwrap();
        let mut world = World::new();
        let pose = Transform::from_xyz(2.0, 1.0, -3.0);
        let root = world
            .spawn((
                pose,
                GlobalTransform::from(pose),
                Visibility::Hidden,
                Name::new("attested root"),
            ))
            .id();
        let before = world.entities().len();
        let frame = attested_frame();
        let error = mount_initial_with_derived_anchors(
            &mut world,
            root,
            &bytes,
            None,
            Mat4::IDENTITY,
            &frame,
            BTreeMap::new(),
            &[],
            Some(attested_mask_sampler()),
        )
        .err()
        .unwrap();
        assert!(error.contains("requires schema 8"), "{error}");
        assert_eq!(world.entities().len(), before);
        assert_eq!(*world.get::<Transform>(root).unwrap(), pose);
        assert_eq!(*world.get::<Visibility>(root).unwrap(), Visibility::Hidden);
        assert!(world.get::<SourceSceneAttached>(root).is_none());
    }

    #[test]
    fn attested_derived_mount_refuses_an_ordinary_carrier_instead_of_falling_back() {
        let mut world = World::new();
        let root = world
            .spawn((
                Transform::default(),
                GlobalTransform::default(),
                Visibility::Hidden,
            ))
            .id();
        let before = world.entities().len();
        let frame = attested_frame();
        let error = mount_initial_with_derived_anchors(
            &mut world,
            root,
            &ordinary_glb(""),
            None,
            Mat4::IDENTITY,
            &frame,
            BTreeMap::new(),
            &[],
            Some(attested_mask_sampler()),
        )
        .err()
        .unwrap();
        assert!(error.contains("requires a SourceGraph carrier"), "{error}");
        assert_eq!(world.entities().len(), before);
        assert_eq!(*world.get::<Visibility>(root).unwrap(), Visibility::Hidden);
        assert!(world.get::<SourceSceneAttached>(root).is_none());
    }
}
