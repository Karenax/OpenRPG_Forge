//! Surface swimming uses Forge's amphibious state and the same Rapier sweep
//! as walking. Keep a vertical collision envelope, rotate the visual rig only.
use super::*;
use bevy_rapier3d::prelude::KinematicCharacterController;
use forge_engine::amphibious_locomotion::{Input, Mode, MotionProfile, State};
use forge_engine::player_controller::{PlayerMotionState, character_controller};

#[derive(Default)]
pub(super) struct WaterMotion {
    #[cfg(dry)]
    pub(super) exit: exit::Landing,
    state: Option<State>,
    pub paused: bool,
    pub bed: f32,
    pub level: f32,
    pub afloat: bool,
    pub heading: Vec2,
    pub goal: Option<Vec2>,
    pub seconds: f32,
    pub strokes: f32,
    pub propelled: f32,
    pub rise: f32,
    pub settled: f32,
    pub landed: bool,
    choice: String,
    pub elapsed: f32,
    pub gap: f32,
    start_y: f32,
}
impl WaterMotion {
    pub fn report(&self) -> Value {
        let info = json!({"command":if self.heading==Vec2::ZERO{"float"}else{self.choice.as_str()},"afloat":self.afloat,"moving":self.heading!=Vec2::ZERO,"shore":self.goal.is_some(),"landed":self.landed,"depth":(self.level-self.bed).max(0.),"swum":self.propelled});
        #[cfg(dry)]
        let info = {
            let mut info = info;
            info["blocked"] = json!(self.exit.blocked);
            info["dry"] = json!(self.exit.dry);
            #[cfg(detour)]
            {
                info["route"] = self.exit.route.report();
            }
            info
        };
        info
    }
    pub fn resolve(&mut self, feet: Vec3, dt: f32, grounded: bool) {
        if self.paused {
            return;
        }
        let Some(s) = &mut self.state else { return };
        let ground = if grounded { feet.y } else { self.bed };
        s.resolve(feet, ground);
        // Keep Rapier authoritative. Approach the surface using the engine's
        // float response rather than snapping to its mode-change anchor.
        s.position = feet;
        self.elapsed += dt;
        self.afloat = s.mode == Mode::Swim;
        if self.afloat {
            self.seconds += dt;
            self.rise = self.rise.max(feet.y - self.start_y);
            self.gap = self.level - feet.y;
            if (self.gap - 1.07).abs() < 0.09 && !grounded {
                self.settled += dt;
            }
            if self.heading != Vec2::ZERO {
                self.strokes += dt
            }
        }
        #[cfg(not(dry))]
        if !self.afloat && grounded && self.seconds > 0. && self.goal.is_some() {
            self.goal = None;
            self.heading = Vec2::ZERO;
            self.landed = true;
            s.velocity = Vec3::ZERO;
        }
    }
}
pub(super) fn start(w: &mut World) -> Answer<()> {
    let t = w.resource::<walk::Trip>();
    let pos = t
        .actor
        .and_then(|e| w.get::<Transform>(e))
        .ok_or("Placez le personnage dans l’eau.")?
        .translation
        - Vec3::Y * t.half_height;
    let mut state = State::new(pos);
    let params = MotionProfile {
        swim_entry_depth_m: 1.18,
        stand_depth_m: 1.10,
        swim_eye_height_m: 1.17,
        water_average_seconds: 0.16,
        swim_speed_mps: 1.65,
        ..default()
    };
    state.set_profile(params.validate().map_err(|_| "Profil de nage incorrect.")?);
    let mut t = w.resource_mut::<walk::Trip>();
    t.water.swimmer.state = Some(state);
    t.water.swimmer.start_y = pos.y;
    Ok(())
}
pub(super) fn command(w: &mut World, m: &hydraulic::Model, action: &str) -> Answer<()> {
    let trip = w.resource::<walk::Trip>();
    let p = trip
        .actor
        .and_then(|e| w.get::<Transform>(e))
        .ok_or("Placez le personnage dans l’eau.")?
        .translation
        .xz();
    if !trip.water.standing {
        return Err("Terminez d’abord la traversée.".into());
    }
    let mut goal = None;
    #[cfg(detour)]
    let mut trail = route::Trail::default();
    let heading = match action {
        "float" => Vec2::ZERO,
        "shore" => {
            #[cfg(detour)]
            {
                trail = route::plan(w, m, p, None).ok_or(
                    "Aucune sortie accessible. Réduisez le débit ou choisissez un autre cap.",
                )?;
                goal = trail.destination();
            }
            #[cfg(all(dry, not(detour)))]
            {
                goal = exit::target(m, w.resource::<crate::BaseChannel>(), p, None);
            }
            // Pick the shortest radial route to shallow terrain. Obstacles
            // still participate in every Rapier sweep.
            #[cfg(not(dry))]
            'ray: for n in 2..=128 {
                for k in 0..24 {
                    let q = p + Vec2::from_angle(std::f32::consts::TAU * k as f32 / 24.)
                        * n as f32
                        * 0.5;
                    if let Some((floor, level, _)) = m.column(q.to_array())
                        && level - floor < 0.65
                    {
                        goal = Some(q);
                        break 'ray;
                    }
                }
            }
            (goal.ok_or("Aucune rive proche. Choisissez un cap.")? - p).normalize_or_zero()
        }
        "north" => Vec2::NEG_Y,
        "south" => Vec2::Y,
        "east" => Vec2::X,
        "west" => Vec2::NEG_X,
        _ => return Err("Choisissez un cap de nage.".into()),
    };
    let s = &mut w.resource_mut::<walk::Trip>().water.swimmer;
    #[cfg(dry)]
    {
        s.exit = default();
        #[cfg(detour)]
        {
            s.exit.route = trail;
        }
    }
    s.choice = action.to_owned();
    s.heading = heading;
    s.goal = goal;
    s.landed = false;
    Ok(())
}
pub(super) fn drive(
    time: Res<Time<Fixed>>,
    mut trip: ResMut<walk::Trip>,
    mut actors: Query<(
        &mut Transform,
        &mut KinematicCharacterController,
        &mut PlayerMotionState,
    )>,
) {
    if !trip.water.standing || !trip.active() {
        return;
    }
    let Some(actor) = trip.actor else { return };
    let Ok((mut t, mut ctrl, mut motion)) = actors.get_mut(actor) else {
        return;
    };
    if trip.water.swimmer.paused {
        ctrl.translation = Some(Vec3::ZERO);
        motion.vertical_velocity_mps = 0.;
        return;
    }
    if !trip.grounded_start {
        return;
    }
    let feet = t.translation - Vec3::Y * trip.half_height;
    let dt = time.delta_secs();
    let trip = &mut *trip;
    let s = &mut trip.water.swimmer;
    let Some(state) = &mut s.state else { return };
    #[cfg(dry)]
    if s.exit.holding || s.landed {
        state.velocity = Vec3::ZERO;
        motion.horizontal_velocity = Vec3::ZERO;
        motion.vertical_velocity_mps = 0.;
        s.heading = Vec2::ZERO;
        ctrl.slide = false;
        ctrl.translation = Some(Vec3::NEG_Y * 0.005);
        motion.last_desired_translation = Vec3::NEG_Y * 0.005;
        return;
    }
    if let Some(goal) = s.goal {
        #[cfg(detour)]
        let goal = s.exit.route.next(feet.xz()).unwrap_or(goal);
        s.heading = (goal - feet.xz()).normalize_or_zero()
    }
    if s.heading != Vec2::ZERO {
        let yaw = (-s.heading.x).atan2(-s.heading.y);
        t.rotation = t
            .rotation
            .slerp(Quat::from_rotation_y(yaw), 1. - (-9. * dt).exp());
    }
    state.position = feet;
    let input = Input {
        move_axis: Vec2::new(s.heading.x, -s.heading.y),
        ..default()
    };
    let desired = if s.level > s.bed + 0.001 {
        state.advance(dt, input, s.level)
    } else {
        state.advance_without_water(dt, input)
    };
    let mut step = desired - feet;
    if s.afloat {
        ctrl.snap_to_ground = None;
        ctrl.autostep = None;
        motion.vertical_velocity_mps = 0.;
        // The swimming velocity is relative to the water.
        let v = trip.water.velocity;
        step += Vec3::new(v.x, 0., v.y) * dt;
        trip.water.drift = Vec2::ZERO;
    } else if let Some(profile) = &trip.profile {
        let walk = character_controller(profile);
        ctrl.snap_to_ground = walk.snap_to_ground;
        ctrl.autostep = walk.autostep;
    }
    ctrl.slide = step.xz().length_squared() > 1e-10 || !motion.grounded;
    ctrl.translation = Some(step);
    motion.last_desired_translation = step;
}
#[derive(Component)]
pub(super) struct Torso;
pub(super) fn posture(
    trip: Res<walk::Trip>,
    time: Res<Time>,
    mut bodies: Query<&mut Transform, With<Torso>>,
) {
    let s = &trip.water.swimmer;
    let pitch = if !s.afloat {
        0.
    } else if s.heading == Vec2::ZERO {
        -0.83
    } else {
        -1.14
    };
    for mut body in &mut bodies {
        body.rotation = body.rotation.slerp(
            Quat::from_rotation_x(pitch),
            1. - (-8. * time.delta_secs()).exp(),
        );
    }
}
pub(super) fn stroke(s: &WaterMotion, side: f32, arm: bool) -> Quat {
    let moving = s.heading != Vec2::ZERO;
    let a = s.elapsed * if moving { 5.8 } else { 2.8 };
    if arm {
        let angle = if moving {
            2.3 + 0.8 * a.cos()
        } else {
            1.15 + 0.22 * a.cos()
        };
        Quat::from_rotation_z(side * (0.78 + 0.49 * a.sin())) * Quat::from_rotation_x(angle)
    } else {
        Quat::from_rotation_z(side * 0.15) * Quat::from_rotation_x(side * (a * 1.8).sin() * 0.32)
    }
}
