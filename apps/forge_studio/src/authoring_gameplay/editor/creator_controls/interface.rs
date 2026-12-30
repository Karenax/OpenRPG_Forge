include!("layout.rs");
// The interface is part of the zone document. It follows the ordinary revisioned
// preview/undo path even for a module that shares its gameplay rules.
#[component]
fn InterfaceControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    use forge_gameplay::{GameInterface, InterfaceStyle};
    let document = move || {
        state
            .get()
            .and_then(|s| s.zone_head)
            .and_then(|head| head.corrections.gameplay)
    };
    let form = RwSignal::new(GameInterface::default());
    const SCREENS: [&str; 34] = [
        "Exploration",
        "Inventaire et équipement",
        "Personnage",
        "Techniques",
        "Grimoire",
        "Journal",
        "Carte locale",
        "Dialogue",
        "Commerce",
        "Artisanat",
        "Alchimie",
        "Pause",
        "Sauvegardes",
        "Préférences",
        "Menu principal",
        "Identité et caractéristiques",
        "Compétences initiales",
        "Catalogue des compétences",
        "Talent initial",
        "Apparence",
        "Finalisation",
        "Catalogue des talents",
        "Progression",
        "Groupe",
        "Ordres",
        "Relations",
        "Combat",
        "Fouille",
        "Coffre",
        "Proposer un échange",
        "Recevoir une offre",
        "Campement",
        "Secours",
        "Factions",
    ];
    let selected = RwSignal::new(2u8);
    let design = move || form.with(|f| f.screen(selected.get()).cloned().unwrap_or_default());
    let emblem = move || {
        let tile = match selected.get() {
            2 | 28 => 0,
            3 | 20 | 24 | 33 => 12,
            4 | 25 | 27 => 4,
            5 | 19 | 22 => 5,
            6 | 13 | 18 | 23 => 2,
            7 | 17 => 3,
            8 | 16 | 21 | 26 | 30 | 31 => 14,
            9 | 34 => 9,
            10 => 8,
            11 => 7,
            12 | 15 => 10,
            29 => 6,
            32 => 11,
            _ => 1,
        };
        format!(
            "{}% {}%",
            f64::from(tile % 4) * 100. / 3.,
            f64::from(tile / 4) * 100. / 3.
        )
    };
    let label = move || SCREENS[usize::from(selected.get() - 1)];
    let notice = super::draft::bind(
        "editor.game_interface.1",
        move || {
            (
                "interface".into(),
                serde_json::to_value(document().map(|d| (d.area_id, d.game_interface().cloned())))
                    .unwrap_or_default(),
            )
        },
        vec![super::draft::Field::new(form)],
        move || {
            form.set(
                document()
                    .and_then(|d| d.game_interface().cloned())
                    .unwrap_or_default(),
            )
        },
    );
    let submit = notice.submitter(send);
    let issue = move || {
        document()
            .and_then(|d| form.get().validate(&d).err())
            .map(|e| e.to_string())
    };
    let apply = move |use_defaults: bool| {
        let config = (!use_defaults).then(|| form.get_untracked());
        submit.run(edit(state.get_untracked(), move |_, doc| {
            *doc = doc.with_game_interface(config).map_err(|e| e.to_string())?;
            Ok(())
        }));
    };
    view! {
        <details class="creator-configuration game-interface-editor">
            <summary>"Interface en jeu"</summary>
            <super::draft::DraftNotice notice=notice/>
            <fieldset disabled=move || busy.get() || state.get().is_none_or(|s|s.playtest_hash.is_some())>
                <legend>"Présentation des écrans"</legend>
                <label>"Écran à personnaliser"
                    <select prop:value=move || selected.get().to_string() on:change=move |e| {
                        if let Ok(id @ 1..=34)=event_target_value(&e).parse::<u8>(){selected.set(id);}
                    }>
                        {SCREENS.into_iter().enumerate().map(|(i,name)|view!{
                            <option value=(i+1).to_string()>{format!("{:02}   {name}",i+1)}</option>
                        }).collect_view()}
                    </select>
                </label>
                <LayoutBoard form=form screen=selected state=state names=SCREENS/>
                <div class="screen-sample" aria-label="Aperçu du titre">
                    <div class:marine-frame=move || design().show_art
                        class:open-book=move || design().show_art && matches!(selected.get(),5|6)
                        style:width=move || format!("{}%",f32::from(design().width_percent)*0.8)
                        style:color=move || {let [r,g,b]=design().accent;format!("rgb({r},{g},{b})")}>
                        <span class="screen-emblem" aria-hidden="true" style:background-position=emblem></span>
                        <strong>
                        {move || {let title=design().title;if title.trim().is_empty(){label().to_owned()}else{title}}}
                        </strong>
                    </div>
                </div>
                <label>"Titre"
                    <input type="text" maxlength="48" placeholder=label prop:value=move || design().title
                    on:input=move |e|form.update(|f| f.screens.entry(selected.get_untracked()).or_default().title=event_target_value(&e))/>
                </label>
                <label>"Couleur du titre"
                    <select prop:value=move || match design().accent{[119,224,210]=>"lagon",[255,244,215]=>"ivoire",[255,166,135]=>"corail",[241,202,135]=>"or",_=>"custom"}
                    on:change=move |e|form.update(|f| f.screens.entry(selected.get_untracked()).or_default().accent=match event_target_value(&e).as_str(){
                        "lagon"=>[119,224,210],"ivoire"=>[255,244,215],"corail"=>[255,166,135],_=>[241,202,135]})>
                        <option disabled value="custom">"Personnalisée"</option><option value="or">"Laiton"</option><option value="lagon">"Lagon"</option><option value="ivoire">"Ivoire"</option><option value="corail">"Corail"</option>
                    </select>
                </label>
                <label>"Teinte personnalisée"
                    <input type="color" prop:value=move ||{let [r,g,b]=design().accent;format!("#{r:02x}{g:02x}{b:02x}")}
                        on:input=move |e| {
                            if let Some(value)=event_target_value(&e).strip_prefix('#').and_then(|hex|u32::from_str_radix(hex,16).ok()){
                                let [_,r,g,b]=value.to_be_bytes();
                                form.update(|f| f.screens.entry(selected.get_untracked()).or_default().accent=[r,g,b]);
                            }
                        }/>
                </label>
                {move || design().accent.into_iter().max().is_some_and(|c|c<128).then(||view!{<p role="alert">"Choisissez une couleur plus claire pour le titre."</p>})}
                <label>{move ||format!("Largeur · {} %",design().width_percent)}
                    <input type="range" min="75" max="125" step="5" prop:value=move ||design().width_percent.to_string()
                        on:input=move |e| { if let Ok(width @ 75..=125)=event_target_value(&e).parse::<u8>(){
                            form.update(|f| f.screens.entry(selected.get_untracked()).or_default().width_percent=width);
                        } } />
                </label>
                <label><input type="checkbox" prop:checked=move ||design().show_art
                    on:change=move |e|form.update(|f| f.screens.entry(selected.get_untracked()).or_default().show_art=event_target_checked(&e))/>"Afficher les ornements"</label>
                <button type="button" disabled=move ||form.with(|f|!f.screens.contains_key(&selected.get()))
                    on:click=move |_|form.update(|f|{f.screens.remove(&selected.get_untracked());})>"Rétablir cet écran"</button>
            </fieldset>
            <fieldset disabled=move || busy.get() || state.get().is_none_or(|s|s.playtest_hash.is_some())>
                <legend>"Exploration"</legend>
                <label>"Palette"
                    <select prop:value=move || match form.get().style {
                        InterfaceStyle::Marine => "marine", InterfaceStyle::Forest => "forest", InterfaceStyle::Slate => "slate",
                    } on:change=move |e| form.update(|f| f.style = match event_target_value(&e).as_str() {
                        "forest" => InterfaceStyle::Forest, "slate" => InterfaceStyle::Slate, _ => InterfaceStyle::Marine,
                    })>
                        <option value="marine">"Marine et laiton"</option>
                        <option value="forest">"Forêt et ambre"</option>
                        <option value="slate">"Ardoise et argent"</option>
                    </select>
                </label>
                <label><input type="checkbox" prop:checked=move ||form.get().show_vitals
                    on:change=move |e|form.update(|f|f.show_vitals=event_target_checked(&e))/>"Vitalité et endurance"</label>
                <label><input type="checkbox" prop:checked=move ||form.get().show_tracker
                    on:change=move |e|form.update(|f|f.show_tracker=event_target_checked(&e))/>"Objectif suivi"</label>
                <label><input type="checkbox" prop:checked=move ||form.get().show_hints
                    on:change=move |e|form.update(|f|f.show_hints=event_target_checked(&e))/>"Aide des commandes"</label>
                <div class="game-interface-preview" aria-label="Aperçu du bandeau en jeu"
                    style:background-color=move ||match form.get().style {
                        InterfaceStyle::Marine=>"#092432", InterfaceStyle::Forest=>"#142d25", InterfaceStyle::Slate=>"#252934",
                    }>
                    {move || form.get().show_vitals.then_some(view!{<strong>"Vitalité 80 / 100 · Endurance 65 / 100"</strong>})}
                    {move || form.get().show_tracker.then_some(view!{<span>"Objectif suivi"</span>})}
                    {move || form.get().show_hints.then(|| format!("G · Interagir    {} · Sac    {} · Journal",form.get().shortcuts[0],form.get().shortcuts[2]))}
                </div>
                <details><summary>"Fiche du personnage"</summary>
                    <p>"La vitalité, l’endurance et le total de protection restent visibles."</p>
                    <label><input type="checkbox" prop:checked=move ||form.get().vital_percent
                        on:change=move |e|form.update(|f|f.vital_percent=event_target_checked(&e))/>"Afficher les jauges en pourcentage"</label>
                    {["Caractéristiques et points","Protection par équipement","Compétences","Talents","Effets et durée"].into_iter().enumerate().map(|(i,name)|view!{
                        <label><input type="checkbox" prop:checked=move ||form.get().sheet_groups[i]
                            on:change=move |e|form.update(|f|f.sheet_groups[i]=event_target_checked(&e)) />{name}</label>
                    }).collect_view()}
                </details>
                <details><summary>"Raccourcis du personnage"</summary>
                    {GameInterface::COMMANDS.into_iter().enumerate().map(|(i,name)| view!{
                        <label>{name}
                            <select prop:value=move ||form.get().shortcuts[i].to_string()
                                on:change=move |e| if let Some(key)=event_target_value(&e).chars().next() {
                                    form.update(|f|f.shortcuts[i]=key);
                                }>
                                {GameInterface::KEYS.into_iter().map(|key| view!{
                                    <option value=key.to_string()>{key.to_string()}</option>
                                }).collect_view()}
                            </select>
                        </label>
                    }).collect_view()}
                </details>
                <details><summary>"Ciblage en combat"</summary>
                    <label>"Distance de sélection (m)"
                        <input type="number" min="1" max="100" prop:value=move ||form.get().target_range_m.to_string()
                            on:change=move |e|form.update(|f|f.target_range_m=event_target_value(&e).parse().unwrap_or(0))/>
                    </label>
                    {["Cible suivante","Désélectionner","Attaquer"].into_iter().enumerate().map(|(i,name)|view!{
                        <label>{name}
                            <select prop:value=move ||form.get().combat_keys[i].to_string()
                                on:change=move |e|if let Some(key)=event_target_value(&e).chars().next(){
                                    form.update(|f|f.combat_keys[i]=key);
                                }>
                                {['T','X','F','H','Y'].into_iter().map(|key|view!{<option value=key.to_string()>{key.to_string()}</option>}).collect_view()}
                            </select>
                        </label>
                    }).collect_view()}
                    <p>"Maj inverse le sens de sélection. Alt et la molette parcourent les cibles visibles."</p>
                </details>
                <details><summary>"Apparence du personnage"</summary>
                    <p>"Les proportions modifient uniquement le modèle visible. Une variante sans réglage utilise les proportions de sa silhouette."</p>
                    {move || document().and_then(|d|d.creator?.character_creation).map(|profile|
                        profile.appearances.into_iter().map(|(shape,variants)|{
                            std::iter::once(String::new()).chain(variants).map(|variant|view!{
                                <AvatarFitControls form=form shape=shape.clone() variant=variant/>
                            }).collect_view()
                        }).collect_view().into_any()
                    ).unwrap_or_else(||view!{<p>"Définissez d’abord un profil de création."</p>}.into_any())}
                </details>
                <details><summary>"Modèles portés et attaches"</summary>
                    <p>"Choisissez un objet à ramasser doté d’un modèle statique. Indiquez le nom exact de l’os sur le personnage. Le modèle reste masqué si l’os est absent ou ambigu."</p>
                    {move ||document().map(|d|d.items.iter().filter(|item|item.equipment().is_some()).map(|item|{
                        let id=item.id;
                        let models=d.objects.iter().filter(|object|
                            matches!(&object.kind,forge_gameplay::ObjectKind::Pickup{item:key,..} if *key==id))
                            .map(|o|(o.id,o.name.clone())).collect::<Vec<_>>();
                        let allowed=models.clone();
                        let shapes=d.creator.as_ref().and_then(|c|c.character_creation.as_ref())
                            .map(|p|p.appearances.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
                        view!{
                            <details>
                                <summary>{item.name.clone()}</summary>
                                <label>"Modèle"
                                    <select prop:value=move ||form.get().attachments.get(&id).map(|a|a.pickup.to_string()).unwrap_or_default()
                                        on:change=move |e|{
                                            let value=event_target_value(&e);
                                            form.update(|f|if let Some((key,_))=allowed.iter().find(|(k,_)|k.to_string()==value){
                                                f.attachments.entry(id).or_insert_with(||forge_gameplay::EquipmentAttachment{
                                                    pickup:*key,joint:String::new(),offset_mm:[0;3],degrees:[0;3],scale_percent:100,silhouette:None
                                                }).pickup=*key;
                                            }else{f.attachments.remove(&id);});
                                        }>
                                        <option value="">"Sans modèle porté"</option>
                                        {models.into_iter().map(|(key,name)|view!{<option value=key.to_string()>{name}</option>}).collect_view()}
                                    </select>
                                </label>
                                <fieldset disabled=move ||!form.get().attachments.contains_key(&id)>
                                    <label>"Silhouette"
                                        <select prop:value=move ||form.get().attachments.get(&id).and_then(|a|a.silhouette.clone()).unwrap_or_default()
                                            on:change=move |e|form.update(|f|if let Some(a)=f.attachments.get_mut(&id){
                                                let key=event_target_value(&e);a.silhouette=(!key.is_empty()).then_some(key);
                                            })>
                                            <option value="">"Toutes les silhouettes"</option>
                                            {shapes.into_iter().map(|name|view!{<option value=name.clone()>{name.clone()}</option>}).collect_view()}
                                        </select>
                                    </label>
                                    <label>"Nom de l’os"
                                        <input maxlength="128" prop:value=move ||form.get().attachments.get(&id).map(|a|a.joint.clone()).unwrap_or_default()
                                            on:input=move |e|form.update(|f|if let Some(a)=f.attachments.get_mut(&id){a.joint=event_target_value(&e);})/>
                                    </label>
                                    <label>"Échelle (%)"
                                        <input type="number" min="1" max="1000" prop:value=move ||form.get().attachments.get(&id).map_or(100,|a|a.scale_percent).to_string()
                                            on:change=move |e|form.update(|f|if let Some(a)=f.attachments.get_mut(&id){a.scale_percent=event_target_value(&e).parse().unwrap_or(0);})/>
                                    </label>
                                    {["X","Y","Z"].into_iter().enumerate().map(|(i,axis)|view!{
                                        <label>{format!("Décalage {axis} (mm)")}
                                            <input type="number" min="-3000" max="3000" prop:value=move ||form.get().attachments.get(&id).map_or(0,|a|a.offset_mm[i]).to_string()
                                                on:change=move |e|form.update(|f|if let Some(a)=f.attachments.get_mut(&id){a.offset_mm[i]=event_target_value(&e).parse().unwrap_or(3001);})/>
                                        </label>
                                        <label>{format!("Rotation {axis} (°)")}
                                            <input type="number" min="-360" max="360" prop:value=move ||form.get().attachments.get(&id).map_or(0,|a|a.degrees[i]).to_string()
                                                on:change=move |e|form.update(|f|if let Some(a)=f.attachments.get_mut(&id){a.degrees[i]=event_target_value(&e).parse().unwrap_or(361);})/>
                                        </label>
                                    }).collect_view()}
                                </fieldset>
                            </details>
                        }
                    }).collect_view())}
                </details>
                <details><summary>"Carte et étages"</summary>
                    <label>"Rayon de découverte (m)"
                        <input type="number" min="1" max="250" step="1"
                            prop:value=move ||form.get().discovery_radius_m.to_string()
                            on:change=move |e|form.update(|f|f.discovery_radius_m=event_target_value(&e).parse().unwrap_or(0))/>
                    </label>
                    <p>"Un objectif suivi ne s’affiche sur la carte qu’après découverte du lieu."</p>
                    {move ||document().map(|d|d.quests.iter().map(|quest|{
                        let id=quest.id;
                        let choices=d.places.iter().map(|p| (p.id,p.name.clone())).collect::<Vec<_>>();
                        let destinations=choices.clone();
                        view!{<label>{quest.name.clone()}
                            <select prop:value=move ||form.get().objectives.get(&id).map(ToString::to_string).unwrap_or_default()
                                on:change=move |e| {
                                    let value=event_target_value(&e);
                                    form.update(|f|if let Some((place,_))=destinations.iter().find(|(k,_)|k.to_string()==value) {
                                        f.objectives.insert(id,*place);
                                    }else{f.objectives.remove(&id);});
                                }>
                                <option value="">"Sans repère"</option>
                                {choices.into_iter().map(|(key,name)|view!{<option value=key.to_string()>{name}</option>}).collect_view()}
                            </select>
                        </label>}
                    }).collect_view())}
                    {move ||document().map(|d|d.places.into_iter().map(|place|{
                        let id=place.id;
                        view!{<label>{place.name}
                            <input type="number" min="-99" max="99" step="1"
                                prop:value=move ||form.get().floors.get(&id).copied().unwrap_or_default().to_string()
                                on:change=move |e|form.update(|f|{
                                    let floor=event_target_value(&e).parse::<i16>().unwrap_or(100);
                                    if floor==0 { f.floors.remove(&id); } else { f.floors.insert(id,floor); }
                                })/>
                        </label>}
                    }).collect_view())}
                </details>
                {move ||document().and_then(|d| d.simulation.clone()).filter(|s|!s.abilities.is_empty()).map(|simulation|view!{
                    <details><summary>"Sorts du grimoire"</summary>
                        <p>"Les capacités non cochées restent dans les techniques."</p>
                        <label>"Emplacements de préparation (0 pour lancer directement)"
                            <input type="number" min="0" max="32" prop:value=move ||form.get().preparation_slots.to_string()
                                on:change=move |e|form.update(|f|f.preparation_slots=event_target_value(&e).parse().unwrap_or(33))/>
                        </label>
                        {simulation.abilities.into_iter().map(|ability|{
                            let id=ability.id;
                            view!{<label><input type="checkbox" prop:checked=move ||form.get().spells.contains(&id)
                                on:change=move |e|form.update(|f|{
                                    if event_target_checked(&e){ f.spells.insert(id); } else { f.spells.remove(&id); f.schools.remove(&id); }
                                })/>{ability.name}</label>
                            <label>"École de magie"
                                <input maxlength="96" disabled=move ||!form.get().spells.contains(&id)
                                    prop:value=move ||form.get().schools.get(&id).cloned().unwrap_or_default()
                                    on:input=move |e|form.update(|f|{
                                        let name=event_target_value(&e);
                                        if name.is_empty(){f.schools.remove(&id);}else{f.schools.insert(id,name);}
                                    })/>
                            </label>}
                        }).collect_view()}
                    </details>
                })}
                <p role="alert">{issue}</p>
                <button disabled=move ||issue().is_some() on:click=move |_|apply(false)>"Examiner l’interface"</button>
                <button on:click=move |_|form.set(GameInterface::default())>"Réinitialiser les champs"</button>
                <button disabled=move ||document().is_none_or(|d|d.game_interface().is_none())
                    on:click=move |_|apply(true)>"Examiner le retour aux réglages par défaut"</button>
            </fieldset>
        </details>
    }
}

#[component]
fn AvatarFitControls(
    form: RwSignal<forge_gameplay::GameInterface>,
    shape: String,
    variant: String,
) -> impl IntoView {
    let caption = if variant.is_empty() {
        format!("{shape} · Par défaut")
    } else {
        format!("{shape} · {variant}")
    };
    let read_shape = shape.clone();
    let read_key = variant.clone();
    let look = Signal::derive(move || {
        form.get()
            .looks
            .get(&read_shape)
            .and_then(|values| values.get(&read_key))
            .cloned()
            .unwrap_or_default()
    });
    let write = Callback::new(move |value: Option<forge_gameplay::AvatarFit>| {
        form.update(|f| {
            if let Some(value) = value {
                f.looks
                    .entry(shape.clone())
                    .or_default()
                    .insert(variant.clone(), value);
            } else if let Some(entries) = f.looks.get_mut(&shape) {
                entries.remove(&variant);
                if entries.is_empty() {
                    f.looks.remove(&shape);
                }
            }
        })
    });
    view! {
        <details>
            <summary>{caption}</summary>
            <label>"Taille (%)"
                <input type="number" min="75" max="125" prop:value=move ||look.get().height_percent.to_string()
                    on:change=move |e|{let mut v=look.get_untracked();v.height_percent=event_target_value(&e).parse().unwrap_or(0);write.run(Some(v));}/>
            </label>
            <label>"Carrure (%)"
                <input type="number" min="75" max="125" prop:value=move ||look.get().build_percent.to_string()
                    on:change=move |e|{let mut v=look.get_untracked();v.build_percent=event_target_value(&e).parse().unwrap_or(0);write.run(Some(v));}/>
            </label>
            <label>"Nom de la pièce à teinter"
                <input maxlength="128" placeholder="Sans teinte" prop:value=move ||look.get().mesh_name
                    on:input=move |e|{let mut v=look.get_untracked();v.mesh_name=event_target_value(&e);write.run(Some(v));}/>
            </label>
            <label>"Teinte"
                <input type="color" prop:value=move ||{let [r,g,b]=look.get().tint;format!("#{r:02x}{g:02x}{b:02x}")}
                    on:change=move |e|{
                        if let Some(value)=event_target_value(&e).strip_prefix('#').and_then(|s|u32::from_str_radix(s,16).ok()){
                            let [_,r,g,b]=value.to_be_bytes();
                            let mut v=look.get_untracked();v.tint=[r,g,b];write.run(Some(v));
                        }
                    }/>
            </label>
            <button on:click=move |_|write.run(None)>"Revenir au modèle de base"</button>
        </details>
    }
}
