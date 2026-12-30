// Match measured native widgets to editable parts. No game state is written by a render.
type WidgetBounds = std::collections::BTreeMap<String, [f32; 4]>;
type NativeBounds = (String, Vec<(String, f32, f32, f32, f32)>);

async fn render_board(
    request: String,
    motion: bool,
) -> Result<(String, WidgetBounds, Vec<u8>), String> {
    let args = js_sys::Object::new();
    js_sys::Reflect::set(&args, &"request".into(), &request.into())
        .map_err(|_| "Demande invalide")?;
    let raw = crate::web::invoke_tauri_raw("preview_interface", args.as_ref()).await?;
    let bytes = js_sys::Uint8Array::new(&raw).to_vec();
    let (head, rgba) = bytes
        .split_at_checked(
            bytes
                .len()
                .checked_sub(if motion {
                    3200 * 1350 * 4
                } else {
                    1920 * 1080 * 4
                })
                .ok_or("Rendu incomplet")?,
        )
        .ok_or("Format invalide")?;
    let (gpu, rows): NativeBounds =
        serde_json::from_slice(head).map_err(|_| "Dimensions du rendu illisibles")?;
    let mut bounds = WidgetBounds::new();
    for (key, x, y, w, h) in rows {
        bounds.insert(
            key,
            [(x - w / 2.) / 19.2, (y - h / 2.) / 10.8, w / 19.2, h / 10.8],
        );
    }
    Ok((gpu, bounds, rgba.to_vec()))
}

fn draw_board(canvas: &web_sys::HtmlCanvasElement, rgba: &[u8]) -> Result<(), String> {
    use wasm_bindgen::JsCast;
    let context = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|v| v.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
        .ok_or("Aperçu indisponible")?;
    let pixels = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
        wasm_bindgen::Clamped(rgba),
        canvas.width(),
        canvas.height(),
    )
    .map_err(|_| "Image invalide")?;
    context
        .put_image_data(&pixels, 0., 0.)
        .map_err(|_| "Affichage impossible".to_owned())
}

fn widget_parent(screen: u8, id: &str) -> Option<String> {
    if id.starts_with(FREE_PREFIX) {
        return None;
    }
    if matches!(screen, 14 | 16..=23) {
        return option_parent(screen, id);
    }
    if let Some(p) = detail_parent(id) {
        return Some(p);
    }
    if let Some(p) = id
        .strip_suffix("-caption")
        .or_else(|| id.strip_suffix("-icon"))
    {
        return Some(p.to_owned());
    }
    layout_parent(screen, id).map(str::to_owned)
}

fn expand_board(screen: u8, out: &mut Vec<CanvasPart>) {
    detail_parts(screen, out);
    if matches!(screen, 14..=23) {
        return;
    }
    let base = std::mem::take(out);
    for mut item in base {
        let id = item.id.clone();
        let [x, y, w, h] = item.rect;
        let name = item.label.clone();
        let trim = id == "panel" && item.kind == "frame" || id == "shop-0" || id == "shop-1";
        if trim {
            item.kind = "group";
        }
        out.push(item);
        if trim {
            out.push(CanvasPart {
                id: format!("trim-{id}"),
                label: format!("Cadre · {name}"),
                rect: [x, y, w, h],
                kind: "ornament",
            });
        }
        let cell = id.starts_with("goods-");
        if cell {
            out.push(CanvasPart {
                id: format!("{id}-icon"),
                label: format!("Icône · {name}"),
                rect: [x + 10, y + 6, w - 20, 48],
                kind: "icon",
            });
        }
        if cell
            || id.starts_with("filter-")
            || matches!(
                id.as_str(),
                "save" | "resume" | "quit" | "compatible" | "fresh"
            )
        {
            out.push(CanvasPart {
                id: format!("{id}-caption"),
                label: format!("Texte · {name}"),
                rect: if cell {
                    [x, y + 56, w, 24]
                } else {
                    [x + 1, y + 1, w - 2, h - 2]
                },
                kind: "caption",
            });
        }
    }
    if screen == 1 {
        for (id, label, y) in [
            ("back-help", "Revenir au jeu", 88),
            ("keys-help", "Commandes de navigation", 126),
        ] {
            out.push(CanvasPart {
                id: id.into(),
                label: label.into(),
                rect: [48, y, 310, 30],
                kind: "caption",
            });
        }
    }
}

fn display_caption(screen: u8, part: &CanvasPart, title: &str, hero: &str) -> String {
    let id = part.id.as_str();
    if screen == 14 && id.starts_with("adjust-") {
        if id.ends_with("-up-caption") {
            return "+".into();
        }
        if id.ends_with("-down-caption") {
            return "−".into();
        }
    }
    if let Some(filter) = id
        .strip_prefix("filter-")
        .and_then(|v| v.strip_suffix("-caption"))
        .and_then(|v| v.rsplit_once('-'))
        .and_then(|(_, n)| n.parse::<usize>().ok())
        .and_then(|i| {
            [
                "Tout", "Armes", "Armures", "Potions", "Divers", "Tri", "Préc.", "Suiv.",
            ]
            .get(i)
        })
    {
        return (*filter).to_owned();
    }
    if let Some(c) = detail_caption(id) {
        return c.to_owned();
    }
    if id == "title" {
        return title.to_owned();
    }
    if id == "hero" {
        return hero.to_owned();
    }
    if id == "category" {
        return match screen {
            1 | 7 => "AVENTURE",
            3 | 4 => "PERSONNAGE",
            9..=11 => "MARCHÉ & MÉTIERS",
            12 | 13 => "PARTIE",
            24..=27 | 32 | 33 => "COMPAGNIE",
            34 => "INFLUENCE",
            _ => "BIENS & ÉCHANGES",
        }
        .into();
    }
    if let Some(n) = id
        .strip_prefix("stat-label-")
        .and_then(|s| s.parse::<usize>().ok())
    {
        return (if screen == 3 {
            [
                "Personnage",
                "Vitalité",
                "Endurance",
                "Protection",
                "Dégâts de base",
                "Portée",
                "Interaction",
                "Capacité du sac",
            ]
        } else {
            [
                "Nom",
                "Description",
                "Niveau",
                "Effet",
                "Durée",
                "Coût",
                "Conditions",
                "Réputation",
            ]
        })
        .get(n)
        .copied()
        .unwrap_or("")
        .into();
    }
    if let Some(n) = id
        .strip_prefix("stat-value-")
        .and_then(|s| s.parse::<usize>().ok())
    {
        return ["", "100 / 100", "100 / 100", "0", "20", "2 m", "3 m", "24"]
            .get(n)
            .copied()
            .unwrap_or("")
            .into();
    }
    if let Some(n) = id
        .strip_prefix("entry-label-")
        .and_then(|s| s.parse::<usize>().ok())
    {
        return if screen == 6 {
            ["Le sceau perdu", "La jetée", "Le phare", "La traversée"]
        } else {
            ["Lueur", "Protection", "Brume", "Guérison"]
        }
        .get(n)
        .copied()
        .unwrap_or("")
        .into();
    }
    if id.starts_with("action-text-") {
        let n = id[12..].parse::<usize>().unwrap_or_default();
        return match screen {
            8 => [
                "Parlez-moi du port.",
                "Je reviendrai plus tard.",
                "Au revoir.",
            ]
            .get(n),
            12 => ["Reprendre", "Sauvegardes", "Préférences", "Quitter"].get(n),
            34 => ["Bateliers", "Garde du port", "Pêcheurs", "Marchands"].get(n),
            _ => ["Consulter", "Sélectionner", "Retour"].get(n),
        }
        .copied()
        .unwrap_or("")
        .into();
    }
    match id {
        "chapter" if screen == 6 => "Le sceau perdu",
        "body" if screen == 6 => "Retrouver le sceau et le rapporter au port.",
        "body" if screen == 8 => "Vous cherchez un passage vers les îles ?",
        "body" if screen == 5 => "Une douce lumière éclaire les alentours.",
        "empty" | "notice" | "logo" => "",
        "status" => "Prêt à jouer.",
        "capacity" => "0 / 24",
        "item-name" => "Votre sac est vide",
        "summary" => "Explorez l’île et retrouvez les autres aventuriers en coopération.",
        "shop-title-0" => "Marchand",
        "shop-title-1" => "Votre sac",
        _ => part.label.strip_prefix("Texte · ").unwrap_or(&part.label),
    }
    .to_owned()
}

async fn menu_asset(
    pin: Option<forge_project::workspace::launcher::PresentationAsset>,
) -> Option<String> {
    use crate::asset_import_protocol::{ImportReadRole, ImportRequest, ImportResponse};
    let pin = pin?;
    let ImportResponse::File { file } = crate::asset_import_ui::invoke(&ImportRequest::Read {
        asset_id: pin.asset_id,
        sha256: pin.content_hash,
        role: ImportReadRole::Payload,
    })
    .await
    .ok()?
    else {
        return None;
    };
    if file.kind != forge_assets::governed_import::GovernedAssetKind::Texture
        || file.upload.byte_length > 8 * 1024 * 1024
        || !matches!(file.mime_type.as_str(), "image/png" | "image/jpeg")
    {
        return None;
    }
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(file.upload.bytes.as_slice()));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(&file.mime_type);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    web_sys::Url::create_object_url_with_blob(&blob).ok()
}

#[derive(Clone, Default, PartialEq)]
struct MenuSample {
    title: String,
    summary: String,
    background: Option<String>,
    logo: Option<String>,
}
impl MenuSample {
    fn revoke(&self) {
        for url in [&self.background, &self.logo].into_iter().flatten() {
            let _ = web_sys::Url::revoke_object_url(url);
        }
    }
}
async fn launcher_sample(area: forge_core::AreaId) -> Option<MenuSample> {
    use forge_project::authoring::workspace::WorkspaceHostRequest;
    let crate::StudioResponse::Workspace { state } =
        crate::web::invoke_tauri(&crate::StudioCommand::Workspace {
            request: Box::new(WorkspaceHostRequest::Inspect),
        })
        .await
        .ok()?
    else {
        return None;
    };
    let game = state
        .head?
        .projects
        .into_iter()
        .filter_map(|p| p.game)
        .find(|g| g.contents.iter().any(|c| c.areas.contains(&area)))?;
    Some(MenuSample {
        title: game.title,
        summary: game.summary,
        background: menu_asset(game.background).await,
        logo: menu_asset(game.logo).await,
    })
}
