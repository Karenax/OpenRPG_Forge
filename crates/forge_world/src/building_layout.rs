//! Engine-neutral single-room building layout. Not a persisted authoring format.
//! Local +Y is up, floor surface is Y=0 and the entrance faces -Z.
use forge_core::{EntityId, Vec3};
use forge_project::zone_authoring::buildings::AuthoredBuilding;

pub use forge_project::building::RoomDimensions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomFace {
    West,
    East,
    Front,
    Back,
}

impl RoomFace {
    fn center(self, dimensions: RoomDimensions) -> Vec3 {
        match self {
            Self::West => Vec3::new(-dimensions.width_m / 2.0, 0.0, 0.0),
            Self::East => Vec3::new(dimensions.width_m / 2.0, 0.0, 0.0),
            Self::Front => Vec3::new(0.0, 0.0, -dimensions.depth_m / 2.0),
            Self::Back => Vec3::new(0.0, 0.0, dimensions.depth_m / 2.0),
        }
    }

    fn yaw(self) -> f32 {
        match self {
            Self::Back => 0.0,
            Self::East => 90.0,
            Self::Front => 180.0,
            Self::West => -90.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomJoin {
    Wall { source: RoomFace, target: RoomFace },
    Above,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomPose {
    pub origin_m: Vec3,
    pub yaw_degrees: f32,
}

/// Compute a one-shot pose from existing room bounds. The caller must preview
/// and explicitly apply the pose through the building command.
pub fn joined_room_pose(
    source: &AuthoredBuilding,
    target: &AuthoredBuilding,
    join: RoomJoin,
) -> Result<RoomPose, String> {
    if source.id == target.id || source.locked {
        return Err("Choisir deux bâtiments distincts et déverrouiller celui à déplacer".into());
    }
    source.effective_dimensions()?;
    target.effective_dimensions()?;
    if join == RoomJoin::Above
        && (source.dimensions.width_m > target.dimensions.width_m
            || source.dimensions.depth_m > target.dimensions.depth_m)
    {
        return Err("Le bâtiment à placer doit tenir sur le toit de référence".into());
    }
    for building in [source, target] {
        if !building.origin_m.is_finite()
            || !building.yaw_degrees.is_finite()
            || building.yaw_degrees.abs() > 360.0
        {
            return Err("Pose de bâtiment invalide".into());
        }
    }
    let rotate = |v: Vec3, yaw: f32| {
        let (sin, cos) = yaw.to_radians().sin_cos();
        Vec3::new(cos * v.x + sin * v.z, v.y, -sin * v.x + cos * v.z)
    };
    let (origin_m, yaw) = match join {
        RoomJoin::Wall {
            source: face,
            target: anchor,
        } => {
            let yaw = target.yaw_degrees + anchor.yaw() + 180.0 - face.yaw();
            let anchor = rotate(anchor.center(target.dimensions), target.yaw_degrees);
            let face = rotate(face.center(source.dimensions), yaw);
            (
                Vec3::new(
                    target.origin_m.x + anchor.x - face.x,
                    target.origin_m.y + anchor.y - face.y,
                    target.origin_m.z + anchor.z - face.z,
                ),
                yaw,
            )
        }
        RoomJoin::Above => (
            Vec3::new(
                target.origin_m.x,
                target.origin_m.y
                    + target.dimensions.clear_height_m
                    + target.dimensions.slab_m
                    + source.dimensions.slab_m,
                target.origin_m.z,
            ),
            target.yaw_degrees,
        ),
    };
    let yaw_degrees = (yaw + 180.0).rem_euclid(360.0) - 180.0;
    if !origin_m.is_finite() || !yaw_degrees.is_finite() {
        return Err("Pose d’accrochage invalide".into());
    }
    Ok(RoomPose {
        origin_m,
        yaw_degrees,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRole {
    Floor,
    Roof,
    WestWall,
    EastWall,
    BackWall,
    EntranceLeft,
    EntranceRight,
    EntranceLintel,
}

impl PartRole {
    fn key(self) -> &'static str {
        match self {
            Self::Floor => "floor",
            Self::Roof => "roof",
            Self::WestWall => "wall/west",
            Self::EastWall => "wall/east",
            Self::BackWall => "wall/back",
            Self::EntranceLeft => "entrance/left",
            Self::EntranceRight => "entrance/right",
            Self::EntranceLintel => "entrance/lintel",
        }
    }
}

/// Exact local bounds shared by future mesh and collider adapters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildingPart {
    pub id: EntityId,
    pub role: PartRole,
    pub bounds: LocalBox,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoomLayout {
    pub parts: Vec<BuildingPart>,
    /// Empty room volume, excluding slabs and walls.
    pub interior: LocalBox,
    /// Empty opening through the front wall, not a door leaf or navigation proof.
    pub doorway: LocalBox,
    pub doorway_id: EntityId,
}

impl RoomLayout {
    pub fn generate(dimensions: RoomDimensions, building_id: EntityId) -> Result<Self, String> {
        dimensions.validate()?;
        let x = dimensions.width_m / 2.0;
        let z = dimensions.depth_m / 2.0;
        let h = dimensions.clear_height_m;
        let w = dimensions.wall_m;
        let left = dimensions.door_offset_x_m - dimensions.door_width_m / 2.0;
        let right = dimensions.door_offset_x_m + dimensions.door_width_m / 2.0;
        let front = -z + w;
        let definitions = [
            (PartRole::Floor, [-x, -dimensions.slab_m, -z], [x, 0.0, z]),
            (PartRole::Roof, [-x, h, -z], [x, h + dimensions.slab_m, z]),
            (PartRole::WestWall, [-x, 0.0, -z], [-x + w, h, z]),
            (PartRole::EastWall, [x - w, 0.0, -z], [x, h, z]),
            (PartRole::BackWall, [-x + w, 0.0, z - w], [x - w, h, z]),
            (PartRole::EntranceLeft, [-x + w, 0.0, -z], [left, h, front]),
            (PartRole::EntranceRight, [right, 0.0, -z], [x - w, h, front]),
            (
                PartRole::EntranceLintel,
                [left, dimensions.door_height_m, -z],
                [right, h, front],
            ),
        ];
        let parts = definitions
            .into_iter()
            .map(|(role, min, max)| BuildingPart {
                // Dimensions/order never participate in identity: edited parts stay addressable.
                id: EntityId::deterministic(format!(
                    "building-layout/v1:{building_id}:{}",
                    role.key()
                )),
                role,
                bounds: LocalBox { min, max },
            })
            .collect();
        Ok(RoomLayout {
            parts,
            doorway_id: EntityId::deterministic(format!(
                "building-layout/v1:{building_id}:entrance/opening"
            )),
            interior: LocalBox {
                min: [-x + w, 0.0, front],
                max: [x - w, h, z - w],
            },
            doorway: LocalBox {
                min: [left, 0.0, -z],
                max: [right, dimensions.door_height_m, front],
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn building(name: &str) -> AuthoredBuilding {
        AuthoredBuilding {
            id: EntityId::deterministic(name),
            name: name.into(),
            generator_version: 1,
            origin_m: Vec3::ZERO,
            yaw_degrees: 0.0,
            locked: false,
            door_offset_override_m: None,
            dimensions: dimensions(),
        }
    }

    #[test]
    fn joined_rooms_follow_rotated_faces_and_roof_without_mutating_sources() {
        let source = building("source");
        let mut target = building("target");
        target.origin_m = Vec3::new(10.0, 2.0, 20.0);
        target.yaw_degrees = 90.0;
        let before = (source.clone(), target.clone());
        let pose = joined_room_pose(
            &source,
            &target,
            RoomJoin::Wall {
                source: RoomFace::West,
                target: RoomFace::East,
            },
        )
        .unwrap();
        assert!((pose.origin_m.x - 10.0).abs() < 1e-5);
        assert!((pose.origin_m.y - 2.0).abs() < 1e-5);
        assert!((pose.origin_m.z - 12.0).abs() < 1e-5);
        assert!((pose.yaw_degrees - 90.0).abs() < 1e-5);
        let turned = joined_room_pose(
            &source,
            &target,
            RoomJoin::Wall {
                source: RoomFace::Front,
                target: RoomFace::East,
            },
        )
        .unwrap();
        assert!((turned.origin_m.z - 13.0).abs() < 1e-5);
        assert!((turned.yaw_degrees.abs() - 180.0).abs() < 1e-5);
        let above = joined_room_pose(&source, &target, RoomJoin::Above).unwrap();
        assert!((above.origin_m.y - 5.4).abs() < 1e-5);
        assert_eq!((source.clone(), target.clone()), before);
        assert!(joined_room_pose(&source, &source, RoomJoin::Above).is_err());
        let mut locked = source.clone();
        locked.locked = true;
        assert!(joined_room_pose(&locked, &target, RoomJoin::Above).is_err());
        let mut oversized = source.clone();
        oversized.dimensions.width_m += 1.0;
        assert!(joined_room_pose(&oversized, &target, RoomJoin::Above).is_err());
    }
    fn dimensions() -> RoomDimensions {
        RoomDimensions {
            width_m: 8.0,
            depth_m: 6.0,
            clear_height_m: 3.0,
            wall_m: 0.25,
            slab_m: 0.2,
            door_width_m: 1.4,
            door_height_m: 2.2,
            door_offset_x_m: 0.0,
        }
    }
    fn intersects(a: LocalBox, b: LocalBox) -> bool {
        (0..3).all(|axis| a.min[axis] < b.max[axis] && a.max[axis] > b.min[axis])
    }
    #[test]
    fn room_and_entrance_are_empty_and_solids_do_not_overlap() {
        let layout = RoomLayout::generate(dimensions(), EntityId::deterministic("room")).unwrap();
        assert_eq!(layout.parts.len(), 8);
        for (index, part) in layout.parts.iter().enumerate() {
            assert!((0..3).all(|axis| part.bounds.max[axis] > part.bounds.min[axis]));
            assert!(!intersects(part.bounds, layout.interior));
            assert!(!intersects(part.bounds, layout.doorway));
            for other in &layout.parts[index + 1..] {
                assert_ne!(part.id, other.id);
                assert!(!intersects(part.bounds, other.bounds));
            }
        }
    }
    #[test]
    fn resizing_preserves_semantic_ids_and_parent_scopes_them() {
        let parent = EntityId::deterministic("room");
        let before = RoomLayout::generate(dimensions(), parent).unwrap();
        assert_eq!(before, RoomLayout::generate(dimensions(), parent).unwrap());
        let after = RoomLayout::generate(
            RoomDimensions {
                width_m: 12.0,
                ..dimensions()
            },
            parent,
        )
        .unwrap();
        let other =
            RoomLayout::generate(dimensions(), EntityId::deterministic("other-room")).unwrap();
        for part in &before.parts {
            let resized = after.parts.iter().find(|p| p.role == part.role).unwrap();
            assert_eq!(part.id, resized.id);
            assert!(other.parts.iter().all(|p| p.id != part.id));
        }
        assert_ne!(before.interior, after.interior);
    }
    #[test]
    fn moved_door_preserves_identity_and_keeps_a_clear_passage() {
        let parent = EntityId::deterministic("room");
        let before = RoomLayout::generate(dimensions(), parent).unwrap();
        let moved = RoomLayout::generate(
            RoomDimensions {
                door_offset_x_m: 1.5,
                ..dimensions()
            },
            parent,
        )
        .unwrap();
        assert_eq!(before.doorway_id, moved.doorway_id);
        for (original, part) in before.parts.iter().zip(&moved.parts) {
            assert_eq!(original.id, part.id);
            assert!(!intersects(part.bounds, moved.doorway));
        }
        assert!((moved.doorway.min[0] - before.doorway.min[0] - 1.5).abs() < 0.00001);
        let wider = RoomLayout::generate(
            RoomDimensions {
                width_m: 12.0,
                door_offset_x_m: 1.5,
                ..dimensions()
            },
            parent,
        )
        .unwrap();
        assert_eq!(wider.doorway, moved.doorway);
        assert_eq!(wider.doorway_id, moved.doorway_id);
    }
    #[test]
    fn invalid_dimensions_are_rejected_before_generating_parts() {
        let parent = EntityId::deterministic("room");
        for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0, 129.0] {
            assert!(
                RoomLayout::generate(
                    RoomDimensions {
                        width_m: bad,
                        ..dimensions()
                    },
                    parent
                )
                .is_err()
            );
        }
        assert!(
            RoomLayout::generate(
                RoomDimensions {
                    door_width_m: 4.0,
                    width_m: 4.0,
                    ..dimensions()
                },
                parent
            )
            .is_err()
        );
        assert!(
            RoomLayout::generate(
                RoomDimensions {
                    door_height_m: 3.0,
                    ..dimensions()
                },
                parent
            )
            .is_err()
        );
    }
}
