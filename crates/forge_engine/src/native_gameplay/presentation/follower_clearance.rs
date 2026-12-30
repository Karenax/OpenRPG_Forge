//! Explanation only: never changes navigation, collision, or persisted documents.
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Opening {
    pub floor: Transform,
    pub lintel: Transform,
}
#[derive(Clone, Copy)]
pub(super) struct Door {
    pub center: Vec3,
    pub half: Vec3,
    pub rotation: Quat,
    pub open: bool,
}

/// The straight segment must cross exactly one registered opening, and exactly
/// one actual, correctly aligned door must occupy it. This says nothing about
/// routes around other walls or the first collision.
pub(super) fn explain(
    actor: Vec3,
    target: Vec3,
    actor_height: f32,
    radius: f32,
    step: f32,
    openings: &[Opening],
    doors: &[Door],
) -> Option<&'static str> {
    if !actor.is_finite()
        || !target.is_finite()
        || !actor_height.is_finite()
        || !radius.is_finite()
        || !step.is_finite()
        || step < 0.0
        || actor_height <= 0.0
        || radius <= 0.0
    {
        return None;
    }
    let mut found = None;
    for opening in openings {
        let floor = opening.floor;
        let lintel = opening.lintel;
        if !floor.translation.is_finite()
            || !lintel.translation.is_finite()
            || !floor.scale.is_finite()
            || !lintel.scale.is_finite()
            || !floor.rotation.is_normalized()
            || !lintel.rotation.is_normalized()
            || floor.scale.min_element() <= 0.0
            || floor.rotation.dot(lintel.rotation).abs() < 0.99999
            || floor.rotation.x.abs() > 0.0001
            || floor.rotation.z.abs() > 0.0001
            || lintel.scale.x <= 0.0
            || lintel.scale.y <= 0.0
            || lintel.scale.z <= 0.0
        {
            return None;
        }
        let floor_top = floor.translation.y + floor.scale.y * 0.5;
        let height = lintel.translation.y - lintel.scale.y * 0.5 - floor_top;
        if height <= 0.0 || (actor.y - actor_height * 0.5 - floor_top).abs() > step + 0.25 {
            continue;
        }
        let inv = lintel.rotation.inverse();
        let a = inv * (actor - lintel.translation);
        let b = inv * (target - lintel.translation);
        if a.z * b.z >= 0.0 {
            continue;
        }
        // An oblique approach can clip the edge of the opening on one side
        // of a thick wall. Test the actual lintel footprint, not its midplane.
        let half_depth = lintel.scale.z * 0.5;
        let x_at = |z: f32| {
            let t = ((z - a.z) / (b.z - a.z)).clamp(0.0, 1.0);
            a.x + t * (b.x - a.x)
        };
        let (near, far) = (x_at(-half_depth), x_at(half_depth));
        let half_width = lintel.scale.x * 0.5;
        if !near.is_finite()
            || !far.is_finite()
            || near.min(far) > half_width
            || near.max(far) < -half_width
        {
            continue;
        }
        // A second plausible opening on the line makes attribution ambiguous.
        if found.is_some() {
            return None;
        }
        found = Some((*opening, height));
    }
    let (opening, height) = found?;
    let lintel = opening.lintel;
    let inv = lintel.rotation.inverse();
    let mut matches = doors.iter().filter(|door| {
        if !door.center.is_finite()
            || !door.half.is_finite()
            || !door.rotation.is_normalized()
            || door.half.min_element() <= 0.0
            || door.rotation.dot(lintel.rotation).abs() < 0.99999
        {
            return false;
        }
        let local = inv * (door.center - lintel.translation);
        local.x.abs() < 0.05
            && local.z.abs() <= lintel.scale.z * 0.5 + door.half.z + 0.02
            && door.center.y + door.half.y
                >= opening.floor.translation.y + opening.floor.scale.y * 0.5
            && door.center.y - door.half.y <= lintel.translation.y - lintel.scale.y * 0.5
    });
    if !matches.next()?.open || matches.next().is_some() {
        return None;
    }
    let narrow = radius * 2.0 > lintel.scale.x + 0.001;
    let low = actor_height > height + 0.001;
    match (narrow, low) {
        (true, true) => Some("passage.follower_both"),
        (true, false) => Some("passage.follower_narrow"),
        (false, true) => Some("passage.follower_low"),
        (false, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn opening() -> Opening {
        Opening {
            floor: Transform::from_xyz(0.0, -0.1, 0.0).with_scale(Vec3::new(8.0, 0.2, 6.0)),
            lintel: Transform::from_xyz(0.0, 2.4, -2.875).with_scale(Vec3::new(1.4, 1.2, 0.25)),
        }
    }
    fn door(open: bool) -> Door {
        Door {
            center: Vec3::new(0.0, 1.0, -3.0),
            half: Vec3::splat(0.5),
            rotation: Quat::IDENTITY,
            open,
        }
    }
    fn check(
        a: Vec3,
        b: Vec3,
        h: f32,
        r: f32,
        rooms: &[Opening],
        doors: &[Door],
    ) -> Option<&'static str> {
        explain(a, b, h, r, 0.4, rooms, doors)
    }
    #[test]
    fn oblique_path_meets_the_back_half_of_a_thick_lintel_only() {
        let start = Vec3::new(-1.331, 0.96, -4.305);
        let target = Vec3::new(-0.02, 0.997, -1.284);
        assert_eq!(
            check(start, target, 1.9, 0.3, &[opening()], &[door(true)]),
            Some("passage.follower_low")
        );
        assert_eq!(
            check(start, target, 1.9, 0.3, &[opening()], &[door(false)]),
            None
        );
        assert_eq!(
            check(
                start,
                target - Vec3::X,
                1.9,
                0.3,
                &[opening()],
                &[door(true)]
            ),
            None
        );
    }

    #[test]
    fn rotated_opening_explains_both_limits_only_with_an_aligned_door() {
        let turn = Quat::from_rotation_y(1.13);
        let offset = Vec3::new(21., 0., -3.);
        let adjust = |point| offset + turn * point;
        let mut room = opening();
        for piece in [&mut room.floor, &mut room.lintel] {
            piece.translation = adjust(piece.translation);
            piece.rotation = turn;
        }
        let a = adjust(Vec3::new(0.0, 0.95, -7.0));
        let b = adjust(Vec3::new(0.0, 0.85, -1.0));
        let panel = Door {
            center: adjust(door(true).center),
            rotation: turn,
            ..door(true)
        };
        assert_eq!(
            check(a, b, 1.9, 0.75, &[room], &[panel]),
            Some("passage.follower_both")
        );
        assert_eq!(
            check(
                a,
                b,
                1.9,
                0.75,
                &[room],
                &[Door {
                    rotation: Quat::IDENTITY,
                    ..panel
                }]
            ),
            None
        );
        assert_eq!(check(a, b, 1.9, 0.75, &[room], &[]), None);
    }
    #[test]
    fn reports_dimensions_only_for_one_open_door_on_the_actual_segment() {
        let a = Vec3::new(0.0, 0.8, -7.0);
        let b = Vec3::new(0.0, 0.85, -1.0);
        let o = opening();
        let d = door(true);
        assert_eq!(
            check(a, b, 1.6, 0.75, &[o], &[d]),
            Some("passage.follower_narrow")
        );
        assert_eq!(
            check(a, b, 1.9, 0.3, &[o], &[d]),
            Some("passage.follower_low")
        );
        assert_eq!(check(a, b, 1.6, 0.3, &[o], &[d]), None);
        assert_eq!(check(a, b, 1.6, 0.75, &[o], &[door(false)]), None);
        assert_eq!(check(a, a, 1.6, 0.75, &[o], &[d]), None);
        assert_eq!(
            check(
                a,
                b,
                1.6,
                0.75,
                &[o],
                &[Door {
                    center: Vec3::new(4.0, 1.0, -3.0),
                    ..d
                }]
            ),
            None
        );
        assert_eq!(check(a, b, 1.6, 0.75, &[o], &[d, d]), None);
        assert_eq!(check(a, b, 1.6, 0.75, &[o, o], &[d]), None);
        assert_eq!(
            check(
                Vec3::new(0.5, 0.8, -7.0),
                Vec3::new(-0.2, 0.85, -1.0),
                1.6,
                0.75,
                &[o],
                &[d]
            ),
            Some("passage.follower_narrow")
        );
        assert_eq!(
            check(
                Vec3::new(3.0, 0.8, -7.0),
                Vec3::new(3.0, 0.85, -1.0),
                1.6,
                0.75,
                &[o],
                &[d]
            ),
            None
        );
    }
}
