//! One transient, depth-tinted mesh. The overlay spans only reached wet cells.
use super::*;
use bevy::{
    asset::RenderAssetUsages, camera::visibility::NoFrustumCulling,
    render::render_resource::PrimitiveTopology,
};
use hydraulic::{Model, plain::N};
#[derive(Component)]
pub(super) struct WaterSheet;
#[derive(Default)]
pub(super) struct View {
    live: Option<(Entity, Handle<Mesh>)>,
}
impl View {
    pub(super) fn clear(&mut self, w: &mut World) {
        if let Some((entity, _)) = self.live.take() {
            w.despawn(entity);
        }
    }
    pub(super) fn update(&mut self, w: &mut World, model: &Model) -> Answer<()> {
        let grid = model.plain.as_ref().ok_or("Terrain absent.")?;
        let mut quads = std::collections::BTreeSet::new();
        for i in grid.active() {
            #[cfg(swim)]
            grid.extend_bed(i, &mut quads);
            let x = i % N;
            let z = i / N;
            if x > 0 && z > 0 {
                quads.insert(i - N - 1);
            }
            if x + 1 < N && z > 0 {
                quads.insert(i - N);
            }
            if x > 0 && z + 1 < N {
                quads.insert(i - 1);
            }
            if x + 1 < N && z + 1 < N {
                quads.insert(i);
            }
        }
        if quads.is_empty() {
            self.clear(w);
            return Ok(());
        }
        #[cfg(dry)]
        let mesh = smooth::build(model, grid, &quads);
        #[cfg(not(dry))]
        let mesh = {
            let mut positions = Vec::with_capacity(quads.len() * 6);
            let mut colors = Vec::with_capacity(quads.len() * 6);
            #[cfg(swim)]
            let mut cache = std::collections::BTreeMap::new();
            for a in quads {
                let ids = [a, a + N, a + 1, a + N + 1];
                #[cfg(not(swim))]
                let corners = ids.map(|i| model.sample_ground(i));
                #[cfg(all(current, not(swim)))]
                let coverage = ids.map(|i| grid.overlay_weight(i));
                #[cfg(swim)]
                let samples =
                    ids.map(|i| *cache.entry(i).or_insert_with(|| grid.feather(model, i)));
                #[cfg(swim)]
                let corners = samples.map(|(p, d, _)| (p, d));
                #[cfg(swim)]
                let coverage = samples.map(|(_, _, alpha)| alpha);
                for order in [[0, 1, 2], [2, 1, 3]] {
                    let tri = order.map(|j| corners[j]);
                    let level = tri
                        .iter()
                        .filter(|(_, depth)| *depth > 0.001)
                        .map(|(p, _)| p[1])
                        .fold(f32::NEG_INFINITY, f32::max);
                    if !level.is_finite() {
                        continue;
                    }
                    #[cfg(current)]
                    let coverage = order.map(|k| coverage[k]);
                    for (j, (mut p, d)) in tri.into_iter().enumerate() {
                        #[cfg(not(current))]
                        let _ = j;
                        if d <= 0.001 {
                            p[1] = p[1].min(level)
                        }
                        let t = (d / 0.32).clamp(0., 1.);
                        let alpha = (d / 0.045).clamp(0., 1.).sqrt() * (0.62 + 0.31 * t);
                        #[cfg(all(current, not(swim)))]
                        let alpha = alpha * coverage[j];
                        #[cfg(swim)]
                        let alpha = if coverage[j] < 0. { alpha } else { coverage[j] };
                        colors.push([
                            0.041 - 0.027 * t,
                            0.235 - 0.135 * t,
                            0.238 - 0.102 * t,
                            alpha,
                        ]);
                        positions.push(p);
                    }
                }
            }
            let mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; positions.len()])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh
        };
        if let Some((_, handle)) = &self.live {
            *w.resource_mut::<Assets<Mesh>>()
                .get_mut(handle)
                .ok_or("Surface de crue introuvable.")? = mesh;
        } else {
            let material = w
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: if cfg!(studio24) { 0.245 } else { 0.31 },
                    reflectance: if cfg!(studio24) { 0.40 } else { 0.32 },
                    cull_mode: None,
                    ..default()
                });
            let handle = w.resource_mut::<Assets<Mesh>>().add(mesh);
            let entity = w
                .spawn((
                    WaterSheet,
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    NoFrustumCulling,
                    bevy::light::NotShadowCaster,
                ))
                .id();
            self.live = Some((entity, handle));
        }
        Ok(())
    }
}

#[cfg(dry)]
#[path = "../N15/surface.rs"]
mod smooth;
