// Launcher actions keep their IDs and selection index while the author switches
// between an empty and a resumable player profile. The profile is never read.
fn menu_present(
    sample: &MenuSample,
    resume: bool,
    config: &forge_gameplay::GameInterface,
    id: &str,
) -> bool {
    if let Some(action) = id.strip_suffix("-icon") {
        return config.screen(15).is_none_or(|d| d.show_art) && (action != "resume" || resume);
    }
    match id.strip_suffix("-caption").unwrap_or(id) {
        "resume" => resume,
        "summary" => {
            !sample.summary.trim().is_empty()
                || config
                    .screen(15)
                    .and_then(|d| d.parts.get("summary"))
                    .is_some_and(|p| p.caption.is_some())
        }
        "logo" => {
            sample.logo.is_some()
                || config
                    .screen(15)
                    .and_then(|d| d.parts.get("logo"))
                    .is_some_and(|p| p.picture.is_some())
        }
        "compass" => config.screen(15).is_none_or(|d| d.show_art),
        _ => true,
    }
}

fn menu_parts(
    sample: &MenuSample,
    resume: bool,
    config: &forge_gameplay::GameInterface,
) -> Vec<CanvasPart> {
    // The edit plane is 1920 × 1080. These are the normalized bounds of
    // .voyage-home and .main-menu, with the launcher’s 2.2vw horizontal inset.
    let design = config.screen(15).cloned().unwrap_or_default();
    let width = i16::from(design.width_percent) * 260 / 100;
    let inner = width - 44;
    let center = 40 + width / 2;
    let continuing = if resume { 1 } else { 0 };
    let compass = if design.show_art { 120 } else { 0 };
    let logo = if menu_present(sample, resume, config, "logo") {
        170
    } else {
        0
    };
    let signature = if design.title.trim().is_empty() {
        0
    } else {
        42
    };
    let summary = if !menu_present(sample, resume, config, "summary") {
        0
    } else {
        74
    };
    let delta = logo + signature + compass - 120 + summary - 74 + continuing * 59;
    let height = 790 + delta;
    let top = ((1000 - height) / 2).max(10);
    let title_y = top + 48 + logo + signature + compass;
    let first = title_y + 109 + summary;
    let mut parts = Vec::with_capacity(25);
    let mut add = |id: &str, label: &str, rect, kind| {
        parts.push(CanvasPart {
            id: id.into(),
            label: label.into(),
            rect,
            kind,
        });
    };
    add("panel", "Ensemble", [40, top, width, height], "frame");
    let rose = inner * 88 / 100;
    add(
        "compass",
        "Rose des vents",
        [center - rose / 2, top + 39, rose, 120],
        "icon",
    );
    add("title", "Titre du jeu", [62, title_y, inner, 91], "title");
    add(
        "summary",
        "Présentation",
        [62, title_y + 109, inner, 52],
        "text",
    );
    for (row, id, label) in [
        (0, "new", "Jouer en solo"),
        (1, "resume", "Reprendre"),
        (1 + continuing, "load", "Charger une partie"),
        (2 + continuing, "multiplayer", "Multijoueur"),
        (3 + continuing, "settings", "Paramètres"),
        (4 + continuing, "quit", "Quitter"),
    ] {
        let y = first + row * 59;
        let inset = if design.show_art { 49 } else { 17 };
        add(id, label, [62, y, inner, 56], "button");
        add(
            &format!("{id}-icon"),
            &format!("Icône · {label}"),
            [79, y, 22, 56],
            "menu-icon",
        );
        add(
            &format!("{id}-caption"),
            &format!("Texte · {label}"),
            [62 + inset, y, inner - inset - 5, 56],
            "menu-caption",
        );
    }
    let status = first + 313 + continuing * 59;
    add(
        "status",
        "État de la partie",
        [62, status, inner, 26],
        "text",
    );
    add(
        "refresh",
        "Actualiser",
        [center - 32, status + 36, 65, 51],
        "button",
    );
    add("logo", "Logo", [62, top + 39 + compass, inner, 148], "slot");
    parts
}
