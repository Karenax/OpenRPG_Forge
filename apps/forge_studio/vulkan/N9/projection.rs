//! Prepare on the recomposed WorldSketch terrain. Commit render resources only after
//! the partial terrain update acknowledged that exact surface.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};
use forge_engine::authoring_water::{self, PreparedAuthoringWater};
use forge_world::path_surface::PathSurfaceMesh;

pub(super) struct Stage {
    hash: ContentHash,
    water: Option<PreparedAuthoringWater>,
    meshes: Vec<PathSurfaceMesh>,
    timber: Vec<Transform>,
    reshape: bool,
    #[cfg(curves)]
    fills: Vec<basin::Fill>,
    #[cfg(curves)]
    bank: Option<Mesh>,
}
fn span(path: &AuthoredPath, plan: &TerrainGenerationPlan, out: &mut Vec<Transform>) -> Answer<()> {
    let Some(profile) = &path.profile else {
        return Ok(());
    };
    #[cfg(curves)]
    if path.points.len() > 2 {
        return shapes::frame(path, profile.elevations_m[0], plan, out);
    }
    if path.points.len() != 2 {
        return Err("Le pont demande deux appuis.".into());
    }
    let y = profile.elevations_m[0];
    let [a, b] = [0, 1].map(|i| Vec3::new(path.points[i].x_m, y, path.points[i].z_m));
    let len = a.distance(b);
    let dir = (b - a).normalize();
    let rot = Quat::from_rotation_y(dir.x.atan2(dir.z));
    let width = path.width_m;
    let mut beam = |x: f32, height: f32, z: f32, size: Vec3| {
        out.push(Transform {
            translation: a + rot * Vec3::new(x, height, z),
            rotation: rot,
            scale: size,
        })
    };
    beam(0., -0.155, len / 2., Vec3::new(width, 0.30, len));
    let n = (len / 2.5).ceil() as usize;
    for side in [-1., 1.] {
        let x = (width / 2. - 0.10) * side;
        beam(x, 0.91, len / 2., Vec3::new(0.14, 0.14, len));
        beam(x, 0.43, len / 2., Vec3::new(0.09, 0.10, len));
        for i in 0..=n {
            let z = len * i as f32 / n as f32;
            beam(x, 0.51, z, Vec3::new(0.20, 1.05, 0.20));
            if i % 3 == 0 || i == n {
                let p = a + rot * Vec3::new(x, 0., z);
                let floor = plan.surface_height_at(p.x, p.z).map_err(err)?;
                let deep = (y - floor + 0.2).max(0.2);
                beam(x, -deep / 2., z, Vec3::new(0.34, deep, 0.34));
            }
        }
    }
    Ok(())
}
impl Editor {
    pub(in super::super) fn manual_samples(
        &self,
        samples: &[TerrainHeightDelta],
        doc: &TerrainDocument,
    ) -> Answer<Vec<TerrainHeightDelta>> {
        let h = self.session.head();
        if waters(h).is_empty() {
            return Ok(combine(samples, &self.carving, -1.));
        }
        let delta = combine(samples, &doc.height_deltas, -1.);
        let prior = h.corrections.height_deltas.as_deref().unwrap_or_default();
        Ok(combine(prior, &delta, 1.))
    }
    pub(in super::super) fn stage_works(
        &mut self,
        next: &ZoneAuthoringHead,
        target: TerrainDocument,
        doc: &TerrainDocument,
    ) -> Answer<TerrainDocument> {
        self.civil.stage = None;
        let old = self.session.head();
        let same_ground = old.corrections.height_deltas == next.corrections.height_deltas
            && old.corrections.material_overrides == next.corrections.material_overrides;
        let same_water = waters(old) == waters(next);
        if same_ground && same_water && paths(old) == paths(next) {
            return Ok(doc.clone());
        }
        let hash = next.content_hash()?;
        // Never archive the generator grid twice. This transient projection has
        // physical heights in its base and no relative height override.
        let mut physical = next.clone();
        physical.base.terrain = target;
        physical.corrections.height_deltas = None;
        #[cfg(curves)]
        if !waters(next).is_empty() {
            physical.corrections.rivers = Some(shapes::network(next));
        }
        let mut wet = forge_world::river_projection::project(&physical)?;
        #[cfg(curves)]
        let (fills, bank) = basin::prepare(&mut wet.terrain, waters(next), waters(&physical))?;
        if let Some(manual) = &next.corrections.height_deltas {
            let cuts = combine(
                &wet.terrain.height_deltas,
                &physical.base.terrain.height_deltas,
                -1.,
            );
            if cuts.iter().any(|a| {
                manual
                    .binary_search_by_key(&(a.sample_z, a.sample_x), |b| (b.sample_z, b.sample_x))
                    .is_ok()
            }) {
                return Err("Le lit recouvre une retouche du relief. Déplacez le tracé ou ajustez le niveau.".into());
            }
        }
        let mut target = wet.terrain.clone();
        if doc.height_deltas == target.height_deltas
            && doc.material_overrides == target.material_overrides
        {
            target = doc.clone();
        }
        wet.terrain = target.clone();
        wet.source_hash = hash;
        // The narrow shelf only drives the terrain cut. Render with the
        // original depth and optical profile of the interior water.
        #[cfg(curves)]
        for ((_, water), r) in wet.waters.iter_mut().zip(waters(next)) {
            if basin::closed(r) {
                water.clone_from(&r.water)
            }
        }
        for (_, w) in &mut wet.waters {
            #[cfg(simulation)]
            {
                w.surface.wave_amplitude_m = 0.;
            }
            w.revision = target.revision
        }
        let water = if wet.waters.is_empty() {
            None
        } else {
            Some(PreparedAuthoringWater::from_projection(&wet)?)
        };
        let plan = TerrainGenerationPlan::from_document(&target).map_err(err)?;
        let mut meshes = vec![];
        let mut timber = vec![];
        if !paths(next).is_empty() {
            physical.base.terrain = target.clone();
            physical.base.terrain.schema_version = physical.base.terrain.schema_version.max(3);
            physical.corrections.rivers = None;
            physical.version = physical.corrections.schema_version();
            // The bridge is on a different level. Do not clip it against a road below.
            #[cfg(curves)]
            let render_paths = shapes::paths_for_render(next);
            #[cfg(not(curves))]
            let render_paths = paths(next);
            let (decks, roads): (Vec<_>, Vec<_>) = render_paths
                .iter()
                .cloned()
                .partition(|p| p.profile.is_some());
            for group in std::iter::once(roads).chain(decks.into_iter().map(|p| vec![p])) {
                if group.is_empty() {
                    continue;
                }
                physical.corrections.paths = Some(group);
                #[cfg(simulation)]
                let original = paths(&physical)[0].clone();
                #[cfg(simulation)]
                if original.profile.is_some() {
                    physical.corrections.paths = Some(vec![walk::approach(&original, &plan)?]);
                }
                let batch = forge_world::path_surface::project(&physical)?;
                for m in batch.meshes {
                    #[cfg(curves)]
                    let mut m = m;
                    #[cfg(curves)]
                    if m.profiled {
                        m.normals.fill([0., 1., 0.]);
                    }
                    if m.profiled {
                        forge_engine::profiled_path_collider(&m)?;
                        #[cfg(simulation)]
                        span(&original, &plan, &mut timber)?;
                        #[cfg(not(simulation))]
                        span(&paths(&physical)[0], &plan, &mut timber)?;
                    }
                    meshes.push(m);
                }
            }
        }
        if let Some(plants) = next.effective()?.1 {
            #[cfg(curves)]
            let (plants, ways, wet) = shapes::corridors(next, plants);
            #[cfg(not(curves))]
            let (ways, wet) = (paths(next).to_vec(), waters(next).to_vec());
            forge_world::VegetationGenerationPlan::from_documents_with_waterways(
                &target, &plants, &ways, &wet,
            )
            .map_err(err)?;
        }
        self.civil.stage = Some(Stage {
            hash,
            water,
            meshes,
            timber,
            reshape: doc.height_deltas != target.height_deltas,
            #[cfg(curves)]
            fills,
            #[cfg(curves)]
            bank,
        });
        Ok(target)
    }
    pub(in super::super) fn project_corridors(
        &self,
        w: &mut World,
        doc: &TerrainDocument,
        plants: &forge_project::VegetationDocument,
        key: (String, String),
    ) -> Answer<(String, String)> {
        let head = self.session.head();
        #[cfg(curves)]
        let (vegetation, curved, streams) = shapes::corridors(head, plants.clone());
        #[cfg(curves)]
        let (plants, ways, wet) = (&vegetation, curved.as_slice(), streams.as_slice());
        #[cfg(not(curves))]
        let (ways, wet) = (paths(head), waters(head));
        let key = if ways.is_empty() && wet.is_empty() {
            key
        } else {
            let plan = forge_world::VegetationGenerationPlan::from_documents_with_waterways(
                doc, plants, ways, wet,
            )
            .map_err(err)?;
            (key.0, plan.source_hash().to_string())
        };
        forge_engine::update_vegetation_sources_with_waterways(
            w,
            doc.clone(),
            plants.clone(),
            ways.to_vec(),
            wet.to_vec(),
        )?;
        Ok(key)
    }
    pub(in super::super) fn publish_works(&mut self, w: &mut World) -> Answer<()> {
        self.civil.clear();
        #[cfg(simulation)]
        self.reset_demo(w)?;
        let Some(stage) = self.civil.stage.take() else {
            return Ok(());
        };
        let hash = self.session.head().content_hash()?;
        if stage.hash != hash {
            return Err("Le tracé a changé pendant la préparation.".into());
        }
        if let Some(water) = stage.water {
            // Forge's editor adapter defaults to forward rendering. This camera
            // has the valley deferred prepass. Change only the newly added assets.
            use bevy::material::OpaqueRendererMethod;
            use forge_engine::{
                VisualValleyTerrainMaterial as Bank, VisualValleyWaterMaterial as Water,
            };
            let existing_water = w
                .resource::<Assets<Water>>()
                .ids()
                .collect::<std::collections::HashSet<_>>();
            let existing_banks = w
                .resource::<Assets<Bank>>()
                .ids()
                .collect::<std::collections::HashSet<_>>();
            authoring_water::replace(w, hash, water)?;
            #[cfg(curves)]
            basin::publish(w, stage.fills)?;
            let waters = w
                .resource::<Assets<Water>>()
                .ids()
                .filter(|id| !existing_water.contains(id))
                .collect::<Vec<_>>();
            let banks = w
                .resource::<Assets<Bank>>()
                .ids()
                .filter(|id| !existing_banks.contains(id))
                .collect::<Vec<_>>();
            for id in waters {
                if let Some(mut material) = w.resource_mut::<Assets<Water>>().get_mut(id) {
                    #[cfg(simulation)]
                    {
                        material.extension.deep_color_max_depth.w = 2.;
                    }
                    material.base.opaque_render_method = OpaqueRendererMethod::Deferred
                }
            }
            for id in banks {
                if let Some(mut material) = w.resource_mut::<Assets<Bank>>().get_mut(id) {
                    material.base.opaque_render_method = OpaqueRendererMethod::Deferred
                }
            }
            self.civil.live_water = Some(hash);
        } else {
            authoring_water::clear(w);
            self.civil.live_water = None
        }
        if stage.reshape {
            fit_shore(w)?
        }
        for e in self.civil.owned.drain(..) {
            w.despawn(e);
        }
        #[cfg(curves)]
        if let Some(bank) = stage.bank {
            #[cfg(simulation)]
            let bank = banks::finish(&bank, w.resource::<TerrainRuntimeState>().document())?;
            let mesh = w.resource_mut::<Assets<Mesh>>().add(bank);
            let silt = w
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    base_color: if cfg!(simulation) {
                        Color::WHITE
                    } else {
                        Color::srgb(0.55, 0.43, 0.26)
                    },
                    alpha_mode: if cfg!(simulation) {
                        AlphaMode::Blend
                    } else {
                        AlphaMode::Opaque
                    },
                    perceptual_roughness: 1.,
                    cull_mode: None,
                    ..default()
                });
            self.civil.owned.push(
                w.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(silt),
                    Transform::IDENTITY,
                    #[cfg(simulation)]
                    banks::Shore,
                ))
                .id(),
            );
        }
        if stage.meshes.is_empty() {
            return Ok(());
        }
        let material = |w: &mut World, color: Color, alpha_mode: AlphaMode| {
            w.resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    base_color: color,
                    alpha_mode,
                    perceptual_roughness: 0.91,
                    cull_mode: None,
                    ..default()
                })
        };
        let road = material(w, Color::srgb(0.56, 0.40, 0.255), AlphaMode::Blend);
        let deck = material(w, Color::srgb(0.65, 0.44, 0.235), AlphaMode::Opaque);
        let rail = material(w, Color::srgb(0.364, 0.22, 0.12), AlphaMode::Opaque);
        for m in stage.meshes {
            let collider = if m.profiled {
                let collider = forge_engine::profiled_path_collider(&m)?;
                #[cfg(studio24)]
                let collider = {
                    let mut collider = collider;
                    let mut surface = collider.as_trimesh_mut().ok_or("Tablier sans maillage.")?;
                    surface
                        .set_flags(
                            bevy_rapier3d::rapier::geometry::TriMeshFlags::FIX_INTERNAL_EDGES,
                        )
                        .map_err(err)?;
                    collider
                };
                Some(collider)
            } else {
                None
            };
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, m.positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, m.normals);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, m.colors);
            mesh.insert_indices(Indices::U32(m.indices));
            let handle = w.resource_mut::<Assets<Mesh>>().add(mesh);
            let mut entity = w.spawn((
                Mesh3d(handle),
                MeshMaterial3d(if m.profiled {
                    deck.clone()
                } else {
                    road.clone()
                }),
                Transform::IDENTITY,
            ));
            if let Some(c) = collider {
                entity.insert((forge_engine::PathSurfaceColliderIdentity(m.id), c));
            }
            self.civil.owned.push(entity.id());
        }
        if !stage.timber.is_empty() {
            let unit = w
                .resource_mut::<Assets<Mesh>>()
                .add(Cuboid::new(1., 1., 1.));
            for pose in stage.timber {
                self.civil.owned.push(
                    w.spawn((Mesh3d(unit.clone()), MeshMaterial3d(rail.clone()), pose))
                        .id(),
                )
            }
        }
        Ok(())
    }
}

/// Keep the reference river's existing ground coating on the new terrain.
/// Its topology is already split on the terrain grid. No source asset is changed.
fn fit_shore(w: &mut World) -> Answer<()> {
    use bevy::mesh::VertexAttributeValues;
    let plan = TerrainGenerationPlan::from_document(w.resource::<TerrainRuntimeState>().document())
        .map_err(err)?;
    let shores = w
        .query_filtered::<&Mesh3d, With<forge_engine::VisualValleyRiverBankSurface>>()
        .iter(w)
        .map(|h| h.0.clone())
        .collect::<Vec<_>>();
    let mut store = w.resource_mut::<Assets<Mesh>>();
    for id in shores {
        let mut mesh = store.get_mut(&id).ok_or("Maillage de berge absent.")?;
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("Positions de berge absentes.".into());
        };
        let mut normals = Vec::with_capacity(vertices.len());
        let mut moved = 0;
        for v in vertices {
            let (s, n) = plan
                .surface_with_shading_normal_at(v[0], v[2])
                .map_err(err)?;
            let height = s.height_m + 0.015;
            if (v[1] - height).abs() > 0.001 {
                moved += 1
            }
            v[1] = height;
            normals.push(n);
        }
        if moved > 0 {
            println!("N9 berge ajustée {moved} sommets")
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    }
    Ok(())
}
