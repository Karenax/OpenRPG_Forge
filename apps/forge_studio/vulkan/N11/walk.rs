//! Run the actual Forge character driver before Rapier and inspect its contacts
//! after writeback. The editor keeps its own orbit camera, never a second camera.
use super::*;
use bevy_rapier3d::prelude::{
    Collider, KinematicCharacterController, KinematicCharacterControllerOutput, PhysicsSet,
    QueryFilter, ReadRapierContext,
};
use forge_engine::{
    ForgePlayerCharacter, PathSurfaceColliderIdentity, PlayerControlCommand,
    TerrainHeightfieldCollider,
    player_controller::{PlayerMotionState, character_controller},
};
use forge_project::{PlayerControllerProfile, PlayerControllerProfileDocument};
#[derive(Resource, Default)]
pub(in super::super) struct Trip {
    pub actor: Option<Entity>,
    #[cfg(current)]
    pub(super) half_height: f32,
    #[cfg(current)]
    pub(super) water: drift::Effect,
    deck: Option<Entity>,
    points: Vec<Vec2>,
    step: usize,
    pub(super) profile: Option<PlayerControllerProfile>,
    pub traveled: f32,
    pub length: f32,
    pub contacts: u32,
    pub origin: Vec2,
    pub round: bool,
    pub turned: bool,
    pub first_contacts: u32,
    pub first_distance: f32,
    turn_remaining: f32,
    pub grounded_start: bool,
    pub done: bool,
    pub failed: bool,
    pub grounded_end: bool,
    stall: f32,
    air: f32,
    pub max_air: f32,
    elapsed: f32,
    previous: Vec2,
    best: f32,
}
impl Trip {
    pub fn active(&self) -> bool {
        self.actor.is_some() && !self.done && !self.failed
    }
    pub fn status(&self) -> Value {
        json!({"round":self.round,"back":self.turned,"turning":self.turn_remaining>0.,"distance":self.traveled,"total":self.length,"done":self.done,"failed":self.failed,"on":self.actor.is_some(),"deck":self.contacts>0})
    }
}
#[derive(Component)]
struct Swing(f32);
pub(in super::super) fn install(app: &mut App) {
    #[cfg(current)]
    app.add_systems(
        FixedUpdate,
        drift::apply.after(drive).before(PhysicsSet::SyncBackend),
    );
    #[cfg(swim)]
    app.add_systems(FixedUpdate, swim::drive.after(drive).before(drift::apply))
        .add_systems(Update, swim::posture);
    #[cfg(studio24)]
    rig::install(app);
    #[cfg(detour)]
    app.add_systems(FixedUpdate, probe::observe.after(observe))
        .add_systems(Update, route::draw);
    app.init_resource::<Trip>()
        .add_systems(
            FixedUpdate,
            (
                drive.before(PhysicsSet::SyncBackend),
                observe.after(PhysicsSet::Writeback),
            ),
        )
        .add_systems(Update, stride);
}
fn coord(p: &PathPoint) -> Vec2 {
    Vec2::new(p.x_m, p.z_m)
}
/// Extend only the derived mesh, not the handles. Keep both approaches on the
/// same Rapier collider as the deck and enforce the path contract's 25% grade.
pub(super) fn approach(path: &AuthoredPath, plan: &TerrainGenerationPlan) -> Answer<AuthoredPath> {
    let mut out = path.clone();
    let profile = out.profile.as_mut().ok_or("Choisissez un pont.")?;
    let level = profile.elevations_m[0];
    for front in [true, false] {
        let n = path.points.len();
        let (a, b) = if front { (0, 1) } else { (n - 1, n - 2) };
        let start = coord(&path.points[a]);
        let forward = (start - coord(&path.points[b])).normalize();
        let mut end = None;
        for i in 3..=16 {
            let dx = i as f32 * 0.5;
            let p = start + forward * dx;
            if p.abs().max_element() + path.width_m * 0.5 > 256. {
                break;
            }
            let floor = plan.surface_height_at(p.x, p.y).map_err(err)?;
            // The projected deck receives +2 cm. Bury its leading edge below
            // the terrain to prevent entering the underside of a thin ramp.
            #[cfg(studio24)]
            let floor = floor - 0.085;
            if (floor - level).abs() <= 0.245 * dx {
                end = Some((p, floor));
                break;
            }
        }
        let Some((p, floor)) = end else {
            return Err(
                "Accès trop raide. Rapprochez le tablier du sol ou déplacez un appui.".into(),
            );
        };
        let index = if front { 0 } else { out.points.len() };
        out.points.insert(index, PathPoint { x_m: p.x, z_m: p.y });
        profile.elevations_m.insert(index, floor);
    }
    Ok(out)
}
pub(super) fn clear(w: &mut World) {
    let actor = w.resource::<Trip>().actor;
    if let Some(e) = actor {
        w.despawn(e);
    }
    *w.resource_mut::<Trip>() = default()
}
pub(super) fn start(
    w: &mut World,
    h: &ZoneAuthoringHead,
    id: EntityId,
    back: bool,
    round: bool,
) -> Answer<()> {
    let path = shapes::paths_for_render(h)
        .into_iter()
        .find(|p| p.id == id && p.profile.is_some())
        .ok_or("Choisissez un pont enregistré.")?;
    let deck = w
        .query::<(Entity, &PathSurfaceColliderIdentity)>()
        .iter(w)
        .find(|(_, i)| i.0 == id)
        .map(|p| p.0)
        .ok_or("Tablier absent.")?;
    if !forge_engine::profiled_path_collider_present(w, deck, id) {
        return Err("Collision du pont en préparation. Réessayez dans un instant.".into());
    }
    let plan = TerrainGenerationPlan::from_document(w.resource::<TerrainRuntimeState>().document())
        .map_err(err)?;
    let ready = approach(&path, &plan)?;
    let mut points = ready.points.iter().map(coord).collect::<Vec<_>>();
    if back {
        points.reverse()
    }
    let n = points.len();
    let start = points[0] + (points[0] - points[1]).normalize() * 1.45;
    let finish = points[n - 1] + (points[n - 1] - points[n - 2]).normalize() * 1.45;
    points.push(finish);
    let floor = plan.surface_height_at(start.x, start.y).map_err(err)?;
    plan.surface_height_at(finish.x, finish.y).map_err(err)?;
    let length =
        start.distance(points[0]) + points.windows(2).map(|s| s[0].distance(s[1])).sum::<f32>();
    place(w, start, floor)?;
    let mut trip = w.resource_mut::<Trip>();
    trip.deck = Some(deck);
    trip.points = points;
    trip.length = if round { 2. * length } else { length };
    trip.round = round;
    Ok(())
}
pub(super) fn place(w: &mut World, start: Vec2, floor: f32) -> Answer<()> {
    let profile = PlayerControllerProfileDocument::from_json(include_str!(
        "../../../../examples/visual_valley/player_controller.v1.json"
    ))
    .map_err(err)?
    .controller;
    let half = profile.capsule_half_segment_m + profile.capsule_radius_m;
    let position = Vec3::new(start.x, floor + half + 0.07, start.y);
    clear(w);
    let actor = w
        .spawn((
            ForgePlayerCharacter,
            Name::new("Marcheur"),
            Transform::from_translation(position),
            Visibility::Visible,
            Collider::capsule_y(profile.capsule_half_segment_m, profile.capsule_radius_m),
            character_controller(&profile),
            PlayerMotionState::default(),
        ))
        .id();
    #[cfg(swim)]
    let body = w
        .spawn((
            ChildOf(actor),
            swim::Torso,
            Transform::IDENTITY,
            Visibility::Visible,
        ))
        .id();
    #[cfg(not(swim))]
    let body = actor;
    traveler(w, body);
    *w.resource_mut::<Trip>() = Trip {
        actor: Some(actor),
        #[cfg(current)]
        half_height: half,
        profile: Some(profile),
        origin: start,
        previous: start,
        best: f32::INFINITY,
        ..default()
    };
    Ok(())
}
fn traveler(w: &mut World, actor: Entity) {
    #[cfg(studio24)]
    if rig::spawn(w, actor) {
        return;
    }
    let cube = w
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(1., 1., 1.));
    let sphere = w.resource_mut::<Assets<Mesh>>().add(Sphere::new(0.5));
    let colors = [
        (0.87, 0.22, 0.07),
        (0.14, 0.23, 0.27),
        (0.29, 0.14, 0.07),
        (0.98, 0.72, 0.42),
        (0.95, 0.66, 0.15),
        (0.19, 0.08, 0.04),
    ]
    .map(|(r, g, b)| {
        w.resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                perceptual_roughness: 0.87,
                ..default()
            })
    });
    let mut part = |parent: Entity, round: bool, index: usize, pos: Vec3, size: Vec3| {
        w.spawn((
            ChildOf(parent),
            Mesh3d(if round { sphere.clone() } else { cube.clone() }),
            MeshMaterial3d(colors[index].clone()),
            Transform::from_translation(pos).with_scale(size),
        ))
        .id()
    };
    part(actor, true, 0, Vec3::Y * 0.24, Vec3::new(0.54, 0.74, 0.36));
    part(
        actor,
        false,
        1,
        Vec3::Y * 0.025,
        Vec3::new(0.44, 0.24, 0.32),
    );
    part(actor, false, 2, Vec3::Y * 0.11, Vec3::new(0.48, 0.08, 0.36));
    part(
        actor,
        true,
        0,
        Vec3::new(0., 0.675, 0.03),
        Vec3::new(0.43, 0.48, 0.45),
    );
    part(
        actor,
        true,
        3,
        Vec3::new(0., 0.65, -0.125),
        Vec3::new(0.32, 0.32, 0.26),
    );
    part(actor, true, 4, Vec3::Y * 0.50, Vec3::new(0.5, 0.16, 0.45));
    part(
        actor,
        false,
        2,
        Vec3::new(0., 0.29, 0.225),
        Vec3::new(0.36, 0.46, 0.20),
    );
    part(
        actor,
        false,
        4,
        Vec3::new(0., 0.37, 0.33),
        Vec3::new(0.37, 0.05, 0.025),
    );
    for side in [-1., 1.] {
        let arm = w
            .spawn((
                ChildOf(actor),
                Swing(-side),
                Transform::from_xyz(0.286 * side, 0.43, 0.),
                Visibility::Visible,
            ))
            .id();
        let leg = w
            .spawn((
                ChildOf(actor),
                Swing(side),
                Transform::from_xyz(0.13 * side, -0.06, 0.),
                Visibility::Visible,
            ))
            .id();
        let mut limb = |parent: Entity, index: usize, pos: Vec3, size: Vec3| {
            w.spawn((
                ChildOf(parent),
                Mesh3d(cube.clone()),
                MeshMaterial3d(colors[index].clone()),
                Transform::from_translation(pos).with_scale(size),
            ));
        };
        limb(arm, 0, Vec3::Y * -0.215, Vec3::new(0.145, 0.47, 0.17));
        limb(arm, 3, Vec3::Y * -0.50, Vec3::new(0.13, 0.16, 0.14));
        limb(leg, 1, Vec3::Y * -0.28, Vec3::new(0.17, 0.57, 0.19));
        limb(leg, 5, Vec3::Y * -0.65, Vec3::new(0.18, 0.30, 0.22));
        limb(
            leg,
            5,
            Vec3::new(0., -0.77, -0.055),
            Vec3::new(0.20, 0.14, 0.33),
        );
    }
}
const TURN_TIME: f32 = 0.65;
fn stride(trip: Res<Trip>, mut limbs: Query<(&Swing, &mut Transform)>) {
    for (s, mut t) in &mut limbs {
        #[cfg(swim)]
        if trip.water.swimmer.afloat {
            let arm = t.translation.y > 0.;
            t.rotation = swim::stroke(&trip.water.swimmer, t.translation.x.signum(), arm);
            continue;
        }
        #[cfg(dry)]
        if trip.water.standing
            && !trip.water.swimmer.paused
            && trip.water.swimmer.heading != Vec2::ZERO
        {
            t.rotation = Quat::from_rotation_x(s.0 * (trip.traveled * 4.8).sin() * 0.49);
            continue;
        }
        t.rotation = Quat::from_rotation_x(
            if !trip.points.is_empty() && trip.active() && trip.turn_remaining <= 0. {
                s.0 * (trip.traveled * 4.8).sin() * 0.49
            } else {
                0.
            },
        )
    }
}
fn drive(
    time: Res<Time<Fixed>>,
    #[cfg(studio24)] rapier: ReadRapierContext,
    trip: Res<Trip>,
    mut actors: Query<(
        &mut Transform,
        &mut PlayerMotionState,
        &mut KinematicCharacterController,
    )>,
) {
    let (Some(actor), Some(profile)) = (trip.actor, &trip.profile) else {
        return;
    };
    let Ok((mut t, mut motion, mut ctrl)) = actors.get_mut(actor) else {
        return;
    };
    let dir = if !trip.points.is_empty()
        && trip.active()
        && trip.grounded_start
        && trip.turn_remaining <= 0.
    {
        (trip.points[trip.step] - t.translation.xz()).normalize_or_zero()
    } else {
        Vec2::ZERO
    };
    if trip.turn_remaining > 0. && trip.active() {
        t.rotate_y(std::f32::consts::PI * time.delta_secs().min(trip.turn_remaining) / TURN_TIME);
    } else if dir != Vec2::ZERO {
        t.rotation = Quat::from_rotation_y((-dir.x).atan2(-dir.y))
    }
    let desired = dir * 0.38;
    #[cfg(detour)]
    let desired = if dir != Vec2::ZERO && trip.deck.is_some() {
        // Steer against observed drift on the flooded crossing. When a seam
        // stops forward progress, take a short lateral step within the deck.
        // Leave drag, speed limits and collision response to the same driver.
        let correction = trip.water.drift / profile.walk_speed_mps;
        let sidestep = if (0.45..0.72).contains(&trip.stall) {
            dir.perp() * 0.24
        } else {
            Vec2::ZERO
        };
        (desired - correction + sidestep).clamp_length_max(1.)
    } else {
        desired
    };
    let input = PlayerControlCommand {
        move_axis: Vec2::new(desired.x, -desired.y),
        ..default()
    };
    motion.drive(
        &mut ctrl,
        profile,
        input,
        Quat::IDENTITY,
        time.delta_secs(),
        false,
    );
    #[cfg(studio24)]
    if let Some(deck) = trip.deck
        && let Ok(ctx) = rapier.single()
        && let Some(mut step) = ctrl.translation
    {
        // Probe the next footprint. A long downward snap across the junction
        // of a thin deck and a heightfield can catch the riverbed instead.
        // Supply a bounded slope request, never move the actor past Rapier.
        let next = t.translation + Vec3::new(step.x, 0., step.z);
        let hit = ctx.cast_ray(
            next,
            Vec3::NEG_Y,
            trip.half_height + profile.ground_snap_m,
            true,
            QueryFilter::default().exclude_collider(actor),
        );
        if let Some((surface, distance)) = hit
            && surface == deck
            && distance >= trip.half_height - profile.max_step_height_m
        {
            ctrl.snap_to_ground = None;
            ctrl.autostep = None;
            let rise = trip.half_height + 0.01 - distance;
            let limit = time.delta_secs() * profile.walk_speed_mps * 0.5;
            step.y = step.y.max(rise.min(limit));
            ctrl.translation = Some(step);
            motion.last_desired_translation = step;
        } else {
            // Restore terrain stepping at both abutments, even before the
            // capsule center reaches the start of the ramp.
            let land = character_controller(profile);
            ctrl.snap_to_ground = land.snap_to_ground;
            ctrl.autostep = land.autostep;
        }
        if trip.stall > 0.26 && motion.grounded && dir != Vec2::ZERO {
            let ahead = next + Vec3::new(dir.x, 0., dir.y) * profile.capsule_radius_m;
            if let Some((_, distance)) = ctx.cast_ray(
                ahead,
                Vec3::NEG_Y,
                trip.half_height + 0.01,
                true,
                QueryFilter::default().exclude_collider(actor),
            ) {
                let rise = trip.half_height + 0.01 - distance;
                if rise > 0. && rise <= profile.max_step_height_m {
                    step.y = step.y.max(rise.min(time.delta_secs() * 1.5));
                    ctrl.translation = Some(step);
                    motion.last_desired_translation = step;
                }
            }
        }
    }
}
fn observe(
    time: Res<Time<Fixed>>,
    rapier: ReadRapierContext,
    terrain: Query<(), With<TerrainHeightfieldCollider>>,
    mut trip: ResMut<Trip>,
    mut actors: Query<(
        &Transform,
        &mut PlayerMotionState,
        &KinematicCharacterControllerOutput,
    )>,
) {
    let Some(actor) = trip.actor else { return };
    let Ok((t, mut motion, out)) = actors.get_mut(actor) else {
        return;
    };
    motion.grounded = out.grounded;
    if out.grounded && motion.vertical_velocity_mps < 0. {
        motion.vertical_velocity_mps = 0.
    }
    if !trip.active() {
        return;
    }
    let dt = time.delta_secs();
    trip.elapsed += dt;
    let p = t.translation.xz();
    #[cfg(current)]
    if trip.water.standing && trip.grounded_start && trip.water.depth > 0.01 {
        let delta = p - trip.previous;
        let downstream = trip.water.velocity.normalize_or_zero();
        trip.water.along += delta.dot(downstream);
    }
    #[cfg(swim)]
    if trip.water.standing && trip.grounded_start {
        let feet = t.translation - Vec3::Y * trip.half_height;
        let delta = p - trip.previous;
        let dt_flow = trip.water.velocity * dt;
        let s = &mut trip.water.swimmer;
        if s.afloat && !s.paused && s.heading != Vec2::ZERO {
            s.propelled += (delta - dt_flow).dot(s.heading).max(0.);
        }
        #[cfg(dry)]
        if !s.paused && !s.afloat && s.goal.is_some() && out.grounded && s.seconds > 0. {
            s.exit.waded += delta.length();
        }
        s.resolve(feet, dt, out.grounded);
    }
    trip.traveled += trip.previous.distance(p);
    trip.previous = p;
    let foot = rapier
        .single()
        .ok()
        .and_then(|ctx| {
            ctx.cast_ray(
                t.translation,
                Vec3::NEG_Y,
                1.08,
                true,
                QueryFilter::default().exclude_collider(actor),
            )
        })
        .map(|hit| hit.0);
    let land = out.grounded && foot.is_some_and(|e| terrain.contains(e));
    #[cfg(dry)]
    if trip.water.standing {
        trip.water.swimmer.exit.support = land;
    }
    if !trip.grounded_start && land {
        trip.grounded_start = true
    }
    if trip.grounded_start {
        if out.grounded && foot == trip.deck {
            trip.contacts += 1
        }
        trip.air = if out.grounded { 0. } else { trip.air + dt };
        trip.max_air = trip.max_air.max(trip.air);
    }
    #[cfg(current)]
    if trip.water.standing {
        return;
    }
    if trip.turn_remaining > 0. {
        trip.turn_remaining = (trip.turn_remaining - dt).max(0.);
        if trip.air > 0.42 {
            trip.failed = true;
        }
        return;
    }
    let remaining = p.distance(trip.points[trip.step]);
    if remaining < trip.best - 0.008 {
        trip.stall = 0.;
        trip.best = remaining
    } else {
        trip.stall += dt
    }
    if remaining < 0.22 && trip.grounded_start {
        if trip.step + 1 < trip.points.len() {
            trip.step += 1;
            trip.best = f32::INFINITY;
        } else if land && trip.contacts > trip.first_contacts {
            if trip.round && !trip.turned {
                // Reverse only the guide. Keep the actor and all Rapier state.
                trip.first_contacts = trip.contacts;
                trip.first_distance = trip.traveled;
                trip.turned = true;
                trip.turn_remaining = TURN_TIME;
                trip.points.pop();
                trip.points.reverse();
                let origin = trip.origin;
                trip.points.push(origin);
                trip.step = 0;
                trip.best = f32::INFINITY;
                trip.stall = 0.;
            } else {
                trip.grounded_end = true;
                trip.done = true;
            }
        }
    }
    if trip.stall > 2. || trip.air > 0.42 {
        eprintln!(
            "N11 arrêt à {:?} segment {} · appui {:?} · contacts {} · temps {:.2}",
            t.translation, trip.step, foot, trip.contacts, trip.elapsed
        );
        #[cfg(studio24)]
        eprintln!(
            "guide {:?} appui {} air {} blocage {} écart {} dérive {:?} demande {:?} réel {:?}",
            trip.points[trip.step],
            out.grounded,
            trip.air,
            trip.stall,
            remaining,
            trip.water.drift,
            out.desired_translation,
            out.effective_translation
        );
        trip.failed = true;
    }
}
