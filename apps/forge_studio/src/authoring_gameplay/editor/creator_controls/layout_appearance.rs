// Styles belong to the same draft as positioning. The renderer remains authoritative.
const MENU_SYMBOLS: [&str; 16] = [
    "➤", "✦", "⚓", "♟♟", "⚙", "⏻", "✧", "★", "✚", "◆", "❖", "☀", "☽", "⚔", "♛", "✉",
];
const MARINE_ICONS: [&str; 16] = [
    "Sac",
    "Boussole",
    "Livre",
    "Carte",
    "Épées",
    "Grimoire",
    "Coffre",
    "Potion",
    "Enclume",
    "Balance",
    "Navire",
    "Feu",
    "Bouclier",
    "Émeraude",
    "Lettre",
    "Sablier",
];

fn part_appearance(
    screen: RwSignal<u8>,
    current: impl Fn() -> CanvasPart + Copy + Send + Sync + 'static,
    value: impl Fn() -> forge_gameplay::ScreenPart + Copy + Send + Sync + 'static,
    change: impl Fn(forge_gameplay::ScreenPart) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    use forge_gameplay::ScreenPart;
    let literal =
        move || value().custom != 2 && ScreenPart::allows_caption(screen.get(), &current().id);
    let text = move || {
        literal()
            || matches!(
                current().kind,
                "title" | "caption" | "menu-caption" | "text" | "ink" | "readout"
            ) && !matches!(current().id.as_str(),"vitals"|"capacity"|"body" if matches!(screen.get(),2|5|6))
    };
    let icon = move || ScreenPart::allows_icon(screen.get(), &current().id);
    view! {
        <div class="part-appearance">
        <div class="part-pair">
        <label>"Rotation (°)"
            <input type="number" min="-180" max="180" step="1" prop:value=move ||value().rotation.to_string()
            on:change=move |e|{let mut p=value();let v=event_target_value(&e).parse::<i32>().unwrap_or(i32::from(p.rotation)).clamp(-180,180);p.rotation=v as i16;change(p);}/>
        </label>
        <label>"Opacité (%)"
            <input type="number" min="10" max="100" step="1" prop:value=move ||value().opacity.to_string()
            on:change=move |e|{let mut p=value();let v=event_target_value(&e).parse::<i32>().unwrap_or(i32::from(p.opacity)).clamp(10,100);p.opacity=v as u8;change(p);}/>
        </label>
        </div>
        <Show when=text>
        <label>"Police"
        <select prop:value=move ||value().font.to_string() on:change=move |e|{let mut p=value();p.font=event_target_value(&e).parse::<u8>().unwrap_or_default();change(p);}>
        <option value="0">"D’origine"</option><option value="1">"Sans empattement"</option><option value="2">"Avec empattements"</option><option value="3">"Chasse fixe"</option>
        </select></label>
        <div class="part-pair">
        <label>"Corps (%)"
            <input type="number" min="50" max="200" prop:value=move ||value().font_percent.to_string()
            on:change=move |e|{let mut p=value();let v=event_target_value(&e).parse::<i32>().unwrap_or(i32::from(p.font_percent)).clamp(50,200);p.font_percent=v as u16;change(p);}/>
        </label>
        <label class="part-shadow"><input type="checkbox" prop:checked=move ||value().shadow
           on:change=move |e|{let mut p=value();p.shadow=event_target_checked(&e);change(p);}/>"Ombre du texte"</label>
        </div>
        </Show>
        <Show when=literal>
        <label>"Libellé personnalisé"
        <input type="text" maxlength="80" placeholder="Texte d’origine" prop:value=move ||value().caption.unwrap_or_default()
         on:change=move |e|{let mut p=value();let v=event_target_value(&e);let v=v.trim();p.caption=if v.is_empty() && p.custom==1 {Some("Nouveau texte".into())} else {(!v.is_empty()).then(||v.to_owned())};change(p);}/>
        </label>
        <small>"Toutes les langues. Effacez pour rétablir le texte d’origine."</small>
        </Show>
        <Show when=icon>
        <div role="group" aria-label="Choisir une icône" class="part-atlas">
        {move || {
          let menu=screen.get()==15;
          (0u8..16).map(move |i|{
            let label=if menu {MENU_SYMBOLS[usize::from(i)]}else{MARINE_ICONS[usize::from(i)]};
            view!{
            <button type="button" aria-label=label title=label aria-pressed=move ||(value().icon==Some(i)).to_string()
             on:click=move |_|{let mut p=value();p.icon=Some(i);p.picture=None;p.source_name=None;change(p);}>
            <span aria-hidden="true" style=if menu {String::new()}else{marine_sprite(i)}>{if menu{label}else{""}}</span>
            </button>
            }
          }).collect_view()
        }}
        </div>
        <button type="button" disabled=move ||value().icon.is_none() on:click=move |_|{let mut p=value();p.icon=None;change(p);}>"Icône d’origine"</button>
        </Show>
        </div>
    }
}

fn marine_sprite(index: u8) -> String {
    format!(
        "background:url('nautical.png') {}% {}% / 400% 400% no-repeat;",
        f32::from(index % 4) * 100. / 3.,
        f32::from(index / 4) * 100. / 3.
    )
}
