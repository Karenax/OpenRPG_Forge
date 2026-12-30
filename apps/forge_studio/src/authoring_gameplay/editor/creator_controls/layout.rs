include!("layout_menu.rs");
include!("layout_appearance.rs");
include!("layout_layers.rs");
include!("layout_camera.rs");
include!("layout_details.rs");
include!("layout_options.rs");
include!("layout_render.rs");
// Coordinates are thousandths of the viewport, before player-specific scaling.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CanvasPart {
    id: String,
    label: String,
    rect: [i16; 4],
    kind: &'static str,
}
fn canvas_parts(screen: u8) -> Vec<CanvasPart> {
    let mut out = Vec::new();
    let mut add = |id: &str, label: &str, x: i16, y: i16, w: i16, h: i16, kind| {
        out.push(CanvasPart {
            id: id.into(),
            label: label.into(),
            rect: [x, y, w, h],
            kind,
        })
    };
    let paired = matches!(screen,3|4|10|11|24..=26|30..=32|34);
    let tabs = matches!(screen, 2..=6);
    let book = matches!(screen, 5 | 6);
    let custom = matches!(screen, 14 | 16..=23);
    let (x, y, w, h) = match screen {
        2..=6 | 9 | 10 | 11 | 24..=26 | 30..=32 | 34 => (30, 20, 940, 920),
        7 => (30, 70, 630, 810),
        8 => (285, 565, 430, 380),
        12 => (30, 70, 230, 730),
        13 => (230, 70, 540, 730),
        14 => (180, 55, 640, 885),
        15 => (40, 100, 260, 800),
        16..=23 => (150, 80, 700, 840),
        29 => (30, 70, 540, 760),
        _ => (30, 70, 360, 760),
    };
    add(
        "panel",
        "Ensemble",
        x,
        y,
        w,
        h,
        if tabs || paired || screen == 9 {
            "outline"
        } else {
            "frame"
        },
    );
    if screen == 8 {
        add("hud", "Bandeau d’exploration", 12, 48, 380, 54, "text");
    }
    if screen == 1 {
        add("hud", "Bandeau d’exploration", 12, 48, 380, 54, "text");
        add("life", "Vitalité", 12, 18, 150, 12, "life");
        add("energy", "Endurance", 12, 32, 150, 12, "energy");
    }
    if tabs {
        add("tabs", "Navigation", 30, 20, 940, 62, "frame");
        add("hero", "Nom du personnage", 54, 30, 120, 40, "text");
        for (n, title) in [
            "Personnage",
            "Inventaire",
            "Techniques",
            "Grimoire",
            "Journal de quêtes",
        ]
        .iter()
        .enumerate()
        {
            add(
                &format!("tab-{}", [0, 1, 3, 4, 2][n]),
                title,
                200 + n as i16 * 139,
                30,
                130,
                40,
                "text",
            );
        }
        add("close", "Fermer", 907, 29, 42, 42, "button");
    }
    if matches!(screen, 2 | 3) {
        add(
            "portrait-panel",
            "Cadre du personnage",
            30,
            95,
            450,
            785,
            "frame",
        );
        add("windrose", "Rose des vents", 104, 164, 304, 540, "icon");
        add("avatar", "Personnage 3D", 140, 155, 230, 600, "portrait");
        add("vitals", "Vitalité et endurance", 45, 800, 420, 65, "text");
        if screen == 2 {
            for (i, name) in ["Tête", "Corps", "Main", "Accessoire"].iter().enumerate() {
                add(
                    &format!("gear-{i}"),
                    name,
                    50 + (i as i16 % 2) * 328,
                    205 + (i as i16 / 2) * 333,
                    80,
                    132,
                    "slot",
                );
            }
            add("bag", "Contenu du sac", 510, 95, 460, 785, "frame");
            add("title", "Sac", 535, 135, 174, 56, "title");
            add("capacity", "Capacité", 807, 135, 112, 56, "text");
            add("grid", "Grille", 530, 203, 420, 320, "outline");
            for i in 0..24 {
                add(
                    &format!("slot-{i}"),
                    &format!("Case {}", i + 1),
                    540 + i % 8 * 50,
                    212 + i / 8 * 96,
                    47,
                    85,
                    "slot",
                );
            }
            add("detail", "Fiche de l’objet", 534, 550, 402, 280, "frame");
            add("item-art", "Illustration", 555, 605, 91, 157, "slot");
            add("item-name", "Nom de l’objet", 660, 595, 220, 60, "title");
            add("item-info", "Détails", 660, 678, 220, 79, "text");
        }
    }
    if book {
        add("book", "Livre", 80, 105, 840, 690, "outline");
        add(
            "parchment",
            "Reliure et parchemin",
            80,
            105,
            840,
            690,
            "book",
        );
        add("left", "Page gauche", 156, 205, 296, 465, "outline");
        add("right", "Page droite", 550, 205, 294, 465, "outline");
        add("title", "Titre du livre", 192, 221, 210, 48, "ink");
        add("seal", "Sceau de page vide", 255, 395, 78, 139, "icon");
        add("left-rule", "Filet gauche", 180, 273, 240, 6, "rule");
        add("right-rule", "Filet droit", 583, 455, 212, 6, "rule");
        for n in 0..7 {
            add(
                &format!("entry-{n}"),
                &format!("Entrée {}", n + 1),
                194,
                285 + n * 53,
                205,
                45,
                "ink",
            );
        }
        add("chapter", "Chapitre", 580, 213, 215, 56, "ink");
        add("engraving", "Illustration", 565, 281, 246, 170, "engraving");
        add("body", "Texte de la page", 571, 466, 224, 142, "ink");
        add("empty", "Message de page vide", 187, 663, 227, 42, "ink");
    }
    if !book && !matches!(screen, 2 | 15) {
        let tx = if screen == 3 { 540 } else { x + 20 };
        let ty = if tabs {
            135
        } else if paired {
            118
        } else if screen == 1 {
            154
        } else {
            y + 34
        };
        let tw = if paired { 270 } else { w - 40 };
        if paired {
            if screen != 3 {
                add("list", "Panneau de choix", 33, ty - 22, 310, 688, "frame");
            }
            add(
                "details",
                "Panneau de détails",
                if screen == 3 { 520 } else { 650 },
                ty - 22,
                if screen == 3 { 450 } else { 315 },
                690,
                "frame",
            );
        }
        if !matches!(screen, 8 | 14) {
            add("emblem", "Emblème", tx + 4, ty, 43, 68, "icon");
        }
        add("title", "Titre", tx + 50, ty, tw - 52, 65, "title");
        if custom {
            if screen != 14 {
                add("body", "Informations", x + 37, 222, 317, 282, "text");
            }
            if matches!(screen, 16 | 17 | 19..=21) {
                add("avatar", "Aperçu 3D", x + 388, 207, 211, 329, "portrait");
            }
            if screen == 14 {
                for i in 0..19 {
                    add(
                        &format!("graphics-{i}"),
                        &format!("Affichage · commande {}", i + 1),
                        8,
                        24 + i * 49,
                        150,
                        44,
                        "button",
                    );
                }
                for i in 0..22 {
                    add(
                        &format!("setting-{i}"),
                        &format!("Préférence {}", i + 1),
                        x + 27 + (i / 11) * 296,
                        217 + (i % 11) * 54,
                        284,
                        46,
                        "button",
                    );
                }
                add("status", "État des réglages", x + 36, 830, 500, 40, "text");
            } else {
                let names: &[&str] = if matches!(screen, 18 | 22 | 23) {
                    &[
                        "Compétences",
                        "Talents",
                        "Caractéristiques",
                        "Monter",
                        "Descendre",
                        "Valider",
                        "Fermer",
                    ]
                } else {
                    &[
                        "Précédent",
                        "Suivant",
                        "Monter",
                        "Descendre",
                        "Moins",
                        "Plus",
                        "Principal",
                        "Secondaire",
                        "Bonus",
                        "Retirer",
                        "Valider",
                        "Rechercher",
                        "Domaine",
                        "Garder",
                        "Recommencer",
                        "Réinitialiser",
                        "Tourner à gauche",
                        "Tourner à droite",
                    ]
                };
                for (i, name) in names.iter().enumerate() {
                    let n = i as i16;
                    add(
                        &format!("option-{i}"),
                        name,
                        x + 27 + n % 4 * 162,
                        573 + n / 4 * 55,
                        156,
                        48,
                        "button",
                    );
                }
            }
        } else if screen == 9 {
            add("body", "Informations", 490, 100, 430, 60, "text");
            for side in 0..2 {
                let sx = 45 + side * 522;
                add(
                    &format!("shop-{side}"),
                    if side == 0 { "Marchand" } else { "Votre sac" },
                    sx,
                    190,
                    390,
                    657,
                    "frame",
                );
                add(
                    &format!("shop-title-{side}"),
                    &format!("Enseigne {}", side + 1),
                    sx + 62,
                    212,
                    295,
                    50,
                    "title",
                );
                let owner = if side == 0 { "marchand" } else { "sac" };
                add(
                    &format!("shop-seal-{side}"),
                    &format!("Médaillon du {owner}"),
                    sx + 24,
                    211,
                    28,
                    49,
                    "icon",
                );
                add(
                    &format!("shop-rule-{side}"),
                    &format!("Filet du {owner}"),
                    sx + 24,
                    264,
                    340,
                    2,
                    "rule",
                );
                for n in 0..8 {
                    add(
                        &format!("filter-{side}-{n}"),
                        &format!("Filtre {} · {}", side + 1, n + 1),
                        sx + 24 + n * 43,
                        275,
                        40,
                        46,
                        "button",
                    );
                }
                for n in 0..30 {
                    add(
                        &format!("goods-{side}-{n}"),
                        &format!("Article {} · {}", side + 1, n + 1),
                        sx + 24 + n % 6 * 58,
                        334 + n / 6 * 94,
                        53,
                        88,
                        "slot",
                    );
                }
            }
        } else if paired {
            if screen == 3 {
                add(
                    "illustration",
                    "Gravure du port",
                    648,
                    737,
                    193,
                    166,
                    "engraving",
                );
            }
            if screen != 3 {
                add("illustration", "Illustration", 760, ty + 8, 78, 125, "icon");
            }
            for n in 0..8 {
                add(
                    &format!("stat-{n}"),
                    &match (screen, n) {
                        (3, 0) => "Personnage".to_owned(),
                        (3, 1) => "Vitalité".to_owned(),
                        (3, 2) => "Endurance".to_owned(),
                        _ => format!("Information {}", n + 1),
                    },
                    if screen == 3 { 554 } else { 680 },
                    ty + 143 + n * 60,
                    if screen == 3 { 380 } else { 248 },
                    54,
                    match (screen, n) {
                        (3, 1) => "life",
                        (3, 2) => "energy",
                        _ => "text",
                    },
                );
            }
        } else {
            add(
                "body",
                if screen == 8 {
                    "Réplique"
                } else {
                    "Informations"
                },
                tx,
                ty + if screen == 7 { 352 } else { 78 },
                tw,
                78,
                "text",
            );
            if screen == 7 {
                add("map", "Carte", tx, ty + 80, tw, 265, "frame");
                for n in 0..6 {
                    add(
                        &format!("marker-{n}"),
                        &format!("Repère {}", n + 1),
                        tx + 35 + n % 3 * 166,
                        ty + 87 + n / 3 * 105,
                        14,
                        22,
                        "rule",
                    );
                    add(
                        &format!("place-{n}"),
                        &format!("Lieu {}", n + 1),
                        tx + 35 + n % 3 * 166,
                        ty + 111 + n / 3 * 105,
                        116,
                        46,
                        "button",
                    );
                }
            }
        }
    }
    if !custom && screen != 15 {
        let (bx, by, bw, count) = match screen {
            9 => (90, 882, 195, 4),
            2 | 3 | 5 | 6 => (540, 882, 195, 2),
            8 => (x + 23, 745, w - 46, 3),
            7 => (x + 29, 585, w - 58, 4),
            12 | 13 => (x + 22, 276, w - 44, 4),
            _ if paired => (56, 232, 255, 9),
            1 => (x + 23, 320, w - 46, 8),
            _ => (x + 23, 281, w - 46, 8),
        };
        for n in 0..count {
            add(
                &format!("action-{n}"),
                &format!("Choix {}", n + 1),
                bx + if by == 882 { n * 205 } else { 0 },
                by + if by == 882 { 0 } else { n * 56 },
                bw,
                49,
                "button",
            );
        }
        if matches!(screen, 12 | 13) {
            for (i, (k, l)) in [
                ("save", "Sauvegarder"),
                ("resume", "Reprendre"),
                ("quit", "Quitter"),
                ("compatible", "Reprise compatible"),
                ("fresh", "Nouvelle partie"),
            ]
            .iter()
            .enumerate()
            {
                add(k, l, bx, 510 + i as i16 * 54, bw, 48, "button");
            }
        }
        add("notice", "Message du jeu", x + 16, 949, w - 32, 40, "text");
    }
    out
}

fn layout_parent(screen: u8, id: &str) -> Option<&'static str> {
    match id {
        "panel" | "life" | "energy" | "hud" => None,
        "hero" | "close" => Some("tabs"),
        _ if id.starts_with("tab-") => Some("tabs"),
        _ if id.starts_with("gear-") || (id == "avatar" && matches!(screen, 2 | 3)) => Some("deck"),
        "windrose" | "vitals" => Some("portrait-panel"),
        "capacity" | "grid" | "detail" => Some("bag"),
        "title" if screen == 2 => Some("bag-heading"),
        "item-art" | "item-name" | "item-info" => Some("detail"),
        _ if id.starts_with("slot-") => Some("grid"),
        "parchment" | "left" | "right" => Some("book"),
        "right-rule" | "chapter" | "engraving" => Some("right"),
        "body" if matches!(screen, 5 | 6) => Some("right"),
        "title" if matches!(screen, 5 | 6) => Some("left"),
        "seal" | "left-rule" | "empty" => Some("left"),
        _ if id.starts_with("entry-") => Some("left"),
        _ if id.starts_with("marker-") || id.starts_with("place-") => Some("map"),
        _ if id.starts_with("goods-0-")
            || id.starts_with("filter-0-")
            || matches!(id, "shop-title-0" | "shop-seal-0" | "shop-rule-0") =>
        {
            Some("shop-0")
        }
        _ if id.starts_with("goods-1-")
            || id.starts_with("filter-1-")
            || matches!(id, "shop-title-1" | "shop-seal-1" | "shop-rule-1") =>
        {
            Some("shop-1")
        }
        _ if id.starts_with("stat-") || id == "illustration" => Some("details"),
        _ if (matches!(id, "title" | "emblem" | "category") || id.starts_with("action-"))
            && matches!(screen,3|4|10|11|24..=26|30..=32|34) =>
        {
            Some(if screen == 3 { "details" } else { "list" })
        }
        _ => Some("panel"),
    }
}
#[component]
fn LayoutBoard(
    form: RwSignal<forge_gameplay::GameInterface>,
    screen: RwSignal<u8>,
    state: RwSignal<Option<AuthoringState>>,
    names: [&'static str; 34],
) -> impl IntoView {
    use forge_gameplay::ScreenPart;
    use wasm_bindgen::JsCast;
    let band = RwSignal::new(0u16);
    let play = RwSignal::new(false);
    let native = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let bounds = RwSignal::new(WidgetBounds::new());
    let background = RwSignal::new(String::new());
    let canvas = NodeRef::<leptos::html::Canvas>::new();
    let identity = Memo::new(move |_| {
        state.with(|s| {
            s.as_ref()?
                .zone_head
                .as_ref()?
                .corrections
                .gameplay
                .as_ref()
                .map(|d| {
                    (
                        d.area_id,
                        d.actors
                            .iter()
                            .find(|a| a.id == d.player)
                            .map_or_else(|| "Joueur".to_owned(), |a| a.name.clone()),
                    )
                })
        })
    });
    let menu = RwSignal::new(MenuSample::default());
    Effect::new(move |_| {
        let area = identity.with(|v| v.as_ref().map(|(a, _)| *a));
        if screen.get() != 15 {
            return;
        }
        let Some(area) = area else {
            return;
        };
        menu.with_untracked(MenuSample::revoke);
        menu.set(MenuSample::default());
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(sample) = launcher_sample(area).await {
                if identity
                    .try_get_untracked()
                    .flatten()
                    .is_some_and(|(a, _)| a == area)
                    && screen.try_get_untracked() == Some(15)
                {
                    if let Some(unused) = menu.try_set(sample) {
                        unused.revoke();
                    }
                } else {
                    sample.revoke();
                }
            }
        });
    });
    on_cleanup(move || {
        let _ = menu.try_with_untracked(MenuSample::revoke);
    });
    let scene_style = move || {
        let mut url = background.get();
        let mut extra = String::new();
        if screen.get() == 15 {
            menu.with(|m| {
                if url.is_empty() {
                    url = m.background.clone().unwrap_or_default();
                }
                if let Some(logo) = &m.logo {
                    extra = format!("--launcher-logo:url('{logo}');");
                }
            });
        }
        if screen.get() == 15
            && let Some([r, g, b]) = form.with(|f| f.screen(15).map(|d| d.accent))
        {
            extra.push_str(&format!("--menu-accent:rgb({r},{g},{b});"));
        }
        if !url.is_empty() {
            extra.push_str(&format!("--scene-background:url('{url}');"));
        }
        extra
    };
    let live = RwSignal::new(false);
    let queued = RwSignal::new(false);
    let filter = RwSignal::new(String::new());
    let copied = RwSignal::new(None::<(String, ScreenPart)>);
    let strip = NodeRef::<leptos::html::Canvas>::new();
    let watching = RwSignal::new(false);
    let running = RwSignal::new(false);
    let frame = RwSignal::new(0u32);
    let stop_motion = move || {
        running.set(false);
        watching.set(false);
        frame.set(0);
    };
    // Playback is opt-in. The engine supplies all twelve frames, including
    // lighting and occlusion. Seeking never starts a new worker.
    Effect::new(move |_| {
        if !running.get() {
            return;
        }
        let ms = if matches!(screen.get(), 2 | 3 | 16 | 17 | 19..=21) {
            let speed = form.with(|f| {
                f.screen(screen.get())
                    .and_then(|s| s.parts.get("avatar"))
                    .map_or(0, |p| p.spin.unsigned_abs())
            });
            if speed == 0 {
                155
            } else {
                30_000 / u64::from(speed)
            }
        } else {
            63
        };
        if let Ok(timer) = set_interval_with_handle(
            move || {
                if frame.get_untracked() < 11 {
                    frame.update(|n| *n += 1);
                } else {
                    running.set(false);
                }
            },
            std::time::Duration::from_millis(ms),
        ) {
            on_cleanup(move || timer.clear());
        }
    });
    let scenario = move || (identity.get(), screen.get(), band.get(), form.get());
    Effect::new(move |_| {
        identity.track();
        screen.track();
        band.track();
        form.track();
        stop_motion();
        native.set(false);
        message.set(String::new());
    });
    let render = move |motion: bool| {
        if screen.get_untracked() == 15 || !live.get_untracked() {
            return;
        }
        queued.set(false);
        let token = scenario();
        let Some((area, _)) = token.0.as_ref() else {
            message.set("Ouvrez une carte avec un personnage jouable.".into());
            return;
        };
        let page = if motion { u16::MAX } else { token.2 };
        let Ok(payload) = serde_json::to_string(&(area, &token.3, token.1, page)) else {
            return;
        };
        if busy.get_untracked() {
            return;
        }
        stop_motion();
        busy.set(true);
        message.set(
            if motion {
                "Le moteur prépare l’animation…"
            } else {
                "Le moteur prépare la vue…"
            }
            .into(),
        );
        wasm_bindgen_futures::spawn_local(async move {
            let result = render_board(payload, motion).await;
            if busy.try_set(false).is_none()
                && canvas.get_untracked().is_some()
                && live.get_untracked()
                && token == scenario()
            {
                match result.and_then(|(gpu, rects, pixels)| {
                    let node = (if motion {
                        strip.get_untracked()
                    } else {
                        canvas.get_untracked()
                    })
                    .ok_or("Plan indisponible")?;
                    draw_board(&node, &pixels)?;
                    Ok((gpu, rects))
                }) {
                    Ok((gpu, rects)) => {
                        web_sys::console::info_1(&format!("Interface · {gpu}").into());
                        if motion {
                            watching.set(true);
                            running.set(true);
                            message.set("Animation du moteur · 12 images".into());
                            return;
                        }
                        bounds.set(rects);
                        native.set(true);
                        message.set(
                            match token.1 {
                                14 | 18 | 22 | 23 => {
                                    "Rendu du moteur · données d’exemple, sans sauvegarde."
                                }
                                2 | 3 | 16 | 17 | 19..=21 => {
                                    "Rendu du moteur · portrait selon les modèles disponibles."
                                }
                                _ => "Rendu du moteur · état initial de la carte.",
                            }
                            .into(),
                        );
                    }
                    Err(e) => message.set(format!("Aperçu indisponible. {e}")),
                }
            }
        });
    };
    // Merge repeated arrows and colour changes. Only one native worker runs at a time.
    Effect::new(move |_| {
        if !queued.get() || busy.get() || !live.get() {
            return;
        }
        let snapshot = scenario();
        if let Ok(timer) = set_timeout_with_handle(
            move || {
                if live.try_get_untracked() == Some(true)
                    && queued.get_untracked()
                    && snapshot == scenario()
                {
                    render(false);
                }
            },
            std::time::Duration::from_millis(650),
        ) {
            on_cleanup(move || timer.clear());
        }
    });
    let clear_scene = move || {
        background.with_untracked(|url| {
            if !url.is_empty() {
                let _ = web_sys::Url::revoke_object_url(url);
            }
        });
        background.set(String::new());
    };
    on_cleanup(move || {
        let _ = background.try_with_untracked(|url| {
            if !url.is_empty() {
                let _ = web_sys::Url::revoke_object_url(url);
            }
        });
    });
    let scene = move |event: web_sys::Event| {
        let Some(file) = event
            .target()
            .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
            .and_then(|input| input.files())
            .and_then(|files| files.item(0))
        else {
            return;
        };
        if !matches!(
            file.type_().as_str(),
            "image/png" | "image/jpeg" | "image/webp"
        ) {
            message.set("Choisissez une image PNG, JPEG ou WebP.".into());
            return;
        }
        clear_scene();
        if let Ok(url) = web_sys::Url::create_object_url_with_blob(&file) {
            background.set(url);
        }
    };
    let parts = Memo::new(move |_| {
        let mut v = if screen.get() == 15 {
            menu_parts(&menu.get(), band.get() != 0, &form.get())
        } else {
            canvas_parts(screen.get())
        };
        let page = usize::from(band.get());
        option_parts(screen.get(), &mut v, page);
        for (prefix, name) in [
            ("field-", "Ligne"),
            ("action-", "Choix"),
            ("stat-", "Information"),
            ("slot-", "Case"),
            ("marker-", "Repère"),
            ("place-", "Lieu"),
        ] {
            let count = v.iter().filter(|p| p.id.starts_with(prefix)).count();
            if page == 0 || screen.get() == 14 {
                continue;
            }
            for (n, item) in v
                .iter_mut()
                .filter(|p| p.id.starts_with(prefix))
                .enumerate()
            {
                let index = page * count + n;
                item.id = format!("{prefix}{index}");
                item.label = format!("{name} {}", index + 1);
            }
        }
        expand_board(screen.get(), &mut v);
        form.with(|f| layer_list(&mut v, f.screen(screen.get())));
        // Keep runtime-only targets editable during a refresh, including entries
        // introduced by a longer list than the illustrative work plan.
        if live.get() && screen.get() != 15 {
            bounds.with(|rects| {
                let mut n = 0;
                for (id, rect) in rects {
                    if v.iter().any(|p| &p.id == id) {
                        continue;
                    }
                    n += 1;
                    let label = if id.starts_with("stat-") {
                        "Information"
                    } else if id.starts_with("action-") {
                        "Commande"
                    } else if id.starts_with("slot-") {
                        "Case"
                    } else {
                        "Élément du jeu"
                    };
                    v.push(CanvasPart {
                        id: id.clone(),
                        label: format!("{label} · {n}"),
                        rect: rect.map(|r| (r * 10.).round() as i16),
                        kind: "outline",
                    });
                }
            });
        }
        v
    });
    let pick = RwSignal::new(1usize);
    let current = move || parts.with(|v| v.get(pick.get()).unwrap_or(&v[0]).clone());
    let preview = RwSignal::new(None::<(String, ScreenPart)>);
    let read = move |id: &str| {
        if let Some(part) =
            preview.with(|p| p.as_ref().filter(|(k, _)| k == id).map(|(_, v)| v.clone()))
        {
            return part;
        }
        form.with(|f| {
            f.screen(screen.get())
                .and_then(|d| d.parts.get(id))
                .cloned()
                .unwrap_or_default()
        })
    };
    let value = move || read(&current().id);
    let write = move |id: &str, next: ScreenPart| {
        if live.get_untracked() {
            queued.set(true);
        }
        form.update(|f| write_layer(f, screen.get_untracked(), id, next));
    };
    let change = move |next: ScreenPart| write(&current().id, next);
    let drag = RwSignal::new(None::<(u8, CanvasPart, ScreenPart, i32, i32, f64, f64, bool)>);
    Effect::new(move |_| {
        screen.track();
        live.set(false);
        bounds.set(WidgetBounds::new());
        queued.set(false);
        filter.set(String::new());
        band.set(0);
        preview.set(None);
        pick.set(1);
        drag.set(None);
    });
    let motion = window_event_listener(leptos::ev::pointermove, move |event| {
        let Some((s, item, mut edit, x, y, w, h, resize)) = drag.get_untracked() else {
            return;
        };
        if !event.is_primary() {
            return;
        }
        if s != screen.get_untracked() || event.buttons() == 0 {
            drag.set(None);
            preview.set(None);
            return;
        }
        // A pointer displacement is in viewport pixels. Undo the rotations of the
        // ancestors first, and the item's own rotation only for its resize handle.
        let mut angle = if resize { f64::from(edit.rotation) } else { 0. };
        let mut name = item.id.clone();
        for _ in 0..8 {
            let Some(parent) = widget_parent(s, &name) else {
                break;
            };
            angle += f64::from(read(&parent).rotation);
            name = parent;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        let (mx, my) = (
            f64::from(event.client_x() - x),
            f64::from(event.client_y() - y),
        );
        let dx = ((mx * cos + my * sin) * 1000. / w)
            .round()
            .clamp(-2000., 2000.) as i16;
        let dy = ((my * cos - mx * sin) * 1000. / h)
            .round()
            .clamp(-2000., 2000.) as i16;
        if resize {
            for (i, d) in [dx, dy].into_iter().enumerate() {
                edit.size[i] = (i32::from(edit.size[i])
                    + 200 * i32::from(d) / i32::from(item.rect[2 + i].max(1)))
                .clamp(25, 300) as u16;
            }
        } else {
            for (i, d) in [dx, dy].into_iter().enumerate() {
                edit.offset[i] = (edit.offset[i] + d).clamp(-1000, 1000);
            }
        }
        preview.set(Some((item.id, edit)));
    });
    let stop = move || {
        preview.set(None);
        drag.set(None);
    };
    let release = window_event_listener(leptos::ev::pointerup, move |event| {
        if !event.is_primary() {
            return;
        }
        if drag.get_untracked().is_some()
            && let Some((id, v)) = preview.get_untracked()
        {
            write(&id, v);
        }
        stop();
    });
    let cancel = window_event_listener(leptos::ev::pointercancel, move |_| stop());
    let blur = window_event_listener(leptos::ev::blur, move |_| stop());
    let escape = window_event_listener(leptos::ev::keydown, move |event| {
        if event.key() == "Escape" {
            stop();
        }
    });
    on_cleanup(move || {
        motion.remove();
        release.remove();
        cancel.remove();
        blur.remove();
        escape.remove();
    });
    view! {
    <div class="layout-workshop" data-motion=move ||watching.get().to_string() data-play=move ||play.get().to_string() data-native=move ||native.get().to_string()>
    <div class="layout-mode">
    <button type="button" aria-pressed=move ||(!live.get()).to_string() on:click=move |_|{stop_motion();live.set(false);queued.set(false);native.set(false);play.set(false);message.set(String::new());}>"Plan de travail"</button>
    <Show when=move ||screen.get()!=15>
    <button type="button" aria-pressed=move ||live.get().to_string() disabled=move ||busy.get() on:click=move |_|{live.set(true);render(false);}>"Rendu du jeu"</button>
    </Show>
    <button type="button" aria-pressed=move ||play.get().to_string() on:click=move |_|play.update(|v|*v=!*v)>{move ||if play.get(){"Revenir à l’édition"}else{"Vue joueur"}}</button>
    <Show when=move ||screen.get()==15>
    <label class="layout-resume"><input type="checkbox" prop:checked=move ||band.get()!=0 on:change=move |e|{band.set(u16::from(event_target_checked(&e)));pick.set(1);filter.set(String::new());}/>"Partie à reprendre"</label>
    </Show>
    <Show when=move ||matches!(screen.get(),2|3|5|6|16|17|19..=21) && !watching.get()>
    <button type="button" disabled=move ||busy.get() || queued.get() on:click=move |_|{live.set(true);render(true);}>{move ||if matches!(screen.get(),2|3|16|17|19..=21){"Faire tourner le personnage"}else{"Tourner la page"}}</button>
    </Show>
    <Show when=move ||watching.get()>
    <button type="button" on:click=move |_|{if frame.get()==11{frame.set(0);}running.update(|v|*v=!*v);}>{move ||if running.get(){"Pause"}else if frame.get()==11{"Rejouer"}else{"Lire"}}</button>
    <input type="range" min="0" max="11" step="1" aria-label="Image de l’animation" prop:value=move ||frame.get().to_string() on:input=move |e|{running.set(false);frame.set(event_target_value(&e).parse::<u32>().unwrap_or_default().min(11));}/>
    <button type="button" on:click=move |_|{stop_motion();live.set(native.get());message.set(if native.get(){"Rendu du moteur".to_owned()}else{String::new()});}>"Fermer l’animation"</button>
    </Show>
    <Show when=move ||screen.get()==14>
    <select aria-label="Page de réglages" prop:value=move ||band.get().to_string() on:change=move |e|{if let Ok(n)=event_target_value(&e).parse::<u16>(){band.set(n.min(6));pick.set(0);filter.set(String::new());if live.get_untracked(){queued.set(true);}}}>
    {["Préférences joueur","Profils graphiques","Adaptation et anticrénelage","Lumière et couleur","Netteté et brume","Lumière et mouvement","Eau et réfraction"].into_iter().enumerate().map(|(i,name)|view!{<option value=i.to_string()>{name}</option>}).collect_view()}
    </select>
    </Show>
    <label>"Fond d’essai"<input type="file" accept="image/png,image/jpeg,image/webp" on:change=scene/></label>
    <button type="button" disabled=move ||background.get().is_empty() on:click=move |_|clear_scene()>"Retirer le fond"</button>
    <output aria-live="polite">{move ||if queued.get(){"Actualisation du rendu…".to_owned()}else if message.get().is_empty(){if screen.get()==15{"Aperçu du menu du lanceur".to_owned()}else{"Disposition indicative · relancez le rendu après une retouche.".to_owned()}}else{message.get()}}</output>
    </div>
    <div class="layout-desk">
    <div class="layout-board" aria-label="Disposition des éléments" data-resume=move ||(screen.get()==15 && band.get()!=0).to_string() data-screen=move ||screen.get().to_string() data-native=move ||native.get().to_string() style=scene_style>
    <canvas class="layout-film" aria-label="Séquence rendue par le moteur" width="3200" height="1350" node_ref=strip style=move ||format!("left:-{}%;top:-{}%;",frame.get()%4*100,frame.get()/4*100)></canvas>
    <canvas class="layout-render" width="1920" height="1080" node_ref=canvas></canvas>
    <For each=move ||parts.get().into_iter().enumerate() key=move |(i,part)|(*i,part.id.clone(),part.rect,part.kind,part.label.clone()) children=move |(i,item)|{
       let key=StoredValue::new(item.clone());
       let kind=item.kind;
       let [x,y,w,h]=item.rect;
       let style=move ||{
        if native.get() && let Some([l,t,w,h])=key.with_value(|p|bounds.with(|b|b.get(&p.id).copied())){
            let z=if pick.get()==i {100}else{10+(80./(1.+w*h/100.)) as i32};
            let shift=if let Some((_,_,base,_,_,_,_,_))=drag.get() && let Some((id,v))=preview.get() && key.with_value(|p|p.id==id){
                format!("transform:translate({}cqw,{}cqw) scale({},{});",f32::from(v.offset[0]-base.offset[0])/10.,f32::from(v.offset[1]-base.offset[1])*0.05625,f32::from(v.size[0])/f32::from(base.size[0]),f32::from(v.size[1])/f32::from(base.size[1]))
            }else{String::new()};
            let mut id=key.with_value(|p|p.id.clone());
            let mut angle=i32::from(read(&id).rotation);
            for _ in 0..8 {
                let Some(parent)=widget_parent(screen.get(),&id) else {break};
                angle+=i32::from(read(&parent).rotation);
                id=parent;
            }
            return format!("left:{l}%;top:{t}%;width:{w}%;height:{h}%;z-index:{z};rotate:{angle}deg;{shift}");
        }
        let draft=key.with_value(|p|read(&p.id));
        let [dx,dy]=draft.offset;
        let [sx,sy]=draft.size;
        let mut cx=f32::from(x+dx)+f32::from(w)/2.;
        let mut cy=f32::from(y+dy)+f32::from(h)/2.;
        let mut scale_x=f32::from(sx)/100.;
        let mut scale_y=f32::from(sy)/100.;
        let mut angle=f32::from(draft.rotation);
        let mut alpha=f32::from(draft.opacity)/100.;
        key.with_value(|p|parts.with(|all|{
         let mut name=p.id.clone();
         for _ in 0..8{
            let Some(parent)=widget_parent(screen.get(),&name) else{break;};
            let Some(container)=all.iter().find(|q|q.id==parent) else{break;};
            let [ax,ay,aw,ah]=container.rect;
            let (mx,my)=(f32::from(ax)+f32::from(aw)/2.,f32::from(ay)+f32::from(ah)/2.);
            let t=read(&parent);
            let (rx,ry)=(f32::from(t.size[0])/100.,f32::from(t.size[1])/100.);
            let (sin,cos)=f32::from(t.rotation).to_radians().sin_cos();
            let (xx,yy)=((cx-mx)*rx,(cy-my)*ry);
            cx=mx+xx*cos-yy*sin*9./16.+f32::from(t.offset[0]);
            cy=my+xx*sin*16./9.+yy*cos+f32::from(t.offset[1]);
            angle+=f32::from(t.rotation);
            alpha*=f32::from(t.opacity)/100.;
            scale_x*=rx;scale_y*=ry;
            name=parent;
         }
        }));

        let tint=draft.tint.or_else(|| key.with_value(|p|if screen.get()==15 {p.id.strip_suffix("-caption").and_then(|k|read(k).tint)} else {None})).or_else(|| key.with_value(|p|p.id.rsplit_once('-').filter(|(k,_)|matches!(*k,"vital-life"|"vital-energy"|"stat-value-1"|"stat-value-2")).and_then(|(k,_)|read(k).tint)));
        let color=tint.map_or_else(String::new,|[r,g,b]|format!("--part-tint:rgb({r},{g},{b});"));
        let z=if pick.get()==i && !matches!(kind,"frame"|"book"|"outline"){60}else{21+draft.layer};
        let extras=layer_css(&draft);
        let sprite=draft.icon.filter(|_| screen.get()!=15).map(marine_sprite).unwrap_or_default();
        let opacity=if alpha<1.{format!("opacity:{alpha};")}else{String::new()};
        format!("left:{}%;top:{}%;width:{}%;height:{}%;transform:rotate({angle}deg) scale({},{});z-index:{z};{color}{opacity}{sprite}{extras}",(cx-f32::from(w)/2.)/10.,(cy-f32::from(h)/2.)/10.,f32::from(w)/10.,f32::from(h)/10.,scale_x,scale_y)
       };
       let label=item.label.clone();
       let captioned=matches!(kind,"button"|"text"|"slot"|"life"|"energy"|"ink") && key.with_value(|p|option_captioned(&p.id) || ["tab-","gear-","goods-","filter-","action-","stat-","entry-"].iter().any(|a|p.id.starts_with(a)) || matches!(p.id.as_str(),"close"|"save"|"quit"|"resume"|"compatible"|"fresh") && screen.get_untracked()!=15);
       let caption=move || key.with_value(|p|{
           let n=screen.get();
           let edit=read(&p.id);
           if edit.picture.is_some(){return String::new();}
           if let Some(text)=edit.caption {return text;}
           if let Some(icon)=edit.icon {return if n==15 {MENU_SYMBOLS[usize::from(icon)].to_owned()}else{String::new()};}
           if n==15 && p.kind=="menu-caption" {return p.label.trim_start_matches("Texte · ").to_owned();}
           if n==15 && p.kind=="menu-icon" {return match p.id.as_str(){"new-icon"=>"➤","load-icon"=>"⚓","multiplayer-icon"=>"♟♟","settings-icon"=>"⚙","quit-icon"=>"⏻",_=>"✦"}.to_owned();}
           if n==15 && p.kind=="button" && p.id!="refresh" {return String::new();}
           if n==15 && p.id=="summary"{return menu.with(|m|m.summary.clone());}
           let title=form.with(|f|f.screen(n).map(|d|d.title.clone()).filter(|s|!s.trim().is_empty())).unwrap_or_else(||if n==15{menu.with(|m|m.title.clone())}else{names[usize::from(n-1)].to_owned()});
           identity.with(|v|display_caption(n,p,&title,v.as_ref().map_or("Joueur",|(_,name)|name)))
       });
       let present=move ||key.with_value(|p|{
           if read(&p.id).hidden {return false;}
           if screen.get()==15 {return menu.with(|m|menu_present(m,band.get()!=0,&form.get(),&p.id));}
           !native.get() ||bounds.with(|b|b.contains_key(&p.id))
       });

       view!{
         <button type="button" class="layout-part" data-look=kind data-part=item.id.clone() data-over=move ||key.with_value(|p|read(&p.id).hover.is_some().to_string())
           data-signature=move || if screen.get()==15 && key.with_value(|p|p.id=="title") && form.with(|f| f.screen(15).is_some_and(|d| !d.title.trim().is_empty())) {menu.with(|m|m.title.clone())} else {String::new()} data-captioned=captioned.to_string()
           tabindex=move ||if play.get(){"-1"}else{"0"} data-present=move ||present().to_string() style=style title=label.clone()
           aria-label=label.clone() aria-pressed=move ||(pick.get()==i).to_string()
           on:click=move |_|pick.set(i)
           on:pointerdown=move |e:web_sys::PointerEvent|{
             if e.button()!=0{return;}
             let Some(node)=e.target().and_then(|t|t.dyn_into::<web_sys::Element>().ok()).and_then(|n|n.closest(".layout-part").ok().flatten()) else{return};
             let Some(parent)=node.parent_element() else{return};
             let r=parent.get_bounding_client_rect();
             let sizing=e.target().and_then(|t|t.dyn_into::<web_sys::Element>().ok()).is_some_and(|t|t.has_attribute("data-resize"));
             if r.width()<1.||r.height()<1.{return;}
             if !e.is_primary(){return;} let _=node.set_pointer_capture(e.pointer_id());e.stop_propagation();
             pick.set(i);
             let mut target=key.get_value();
             let mut name=target.id.clone();
             let mut scale=[1.0;2];
             for _ in 0..8 {
                let Some(parent)=widget_parent(screen.get_untracked(),&name) else {break};
                let t=read(&parent);
                scale[0]*=f64::from(t.size[0])/100.;
                scale[1]*=f64::from(t.size[1])/100.;
                name=parent;
             }
             let initial=value();
             if native.get_untracked() && let Some([l,t,w,h])=bounds.with_untracked(|b|b.get(&target.id).copied()){
                target.rect=[(10.*l) as i16,(10.*t) as i16,(1000.*w/f32::from(initial.size[0])/scale[0] as f32).round().max(1.) as i16,(1000.*h/f32::from(initial.size[1])/scale[1] as f32).round().max(1.) as i16];
             }
             drag.set(Some((screen.get_untracked(),target,initial,e.client_x(),e.client_y(),r.width()*scale[0],r.height()*scale[1],sizing)));
           }
           on:keydown=move |e:web_sys::KeyboardEvent|{
               let (axis,dir)=match e.key().as_str(){"ArrowLeft"=>(0,-1),"ArrowRight"=>(0,1),"ArrowUp"=>(1,-1),"ArrowDown"=>(1,1),_=>return};
               e.prevent_default(); e.stop_propagation();pick.set(i);let mut next=value();
               next.offset[axis]=(next.offset[axis]+dir*if e.shift_key(){10}else{1}).clamp(-1000,1000);
               change(next);
           }>
           <span style=move ||key.with_value(|p|{
              let edit=read(&p.id);
              let mut style=String::new();
              if edit.font_percent!=100 {style.push_str(&format!("font-size:{}%;",edit.font_percent));}
              if edit.shadow {style.push_str("text-shadow:1px 2px 3px #000;");}
              style
           })>{caption}</span><i data-resize="" aria-hidden="true"></i>
         </button>
       }
    }/>
    </div>
    <small>"Glissez un élément pour le déplacer. Tirez sa poignée pour le redimensionner. Les flèches affinent la position. Maj multiplie le pas par dix."</small>
    <small>"Le fond d’essai reste dans le Studio. Le rendu utilise le brouillon de la carte sans toucher à la partie."</small>
    </div>
    <div class="layout-inspector">
    <label>"Rechercher un élément"
    <input type="search" placeholder="Nom, case, valeur…" prop:value=move ||filter.get() on:input=move |e|filter.set(event_target_value(&e))/>
    </label>
    {move ||{
      let q=filter.get().trim().to_lowercase();
      if q.is_empty(){return None;}
      let hits=parts.with(|v|v.iter().enumerate().filter(|(_,part)|part.label.to_lowercase().contains(&q)).map(|(i,part)|(i,part.label.clone())).collect::<Vec<_>>());
      Some(view!{<div class="layout-matches">
        {hits.is_empty().then(||view!{<small>"Aucun élément sur cette page."</small>})}
        {hits.into_iter().map(|(i,name)|view!{<button type="button" on:click=move |_|{pick.set(i);filter.set(String::new());}>{name}</button>}).collect_view()}
      </div>})
    }}
    <label>"Élément"
    <select aria-label="Élément à modifier" prop:value=move ||pick.get().to_string() on:change=move |e|{if let Ok(n)=event_target_value(&e).parse::<usize>(){pick.set(n)}}>
    {move ||parts.get().into_iter().enumerate().map(|(i,p)|view!{<option value=i.to_string()>{p.label}</option>}).collect_view()}
    </select></label>
    <Show when=move || parts.with(|v|v.iter().any(|p|["action-","slot-","stat-","marker-","field-"].iter().any(|prefix|p.id.starts_with(prefix))))>
    <label>"Série de lignes ou de cases"
      <input type="number" min="1" max="64" prop:value=move ||(band.get()+1).to_string()
       on:change=move |e|{if let Ok(n)=event_target_value(&e).parse::<u16>(){band.set(n.clamp(1,64)-1);filter.set(String::new());}}/>
    </label>
    </Show>
    <div class="layout-values">
    {["Décalage X","Décalage Y","Largeur (%)","Hauteur (%)","Plan"].into_iter().enumerate().map(move |(n,name)|{
    let (lo,hi)=match n{0|1=>(-1000,1000),2|3=>(25,300),_=>(-20,20)};
    view!{
    <label>{name}<input type="number" min=lo max=hi step="1" prop:value=move ||{let v=value();match n{0|1=>v.offset[n].to_string(),2|3=>v.size[n-2].to_string(),_=>v.layer.to_string()}}
    on:change=move |e|{if let Ok(v)=event_target_value(&e).parse::<i32>(){let mut p=value();let v=v.clamp(lo,hi);match n{0|1=>p.offset[n]=v as i16,2|3=>p.size[n-2]=v as u16,_=>p.layer=v as i16}change(p);}}/></label>
    }
    }).collect_view()}
    <label>"Teinte"<input type="color" prop:value=move ||{let [r,g,b]=value().tint.unwrap_or([241,202,135]);format!("#{r:02x}{g:02x}{b:02x}")}
    on:input=move |e|{if let Some(v)=event_target_value(&e).strip_prefix('#').and_then(|x|u32::from_str_radix(x,16).ok()){let [_,r,g,b]=v.to_be_bytes();let mut p=value();p.tint=Some([r,g,b]);change(p);}}/></label>
    </div>
    {part_appearance(screen,current,value,change)}
    {camera_controls(screen,current,value,change)}
    {part_effects(screen,current,value,change)}
    {layer_controls(screen,form,parts,pick,current,value,change,live,queued)}
    <div class="layout-reuse">
    <button type="button" on:click=move |_|{let mut p=value();p.size=[100;2];change(p);}> "Taille initiale"</button>
    <button type="button" disabled=move ||value().tint.is_none() on:click=move |_|{let mut p=value();p.tint=None;change(p);}>"Teinte initiale"</button>
    </div>
    <button type="button" on:click=move |_|copied.set(Some((current().label,value())))>"Copier le style"</button>
    <Show when=move ||copied.with(Option::is_some)>
    <small>{move ||copied.with(|c|c.as_ref().map(|(name,_)|format!("Style de « {name} »")))}</small>
    <div class="layout-reuse">
    <button type="button" on:click=move |_|{if let Some((_,src))=copied.get(){let mut p=value();p.size=src.size;change(p);}}>"Coller la taille"</button>
    <button type="button" on:click=move |_|{if let Some((_,src))=copied.get(){let mut p=value();p.tint=src.tint;change(p);}}>"Coller la teinte"</button>
    </div>
    </Show>
    <button type="button" on:click=move |_|{if let Some((_,src))=copied.get(){let mut p=value();p.opacity=src.opacity;p.rotation=src.rotation;p.tint=src.tint;p.size=src.size;p.font_percent=src.font_percent;p.shadow=src.shadow;p.font=src.font;p.motion=src.motion;p.amplitude=src.amplitude;p.period_ms=src.period_ms;p.hover=src.hover;p.corners=src.corners;p.edges=src.edges;change(p);}} disabled=move ||copied.with(Option::is_none)>"Coller le style complet"</button>
    <button type="button" on:click=move |_|{let p=value();let mut reset=ScreenPart{group:p.group,..Default::default()};if p.custom!=0{reset.custom=p.custom;reset.caption=p.caption;reset.picture=p.picture;reset.source_name=p.source_name;}change(reset);}>"Rétablir cet élément"</button>
    </div>
    </div>
    }
}
