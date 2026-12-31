//! Continue the N10 route in the same window and scene.
use super::*;
#[cfg(studio24)]
#[path = "../../src/native_vulkan/snapshot.rs"]
mod snapshot;
impl Editor {
    pub(super) fn check_demo(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &std::path::Path,
    ) -> Answer<()> {
        let h = self.session.head();
        let model = self.civil.demo.model();
        let trip = w.resource::<walk::Trip>();
        let stage = if cfg!(current) && self.step >= 123 {
            match self.step {
                123 => 130,
                124 => 131,
                125 => 132,
                126..=129 if cfg!(swim) => self.step + 7,
                n if cfg!(swim) => n - 7,
                n => n - 3,
            }
        } else {
            self.step
        };
        let script = match stage {
            #[cfg(current)]
            130 => {
                if !cfg!(detour) && !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('push13').click()"
            }
            #[cfg(current)]
            131 => {
                if !trip.water.standing || trip.actor.is_none() {
                    return Err("Personnage dans l’eau absent.".into());
                }
                if trip.water.wet_seconds < 1.6 && self.age < 280 {
                    return Ok(());
                }
                let pos = w
                    .get::<Transform>(trip.actor.ok_or("Personnage absent.")?)
                    .ok_or("Position absente.")?
                    .translation
                    .xz();
                println!(
                    "N13 sans marche · origine {:?} fin {:?} · {:.3} s dans l’eau · vitesse max {:.3} m/s · déplacement {:.3} m · projection sur le courant {:.3} m",
                    trip.origin,
                    pos,
                    trip.water.wet_seconds,
                    trip.water.peak,
                    pos.distance(trip.origin),
                    trip.water.along
                );
                if !trip.grounded_start
                    || trip.water.wet_steps < 5
                    || trip.water.along < 0.015
                    || pos.distance(trip.origin) < 0.015
                {
                    return Err("Le courant n’a pas entraîné le marcheur.".into());
                }
                #[cfg(not(swim))]
                println!("N2 ready 1");
                ""
            }
            #[cfg(current)]
            132 => {
                if !cfg!(swim) && !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('push13').click()"
            }
            #[cfg(swim)]
            133 => {
                if trip.actor.is_some() {
                    return Err("Retirez le premier personnage.".into());
                }
                "$('pool14').click()"
            }
            #[cfg(swim)]
            134 => {
                let s = &trip.water.swimmer;
                if !trip.water.standing {
                    return Err("Placement en eau profonde absent.".into());
                }
                if s.settled < 0.6 && self.age < 300 {
                    return Ok(());
                }
                println!(
                    "N14 flottaison · {:.3} s · remontée {:.3} m · profondeur {:.3} m · immersion {:.3} m · stable {:.3} s",
                    s.seconds,
                    s.rise,
                    s.level - s.bed,
                    s.gap,
                    s.settled
                );
                if s.settled < 0.6 || !s.afloat || s.rise < 0.12 {
                    return Err("Flottaison non confirmée.".into());
                }
                #[cfg(detour)]
                probe::install(w, model.ok_or("Simulation arrêtée.")?)?;
                "document.querySelector('[data-swim=shore]').click()"
            }
            #[cfg(swim)]
            135 => {
                let s = &trip.water.swimmer;
                if s.propelled < 0.5 && s.elapsed < 10. {
                    return Ok(());
                }
                if s.strokes < 0.2 || s.propelled < 0.5 {
                    return Err("Nage absente.".into());
                }
                #[cfg(dry)]
                {
                    if s.exit.blocked {
                        return Err("Sortie bloquée.".into());
                    }
                    #[cfg(detour)]
                    if !work.join("ack0").exists() {
                        if s.propelled > 2. && !w.resource::<probe::Fixture>().announced {
                            w.resource_mut::<probe::Fixture>().announced = true;
                            println!("N2 ready 0");
                        }
                        return Ok(());
                    }
                    if !s.landed && s.elapsed < 55. {
                        return Ok(());
                    }
                    let pos = w
                        .get::<Transform>(trip.actor.ok_or("Nageur absent.")?)
                        .ok_or("Position absente.")?
                        .translation;
                    let water = model.ok_or("Simulation arrêtée.")?;
                    println!(
                        "N15 position {:?} · marche {:.3} m · profondeur {:.6} m · terrain {} · sec {} · stable {:.3} s · temps {:.3} s",
                        pos,
                        s.exit.waded,
                        s.level - s.bed,
                        s.exit.support,
                        s.exit.dry,
                        s.exit.stable,
                        s.elapsed
                    );
                    if !s.landed
                        || s.afloat
                        || !s.exit.support
                        || s.exit.stable < 0.65
                        || s.level != s.bed
                        || trip.water.depth != 0.
                        || s.exit.waded <= 0.
                        || !exit::clear(water, w.resource::<crate::BaseChannel>(), pos.xz(), 1.)
                    {
                        return Err("Terrain sec non confirmé.".into());
                    }
                }
                #[cfg(detour)]
                probe::verify(w)?;
                println!("N14 nage {:.3} m en {:.3} s", s.propelled, s.strokes);
                println!("N2 ready 1");
                ""
            }
            #[cfg(swim)]
            136 => {
                let s = &trip.water.swimmer;
                #[cfg(detour)]
                if s.goal.is_some() && s.elapsed < 55. {
                    return Ok(());
                }
                if !work.join("ack1").exists() || (!s.landed && s.elapsed < 22.) {
                    return Ok(());
                }
                println!(
                    "N14 rive {} · nage {:.3} m · déplacement {:.3} m · {:.3} s · fond {:.3} m",
                    s.landed,
                    s.propelled,
                    trip.traveled,
                    s.strokes,
                    s.level - s.bed
                );
                if !s.landed || s.afloat {
                    return Err("Reprise d’appui absente.".into());
                }
                #[cfg(detour)]
                {
                    probe::verify(w)?;
                    if !s.exit.dry
                        || !s.exit.support
                        || s.level != s.bed
                        || trip.water.depth != 0.
                        || s.exit.stable < 0.65
                    {
                        return Err("Appui perdu après l’arrivée.".into());
                    }
                    probe::remove(w);
                }
                "$('push13').click()"
            }
            121 => {
                if self.saved.is_none() {
                    return Err("Sauvegarde manquante.".into());
                }
                "$('play11').click();$('rate11').value='2';$('start11').click()"
            }
            122 => {
                let water = model.ok_or("Calcul absent.")?;
                if water.elapsed < 14. {
                    return Ok(());
                }
                let land = water.plain.as_ref().ok_or("Terrain absent.")?;
                if land.remote_area() == 0 && water.elapsed < 24. {
                    return Ok(());
                }
                println!(
                    "N12 crue {} écart {:.10} m³ lac {:.4} m³ au-delà des berges {} m²",
                    water.report(),
                    water.error(),
                    water.received(),
                    land.remote_area()
                );
                if water.injected <= 0.
                    || water.received() <= 0.
                    || water.error() > 1e-6
                    || land.remote_area() == 0
                    || land.volume() <= 0.
                    || (land.spilled - land.returned - land.volume()).abs() > 1e-6
                    || w.query_filtered::<Entity, With<flood_view::WaterSheet>>()
                        .iter(w)
                        .count()
                        != 1
                {
                    return Err("Crue ou bilan d’eau invalide.".into());
                }
                #[cfg(not(detour))]
                println!("N2 ready 0");
                ""
            }
            123 => {
                if !cfg!(detour) && !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('rate11').value='0';$('rate11').dispatchEvent(new Event('change'));$('way11').value='2';$('walk11').click()"
            }
            124 => {
                if trip.failed || trip.actor.is_none() || !trip.round {
                    return Err("Aller impossible.".into());
                }
                if !trip.turned {
                    return Ok(());
                }
                if !trip.grounded_start || trip.first_contacts < 10 {
                    return Err("Appuis à l’aller insuffisants.".into());
                }
                println!(
                    "N12 demi-tour sur terre {:?} à {:.2} m · {} appuis",
                    trip.actor, trip.first_distance, trip.first_contacts
                );
                ""
            }
            125 => {
                if trip.failed || !trip.turned {
                    return Err("Retour impossible.".into());
                }
                if trip.traveled < trip.length * 0.68 || trip.contacts <= trip.first_contacts {
                    return Ok(());
                }
                #[cfg(not(current))]
                println!("N2 ready 1");
                ""
            }
            126 => {
                if trip.failed || trip.actor.is_none() {
                    return Err("Retour interrompu.".into());
                }
                if !work.join("ack1").exists() || !trip.done {
                    return Ok(());
                }
                let actor = trip
                    .actor
                    .and_then(|e| w.get::<Transform>(e))
                    .ok_or("Personnage absent.")?;
                let offset = actor.translation.xz().distance(trip.origin);
                let water = model.ok_or("Calcul interrompu.")?;
                let land = water.plain.as_ref().ok_or("Terrain absent.")?;
                println!(
                    "N12 retour {:?} · {:.2} m · {} appuis au retour · total {:.2} m · écart au départ {:.3} m · sans appui au plus {:.3} s · eau {} · bilan {:.10} m³",
                    trip.actor,
                    trip.traveled - trip.first_distance,
                    trip.contacts - trip.first_contacts,
                    trip.traveled,
                    offset,
                    trip.max_air,
                    water.report(),
                    water.error()
                );
                #[cfg(current)]
                {
                    println!(
                        "N13 marche · {} pas secs · {} immergés",
                        trip.water.dry_steps, trip.water.wet_steps
                    );
                    if trip.water.dry_steps == 0 {
                        return Err("Aucun appui hors de l’eau.".into());
                    }
                }
                if !trip.grounded_end
                    || trip.contacts - trip.first_contacts < 10
                    || offset > 0.35
                    || water.scale != 0.
                    || water.error() > 1e-6
                    || (land.spilled - land.returned - land.volume()).abs() > 1e-6
                {
                    return Err("Retour ou bilan d’eau invalide.".into());
                }
                "$('reset11').click();$('clear11').click()"
            }
            127 => {
                if w.query_filtered::<Entity, With<flood_view::WaterSheet>>()
                    .iter(w)
                    .next()
                    .is_some()
                {
                    return Err("Surface résiduelle.".into());
                }
                if w.resource::<walk::Trip>().actor.is_some()
                    || model.is_some()
                    || self.checkpoint != Some(h.content_hash()?)
                    || self.terrain_stamp != Some(ground_hash(w)?)
                {
                    return Err("La simulation a laissé des changements.".into());
                }
                #[cfg(studio24)]
                {
                    rig::verify(w)?;
                    crate::light::report(w)?;
                }
                println!("N12 retour à la scène enregistrée {}", h.content_hash()?);
                #[cfg(studio24)]
                {
                    let bytes = self.session.archive_bytes()?;
                    use forge_project::authoring::{AuthoringRequest, host::AuthoringHost};
                    let area_id = h.base.terrain.area_id;
                    let zone_dir = work.join(area_id.to_string());
                    std::fs::create_dir(&zone_dir).map_err(err)?;
                    {
                        let store = DocumentStore::open(&zone_dir).map_err(err)?;
                        store.save(None, &bytes).map_err(err)?;
                    }
                    let mut host = AuthoringHost::new(work)?;
                    host.execute(AuthoringRequest::Open { area_id })?;
                    let mut resumed = ZoneEditSession::from_archive_bytes(&snapshot::capture(
                        &mut host,
                        h.content_hash()?,
                    )?)?;
                    println!(
                        "N24 reprise par l’hôte Studio · {}",
                        resumed.head().content_hash()?
                    );
                    if resumed.head().content_hash()? != h.content_hash()? {
                        return Err("La reprise a changé la carte.".into());
                    }
                    // Exercise the real Studio host against the temporary reopened
                    // archive only. Never write into the saved source of the check.
                    let original = h.content_hash()?;
                    let mut modified = resumed.head().clone();
                    modified.corrections.paths = Some(vec![]);
                    let edited = ZoneAuthoringHead::from_bytes(&modified.to_bytes()?)?;
                    resumed.execute(&forge_project::zone_authoring::session::ZoneRequest {
                        command_id: CommandId::deterministic("n28-review-check"),
                        expected_hash: original,
                        expected_revision: h.revision,
                        action: forge_project::zone_authoring::session::ZoneAction::edit(
                            edited.corrections.clone(),
                        ),
                    })?;
                    let request = snapshot::proposals(&bytes, &resumed.archive_bytes()?)?
                        .pop_front()
                        .ok_or("Retouche absente.")?;
                    snapshot::verify_active(&mut host, &request)?;
                    let preview = host.execute(AuthoringRequest::PreviewZone {
                        request: request.clone(),
                    })?;
                    if preview.zone_head.as_ref() != Some(h) {
                        return Err("Aperçu destructif.".into());
                    }
                    let applied = host.execute(AuthoringRequest::ApplyZone {
                        request: request.clone(),
                    })?;
                    let changed = applied.zone_head.ok_or("Modification absente.")?;
                    if changed.corrections != edited.corrections
                        || snapshot::verify_active(&mut host, &request).is_ok()
                    {
                        return Err("Révision obsolète acceptée.".into());
                    }
                    host.execute(AuthoringRequest::Save)?;
                    host.execute(AuthoringRequest::Close)?;
                    let saved = host
                        .execute(AuthoringRequest::Open { area_id })?
                        .zone_head
                        .ok_or("Carte non rouverte.")?;
                    if saved != changed {
                        return Err("Sauvegarde différente.".into());
                    }
                    let undo = ZoneRequest {
                        command_id: CommandId::deterministic("studio-vulkan:undo"),
                        expected_revision: saved.revision,
                        expected_hash: saved.content_hash()?,
                        action: forge_project::zone_authoring::session::ZoneAction::Undo,
                    };
                    let restored = host
                        .execute(AuthoringRequest::ApplyZone { request: undo })?
                        .zone_head
                        .ok_or("Annulation absente.")?;
                    if restored.corrections != h.corrections {
                        return Err("Annulation divergente.".into());
                    }
                    println!(
                        "Studio · aperçu, application, conflit, sauvegarde, réouverture et annulation vérifiés"
                    );
                    let mut orbit = w.resource_mut::<crate::Orbit>();
                    orbit.select(1);
                    orbit.offset = Vec3::new(0., 19., 0.);
                    orbit.tilt = -0.12;
                    orbit.dirty = true;
                    "$('time').value='930';$('cycle24').click()"
                }
                #[cfg(not(studio24))]
                "$('close').click()"
            }
            #[cfg(studio24)]
            128 => {
                if self.age < 16 {
                    return Ok(());
                }
                if !w.resource::<crate::light::Preview>().playing() {
                    return Err("Cycle solaire absent.".into());
                }
                println!("N2 ready 2");
                ""
            }
            #[cfg(studio24)]
            129 => {
                if !work.join("ack2").exists() {
                    return Ok(());
                }
                if self.checkpoint != Some(h.content_hash()?) {
                    return Err("La prévisualisation a modifié la carte.".into());
                }
                if std::env::var_os("N24_DOCK_CHECK").is_some() {
                    "$('cycle24').click();$('review24').click()"
                } else {
                    "$('cycle24').click();$('close').click()"
                }
            }
            _ => return Ok(()),
        };
        println!("N12 étape {}", self.step - 100);
        self.step += 1;
        self.age = 0;
        web.evaluate_script(&format!(
            "try{{{script}}}catch(e){{send('check6fail '+e.message)}}"
        ))
        .map_err(err)
    }
}
