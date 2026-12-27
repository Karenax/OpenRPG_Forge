//! Disposable camera framing, derived from the accepted room, never persisted.
use forge_core::Vec3;
use forge_project::zone_authoring::buildings::AuthoredBuilding;

pub(super) fn decimal(value: f32) -> String {
    value.to_string().replace('.', ",")
}

pub(super) fn position(point: Vec3) -> String {
    format!(
        "X {} m · Y {} m · Z {} m",
        decimal(point.x),
        decimal(point.y),
        decimal(point.z)
    )
}

/// Accepted provenance, independent of the editable form's pending values.
pub(super) fn door_origin(recipe: f32, correction: Option<f32>, locked: bool) -> String {
    let source = correction.map_or_else(
        || {
            format!(
                "Position d’origine de la porte sur l’axe X local du bâtiment · {} m",
                decimal(recipe)
            )
        },
        |value| {
            format!(
                "Porte sur l’axe X local du bâtiment · origine {} m · retouche appliquée {} m",
                decimal(recipe),
                decimal(value)
            )
        },
    );
    let lock = if locked {
        "Le bâtiment et sa porte sont verrouillés ensemble."
    } else {
        "La porte se verrouille avec le bâtiment."
    };
    format!("{source}. {lock} Les modifications restent en brouillon jusqu’à Appliquer.")
}

pub(super) fn frame(building: &AuthoredBuilding, doorway: bool) -> (Vec3, Vec3) {
    let d = building.dimensions;
    let (pivot, offset) = if doorway {
        (
            Vec3::new(
                building.door_offset_override_m.unwrap_or(d.door_offset_x_m),
                d.door_height_m * 0.5,
                -d.depth_m * 0.5,
            ),
            Vec3::new(0.0, 0.4, -d.door_height_m.max(d.door_width_m) * 2.0),
        )
    } else {
        let distance = d.width_m.max(d.depth_m).max(d.clear_height_m) * 1.8;
        (
            Vec3::new(0.0, d.clear_height_m * 0.5, 0.0),
            Vec3::new(distance * 0.5, distance * 0.3, -distance),
        )
    };
    let eye = Vec3::new(pivot.x + offset.x, pivot.y + offset.y, pivot.z + offset.z);
    (to_world(building, pivot), to_world(building, eye))
}

fn to_world(building: &AuthoredBuilding, p: Vec3) -> Vec3 {
    let (sin, cos) = building.yaw_degrees.to_radians().sin_cos();
    Vec3::new(
        building.origin_m.x + cos * p.x + sin * p.z,
        building.origin_m.y + p.y,
        building.origin_m.z - sin * p.x + cos * p.z,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::EntityId;
    use forge_project::building::RoomDimensions;

    #[test]
    fn door_origin_distinguishes_an_explicit_zero_from_inheritance() {
        let inherited = door_origin(1.5, None, false);
        assert!(inherited.contains("origine de la porte"));
        assert!(inherited.contains("1,5 m"));
        assert!(!inherited.contains("retouche appliquée"));
        let corrected = door_origin(1.5, Some(0.0), true);
        assert!(corrected.contains("origine 1,5 m"));
        assert!(corrected.contains("retouche appliquée 0 m"));
        assert!(corrected.contains("verrouillés ensemble"));
    }

    #[test]
    fn coordinates_keep_precision_and_separate_axes() {
        assert_eq!(
            position(Vec3::new(-1.25, 0.0, 10.75)),
            "X -1,25 m · Y 0 m · Z 10,75 m"
        );
    }

    #[test]
    fn camera_faces_the_rotated_front_and_tracks_the_door_override() {
        let mut building = AuthoredBuilding {
            id: EntityId::deterministic("camera-room"),
            name: "Room".into(),
            generator_version: 1,
            origin_m: Vec3::new(20.0, 3.0, 20.0),
            yaw_degrees: 0.0,
            locked: false,
            door_offset_override_m: Some(1.5),
            dimensions: RoomDimensions {
                width_m: 8.0,
                depth_m: 6.0,
                clear_height_m: 3.0,
                wall_m: 0.25,
                slab_m: 0.2,
                door_width_m: 1.4,
                door_height_m: 2.2,
                door_offset_x_m: 0.0,
            },
        };
        for yaw in [0.0_f32, 90.0, 180.0, -90.0] {
            building.yaw_degrees = yaw;
            let original = building.clone();
            let (sin, cos) = yaw.to_radians().sin_cos();
            for doorway in [false, true] {
                let (pivot, eye) = frame(&building, doorway);
                // Inverse rotation: the eye must be outside the entrance (-Z) wall.
                let local_eye_z = sin * (eye.x - 20.0) + cos * (eye.z - 20.0);
                assert!(local_eye_z < -3.0);
                if doorway {
                    let local_pivot_x = cos * (pivot.x - 20.0) - sin * (pivot.z - 20.0);
                    let local_pivot_z = sin * (pivot.x - 20.0) + cos * (pivot.z - 20.0);
                    assert!((local_pivot_x - 1.5).abs() < 0.0001);
                    assert!((local_pivot_z + 3.0).abs() < 0.0001);
                }
            }
            assert_eq!(building, original);
        }
        building.door_offset_override_m = None;
        building.yaw_degrees = 0.0;
        assert!((frame(&building, true).0.x - 20.0).abs() < 0.0001);
    }
}
