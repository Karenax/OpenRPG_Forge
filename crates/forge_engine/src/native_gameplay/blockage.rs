//! Short-lived explanations of actual KCC contacts; no additional collision query.
use bevy::prelude::*;
use forge_world::building_layout::PartRole;
use std::time::Duration;

const HOLD: Duration = Duration::from_secs(1);
const UNCERTAIN: &str = "passage.blocked_uncertain";
type Hit = (Entity, Option<Vec3>, Option<PartRole>);

#[derive(Resource, Default)]
pub(super) struct BlockageHint {
    last_tick: Option<u64>,
    remaining: Duration,
    text: Option<&'static str>,
    direction: Vec2,
    forward_since_contact: f32,
}

impl BlockageHint {
    pub(super) fn message(&self) -> Option<&'static str> {
        (!self.remaining.is_zero()).then_some(self.text).flatten()
    }

    fn clear(&mut self) {
        self.last_tick = None;
        self.remaining = Duration::ZERO;
        self.text = None;
        self.direction = Vec2::ZERO;
        self.forward_since_contact = 0.0;
    }

    fn sample<I>(
        &mut self,
        delta: Duration,
        tick: u64,
        requested: Vec3,
        effective: Vec3,
        overflow: bool,
        contacts: I,
    ) where
        I: Iterator<Item = Hit>,
    {
        self.remaining = self.remaining.saturating_sub(delta);
        if self.last_tick == Some(tick) {
            return;
        }
        self.last_tick = Some(tick);
        if !requested.is_finite() || !effective.is_finite() {
            self.clear();
            return;
        }
        let desired = Vec2::new(requested.x, requested.z);
        let actual = Vec2::new(effective.x, effective.z);
        let squared = desired.length_squared();
        let progress = actual.dot(desired);
        if !squared.is_finite() || !progress.is_finite() {
            self.clear();
            return;
        }
        // Leave the explanation readable when movement stops. A new
        // direction or real progress still cancels it immediately.
        if squared < 1e-8 && actual.length_squared() < 1e-8 {
            return;
        }
        if squared < 1e-8
            || (!self.remaining.is_zero() && desired.dot(self.direction) < 0.7 * squared.sqrt())
        {
            self.clear();
            return;
        }
        if progress > squared * 0.1 {
            // A glancing impact on a jamb can move the capsule forward a few
            // millimetres for one tick. Don't discard the first proven cause
            // until the player has actually advanced or changed direction.
            self.forward_since_contact += progress / squared.sqrt();
            if self.forward_since_contact >= 0.02 {
                self.clear();
            }
            return;
        }
        let current = describe(requested, effective, overflow, contacts);
        if self.remaining.is_zero() || current.is_some() && current == self.text {
            self.text = current;
            if self.text.is_some() {
                self.remaining = HOLD;
                self.direction = desired.normalize();
                self.forward_since_contact = 0.0;
            }
        }
    }
}

fn describe<I>(
    requested: Vec3,
    effective: Vec3,
    overflow: bool,
    contacts: I,
) -> Option<&'static str>
where
    I: Iterator<Item = Hit>,
{
    if !requested.is_finite() || !effective.is_finite() {
        return None;
    }
    let desired = Vec2::new(requested.x, requested.z);
    let actual = Vec2::new(effective.x, effective.z);
    let length = desired.length_squared();
    let progress = actual.dot(desired);
    if !length.is_finite() || !progress.is_finite() || length < 1e-8 || progress / length > 0.1 {
        return None;
    }
    if overflow {
        return Some(UNCERTAIN);
    }
    let mut first: Option<(Entity, Vec3, PartRole)> = None;
    for (entity, normal, role) in contacts.take(128) {
        if normal.is_some_and(|normal| !normal.is_finite()) {
            return Some(UNCERTAIN);
        }
        if role == Some(PartRole::Floor) || normal.is_some_and(|normal| normal.y > 0.7) {
            continue;
        }
        let (Some(normal), Some(role)) = (normal, role) else {
            return Some(UNCERTAIN);
        };
        // One Rapier sweep can hit a single collider several times. The wall
        // guard supplies its projected normal, Rapier the full contact normal.
        // Merge only the same collider with consistent horizontal directions.
        if let Some((id, previous, previous_role)) = first {
            let a = previous.with_y(0.0).normalize_or_zero();
            let b = normal.with_y(0.0).normalize_or_zero();
            if id != entity || previous_role != role || a.dot(b) < 0.98 {
                return Some(UNCERTAIN);
            }
        }
        if !opposes_drive(normal, desired, length) {
            return Some(UNCERTAIN);
        }
        first.get_or_insert((entity, normal, role));
    }
    let (_, _, role) = first?;
    Some(match role {
        PartRole::EntranceLintel => "passage.blocked_lintel",
        PartRole::EntranceLeft | PartRole::EntranceRight => "passage.blocked_side",
        PartRole::WestWall | PartRole::EastWall | PartRole::BackWall => "passage.blocked_wall",
        PartRole::Roof => "passage.blocked_roof",
        PartRole::Floor => UNCERTAIN,
    })
}

fn opposes_drive(normal: Vec3, desired: Vec2, length: f32) -> bool {
    let horizontal = Vec2::new(normal.x, normal.z);
    (0.9..=1.1).contains(&normal.length_squared())
        && normal.y <= 0.05
        && horizontal.length_squared() >= 0.0625
        && horizontal.dot(desired) <= -0.5 * (horizontal.length_squared() * length).sqrt()
}

fn feedback_is_current(
    tick: u64,
    translations: [Vec3; 2],
    snapshot: &crate::player_controller::PlayerRuntimeSnapshot,
    output: &bevy_rapier3d::control::KinematicCharacterControllerOutput,
    changed: bool,
) -> bool {
    changed
        && tick == snapshot.fixed_tick
        && translations[0].is_finite()
        && translations[1].is_finite()
        && translations[0].abs_diff_eq(snapshot.desired_translation, 1e-6)
        && translations[0].abs_diff_eq(output.desired_translation, 1e-6)
        && translations[1].abs_diff_eq(output.effective_translation, 1e-6)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy takes the fixed clock as a system parameter"
)]
pub(super) fn observe(
    mut hint: ResMut<BlockageHint>,
    time: Res<Time<Fixed>>,
    state: Option<Res<crate::amphibious_player::AmphibiousPlayerState>>,
    snapshot: Option<Res<crate::player_controller::PlayerRuntimeSnapshot>>,
    player: Query<
        Ref<bevy_rapier3d::control::KinematicCharacterControllerOutput>,
        With<crate::ForgePlayerCharacter>,
    >,
    ready: Option<Res<crate::PlayerSimulationReady>>,
    parts: Query<&crate::authoring_buildings::BuildingPartIdentity>,
) {
    let Some(state) = state else {
        hint.clear();
        return;
    };
    let (tick, [requested, effective]) = state.kcc_feedback();
    let (Some(snapshot), Ok(output), Some(ready)) = (snapshot, player.single(), ready) else {
        hint.clear();
        return;
    };
    if !ready.0
        || !feedback_is_current(
            tick,
            [requested, effective],
            &snapshot,
            &output,
            output.is_changed(),
        )
    {
        hint.clear();
        return;
    }
    let hits = state.kcc_contacts();
    let (drive, blocks) = state.walk_drive_evidence();
    let contacts = blocks
        .iter()
        .map(|&(e, n)| (e, Some(n)))
        .chain(hits.iter().copied())
        .map(|(entity, normal)| (entity, normal, parts.get(entity).ok().map(|part| part.role)));
    hint.sample(
        time.timestep(),
        tick,
        drive,
        effective,
        hits.len() + blocks.len() > 128,
        contacts,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_unambiguous_contact_survives_one_empty_tick_then_expires() {
        let desired = Vec3::new(0.0, 0.0, 0.05);
        let lintel = [(
            Entity::PLACEHOLDER,
            Some(Vec3::NEG_Z),
            Some(PartRole::EntranceLintel),
        )];
        let mut hint = BlockageHint::default();
        hint.sample(
            Duration::from_millis(16),
            1,
            desired,
            Vec3::ZERO,
            false,
            lintel.into_iter(),
        );
        assert_eq!(hint.message(), Some("passage.blocked_lintel"));
        hint.sample(
            Duration::from_millis(16),
            2,
            desired,
            Vec3::ZERO,
            false,
            std::iter::empty(),
        );
        assert_eq!(hint.message(), Some("passage.blocked_lintel"));
        hint.sample(
            Duration::from_millis(16),
            3,
            -desired,
            Vec3::ZERO,
            false,
            std::iter::empty(),
        );
        assert_eq!(hint.message(), None);
        hint.sample(
            Duration::ZERO,
            4,
            desired,
            Vec3::ZERO,
            false,
            lintel.into_iter(),
        );
        hint.sample(
            Duration::from_secs(1),
            5,
            desired,
            Vec3::ZERO,
            false,
            std::iter::empty(),
        );
        assert_eq!(hint.message(), None);
        hint.sample(
            Duration::ZERO,
            6,
            desired,
            Vec3::ZERO,
            false,
            lintel.into_iter(),
        );
        hint.clear();
        assert_eq!(hint.message(), None);
    }
    #[test]
    fn continuous_lintel_contact_survives_late_jamb_and_millimetre_jitter() {
        let entity = Entity::PLACEHOLDER;
        let lintel = (entity, Some(Vec3::NEG_Z), Some(PartRole::EntranceLintel));
        let jamb = (
            Entity::from_raw_u32(7).unwrap(),
            Some(Vec3::new(0.6, 0.0, -0.8)),
            Some(PartRole::EntranceLeft),
        );
        let drive = Vec3::new(-0.005, -0.0027, 0.0497);
        let mut hint = BlockageHint::default();
        let delta = Duration::from_nanos(16_666_667);
        for tick in 1..=87 {
            hint.sample(
                delta,
                tick,
                drive,
                Vec3::new(-0.005, 0., 0.),
                false,
                [lintel].into_iter(),
            );
        }
        for tick in 88..=111 {
            if tick % 8 == 0 {
                hint.sample(
                    delta,
                    tick,
                    drive,
                    Vec3::Z * 0.0051,
                    false,
                    [jamb].into_iter(),
                );
            } else {
                hint.sample(
                    delta,
                    tick,
                    drive,
                    Vec3::ZERO,
                    false,
                    [lintel, jamb].into_iter(),
                );
            }
        }
        assert_eq!(hint.message(), Some("passage.blocked_lintel"));
        hint.sample(delta, 112, drive, drive, false, std::iter::empty());
        assert_eq!(hint.message(), None);
        hint.sample(
            delta,
            113,
            drive,
            Vec3::ZERO,
            false,
            [lintel, jamb].into_iter(),
        );
        assert_eq!(hint.message(), Some(UNCERTAIN));
    }

    #[test]
    fn constrained_slide_reports_only_the_same_opposing_lintel() {
        let entity = Entity::PLACEHOLDER;
        let role = Some(PartRole::EntranceLintel);
        let guard = (entity, Some(Vec3::NEG_Z), role);
        let raw = (entity, Some(Vec3::new(0.0, -0.644, -0.765)), role);
        let drive = Vec3::new(-0.0046, -0.0027, 0.0498);
        let tangent = Vec3::new(-0.0046, 0.0, 0.0);
        let actual = Vec3::new(-0.0046, 0.0002, -0.0001);
        assert_eq!(describe(tangent, actual, false, [raw].into_iter()), None);
        assert_eq!(
            describe(drive, actual, false, [guard, raw, raw].into_iter()),
            Some("passage.blocked_lintel")
        );
        let neighbour = (Entity::from_raw_u32(7).unwrap(), raw.1, role);
        for other in [neighbour, (entity, Some(Vec3::X), role)] {
            assert_eq!(
                describe(drive, actual, false, [guard, other].into_iter()),
                Some(UNCERTAIN)
            );
        }
        assert_eq!(
            describe(drive, drive, false, [guard, raw].into_iter()),
            None
        );
    }

    #[test]
    fn stale_or_mismatched_player_feedback_is_not_attributed() {
        let requested = Vec3::new(0.0, 0.0, 0.05);
        let snapshot = crate::player_controller::PlayerRuntimeSnapshot {
            fixed_tick: 10,
            desired_translation: requested,
            ..default()
        };
        let mut output = bevy_rapier3d::control::KinematicCharacterControllerOutput {
            desired_translation: requested,
            effective_translation: Vec3::ZERO,
            ..default()
        };
        assert!(feedback_is_current(
            10,
            [requested, Vec3::ZERO],
            &snapshot,
            &output,
            true
        ));
        assert!(!feedback_is_current(
            10,
            [requested, Vec3::ZERO],
            &snapshot,
            &output,
            false
        ));
        assert!(!feedback_is_current(
            11,
            [requested, Vec3::ZERO],
            &snapshot,
            &output,
            true
        ));
        output.desired_translation = -requested;
        assert!(!feedback_is_current(
            10,
            [requested, Vec3::ZERO],
            &snapshot,
            &output,
            true
        ));
    }

    #[test]
    fn floors_slopes_wrong_direction_and_ambiguity_never_attribute_a_lintel() {
        let desired = Vec3::new(0.0, 0.0, 0.05);
        let lintel = (
            Entity::PLACEHOLDER,
            Some(Vec3::NEG_Z),
            Some(PartRole::EntranceLintel),
        );
        let call =
            |wanted, moved, hits: &[Hit]| describe(wanted, moved, false, hits.iter().copied());
        assert_eq!(call(desired, desired, &[lintel]), None);
        assert_eq!(
            call(
                desired,
                Vec3::ZERO,
                &[(Entity::PLACEHOLDER, Some(Vec3::Y), Some(PartRole::Floor))]
            ),
            None
        );
        assert_eq!(
            call(
                desired,
                Vec3::ZERO,
                &[lintel, (Entity::PLACEHOLDER, None, None)]
            ),
            Some(UNCERTAIN)
        );
        assert_eq!(
            call(
                desired,
                Vec3::ZERO,
                &[(Entity::PLACEHOLDER, Some(Vec3::Z), lintel.2)]
            ),
            Some(UNCERTAIN)
        );
        assert_eq!(
            call(
                desired,
                Vec3::ZERO,
                &[(
                    Entity::PLACEHOLDER,
                    Some(Vec3::new(0.0, 0.6, -0.8)),
                    lintel.2
                )]
            ),
            Some(UNCERTAIN)
        );
        assert_eq!(
            call(
                desired,
                Vec3::ZERO,
                &[(Entity::PLACEHOLDER, Some(Vec3::splat(f32::NAN)), lintel.2)]
            ),
            Some(UNCERTAIN)
        );
        assert_eq!(
            describe(desired, Vec3::ZERO, true, std::iter::empty()),
            Some(UNCERTAIN)
        );
        assert_eq!(call(Vec3::splat(f32::NAN), Vec3::ZERO, &[lintel]), None);
        assert_eq!(call(Vec3::splat(f32::MAX), Vec3::ZERO, &[lintel]), None);
    }
}
