#[component]
fn ReputationControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    use forge_gameplay::{REPUTATION_AXES, ReputationProfile};
    let document = move || {
        state
            .get()
            .and_then(|s| s.zone_head)
            .and_then(|head| head.corrections.gameplay)
    };
    let form = RwSignal::new(ReputationProfile::default());
    let notice = super::draft::bind(
        "editor.reputation.1",
        move || {
            (
                "reputation".into(),
                serde_json::to_value(
                    document()
                        .map(|d| (d.area_id, d.factions, d.creator.and_then(|c| c.reputation))),
                )
                .unwrap_or_default(),
            )
        },
        vec![super::draft::Field::new(form)],
        move || {
            form.set(
                document()
                    .and_then(|d| d.creator?.reputation)
                    .unwrap_or_default(),
            )
        },
    );
    let submit = notice.submitter(send);
    let issue = move || {
        document()
            .and_then(|doc| form.get().validate(&doc).err())
            .map(|e| e.to_string())
    };
    let apply = move |_| {
        let rules = form.get_untracked();
        submit.run(edit(state.get_untracked(), move |_, doc| {
            let mut config = doc.creator_configuration();
            config.reputation = (!rules.public.is_empty()).then_some(rules);
            *doc = doc
                .with_creator_configuration(config)
                .map_err(|e| e.to_string())?;
            Ok(())
        }));
    };
    view! {
        <details class="creator-configuration game-interface-editor">
            <summary>"Réputation et signalements"</summary>
            <super::draft::DraftNotice notice=notice/>
            <fieldset disabled=move ||busy.get() ||state.get().is_none_or(|s|s.playtest_hash.is_some())>
                <legend>"Informations publiques"</legend>
                <p>"Laissez la valeur initiale vide pour masquer un axe. Une agression observée compte une fois par faction, quel que soit le nombre de témoins."</p>
                {move ||document().and_then(|doc|doc.factions).map_or_else(
                    ||view!{<p>"Créez une faction pour régler ses réactions."</p>}.into_any(),
                    |definitions|definitions.factions.into_iter().map(|faction|{
                        let id=faction.id;
                        view!{
                            <details>
                                <summary>{faction.name}</summary>
                                <label><input type="checkbox" prop:checked=move ||form.get().public.contains_key(&id)
                                    on:change=move |e|form.update(|f|if event_target_checked(&e){
                                        f.public.entry(id).or_default();
                                    }else{f.public.remove(&id);})/>"Visible dans le journal des factions"</label>
                                <fieldset disabled=move ||!form.get().public.contains_key(&id)>
                                    <label>"Délai du signalement en secondes"
                                        <input type="number" min="0" max="86400"
                                            prop:value=move ||form.get().public.get(&id).map_or(0,|r|r.delay_seconds).to_string()
                                            on:change=move |e|form.update(|f|f.public.entry(id).or_default().delay_seconds=event_target_value(&e).parse().unwrap_or(86401))/>
                                    </label>
                                    {REPUTATION_AXES.into_iter().enumerate().map(|(i,name)|view!{
                                        <fieldset>
                                            <legend>{name}</legend>
                                            <label>"Valeur initiale"
                                                <input type="number" min="-100" max="100" placeholder="Inconnue"
                                                    prop:value=move ||form.get().public.get(&id).and_then(|r|r.initial[i]).map(|v|v.to_string()).unwrap_or_default()
                                                    on:change=move |e|form.update(|f|{
                                                        let text=event_target_value(&e);
                                                        f.public.entry(id).or_default().initial[i]=(!text.is_empty()).then(||text.parse().unwrap_or(101));
                                                    })/>
                                            </label>
                                            <label>"Variation par agression signalée"
                                                <input type="number" min="-100" max="100"
                                                    prop:value=move ||form.get().public.get(&id).map_or(0,|r|r.assault[i]).to_string()
                                                    on:change=move |e|form.update(|f|f.public.entry(id).or_default().assault[i]=event_target_value(&e).parse().unwrap_or(101))/>
                                            </label>
                                        </fieldset>
                                    }).collect_view()}
                                </fieldset>
                            </details>
                        }
                    }).collect_view().into_any()
                )}
                <p role="alert">{issue}</p>
                <button disabled=move ||issue().is_some() on:click=apply>"Examiner les réactions"</button>
            </fieldset>
        </details>
    }
}
