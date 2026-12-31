//! Continue the catalog and material gesture path in the same window and scene.
use super::*;
impl Editor {
    pub(in super::super) fn check_scene(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &std::path::Path,
    ) -> Answer<()> {
        #[cfg(batch)]
        if self.step >= 8 {
            return self.check_batch(w, web, work);
        }
        let group_ok = self
            .folders()
            .get("Réserve du pont")
            .is_some_and(|ids| ids.len() == 2);
        let orbit = w.resource::<Orbit>();
        let pose = orbit.pose();
        let script = match self.step {
            8 => {
                if self.selected_ids().len() != 2 {
                    return Err("Sélection incomplète.".into());
                }
                self.terrain_stamp = Some(ground_hash(w)?);
                r#"
 window.must6=(v,why)=>{if(!v)throw Error(why)};
 window.key6=(key,type='keydown')=>window.dispatchEvent(new KeyboardEvent(type,{key,bubbles:true,cancelable:true}));
 window.pointer6=(el,type,x,y,button=0)=>el.dispatchEvent(new PointerEvent(type,{clientX:x,clientY:y,button,bubbles:true,cancelable:true}));
 $('addFolder').click();$('askName').value='Réserve du pont';$('acceptFolder').click();
 "#
            }
            9 => {
                if !group_ok {
                    return Err("Création du dossier absente.".into());
                }
                "$('undo').click()"
            }
            10 => {
                if group_ok {
                    return Err("Annulation du dossier absente.".into());
                }
                "$('redo').click()"
            }
            11 => {
                if !group_ok {
                    return Err("Rétablissement du dossier absent.".into());
                }
                r#"tool('objects');
  for(const [k,x,y] of [['left',36,0],['right',-28,0],['shelf',0,-32]]){
   const el=grips6[k];must6(!el.hidden,k);
   pointer6(el,'pointerdown',400,400);pointer6(el,'pointermove',400+x,400+y);pointer6(el,'pointerup',400+x,400+y);
  }
  tool('select');$('keys6').click();
  $('keyList').querySelector('[data-action=focus]').click();key6('w');
  must6($('keyNote').textContent.includes('Déjà attribué'),'Conflit non signalé');
  key6('k');$('speed6').value=11;$('speed6').dispatchEvent(new Event('input'));
  $('applyKeys').click();
  must6(config6.keys.focus==='K','Raccourci non affecté');
  "#
            }
            12 => "restore6(null);send('prefs6')",
            13 => {
                r#"must6(config6.keys.focus==='K'&&config6.speed===11,'Raccourci ou vitesse non relus');
   must6(config6.left===304&&config6.right===346&&config6.shelf===300,'Panneaux '+JSON.stringify(config6));
   $('find6').value='réserve';$('find6').dispatchEvent(new Event('input'));
   must6($('branches').children.length===1,'Filtrage de la scène');
   $('branches').querySelector('[data-leaf]').click()"#
            }
            14 => {
                if self.selected_ids().len() != 1 {
                    return Err("Sélection par la hiérarchie absente.".into());
                }
                self.atelier.baseline = vec![pose.translation, pose.forward().as_vec3()];
                r#"$('branches').querySelector('.branch6 .icon').click();
   $('find6').value='';$('find6').dispatchEvent(new Event('input'));
   pointer6(scene,'pointerdown',820,570,2);
   pointer6(scene,'pointermove',805,580,2);key6('z');
   "#
            }
            15 => {
                let d = pose.translation.distance(self.atelier.baseline[0]);
                if self.selected_ids().len() != 2
                    || d < 0.01
                    || pose.forward().as_vec3().distance(self.atelier.baseline[1]) < 0.01
                {
                    return Err("Vol ou sélection du dossier absent.".into());
                }
                println!("N6 vol {d:.2} m");
                "key6('z','keyup');pointer6(scene,'pointerup',805,580,2);send('go 1');key6('f')"
            }
            16 => {
                if pose.translation.distance(orbit.shots[1].eye) > 0.01 {
                    return Err("Ancien raccourci encore actif.".into());
                }
                "key6('k');$('turn5').click();$('save').click()"
            }
            17 => {
                let center = self.pivot().ok_or("Sélection perdue.")?;
                if (orbit.shots[orbit.selected].focus + orbit.offset).distance(center) > 0.001
                    || self.saved.is_none()
                {
                    return Err("Cadrage ou enregistrement manquant.".into());
                }
                let (cam, t) = view(w)?;
                if uv(&cam, &t, center).is_none_or(|v| v.distance(Vec2::splat(0.5)) > 0.005) {
                    return Err("Pivot décentré.".into());
                }
                self.checkpoint = Some(self.session.head().content_hash()?);
                println!("N6 dossier, filtrage, conflit, K, vitesse, panneaux et cadrage vérifiés");
                println!("N2 ready 0");
                ""
            }
            18 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('undo').click()"
            }
            19 => {
                if group_ok {
                    return Err("Dossier toujours actif.".into());
                }
                "$('open').click();$('confirm').click()"
            }
            20 => {
                if !group_ok
                    || Some(self.session.head().content_hash()?) != self.checkpoint
                    || Some(ground_hash(w)?) != self.terrain_stamp
                {
                    return Err("Relecture de la scène incomplète.".into());
                }
                println!("N6 dossier restauré avec les deux instances et terrain inchangé");
                "$('keys6').click()"
            }
            21 => {
                println!("N2 ready 1");
                ""
            }
            22 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('cancelKeys').click();$('close').click()"
            }
            _ => return Ok(()),
        };
        println!("N6 étape {}", self.step);
        self.step += 1;
        self.age = 0;
        web.evaluate_script(&format!(
            "try{{{script}}}catch(e){{send('check6fail '+e.message)}}"
        ))
        .map_err(err)
    }
}
