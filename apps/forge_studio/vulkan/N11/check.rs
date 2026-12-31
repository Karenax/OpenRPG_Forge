//! Continue the N10 route in the same window and scene.
use super::*;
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
        let script = match self.step {
            121 => {
                if self.saved.is_none() {
                    return Err("Sauvegarde manquante.".into());
                }
                "$('play11').click();$('start11').click()"
            }
            122 => {
                let water = model.ok_or("Calcul absent.")?;
                if water.elapsed < 4. {
                    return Ok(());
                }
                println!(
                    "N11 hydraulique {} écart {:.10} m³ lac {:.4} m³",
                    water.report(),
                    water.error(),
                    water.received()
                );
                if water.injected <= 0. || water.received() <= 0. || water.error() > 1e-6 {
                    return Err("Bilan d’eau invalide.".into());
                }
                println!("N2 ready 0");
                ""
            }
            123 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('rate11').value='0.5';$('rate11').dispatchEvent(new Event('change'));$('walk11').click()"
            }
            124 => {
                if trip.failed || trip.actor.is_none() {
                    return Err("Traversée impossible.".into());
                }
                if trip.traveled < trip.length * 0.42 {
                    return Ok(());
                }
                if trip.contacts == 0 || !trip.grounded_start {
                    return Err("Le personnage ne touche pas le tablier.".into());
                }
                let water = model.ok_or("Eau absente.")?;
                if water.scale != 0.5 || water.error() > 1e-6 {
                    return Err("Apport non ajusté.".into());
                }
                println!("N2 ready 1");
                ""
            }
            125 => {
                if trip.failed {
                    return Err("Marche interrompue.".into());
                }
                if !work.join("ack1").exists() || !trip.done {
                    return Ok(());
                }
                if !trip.grounded_end || trip.contacts < 10 {
                    return Err("Arrivée non vérifiée.".into());
                }
                let water = model.ok_or("Calcul interrompu.")?;
                println!(
                    "N11 arrivée {:.2} m · {} appuis sur le pont · sans appui au plus {:.3} s · eau {} · bilan {:.10} m³",
                    trip.traveled,
                    trip.contacts,
                    trip.max_air,
                    water.report(),
                    water.error()
                );
                "$('reset11').click();$('clear11').click()"
            }
            126 => {
                if trip.actor.is_some()
                    || model.is_some()
                    || self.checkpoint != Some(h.content_hash()?)
                    || self.terrain_stamp != Some(ground_hash(w)?)
                {
                    return Err("La simulation a laissé des changements.".into());
                }
                println!("N11 retour à la scène enregistrée {}", h.content_hash()?);
                "$('close').click()"
            }
            _ => return Ok(()),
        };
        println!("N11 étape {}", self.step - 100);
        self.step += 1;
        self.age = 0;
        web.evaluate_script(&format!(
            "try{{{script}}}catch(e){{send('check6fail '+e.message)}}"
        ))
        .map_err(err)
    }
}
