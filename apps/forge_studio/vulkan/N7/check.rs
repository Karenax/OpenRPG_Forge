//! Continue the single N5 catalog path with real toolbar and scene events.
use super::*;
impl Editor {
    pub(in super::super) fn check_batch(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &std::path::Path,
    ) -> Answer<()> {
        let h = self.session.head();
        let rows = objects(h);
        let n = rows.len();
        let painted = rows
            .iter()
            .filter(|p| self.atelier.history.coat(p.id, p.asset_hash).is_some())
            .count();
        let audit = self.session.audit().len();
        let kit = kits(&self.atelier.history);
        let script = match self.step {
            8 => {
                self.terrain_stamp = Some(ground_hash(w)?);
                let stamp = h.content_hash()?;
                if self
                    .series(
                        w,
                        r#"{"shape":"line","count":0,"step":1,"angle":0,"snap":"free"}"#,
                        false,
                    )
                    .is_ok()
                    || self.session.head().content_hash()? != stamp
                {
                    return Err("Série invalide acceptée.".into());
                }
                "$('layoutTab7').click();$('newName7').value='Duo de tonneaux';$('keep7').click()"
            }
            9 => {
                let source = kit.get("Duo de tonneaux").ok_or("Ensemble absent.")?;
                if source.parts.len() != 2 {
                    return Err("Ensemble incomplet.".into());
                }
                let i = rows
                    .iter()
                    .position(|p| self.atelier.history.coat(p.id, p.asset_hash).is_some())
                    .ok_or("Original absent.")?;
                self.atelier.baseline = vec![pos(rows[i].transform.translation_m)];
                web.evaluate_script(&format!("edit('item {i}')"))
                    .map_err(err)?;
                "$('move5').click()"
            }
            10 => {
                r#"
  const p=frame5.paths.find(p=>p.key==='y').points.map(pixel5);
  const a=p[1],b=a.map((v,i)=>v+(v-p[0][i])*1.15);
  const fire=(el,event,q)=>el.dispatchEvent(new PointerEvent(event,{clientX:q[0],clientY:q[1],ctrlKey:true,bubbles:true}));
  fire(axes.querySelector('[data-axis=y]'),'pointerdown',a);fire(axes,'pointermove',b);fire(axes,'pointerup',b)
 "#
            }
            11 => {
                if n != 3
                    || painted != 2
                    || audit != 3
                    || !rows
                        .iter()
                        .any(|r| pos(r.transform.translation_m) == self.atelier.baseline[0])
                {
                    return Err(format!(
                        "Copie par glissement incorrecte {n} / {painted} / {audit}"
                    ));
                }
                "$('surface7').value='top';$('seat7').click()"
            }
            12 => {
                let copy = rows
                    .iter()
                    .find(|r| self.chosen(r.id))
                    .ok_or("Copie perdue.")?;
                let rise = copy.transform.translation_m.y - self.atelier.baseline[0].y;
                if !(2.1..3.2).contains(&rise) {
                    return Err(format!("Appui sur le maillage incorrect {rise}"));
                }
                println!("N7 support du tonneau {rise:.3} m");
                "edit('all')"
            }
            13 => "$('axis7').children[1].click();$('align7').children[0].click()",
            14 => {
                let kit = self.template()?;
                let (min, _) = kit.bounds(&self.sizes)?;
                for part in kit.parts {
                    if (bounds(part.frame(&self.sizes)?).0.y - min.y).abs() > 0.001 {
                        return Err("Bases non alignées.".into());
                    }
                }
                "$('undo').click()"
            }
            15 => {
                if !rows
                    .iter()
                    .any(|p| p.transform.translation_m.y > self.atelier.baseline[0].y + 2.)
                {
                    return Err("Alignement non annulé.".into());
                }
                let ids = kit["Duo de tonneaux"]
                    .parts
                    .iter()
                    .map(Part::id)
                    .collect::<Vec<_>>();
                web.evaluate_script(&format!("edit('branch {}')", json!(ids)))
                    .map_err(err)?;
                "send('face6 149 31');send('zoom -1');send('zoom -1')"
            }
            16 => {
                self.series(
                    w,
                    r#"{"shape":"ring","count":3,"step":4,"angle":0,"snap":"free"}"#,
                    true,
                )?;
                if self.atelier.batch.preview.len() != 6 {
                    return Err("Aperçu circulaire incomplet.".into());
                }
                "$('surface7').value='ground';$('copies7').value=2;$('spacing7').value=3.2;$('direction7').value=90;patternInfo7();$('show7').click()"
            }
            17 => {
                if self.atelier.batch.preview.len() != 4 || n != 3 {
                    return Err("Aperçu de série incorrect.".into());
                }
                println!("N2 ready 0");
                ""
            }
            18 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('make7').click()"
            }
            19 => {
                if n != 7 || painted != 4 || self.selected_ids().len() != 4 {
                    return Err(format!("Série incomplète {n}/{painted}"));
                }
                for p in self.template()?.parts {
                    let t = p.frame(&self.sizes)?;
                    let ground = TerrainGenerationPlan::from_document(
                        w.resource::<TerrainRuntimeState>().document(),
                    )
                    .map_err(err)?
                    .surface_height_at(t.translation.x, t.translation.z)
                    .map_err(err)?;
                    if (bounds(t).0.y - ground).abs() > 0.001 {
                        return Err("Copie hors sol.".into());
                    }
                }
                "$('undo').click()"
            }
            20 => {
                if n != 3 || painted != 2 {
                    return Err("Annulation partielle de série.".into());
                }
                "$('redo').click()"
            }
            21 => {
                if n != 7 || painted != 4 {
                    return Err("Rétablissement de série incorrect.".into());
                }
                self.checkpoint = Some(h.content_hash()?);
                "$('save').click();edit('all')"
            }
            22 => {
                if self.saved.is_none() {
                    return Err("Sauvegarde manquante.".into());
                }
                "$('delete5').click()"
            }
            23 => {
                if n != 0 {
                    return Err("Sélection non retirée.".into());
                }
                "$('open').click();$('confirm').click()"
            }
            24 => {
                if n != 7
                    || painted != 4
                    || kit.len() != 1
                    || self.checkpoint != Some(h.content_hash()?)
                {
                    return Err("Réouverture incomplète.".into());
                }
                "send('go 1');$('kitList7').querySelector('.kit7').click()"
            }
            25 => "commit([[.505,.74]])",
            26 => {
                if n != 9
                    || painted != 5
                    || self.selected_ids().len() != 2
                    || self.terrain_stamp != Some(ground_hash(w)?)
                {
                    return Err(format!("Instance de préfabriqué incorrecte {n}/{painted}"));
                }
                println!(
                    "N7 neuf objets, cinq finitions, historique, ensemble et terrain vérifiés"
                );
                "$('save').click();edit('all');edit('focus')"
            }
            27 => "$('layoutTab7').click();$('axis7').children[0].click();panel.scrollTop=0",
            28 => {
                println!("N2 ready 1");
                ""
            }
            29 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('close').click()"
            }
            _ => return Ok(()),
        };
        println!("N7 étape {} · {n} objets · {audit} commandes", self.step);
        self.step += 1;
        self.age = 0;
        web.evaluate_script(&format!(
            "try{{{script}}}catch(e){{send('check6fail '+e.message)}}"
        ))
        .map_err(err)
    }
}
