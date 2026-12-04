//! Deterministic oracle for a scripted walk across a supported deck.
//!
//! The qualification probe feeds one observation per `KCC` tick: the player
//! position, whether the controller is grounded, and the upward dot product of
//! the `KCC` contact normal attributed to the target placement. The oracle owns
//! no Bevy `App`, reads no ECS state, and only evaluates the measured events.
//!
//! The plan defines a straight horizontal corridor from `start_m` to `end_m`.
//! `deck_start_m` and `deck_end_m` must be ordered along that corridor, stay
//! inside its width, and leave more than 0.5 m of route on each side. Support
//! is only counted on a grounded tick whose `KCC` contact is attributed to the
//! target placement, points upward (`dot(normal, Y) >= 0.7`), and whose
//! projection lies inside the deck segment.
//!
//! This module is intentionally pure: it performs no I/O, no logging, and no
//! Bevy schedule registration. A future probe can own the accumulator and call
//! [`WalkSupportAccumulator::observe`] after `KCC` resolution.
#![allow(
    clippy::cast_precision_loss,
    reason = "tick counters stay far below 2^24 and only feed a ratio"
)]
#![allow(
    clippy::struct_field_names,
    clippy::similar_names,
    reason = "Metre-suffixed paired metrics keep the qualification report explicit"
)]

use bevy::math::Vec3;
use forge_core::EntityId;
use std::{collections::BTreeSet, fmt};

/// Canonical schema identifier of the walk-support plan document.
pub const PLAN_SCHEMA: &str = "forge.module-game.walk-support-plan";
/// Reviewed schema version understood by this oracle.
pub const PLAN_VERSION: u32 = 2;
/// Smallest accepted corridor half width.
pub const MIN_CORRIDOR_HALF_WIDTH_M: f32 = 0.2;
/// Largest accepted corridor half width.
pub const MAX_CORRIDOR_HALF_WIDTH_M: f32 = 2.0;
/// Smallest accepted horizontal start-to-end route.
pub const MIN_ROUTE_LENGTH_M: f32 = 2.0;
/// Largest accepted horizontal start-to-end route.
pub const MAX_ROUTE_LENGTH_M: f32 = 50.0;
/// Minimum route length required between a route end and the deck.
pub const MIN_DECK_MARGIN_M: f32 = 0.5;
/// Minimum accepted deck segment length.
pub const MIN_DECK_LENGTH_M: f32 = 0.5;
/// Largest tolerated position change between two ticks.
pub const MAX_STEP_M: f32 = 0.30;
/// Largest tolerated backward route progression between two ticks.
pub const MAX_PROGRESSION_REGRESSION_M: f32 = 0.12;
/// Largest tolerated run of consecutive non-grounded ticks.
pub const MAX_UNGROUNDED_TICKS: u32 = 6;
/// Minimum grounded ratio over the whole traversal.
pub const MIN_GROUNDED_RATIO: f32 = 0.90;
/// Minimum number of target support ticks.
pub const MIN_SUPPORT_TICKS: u32 = 10;
/// Minimum upward component of an attributed contact normal.
pub const MIN_SUPPORT_UP_DOT: f32 = 0.7;
/// Maximum distance from a deck edge for the first or last support tick.
pub const SUPPORT_EDGE_MARGIN_M: f32 = 0.5;
/// Largest tolerated longitudinal gap between two successive target supports on the deck.
pub const MAX_DECK_SUPPORT_GAP_M: f32 = 0.40;
/// Largest tolerated run of deck ticks without a load-bearing target contact.
pub const MAX_DECK_UNSUPPORTED_STREAK_TICKS: u32 = 6;
/// Maximum horizontal distance from the far bank at the end of the walk.
pub const ARRIVAL_RADIUS_M: f32 = 0.25;

/// Versioned plan describing the corridor, the deck, and the target placement.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "qualification", derive(serde::Deserialize))]
#[cfg_attr(feature = "qualification", serde(deny_unknown_fields))]
pub struct WalkSupportPlan {
    /// Must equal [`PLAN_SCHEMA`].
    pub schema: String,
    /// Must equal [`PLAN_VERSION`].
    pub version: u32,
    /// Placement whose attributed `KCC` contacts count as support.
    pub target_placement_id: EntityId,
    /// World-space start of the walk.
    pub start_m: [f32; 3],
    /// World-space entry edge of the deck.
    pub deck_start_m: [f32; 3],
    /// World-space exit edge of the deck.
    pub deck_end_m: [f32; 3],
    /// World-space far bank of the walk.
    pub end_m: [f32; 3],
    /// Optional intermediate point for a bounded, no-teleport route to the start bank.
    #[cfg_attr(feature = "qualification", serde(default))]
    pub approach_waypoint_m: Option<[f32; 3]>,
    /// Half width of the walking corridor around the start-to-end axis.
    pub corridor_half_width_m: f32,
}

/// Actionable reason why a plan cannot be observed.
#[derive(Clone, Debug, PartialEq)]
pub enum WalkSupportPlanError {
    /// The document does not carry the reviewed schema identifier.
    Schema { found: String },
    /// The document version is not the reviewed one.
    Version { found: u32 },
    /// The JSON document could not be decoded.
    Json(String),
    /// A coordinate component is `NaN` or infinite.
    NonFinite {
        field: &'static str,
        axis: &'static str,
    },
    /// The corridor half width is outside its supported range.
    CorridorWidth { value: f32 },
    /// The horizontal start-to-end route is outside its supported range.
    RouteLength { value: f32 },
    /// The deck edges are not ordered along the route.
    DeckOrder { deck_start: f32, deck_end: f32 },
    /// The deck is too close to a route end.
    DeckMargin {
        side: &'static str,
        clearance_m: f32,
    },
    /// The deck segment is too short.
    DeckLength { value: f32 },
    /// A deck edge lies outside the walking corridor.
    DeckOutsideCorridor {
        point: &'static str,
        lateral_m: f32,
        limit_m: f32,
    },
}

impl fmt::Display for WalkSupportPlanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Schema { found } => write!(
                formatter,
                "walk-support plan schema must be `{PLAN_SCHEMA}`, found `{found}`"
            ),
            Self::Version { found } => write!(
                formatter,
                "walk-support plan version must be {PLAN_VERSION}, found {found}"
            ),
            Self::Json(message) => {
                write!(formatter, "walk-support plan JSON is invalid: {message}")
            }
            Self::NonFinite { field, axis } => write!(
                formatter,
                "walk-support plan field `{field}` has a non-finite {axis} component"
            ),
            Self::CorridorWidth { value } => write!(
                formatter,
                "corridor half width {value} m must be finite and within {MIN_CORRIDOR_HALF_WIDTH_M}..={MAX_CORRIDOR_HALF_WIDTH_M} m"
            ),
            Self::RouteLength { value } => write!(
                formatter,
                "horizontal start-to-end length {value} m must be within {MIN_ROUTE_LENGTH_M}..={MAX_ROUTE_LENGTH_M} m"
            ),
            Self::DeckOrder {
                deck_start,
                deck_end,
            } => write!(
                formatter,
                "deck edges must be ordered along the route, found {deck_start} m then {deck_end} m"
            ),
            Self::DeckMargin { side, clearance_m } => write!(
                formatter,
                "only {clearance_m} m remains between the route {side} and the deck; more than {MIN_DECK_MARGIN_M} m is required"
            ),
            Self::DeckLength { value } => write!(
                formatter,
                "deck segment {value} m must be at least {MIN_DECK_LENGTH_M} m"
            ),
            Self::DeckOutsideCorridor {
                point,
                lateral_m,
                limit_m,
            } => write!(
                formatter,
                "deck `{point}` is {lateral_m} m from the route axis, beyond the {limit_m} m corridor"
            ),
        }
    }
}

impl std::error::Error for WalkSupportPlanError {}

/// Horizontal projection of a world position on the walking corridor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteProjection {
    /// Signed distance along the start-to-end axis, in metres.
    pub along_m: f32,
    /// Perpendicular distance from that axis, in metres.
    pub lateral_m: f32,
}

/// Validated, derived route geometry shared by the accumulator.
#[derive(Clone, Debug)]
pub struct WalkSupportRoute {
    plan: WalkSupportPlan,
    origin: Vec3,
    direction: Vec3,
    end: Vec3,
    length_m: f32,
    deck_start_m: f32,
    deck_end_m: f32,
}

impl WalkSupportRoute {
    /// Validated plan that produced this geometry.
    #[must_use]
    pub fn plan(&self) -> &WalkSupportPlan {
        &self.plan
    }

    /// Placement whose attributed upward contacts count as support.
    #[must_use]
    pub fn target_placement_id(&self) -> EntityId {
        self.plan.target_placement_id
    }

    /// Horizontal start-to-end length in metres.
    #[must_use]
    pub fn route_length_m(&self) -> f32 {
        self.length_m
    }

    /// Route coordinate of the deck entry edge.
    #[must_use]
    pub fn deck_start_m(&self) -> f32 {
        self.deck_start_m
    }

    /// Route coordinate of the deck exit edge.
    #[must_use]
    pub fn deck_end_m(&self) -> f32 {
        self.deck_end_m
    }

    /// Half width of the walking corridor.
    #[must_use]
    pub fn corridor_half_width_m(&self) -> f32 {
        self.plan.corridor_half_width_m
    }

    /// Projects a world position onto the horizontal route axis.
    #[must_use]
    pub fn project(&self, position: Vec3) -> RouteProjection {
        project_along(self.origin, self.direction, position)
    }

    /// Whether a route coordinate lies on the deck segment.
    #[must_use]
    pub fn in_deck(&self, along_m: f32) -> bool {
        (self.deck_start_m..=self.deck_end_m).contains(&along_m)
    }

    /// Horizontal distance from the far bank, in metres.
    #[must_use]
    pub fn distance_to_bank_m(&self, position: Vec3) -> f32 {
        (horizontal(position) - self.end).length()
    }
}

impl WalkSupportPlan {
    /// Decodes a plan document from JSON.
    #[cfg(feature = "qualification")]
    pub fn from_json(value: &str) -> Result<WalkSupportRoute, WalkSupportPlanError> {
        let plan: Self = serde_json::from_str(value)
            .map_err(|error| WalkSupportPlanError::Json(error.to_string()))?;
        plan.validate()
    }

    /// Validates the plan and derives the route geometry used by the oracle.
    pub fn validate(&self) -> Result<WalkSupportRoute, WalkSupportPlanError> {
        if self.schema != PLAN_SCHEMA {
            return Err(WalkSupportPlanError::Schema {
                found: self.schema.clone(),
            });
        }
        if self.version != PLAN_VERSION {
            return Err(WalkSupportPlanError::Version {
                found: self.version,
            });
        }
        for (field, point) in [
            ("start_m", self.start_m),
            ("deck_start_m", self.deck_start_m),
            ("deck_end_m", self.deck_end_m),
            ("end_m", self.end_m),
        ] {
            for (axis, value) in [("x", point[0]), ("y", point[1]), ("z", point[2])] {
                if !value.is_finite() {
                    return Err(WalkSupportPlanError::NonFinite { field, axis });
                }
            }
        }
        if let Some(point) = self.approach_waypoint_m {
            for (axis, value) in [("x", point[0]), ("y", point[1]), ("z", point[2])] {
                if !value.is_finite() {
                    return Err(WalkSupportPlanError::NonFinite {
                        field: "approach_waypoint_m",
                        axis,
                    });
                }
            }
        }
        let width = self.corridor_half_width_m;
        if !width.is_finite()
            || !(MIN_CORRIDOR_HALF_WIDTH_M..=MAX_CORRIDOR_HALF_WIDTH_M).contains(&width)
        {
            return Err(WalkSupportPlanError::CorridorWidth { value: width });
        }

        let origin = horizontal(Vec3::from_array(self.start_m));
        let end = horizontal(Vec3::from_array(self.end_m));
        let axis = end - origin;
        let length_m = axis.length();
        if !(MIN_ROUTE_LENGTH_M..=MAX_ROUTE_LENGTH_M).contains(&length_m) {
            return Err(WalkSupportPlanError::RouteLength { value: length_m });
        }
        let direction = axis / length_m;

        let deck_start = project_along(origin, direction, Vec3::from_array(self.deck_start_m));
        let deck_end = project_along(origin, direction, Vec3::from_array(self.deck_end_m));

        if deck_start.along_m <= MIN_DECK_MARGIN_M {
            return Err(WalkSupportPlanError::DeckMargin {
                side: "start",
                clearance_m: deck_start.along_m,
            });
        }
        if deck_end.along_m >= length_m - MIN_DECK_MARGIN_M {
            return Err(WalkSupportPlanError::DeckMargin {
                side: "end",
                clearance_m: length_m - deck_end.along_m,
            });
        }
        if deck_end.along_m <= deck_start.along_m {
            return Err(WalkSupportPlanError::DeckOrder {
                deck_start: deck_start.along_m,
                deck_end: deck_end.along_m,
            });
        }
        let deck_length_m = deck_end.along_m - deck_start.along_m;
        if deck_length_m < MIN_DECK_LENGTH_M {
            return Err(WalkSupportPlanError::DeckLength {
                value: deck_length_m,
            });
        }
        for (point, projection) in [("start", deck_start), ("end", deck_end)] {
            if projection.lateral_m > width {
                return Err(WalkSupportPlanError::DeckOutsideCorridor {
                    point,
                    lateral_m: projection.lateral_m,
                    limit_m: width,
                });
            }
        }

        Ok(WalkSupportRoute {
            plan: self.clone(),
            origin,
            direction,
            end,
            length_m,
            deck_start_m: deck_start.along_m,
            deck_end_m: deck_end.along_m,
        })
    }
}

/// Owns the per-tick checks and the final summary of one traversal.
#[derive(Debug)]
pub struct WalkSupportAccumulator {
    route: WalkSupportRoute,
    ticks: u32,
    grounded_ticks: u32,
    support_ticks: u32,
    ungrounded_streak: u32,
    max_ungrounded_streak: u32,
    ungrounded_streak_start: Option<(Vec3, f32)>,
    max_ungrounded_streak_start: Option<(Vec3, f32)>,
    max_ungrounded_streak_end: Option<(Vec3, f32)>,
    previous: Option<(Vec3, f32)>,
    last_position: Option<Vec3>,
    max_step_m: f32,
    max_regression_m: f32,
    max_lateral_m: f32,
    first_support_m: Option<f32>,
    last_support_m: Option<f32>,
    previous_support_m: Option<f32>,
    max_deck_support_gap_m: Option<f32>,
    deck_unsupported_streak: u32,
    max_deck_unsupported_streak: u32,
    violations: BTreeSet<Violation>,
}

impl WalkSupportAccumulator {
    /// Starts an empty traversal over already validated geometry.
    #[must_use]
    pub fn new(route: WalkSupportRoute) -> Self {
        Self {
            route,
            ticks: 0,
            grounded_ticks: 0,
            support_ticks: 0,
            ungrounded_streak: 0,
            max_ungrounded_streak: 0,
            ungrounded_streak_start: None,
            max_ungrounded_streak_start: None,
            max_ungrounded_streak_end: None,
            previous: None,
            last_position: None,
            max_step_m: 0.0,
            max_regression_m: 0.0,
            max_lateral_m: 0.0,
            first_support_m: None,
            last_support_m: None,
            previous_support_m: None,
            max_deck_support_gap_m: None,
            deck_unsupported_streak: 0,
            max_deck_unsupported_streak: 0,
            violations: BTreeSet::new(),
        }
    }

    /// Validated route observed by this accumulator.
    #[must_use]
    pub fn route(&self) -> &WalkSupportRoute {
        &self.route
    }

    /// Records one `KCC` tick.
    ///
    /// `target_normal_up_dot` is `dot(normal, Vec3::Y)` for a contact attributed
    /// to the plan's target placement, or `None` when no upward contact can be
    /// attributed. Non-finite observations are recorded as violations instead of
    /// aborting the traversal.
    pub fn observe(&mut self, position: Vec3, grounded: bool, target_normal_up_dot: Option<f32>) {
        self.ticks = self.ticks.saturating_add(1);
        if !position.is_finite() {
            self.violations.insert(Violation::InvalidObservation);
            return;
        }

        let projection = self.route.project(position);
        if let Some((previous_position, previous_along)) = self.previous {
            let step_m = (position - previous_position).length();
            self.max_step_m = self.max_step_m.max(step_m);
            if step_m > MAX_STEP_M {
                self.violations.insert(Violation::PositionJump);
            }
            let regression_m = previous_along - projection.along_m;
            self.max_regression_m = self.max_regression_m.max(regression_m);
            if regression_m > MAX_PROGRESSION_REGRESSION_M {
                self.violations.insert(Violation::ProgressionRegression);
            }
        }

        self.max_lateral_m = self.max_lateral_m.max(projection.lateral_m);
        if projection.lateral_m > self.route.corridor_half_width_m() {
            self.violations.insert(Violation::CorridorExit);
        }

        if grounded {
            self.grounded_ticks = self.grounded_ticks.saturating_add(1);
            self.ungrounded_streak = 0;
            self.ungrounded_streak_start = None;
        } else {
            if self.ungrounded_streak == 0 {
                self.ungrounded_streak_start = Some((position, projection.along_m));
            }
            self.ungrounded_streak = self.ungrounded_streak.saturating_add(1);
            if self.ungrounded_streak > self.max_ungrounded_streak {
                self.max_ungrounded_streak = self.ungrounded_streak;
                self.max_ungrounded_streak_start = self.ungrounded_streak_start;
                self.max_ungrounded_streak_end = Some((position, projection.along_m));
            }
            if self.ungrounded_streak > MAX_UNGROUNDED_TICKS {
                self.violations.insert(Violation::UngroundedGap);
            }
        }

        let upward_dot = match target_normal_up_dot {
            None => None,
            Some(value) if value.is_finite() => Some(value),
            Some(_) => {
                self.violations.insert(Violation::InvalidContactNormal);
                None
            }
        };
        if grounded
            && upward_dot.is_some_and(|value| value >= MIN_SUPPORT_UP_DOT)
            && self.route.in_deck(projection.along_m)
        {
            self.support_ticks = self.support_ticks.saturating_add(1);
            self.first_support_m.get_or_insert(projection.along_m);
            self.last_support_m = Some(projection.along_m);
            if let Some(previous_support_m) = self.previous_support_m {
                let gap_m = projection.along_m - previous_support_m;
                self.max_deck_support_gap_m = Some(
                    self.max_deck_support_gap_m
                        .map_or(gap_m, |current| current.max(gap_m)),
                );
            }
            self.previous_support_m = Some(projection.along_m);
            self.deck_unsupported_streak = 0;
        } else if self.route.in_deck(projection.along_m) {
            self.deck_unsupported_streak = self.deck_unsupported_streak.saturating_add(1);
            self.max_deck_unsupported_streak = self
                .max_deck_unsupported_streak
                .max(self.deck_unsupported_streak);
        } else {
            self.deck_unsupported_streak = 0;
        }

        self.previous = Some((position, projection.along_m));
        self.last_position = Some(position);
    }

    /// Freezes the observed metrics and evaluates every acceptance criterion.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "The summary builds related qualification counters from the same observation set."
    )]
    pub fn summary(&self) -> WalkSupportSummary {
        let ground_ratio = if self.ticks == 0 {
            0.0
        } else {
            self.grounded_ticks as f32 / self.ticks as f32
        };
        let last_position = self
            .last_position
            .unwrap_or_else(|| Vec3::from_array(self.route.plan().start_m));
        let final_progression_m = self.route.project(last_position).along_m;
        let final_distance_to_bank_m = self.route.distance_to_bank_m(last_position);
        let arrived = self.last_position.is_some() && final_distance_to_bank_m <= ARRIVAL_RADIUS_M;
        let first_support_after_deck_start_m = self
            .first_support_m
            .map(|support_m| support_m - self.route.deck_start_m());
        let last_support_before_deck_end_m = self
            .last_support_m
            .map(|support_m| self.route.deck_end_m() - support_m);

        let mut failures: Vec<String> = self
            .violations
            .iter()
            .map(|violation| violation.message().to_owned())
            .collect();
        if self.ticks == 0 {
            failures.push("no tick was observed".to_owned());
        }
        if !arrived {
            failures.push(format!(
                "final position is {final_distance_to_bank_m:.3} m from the bank (max {ARRIVAL_RADIUS_M:.2} m)"
            ));
        }
        if self.support_ticks < MIN_SUPPORT_TICKS {
            failures.push(format!(
                "target support was counted on {} ticks (minimum {MIN_SUPPORT_TICKS})",
                self.support_ticks
            ));
        }
        if let Some(margin_m) = first_support_after_deck_start_m
            && margin_m > SUPPORT_EDGE_MARGIN_M
        {
            failures.push(format!(
                "first target support began {margin_m:.3} m after the deck start (max {SUPPORT_EDGE_MARGIN_M:.2} m)"
            ));
        }
        if let Some(margin_m) = last_support_before_deck_end_m
            && margin_m > SUPPORT_EDGE_MARGIN_M
        {
            failures.push(format!(
                "last target support ended {margin_m:.3} m before the deck end (max {SUPPORT_EDGE_MARGIN_M:.2} m)"
            ));
        }
        if let Some(gap_m) = self.max_deck_support_gap_m
            && gap_m > MAX_DECK_SUPPORT_GAP_M
        {
            failures.push(format!(
                "longest gap between successive target supports on the deck was {gap_m:.3} m (max {MAX_DECK_SUPPORT_GAP_M:.2} m)"
            ));
        }
        if self.max_deck_unsupported_streak > MAX_DECK_UNSUPPORTED_STREAK_TICKS {
            failures.push(format!(
                "{} consecutive ticks inside the deck had no load-bearing target contact (max {MAX_DECK_UNSUPPORTED_STREAK_TICKS})",
                self.max_deck_unsupported_streak
            ));
        }
        if self.ticks > 0 && ground_ratio < MIN_GROUNDED_RATIO {
            failures.push(format!(
                "grounded ratio {ground_ratio:.3} is below {MIN_GROUNDED_RATIO:.2}"
            ));
        }

        WalkSupportSummary {
            target_placement_id: self.route.target_placement_id(),
            ticks: self.ticks,
            support_ticks: self.support_ticks,
            grounded_ticks: self.grounded_ticks,
            ground_ratio,
            max_ungrounded_streak: self.max_ungrounded_streak,
            max_ungrounded_streak_start_position_m: self
                .max_ungrounded_streak_start
                .map(|(position, _)| position.to_array()),
            max_ungrounded_streak_start_progression_m: self
                .max_ungrounded_streak_start
                .map(|(_, progression)| progression),
            max_ungrounded_streak_end_position_m: self
                .max_ungrounded_streak_end
                .map(|(position, _)| position.to_array()),
            max_ungrounded_streak_end_progression_m: self
                .max_ungrounded_streak_end
                .map(|(_, progression)| progression),
            support_start_m: self.first_support_m,
            support_end_m: self.last_support_m,
            first_support_after_deck_start_m,
            last_support_before_deck_end_m,
            max_deck_support_gap_m: self.max_deck_support_gap_m,
            max_deck_unsupported_streak: self.max_deck_unsupported_streak,
            final_progression_m,
            route_length_m: self.route.route_length_m(),
            final_distance_to_bank_m,
            max_lateral_m: self.max_lateral_m,
            max_regression_m: self.max_regression_m,
            max_step_m: self.max_step_m,
            arrived,
            passed: failures.is_empty(),
            failures,
        }
    }
}

/// Serialisable outcome of one traversal, with every measured metric.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "qualification", derive(serde::Serialize))]
pub struct WalkSupportSummary {
    /// Placement whose attributed contacts were expected to support the walk.
    pub target_placement_id: EntityId,
    /// Number of observed `KCC` ticks.
    pub ticks: u32,
    /// Number of ticks counted as target support.
    pub support_ticks: u32,
    /// Number of grounded ticks.
    pub grounded_ticks: u32,
    /// Grounded ticks divided by observed ticks.
    pub ground_ratio: f32,
    /// Longest run of consecutive non-grounded ticks.
    pub max_ungrounded_streak: u32,
    /// World position where the longest non-grounded streak began.
    pub max_ungrounded_streak_start_position_m: Option<[f32; 3]>,
    /// Route coordinate where the longest non-grounded streak began.
    pub max_ungrounded_streak_start_progression_m: Option<f32>,
    /// World position of the final tick in the longest non-grounded streak.
    pub max_ungrounded_streak_end_position_m: Option<[f32; 3]>,
    /// Route coordinate of the final tick in the longest non-grounded streak.
    pub max_ungrounded_streak_end_progression_m: Option<f32>,
    /// First support route coordinate, in metres.
    pub support_start_m: Option<f32>,
    /// Last support route coordinate, in metres.
    pub support_end_m: Option<f32>,
    /// Gap between deck entry and the first support tick.
    pub first_support_after_deck_start_m: Option<f32>,
    /// Gap between the last support tick and deck exit.
    pub last_support_before_deck_end_m: Option<f32>,
    /// Largest longitudinal gap between two successive target supports on the deck.
    pub max_deck_support_gap_m: Option<f32>,
    /// Longest run of deck ticks without a load-bearing target contact.
    pub max_deck_unsupported_streak: u32,
    /// Route coordinate reached by the final tick.
    pub final_progression_m: f32,
    /// Full horizontal route length.
    pub route_length_m: f32,
    /// Horizontal distance between the final position and the far bank.
    pub final_distance_to_bank_m: f32,
    /// Largest lateral deviation from the corridor axis.
    pub max_lateral_m: f32,
    /// Largest backward progression between two ticks.
    pub max_regression_m: f32,
    /// Largest position change between two ticks.
    pub max_step_m: f32,
    /// Whether the final position reached the bank tolerance.
    pub arrived: bool,
    /// Actionable descriptions of every unmet criterion.
    pub failures: Vec<String>,
    /// `true` only when every criterion passed.
    pub passed: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Violation {
    InvalidObservation,
    InvalidContactNormal,
    PositionJump,
    ProgressionRegression,
    CorridorExit,
    UngroundedGap,
}

impl Violation {
    fn message(self) -> &'static str {
        match self {
            Self::InvalidObservation => "a tick observation was not finite",
            Self::InvalidContactNormal => {
                "an attributed contact normal produced a non-finite upward dot product"
            }
            Self::PositionJump => "a tick step exceeded the 0.30 m position-jump limit",
            Self::ProgressionRegression => {
                "route progress regressed by more than the 0.12 m tolerance"
            }
            Self::CorridorExit => "lateral offset left the plan corridor",
            Self::UngroundedGap => "more than 6 consecutive ticks were not grounded",
        }
    }
}

fn horizontal(value: Vec3) -> Vec3 {
    Vec3::new(value.x, 0.0, value.z)
}

fn project_along(origin: Vec3, direction: Vec3, position: Vec3) -> RouteProjection {
    let offset = horizontal(position) - origin;
    let along_m = offset.dot(direction);
    let lateral_m = (offset - direction * along_m).length();
    RouteProjection { along_m, lateral_m }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP_M: f32 = 0.2;

    fn plan(deck_start_m: f32, deck_end_m: f32) -> WalkSupportPlan {
        WalkSupportPlan {
            schema: PLAN_SCHEMA.to_owned(),
            version: PLAN_VERSION,
            target_placement_id: EntityId::deterministic("test/support-deck"),
            start_m: [0.0, 0.0, 0.0],
            deck_start_m: [deck_start_m, 0.0, 0.0],
            deck_end_m: [deck_end_m, 0.0, 0.0],
            end_m: [4.0, 0.0, 0.0],
            approach_waypoint_m: None,
            corridor_half_width_m: 1.0,
        }
    }

    fn route() -> WalkSupportRoute {
        plan(0.7, 3.3).validate().expect("valid test plan")
    }

    fn walk(
        route: &WalkSupportRoute,
        last_x: f32,
        grounded: impl Fn(f32) -> bool,
        upward_dot: impl Fn(f32) -> Option<f32>,
    ) -> WalkSupportSummary {
        walk_with_step(route, last_x, STEP_M, grounded, upward_dot)
    }

    fn walk_with_step(
        route: &WalkSupportRoute,
        last_x: f32,
        step_m: f32,
        grounded: impl Fn(f32) -> bool,
        upward_dot: impl Fn(f32) -> Option<f32>,
    ) -> WalkSupportSummary {
        let mut accumulator = WalkSupportAccumulator::new(route.clone());
        let mut x = 0.0_f32;
        while x <= last_x + 1.0e-4 {
            accumulator.observe(Vec3::new(x, 0.0, 0.0), grounded(x), upward_dot(x));
            x += step_m;
        }
        accumulator.summary()
    }

    fn deck_support(x: f32) -> Option<f32> {
        (0.7..=3.3).contains(&x).then_some(1.0)
    }

    #[test]
    fn nominal_walk_crossing_the_deck_passes() {
        let summary = walk(&route(), 4.0, |_| true, deck_support);
        assert!(summary.passed, "{:?}", summary.failures);
        assert!(summary.failures.is_empty());
        assert!(summary.arrived);
        assert_eq!(summary.ticks, 21);
        assert_eq!(summary.support_ticks, 13);
        assert_eq!(summary.grounded_ticks, 21);
        assert!(summary.max_lateral_m < 1.0e-4);
        assert_eq!(summary.max_ungrounded_streak, 0);
    }

    #[test]
    fn grounded_without_target_support_fails() {
        let summary = walk(&route(), 4.0, |_| true, |_| None);
        assert!(!summary.passed);
        assert!(summary.arrived);
        assert_eq!(summary.support_ticks, 0);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("minimum 10")),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn lateral_normal_alone_is_not_support() {
        let summary = walk(&route(), 4.0, |_| true, |_| Some(0.0));
        assert!(!summary.passed);
        assert_eq!(summary.support_ticks, 0);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("minimum 10")),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn reaching_the_far_bank_without_enough_support_fails() {
        let summary = walk(
            &route(),
            4.0,
            |_| true,
            |x| (0.8..=1.45).contains(&x).then_some(1.0),
        );
        assert!(!summary.passed);
        assert!(summary.arrived);
        assert_eq!(summary.support_ticks, 4);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("before the deck end")),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn support_without_route_completion_fails() {
        let summary = walk(&route(), 3.0, |_| true, deck_support);
        assert!(!summary.passed);
        assert!(!summary.arrived);
        assert_eq!(summary.support_ticks, 12);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("bank")),
            "{:?}",
            summary.failures
        );
        assert!(
            !summary
                .failures
                .iter()
                .any(|failure| failure.contains("minimum 10")),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn a_gap_of_seven_ungrounded_ticks_fails() {
        let route = route();
        let mut accumulator = WalkSupportAccumulator::new(route);
        let mut x = 0.0_f32;
        while x <= 4.0 + 1.0e-4 {
            accumulator.observe(Vec3::new(x, 0.0, 0.0), x < 1.1 || x > 2.5, deck_support(x));
            x += STEP_M;
        }
        let summary = accumulator.summary();
        assert!(!summary.passed);
        assert_eq!(summary.max_ungrounded_streak, 7);
        let streak_start = summary
            .max_ungrounded_streak_start_position_m
            .expect("longest streak start position");
        let streak_end = summary
            .max_ungrounded_streak_end_position_m
            .expect("longest streak end position");
        assert!((streak_start[0] - 1.2).abs() < 1.0e-4);
        assert!((streak_end[0] - 2.4).abs() < 1.0e-4);
        assert!((summary.max_ungrounded_streak_start_progression_m.unwrap() - 1.2).abs() < 1.0e-4);
        assert!((summary.max_ungrounded_streak_end_progression_m.unwrap() - 2.4).abs() < 1.0e-4);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("consecutive")),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn a_long_support_gap_in_the_middle_of_the_deck_fails_coverage() {
        let summary = walk(
            &route(),
            4.0,
            |_| true,
            |x| ((0.7..=2.15).contains(&x) || (2.65..=3.3).contains(&x)).then_some(1.0),
        );
        assert!(!summary.passed);
        assert!(summary.arrived);
        assert_eq!(summary.grounded_ticks, summary.ticks);
        assert_eq!(summary.support_ticks, MIN_SUPPORT_TICKS);
        assert!(summary.first_support_after_deck_start_m.unwrap() <= SUPPORT_EDGE_MARGIN_M);
        assert!(summary.last_support_before_deck_end_m.unwrap() <= SUPPORT_EDGE_MARGIN_M);
        assert_eq!(summary.max_deck_unsupported_streak, 3);
        assert!(summary.max_deck_support_gap_m.unwrap() > MAX_DECK_SUPPORT_GAP_M);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("longest gap between successive target supports")),
            "{:?}",
            summary.failures
        );
        assert!(
            !summary.failures.iter().any(|failure| {
                failure.contains("minimum 10")
                    || failure.contains("after the deck start")
                    || failure.contains("before the deck end")
                    || failure.contains("consecutive ticks inside the deck")
            }),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn a_single_missing_contact_on_the_deck_is_tolerated() {
        let summary = walk_with_step(
            &route(),
            4.0,
            0.1,
            |_| true,
            |x| ((0.7..=3.3).contains(&x) && !(1.95..=2.05).contains(&x)).then_some(1.0),
        );
        assert!(summary.passed, "{:?}", summary.failures);
        assert_eq!(summary.max_deck_unsupported_streak, 1);
        assert!(summary.max_deck_support_gap_m.unwrap() <= MAX_DECK_SUPPORT_GAP_M);
    }

    #[test]
    fn progression_regression_beyond_tolerance_fails() {
        let mut accumulator = WalkSupportAccumulator::new(route());
        let mut positions = Vec::new();
        let mut x = 0.0_f32;
        while x <= 1.6001 {
            positions.push(x);
            x += STEP_M;
        }
        positions.push(1.4);
        x = 1.6;
        while x <= 4.0001 {
            positions.push(x);
            x += STEP_M;
        }
        for x in positions {
            accumulator.observe(Vec3::new(x, 0.0, 0.0), true, Some(1.0));
        }
        let summary = accumulator.summary();
        assert!(summary.max_regression_m > 0.12);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("regressed")),
            "{:?}",
            summary.failures
        );
        assert!(!summary.passed);
    }

    #[test]
    fn leaving_the_corridor_fails() {
        let mut accumulator = WalkSupportAccumulator::new(route());
        let mut x = 0.0_f32;
        while x <= 4.0001 {
            accumulator.observe(Vec3::new(x, 0.0, 1.3), true, Some(1.0));
            x += STEP_M;
        }
        let summary = accumulator.summary();
        assert!(!summary.passed);
        assert!(summary.max_lateral_m > 1.0);
        assert!(
            summary
                .failures
                .iter()
                .any(|failure| failure.contains("lateral")),
            "{:?}",
            summary.failures
        );
    }

    #[test]
    fn rejects_non_finite_coordinates() {
        let mut broken = plan(0.7, 3.3);
        broken.deck_start_m[1] = f32::NAN;
        assert!(matches!(
            broken.validate(),
            Err(WalkSupportPlanError::NonFinite {
                field: "deck_start_m",
                axis: "y"
            })
        ));
    }

    #[test]
    fn rejects_a_misordered_deck() {
        assert!(matches!(
            plan(3.3, 0.7).validate(),
            Err(WalkSupportPlanError::DeckOrder { .. })
        ));
    }

    #[test]
    fn rejects_an_overlong_route() {
        let mut long = plan(0.7, 3.3);
        long.end_m = [60.0, 0.0, 0.0];
        assert!(matches!(
            long.validate(),
            Err(WalkSupportPlanError::RouteLength { .. })
        ));
    }

    #[test]
    fn rejects_a_route_that_is_too_short() {
        let mut short = plan(0.3, 0.9);
        short.end_m = [1.0, 0.0, 0.0];
        assert!(matches!(
            short.validate(),
            Err(WalkSupportPlanError::RouteLength { .. })
        ));
    }

    #[test]
    fn rejects_an_out_of_range_corridor_width() {
        let mut narrow = plan(0.7, 3.3);
        narrow.corridor_half_width_m = 0.19;
        assert!(matches!(
            narrow.validate(),
            Err(WalkSupportPlanError::CorridorWidth { .. })
        ));
        let mut wide = plan(0.7, 3.3);
        wide.corridor_half_width_m = 2.01;
        assert!(matches!(
            wide.validate(),
            Err(WalkSupportPlanError::CorridorWidth { .. })
        ));
    }

    #[test]
    fn rejects_a_deck_point_outside_the_corridor() {
        let mut outside = plan(0.7, 3.3);
        outside.deck_start_m = [0.7, 0.0, 1.5];
        assert!(matches!(
            outside.validate(),
            Err(WalkSupportPlanError::DeckOutsideCorridor { point: "start", .. })
        ));
    }

    #[test]
    fn rejects_a_deck_too_close_to_a_route_end() {
        let early = plan(0.5, 3.3);
        assert!(matches!(
            early.validate(),
            Err(WalkSupportPlanError::DeckMargin { side: "start", .. })
        ));
        let late = plan(0.7, 3.5);
        assert!(matches!(
            late.validate(),
            Err(WalkSupportPlanError::DeckMargin { side: "end", .. })
        ));
    }

    #[test]
    fn rejects_a_deck_segment_that_is_too_short() {
        let thin = plan(0.7, 1.1);
        assert!(matches!(
            thin.validate(),
            Err(WalkSupportPlanError::DeckLength { .. })
        ));
    }

    #[test]
    fn rejects_an_unknown_schema_or_version() {
        let mut bad_schema = plan(0.7, 3.3);
        bad_schema.schema = "forge.module-game.other-plan".to_owned();
        assert!(matches!(
            bad_schema.validate(),
            Err(WalkSupportPlanError::Schema { .. })
        ));
        let mut bad_version = plan(0.7, 3.3);
        bad_version.version = PLAN_VERSION + 1;
        assert!(matches!(
            bad_version.validate(),
            Err(WalkSupportPlanError::Version { found: 3 })
        ));
    }

    #[test]
    fn rejects_a_non_finite_approach_waypoint() {
        let mut invalid = plan(0.7, 3.3);
        invalid.approach_waypoint_m = Some([1.0, 0.0, f32::NAN]);
        assert!(matches!(
            invalid.validate(),
            Err(WalkSupportPlanError::NonFinite {
                field: "approach_waypoint_m",
                axis: "z"
            })
        ));
    }

    #[cfg(feature = "qualification")]
    #[test]
    fn plan_json_is_validated_and_the_summary_serialises() {
        let document = serde_json::json!({
            "schema": PLAN_SCHEMA,
            "version": PLAN_VERSION,
            "target_placement_id": EntityId::deterministic("test/support-deck"),
            "start_m": [0.0, 0.0, 0.0],
            "deck_start_m": [0.7, 0.0, 0.0],
            "deck_end_m": [3.3, 0.0, 0.0],
            "end_m": [4.0, 0.0, 0.0],
            "approach_waypoint_m": [2.0, 0.0, -1.0],
            "corridor_half_width_m": 1.0,
        });
        let route =
            WalkSupportPlan::from_json(&document.to_string()).expect("plan JSON must validate");
        assert_eq!(route.plan().approach_waypoint_m, Some([2.0, 0.0, -1.0]));
        let summary = walk(&route, 4.0, |_| true, deck_support);
        let encoded = serde_json::to_value(&summary).expect("summary must serialise");
        assert_eq!(encoded["passed"], serde_json::Value::Bool(true));
        assert_eq!(encoded["ticks"], serde_json::json!(21));
        assert_eq!(encoded["support_ticks"], serde_json::json!(13));
        assert!(encoded["max_ungrounded_streak_start_position_m"].is_null());
        assert!(encoded["max_ungrounded_streak_end_position_m"].is_null());

        let mut wrong = document;
        wrong["version"] = serde_json::json!(PLAN_VERSION + 1);
        assert!(matches!(
            WalkSupportPlan::from_json(&wrong.to_string()),
            Err(WalkSupportPlanError::Version { found: 3 })
        ));
    }
}
