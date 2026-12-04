// SPDX-License-Identifier: MIT
// Adapted from the Tidewater vegetation wind convention, copyright 2026 DRG Software Solutions LLC.
// Upstream 1438b1ab; see third_party/tidewater/LICENSE.
//! CPU clock for source-compatible animated vegetation wind.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // f64-to-f32 uniform conversions are rejected when the result is non-finite.

/// Stretch both local bending and travelling gusts, keeping their authored strength.
pub(crate) const LIVE_PLANT_MOTION_RATE: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub time: f32,
    pub index: u32,
    pub offset: [f32; 2],
    pub dir: [f32; 2],
    pub speed: f32,
}

impl Pose {
    /// Pack source scene seconds, not the separately scaled vegetation phase.
    #[must_use]
    pub fn material_uniform(self) -> bevy::math::Vec4 {
        bevy::math::Vec4::new(self.dir[0], self.dir[1], self.speed, self.time)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    time: f64,
    index: u32,
    offset: [f64; 2],
    dir: [f64; 2],
    speed: f64,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            time: 0.0,
            index: 0,
            offset: [0.0; 2],
            dir: [1.0, 0.0],
            speed: 0.0,
        }
    }
}

impl Clock {
    /// Preserve a measured source phase before the first live shadow submission.
    pub fn from_acquired(
        time: f64,
        index: u32,
        offset: [f64; 2],
        dir: [f64; 2],
        speed: f64,
    ) -> Result<Self, &'static str> {
        let clock = Self {
            time,
            index,
            offset,
            dir,
            speed,
        };
        let pose = clock.pose();
        if !time.is_finite()
            || time < 0.0
            || !pose.time.is_finite()
            || !speed.is_finite()
            || speed < 0.0
            || !pose.speed.is_finite()
            || offset
                .iter()
                .chain(dir.iter())
                .any(|value| !value.is_finite())
            || pose
                .offset
                .iter()
                .chain(pose.dir.iter())
                .any(|value| !value.is_finite())
            || (dir[0].hypot(dir[1]) - 1.0).abs() > 1e-12
        {
            return Err("invalid acquired plant wind phase");
        }
        Ok(clock)
    }
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn time_seconds(&self) -> f64 {
        self.time
    }

    #[must_use]
    pub fn pose(&self) -> Pose {
        Pose {
            time: self.time as f32,
            index: self.index,
            offset: self.offset.map(|value| value as f32),
            dir: self.dir.map(|value| value as f32),
            speed: self.speed as f32,
        }
    }

    /// Advance one rendered source frame without losing accumulated gust displacement.
    pub fn advance(&mut self, dt: f64, dir: [f64; 2], speed: f64) -> Result<Pose, &'static str> {
        self.advance_at_gust_rate(dt, dir, speed, 1.0)
    }

    pub(crate) fn advance_live(
        &mut self,
        dt: f64,
        dir: [f64; 2],
        speed: f64,
    ) -> Result<Pose, &'static str> {
        self.advance_at_gust_rate(dt, dir, speed, f64::from(LIVE_PLANT_MOTION_RATE))
    }

    fn advance_at_gust_rate(
        &mut self,
        dt: f64,
        dir: [f64; 2],
        speed: f64,
        rate: f64,
    ) -> Result<Pose, &'static str> {
        if !dt.is_finite()
            || dt < 0.0
            || !speed.is_finite()
            || speed < 0.0
            || dir.iter().any(|value| !value.is_finite())
        {
            return Err("invalid plant wind motion");
        }
        let gust_speed = (0.7 * speed + 1.5) * rate;
        let next_time = self.time + dt;
        let next_offset =
            std::array::from_fn(|index| self.offset[index] + dir[index] * gust_speed * dt);
        let pose = Pose {
            time: next_time as f32,
            index: self.index.wrapping_add(1),
            offset: next_offset.map(|value| value as f32),
            dir: dir.map(|value| value as f32),
            speed: speed as f32,
        };
        if !next_time.is_finite()
            || next_offset.iter().any(|value| !value.is_finite())
            || !pose.time.is_finite()
            || pose.offset.iter().any(|value| !value.is_finite())
            || pose.dir.iter().any(|value| !value.is_finite())
            || !pose.speed.is_finite()
        {
            return Err("invalid plant wind motion");
        }
        self.time = next_time;
        self.index = pose.index;
        self.offset = next_offset;
        self.dir = dir;
        self.speed = speed;
        Ok(pose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_clock() -> Clock {
        Clock::from_acquired(2.0, 124, [0.0; 2], [1.0, 0.0], 6.0).unwrap()
    }

    #[test]
    fn generic_default_has_no_inherited_phase_or_wind() {
        let pose = Clock::default().pose();
        assert_eq!(pose.index, 0);
        assert_eq!(pose.time.to_bits(), 0.0_f32.to_bits());
        assert_eq!(pose.speed.to_bits(), 0.0_f32.to_bits());
        assert_eq!(pose.offset.map(f32::to_bits), [0.0_f32.to_bits(); 2]);
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "Exact acquired clocks and retained payloads must not admit a tolerance"
    )]
    fn acquired_phase_survives_zero_delta_and_direction_changes() {
        let mut clock = Clock::from_acquired(
            2.0,
            124,
            [4.615_278_136_603_909_5, 12.395_318_424_021_925],
            [1.0, 0.0],
            7.0,
        )
        .unwrap();
        let before = clock.pose();
        let pose = clock.advance(0.0, [0.0, 1.0], 7.0).unwrap();
        assert_eq!(pose.time, before.time);
        assert_eq!(pose.offset, before.offset);
        let pose = clock.advance(1.0 / 60.0, [0.0, 1.0], 7.0).unwrap();
        assert_eq!(pose.offset[0], before.offset[0]);
        assert!((f64::from(pose.offset[1]) - (12.395_318_424_021_925 + 6.4 / 60.0)).abs() < 1e-6);
        assert!(Clock::from_acquired(2.0, 124, [f64::NAN, 0.0], [1.0, 0.0], 7.0).is_err());
    }

    #[test]
    fn starts_at_the_source_pose() {
        let clock = reference_clock();
        assert_eq!(
            clock.pose(),
            Pose {
                time: 2.0,
                index: 124,
                offset: [0.0; 2],
                dir: [1.0, 0.0],
                speed: 6.0,
            }
        );
    }

    #[test]
    #[allow(
        clippy::float_cmp,
        reason = "Checks exact source frame constants and unchanged orthogonal components."
    )]
    fn advances_one_source_frame() {
        let mut clock = reference_clock();
        let pose = clock.advance(1.0 / 60.0, [1.0, 0.0], 6.0).unwrap();
        assert_eq!(pose.index, 125);
        assert!((pose.time - (2.0 + 1.0 / 60.0) as f32).abs() < f32::EPSILON);
        assert!((pose.offset[0] - 0.095).abs() < f32::EPSILON);
        assert_eq!(pose.offset[1], 0.0);
        assert_eq!(pose.dir, [1.0, 0.0]);
        assert_eq!(pose.speed, 6.0);
    }

    #[test]
    fn accumulates_direction_changes_without_a_jump() {
        let mut clock = reference_clock();
        clock.advance(1.0 / 60.0, [1.0, 0.0], 6.0).unwrap();
        let pose = clock.advance(1.0 / 60.0, [0.0, 1.0], 6.0).unwrap();
        assert_eq!(pose.index, 126);
        assert!((pose.offset[0] - 0.095).abs() < f32::EPSILON);
        assert!((pose.offset[1] - 0.095).abs() < f32::EPSILON);
    }

    #[test]
    fn rejects_invalid_inputs_without_mutating_the_clock() {
        let mut clock = reference_clock();
        let before = clock.clone();
        for (dt, dir, speed) in [
            (f64::NAN, [1.0, 0.0], 6.0),
            (-1.0, [1.0, 0.0], 6.0),
            (1.0, [f64::INFINITY, 0.0], 6.0),
            (1.0, [1.0, 0.0], -1.0),
            (1.0, [1.0, 0.0], f64::NAN),
            (f64::MAX, [1.0, 0.0], 6.0),
        ] {
            assert!(clock.advance(dt, dir, speed).is_err());
            assert_eq!(clock, before);
        }
    }

    #[test]
    fn wraps_the_source_frame_index() {
        let mut clock = reference_clock();
        clock.index = u32::MAX;
        let pose = clock.advance(0.0, [1.0, 0.0], 6.0).unwrap();
        assert_eq!(pose.index, 0);
        assert_eq!(clock.index, 0);
    }
}
