//! Distance limits for object inspection; unfocused map navigation stays at four metres.

const MAP_MINIMUM: f32 = 4.0;

/// A bounds-derived frame requests three times the enclosing radius.  Small
/// objects also need clearance for the actual camera's near clipping plane.
pub(super) fn inspection_distances(distance: f32, near: f32) -> (f32, Option<f32>) {
    if distance >= MAP_MINIMUM {
        return (distance, None);
    }
    let radius = distance / 3.0;
    let minimum = (radius + near * 1.1 + 0.005).max(0.08);
    (distance.max(minimum * 1.05), Some(minimum))
}

/// Oriented previews provide an exact eye rather than a bounding radius. Keep
/// that eye as the closest position instead of guessing a safe geometry radius.
pub(super) fn oriented_preview_minimum(distance: f32) -> Option<f32> {
    (distance < MAP_MINIMUM).then_some(distance)
}

#[derive(Default)]
pub(super) struct DistanceState {
    current: Option<f32>,
    before_preview: PreviousLimit,
}

#[derive(Default)]
enum PreviousLimit {
    #[default]
    Inactive,
    Active(Option<f32>),
}

impl DistanceState {
    pub(super) fn preview(&mut self, minimum: Option<f32>) {
        if matches!(self.before_preview, PreviousLimit::Inactive) {
            self.before_preview = PreviousLimit::Active(self.current);
        }
        self.current = minimum;
    }

    pub(super) fn focus(&mut self, minimum: Option<f32>) {
        self.before_preview = PreviousLimit::Inactive;
        self.current = minimum;
    }

    pub(super) fn leave_preview(&mut self) {
        if let PreviousLimit::Active(previous) = std::mem::take(&mut self.before_preview) {
            self.current = previous;
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn minimum(&self) -> f32 {
        self.current.unwrap_or(MAP_MINIMUM)
    }

    pub(super) fn clamp_pivot(
        &self,
        point: [f32; 2],
        minimum: [f32; 2],
        maximum: [f32; 2],
    ) -> [f32; 2] {
        if matches!(self.before_preview, PreviousLimit::Active(_)) {
            point
        } else {
            [
                point[0].clamp(minimum[0], maximum[0]),
                point[1].clamp(minimum[1], maximum[1]),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DistanceState, inspection_distances, oriented_preview_minimum};

    #[test]
    fn small_object_frame_and_zoom_clear_both_studio_near_planes() {
        let radius = 0.066;
        for near in [0.06, 0.25] {
            let (initial, minimum) = inspection_distances(radius * 3.0, near);
            let minimum = minimum.unwrap();
            assert!(minimum - radius > near);
            assert!(initial >= minimum);
            assert!(initial < 1.0);
            assert!(minimum < 4.0);
        }
    }

    #[test]
    fn ordinary_map_and_large_object_keep_existing_limit() {
        let mut state = DistanceState::default();
        assert_eq!(state.minimum().to_bits(), 4.0_f32.to_bits());
        let (initial, minimum) = inspection_distances(9.0, 0.25);
        assert_eq!((initial, minimum), (9.0, None));
        state.focus(minimum);
        assert_eq!(state.minimum().to_bits(), 4.0_f32.to_bits());
    }

    #[test]
    fn leaving_preview_restores_previous_focus_limit() {
        let mut state = DistanceState::default();
        state.focus(Some(0.4));
        state.preview(Some(0.12));
        state.preview(Some(0.2));
        assert_eq!(state.minimum().to_bits(), 0.2_f32.to_bits());
        state.leave_preview();
        assert_eq!(state.minimum().to_bits(), 0.4_f32.to_bits());
        state.leave_preview();
        assert_eq!(state.minimum().to_bits(), 0.4_f32.to_bits());
    }

    #[test]
    fn focus_and_reset_discard_preview_without_changing_map_default() {
        let mut state = DistanceState::default();
        state.preview(Some(0.12));
        state.focus(Some(0.3));
        state.leave_preview();
        assert_eq!(state.minimum().to_bits(), 0.3_f32.to_bits());
        state.reset();
        assert_eq!(state.minimum().to_bits(), 4.0_f32.to_bits());
    }

    #[test]
    fn preview_pivot_is_not_clamped_into_an_offset_map() {
        let mut state = DistanceState::default();
        let point = [0.0, 0.0];
        let minimum = [100.0, 200.0];
        let maximum = [200.0, 300.0];
        assert_eq!(
            state.clamp_pivot(point, minimum, maximum).map(f32::to_bits),
            minimum.map(f32::to_bits)
        );
        state.preview(Some(0.3));
        assert_eq!(
            state.clamp_pivot(point, minimum, maximum).map(f32::to_bits),
            point.map(f32::to_bits)
        );
        state.leave_preview();
        assert_eq!(
            state.clamp_pivot(point, minimum, maximum).map(f32::to_bits),
            minimum.map(f32::to_bits)
        );
    }

    #[test]
    fn oriented_preview_preserves_close_eye_without_a_four_metre_jump() {
        assert_eq!(oriented_preview_minimum(0.6), Some(0.6));
        assert_eq!(oriented_preview_minimum(4.0), None);
        assert_eq!(oriented_preview_minimum(0.2), Some(0.2));
    }
}
