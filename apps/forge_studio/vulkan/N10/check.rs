//! A single WebView2 session exercises the shared adapter and the derived bodies.
use super::*;
impl Editor {
    pub(in super::super) fn check_works(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &std::path::Path,
    ) -> Answer<()> {
        if self.age < if self.step == 100 { 54 } else { 9 } {
            return Ok(());
        }
        let h = self.session.head();
        #[cfg(studio24)]
        if self.step == 100 && std::env::var_os("N24_REOPEN").is_some() {
            if self.saved.is_none() && std::env::var_os("N24_DOCK_CHECK").is_some() {
                // Save the imported session as a temporary draft; never touch the fixture.
                self.queue.push_back("save".into());
                self.age = 0;
                return Ok(());
            }
            if self.saved.is_none()
                || waters(h).len() != 3
                || paths(h).len() != 1
                || !self
                    .civil
                    .owned
                    .iter()
                    .any(|&e| forge_engine::profiled_path_collider_present(w, e, paths(h)[0].id))
            {
                return Err("La scène enregistrée du contrôle est incomplète.".into());
            }
            self.checkpoint = Some(h.content_hash()?);
            self.terrain_stamp = Some(ground_hash(w)?);
            println!(
                "N24 reprise de la simulation sur la scène enregistrée {}",
                h.content_hash()?
            );
            self.step = 121;
            self.age = 0;
            web.evaluate_script("send('go 1');send('face6 180 53');send('zoom 2');tool('works')")
                .map_err(err)?;
            return Ok(());
        }
        let wet = waters(h);
        let paths = paths(h);
        let draft = self.civil.draft.as_ref();
        let check = |ok: bool, msg: &str| -> Answer<()> {
            if ok {
                Ok(())
            } else {
                Err(format!("N10 étape {} · {msg}", self.step - 100))
            }
        };
        if !wet.is_empty() {
            let ids = wet.iter().map(|r| r.id).collect::<Vec<_>>();
            check(
                forge_engine::authoring_water::ready(
                    w,
                    h.content_hash()?,
                    w.resource::<TerrainRuntimeState>()
                        .cache()
                        .source_document_hash,
                    &ids,
                ),
                "Eau non synchronisée",
            )?;
        }
        if self.step == 121
            || self.step
                == if cfg!(swim) {
                    134
                } else if cfg!(current) {
                    130
                } else {
                    127
                }
        {
            let doc = w.resource::<TerrainRuntimeState>().document();
            let (mut plants, ways, streams) =
                shapes::corridors(h, h.effective()?.1.ok_or("Végétation absente.")?);
            plants.revision = doc.revision;
            let key = forge_world::VegetationGenerationPlan::from_documents_with_waterways(
                doc, &plants, &ways, &streams,
            )
            .map_err(err)?
            .source_hash();
            if w.resource::<forge_engine::VegetationProjectionStats>()
                .vegetation_document_hash
                != key.to_string()
            {
                if self.age > 900 {
                    return Err("Végétation non synchronisée.".into());
                }
                return Ok(());
            }
        }
        #[cfg(simulation)]
        if self.step >= 121 {
            return self.check_demo(w, web, work);
        }
        let script = match self.step {
            100 => {
                check(
                    basin::contour(&[[0., 0.], [8., 8.], [0., 8.], [8., 0.]]).is_err(),
                    "Contour croisé accepté",
                )?;
                self.terrain_stamp = Some(ground_hash(w)?);
                r#"send('go 1');send('face6 180 53');send('zoom 2');tool('works');
            window.pick10=(id,name)=>{const el=$(id);el.value=state.works9.find(row=>row[2]===name)[0];el.dispatchEvent(new Event('change'))};
            window.write10=(name,width)=>{$('name9').value=name;if(width)$('width9').value=width;$('apply9').click()};
            $('lake9').click()"#
            }
            101 => {
                "commit([[.249,.344],[.284,.247],[.346,.234],[.411,.27],[.444,.359],[.424,.456],[.372,.486],[.33,.417],[.287,.465],[.241,.425]])"
            }
            102 => {
                check(
                    draft.is_some_and(|d| d.form.free && d.points.len() >= 6),
                    "Rive absente",
                )?;
                "write10('Lac des Saules')"
            }
            103 => {
                check(
                    wet.len() == 1
                        && basin::closed(&wet[0])
                        && self.terrain_stamp != Some(ground_hash(w)?),
                    "Bassin sans lit",
                )?;
                "pick10('saved9','Lac des Saules')"
            }
            104 => "order9('move9 0','|0.233 0.335')",
            105 => {
                let previous = wet[0].water.river.control_points[0];
                check(
                    draft.is_some_and(|d| {
                        d.form.free && d.points[0] != [previous.center_m.x, previous.center_m.z]
                    }),
                    "Rive immobile",
                )?;
                "$('depth9').value=1.8;$('apply9').click()"
            }
            106 => {
                check(
                    wet[0].water.river.control_points[0].bed_depth_m == 1.8,
                    "Profondeur absente",
                )?;
                "$('river9').click()"
            }
            107 => "commit([[.56,.86],[.54,.72],[.529,.59],[.534,.5],[.49,.409],[.443,.385]])",
            108 => "pick10('arrival10','Lac des Saules')",
            109 => {
                check(
                    draft.is_some_and(|d| {
                        d.form.outlet == Some(wet[0].id) && d.form.level.is_some()
                    }),
                    "Niveau du lac absent",
                )?;
                "write10('Les Aulnes',4.1)"
            }
            110 => {
                check(wet.len() == 2, "Rivière absente")?;
                "$('river9').click()"
            }
            111 => "commit([[.257,.804],[.351,.727],[.393,.635],[.451,.587],[.524,.563]])",
            112 => "pick10('arrival10','Les Aulnes')",
            113 => "write10('Le Ru clair',2.45)",
            114 => {
                check(wet.len() == 3, "Affluent absent")?;
                for r in shapes::network(h)
                    .iter()
                    .filter(|r| water_kind(r) == Kind::River)
                {
                    let cp = &r.water.river.control_points;
                    check(
                        cp[0].surface_width_m < 1.
                            && cp[cp.len() - 1].surface_width_m > cp[cp.len() / 2].surface_width_m
                            && cp.windows(2).all(|s| s[1].center_m.y <= s[0].center_m.y),
                        "Raccord ou profil invalide",
                    )?;
                    println!(
                        "N10 {} · {} sections · arrivée {} m",
                        r.water.name,
                        cp.len(),
                        cp[cp.len() - 1].center_m.y
                    );
                }
                "$('bridge9').click()"
            }
            115 => "commit([[.435,.769],[.477,.71],[.536,.657],[.602,.687],[.667,.766]])",
            116 => "write10('Passerelle du coude',2.7)",
            117 => {
                check(
                    paths.len() == 1
                        && paths[0].points.len() > 2
                        && shapes::paths_for_render(h)[0].points.len() > paths[0].points.len(),
                    "Courbe manquante",
                )?;
                "pick10('saved9','Passerelle du coude')"
            }
            118 => "order9('move9 1','|0.505 0.651')",
            119 => "write10('Passerelle du coude',3.1)",
            120 => {
                let p = paths.first().ok_or("Pont absent.")?;
                check(
                    p.width_m == 3.1
                        && self
                            .civil
                            .owned
                            .iter()
                            .any(|&e| forge_engine::profiled_path_collider_present(w, e, p.id)),
                    "Collision absente",
                )?;
                println!(
                    "N10 pont {} points, {} sections",
                    p.points.len(),
                    shapes::paths_for_render(h)[0].points.len()
                );
                self.checkpoint = Some(h.content_hash()?);
                self.terrain_stamp = Some(ground_hash(w)?);
                if cfg!(simulation) {
                    "$('save').click()"
                } else {
                    "$('save').click();pick10('saved9','Passerelle du coude')"
                }
            }
            121 => {
                check(self.saved.is_some(), "Sauvegarde absente")?;
                println!("N2 ready 0");
                ""
            }
            122 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "pick10('saved9','Lac des Saules')"
            }
            123 => "$('cut9').click()",
            124 => {
                check(
                    wet.len() == 2 && Some(ground_hash(w)?) != self.terrain_stamp,
                    "Creusement résiduel",
                )?;
                "$('undo').click()"
            }
            125 => {
                check(
                    wet.len() == 3 && Some(ground_hash(w)?) == self.terrain_stamp,
                    "Terrain non restauré",
                )?;
                "$('redo').click()"
            }
            126 => {
                check(wet.len() == 2, "Suppression non rétablie")?;
                "$('open').click();$('confirm').click()"
            }
            127 => {
                check(
                    Some(h.content_hash()?) == self.checkpoint
                        && Some(ground_hash(w)?) == self.terrain_stamp
                        && paths.len() == 1
                        && wet.len() == 3,
                    "Réouverture incomplète",
                )?;
                "pick10('saved9','Lac des Saules')"
            }
            128 => {
                check(
                    draft.is_some_and(|d| d.form.free && d.points.len() >= 6),
                    "Contour perdu",
                )?;
                for r in wet.iter().filter(|r| water_kind(r) == Kind::River) {
                    check(
                        Draft::load(h, r.id)?.form.outlet.is_some(),
                        "Arrivée perdue après réouverture",
                    )?
                }
                println!("N2 ready 1");
                ""
            }
            129 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('cancel9').click();$('close').click()"
            }
            _ => return Ok(()),
        };
        println!(
            "N10 étape {} · {} eaux · {} pont · {} commandes",
            self.step - 100,
            wet.len(),
            paths.len(),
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
