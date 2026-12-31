//! A temporary staggered opening in the existing lake, for -Check only.
use super::*;
use bevy_rapier3d::prelude::Collider;
#[derive(Resource)]
pub(super) struct Fixture {
    pub announced: bool,
    start: Vec2,
    along: Vec2,
    walls: Vec<(Entity, Vec2, Vec2)>,
    margin: f32,
    peak: f32,
    radius: f32,
}
impl Fixture {
    fn local(&self, p: Vec2) -> Vec2 {
        let d = p - self.start;
        Vec2::new(d.dot(self.along), d.dot(self.along.perp()))
    }
    fn clearance(&self, p: Vec2) -> f32 {
        self.walls
            .iter()
            .map(|(_, at, h)| ((p - *at).abs() - *h).max(Vec2::ZERO).length() - self.radius)
            .fold(f32::INFINITY, f32::min)
    }
}
pub(super) fn install(w: &mut World, m: &hydraulic::Model) -> Answer<()> {
    let t = w.resource::<walk::Trip>();
    let start = w
        .get::<Transform>(t.actor.ok_or("Nageur absent.")?)
        .ok_or("Position absente.")?
        .translation
        .xz();
    let radius = t.profile.as_ref().ok_or("Profil absent.")?.capsule_radius_m;
    let level = t.water.swimmer.level;
    let end =
        exit::target(m, w.resource::<crate::BaseChannel>(), start, None).ok_or("Rive absente.")?;
    let along = (end - start).normalize();
    let rotation = Quat::from_rotation_y((-along.y).atan2(along.x));
    let mut walls = Vec::new();
    let material = w
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.48, 0.32, 0.19),
            perceptual_roughness: 0.88,
            ..default()
        });
    for (x, z, hx, hz) in [
        (-2.25, 0., 0.22, 2.2),
        (-0.4, -1.98, 1.63, 0.22),
        (-0.4, 1.98, 1.63, 0.22),
        (4.5, 0., 0.22, 5.6),
    ] {
        let p = start + along * x + along.perp() * z;
        let tf = Transform::from_xyz(p.x, level - 1.42, p.y).with_rotation(rotation);
        let mesh = w
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::new(hx * 2., 4., hz * 2.));
        let entity = w
            .spawn((
                tf,
                GlobalTransform::from(tf),
                Mesh3d(mesh),
                MeshMaterial3d(material.clone()),
                Collider::cuboid(hx, 2., hz),
            ))
            .id();
        walls.push((entity, Vec2::new(x, z), Vec2::new(hx, hz)));
    }
    w.insert_resource(Fixture {
        announced: false,
        start,
        along,
        walls,
        margin: f32::INFINITY,
        peak: 0.,
        radius,
    });
    Ok(())
}
pub(super) fn observe(f: Option<ResMut<Fixture>>, trip: Res<walk::Trip>, poses: Query<&Transform>) {
    let Some(mut f) = f else { return };
    let Some(t) = trip.actor.and_then(|e| poses.get(e).ok()) else {
        return;
    };
    let p = f.local(t.translation.xz());
    f.margin = f.margin.min(f.clearance(p));
    f.peak = f.peak.max(p.y.abs());
}
pub(super) fn verify(w: &World) -> Answer<()> {
    let f = w.resource::<Fixture>();
    let trip = w.resource::<walk::Trip>();
    let t = w
        .get::<Transform>(trip.actor.ok_or("Nageur absent.")?)
        .ok_or("Position absente.")?;
    let end = f.local(t.translation.xz());
    let direct = (0..=1024).any(|i| f.clearance(end * (i as f32 / 1024.)) < 0.);
    let trail = &trip.water.swimmer.exit.route;
    println!(
        "N16 direct bloqué {direct} · distance directe {:.2} m · détour latéral {:.2} m · marge capsule {:.3} m · dernier tracé {:.2} m · virages {}",
        end.length(),
        f.peak,
        f.margin,
        trail.length,
        trail.bends
    );
    if !direct
        || !f.margin.is_finite()
        || f.margin < -0.001
        || f.peak < 1.8
        || trip.traveled < end.length() + 0.25
    {
        return Err("Contournement non démontré.".into());
    }
    Ok(())
}
pub(super) fn remove(w: &mut World) {
    if let Some(f) = w.remove_resource::<Fixture>() {
        for (e, _, _) in f.walls {
            w.despawn(e);
        }
    }
}
