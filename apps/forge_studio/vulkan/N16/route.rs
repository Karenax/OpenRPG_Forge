//! Local, disposable graph of amphibious moves. Rapier remains authoritative.
use super::*;
use crate::BaseChannel;
use bevy_rapier3d::{
    prelude::{Collider, ColliderDisabled, Sensor},
    rapier::{
        math::Pose,
        parry::query::{ShapeCastOptions, cast_shapes},
    },
};
use forge_engine::TerrainHeightfieldCollider;
use hydraulic::Model;
use petgraph::{algo::astar, graph::DiGraph};

#[derive(Resource, Default)]
pub(super) struct Footprints(pub Vec<Transform>);
#[derive(Default)]
pub(super) struct Trail {
    points: Vec<Vec3>,
    index: usize,
    pub bends: usize,
    pub length: f32,
}
impl Trail {
    pub fn destination(&self) -> Option<Vec2> {
        self.points.last().map(|p| p.xz())
    }
    pub fn next(&mut self, feet: Vec2) -> Option<Vec2> {
        while self.index + 1 < self.points.len()
            && self.points[self.index].xz().distance(feet) < 0.42
        {
            self.index += 1;
        }
        self.waypoint()
    }
    pub fn waypoint(&self) -> Option<Vec2> {
        self.points.get(self.index).map(|p| p.xz())
    }
    pub fn report(&self) -> Value {
        let d = self.points[self.index..]
            .windows(2)
            .map(|w| w[0].xz().distance(w[1].xz()))
            .sum::<f32>();
        json!({"remaining":d.round() as u32,"bends":self.bends})
    }
}
pub(super) fn draw(mut gizmos: Gizmos, trip: Res<walk::Trip>) {
    let s = &trip.water.swimmer;
    if s.goal.is_none() {
        return;
    }
    let path = &s.exit.route;
    let color = Color::srgb(1., 0.88, 0.35);
    for p in &path.points[path.index..] {
        gizmos.circle(
            Isometry3d::new(*p, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            0.095,
            color,
        );
    }
    if let Some(q) = path.points.last() {
        gizmos.circle(
            Isometry3d::new(*q, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            0.39,
            color,
        );
    }
}

struct Solid {
    pose: Pose,
    shape: Collider,
    lo: Vec3,
    hi: Vec3,
}
struct Scene {
    solids: Vec<Solid>,
    body: Collider,
}
impl Scene {
    fn snapshot(w: &mut World, origin: Vec2, radius: f32) -> Self {
        let mut solids = Vec::new();
        let mut add = |pose, shape: &Collider| {
            let bb = shape.raw.compute_aabb(&pose);
            if origin.distance(origin.clamp(bb.mins.xz(), bb.maxs.xz())) <= radius + 1. {
                solids.push(Solid {
                    pose,
                    shape: shape.clone(),
                    lo: bb.mins,
                    hi: bb.maxs,
                });
            }
        };
        let actor = w.resource::<walk::Trip>().actor;
        for (e, t, c) in w
            .query_filtered::<(Entity, &GlobalTransform, &Collider), (
                Without<TerrainHeightfieldCollider>,
                Without<Sensor>,
                Without<ColliderDisabled>,
            )>()
            .iter(w)
        {
            if Some(e) != actor {
                add(Pose::from_parts(t.translation(), t.rotation()), c);
            }
        }
        if let Some(boxes) = w.get_resource::<Footprints>() {
            for t in &boxes.0 {
                let h = t.scale.abs() * 0.5;
                add(
                    Pose::from_parts(t.translation, t.rotation),
                    &Collider::cuboid(h.x, h.y, h.z),
                );
            }
        }
        Self {
            solids,
            body: Collider::capsule_y(0.27, 0.68),
        }
    }
    fn open(&self, a: Vec3, b: Vec3) -> bool {
        let pad = Vec3::new(0.68, 0.95, 0.68);
        let lo = a.min(b) - pad;
        let hi = a.max(b) + pad;
        self.solids.iter().all(|obj| {
            obj.hi.cmplt(lo).any()
                || obj.lo.cmpgt(hi).any()
                || cast_shapes(
                    &Pose::from_parts(a, Quat::IDENTITY),
                    b - a,
                    self.body.raw.as_ref(),
                    &obj.pose,
                    Vec3::ZERO,
                    obj.shape.raw.as_ref(),
                    ShapeCastOptions::with_max_time_of_impact(1.),
                )
                .is_ok_and(|v| v.is_none())
        })
    }
}
#[derive(Clone, Copy)]
struct Sample {
    at: Vec3,
    mark: Vec3,
    flow: Vec2,
    bank: bool,
}
fn sample(m: &Model, p: Vec2) -> Option<Sample> {
    let (bed, surface, flow) = m.column(p.to_array())?;
    Some(Sample {
        at: Vec3::new(p.x, (bed + 0.9).max(surface - 0.17), p.y),
        mark: Vec3::new(p.x, surface + 0.12, p.y),
        flow: Vec2::from_array(flow),
        bank: surface == bed,
    })
}
fn cost(a: Sample, b: Sample) -> Option<f32> {
    let delta = b.at.xz() - a.at.xz();
    let d = delta.length();
    let grade = (b.at.y - a.at.y) / d;
    let against = (-(a.flow + b.flow).dot(delta) * 0.5 / d).max(0.);
    ((-1.25..=1.).contains(&grade)).then_some(d * (1. + grade.max(0.).powi(2) * 3. + against))
}
pub(super) fn obstructed(w: &mut World, m: &Model, p: Vec2, q: Vec2) -> bool {
    let (Some(a), Some(b)) = (sample(m, p), sample(m, q)) else {
        return true;
    };
    {
        let mut scene = Scene::snapshot(w, p, p.distance(q));
        scene.body = Collider::capsule_y(0.5, 0.4);
        !scene.open(a.at, b.at)
    }
}

pub(super) fn plan(w: &mut World, m: &Model, p: Vec2, avoid: Option<Vec2>) -> Option<Trail> {
    let scene = Scene::snapshot(w, p, 64.);
    let waterline = m.column(p.to_array())?.1;
    let base = w.resource::<BaseChannel>();
    for radius in [24, 40, 64] {
        let mut graph = DiGraph::<(Sample, bool), f32>::new();
        let width = (radius * 2 + 1) as usize;
        let id = |x: i32, y: i32| (y + radius) as usize * width + (x + radius) as usize;
        let mut grid = vec![None; width * width];
        let mut nearest = f32::INFINITY;
        for y in -radius..=radius {
            for x in -radius..=radius {
                let delta = Vec2::new(x as f32, y as f32);
                if delta.length_squared() > (radius * radius) as f32 {
                    continue;
                }
                let q = p + delta;
                let Some(b) = sample(m, q) else { continue };
                if !exit::outside_base(base, q, 0.55) {
                    continue;
                }
                // Prefer rising ground above the flood. Flat banks remain reachable.
                let end = delta.length() >= 1.5 && b.bank && exit::clear(m, base, q, 4.0);
                if end {
                    nearest = nearest.min(delta.length());
                }
                let here = graph.add_node((b, end));
                grid[id(x, y)] = Some(here);
                for (dx, dy) in [(-1, 0), (-1, -1), (0, -1), (1, -1)] {
                    if (x + dx).abs() > radius || y + dy < -radius {
                        continue;
                    }
                    let Some(other) = grid[id(x + dx, y + dy)] else {
                        continue;
                    };
                    let a = graph[other].0;
                    if !scene.open(a.at, b.at) {
                        continue;
                    }
                    for (from, to, u, v) in [(other, here, a, b), (here, other, b, a)] {
                        if u.at.xz() == p
                            && avoid.is_some_and(|dir| dir.dot((v.at.xz() - p).normalize()) > 0.65)
                        {
                            continue;
                        }
                        if let Some(c) = cost(u, v) {
                            let low = if graph[to].1 {
                                (waterline + 0.25 - (v.at.y - 0.9)).clamp(0., 1.5) * 7.
                            } else {
                                0.
                            };
                            graph.add_edge(from, to, c + low);
                        }
                    }
                }
            }
        }
        let start = grid[id(0, 0)]?;
        if !nearest.is_finite() {
            continue;
        }
        // Lower bound to the nearest possible dry cell, even against a current.
        if let Some((_, path)) = astar(
            &graph,
            start,
            |i| graph[i].1,
            |e| *e.weight(),
            |i| (nearest - p.distance(graph[i].0.at.xz())).max(0.),
        ) {
            let marks: Vec<_> = path.iter().map(|&i| graph[i].0.mark).collect();
            let length = marks
                .windows(2)
                .map(|a| a[0].xz().distance(a[1].xz()))
                .sum();
            let bends = marks
                .windows(3)
                .filter(|a| (a[1] - a[0]).xz() != (a[2] - a[1]).xz())
                .count();
            println!(
                "N16 tracé depuis {p:?} · {length:.2} m · {bends} virages · arrivée {:?}",
                marks.last()
            );
            return Some(Trail {
                points: marks,
                index: 1,
                length,
                bends,
            });
        }
    }
    None
}
