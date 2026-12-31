//! Keep swimming, then wade until a dry footprint and real terrain support
//! agree. A changing flood front can invalidate the original destination.
use super::*;
use crate::BaseChannel;
use hydraulic::Model;

#[derive(Default)]
pub(super) struct Landing {
    #[cfg(detour)]
    pub(super) route: route::Trail,
    pub support: bool,
    pub waded: f32,
    pub stable: f32,
    pub dry: bool,
    pub blocked: bool,
    pub holding: bool,
    last: Option<Vec2>,
    stalled: f32,
    check_after: f32,
    attempts: u8,
}
pub(super) fn outside_base(base: &BaseChannel, p: Vec2, margin: f32) -> bool {
    base.0.windows(2).all(|s| {
        let axis = s[1] - s[0];
        let k = ((p - s[0]).dot(axis) / axis.length_squared().max(1e-6)).clamp(0., 1.);
        p.distance_squared(s[0] + k * axis) > (base.1 + margin).powi(2)
    })
}
pub(super) fn clear(m: &Model, base: &BaseChannel, p: Vec2, r: f32) -> bool {
    m.plain
        .as_ref()
        .is_some_and(|g| g.dry_patch(p.to_array(), r))
        && outside_base(base, p, r)
        && m.column(p.to_array())
            .is_some_and(|(floor, level, _)| level == floor)
}
pub(super) fn target(m: &Model, base: &BaseChannel, p: Vec2, avoid: Option<Vec2>) -> Option<Vec2> {
    let mut best = None;
    let mut score = f32::INFINITY;
    let (floor, level, _) = m.column(p.to_array())?;
    for k in 0..40 {
        let dir = Vec2::from_angle(std::f32::consts::TAU * k as f32 / 40.);
        if avoid.is_some_and(|v| dir.dot(v) > 0.88) {
            continue;
        }
        let mut last = floor;
        let mut steep = 0_f32;
        // Score straight approaches by length, worst uphill grade and
        // freeboard. Reserve room for the flood to advance during the walk.
        for n in 1..=128 {
            let d = n as f32 * 0.5;
            if d > score {
                break;
            }
            let q = p + dir * d;
            let Some((bed, surface, _)) = m.column(q.to_array()) else {
                break;
            };
            if n % 2 == 0 && !outside_base(base, q, 0.55) {
                break;
            }
            if surface - bed < 1.6 {
                steep = steep.max((bed - last) * 2.);
            }
            last = bed;
            if d < 1.5 || surface > bed || !clear(m, base, q, 2.4) {
                continue;
            }
            let cost =
                d + steep * 2. + (steep - 0.8).max(0.) * 22. + (level - bed).clamp(0., 1.) * 4.;
            if cost < score {
                score = cost;
                best = Some(q);
            }
            break;
        }
    }
    best
}
pub(super) fn update(w: &mut World, model: &Model) {
    let trip = w.resource::<walk::Trip>();
    let s = &trip.water.swimmer;
    if !trip.water.standing || s.paused || (!s.landed && s.goal.is_none()) {
        return;
    }
    let Some(t) = trip.actor.and_then(|e| w.get::<Transform>(e)) else {
        return;
    };
    let p = t.translation.xz();
    let base = w.resource::<BaseChannel>();
    let dry = clear(model, base, p, 1.) && trip.water.depth == 0.;
    let resting = dry && s.exit.support && !s.afloat;
    let dt = w.resource::<Time>().delta_secs();
    #[cfg(detour)]
    let mut trail = None;
    #[cfg(detour)]
    let waypoint = s.exit.route.waypoint();
    #[cfg(detour)]
    let lost = s.landed && !resting;
    #[cfg(detour)]
    let due = lost || (s.goal.is_some() && s.elapsed >= s.exit.check_after);
    #[cfg(detour)]
    let attempts = s.exit.attempts;
    let mut replace = false;
    let mut next = None;
    let stalled = s.exit.stalled > 1.3;
    #[cfg(detour)]
    if let Some(q) = s.goal.or_else(|| s.exit.route.destination())
        && due
        && (lost
            || stalled
            || !clear(model, base, q, 2.5)
            || waypoint.is_some_and(|v| route::obstructed(w, model, p, v)))
    {
        replace = true;
        if attempts < 6 {
            trail = route::plan(
                w,
                model,
                p,
                stalled.then_some((waypoint.unwrap_or(q) - p).normalize_or_zero()),
            );
            next = trail.as_ref().and_then(route::Trail::destination);
        }
    }
    #[cfg(not(detour))]
    if let Some(q) = s.goal
        && s.elapsed >= s.exit.check_after
        && (stalled || !clear(model, base, q, 1.35))
    {
        replace = true;
        if s.exit.attempts < 6 {
            next = target(
                model,
                base,
                p,
                stalled.then_some((q - p).normalize_or_zero()),
            );
        }
    }
    let s = &mut w.resource_mut::<walk::Trip>().water.swimmer;
    s.exit.dry = dry;
    #[cfg(detour)]
    if lost {
        println!(
            "N16 reprise · sec {dry} · appui {} · flottant {}",
            s.exit.support, s.afloat
        );
        s.landed = false;
        s.exit.holding = false;
    }
    if s.landed {
        if !resting {
            s.landed = false;
            s.exit.holding = false;
            s.exit.stable = 0.;
        }
        return;
    }
    #[cfg(detour)]
    if due {
        s.exit.check_after = s.elapsed + 0.45;
    }
    if replace {
        #[cfg(detour)]
        {
            s.exit.route = trail.unwrap_or_default();
            s.exit.stable = 0.;
        }
        s.exit.check_after = s.elapsed + 0.65;
        s.exit.attempts += 1;
        s.exit.stalled = 0.;
        s.goal = next;
        if next.is_none() {
            s.heading = Vec2::ZERO;
            s.exit.blocked = true;
            s.exit.holding = false;
            return;
        }
    }
    let near = s.goal.is_some_and(|q| q.distance(p) < 0.40);
    s.exit.holding = near && resting;
    if s.exit.holding {
        s.exit.stable += dt;
        if s.exit.stable >= 0.65 {
            s.landed = true;
            s.goal = None;
            s.heading = Vec2::ZERO;
        }
    } else {
        s.exit.stable = 0.;
        if s.exit.last.is_none_or(|v| v.distance(p) > 0.12) {
            s.exit.last = Some(p);
            s.exit.stalled = 0.;
        } else {
            s.exit.stalled += dt
        }
    }
}
