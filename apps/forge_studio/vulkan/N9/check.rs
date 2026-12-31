//! One in-window workflow for all four features.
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
        let routes = paths(h);
        let wet = waters(h);
        let roads = routes.iter().filter(|p| p.profile.is_none()).count();
        let bridges = routes.len() - roads;
        let lakes = wet.iter().filter(|r| water_kind(r) == Kind::Lake).count();
        let rivers = wet.len() - lakes;
        let check = |ok: bool, msg: &str| -> Answer<()> {
            if ok {
                Ok(())
            } else {
                Err(format!("N9 étape {} · {msg}", self.step - 100))
            }
        };
        let draft = self.civil.draft.as_ref();
        let count = routes.len() + wet.len();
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
                "Eau ou terrain non synchronisés",
            )?;
        }
        let script = match self.step {
            100 => {
                self.terrain_stamp = Some(ground_hash(w)?);
                r#"send('go 1');send('face6 180 53');send('zoom 2');tool('works');
                window.choose9=kind=>{let row=state.works9.find(r=>r[1]===kind);$('saved9').value=row[0];$('saved9').dispatchEvent(new Event('change'))};
                window.write9=(name,width)=>{$('name9').value=name;$('width9').value=width;$('apply9').click()};
                $('road9').click()"#
            }
            101 => "commit([[.25,.78],[.33,.68],[.42,.61],[.495,.60]])",
            102 => {
                let d = draft.ok_or("Route absente.")?;
                let mut invalid = d.clone();
                invalid.points.truncate(1);
                check(
                    invalid.request(h, false).is_err() && count == 0,
                    "Tracé trop court accepté",
                )?;
                "write9('Route des saules',3.3)"
            }
            103 => {
                check(
                    roads == 1 && !self.civil.owned.is_empty(),
                    "Route non projetée",
                )?;
                "choose9('road')"
            }
            104 => "order9('move9 1','|0.34 0.695')",
            105 => {
                check(
                    draft.is_some_and(|d| {
                        d.points[1] != [routes[0].points[1].x_m, routes[0].points[1].z_m]
                    }),
                    "Point immobile",
                )?;
                "write9('Route des saules',3.6)"
            }
            106 => {
                check(routes[0].width_m == 3.6, "Largeur non modifiée")?;
                "$('river9').click()"
            }
            107 => "commit([[.51,.255],[.54,.4],[.555,.58],[.54,.72],[.58,.85]])",
            108 => "write9('Rivière des Aulnes',4.2)",
            109 => {
                check(
                    rivers == 1 && Some(ground_hash(w)?) != self.terrain_stamp,
                    "Rivière sans lit",
                )?;
                "choose9('river')"
            }
            110 => "$('flow9').value=1.1;$('depth9').value=1.7;write9('Rivière des Aulnes',4.8)",
            111 => {
                check(
                    wet[0].water.surface.flow_speed_mps == 1.1
                        && wet[0].water.river.control_points[0].bed_depth_m == 1.7,
                    "Courant ou profondeur perdus",
                )?;
                "$('lake9').click()"
            }
            112 => "commit([[.265,.39],[.405,.34]])",
            113 => "write9('Étang des roseaux',7)",
            114 => {
                check(lakes == 1, "Plan d’eau absent")?;
                "choose9('lake')"
            }
            115 => "write9('Étang des roseaux',8.5)",
            116 => {
                let lake = wet
                    .iter()
                    .find(|r| water_kind(r) == Kind::Lake)
                    .ok_or("Bassin absent.")?;
                let points = &lake.water.river.control_points;
                check(
                    points.iter().all(|p| p.center_m.y == points[0].center_m.y)
                        && points[points.len() / 2].surface_width_m == 8.5,
                    "Bassin non horizontal",
                )?;
                "$('bridge9').click()"
            }
            117 => "commit([[.49,.6],[.625,.59]])",
            118 => {
                check(draft.is_some_and(|d| d.length > 5.), "Portée insuffisante")?;
                "write9('Pont du moulin',3)"
            }
            119 => {
                check(bridges == 1, "Pont absent")?;
                "choose9('bridge')"
            }
            120 => {
                check(
                    draft.is_some_and(|d| d.id.is_some()),
                    "Pont non sélectionné",
                )?;
                "$('width9').value=3.5;order9('change9')"
            }
            121 => {
                let doc = w.resource::<TerrainRuntimeState>().document();
                let mut plants = h.effective()?.1.ok_or("Végétation absente.")?;
                plants.revision = doc.revision;
                let key = forge_world::VegetationGenerationPlan::from_documents_with_waterways(
                    doc, &plants, routes, wet,
                )
                .map_err(err)?
                .source_hash();
                if w.resource::<forge_engine::VegetationProjectionStats>()
                    .vegetation_document_hash
                    != key.to_string()
                {
                    if self.age > 900 {
                        return Err("Couloirs non synchronisés.".into());
                    }
                    return Ok(());
                }
                println!("N2 ready 0");
                ""
            }
            122 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "$('apply9').click()"
            }
            123 => {
                let b = routes
                    .iter()
                    .find(|p| p.profile.is_some())
                    .ok_or("Pont manquant.")?;
                check(
                    b.width_m == 3.5 && self.civil.owned.len() > 6,
                    "Tablier ou garde-corps absents",
                )?;
                check(
                    self.civil
                        .owned
                        .iter()
                        .any(|&e| forge_engine::profiled_path_collider_present(w, e, b.id)),
                    "Collision du pont non enregistrée",
                )?;
                self.checkpoint = Some(h.content_hash()?);
                self.terrain_stamp = Some(ground_hash(w)?);
                "$('save').click();choose9('lake')"
            }
            124 => {
                check(self.saved.is_some(), "Sauvegarde absente")?;
                "$('cut9').click()"
            }
            125 => {
                check(
                    lakes == 0 && Some(ground_hash(w)?) != self.terrain_stamp,
                    "Lit du bassin non retiré",
                )?;
                "$('undo').click()"
            }
            126 => {
                check(
                    lakes == 1 && Some(ground_hash(w)?) == self.terrain_stamp,
                    "Bassin non rétabli",
                )?;
                "$('redo').click()"
            }
            127 => {
                check(lakes == 0, "Suppression non rejouée")?;
                "$('open').click();$('confirm').click()"
            }
            128 => {
                check(
                    [roads, rivers, lakes, bridges] == [1; 4]
                        && Some(h.content_hash()?) == self.checkpoint
                        && Some(ground_hash(w)?) == self.terrain_stamp,
                    "Réouverture incomplète",
                )?;
                let stats = w.resource::<forge_engine::VegetationProjectionStats>();
                let doc = w.resource::<TerrainRuntimeState>().document();
                let mut plants = h.effective()?.1.ok_or("Végétation absente.")?;
                plants.revision = doc.revision;
                let key = forge_world::VegetationGenerationPlan::from_documents_with_waterways(
                    doc, &plants, routes, wet,
                )
                .map_err(err)?
                .source_hash();
                if stats.vegetation_document_hash != key.to_string() {
                    if self.age > 900 {
                        return Err("Les couloirs de végétation ne sont pas à jour.".into());
                    }
                    return Ok(());
                }
                println!("N9 eau, terrain, végétation, collision et réouverture vérifiés");
                "send('face6 164 44');send('zoom -1');choose9('river')"
            }
            129 => {
                println!("N2 ready 1");
                ""
            }
            130 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('cancel9').click();$('close').click()"
            }
            _ => return Ok(()),
        };
        println!(
            "N9 étape {} · {roads} route · {rivers} rivière · {lakes} bassin · {bridges} pont · {} commandes",
            self.step - 100,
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
