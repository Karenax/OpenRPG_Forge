// Settings panels are mutually exclusive in the game. Keep them separate here
// so the five pages do not stack and each control retains a permanent key.
fn option_parent(screen: u8, id: &str) -> Option<String> {
    if let Some(base) = id
        .strip_suffix("-caption")
        .or_else(|| id.strip_suffix("-track"))
        .or_else(|| id.strip_suffix("-fill"))
        .or_else(|| id.strip_suffix("-value"))
        .or_else(|| id.strip_suffix("-up"))
        .or_else(|| id.strip_suffix("-down"))
    {
        return Some(base.to_owned());
    }
    if let Some(n) = id
        .strip_prefix("field-")
        .or_else(|| id.strip_prefix("reading-"))
    {
        return Some(if n == "0" {
            "body".to_owned()
        } else {
            format!("row-{n}")
        });
    }
    match id {
        "panel" | "graphics-panel" => None,
        "graphics-emblem" | "graphics-title" => Some("graphics-heading"),
        "graphics-4" | "graphics-5" | "graphics-18" => Some("graphics-actions"),
        "title" | "step" | "emblem" if screen != 14 => Some("heading"),
        "help" | "message" => Some("body"),
        _ if id.starts_with("phase-") => Some("phases"),
        "graphics-0" | "graphics-1" | "graphics-2" | "graphics-3" | "graphics-advice" => {
            Some("graphics-profiles")
        }
        "graphics-8" | "graphics-9" => Some("graphics-pages"),
        "graphics-pages" | "graphics-page" => Some("graphics-advanced"),
        "avatar" | "body" if matches!(screen, 16 | 17 | 19..=21) => Some("folio-content"),
        _ if id.starts_with("row-") => Some("body"),
        _ if id.starts_with("option-") => Some("folio-actions"),
        _ if id.starts_with("adjust-") => Some("graphics-advanced"),
        _ if id.starts_with("graphics-") => Some("graphics-panel"),
        _ => Some("panel"),
    }
    .map(str::to_owned)
}
fn option_captioned(id: &str) -> bool {
    ["option-", "graphics-", "setting-", "adjust-", "phase-"]
        .iter()
        .any(|prefix| {
            id.strip_prefix(prefix)
                .is_some_and(|tail| tail.parse::<usize>().is_ok())
        })
        || id.ends_with("-up")
        || id.ends_with("-down")
}
fn option_element(
    out: &mut Vec<CanvasPart>,
    id: &str,
    caption: &str,
    rect: [i16; 4],
    kind: &'static str,
) {
    out.push(CanvasPart {
        id: id.to_owned(),
        label: caption.to_owned(),
        rect,
        kind,
    });
}
fn option_button(out: &mut Vec<CanvasPart>, id: &str, caption: &str, rect: [i16; 4]) {
    let [x, y, w, h] = rect;
    option_element(out, id, &format!("Bouton · {caption}"), rect, "button");
    option_element(
        out,
        &format!("{id}-caption"),
        caption,
        [x + 2, y + 2, w - 4, h - 4],
        "caption",
    );
}
fn option_parts(screen: u8, out: &mut Vec<CanvasPart>, band: usize) {
    if !matches!(screen, 14 | 16..=23) {
        return;
    }
    out.clear();
    if screen == 14 {
        if band == 0 {
            preference_parts(out);
        } else {
            display_parts(out, band.min(6));
        }
        return;
    }
    let creation = !matches!(screen, 18 | 22 | 23);
    let x = if creation { 175 } else { 225 };
    let width = 1000 - 2 * x;
    let page = [x, 80, width, 840];
    option_element(out, "panel", "Ensemble", page, "outline");
    option_element(out, "rim", "Cadre orné", page, "frame");
    option_element(
        out,
        "heading",
        "Bandeau",
        [x + 20, 106, width - 40, 67],
        "button",
    );
    option_element(out, "emblem", "Emblème", [x + 25, 112, 31, 55], "icon");
    option_element(
        out,
        "title",
        "Titre",
        [x + 67, 110, width - 185, 57],
        "title",
    );
    if creation {
        option_element(
            out,
            "phases",
            "Étapes de création",
            [x + 20, 177, width - 40, 34],
            "outline",
        );
        for (i, label) in (0i16..).zip(["Personnage", "Compétences", "Talent", "Finalisation"]) {
            let slot = (width - 40) / 4;
            option_button(
                out,
                &format!("phase-{i}"),
                label,
                [x + 20 + i * slot, 177, slot - 4, 34],
            );
        }
        option_element(
            out,
            "step",
            "Étape",
            [x + width - 117, 112, 90, 50],
            "readout",
        );
        option_element(
            out,
            "folio-content",
            "Informations et portrait",
            [x + 20, 215, width - 40, 358],
            "outline",
        );
        option_element(
            out,
            "avatar",
            "Aperçu 3D",
            [x + width - 234, 239, 197, 311],
            "portrait",
        );
    }
    let w = if creation { width - 271 } else { width - 49 };
    option_element(
        out,
        "body",
        "Informations",
        [x + 23, 218, w, 352],
        "outline",
    );
    for n in 0..10 {
        let idx = 10 * band + usize::try_from(n).unwrap_or_default();
        if idx != 0 {
            option_element(
                out,
                &format!("row-{idx}"),
                &format!("Fond de ligne {}", idx + 1),
                [x + 25, 221 + n * 27, w - 4, 27],
                "outline",
            );
        }
        option_element(
            out,
            &format!("field-{n}"),
            &format!("Ligne {}", n + 1),
            [
                x + 26,
                222 + n * 27,
                if n == 0 && band == 0 {
                    w - 6
                } else {
                    w * 6 / 10
                },
                25,
            ],
            "caption",
        );
        if idx != 0 {
            option_element(
                out,
                &format!("reading-{idx}"),
                &format!("Valeur {}", idx + 1),
                [x + 26 + w * 6 / 10, 222 + n * 27, w * 4 / 10 - 6, 25],
                "readout",
            );
        }
    }
    option_element(
        out,
        "message",
        "Message",
        [x + 26, 497, w - 6, 31],
        "readout",
    );
    option_element(
        out,
        "help",
        "Raccourcis",
        [x + 26, 533, w - 6, 32],
        "caption",
    );
    let labels: &[&str] = if creation {
        &[
            "Précédent",
            "Suivant",
            "Haut",
            "Bas",
            "−",
            "+",
            "Principal",
            "Secondaire",
            "Bonus",
            "Retirer",
            "Valider",
            "Rechercher",
            "Domaine",
            "Garder le brouillon",
            "Nouveau brouillon",
            "Réinitialiser l’apparence",
            "Tourner à gauche",
            "Tourner à droite",
        ]
    } else {
        &[
            "Compétences",
            "Talents",
            "Caractéristiques",
            "Haut",
            "Bas",
            "Valider",
            "Fermer",
        ]
    };
    option_element(
        out,
        "folio-actions",
        "Barre des commandes",
        [x + 19, 582, width - 38, if creation { 291 } else { 116 }],
        "outline",
    );
    let slot = (width - 40) / 4;
    for (n, title) in (0i16..).zip(labels) {
        option_button(
            out,
            &format!("option-{n}"),
            title,
            [x + 21 + n % 4 * slot, 586 + n / 4 * 58, slot - 4, 51],
        );
    }
}
fn preference_parts(out: &mut Vec<CanvasPart>) {
    let page = [250, 50, 500, 900];
    option_element(out, "panel", "Préférences", page, "outline");
    option_element(out, "rim", "Cadre orné", page, "frame");
    option_element(
        out,
        "title",
        "Préférences joueur",
        [271, 73, 458, 31],
        "title",
    );
    option_element(
        out,
        "setting-help",
        "Aide à la navigation",
        [271, 105, 458, 22],
        "caption",
    );
    option_element(
        out,
        "setting-top",
        "Filet supérieur",
        [270, 132, 460, 3],
        "rule",
    );
    let rows = [
        "Profil",
        "Sous-titres",
        "Nom du locuteur",
        "Taille du texte",
        "Sensibilité",
        "Réduire les mouvements de caméra",
        "Avancer",
        "Reculer",
        "Gauche",
        "Droite",
        "Langue",
        "Volume général",
        "Voix",
        "Musique",
        "Effets",
        "Réponses du village",
        "Port du service local",
        "Modèle local",
        "Enregistrer",
        "Valeurs initiales",
        "Annuler les modifications",
        "Fermer",
    ];
    for (n, title) in (0i16..).zip(rows) {
        let y = 144 + n * 32;
        let key = format!("setting-{n}");
        option_element(
            out,
            &key,
            &format!("Fond · {title}"),
            [270, y, 460, 29],
            "button",
        );
        option_element(
            out,
            &format!("{key}-caption"),
            title,
            [276, y + 2, if n < 18 { 271 } else { 448 }, 25],
            "caption",
        );
        let gauge = matches!(n,1..=5 | 11..=14);
        if gauge {
            option_element(
                out,
                &format!("{key}-track"),
                &format!("Jauge · {title}"),
                [550, y + 8, 100, 12],
                "rule",
            );
            option_element(
                out,
                &format!("{key}-track-fill"),
                &format!("Niveau · {title}"),
                [551, y + 9, 72, 10],
                "energy",
            );
        }
        if n < 18 {
            option_element(
                out,
                &format!("{key}-value"),
                &format!("Valeur · {title}"),
                if gauge {
                    [654, y + 2, 69, 25]
                } else {
                    [550, y + 2, 173, 25]
                },
                "readout",
            );
        }
    }
    option_element(
        out,
        "setting-bottom",
        "Filet inférieur",
        [270, 858, 460, 3],
        "rule",
    );
    option_element(
        out,
        "status",
        "État des réglages",
        [270, 872, 460, 42],
        "caption",
    );
}
fn display_parts(out: &mut Vec<CanvasPart>, band: usize) {
    use forge_engine::source_graphics::Control;
    let page = [324, 90, 352, 820];
    option_element(out, "graphics-panel", "Affichage", page, "outline");
    option_element(out, "graphics-rim", "Cadre orné", page, "frame");
    option_element(
        out,
        "graphics-heading",
        "Bandeau d’affichage",
        [348, 114, 304, 59],
        "button",
    );
    option_element(
        out,
        "graphics-emblem",
        "Rose des vents",
        [353, 120, 25, 45],
        "icon",
    );
    option_element(
        out,
        "graphics-title",
        "Réglages graphiques",
        [381, 121, 265, 51],
        "title",
    );
    option_element(
        out,
        "graphics-top",
        "Filet supérieur",
        [348, 179, 304, 4],
        "rule",
    );
    option_element(
        out,
        "graphics-terrain",
        "État du terrain",
        [348, 192, 304, 32],
        "caption",
    );
    option_button(
        out,
        "graphics-6",
        "Réessayer le terrain",
        [348, 228, 304, 43],
    );
    if band == 1 {
        option_element(
            out,
            "graphics-profiles",
            "Liste des profils",
            [345, 279, 310, 269],
            "outline",
        );
        for (i, title) in (0i16..).zip(["Faible", "Moyen", "Élevé", "Ultra"]) {
            option_button(
                out,
                &format!("graphics-{i}"),
                title,
                [348, 282 + 53 * i, 304, 48],
            );
        }
        option_element(
            out,
            "graphics-advice",
            "Effet du changement de profil",
            [348, 500, 304, 44],
            "caption",
        );
        option_button(out, "graphics-7", "Réglages avancés", [348, 566, 304, 52]);
    } else {
        option_button(out, "graphics-7", "Retour aux profils", [348, 276, 304, 43]);
        option_element(
            out,
            "graphics-advanced",
            "Réglages de la page",
            [345, 321, 310, 314],
            "outline",
        );
        option_element(
            out,
            "graphics-page",
            &format!("Réglages {} / 5", band - 1),
            [348, 324, 304, 34],
            "readout",
        );
        for (row, control) in (0i16..).zip(Control::ALL.into_iter().skip((band - 2) * 4).take(4)) {
            let index = (band - 2) * 4 + usize::try_from(row).unwrap_or_default();
            let key = format!("adjust-{index}");
            let y = 364 + row * 55;
            let name = control.label();
            option_element(
                out,
                &key,
                &format!("Fond · {name}"),
                [348, y, 304, 50],
                "button",
            );
            option_element(
                out,
                &format!("{key}-caption"),
                name,
                [350, y + 2, 147, 46],
                "caption",
            );
            option_element(
                out,
                &format!("{key}-value"),
                &format!("Valeur · {name}"),
                [538, y + 2, 75, 46],
                "readout",
            );
            for (direction, label, x) in [("down", "−", 500), ("up", "+", 616)] {
                let id = format!("{key}-{direction}");
                option_element(
                    out,
                    &id,
                    &format!("Bouton {label} · {name}"),
                    [x, y + 3, 33, 44],
                    "button",
                );
                option_element(
                    out,
                    &format!("{id}-caption"),
                    &format!("{label} · {name}"),
                    [x + 3, y + 5, 27, 40],
                    "caption",
                );
            }
        }
        option_element(
            out,
            "graphics-pages",
            "Navigation des réglages",
            [346, 585, 308, 49],
            "outline",
        );
        option_button(out, "graphics-8", "Page précédente", [348, 588, 149, 43]);
        option_button(out, "graphics-9", "Page suivante", [503, 588, 149, 43]);
    }
    option_element(
        out,
        "graphics-bottom",
        "Filet inférieur",
        [348, 648, 304, 4],
        "rule",
    );
    option_element(
        out,
        "graphics-status",
        "État du rendu",
        [348, 665, 304, 61],
        "readout",
    );
    option_element(
        out,
        "graphics-actions",
        "Commandes d’affichage",
        [344, 737, 310, 72],
        "outline",
    );
    option_button(out, "graphics-4", "Appliquer", [348, 740, 84, 66]);
    option_button(
        out,
        "graphics-18",
        "Restaurer l’affichage",
        [437, 740, 135, 66],
    );
    option_button(out, "graphics-5", "Fermer", [577, 740, 75, 66]);
    option_element(
        out,
        "graphics-help",
        "Raccourcis",
        [348, 820, 304, 53],
        "caption",
    );
}
