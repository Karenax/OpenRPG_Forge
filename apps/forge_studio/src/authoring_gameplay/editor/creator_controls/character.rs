// Character rules use the same preview and history as other gameplay edits.
#[component]
fn CharacterCreationControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    let document = move || {
        state
            .get()
            .and_then(|s| s.zone_head)
            .and_then(|head| head.corrections.gameplay)
    };
    let form = RwSignal::new(None::<forge_gameplay::CharacterCreationProfile>);
    let new_attribute = RwSignal::new(String::new());
    let new_skill = RwSignal::new(String::new());
    let new_talent = RwSignal::new(String::new());
    let new_origin = RwSignal::new(String::new());
    let new_silhouette = RwSignal::new(String::new());
    let new_variant = RwSignal::new(String::new());
    let variant_silhouette = RwSignal::new(String::new());
    let selected_skill = RwSignal::new(String::new());
    let acquisition_threshold = RwSignal::new(String::new());
    let acquisition_id = RwSignal::new(String::new());
    let selected_talent = RwSignal::new(String::new());
    let selected_rank = RwSignal::new(1_usize);
    let requirement_skill = RwSignal::new(String::new());
    let requirement_value = RwSignal::new(String::new());
    let practice_score = RwSignal::new(1_u32);
    let reward_threshold = RwSignal::new(1_u32);
    let notice = super::draft::bind(
        "editor.character_creation.1",
        move || {
            (
                "character_creation".into(),
                serde_json::to_value(
                    document().and_then(|d| d.creator_configuration().character_creation),
                )
                .unwrap_or_default(),
            )
        },
        vec![super::draft::Field::new(form)],
        move || form.set(document().and_then(|d| d.creator_configuration().character_creation)),
    );
    let submit = notice.submitter(send);
    let issue = move || {
        form.get()
            .and_then(|profile| profile.validate().err())
            .map(|e| e.to_string())
    };
    view! {
        <details class="creator-configuration" id="actor-creation">
            <summary>"Création du personnage"</summary>
            <super::draft::DraftNotice notice=notice/>
            <fieldset disabled=move || busy.get() || document().is_none() || state.get().is_some_and(|s|s.playtest_hash.is_some())>
                <Show when=move || form.get().is_some() fallback=move || view! {
                    <p>"Aucun profil de création n’est configuré pour ce jeu."</p>
                    <button on:click=move |_| form.set(Some(forge_gameplay::CharacterCreationProfile {
                        version: 1,
                        attributes: [("caracteristique".into(), forge_gameplay::AttributeRule { minimum: 1, maximum: 10 })].into_iter().collect(),
                        attribute_budget: 1,
                        attribute_ceiling: 10,
                        origins: ["origine".into()].into_iter().collect(),
                        skills: Default::default(), primary_count: 0, secondary_count: 0,
                        primary_value: 0, secondary_value: 0, bonus_value: 0, movement_penalties:Default::default(),
                        initial_talent_points: 0, initial_milestones: 0,
                        practice: Default::default(), level_rewards: Default::default(), quest_practice: Default::default(), talents: Default::default(),
                        allow_deferred_talent: true,
                        appearances: [("silhouette".into(), Default::default())].into_iter().collect(),
                    }))>"Créer un profil personnalisable"</button>
                    <button on:click=move |_| form.set(Some(forge_gameplay::standard_character_profile()))>"Charger le profil de référence à compléter"</button>
                }>
                    <label>"Budget de caractéristiques"
                        <input type="number" min="0" prop:value=move ||form.get().map(|p|p.attribute_budget.to_string()).unwrap_or_default()
                            on:change=move |e| if let Ok(value)=event_target_value(&e).parse() { form.update(|p| if let Some(p)=p {p.attribute_budget=value}) }/>
                    </label>
                    <label>"Plafond des caractéristiques en progression"
                        <input type="number" min="1" prop:value=move ||form.get().map(|p|p.attribute_ceiling.to_string()).unwrap_or_default()
                            on:change=move |e| if let Ok(value)=event_target_value(&e).parse() {form.update(|p|if let Some(p)=p {p.attribute_ceiling=value})}/>
                    </label>
                    <label>"Compétences principales"
                        <input type="number" min="0" prop:value=move ||form.get().map(|p|p.primary_count.to_string()).unwrap_or_default()
                            on:change=move |e| if let Ok(value)=event_target_value(&e).parse() { form.update(|p| if let Some(p)=p {p.primary_count=value}) }/>
                    </label>
                    <label>"Compétences secondaires"
                        <input type="number" min="0" prop:value=move ||form.get().map(|p|p.secondary_count.to_string()).unwrap_or_default()
                            on:change=move |e| if let Ok(value)=event_target_value(&e).parse() { form.update(|p| if let Some(p)=p {p.secondary_count=value}) }/>
                    </label>
                    <label>"Valeur des principales"<input type="number" min="0" prop:value=move ||form.get().map(|p|p.primary_value.to_string()).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){form.update(|p|if let Some(p)=p {p.primary_value=v})}/></label>
                    <label>"Valeur des secondaires"<input type="number" min="0" prop:value=move ||form.get().map(|p|p.secondary_value.to_string()).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){form.update(|p|if let Some(p)=p {p.secondary_value=v})}/></label>
                    <label>"Bonus unique"<input type="number" min="0" prop:value=move ||form.get().map(|p|p.bonus_value.to_string()).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){form.update(|p|if let Some(p)=p {p.bonus_value=v})}/></label>
                    <label>"Points de talent initiaux"<input type="number" min="0" prop:value=move ||form.get().map(|p|p.initial_talent_points.to_string()).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){form.update(|p|if let Some(p)=p {p.initial_talent_points=v})}/></label>
                    <label>"Jalons initiaux"<input type="number" min="0" prop:value=move ||form.get().map(|p|p.initial_milestones.to_string()).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){form.update(|p|if let Some(p)=p {p.initial_milestones=v})}/></label>
                    <details><summary>"Pénalité de précision en mouvement"</summary>
                        <p>"Renseignez les pénalités de base utilisées par le jeu, en pourcentage. Le calcul du talent s’y applique ; la trajectoire de projectile reste à raccorder."</p>
                        <label>"Marche (%)"<input type="number" min="0" max="100" prop:value=move ||form.get().map(|p|(p.movement_penalties.walking/100).to_string()).unwrap_or_default() on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<u32>(){form.update(|p|if let Some(p)=p {p.movement_penalties.walking=v.saturating_mul(100)})}} /></label>
                        <label>"Déplacement latéral (%)"<input type="number" min="0" max="100" prop:value=move ||form.get().map(|p|(p.movement_penalties.lateral/100).to_string()).unwrap_or_default() on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<u32>(){form.update(|p|if let Some(p)=p {p.movement_penalties.lateral=v.saturating_mul(100)})}} /></label>
                        <label>"Sprint (%)"<input type="number" min="0" max="100" prop:value=move ||form.get().map(|p|(p.movement_penalties.sprint/100).to_string()).unwrap_or_default() on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<u32>(){form.update(|p|if let Some(p)=p {p.movement_penalties.sprint=v.saturating_mul(100)})}} /></label>
                    </details>
                    <label><input type="checkbox" prop:checked=move ||form.get().is_some_and(|p|p.allow_deferred_talent)
                        on:change=move |e|form.update(|p|if let Some(p)=p {p.allow_deferred_talent=event_target_checked(&e)})/>"Autoriser le choix du talent plus tard"</label>
                    <details><summary>"Caractéristiques"</summary>
                        {move ||form.get().map(|p|p.attributes.into_iter().map(|(id,rule)| {
                            let minimum_id=id.clone(); let maximum_id=id.clone(); let remove_id=id.clone();
                            view! {<div><strong>{id}</strong>
                                <label>"Minimum"<input type="number" min="0" prop:value=rule.minimum.to_string() on:change=move |e|if let Ok(value)=event_target_value(&e).parse(){form.update(|p|if let Some(rule)=p.as_mut().and_then(|p|p.attributes.get_mut(&minimum_id)){rule.minimum=value})}/></label>
                                <label>"Maximum"<input type="number" min="0" prop:value=rule.maximum.to_string() on:change=move |e|if let Ok(value)=event_target_value(&e).parse(){form.update(|p|if let Some(rule)=p.as_mut().and_then(|p|p.attributes.get_mut(&maximum_id)){rule.maximum=value})}/></label>
                                <button on:click=move |_|form.update(|p|if let Some(p)=p {p.attributes.remove(&remove_id);})>"Retirer"</button>
                            </div>}
                        }).collect_view())}
                        <label>"Identifiant de la caractéristique"<input prop:value=move ||new_attribute.get() on:input=move |e|new_attribute.set(event_target_value(&e))/></label>
                        <button on:click=move |_| {let id=new_attribute.get_untracked().trim().to_owned(); if !id.is_empty(){form.update(|p|if let Some(p)=p {p.attributes.entry(id).or_insert(forge_gameplay::AttributeRule{minimum:0,maximum:10});}); new_attribute.set(String::new());}}>"Ajouter"</button>
                    </details>
                    <details><summary>"Origines et silhouettes"</summary>
                        {move ||form.get().map(|p|p.origins.into_iter().map(|origin|{let id=origin.clone();view!{<p>{origin}<button on:click=move |_|form.update(|p|if let Some(p)=p {p.origins.remove(&id);})>"Retirer"</button></p>}}).collect_view())}
                        <label>"Nouvelle origine"<input prop:value=move ||new_origin.get() on:input=move |e|new_origin.set(event_target_value(&e))/></label>
                        <button on:click=move |_| {let id=new_origin.get_untracked().trim().to_owned(); if !id.is_empty(){form.update(|p|if let Some(p)=p {p.origins.insert(id);});new_origin.set(String::new());}}>"Ajouter l’origine"</button>
                        {move ||form.get().map(|p|p.appearances.into_keys().map(|silhouette|{let id=silhouette.clone();view!{<p>{silhouette}<button on:click=move |_|form.update(|p|if let Some(p)=p {p.appearances.remove(&id);})>"Retirer"</button></p>}}).collect_view())}
                        <label>"Nouvelle silhouette"<input prop:value=move ||new_silhouette.get() on:input=move |e|new_silhouette.set(event_target_value(&e))/></label>
                        <button on:click=move |_| {let id=new_silhouette.get_untracked().trim().to_owned(); if !id.is_empty(){form.update(|p|if let Some(p)=p {p.appearances.entry(id).or_default();});new_silhouette.set(String::new());}}>"Ajouter la silhouette"</button>
                        <label>"Silhouette concernée"<select prop:value=move ||variant_silhouette.get() on:change=move |e|variant_silhouette.set(event_target_value(&e))>
                            <option value="">"Choisir"</option>{move ||form.get().map(|p|p.appearances.into_keys().map(|id|view!{<option value=id.clone()>{id.clone()}</option>}).collect_view())}
                        </select></label>
                        <label>"Identifiant de variante compatible"<input prop:value=move ||new_variant.get() on:input=move |e|new_variant.set(event_target_value(&e))/></label>
                        <button on:click=move |_|{let silhouette=variant_silhouette.get_untracked();let variant=new_variant.get_untracked().trim().to_owned();if !variant.is_empty(){form.update(|p|if let Some(choices)=p.as_mut().and_then(|p|p.appearances.get_mut(&silhouette)){choices.insert(variant);});new_variant.set(String::new());}}>"Ajouter la variante"</button>
                        <p>{move ||form.get().and_then(|p|p.appearances.get(&variant_silhouette.get()).cloned()).map(|v|format!("Variantes : {}",v.into_iter().collect::<Vec<_>>().join(", ")))}</p>
                    </details>
                    <details><summary>"Catalogue des compétences"</summary>
                        {move ||form.get().map(|p|p.skills.into_iter().map(|(id,skill)| {
                            let name_id=id.clone(); let family_id=id.clone(); let remove_id=id.clone();
                            let attributes_id=id.clone();
                            view! {<details><summary>{id}</summary>
                                <label>"Nom"<input prop:value=skill.name on:change=move |e| {let value=event_target_value(&e); form.update(|p|if let Some(skill)=p.as_mut().and_then(|p|p.skills.get_mut(&name_id)){skill.name=value})}/></label>
                                <label>"Domaine"<input prop:value=skill.family on:change=move |e| {let value=event_target_value(&e); form.update(|p|if let Some(skill)=p.as_mut().and_then(|p|p.skills.get_mut(&family_id)){skill.family=value})}/></label>
                                <span>"Caractéristiques associées"</span>
                                {move ||form.get().map(|p|p.attributes.into_keys().map(|attribute| {
                                    let checked_id=attributes_id.clone();let change_id=attributes_id.clone();let lookup=attribute.clone();let label=attribute.clone();
                                    view!{<label><input type="checkbox" prop:checked=move ||form.get().and_then(|p|p.skills.get(&checked_id).map(|s|s.attributes.contains(&lookup))).unwrap_or(false)
                                        on:change=move |e|{let checked=event_target_checked(&e);form.update(|p|if let Some(skill)=p.as_mut().and_then(|p|p.skills.get_mut(&change_id)){if checked {skill.attributes.insert(attribute.clone());}else{skill.attributes.remove(&attribute);}})}/>{label}</label>}
                                }).collect_view())}
                                <p>{format!("Acquis par seuil : {:?}",skill.acquisitions)}</p>
                                <button on:click=move |_|form.update(|p|if let Some(p)=p {p.skills.remove(&remove_id);})>"Retirer"</button>
                            </details>}
                        }).collect_view())}
                        <label>"Identifiant de compétence"<input prop:value=move ||new_skill.get() on:input=move |e|new_skill.set(event_target_value(&e))/></label>
                        <button on:click=move |_| {let id=new_skill.get_untracked().trim().to_owned(); if !id.is_empty(){form.update(|p|if let Some(p)=p {p.skills.entry(id.clone()).or_insert(forge_gameplay::SkillRule{name:id,family:String::new(),attributes:Default::default(),acquisitions:Default::default()});});new_skill.set(String::new());}}>"Ajouter la compétence"</button>
                        <label>"Compétence de l’acquis"<select prop:value=move ||selected_skill.get() on:change=move |e|selected_skill.set(event_target_value(&e))><option value="">"Choisir"</option>{move ||form.get().map(|p|p.skills.into_iter().map(|(id,skill)|view!{<option value=id>{skill.name}</option>}).collect_view())}</select></label>
                        <label>"Seuil"<input type="number" min="1" prop:value=move ||acquisition_threshold.get() on:input=move |e|acquisition_threshold.set(event_target_value(&e))/></label>
                        <label>"Identifiant de l’acquis"<input prop:value=move ||acquisition_id.get() on:input=move |e|acquisition_id.set(event_target_value(&e))/></label>
                        <button on:click=move |_|{let skill=selected_skill.get_untracked();let name=acquisition_id.get_untracked().trim().to_owned();if let Ok(threshold)=acquisition_threshold.get_untracked().parse::<u32>() {if threshold>0 && !name.is_empty(){form.update(|p|if let Some(rule)=p.as_mut().and_then(|p|p.skills.get_mut(&skill)){rule.acquisitions.insert(threshold,name);});}}}>"Définir l’acquis"</button>
                        <button on:click=move |_|{let skill=selected_skill.get_untracked();if let Ok(threshold)=acquisition_threshold.get_untracked().parse::<u32>() {form.update(|p|if let Some(rule)=p.as_mut().and_then(|p|p.skills.get_mut(&skill)){rule.acquisitions.remove(&threshold);});}}>"Retirer l’acquis à ce seuil"</button>
                    </details>
                    <details><summary>"Catalogue des talents"</summary>
                        {move ||form.get().map(|p|p.talents.into_iter().map(|(id,talent)| {
                            let name_id=id.clone(); let family_id=id.clone(); let remove_id=id.clone();
                            let ranks=talent.ranks;
                            let rank_id=id.clone();
                            view! {<details><summary>{id}</summary>
                                <label>"Nom"<input prop:value=talent.name on:change=move |e| {let value=event_target_value(&e);form.update(|p|if let Some(t)=p.as_mut().and_then(|p|p.talents.get_mut(&name_id)){t.name=value})}/></label>
                                <label>"Domaine"<input prop:value=talent.family on:change=move |e| {let value=event_target_value(&e);form.update(|p|if let Some(t)=p.as_mut().and_then(|p|p.talents.get_mut(&family_id)){t.family=value})}/></label>
                                {ranks.into_iter().enumerate().map(|(index,rank)| {
                                    let cost_id=rank_id.clone();let description_id=rank_id.clone();
                                    view! {<fieldset><legend>{format!("Rang {}",index+1)}</legend>
                                        <label>"Coût"<input type="number" min="1" prop:value=rank.cost.to_string() on:change=move |e|if let Ok(value)=event_target_value(&e).parse(){form.update(|p|if let Some(rank)=p.as_mut().and_then(|p|p.talents.get_mut(&cost_id)).and_then(|t|t.ranks.get_mut(index)){rank.cost=value})}/></label>
                                        <label>"Effet et limites"<textarea prop:value=rank.description on:change=move |e|{let value=event_target_value(&e);form.update(|p|if let Some(rank)=p.as_mut().and_then(|p|p.talents.get_mut(&description_id)).and_then(|t|t.ranks.get_mut(index)){rank.description=value})}/></label>
                                        <p>{format!("Compétences requises : {:?} ; caractéristiques requises : {:?}",rank.skills,rank.attributes)}</p>
                                        <p>{if rank.unresolved_requirements.is_empty(){String::new()}else{format!("Indisponible : {}",rank.unresolved_requirements.join(", "))}}</p>
                                    </fieldset>}
                                }).collect_view()}
                                <button on:click=move |_|form.update(|p|if let Some(p)=p {p.talents.remove(&remove_id);})>"Retirer"</button>
                            </details>}
                        }).collect_view())}
                        <label>"Identifiant de talent"<input prop:value=move ||new_talent.get() on:input=move |e|new_talent.set(event_target_value(&e))/></label>
                        <button on:click=move |_| {let id=new_talent.get_untracked().trim().to_owned(); if !id.is_empty(){form.update(|p|if let Some(p)=p {p.talents.entry(id.clone()).or_insert(forge_gameplay::TalentRule{name:id,family:String::new(),ranks:vec![forge_gameplay::TalentRankRule{cost:1,skills:Default::default(),attributes:Default::default(),talents:Default::default(),knowledge:Default::default(),doctrines:Default::default(),description:String::new(),unresolved_requirements:vec!["Conditions et effets à définir".into()],effect:None}]});});new_talent.set(String::new());}}>"Ajouter le talent"</button>
                        <label>"Talent à configurer"<select prop:value=move ||selected_talent.get() on:change=move |e|selected_talent.set(event_target_value(&e))><option value="">"Choisir"</option>{move ||form.get().map(|p|p.talents.into_iter().map(|(id,t)|view!{<option value=id>{t.name}</option>}).collect_view())}</select></label>
                        <label>"Rang"<input type="number" min="1" prop:value=move ||selected_rank.get().to_string() on:change=move |e|{if let Ok(rank)=event_target_value(&e).parse::<usize>(){selected_rank.set(rank.max(1))}} /></label>
                        <label>"Compétence requise"<select prop:value=move ||requirement_skill.get() on:change=move |e|requirement_skill.set(event_target_value(&e))><option value="">"Choisir"</option>{move ||form.get().map(|p|p.skills.into_iter().map(|(id,skill)|view!{<option value=id>{skill.name}</option>}).collect_view())}</select></label>
                        <label>"Score minimum"<input type="number" min="1" prop:value=move ||requirement_value.get() on:input=move |e|requirement_value.set(event_target_value(&e))/></label>
                        <button on:click=move |_|{let talent=selected_talent.get_untracked();let skill=requirement_skill.get_untracked();let index=selected_rank.get_untracked().saturating_sub(1);if !skill.is_empty(){if let Ok(value)=requirement_value.get_untracked().parse::<u32>(){form.update(|p|if let Some(rank)=p.as_mut().and_then(|p|p.talents.get_mut(&talent)).and_then(|t|t.ranks.get_mut(index)){rank.skills.insert(skill,value);});}}}>"Définir le prérequis"</button>
                        <button on:click=move |_|{let talent=selected_talent.get_untracked();let skill=requirement_skill.get_untracked();let index=selected_rank.get_untracked().saturating_sub(1);form.update(|p|if let Some(rank)=p.as_mut().and_then(|p|p.talents.get_mut(&talent)).and_then(|t|t.ranks.get_mut(index)){rank.skills.remove(&skill);});}>"Retirer ce prérequis"</button>
                        <p>"Les effets non raccordés au moteur restent indisponibles, même lorsque leurs seuils sont remplis."</p>
                    </details>
                    <details><summary>"Apprentissage par les quêtes"</summary>
                        <p>"Une quête sélectionnée rapporte ses traces une seule fois au personnage qui l’achève. Ne renseignez une difficulté que si cette quête comprend une épreuve de cette difficulté."</p>
                        {move ||document().map(|d|d.quests.into_iter().map(|quest| {
                            let id=quest.id;
                            view! {<div>
                                <strong>{quest.name}</strong>
                                <label>"Compétence"
                                    <select prop:value=move ||form.get().and_then(|p|p.quest_practice.get(&id).map(|rule|rule.skill.clone())).unwrap_or_default()
                                        on:change=move |e| {let skill=event_target_value(&e); form.update(|p|if let Some(p)=p {
                                            if skill.is_empty(){p.quest_practice.remove(&id);} else {p.quest_practice.entry(id).and_modify(|rule|rule.skill=skill.clone()).or_insert(forge_gameplay::QuestPracticeRule{skill,traces:1,difficulty:None});}
                                        })}>
                                        <option value="">"Aucun apprentissage"</option>
                                        {move ||form.get().map(|p|p.skills.into_iter().map(|(id,skill)|view!{<option value=id>{skill.name}</option>}).collect_view())}
                                    </select>
                                </label>
                                <label>"Traces (1 à 5)"<input type="number" min="1" max="5"
                                    prop:value=move ||form.get().and_then(|p|p.quest_practice.get(&id).map(|rule|rule.traces.to_string())).unwrap_or_default()
                                    on:change=move |e|if let Ok(value)=event_target_value(&e).parse(){form.update(|p|if let Some(rule)=p.as_mut().and_then(|p|p.quest_practice.get_mut(&id)){rule.traces=value})}/></label>
                                <label>"Difficulté de l’épreuve, si applicable"<input type="number" min="1"
                                    prop:value=move ||form.get().and_then(|p|p.quest_practice.get(&id).and_then(|rule|rule.difficulty)).map(|d|d.to_string()).unwrap_or_default()
                                    on:change=move |e|{let value=event_target_value(&e).parse::<u32>().ok();form.update(|p|if let Some(rule)=p.as_mut().and_then(|p|p.quest_practice.get_mut(&id)){rule.difficulty=value})}/></label>
                            </div>}
                        }).collect_view())}
                    </details>
                    <details><summary>"Barème de progression"</summary>
                        <label>"Score visé"<input type="number" min="1" prop:value=move ||practice_score.get().to_string() on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<u32>() {practice_score.set(v.max(1))}} /></label>
                        <button on:click=move |_|{let score=practice_score.get_untracked();form.update(|p|if let Some(p)=p {p.practice.entry(score).or_insert(forge_gameplay::PracticeStep{traces:1,minimum_difficulty:None,milestones:0});});}>"Définir ce score"</button>
                        <label>"Traces nécessaires"<input type="number" min="1" prop:value=move ||form.get().and_then(|p|p.practice.get(&practice_score.get()).map(|s|s.traces.to_string())).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){let score=practice_score.get_untracked();form.update(|p|if let Some(s)=p.as_mut().and_then(|p|p.practice.get_mut(&score)){s.traces=v})}/></label>
                        <label>"Difficulté de l’épreuve, si nécessaire"<input type="number" min="1" prop:value=move ||form.get().and_then(|p|p.practice.get(&practice_score.get()).and_then(|s|s.minimum_difficulty)).map(|v|v.to_string()).unwrap_or_default() on:change=move |e|{let v=event_target_value(&e).parse().ok();let score=practice_score.get_untracked();form.update(|p|if let Some(s)=p.as_mut().and_then(|p|p.practice.get_mut(&score)){s.minimum_difficulty=v})}/></label>
                        <label>"Jalons accordés"<input type="number" min="0" prop:value=move ||form.get().and_then(|p|p.practice.get(&practice_score.get()).map(|s|s.milestones.to_string())).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){let score=practice_score.get_untracked();form.update(|p|if let Some(s)=p.as_mut().and_then(|p|p.practice.get_mut(&score)){s.milestones=v})}/></label>
                        <label>"Seuil de jalons"<input type="number" min="1" prop:value=move ||reward_threshold.get().to_string() on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<u32>(){reward_threshold.set(v.max(1))}} /></label>
                        <button on:click=move |_|{let threshold=reward_threshold.get_untracked();form.update(|p|if let Some(p)=p {p.level_rewards.entry(threshold).or_insert(forge_gameplay::LevelReward{talent_points:0,attribute_points:0});});}>"Définir ce seuil"</button>
                        <label>"Points de talent"<input type="number" min="0" prop:value=move ||form.get().and_then(|p|p.level_rewards.get(&reward_threshold.get()).map(|r|r.talent_points.to_string())).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){let threshold=reward_threshold.get_untracked();form.update(|p|if let Some(r)=p.as_mut().and_then(|p|p.level_rewards.get_mut(&threshold)){r.talent_points=v})}/></label>
                        <label>"Points de caractéristique"<input type="number" min="0" prop:value=move ||form.get().and_then(|p|p.level_rewards.get(&reward_threshold.get()).map(|r|r.attribute_points.to_string())).unwrap_or_default() on:change=move |e|if let Ok(v)=event_target_value(&e).parse(){let threshold=reward_threshold.get_untracked();form.update(|p|if let Some(r)=p.as_mut().and_then(|p|p.level_rewards.get_mut(&threshold)){r.attribute_points=v})}/></label>
                    </details>
                    <p>{move || form.get().map(|p|format!("{} caractéristiques · {} compétences · {} talents · {} silhouettes",p.attributes.len(),p.skills.len(),p.talents.len(),p.appearances.len()))}</p>
                    <p role="alert">{issue}</p>
                    <button disabled=move ||issue().is_some() on:click=move |_| {
                        let profile=form.get_untracked();
                        submit.run(edit(state.get_untracked(), move |_, doc| {
                            let mut config=doc.creator_configuration();
                            config.character_creation=profile;
                            *doc=doc.with_creator_configuration(config).map_err(|e|e.to_string())?;
                            Ok(())
                        }));
                    }>"Examiner les règles"</button>
                </Show>
            </fieldset>
        </details>
    }
}
