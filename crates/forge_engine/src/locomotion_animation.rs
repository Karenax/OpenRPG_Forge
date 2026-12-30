//! Runtime-only blend policy for locomotion clips. This never projects a pose onto the actor.
use forge_project::PlayerControllerProfile;

/// Weights for idle, walking and running clips, in that order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocomotionBlend {
    speed_mps: f32,
}

impl Default for LocomotionBlend {
    fn default() -> Self {
        Self { speed_mps: 0.0 }
    }
}

impl LocomotionBlend {
    /// Smooth observed horizontal speed using elapsed seconds, independently of frame rate.
    pub fn update(&mut self, speed_mps: f32, delta_secs: f32) {
        if !speed_mps.is_finite() || !delta_secs.is_finite() || delta_secs <= 0.0 {
            return;
        }
        let alpha = 1.0 - (-12.0 * delta_secs).exp();
        self.speed_mps += (speed_mps.max(0.0) - self.speed_mps) * alpha;
    }

    /// Blend against the same walk and sprint speeds used by the controller.
    #[must_use]
    pub fn weights(&self, profile: &PlayerControllerProfile) -> [f32; 3] {
        let walk = profile.walk_speed_mps;
        let run = walk * profile.sprint_multiplier;
        if !walk.is_finite() || walk <= 0.0 || !run.is_finite() {
            return [1.0, 0.0, 0.0];
        }
        let walk_start = walk * 0.55;
        if self.speed_mps < walk_start {
            let moving = (self.speed_mps / walk_start).clamp(0.0, 1.0);
            return [1.0 - moving, moving, 0.0];
        }
        let running = if run > walk {
            ((self.speed_mps - walk) / (run - walk)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        [0.0, 1.0 - running, running]
    }

    /// Shared gait cycles per second keep walk and run clips in phase.
    #[must_use]
    pub fn gait_frequency(&self, profile: &PlayerControllerProfile) -> f32 {
        if !profile.walk_speed_mps.is_finite() || profile.walk_speed_mps <= 0.0 {
            return 0.0;
        }
        (self.speed_mps / profile.walk_speed_mps).clamp(0.0, 2.0)
    }
}

/// Weight an authored turn only while the physical body is nearly stationary.
#[must_use]
pub fn turn_weight(speed_mps: f32, angle_radians: f32, delta_secs: f32, available: bool) -> f32 {
    if !available
        || !(0.0..0.1).contains(&speed_mps)
        || !angle_radians.is_finite()
        || angle_radians < 0.0
        || !delta_secs.is_finite()
        || delta_secs <= 0.0
    {
        return 0.0;
    }
    (angle_radians / delta_secs / 2.0).clamp(0.0, 1.0)
}

/// Route missing clip weights to the nearest available pose. No clip means a static scene pose.
#[must_use]
pub fn available_weights(weights: [f32; 3], available: [bool; 3]) -> [f32; 3] {
    let mut result = [0.0; 3];
    for (index, weight) in weights.into_iter().enumerate() {
        if let Some(target) = (0_usize..3)
            .filter(|&candidate| available[candidate])
            .min_by_key(|&candidate| candidate.abs_diff(index))
        {
            result[target] += weight;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> PlayerControllerProfile {
        PlayerControllerProfile {
            capsule_radius_m: 0.35,
            capsule_half_segment_m: 0.55,
            walk_speed_mps: 5.0,
            sprint_multiplier: 1.6,
            acceleration_mps2: 24.0,
            braking_mps2: 32.0,
            gravity_mps2: -24.0,
            jump_speed_mps: 8.0,
            max_step_height_m: 0.4,
            min_step_width_m: 0.35,
            ground_snap_m: 0.25,
            max_slope_climb_degrees: 45.0,
            min_slope_slide_degrees: 50.0,
        }
    }

    fn assert_weights(actual: [f32; 3], expected: [f32; 3]) {
        assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
    }

    #[test]
    fn locomotion_animation_profile_and_stop_are_continuous() {
        let profile = profile();
        let mut blend = LocomotionBlend::default();
        assert_weights(blend.weights(&profile), [1.0, 0.0, 0.0]);
        for _ in 0..120 {
            blend.update(profile.walk_speed_mps, 1.0 / 60.0);
        }
        assert!(blend.weights(&profile)[1] > 0.99);
        for _ in 0..120 {
            blend.update(
                profile.walk_speed_mps * profile.sprint_multiplier,
                1.0 / 60.0,
            );
        }
        assert!(blend.weights(&profile)[2] > 0.99);
        for _ in 0..120 {
            blend.update(0.0, 1.0 / 60.0);
        }
        assert!(blend.weights(&profile)[0] > 0.99);
        assert!(blend.gait_frequency(&profile) < 0.01);
    }

    #[test]
    fn turn_is_bounded_and_never_steals_a_moving_or_invalid_pose() {
        assert_eq!(
            turn_weight(0.0, 0.1, 0.1, true).to_bits(),
            0.5_f32.to_bits()
        );
        assert_eq!(
            turn_weight(0.0, std::f32::consts::PI, 0.1, true).to_bits(),
            1.0_f32.to_bits()
        );
        assert_eq!(
            turn_weight(0.2, 0.1, 0.1, true).to_bits(),
            0.0_f32.to_bits()
        );
        assert_eq!(
            turn_weight(0.0, 0.1, 0.1, false).to_bits(),
            0.0_f32.to_bits()
        );
        assert_eq!(
            turn_weight(0.0, f32::NAN, 0.1, true).to_bits(),
            0.0_f32.to_bits()
        );
        assert_eq!(
            turn_weight(0.0, 0.1, 0.0, true).to_bits(),
            0.0_f32.to_bits()
        );
    }

    #[test]
    fn locomotion_animation_missing_clips_keep_a_pose() {
        assert_weights(
            available_weights([0.2, 0.5, 0.3], [true, false, true]),
            [0.7, 0.0, 0.3],
        );
        assert_weights(
            available_weights([0.2, 0.5, 0.3], [false, false, true]),
            [0.0, 0.0, 1.0],
        );
        assert_weights(available_weights([1.0, 0.0, 0.0], [false; 3]), [0.0; 3]);
    }
}
