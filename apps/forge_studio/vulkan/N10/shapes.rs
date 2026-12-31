//! Author controls survive all rebuilds. Rounding only affects the derived corridor.
use super::*;

fn rounded(points: &[[f32; 2]], floor: f32) -> Vec<[f32; 2]> {
    let mut p = points.to_vec();
    if p.len() < 3 {
        return p;
    }
    for _ in 0..2 {
        let mut next = vec![p[0]];
        for tri in p.windows(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec2::from(tri[i]));
            let l = b.lerp(a, 0.28);
            let r = b.lerp(c, 0.28);
            if l.distance(r) >= floor
                && l.distance(Vec2::from(next[next.len() - 1])) >= floor
                && r.distance(c) >= floor
            {
                next.extend([l.to_array(), r.to_array()])
            } else {
                next.push(tri[1])
            }
        }
        next.push(p[p.len() - 1]);
        if next.len() > 128 || next.windows(2).any(|s| distance(s) < floor) {
            break;
        }
        p = next;
    }
    p
}
pub(super) fn outline(d: &Draft) -> Vec<[f32; 2]> {
    match d.kind {
        Kind::Bridge => rounded(&d.points, 0.03),
        Kind::River => rounded(&d.controls().unwrap_or_else(|_| d.points.clone()), 0.501),
        Kind::Lake if d.form.free && d.points.len() > 2 => {
            let mut p = d.points.clone();
            p.push(p[0]);
            p
        }
        _ => d.points.clone(),
    }
}
pub(super) fn paths_for_render(h: &ZoneAuthoringHead) -> Vec<AuthoredPath> {
    let mut paths = paths(h).to_vec();
    for p in &mut paths {
        if let Some(profile) = &mut p.profile {
            let points = p.points.iter().map(|p| [p.x_m, p.z_m]).collect::<Vec<_>>();
            p.points = rounded(&points, 0.03)
                .into_iter()
                .map(|[x_m, z_m]| PathPoint { x_m, z_m })
                .collect();
            profile
                .elevations_m
                .resize(p.points.len(), profile.elevations_m[0]);
        }
    }
    paths
}

fn center(p: &RiverControlPoint) -> Vec2 {
    Vec2::new(p.center_m.x, p.center_m.z)
}
fn axis(r: &AuthoredRiver) -> Vec<[f32; 2]> {
    let points = r
        .water
        .river
        .control_points
        .iter()
        .map(|p| center(p).to_array())
        .collect::<Vec<_>>();
    if water_kind(r) == Kind::River {
        rounded(&points, 0.501)
    } else {
        points
    }
}
/// Project onto the receiving axis or the actual shoreline, not just its closest control.
fn outlet(r: &AuthoredRiver, end: Vec2) -> Answer<(Vec2, f32)> {
    let points = axis(r);
    let controls = &r.water.river.control_points;
    let top = controls[0].center_m.y;
    let drop = top - controls[controls.len() - 1].center_m.y;
    let total = distance(&points);
    let mut run = 0.;
    let mut best = None;
    for s in points.windows(2) {
        let a = Vec2::from(s[0]);
        let v = Vec2::from(s[1]) - a;
        let t = ((end - a).dot(v) / v.length_squared()).clamp(0., 1.);
        let at = a + v * t;
        let y = top - drop * ((run + v.length() * t) / total).clamp(0., 1.);
        if best.is_none_or(|(q, _): (Vec2, f32)| q.distance_squared(end) > at.distance_squared(end))
        {
            best = Some((at, y))
        }
        run += v.length()
    }
    best.ok_or_else(|| "Ce tracé ne peut pas recevoir la rivière.".into())
}
pub(super) fn join(h: &ZoneAuthoringHead, d: &mut Draft) -> Answer<()> {
    let Some(id) = d.form.outlet else {
        return Ok(());
    };
    if d.kind != Kind::River || d.id == Some(id) {
        return Err("Choisissez une autre destination.".into());
    }
    if d.points.len() < 2 {
        return Ok(());
    }
    let target = waters(h)
        .iter()
        .find(|r| r.id == id)
        .ok_or("Destination absente.")?;
    let end = d.points.last_mut().ok_or("Placez l’arrivée.")?;
    let (at, y) = outlet(target, Vec2::from(*end))?;
    *end = at.to_array();
    let level = d.form.level.unwrap_or(y + d.form.drop);
    if level < y {
        return Err(format!(
            "Le départ doit être à {y:.2} m ou plus. Videz le champ pour l’ajuster."
        ));
    }
    d.form.level = Some(level);
    d.form.drop = level - y;
    Ok(())
}
pub(super) fn receiver(h: &ZoneAuthoringHead, r: &AuthoredRiver) -> Option<EntityId> {
    if water_kind(r) != Kind::River {
        return None;
    }
    let last = r.water.river.control_points.last()?;
    waters(h)
        .iter()
        .find(|other| {
            other.id != r.id
                && outlet(other, center(last)).is_ok_and(|(q, y)| {
                    q.distance(center(last)) < 0.015 && (y - last.center_m.y).abs() < 0.015
                })
        })
        .map(|r| r.id)
}
pub(super) fn network(h: &ZoneAuthoringHead) -> Vec<AuthoredRiver> {
    let mut streams = waters(h).to_vec();
    for r in &mut streams {
        if water_kind(r) == Kind::Lake {
            if basin::closed(r) {
                // The perimeter is a shallow shelf. Basin::prepare cuts the interior.
                for c in &mut r.water.river.control_points {
                    c.bed_depth_m = c.bed_depth_m.min(0.18);
                }
                if let WaterRefractionProfile::ScreenSpace { max_depth_m, .. } =
                    &mut r.water.optics.refraction
                {
                    *max_depth_m = (*max_depth_m).min(0.18);
                }
                r.water.banks.blend_width_m = 0.65;
            }
            continue;
        }
        let mut p = axis(r);
        let controls = &r.water.river.control_points;
        let source = controls[0];
        let last = controls[controls.len() - 1];
        let joined = receiver(h, r).is_some();
        // Add short transition sections even for a long two-click stroke.
        for reverse in [false, true] {
            if reverse {
                p.reverse()
            }
            let a = Vec2::from(p[0]);
            let b = Vec2::from(p[1]);
            let len = a.distance(b);
            let reach = (source.surface_width_m * 0.72)
                .clamp(1.2, 6.)
                .min(len * 0.6);
            if len >= 2.6 && p.len() <= 126 {
                p.insert(1, a.lerp(b, reach / len).to_array());
                p.insert(1, a.lerp(b, reach * 0.48 / len).to_array())
            }
            if reverse {
                p.reverse()
            }
        }
        let total = distance(&p);
        let blend = (source.surface_width_m * 0.72)
            .clamp(1.2, 6.)
            .min(total * 0.45);
        let mut run = 0.;
        let mut line = vec![];
        for (i, &[x, z]) in p.iter().enumerate() {
            if i > 0 {
                run += distance(&p[i - 1..=i])
            }
            let head = (run / blend).clamp(0., 1.);
            let tail = ((total - run) / blend).clamp(0., 1.);
            let cap = |t: f32| (1. - (1. - t).powi(2)).sqrt().max(0.10);
            let flare = if joined {
                1. + 0.34 * (1. - tail).powi(2)
            } else {
                cap(tail)
            };
            let y = source.center_m.y
                - (source.center_m.y - last.center_m.y) * (run / total).clamp(0., 1.);
            line.push(RiverControlPoint {
                center_m: Point::new(x, y, z),
                surface_width_m: (source.surface_width_m * cap(head) * flare).min(64.),
                bed_depth_m: source.bed_depth_m,
            });
        }
        r.water.river.control_points = line;
    }
    streams
}

fn bar(a: Vec3, b: Vec3, width: f32, height: f32) -> Transform {
    let dir = b - a;
    if dir.x == 0. && dir.z == 0. {
        return Transform::from_translation(a.midpoint(b)).with_scale(Vec3::new(
            width,
            dir.length(),
            height,
        ));
    }
    Transform {
        translation: a.midpoint(b),
        rotation: Quat::from_rotation_y(dir.x.atan2(dir.z)),
        scale: Vec3::new(width, height, dir.length() + 0.035),
    }
}
pub(super) fn frame(
    path: &AuthoredPath,
    y: f32,
    plan: &TerrainGenerationPlan,
    out: &mut Vec<Transform>,
) -> Answer<()> {
    let points = path
        .points
        .iter()
        .map(|p| Vec3::new(p.x_m, y, p.z_m))
        .collect::<Vec<_>>();
    let mut stations = vec![];
    let mut run = 0.;
    for s in points.windows(2) {
        let len = s[0].distance(s[1]);
        let n = (len / 2.0).ceil() as usize;
        for i in 0..n {
            let t = i as f32 / n as f32;
            stations.push((s[0].lerp(s[1], t), run + t * len));
        }
        run += len;
    }
    stations.push((*points.last().ok_or("Placez les deux rives.")?, run));
    for pair in stations.windows(2) {
        let v = Vec3::Y * 0.155;
        out.push(bar(pair[0].0 - v, pair[1].0 - v, path.width_m - 0.05, 0.30));
    }
    for side in [-1., 1.] {
        let mut prev = None;
        let mut post = -3.;
        let mut support = -8.;
        for (i, &(p, s)) in stations.iter().enumerate() {
            let last = i + 1 == stations.len();
            let a = (p - stations[i.saturating_sub(1)].0).normalize_or_zero();
            let b = (stations[(i + 1).min(stations.len() - 1)].0 - p).normalize_or_zero();
            let normal = Vec3::Y.cross((a + b).normalize_or_zero());
            let edge = p + side * normal * (path.width_m / 2. - 0.10)
                / ((1. + a.dot(b)) * 0.5)
                    .sqrt()
                    .max(if i == 0 || last { 1. } else { 0.25 });
            if let Some(start) = prev {
                for (lift, width) in [(0.91, 0.14), (0.43, 0.09)] {
                    let v = Vec3::Y * lift;
                    out.push(bar(start + v, edge + v, width, width));
                }
            }
            if last || s - post >= 1.55 && run - s > 0.65 {
                out.push(bar(edge, edge + Vec3::Y * 1.04, 0.18, 0.18));
                post = s;
                if last || s - support >= 5.2 && run - s > 2. {
                    let floor = plan.surface_height_at(edge.x, edge.z).map_err(err)?;
                    out.push(bar(
                        edge,
                        Vec3::new(edge.x, floor.min(y) - 0.25, edge.z),
                        0.34,
                        0.34,
                    ));
                    support = s;
                }
            }
            prev = Some(edge);
        }
    }
    Ok(())
}

pub(super) fn corridors(
    h: &ZoneAuthoringHead,
    mut plants: forge_project::VegetationDocument,
) -> (
    forge_project::VegetationDocument,
    Vec<AuthoredPath>,
    Vec<AuthoredRiver>,
) {
    basin::clear_interior(&mut plants, waters(h));
    (plants, paths_for_render(h), network(h))
}
