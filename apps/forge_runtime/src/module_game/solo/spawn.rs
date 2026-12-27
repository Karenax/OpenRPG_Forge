//! Validate the destination before any inventory can leave the entry.
//! No simulation tick, scene construction or collection at the arrival point.
use bevy::prelude::{Quat, Transform, Vec3};
use bevy_rapier3d::{parry::query::intersection_test, prelude::Collider, rapier::math::Pose};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::amphibious_locomotion::{RADIUS, WALK_HEIGHT};
use forge_gameplay::GameSession;
use forge_world::cell_streaming::{
    CellDetail, CellKey, CellStreamingPolicy, ProceduralCellSource, SampledCellSource,
};
use std::{collections::BTreeSet, sync::Arc};

const BLOCKED: &str = "Le point d’arrivée est occupé.";
const OUTSIDE: &str = "Le point d’arrivée est hors du terrain jouable.";

fn position(point: forge_core::Vec3) -> Vec3 {
    Vec3::new(point.x, point.y, point.z)
}

struct Spawn {
    point: Vec3,
    capsule: Collider,
}

impl Spawn {
    fn clear(&self, collider: &Collider, pose: &Pose) -> Result<(), String> {
        match intersection_test(
            &Pose::from_translation(self.point),
            self.capsule.raw.as_ref(),
            pose,
            collider.raw.as_ref(),
        ) {
            Ok(false) => Ok(()),
            Ok(true) => Err(BLOCKED.into()),
            Err(_) => Err("Impossible de vérifier le point d’arrivée.".into()),
        }
    }

    fn cuboid_support(&self, transform: &Transform, can_support: bool) -> Result<bool, String> {
        let half = transform.scale * 0.5;
        self.clear(
            &Collider::cuboid(half.x, half.y, half.z),
            &Pose::from_parts(transform.translation, transform.rotation),
        )?;
        let local = transform.rotation.inverse() * (self.point - transform.translation);
        let clearance = local.y - WALK_HEIGHT * 0.5 - half.y;
        Ok(can_support
            && local.x.abs() <= half.x - RADIUS
            && local.z.abs() <= half.z - RADIUS
            && (0.0..=WALK_HEIGHT).contains(&clearance))
    }

    fn cells(&self, policy: &CellStreamingPolicy) -> Result<BTreeSet<CellKey>, String> {
        let mut keys = BTreeSet::new();
        for x in [self.point.x - RADIUS, self.point.x + RADIUS] {
            for z in [self.point.z - RADIUS, self.point.z + RADIUS] {
                keys.insert(
                    policy
                        .cell_at([f64::from(x), f64::from(z)])
                        .map_err(|_| OUTSIDE)?,
                );
            }
        }
        Ok(keys)
    }

    fn check_mesh(&self, vertices: Vec<[f32; 3]>, indices: &[u32]) -> Result<(), String> {
        let collider = Collider::trimesh(
            vertices.into_iter().map(Vec3::from_array).collect(),
            indices.as_chunks::<3>().0.to_vec(),
        )
        .map_err(|e| e.to_string())?;
        self.clear(&collider, &Pose::IDENTITY)
    }

    fn terrain(&self, loaded: &LoadedModuleZone) -> Result<bool, String> {
        let (terrain, vegetation) =
            forge_world::river_projection::effective_terrain(loaded.zone.head())?;
        let imported = super::super::imported::prepare(loaded)?;
        let sampled = super::super::streamed::prepare_with_imported(
            loaded,
            &terrain,
            vegetation.as_ref(),
            imported.as_ref(),
        )?;
        let floor = if let Some(sampled) = sampled {
            let source = SampledCellSource::new(sampled.plan.clone(), sampled.policy.clone(), 8)?;
            for key in self.cells(&sampled.policy)? {
                let mesh = source.build(key, CellDetail::Full)?;
                self.check_mesh(mesh.positions_m, &mesh.indices)?;
            }
            sampled
                .plan
                .height_at(f64::from(self.point.x), f64::from(self.point.z))
                .map_err(|e| e.to_string())?
        } else {
            let plan = Arc::new(
                forge_world::TerrainGenerationPlan::from_document(&terrain)
                    .map_err(|e| e.to_string())?,
            );
            let policy = forge_engine::StreamedTerrainPlugin::procedural_policy(&plan)?;
            let source = ProceduralCellSource::new(plan.clone(), policy.clone(), 8)?;
            for key in self.cells(&policy)? {
                let mesh = source.build(key, CellDetail::Full)?;
                self.check_mesh(mesh.positions_m, &mesh.indices)?;
            }
            f64::from(
                plan.surface_height_at(self.point.x, self.point.z)
                    .map_err(|e| e.to_string())?,
            )
        };
        // A new actor may start slightly above terrain and settle. Never use
        // an arbitrary outside raster height or an unbounded fall as a spawn.
        let clearance = f64::from(self.point.y - WALK_HEIGHT * 0.5) - floor;
        Ok((0.0..=f64::from(WALK_HEIGHT)).contains(&clearance))
    }
}

pub(super) fn admit(loaded: &LoadedModuleZone, session: &GameSession) -> Result<(), String> {
    admit_position(loaded, session, true)
}

/// Re-admit the last saved resident pose; never silently replace it with a start.
pub(super) fn admit_saved_v2(
    loaded: &LoadedModuleZone,
    session: &GameSession,
) -> Result<(), String> {
    admit_position(loaded, session, false)
}

fn admit_position(
    loaded: &LoadedModuleZone,
    session: &GameSession,
    pristine: bool,
) -> Result<(), String> {
    let head = loaded.zone.head();
    let doc = session.document();
    let player = doc.actor(doc.player).ok_or("Départ absent.")?;
    let current = session
        .state()
        .actors
        .get(&doc.player)
        .ok_or("Personnage absent.")?;
    let spawn = Spawn {
        point: position(if pristine {
            player.position
        } else {
            current.position
        }),
        capsule: Collider::capsule_y(WALK_HEIGHT * 0.5 - RADIUS, RADIUS),
    };
    if session.source_hash() != head.content_hash()?
        || doc.area_id != head.base.terrain.area_id
        || !spawn.point.is_finite()
        || !session.state().actors.get(&doc.player).is_some_and(|p| {
            p.active && p.vitality > 0 && (!pristine || p.position == player.position)
        })
        || pristine
            && head.corrections.start.as_ref().is_some_and(|s| {
                (s.x_m - spawn.point.x).abs() > f32::EPSILON
                    || (s.z_m - spawn.point.z).abs() > f32::EPSILON
            })
    {
        return Err("Le départ de la carte ne correspond pas au personnage.".into());
    }
    // V1 must not claim safe placement through unexamined static geometry.
    if pristine
        && head
            .corrections
            .buildings
            .as_ref()
            .is_some_and(|items| !items.is_empty())
        || !super::super::manual::prepare(loaded, false)?
            .accepted()
            .is_empty()
    {
        return Err("Le décor du point d’arrivée ne peut pas être vérifié.".into());
    }
    let mut supported = spawn.terrain(loaded)?;
    if !pristine {
        for (transform, can_support) in forge_engine::authoring_buildings::admission_cuboids(head)?
        {
            supported |= spawn.cuboid_support(&transform, can_support)?;
        }
    }
    if !supported {
        return Err(OUTSIDE.into());
    }
    for (id, actor) in &session.state().actors {
        if *id != doc.player && actor.active && actor.vitality > 0 {
            spawn.clear(
                &forge_engine::gameplay::npc_collider_for_document(doc),
                &Pose::from_translation(position(actor.position)),
            )?;
        }
    }
    for object in &doc.objects {
        let current = session
            .state()
            .objects
            .get(&object.id)
            .ok_or("Objet absent.")?;
        if current.destroyed || current.consumed || current.open {
            continue;
        }
        let h = object.physics.body_half_extents_m;
        spawn.clear(
            &Collider::cuboid(h.x, h.y, h.z),
            &Pose::from_parts(
                position(current.position),
                Quat::from_array(current.rotation_xyzw),
            ),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raised_rotated_floor_supports_clear_capsule_but_wall_and_missing_floor_refuse() {
        let floor = Transform {
            translation: Vec3::new(4.0, 3.9, 6.0),
            rotation: Quat::from_rotation_y(0.7),
            scale: Vec3::new(6.0, 0.2, 4.0),
        };
        let capsule = || Collider::capsule_y(WALK_HEIGHT * 0.5 - RADIUS, RADIUS);
        let clear = Spawn {
            point: Vec3::new(4.0, 4.0 + WALK_HEIGHT * 0.5 + 0.02, 6.0),
            capsule: capsule(),
        };
        assert!(clear.cuboid_support(&floor, true).unwrap());
        assert!(!clear.cuboid_support(&floor, false).unwrap());
        let wall = Transform {
            translation: clear.point,
            rotation: floor.rotation,
            scale: Vec3::new(0.2, 3.0, 4.0),
        };
        assert_eq!(clear.cuboid_support(&wall, false).unwrap_err(), BLOCKED);
        let outside = Spawn {
            point: Vec3::new(20.0, clear.point.y, 6.0),
            capsule: capsule(),
        };
        assert!(!outside.cuboid_support(&floor, true).unwrap());
    }
}
