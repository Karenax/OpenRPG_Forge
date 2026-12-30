// Decorative layers share the command, validation and undo path of the screen.
use forge_gameplay::ScreenPart as LayerStyle;
const FREE_PREFIX: &str = "custom-";

fn layer_list(out: &mut Vec<CanvasPart>, design: Option<&forge_gameplay::ScreenDesign>) {
    let Some(design) = design else {
        return;
    };
    for (id, p) in &design.parts {
        if p.custom == 0 {
            continue;
        }
        let is_text = p.custom == 1;
        let name = if is_text {
            p.caption.as_deref().unwrap_or("Texte")
        } else {
            p.source_name.as_deref().unwrap_or("Image")
        };
        let (w, h) = if is_text {
            (260, 42)
        } else {
            let width = p
                .picture
                .as_ref()
                .and_then(|_| p.picture_bytes())
                .and_then(|v| {
                    let dim = v.get(16..24)?;
                    let a = u32::from_be_bytes(dim[..4].try_into().ok()?);
                    let b = u32::from_be_bytes(dim[4..].try_into().ok()?);
                    i16::try_from((a.saturating_mul(62) / b.max(1)).clamp(1, 2000)).ok()
                })
                .unwrap_or(62);
            (width, 111)
        };
        out.push(CanvasPart {
            id: id.clone(),
            label: format!("{} · {}", name, id.trim_start_matches(FREE_PREFIX)),
            rect: [500 - w / 2, 500 - h / 2, w, h],
            kind: if is_text { "free-text" } else { "free-image" },
        });
    }
}

// One edit moves all members by the same delta. Never change their relative order,
// captions, commands or sizes. A built-in ancestor already moves its own children.
fn write_layer(
    form: &mut forge_gameplay::GameInterface,
    screen: u8,
    id: &str,
    mut next: LayerStyle,
) {
    let d = form.screens.entry(screen).or_default();
    if let Some(old) = d.parts.get(id) {
        if old.group != 0 && old.group == next.group && old.offset != next.offset {
            let g = old.group;
            let mut delta = [
                next.offset[0] - old.offset[0],
                next.offset[1] - old.offset[1],
            ];
            for part in d.parts.values().filter(|v| v.group == g) {
                for (i, n) in delta.iter_mut().enumerate() {
                    *n = (*n).clamp(-1000 - part.offset[i], 1000 - part.offset[i]);
                }
            }
            next.offset = [old.offset[0] + delta[0], old.offset[1] + delta[1]];
            for part in d.parts.values_mut().filter(|v| v.group == g) {
                part.offset[0] += delta[0];
                part.offset[1] += delta[1];
            }
        }
    }
    next.version = next.edit_version();
    if next == LayerStyle::default() {
        d.parts.remove(id);
    } else {
        d.parts.insert(id.to_owned(), next);
    }
}

fn layer_related(screen: u8, id: &str, other: &str) -> bool {
    let mut name = id.to_owned();
    for _ in 0..10 {
        let Some(parent) = widget_parent(screen, &name) else {
            break;
        };
        if parent == other {
            return true;
        }
        name = parent;
    }
    false
}

async fn read_layer_image(file: web_sys::File) -> Result<String, &'static str> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    if !matches!(
        file.type_().as_str(),
        "image/png" | "image/jpeg" | "image/webp"
    ) {
        return Err("Choisissez une image PNG, JPEG ou WebP.");
    }
    let window = web_sys::window().ok_or("Fenêtre indisponible.")?;
    let canvas = window
        .document()
        .and_then(|d| d.create_element("canvas").ok())
        .and_then(|v| v.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("Aperçu indisponible.")?;
    let ctx = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|v| v.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
        .ok_or("Dessin indisponible.")?;
    let bitmap = JsFuture::from(
        window
            .create_image_bitmap_with_blob(&file)
            .map_err(|_| "Fichier illisible.")?,
    )
    .await
    .map_err(|_| "Image illisible.")?
    .dyn_into::<web_sys::ImageBitmap>()
    .map_err(|_| "Image invalide.")?;
    let result = (|| {
        let longest = bitmap.width().max(bitmap.height());
        if longest == 0 {
            return Err("Image vide.");
        }
        for size in [512u32, 384, 320, 256, 224] {
            let ratio = f64::from(longest.min(size)) / f64::from(longest);
            let w = (f64::from(bitmap.width()) * ratio).round().max(1.);
            let h = (f64::from(bitmap.height()) * ratio).round().max(1.);
            canvas.set_width(w as u32);
            canvas.set_height(h as u32);
            ctx.draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, 0., 0., w, h)
                .map_err(|_| "Lecture impossible.")?;
            let data = canvas.to_data_url().map_err(|_| "Conversion impossible.")?;
            if data.len() <= 349_550
                && (LayerStyle {
                    picture: Some(data.clone()),
                    ..Default::default()
                })
                .valid_picture()
            {
                return Ok(data);
            }
        }
        Err("L’image reste trop lourde. Utilisez une image plus simple.")
    })();
    bitmap.close();
    result
}

fn layer_file(
    title: &'static str,
    screen: RwSignal<u8>,
    current: impl Fn() -> CanvasPart + Copy + Send + Sync + 'static,
    value: impl Fn() -> LayerStyle + Copy + Send + Sync + 'static,
    apply: impl Fn(LayerStyle) + Copy + Send + Sync + 'static,
    feedback: RwSignal<String>,
    fresh: bool,
) -> impl IntoView {
    use wasm_bindgen::JsCast;
    let pending = RwSignal::new(false);
    view! {
        <label class="layer-file">{title}
        <input type="file" accept="image/png,image/jpeg,image/webp" disabled=move ||pending.get()
          on:change=move |e:web_sys::Event|{
           let Some(input)=e.target().and_then(|n|n.dyn_into::<web_sys::HtmlInputElement>().ok()) else{return;};
           let Some(file)=input.files().and_then(|files|files.item(0)) else{return;};
           input.set_value("");
           let name=file.name().chars().filter(|c|!c.is_control() && !matches!(c,'/'|'\\')).take(128).collect::<String>();
           let target=(screen.get_untracked(),current().id);
           let mut part=if fresh {LayerStyle{custom:2,..Default::default()}} else {value()};
           pending.set(true);
           feedback.set("Préparation de l’image…".into());
           wasm_bindgen_futures::spawn_local(async move{
             let result=read_layer_image(file).await;
             if pending.try_set(false).is_some() || screen.try_get_untracked()!=Some(target.0){return;}
             if !fresh && (current().id!=target.1 || part!=value()){
                feedback.set("Sélection modifiée. Choisissez à nouveau le fichier.".into());return;
             }
             match result {
              Ok(data)=>{
                 part.icon=None;part.picture=Some(data);part.source_name=Some(name);
                 feedback.set("Image intégrée au brouillon.".into());apply(part);
              },
              Err(error)=>feedback.set(error.into())
             }
           });
          }/>
        </label>
    }
}
fn layer_controls(
    screen: RwSignal<u8>,
    form: RwSignal<forge_gameplay::GameInterface>,
    parts: Memo<Vec<CanvasPart>>,
    pick: RwSignal<usize>,
    current: impl Fn() -> CanvasPart + Copy + Send + Sync + 'static,
    value: impl Fn() -> LayerStyle + Copy + Send + Sync + 'static,
    change: impl Fn(LayerStyle) + Copy + Send + Sync + 'static,
    live: RwSignal<bool>,
    queued: RwSignal<bool>,
) -> impl IntoView {
    let feedback = RwSignal::new(String::new());
    let refresh = move || {
        if live.get_untracked() {
            queued.set(true);
        }
    };
    let add = move |mut v: LayerStyle| {
        let n = screen.get_untracked();
        let id = form.with_untracked(|f| {
            (1..=64)
                .map(|i| format!("custom-{i}"))
                .find(|k| f.screen(n).is_none_or(|d| !d.parts.contains_key(k)))
        });
        let Some(id) = id else {
            feedback.set("Les 64 emplacements libres sont utilisés.".into());
            return;
        };
        v.group = 0;
        v.hidden = false;
        form.update(|f| write_layer(f, n, &id, v));
        if let Some(i) = parts.with_untracked(|a| a.iter().position(|p| p.id == id)) {
            pick.set(i);
        }
        feedback.set("Élément ajouté au centre ou près de l’original.".into());
        refresh();
    };
    let groups = move || {
        form.with(|f| {
            f.screen(screen.get())
                .into_iter()
                .flat_map(|d| d.parts.values())
                .map(|p| p.group)
                .filter(|n| *n != 0)
                .collect::<std::collections::BTreeSet<_>>()
        })
    };
    let custom = move || value().custom != 0;
    let group = move || value().group;
    let remove = move |_| {
        let id = current().id;
        if !id.starts_with(FREE_PREFIX) {
            return;
        }
        let n = screen.get_untracked();
        pick.set(0);
        form.update(|f| {
            if let Some(d) = f.screens.get_mut(&n) {
                d.parts.remove(&id);
            }
        });
        refresh();
        feedback.set("Élément retiré du brouillon.".into());
    };
    let join = move |g: u16| {
        let id = current().id;
        let n = screen.get_untracked();
        if g != 0
            && form.with_untracked(|f| {
                f.screen(n).is_some_and(|d| {
                    d.parts.iter().any(|(k, p)| {
                        p.group == g && (layer_related(n, &id, k) || layer_related(n, k, &id))
                    })
                })
            })
        {
            feedback.set(
                "Le cadre et son contenu se déplacent déjà ensemble. Choisissez un autre groupe."
                    .into(),
            );
            return;
        }
        let mut p = value();
        p.group = g;
        change(p);
        feedback.set(String::new());
    };
    let image =
        move || value().custom == 2 || LayerStyle::allows_picture(screen.get(), &current().id);
    view! {
        <div class="layer-tools">
        <details class="layer-create">
          <summary>"Ajouter un élément"</summary>
          <button type="button" on:click=move |_|add(LayerStyle{custom:1,caption:Some("Nouveau texte".into()),..Default::default()})>"Ajouter un texte"</button>
          {layer_file("Ajouter une image",screen,current,value,add,feedback,true)}
          <small>"PNG, JPEG ou WebP. Utilisez des images dont vous avez les droits. Le jeu conserve une copie optimisée."</small>
        </details>
        <Show when=image>
            {layer_file("Remplacer l’image",screen,current,value,change,feedback,false)}
            <small>{move ||value().source_name.unwrap_or_default()}</small>
            <Show when=move ||value().custom==0 && value().picture.is_some()>
              <button type="button" on:click=move |_|{let mut p=value();p.picture=None;p.source_name=None;change(p);}>"Retirer l’image importée"</button>
            </Show>
        </Show>
        <Show when=move ||custom() || value().picture.is_some() || value().caption.is_some()>
            <button type="button" on:click=move |_|{
                let p=value();let [x,y,w,h]=current().rect;
                let offset=[(x+w/2-480+p.offset[0]).clamp(-490,490),(y+h/2-470+p.offset[1]).clamp(-490,490)];
                let has_image=p.picture.is_some();
                let next=LayerStyle{custom:if has_image{2}else{1},offset,caption:if has_image{None}else{p.caption},picture:p.picture,source_name:p.source_name,font:p.font,font_percent:p.font_percent,shadow:p.shadow,tint:p.tint,size:p.size,rotation:p.rotation,opacity:p.opacity,layer:p.layer,motion:p.motion,amplitude:p.amplitude,period_ms:p.period_ms,..Default::default()};
                add(next);
            }>"Dupliquer en élément libre"</button>
        </Show>
        <Show when=move ||LayerStyle::allows_hiding(screen.get(),&current().id)>
          <button type="button" on:click=move |_|{let mut p=value();p.hidden=!p.hidden;change(p);}>{move ||if value().hidden {"Afficher cet élément"}else{"Masquer cet élément"}}</button>
        </Show>
        <Show when=custom><button type="button" on:click=remove>"Supprimer cet élément"</button></Show>
        <details class="layer-groups">
          <summary>{move ||if group()==0 {"Grouper le déplacement".to_owned()}else{format!("Groupe {} · déplacement lié",group())}}</summary>
          <small>"Déplacer un membre déplace le groupe. Chaque style reste indépendant."</small>
          <button type="button" on:click=move |_|{let taken=groups();if let Some(n)=(1..=512).find(|n|!taken.contains(n)){join(n);}}>"Créer un groupe"</button>
          {move ||groups().into_iter().filter(|n|*n!=group()).map(|g|view!{<button type="button" on:click=move |_|join(g)>{format!("Rejoindre le groupe {g}")}</button>}).collect_view()}
          <Show when=move ||group()!=0>
            <button type="button" on:click=move |_|join(0)>"Quitter le groupe"</button>
            <button type="button" on:click=move |_|{
              let g=group();let n=screen.get_untracked();
              form.update(|f|{if let Some(d)=f.screens.get_mut(&n){d.parts.retain(|_,p|{
                  if p.group==g{p.group=0;p.version=p.edit_version();}
                  *p!=LayerStyle::default()
              });}});
              refresh();feedback.set("Groupe dissocié.".into());
            }>"Dissocier le groupe"</button>
          </Show>
        </details>
        <output role="status">{move ||feedback.get()}</output>
        </div>
    }
}
fn part_effects(
    screen: RwSignal<u8>,
    current: impl Fn() -> CanvasPart + Copy + Send + Sync + 'static,
    value: impl Fn() -> LayerStyle + Copy + Send + Sync + 'static,
    change: impl Fn(LayerStyle) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let ornament = move || {
        let k = current().id;
        screen.get() != 15
            && (k.starts_with("trim-") || matches!(k.as_str(), "rim" | "graphics-rim"))
    };
    let can_hover = move || {
        let p = current();
        p.kind == "button"
            || p.kind == "slot"
            || p.id.starts_with("action-")
            || p.id.ends_with("-caption")
            || p.id.starts_with("tab-")
            || p.id.ends_with("-icon")
            || p.id.starts_with("goods-")
    };
    view! {
        <div class="layer-tools">
        <Show when=ornament>
          <details class="layer-frame">
          <summary>"Angles et bordures"</summary>
          <small>"Opacité de chaque partie du cadre, en %."</small>
          <div class="part-pair">
          {["Haut gauche","Haut droit","Bas gauche","Bas droit","Bord haut","Bord droit","Bord bas","Bord gauche"].into_iter().enumerate().map(move |(n,label)|{
            let i=[0,1,3,2,0,1,2,3][n];
            view!{<label>{label}<input type="number" min="0" max="100"
              prop:value=move ||(if n<4{value().corners[i]}else{value().edges[i]}).to_string()
              on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<i32>(){let mut p=value();let arr=if n<4{&mut p.corners}else{&mut p.edges};arr[i]=v.clamp(0,100) as u8;change(p);}}/></label>}
          }).collect_view()}
          </div>
          <button type="button" on:click=move |_|{let mut p=value();p.corners=[100;4];p.edges=[100;4];change(p);}>"Rétablir le cadre"</button>
          </details>
        </Show>
        <details class="layer-motion">
        <summary>"Animation et survol"</summary>
        <label>"Mouvement"
          <select prop:value=move ||value().motion.to_string() on:change=move |e|{
              let mut p=value();p.motion=event_target_value(&e).parse::<u8>().unwrap_or_default();
              if p.motion>0 && p.amplitude==0{p.amplitude=4;}
              if p.motion==0{p.amplitude=0;p.period_ms=2000;}change(p);
          }>
          <option value="0">"Aucun"</option><option value="1">"Respiration"</option>
          <option value="2">"Flottement"</option><option value="3">"Balancement"</option>
          </select>
        </label>
        <Show when=move ||value().motion!=0>
          <div class="part-pair">
          <label>{move ||match value().motion{1=>"Variation (%)",2=>"Hauteur (px)",_=>"Angle (°)"}}
            <input type="number" min="0" max="30" prop:value=move ||value().amplitude.to_string()
              on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<i32>(){let mut p=value();p.amplitude=v.clamp(0,30) as u8;change(p);}}/>
          </label>
          <label>"Cycle (ms)"<input type="number" min="400" max="10000" step="100" prop:value=move ||value().period_ms.to_string()
              on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<i32>(){let mut p=value();p.period_ms=v.clamp(400,10000) as u16;change(p);}}/></label>
          </div>
          <small>"Observez le mouvement dans le plan de travail."</small>
        </Show>
        <Show when=can_hover>
          <label>"Teinte au survol"<input type="color" prop:value=move ||{let [r,g,b]=value().hover.unwrap_or([117,227,211]);format!("#{r:02x}{g:02x}{b:02x}")}
          on:input=move |e|{if let Some(rgb)=event_target_value(&e).strip_prefix('#').and_then(|v|u32::from_str_radix(v,16).ok()){let [_,r,g,b]=rgb.to_be_bytes();let mut p=value();p.hover=Some([r,g,b]);change(p);}}/></label>
          <button type="button" disabled=move ||value().hover.is_none() on:click=move |_|{let mut p=value();p.hover=None;change(p);}>"Survol d’origine"</button>
        </Show>
        </details>
        </div>
    }
}

fn layer_css(p: &LayerStyle) -> String {
    use std::fmt::Write as _;
    let mut css = String::new();
    if let Some(data) = p.picture.as_ref().filter(|v| {
        v.starts_with("data:image/png;base64,")
            && v[22..]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'+' | b'='))
    }) {
        let _ = write!(
            css,
            "background:url('{data}') center/contain no-repeat!important;border:none;"
        );
    }
    if p.motion > 0 {
        let name = match p.motion {
            1 => "part-breathe",
            2 => "part-float",
            _ => "part-swing",
        };
        let _ = write!(
            css,
            "--part-wave:{};--part-cycle:{}ms;--part-motion:{name};",
            p.amplitude, p.period_ms
        );
    }
    if let Some([r, g, b]) = p.hover {
        let _ = write!(css, "--part-over:rgb({r},{g},{b});");
    }
    if p.font > 0 {
        let font = match p.font {
            1 => "system-ui,sans-serif",
            2 => "Georgia,serif",
            _ => "Consolas,monospace",
        };
        let _ = write!(css, "font-family:{font};");
    }
    if p.corners != [100; 4] || p.edges != [100; 4] {
        let [a, b, c, d] = p.corners;
        let [h, r, lft, l] = p.edges;
        let mut tiles = Vec::new();
        for (i, opacity) in [a, h, b, l, 100, r, d, lft, c].into_iter().enumerate() {
            let (x, y) = (i % 3, i / 3);
            let pos = ["0%", "50%", "100%"];
            let extent = ["min(20%,3cqw)", "max(60%,100% - 6cqw)", "min(20%,3cqw)"];
            tiles.push(format!(
                "linear-gradient(rgb(0 0 0 / {opacity}%) 0 0) {} {} / {} {} no-repeat",
                pos[x], pos[y], extent[x], extent[y]
            ));
        }
        let _ = write!(css, "mask:{};", tiles.join(","));
    }
    css
}
