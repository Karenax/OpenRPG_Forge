//! One in-window path through the same controls and IPC as interactive use.
use super::*;
use std::path::Path;
impl Editor {
    fn check_surface(&self, w: &World, expected: usize) -> Answer<usize> {
        let mut painted = vec![];
        for &(id, root, (_, hash)) in &self.instances {
            let nodes = surface::material_nodes(w, root)?;
            if nodes.is_empty() {
                return Err("Modèle absent de la scène.".into());
            }
            let coat = self.atelier.history.coat(id, hash);
            if coat.is_some() {
                painted.push(id)
            }
            for node in nodes {
                let h = &w
                    .get::<MeshMaterial3d<StandardMaterial>>(node)
                    .ok_or("Matériau absent.")?
                    .0;
                let mat = w
                    .resource::<Assets<StandardMaterial>>()
                    .get(h)
                    .ok_or("Matériau perdu.")?;
                let enamel = (mat.reflectance - 0.654).abs() < 0.001
                    && (mat.perceptual_roughness - 0.3066).abs() < 0.001
                    && (mat.metallic - 0.08).abs() < 0.001
                    && mat.base_color.to_srgba().to_u8_array()[..3] == [54, 215, 223];
                if enamel != coat.is_some() || mat.base_color_texture.is_none() {
                    return Err("Vernis incohérent entre les deux instances.".into());
                }
            }
        }
        if painted.len() != expected || self.instances.len() != 2 {
            return Err("Nombre de finitions incorrect.".into());
        }
        Ok(objects(self.session.head())
            .iter()
            .position(|p| Some(&p.id) == painted.first())
            .unwrap_or_default())
    }
    pub(in super::super) fn check_atelier(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &Path,
    ) -> Answer<()> {
        self.age += 1;
        #[cfg(works)]
        if self.step >= 100 {
            return self.check_works(w, web, work);
        }
        if self.age < if self.step == 0 { 60 } else { 15 } {
            return Ok(());
        }
        #[cfg(land)]
        if self.step >= 2 {
            return self.check_land(w, web, work);
        }
        #[cfg(scene)]
        if self.step >= 8 {
            return self.check_scene(w, web, work);
        }
        let h = self.session.head();
        let models = objects(h);
        let n = self.session.audit().len();
        let positions = models
            .iter()
            .map(|p| pos(p.transform.translation_m))
            .collect::<Vec<_>>();
        let expected = [
            0, 0, 1, 2, 2, 2, 2, 2, 2, 2, 3, 4, 5, 6, 6, 7, 7, 7, 8, 7, 7, 7, 7,
        ];
        if self.step >= expected.len() {
            return Ok(());
        }
        if n != expected[self.step] {
            if self.age < 80 {
                return Ok(());
            }
            return Err(format!("Étape {} historique inattendu {n}", self.step));
        }
        let script = match self.step {
            0 => {
                r#"tool('objects');$('term').value='wooden-barrels-01';browse(0);
 window.pullAxis=(key,ratio)=>{
 const path=frame5.paths.find(p=>p.key===key).points.map(pixel5);
 const a=path[1],b=path.length>2?path[6]:a.map((v,i)=>v+(v-path[0][i])*ratio);
 const fire=(target,event,p)=>target.dispatchEvent(new PointerEvent(event,{clientX:p[0],clientY:p[1],bubbles:true}));
 fire(axes.querySelector('[data-axis='+key+']'),'pointerdown',a);fire(axes,'pointermove',b);fire(axes,'pointerup',b)
 }"#
            }
            1 => {
                "send('zoom -1');send('zoom -1');send('zoom -1');$('factor').value='3';$('cards').children[0].click();place([.50,.62])"
            }
            2 => "$('copy').click()",
            3 => "$('coatTab').click();$('presets').children[2].click()",
            4 => {
                if self.atelier.surface.preview.is_none() {
                    return Err("Aperçu absent.".into());
                }
                "$('finish5').click()"
            }
            5 => {
                self.check_surface(w, 1)?;
                "$('undo').click()"
            }
            6 => {
                self.check_surface(w, 0)?;
                "$('redo').click()"
            }
            7 => {
                self.check_surface(w, 1)?;
                "$('shapeTab').click();$('list').children[[...$('list').children].findIndex(x=>x.getAttribute('aria-pressed')==='false')].dispatchEvent(new MouseEvent('click',{ctrlKey:true}))"
            }
            8 => {
                if self.selected_ids().len() != 2 {
                    return Err("Multisélection absente.".into());
                }
                "edit('box 0 0 1 1 0')"
            }
            9 => {
                if self.selected_ids().len() != 2 {
                    return Err("Cadre vide.".into());
                }
                self.atelier.baseline = positions;
                "$('snap5').click();pullAxis('x',0.45)"
            }
            10 => {
                let delta = positions[0] - self.atelier.baseline[0];
                if delta.x.abs() < 0.49
                    || (delta - (positions[1] - self.atelier.baseline[1])).length() > 0.001
                    || (delta.x * 2.).fract().abs() > 0.001
                {
                    return Err("Translation collective incohérente.".into());
                }
                println!("N5 translation {delta:?}");
                "$('undo').click()"
            }
            11 => {
                if positions != self.atelier.baseline {
                    return Err("Annulation partielle.".into());
                }
                "$('redo').click();$('turn5').click()"
            }
            12 => "pullAxis('y',0)",
            13 => {
                if models.iter().any(|t| angle(t).abs() < 1.) {
                    return Err("Rotation absente.".into());
                }
                println!("N5 rotation {}", angle(&models[0]));
                "$('size5').click()"
            }
            14 => "pullAxis('x',0.21)",
            15 => {
                if models
                    .iter()
                    .any(|t| (t.transform.scale.x - 3.6).abs() > 0.01)
                {
                    return Err("Échelle collective incorrecte.".into());
                }
                println!("N5 échelle {}", models[0].transform.scale.x);
                self.checkpoint = Some(h.content_hash()?);
                self.terrain_stamp = Some(ground_hash(w)?);
                "$('turn5').click();$('save').click()"
            }
            16 => {
                if self.saved.is_none() {
                    return Err("Enregistrement absent.".into());
                }
                println!("N2 ready 0");
                ""
            }
            17 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('undo').click()"
            }
            18 => "$('open').click();$('confirm').click()",
            19 => {
                if Some(h.content_hash()?) != self.checkpoint
                    || self.terrain_stamp != Some(ground_hash(w)?)
                    || self.atelier.history.cursor != 6
                {
                    return Err("Réouverture incohérente.".into());
                }
                let index = self.check_surface(w, 1)?;
                web.evaluate_script(&format!("$('list').children[{index}].click()"))
                    .map_err(err)?;
                "$('move5').click()"
            }
            20 => {
                if self.current_coat().is_none() {
                    return Err("Finition non restaurée.".into());
                }
                println!("N5 deux modèles, finition unique, zone, historique et terrain vérifiés");
                "$('coatTab').click()"
            }
            21 => {
                println!("N2 ready 1");
                ""
            }
            22 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('close').click()"
            }
            _ => return Ok(()),
        };
        println!("N5 étape {}", self.step);
        self.step += 1;
        self.age = 0;
        web.evaluate_script(script).map_err(err)
    }
}
