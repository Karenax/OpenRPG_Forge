//! Validate the destination before any inventory can leave the entry.
//! No simulation tick, scene construction or collection at the arrival point.
use bevy::prelude::{Quat, Transform, Vec3};
use bevy_rapier3d::{parry::query::intersection_test, prelude::Collider, rapier::math::Pose};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::amphibious_locomotion::RADIUS;
#[cfg(test)]
use forge_engine::amphibious_locomotion::WALK_HEIGHT;
use forge_gameplay::GameSession;
use forge_world::cell_streaming::{
    CellDetail, CellKey, CellStreamingPolicy, ProceduralCellSource, SampledCellSource,
};
use std::{collections::BTreeSet, sync::Arc};

const BLOCKED: &str = "Le point d’arrivée est occupé.";
const OUTSIDE: &str = "Le point d’arrivée est hors du terrain jouable.";
// Rapier can persist a capsule exactly tangent to the terrain or an upper floor.
// The probe may lift it by at most 0.1 mm, without moving the saved actor.
const SUPPORT_CONTACT_EPSILON: f32 = 0.000_1;

fn position(point: forge_core::Vec3) -> Vec3 {
    Vec3::new(point.x, point.y, point.z)
}

struct Spawn {
    point: Vec3,
    capsule: Collider,
    standing_height: f32,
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

    // Only the support under the feet gets a second contact probe. Walls,
    // ceilings, edges and other actors always use the exact saved capsule.
    fn clear_support(&self, collider: &Collider, pose: &Pose) -> Result<(), String> {
        match self.clear(collider, pose) {
            Err(error) if error == BLOCKED => Self {
                point: self.point + Vec3::Y * SUPPORT_CONTACT_EPSILON,
                capsule: self.capsule.clone(),
                standing_height: self.standing_height,
            }
            .clear(collider, pose),
            result => result,
        }
    }

    fn cuboid_support(&self, transform: &Transform, can_support: bool) -> Result<bool, String> {
        let half = transform.scale * 0.5;
        let local = transform.rotation.inverse() * (self.point - transform.translation);
        let clearance = local.y - self.standing_height * 0.5 - half.y;
        // A yaw-only slab fully under the footprint has an exact vertical
        // separation. GJK may classify an identical tangent pose differently
        // along a long slab. Never apply this shortcut to a tilt or an edge.
        let above = can_support
            && transform.rotation.x == 0.0
            && transform.rotation.z == 0.0
            && local.x.abs() <= half.x - RADIUS
            && local.z.abs() <= half.z - RADIUS
            && (-SUPPORT_CONTACT_EPSILON..=self.standing_height).contains(&clearance);
        if above {
            return Ok(true);
        }
        let collider = Collider::cuboid(half.x, half.y, half.z);
        let pose = Pose::from_parts(transform.translation, transform.rotation);
        self.clear(&collider, &pose)?;
        Ok(false)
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

    fn check_mesh(
        &self,
        vertices: Vec<[f32; 3]>,
        indices: &[u32],
        admission: Admission,
    ) -> Result<(), String> {
        let collider = Collider::trimesh(
            vertices.into_iter().map(Vec3::from_array).collect(),
            indices.as_chunks::<3>().0.to_vec(),
        )
        .map_err(|e| e.to_string())?;
        match self.clear_support(&collider, &Pose::IDENTITY) {
            Err(error)
                if error == BLOCKED
                    && admission == Admission::Resident
                    && self.only_shallow_support(&collider) =>
            {
                Ok(())
            }
            result => result,
        }
    }

    // Some old checkpoints record point feet on a gently sloped triangle.
    // The boolean mesh test can still report overlap after the small lift.
    // Require a signed separation on *every* original touching triangle. A
    // wall, an edge contact without a supporting face, a deeper penetration
    // or an unsupported query must never be hidden by a nearby floor.
    fn only_shallow_support(&self, collider: &Collider) -> bool {
        use bevy_rapier3d::parry::query::contact;
        let Some(mesh) = collider.raw.as_trimesh() else {
            return false;
        };
        let pose = Pose::from_translation(self.point);
        let shape = self.capsule.raw.as_ref();
        let delta = Vec3::new(RADIUS, self.standing_height * 0.5, RADIUS)
            + Vec3::splat(SUPPORT_CONTACT_EPSILON);
        let mut supported = false;
        for face in mesh.triangles() {
            let lo = face.a.min(face.b).min(face.c);
            let hi = face.a.max(face.b).max(face.c);
            if lo.cmpgt(self.point + delta).any() || hi.cmplt(self.point - delta).any() {
                continue;
            }
            match intersection_test(&pose, shape, &Pose::IDENTITY, &face) {
                Ok(false) => continue,
                Err(_) => return false,
                Ok(true) => {}
            }
            let Ok(Some(hit)) = contact(
                &pose,
                shape,
                &Pose::IDENTITY,
                &face,
                SUPPORT_CONTACT_EPSILON,
            ) else {
                return false;
            };
            let plane = (face.b - face.a).cross(face.c - face.a).normalize_or_zero();
            if !(-SUPPORT_CONTACT_EPSILON..=SUPPORT_CONTACT_EPSILON).contains(&hit.dist)
                || !hit.normal2.is_finite()
                || hit.normal2.y < 0.99
                || !plane.is_finite()
                || plane.dot(hit.normal2).abs() < 0.99999
                || !hit.point2.is_finite()
                || hit.point2.y
                    > self.point.y - self.standing_height * 0.5
                        + 0.01 * RADIUS
                        + SUPPORT_CONTACT_EPSILON
            {
                return false;
            }
            supported = true;
        }
        supported
    }

    fn terrain(&self, loaded: &LoadedModuleZone, admission: Admission) -> Result<bool, String> {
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
                self.check_mesh(mesh.positions_m, &mesh.indices, admission)?;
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
                self.check_mesh(mesh.positions_m, &mesh.indices, admission)?;
            }
            f64::from(
                plan.surface_height_at(self.point.x, self.point.z)
                    .map_err(|e| e.to_string())?,
            )
        };
        // A new actor may start slightly above terrain and settle. Never use
        // an arbitrary outside raster height or an unbounded fall as a spawn.
        let clearance = f64::from(self.point.y - self.standing_height * 0.5) - floor;
        Ok(
            (-f64::from(SUPPORT_CONTACT_EPSILON)..=f64::from(self.standing_height))
                .contains(&clearance),
        )
    }
}

pub(super) fn admit(loaded: &LoadedModuleZone, session: &GameSession) -> Result<(), String> {
    admit_position(loaded, session, Admission::Initial)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Admission {
    Initial,
    Arrival,
    Resident,
}

/// A reloaded resident may have stopped on the top of a fixed gameplay prop.
/// Incoming passages cannot use this exception to land on an occupied object.
pub(super) fn admit_checkpoint(
    loaded: &LoadedModuleZone,
    session: &GameSession,
) -> Result<(), String> {
    admit_position(loaded, session, Admission::Resident)
}

/// Validate an incoming pose without falling back to the configured start.
pub(super) fn admit_saved_v2(
    loaded: &LoadedModuleZone,
    session: &GameSession,
) -> Result<(), String> {
    admit_position(loaded, session, Admission::Arrival)
}

fn configured_start(loaded: &LoadedModuleZone, height: f32) -> Result<Vec3, String> {
    let (terrain, vegetation) =
        forge_world::river_projection::effective_terrain(loaded.zone.head())?;
    let imported = super::super::imported::prepare(loaded)?;
    let sampled = super::super::streamed::prepare_with_imported(
        loaded,
        &terrain,
        vegetation.as_ref(),
        imported.as_ref(),
    )?;
    let procedural = if sampled.is_none() {
        Some(
            forge_world::TerrainGenerationPlan::from_document(&terrain)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let mut profile = forge_world::embedded_visual_valley_player_controller_profile()
        .map_err(|e| e.to_string())?;
    let mut motion = super::super::motion_profile()?;
    motion.standing_height_m = height;
    forge_engine::amphibious_player::configure_player_profile_with_motion(&mut profile, motion);
    super::super::scene::initial_spawn(
        loaded.zone.head(),
        sampled.as_ref(),
        procedural.as_ref(),
        &profile,
    )
}

fn use_configured_start(pristine: bool, authored_start: bool, player_body: bool) -> bool {
    pristine && authored_start && player_body
}

fn admit_position(
    loaded: &LoadedModuleZone,
    session: &GameSession,
    admission: Admission,
) -> Result<(), String> {
    let pristine = admission == Admission::Initial;
    let head = loaded.zone.head();
    let doc = session.document();
    let player = doc.actor(doc.player).ok_or("Départ absent.")?;
    let current = session
        .state()
        .actors
        .get(&doc.player)
        .ok_or("Personnage absent.")?;
    let standing_height = doc.player_standing_height_m();
    let mut spawn = Spawn {
        standing_height,
        point: position(if pristine {
            player.position
        } else {
            current.position
        }),
        capsule: Collider::capsule_y(standing_height * 0.5 - RADIUS, RADIUS),
    };
    if use_configured_start(
        pristine,
        head.corrections.start.is_some(),
        doc.simulation
            .as_ref()
            .is_some_and(|s| s.player_body.is_some()),
    ) {
        spawn.point = configured_start(loaded, standing_height)?;
    }
    if session.source_hash() != head.content_hash()?
        || doc.area_id != head.base.terrain.area_id
        || !spawn.point.is_finite()
        || !session.state().actors.get(&doc.player).is_some_and(|p| {
            p.active && p.vitality > 0 && (!pristine || p.position == player.position)
        })
        || pristine
            && head.corrections.start.as_ref().is_some_and(|s| {
                (s.x_m - player.position.x).abs() > f32::EPSILON
                    || (s.z_m - player.position.z).abs() > f32::EPSILON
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
    let mut supported = spawn.terrain(loaded, admission)?;
    if !pristine {
        for (transform, can_support) in forge_engine::authoring_buildings::admission_cuboids(head)?
        {
            supported |= spawn.cuboid_support(&transform, can_support)?;
        }
    }
    if !supported && admission != Admission::Resident {
        return Err(OUTSIDE.into());
    }
    supported |= clear_resident_scene(&spawn, session, admission)?;
    if !supported {
        return Err(OUTSIDE.into());
    }
    Ok(())
}

fn clear_resident_scene(
    spawn: &Spawn,
    session: &GameSession,
    admission: Admission,
) -> Result<bool, String> {
    let doc = session.document();
    let mut supported = false;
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
        let center = position(current.position);
        let rotation = Quat::from_array(current.rotation_xyzw);
        let half = position(h);
        let fixed_prop = matches!(object.kind, forge_gameplay::ObjectKind::Prop)
            && object.physics.mass_kg == 0.0
            && !object.physics.pushable
            && !object.physics.throwable
            && !current.released
            && !current.in_motion;
        supported |= spawn.check_object(center, rotation, half, fixed_prop, admission)?;
    }
    Ok(supported)
}

impl Spawn {
    fn check_object(
        &self,
        center: Vec3,
        rotation: Quat,
        half: Vec3,
        fixed_prop: bool,
        admission: Admission,
    ) -> Result<bool, String> {
        // The lowest point of a vertical capsule is on its centre line. A
        // grounded player can legitimately overhang the front of a stair.
        // Only a resident's exact top-face contact qualifies. Keep the saved
        // pose and test all other bodies at their actual transforms.
        if admission == Admission::Resident && fixed_prop && rotation.x == 0.0 && rotation.z == 0.0
        {
            let local = rotation.inverse() * (self.point - center);
            let gap = local.y - self.standing_height * 0.5 - half.y;
            if local.x.abs() < half.x
                && local.z.abs() < half.z
                && gap.abs() <= SUPPORT_CONTACT_EPSILON
            {
                return Ok(true);
            }
        }
        self.clear(
            &Collider::cuboid(half.x, half.y, half.z),
            &Pose::from_parts(center, rotation),
        )?;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_start_altitude_only_replaces_legacy_position_for_new_profile() {
        let legacy_player = Vec3::new(0.0, 1.0, 0.0);
        let elevated_start = Vec3::new(0.0, 11.95, 0.0);
        let chosen = |pristine, authored, profile| {
            if use_configured_start(pristine, authored, profile) {
                elevated_start
            } else {
                legacy_player
            }
        };
        assert_eq!(chosen(true, true, false), legacy_player);
        assert_eq!(chosen(true, true, true), elevated_start);
        assert_eq!(chosen(false, true, true), legacy_player);
        assert_eq!(chosen(true, false, true), legacy_player);
    }

    #[test]
    fn terrain_contact_admits_grounded_capsule_but_not_penetration_or_wall() {
        let floor = vec![[-2.0, 0.0, -2.0], [2.0, 0.0, -2.0], [0.0, 0.0, 2.0]];
        let wall = vec![[0.25, -2.0, -2.0], [0.25, 2.0, -2.0], [0.25, 0.0, 2.0]];
        let spawn = |height| Spawn {
            point: Vec3::new(0.0, height, 0.0),
            standing_height: WALK_HEIGHT,
            capsule: Collider::capsule_y(WALK_HEIGHT * 0.5 - RADIUS, RADIUS),
        };
        let grounded = spawn(WALK_HEIGHT * 0.5);
        grounded
            .check_mesh(floor.clone(), &[0, 1, 2], Admission::Initial)
            .unwrap();
        assert_eq!(
            spawn(WALK_HEIGHT * 0.5 - 0.002)
                .check_mesh(floor, &[0, 1, 2], Admission::Initial)
                .unwrap_err(),
            BLOCKED
        );
        assert_eq!(
            grounded
                .check_mesh(wall, &[0, 1, 2], Admission::Initial)
                .unwrap_err(),
            BLOCKED
        );
    }

    #[test]
    fn resident_on_shallow_triangle_still_rejects_walls_roofs_and_deeper_overlap() {
        let saved = Vec3::new(6.197_171_7, 0.605_510_23, -8.401_52);
        let mut spawn = Spawn {
            point: saved,
            standing_height: 1.7,
            capsule: Collider::capsule_y(0.85 - RADIUS, RADIUS),
        };
        let floor = vec![
            [6., -0.248_275_88, -10.],
            [6., -0.237_413_8, -8.],
            [8., -0.297_931_05, -10.],
        ];
        spawn
            .check_mesh(floor.clone(), &[0, 1, 2], Admission::Resident)
            .unwrap();
        assert_eq!(spawn.point, saved);
        for obstacle in [
            [[6.4, -2., -10.], [6.4, 3., -10.], [6.4, 0., -7.]],
            [[6., 1.45, -10.], [6., 1.45, -8.], [8., 1.45, -10.]],
        ] {
            let mut mesh = floor.clone();
            mesh.extend(obstacle);
            assert_eq!(
                spawn
                    .check_mesh(mesh, &[0, 1, 2, 3, 4, 5], Admission::Resident)
                    .unwrap_err(),
                BLOCKED
            );
        }
        spawn.point.y -= 0.002;
        for admission in [Admission::Resident, Admission::Initial, Admission::Arrival] {
            assert_eq!(
                spawn
                    .check_mesh(floor.clone(), &[0, 1, 2], admission)
                    .unwrap_err(),
                BLOCKED
            );
        }
    }

    #[test]
    fn reloading_a_step_accepts_the_exact_top_contact_only_for_fixed_props() {
        let half = Vec3::new(0.7, 0.075, 0.4);
        let center = Vec3::new(21.0, 0.075, -4.3);
        let standing_height = 1.7;
        let mut resident = Spawn {
            point: Vec3::new(21.142_426, 1.0, -4.642_158_5),
            standing_height,
            capsule: Collider::capsule_y(standing_height * 0.5 - RADIUS, RADIUS),
        };
        let saved = resident.point;
        let admit =
            |s: &Spawn, fixed, mode| s.check_object(center, Quat::IDENTITY, half, fixed, mode);
        assert!(admit(&resident, true, Admission::Resident).unwrap());
        assert_eq!(resident.point, saved);
        for mode in [Admission::Initial, Admission::Arrival] {
            assert_ne!(admit(&resident, true, mode), Ok(true));
        }
        assert_ne!(admit(&resident, false, Admission::Resident), Ok(true));
        resident.point.y -= 0.002;
        for mode in [Admission::Initial, Admission::Arrival, Admission::Resident] {
            assert_eq!(admit(&resident, true, mode).unwrap_err(), BLOCKED);
            assert_eq!(admit(&resident, false, mode).unwrap_err(), BLOCKED);
        }
        resident.point = center;
        assert_eq!(
            admit(&resident, true, Admission::Resident).unwrap_err(),
            BLOCKED
        );
        resident.point = Vec3::new(21.0, 0.5, -4.8);
        assert_eq!(
            admit(&resident, true, Admission::Resident).unwrap_err(),
            BLOCKED
        );
        resident.point = Vec3::new(21.0, 1.0, -4.3);
        assert_ne!(
            resident.check_object(
                center,
                Quat::from_rotation_x(0.2),
                half,
                true,
                Admission::Resident
            ),
            Ok(true)
        );
        let turn = Quat::from_rotation_y(1.0);
        resident.point = center + turn * (saved - center);
        assert!(
            resident
                .check_object(center, turn, half, true, Admission::Resident)
                .unwrap()
        );
    }

    #[test]
    fn resting_on_a_yaw_only_floor_is_stable_across_the_whole_walk() {
        let mut slab = Transform {
            translation: Vec3::new(0.0, 3.3, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(8.0, 0.2, 6.0),
        };
        for yaw in [0.0, 0.7, -1.05, std::f32::consts::FRAC_PI_2] {
            slab.rotation = Quat::from_rotation_y(yaw);
            for step in 0..=10_u16 {
                let mut actor = Spawn {
                    point: Vec3::new(0.0, 3.4 + WALK_HEIGHT * 0.5, -f32::from(step) / 10.0),
                    standing_height: WALK_HEIGHT,
                    capsule: Collider::capsule_y(WALK_HEIGHT * 0.5 - RADIUS, RADIUS),
                };
                assert!(actor.cuboid_support(&slab, true).unwrap());
                actor.point.y -= 0.002;
                assert_eq!(actor.cuboid_support(&slab, true).unwrap_err(), BLOCKED);
            }
        }
        slab.rotation = Quat::IDENTITY;
        let mut actor = Spawn {
            point: Vec3::new(4.0 - RADIUS / 2.0, 3.4 + WALK_HEIGHT * 0.5 + 0.03, 0.0),
            standing_height: WALK_HEIGHT,
            capsule: Collider::capsule_y(WALK_HEIGHT * 0.5 - RADIUS, RADIUS),
        };
        assert!(!actor.cuboid_support(&slab, true).unwrap());
        actor.point.x = 0.0;
        slab.rotation = Quat::from_rotation_x(0.01);
        assert!(!actor.cuboid_support(&slab, true).unwrap());
    }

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
            standing_height: WALK_HEIGHT,
            capsule: capsule(),
        };
        assert!(clear.cuboid_support(&floor, true).unwrap());
        assert!(!clear.cuboid_support(&floor, false).unwrap());
        let mut resting = Spawn {
            point: Vec3::new(4.0, 4.0 + WALK_HEIGHT * 0.5, 6.0),
            standing_height: WALK_HEIGHT,
            capsule: capsule(),
        };
        assert!(resting.cuboid_support(&floor, true).unwrap());
        resting.point.y -= 0.002;
        assert_eq!(resting.cuboid_support(&floor, true).unwrap_err(), BLOCKED);
        resting.point.y = floor.translation.y - 0.1 - WALK_HEIGHT * 0.5 + 0.001;
        assert_eq!(resting.cuboid_support(&floor, true).unwrap_err(), BLOCKED);
        let wall = Transform {
            translation: clear.point,
            rotation: floor.rotation,
            scale: Vec3::new(0.2, 3.0, 4.0),
        };
        assert_eq!(clear.cuboid_support(&wall, false).unwrap_err(), BLOCKED);
        let outside = Spawn {
            point: Vec3::new(20.0, clear.point.y, 6.0),
            standing_height: WALK_HEIGHT,
            capsule: capsule(),
        };
        assert!(!outside.cuboid_support(&floor, true).unwrap());
    }

    #[test]
    fn configured_height_controls_real_lintel_clearance_and_floor_support() {
        let lintel = Collider::cuboid(0.7, 0.25, 0.2);
        let pose = Pose::from_translation(Vec3::new(0.0, 2.10, 0.0));
        let capsule = |height| Spawn {
            point: Vec3::new(0.0, height * 0.5, 0.0),
            capsule: Collider::capsule_y(height * 0.5 - RADIUS, RADIUS),
            standing_height: height,
        };
        assert!(capsule(1.8).clear(&lintel, &pose).is_ok());
        assert!(capsule(1.9).clear(&lintel, &pose).is_err());
        let floor = Transform::from_xyz(0.0, -0.1, 0.0).with_scale(Vec3::new(8.0, 0.2, 6.0));
        assert!(capsule(1.8).cuboid_support(&floor, true).unwrap());
        assert!(capsule(1.9).cuboid_support(&floor, true).unwrap());
        let mut penetrating = capsule(1.9);
        penetrating.point.y -= 0.002;
        assert!(penetrating.cuboid_support(&floor, true).is_err());
    }
}
