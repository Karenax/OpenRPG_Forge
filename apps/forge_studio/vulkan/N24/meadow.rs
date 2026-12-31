//! Reusable tufts. The same two blade meshes and one material feed Bevy automatic instancing.
use super::*;
use bevy::{mesh::VertexAttributeValues, render::render_resource::PrimitiveTopology};
use forge_world::TerrainGenerationPlan;
use std::collections::HashMap;
#[derive(Resource, Default)]
struct Meadow {
    plan: Option<TerrainGenerationPlan>,
    stamp: String,
    cells: HashMap<IVec2, Option<Entity>>,
    levels: Vec<(Handle<Mesh>, Vec<[f32; 3]>)>,
    mat: Handle<StandardMaterial>,
    last: f32,
    previous: Option<IVec2>,
    complete: bool,
}
pub fn count(w: &World) -> usize {
    w.resource::<Meadow>().cells.values().flatten().count()
}
pub fn install(app: &mut App) {
    app.init_resource::<Meadow>()
        .add_systems(Startup, seed)
        .add_systems(Update, (stream, wind));
}
fn random(mut n: u32) -> f32 {
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}
fn seed(
    mut grass: ResMut<Meadow>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    grass.mat = mats.add(StandardMaterial {
        // Upward blade normals model transmitted light on both sides.
        double_sided: false,
        cull_mode: None,
        perceptual_roughness: 0.92,
        ..default()
    });
    for blades in [108, 26] {
        let mut v = vec![];
        let mut colors = vec![];
        for i in 0..blades {
            let u = i * 8;
            let turn = Vec2::from_angle(random(u + 1) * 6.2831855);
            let d = Vec3::new(turn.x, 0., turn.y);
            let cluster = (i / 6) * 137;
            let p = Vec3::new(
                random(cluster + 29) - 0.5 + (random(u + 2) - 0.5) * 0.18,
                -0.015,
                random(cluster + 43) - 0.5 + (random(u + 3) - 0.5) * 0.18,
            ) * 1.8;
            let h = 0.19 + 0.24 * random(u + 4);
            let edge = d * (if blades == 26 { 0.036 } else { 0.016 });
            let mid = p + Vec3::Y * h * 0.68 + Vec3::X * 0.025;
            let tip = p + Vec3::Y * h + Vec3::X * 0.073 + d * 0.035;
            let green = random(u + 6);
            for pt in [
                p - edge,
                p + edge,
                mid + edge * 0.53,
                p - edge,
                mid + edge * 0.53,
                mid - edge * 0.53,
                mid - edge * 0.53,
                mid + edge * 0.53,
                tip,
            ] {
                v.push(pt.to_array());
                let f = (pt.y / h + 0.25).clamp(0.12, 1.);
                colors.push([
                    (0.050 + 0.093 * green) * f,
                    (0.149 + 0.133 * green) * f,
                    0.041 * f,
                    1.,
                ]);
            }
        }
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, v.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; v.len()]);
        grass.levels.push((meshes.add(mesh), v));
    }
}
fn wind(time: Res<Time>, grass: Res<Meadow>, mut meshes: ResMut<Assets<Mesh>>) {
    let t = time.elapsed_secs();
    for (h, rest) in &grass.levels {
        if let Some(mut mesh) = meshes.get_mut(h)
            && let Some(VertexAttributeValues::Float32x3(pos)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            for (p, r) in pos.iter_mut().zip(rest) {
                let k = r[1].max(0.).powi(2);
                p[0] =
                    r[0] + k * ((2.6 * t + r[2] * 2.).sin() * 0.43 + (4.2 * t + r[0]).sin() * 0.15);
                p[2] = r[2] + k * (2.2 * t + r[0]).cos() * 0.26;
            }
        }
    }
}
fn stream(
    mut commands: Commands,
    time: Res<Time>,
    camera: Single<&Transform, With<Camera3d>>,
    terrain: Res<forge_engine::TerrainRuntimeState>,
    road: Res<editor::ValleyRoad>,
    river: Res<BaseChannel>,
    mut grass: ResMut<Meadow>,
) -> bevy::prelude::Result {
    let stamp = terrain.cache().source_document_hash.to_string();
    if grass.stamp != stamp {
        for (_, e) in grass.cells.drain() {
            if let Some(e) = e {
                commands.entity(e).despawn();
            }
        }
        grass.plan = Some(TerrainGenerationPlan::from_document(terrain.document())?);
        grass.stamp = stamp;
        grass.previous = None;
    }
    if time.elapsed_secs() - grass.last < 0.08 {
        return Ok(());
    }
    grass.last = time.elapsed_secs();
    let center = (camera.translation.xz() / 1.8).round().as_ivec2();
    if grass.previous == Some(center) && grass.complete {
        return Ok(());
    }
    let previous = grass.previous.replace(center);
    grass.cells.retain(|&key, e| {
        let keep = (key - center).length_squared() <= 17 * 17;
        if !keep && let Some(id) = e {
            commands.entity(*id).despawn();
        }
        keep
    });
    let mut budget = 84;
    let close = |p: Vec2, line: &[Vec2], width: f32| {
        line.windows(2).any(|s| {
            let v = s[1] - s[0];
            let t = ((p - s[0]).dot(v) / v.length_squared().max(0.0001)).clamp(0., 1.);
            p.distance_squared(s[0] + v * t) < width * width
        })
    };
    for r in 0i32..=16 {
        for z in -r..=r {
            for x in -r..=r {
                let d = x * x + z * z;
                if x.abs().max(z.abs()) != r || d > 256 {
                    continue;
                }
                let key = center + IVec2::new(x, z);
                let mesh = grass.levels[usize::from(d > 64)].0.clone();
                if let Some(inst) = grass.cells.get(&key) {
                    if let Some(e) = inst
                        && previous
                            .is_none_or(|old| ((key - old).length_squared() > 64) != (d > 64))
                    {
                        commands.entity(*e).insert(Mesh3d(mesh));
                    }
                    continue;
                }
                if budget == 0 {
                    continue;
                }
                budget -= 1;
                let noise = (key.x as u32).wrapping_mul(2357) ^ (key.y as u32);
                let p = key.as_vec2() * 1.8
                    + Vec2::new(random(noise ^ 11) - 0.5, random(noise ^ 29) - 0.5) * 0.51;
                let Some(plan) = &grass.plan else { continue };
                let Ok(hit) = plan.surface_at(p.x, p.y) else {
                    continue;
                };
                let k = random(noise);
                let entity = if hit.material_weights.grass > 0.38 + k * 0.31
                    && hit.normal[1] > 0.83
                    && !close(p, &road.0, 3.8)
                    && !close(p, &river.0, river.1 + 0.7)
                {
                    let mut tf = Transform::from_xyz(p.x, hit.height_m, p.y);
                    tf.rotation = Quat::from_rotation_arc(Vec3::Y, hit.normal.into())
                        * Quat::from_rotation_y((k - 0.5) * std::f32::consts::PI);
                    tf.scale.y = 0.56 + 0.69 * k;
                    Some(
                        commands
                            .spawn((
                                Mesh3d(mesh),
                                MeshMaterial3d(grass.mat.clone()),
                                tf,
                                bevy::light::NotShadowCaster,
                            ))
                            .id(),
                    )
                } else {
                    None
                };
                grass.cells.insert(key, entity);
            }
        }
    }
    grass.complete = budget > 0;
    Ok(())
}
