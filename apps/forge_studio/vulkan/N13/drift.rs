//! Horizontal drag is requested through the existing kinematic controller.
//! Rapier retains the last word on steps, slides and blocked displacement.
use super::*;
use bevy_rapier3d::prelude::KinematicCharacterController;
use forge_engine::player_controller::PlayerMotionState;
#[derive(Default)]
pub(super) struct Effect {
    #[cfg(swim)]
    pub(super) swimmer: swim::WaterMotion,
    pub standing: bool,
    pub depth: f32,
    pub velocity: Vec2,
    pub drift: Vec2,
    pub along: f32,
    pub wet_seconds: f32,
    pub peak: f32,
    pub dry_steps: u32,
    pub wet_steps: u32,
}
impl Effect {
    pub fn report(&self) -> Value {
        let data = json!({"stand":self.standing,"depth":self.depth,"speed":self.velocity.length(),"offset":self.along});
        #[cfg(swim)]
        let data = {
            let mut d = data;
            d["swim"] = self.swimmer.report();
            d
        };
        data
    }
}
pub(super) fn place(
    w: &mut World,
    h: &ZoneAuthoringHead,
    model: &hydraulic::Model,
    #[cfg(swim)] deep: bool,
) -> Answer<()> {
    let paths = shapes::paths_for_render(h);
    let at = |p: &PathPoint| Vec2::new(p.x_m, p.z_m);
    let clear = |p: [f32; 2]| {
        let p = Vec2::from(p);
        paths.iter().filter(|b| b.profile.is_some()).all(|b| {
            b.points.windows(2).all(|s| {
                let a = at(&s[0]);
                let axis = at(&s[1]) - a;
                let t = ((p - a).dot(axis) / axis.length_squared().max(1e-6)).clamp(0., 1.);
                p.distance(a + axis * t) > b.width_m * 0.5 + 1.25
            })
        })
    };
    #[cfg(swim)]
    let spot = if deep {
        Some(
            model
                .pool(clear)
                .ok_or("Eau trop peu profonde. Creusez le lit ou augmentez l’apport.")?,
        )
    } else {
        model.station(clear)
    };
    #[cfg(not(swim))]
    let spot = model.station(clear);
    let (point, y) = spot.ok_or(
        "Courant trop faible ou passage occupé. Augmentez l’apport ou dégagez la rivière.",
    )?;
    walk::place(w, Vec2::from(point), y)?;
    w.resource_mut::<walk::Trip>().water.standing = true;
    #[cfg(swim)]
    swim::start(w)?;
    Ok(())
}
pub(super) fn sample(w: &mut World, model: Option<&hydraulic::Model>) {
    let trip = w.resource::<walk::Trip>();
    let Some(t) = trip.actor.and_then(|e| w.get::<Transform>(e)) else {
        return;
    };
    let (depth, flow) = model.filter(|_| trip.active()).map_or((0., [0.; 2]), |m| {
        m.contact(
            t.translation.xz().to_array(),
            t.translation.y - trip.half_height,
        )
    });
    #[cfg(swim)]
    let column = if trip.water.standing {
        model.and_then(|m| m.column(t.translation.xz().to_array()))
    } else {
        None
    };
    let water = &mut w.resource_mut::<walk::Trip>().water;
    #[cfg(swim)]
    if water.standing {
        water.swimmer.paused = model.is_none();
        if let Some((bed, level, v)) = column {
            water.swimmer.bed = bed;
            water.swimmer.level = level;
            water.velocity = Vec2::from(v);
        } else if model.is_some() {
            water.swimmer.level = water.swimmer.bed;
            water.velocity = Vec2::ZERO;
        }
    }
    water.depth = depth;
    #[cfg(swim)]
    if !water.standing {
        water.velocity = Vec2::from(flow);
    }
    #[cfg(not(swim))]
    {
        water.velocity = Vec2::from(flow);
    }
    if depth <= 0.01 {
        water.drift = Vec2::ZERO;
    }
}
pub(super) fn apply(
    time: Res<Time<Fixed>>,
    mut trip: ResMut<walk::Trip>,
    mut query: Query<(&mut KinematicCharacterController, &mut PlayerMotionState)>,
) {
    let Some(actor) = trip.actor else { return };
    if !trip.active() || !trip.grounded_start {
        return;
    }
    let Ok((mut ctrl, mut motion)) = query.get_mut(actor) else {
        return;
    };
    let Some(step) = ctrl.translation.as_mut() else {
        return;
    };
    let water = &mut trip.water;
    #[cfg(swim)]
    if water.standing {
        if water.swimmer.paused {
            return;
        }
        if water.swimmer.afloat {
            water.wet_steps += 1;
            water.wet_seconds += time.delta_secs();
            water.peak = water.peak.max(water.velocity.length());
            return;
        }
    }
    if water.depth <= 0.01 {
        water.drift = Vec2::ZERO;
        water.dry_steps += 1;
        return;
    }
    let dt = time.delta_secs();
    let relative = water.velocity - step.xz() / dt - water.drift;
    // Quadratic drag over the immersed frontal area, with resistance from
    // footing. Semi-implicit drag prevents overshooting the water velocity.
    let depth = water.depth.min(1.7);
    let gain = 0.5 * 1000. * 0.36 * depth * relative.length() / 78.;
    let grip = if motion.grounded {
        4.5 / (1. + depth * 2.)
    } else {
        0.
    };
    water.drift =
        (water.drift + dt * gain * (water.velocity - step.xz() / dt)) / (1. + dt * (gain + grip));
    *step += Vec3::new(water.drift.x, 0., water.drift.y) * dt;
    motion.last_desired_translation = *step;
    ctrl.slide |= water.drift.length_squared() > 1e-8;
    water.wet_steps += 1;
    water.wet_seconds += dt;
    water.peak = water.peak.max(water.velocity.length());
}
