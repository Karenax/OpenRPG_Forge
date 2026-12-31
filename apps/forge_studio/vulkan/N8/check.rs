//! A single window, using the catalog entry from N5 then the N8 panels.
use super::*;
impl Editor {
    pub(in super::super::super) fn check_land(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &std::path::Path,
    ) -> Answer<()> {
        let h = self.session.head();
        let n = objects(h).len();
        let l = &mut self.atelier.batch.landscape;
        let stats = w.resource::<forge_engine::VegetationProjectionStats>();
        let trees = stats.placements.accepted_by_kind.trees;
        if matches!(self.step, 6 | 7 | 16)
            && let Some((t, v)) = &l.projected
            && (stats.terrain_document_hash != *t || stats.vegetation_document_hash != *v)
        {
            if self.age == 15 {
                println!("N8 attente de la projection, étape {}", self.step)
            }
            if self.age > 900 {
                return Err(format!(
                    "Projection non synchronisée {:?} {t} {v}",
                    stats.quality
                ));
            }
            return Ok(());
        }
        let script = match self.step {
            2 => {
                if n != 1 || self.selected.is_none() {
                    return Err("Modèle absent.".into());
                }
                if sample(&[Vec2::ZERO, Vec2::X * 500.], 1., 0., 100., 256).is_ok() {
                    return Err("Limite de copies ignorée.".into());
                }
                let turn = sample(
                    &[Vec2::ZERO, Vec2::X * 3., Vec2::new(3., 6.)],
                    2.,
                    0.,
                    100.,
                    10,
                )?;
                if turn.len() != 5 || turn[2].0 != Vec2::new(3., 1.) {
                    return Err("Espacement perdu au virage.".into());
                }
                self.terrain_stamp = Some(ground_hash(w)?);
                "send('go 1');send('face6 180 53');send('zoom 2');tool('relief');$('ops').children[4].click()"
            }
            3 => "commit([[.62,.58],[.67,.61]])",
            4..=6 => {
                let now = ground_hash(w)?;
                if Some(now) == self.terrain_stamp {
                    return Err(format!("Relief inchangé, étape {}", self.step));
                }
                self.terrain_stamp = Some(now);
                match self.step {
                    4 => "$('ops').children[5].click();commit([[.66,.68]])",
                    5 => "$('ops').children[6].click();$('height8').value=4;commit([[.71,.68]])",
                    _ => {
                        l.first_count = trees;
                        "tool('flora');$('layers8').children[0].click();$('radius').value=14;$('strength').value=100;sliders();commit([[.30,.45],[.36,.42],[.4,.4]])"
                    }
                }
            }
            7 => {
                if h.corrections.density.len() != 1 || n != 1 || trees <= l.first_count {
                    return Err(format!("Peinture absente {} vers {trees}", l.first_count));
                }
                println!("N8 arbres {} -> {trees}", l.first_count);
                println!("N2 ready 0");
                ""
            }
            8 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "tool('trail');$('start8').value=30;$('end8').value=45;$('side8').value=3;$('type8').children[1].click()"
            }
            9 => {
                if l.pending.len() < 2 || n != 1 {
                    return Err("Aperçu de la route absent.".into());
                }
                println!("N8 route {:.2} m, {} copies", l.length, l.pending.len());
                "$('type8').children[0].click();$('start8').value=0;$('end8').value=100;$('side8').value=0.5;$('step8').value=4;commit([[.32,.69],[.41,.63],[.5,.70],[.6,.74],[.7,.64]])"
            }
            10 => {
                if l.pending.len() < 3 || n != 1 || Some(ground_hash(w)?) != self.terrain_stamp {
                    return Err("Aperçu libre incorrect.".into());
                }
                self.atelier.baseline = l
                    .pending
                    .iter()
                    .map(|p| p.frame(&self.sizes).map(|t| t.translation))
                    .collect::<Answer<_>>()?;
                println!("N8 tracé {:.2} m, {} copies", l.length, l.pending.len());
                println!("N2 ready 1");
                ""
            }
            11 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('plant8').click()"
            }
            12 => {
                if n != 1 + self.atelier.baseline.len() {
                    return Err("Chemin incomplet.".into());
                }
                let plan = TerrainGenerationPlan::from_document(
                    w.resource::<TerrainRuntimeState>().document(),
                )
                .map_err(err)?;
                for part in self.template()?.parts {
                    let frame = part.frame(&self.sizes)?;
                    let p = frame.translation;
                    if !self
                        .atelier
                        .baseline
                        .iter()
                        .any(|pt| pt.distance(p) < 0.001)
                        || (bounds(frame).0.y - plan.surface_height_at(p.x, p.z).map_err(err)?)
                            .abs()
                            > 0.002
                    {
                        return Err("Écart avec l’aperçu ou le sol.".into());
                    }
                }
                "$('undo').click()"
            }
            13 => {
                if n != 1 {
                    return Err("Annulation partielle.".into());
                }
                "$('redo').click()"
            }
            14 => {
                if n != 1 + self.atelier.baseline.len() {
                    return Err("Rétablissement partiel.".into());
                }
                self.checkpoint = Some(h.content_hash()?);
                "$('save').click();tool('flora');$('reset8').click()"
            }
            15 => {
                if self.saved.is_none() || !h.corrections.density.is_empty() {
                    return Err("Restauration de couche incomplète.".into());
                }
                "$('open').click();$('confirm').click()"
            }
            16 => {
                if n != 1 + self.atelier.baseline.len()
                    || Some(h.content_hash()?) != self.checkpoint
                    || Some(ground_hash(w)?) != self.terrain_stamp
                    || h.corrections.density.len() != 1
                    || trees <= l.first_count
                {
                    return Err("Réouverture incomplète.".into());
                }
                println!("N8 réouverture vérifiée · {trees} arbres · {n} modèles");
                "$('close').click()"
            }
            _ => return Ok(()),
        };
        println!(
            "N8 étape {} · {n} objets · {} commandes · {trees} arbres",
            self.step,
            self.session.audit().len()
        );
        self.step += 1;
        self.age = 0;
        web.evaluate_script(&format!(
            "try{{{script}}}catch(e){{send('check6fail '+e.message)}}"
        ))
        .map_err(err)
    }
}
