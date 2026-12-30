// Children use the same persistent IDs as nautical.rs. Expand *after* numbering the
// current series so that each grid item and each line keeps its own edits.
fn detail_parts(screen: u8, out: &mut Vec<CanvasPart>) {
    if matches!(screen, 14..=23) {
        return;
    }
    let parents = std::mem::take(out);
    for mut parent in parents {
        let [x, y, w, h] = parent.rect;
        let key = parent.id.clone();
        let name = parent.label.clone();
        let gear = key.starts_with("gear-");
        let trim = gear || matches!(key.as_str(), "bag" | "detail" | "tabs" | "list" | "details");
        if trim
            || key == "portrait-panel"
            || key == "vitals"
            || (screen == 2 && matches!(key.as_str(), "item-info" | "capacity"))
            || (matches!(screen, 5 | 6) && key == "body")
        {
            parent.kind = "group";
        }
        if key == "title" && !matches!(screen, 2 | 5 | 6 | 8) {
            parent.rect = [x, y + 16, w, h - 16];
        }
        out.push(parent);
        let mut add = |id: String, label: String, rect: [i16; 4], kind: &'static str| {
            out.push(CanvasPart {
                id,
                label,
                rect,
                kind,
            });
        };
        if trim {
            add(
                format!("trim-{key}"),
                format!("Cadre · {name}"),
                [x, y, w, h],
                "ornament",
            );
        }
        match key.as_str() {
            "capacity" if screen == 2 => {
                for (id, label, offset, size, kind) in [
                    ("capacity-icon", "Balance", 0, 25, "icon"),
                    ("capacity-used", "Quantité transportée", 27, 28, "caption"),
                    (
                        "capacity-divider",
                        "Séparateur de capacité",
                        56,
                        14,
                        "caption",
                    ),
                    ("capacity-max", "Capacité maximale", 72, 34, "caption"),
                ] {
                    add(
                        id.into(),
                        label.into(),
                        [x + offset, y + 5, size, h - 10],
                        kind,
                    );
                }
            }
            "bag" => {
                add(
                    "bag-heading".into(),
                    "En-tête du sac".into(),
                    [x + 14, y + 20, w - 28, 82],
                    "group",
                );
                add(
                    "bag-rule".into(),
                    "Filet du sac".into(),
                    [x + 16, y + 102, w - 32, 3],
                    "rule",
                );
            }
            "item-info" | "body" if matches!(screen, 2 | 5 | 6) => {
                let prefix = match screen {
                    2 => "item-line",
                    5 => "spell-line",
                    _ => "quest-line",
                };
                let line_h = if screen == 2 { 23 } else { 30 };
                for n in 0..6 {
                    add(
                        format!("{prefix}-{n}"),
                        format!("Détail · ligne {}", n + 1),
                        [x, y + line_h * n, w, line_h - 1],
                        if screen == 2 { "caption" } else { "ink" },
                    );
                }
            }
            "left-rule" | "right-rule" if matches!(screen, 5 | 6) => {
                let (id, label) = if key == "left-rule" {
                    ("left-gem", "Cabochon gauche")
                } else {
                    ("right-gem", "Cabochon droit")
                };
                add(
                    id.into(),
                    label.into(),
                    [x + w / 2 - 3, y - 2, 6, 10],
                    "symbol",
                );
            }
            "portrait-panel" => {
                let picture = [x, y, w, h - 75];
                add("deck".into(), "Zone du personnage".into(), picture, "group");
                add(
                    "trim-deck".into(),
                    "Ornement du portrait".into(),
                    picture,
                    "ornament",
                );
                let strip = [x, y + h - 75, w, 75];
                add(
                    "vital-bar".into(),
                    "Bandeau des réserves".into(),
                    strip,
                    "group",
                );
                add(
                    "trim-vital-bar".into(),
                    "Ornement des réserves".into(),
                    strip,
                    "ornament",
                );
            }
            "vitals" => {
                // Keep both legacy text keys as transform groups. Relative spacing
                // leaves room for three digits on either side of the slash.
                let center = x + w / 2;
                let line = y + 10;
                let height = h - 20;
                for (id, label, left, label_width) in [
                    ("vital-life", "Vie", center - 159, 30),
                    ("vital-energy", "Endurance", center - 9, 76),
                ] {
                    add(
                        id.into(),
                        format!("{label} du personnage"),
                        [left, line, label_width + 92, height],
                        "group",
                    );
                    for (suffix, name, offset, width) in [
                        ("label", "Libellé", 0, label_width),
                        ("current", "Valeur actuelle", label_width + 4, 34),
                        ("divider", "Séparateur", label_width + 39, 15),
                        ("max", "Maximum", label_width + 55, 34),
                    ] {
                        add(
                            format!("{id}-{suffix}"),
                            format!("{label} · {name}"),
                            [left + offset, line, width, height],
                            "caption",
                        );
                    }
                }
                add(
                    "vital-mark".into(),
                    "Séparateur des réserves".into(),
                    [center - 29, line, 12, height],
                    "symbol",
                );
            }
            "title" if !matches!(screen, 2 | 5 | 6 | 8) => {
                add(
                    "category".into(),
                    "Rubrique".into(),
                    [x, y - 2, w, 20],
                    "category",
                );
            }
            "close" => add(
                "close-symbol".into(),
                "Croix de fermeture".into(),
                [x + 5, y + 4, w - 10, h - 8],
                "symbol",
            ),
            _ => {}
        }
        let Some((group, n)) = key.rsplit_once('-') else {
            continue;
        };
        if n.parse::<u16>().is_err() {
            continue;
        }
        match group {
            "tab" => {
                if matches!(
                    (screen, n),
                    (2, "1") | (3, "0") | (4, "3") | (5, "4") | (6, "2")
                ) {
                    add(
                        format!("tab-mark-{n}"),
                        format!("Trait actif · {name}"),
                        [x, y + h - 2, w, 3],
                        "rule",
                    );
                }
                add(
                    format!("tab-label-{n}"),
                    format!("Texte · {name}"),
                    [x + 2, y + 2, w - 4, h - 4],
                    "caption",
                );
            }
            "gear" => {
                add(
                    format!("gear-art-{n}"),
                    format!("Icône · {name}"),
                    [x + 20, y + 10, 40, 72],
                    "equipment",
                );
                add(
                    format!("gear-label-{n}"),
                    format!("Texte · {name}"),
                    [x + 3, y + 85, w - 6, 32],
                    "caption",
                );
            }
            "slot" => {
                add(
                    format!("cell-art-{n}"),
                    format!("Contenu · {name}"),
                    [x + 6, y + 9, w - 12, h - 18],
                    "cell-image",
                );
                add(
                    format!("cell-count-{n}"),
                    format!("Quantité · {name}"),
                    [x + w - 20, y + h - 23, 18, 21],
                    "quantity",
                );
            }
            "action" => {
                add(
                    format!("action-icon-{n}"),
                    format!("Signe · {name}"),
                    [x + 7, y + 6, 21, h - 12],
                    "command-icon",
                );
                add(
                    format!("action-text-{n}"),
                    format!("Texte · {name}"),
                    [x + 34, y + 3, w - 39, h - 6],
                    "caption",
                );
            }
            "entry" => {
                add(
                    format!("entry-symbol-{n}"),
                    format!("Repère · {name}"),
                    [x + 3, y + 6, 16, h - 12],
                    "symbol",
                );
                add(
                    format!("entry-label-{n}"),
                    format!("Texte · {name}"),
                    [x + 22, y + 3, w - 25, h - 6],
                    "caption",
                );
            }
            "stat" => {
                let gauge = screen == 3 && matches!(n, "1" | "2");
                if gauge {
                    add(
                        format!("meter-{n}"),
                        format!("Remplissage · {name}"),
                        [x, y, w, h],
                        "meter",
                    );
                    add(
                        format!("meter-border-{n}"),
                        format!("Contour · {name}"),
                        [x, y, w, h],
                        "meter-border",
                    );
                    add(
                        format!("meter-icon-{n}"),
                        format!("Fiole · {name}"),
                        [x + 5, y + 7, 22, 40],
                        "equipment",
                    );
                }
                add(
                    format!("stat-label-{n}"),
                    format!("Libellé · {name}"),
                    [
                        x + if gauge { 31 } else { 8 },
                        y + 5,
                        w * 6 / 10 - if gauge { 33 } else { 10 },
                        h - 10,
                    ],
                    "caption",
                );
                if gauge {
                    let start = x + w - 99;
                    add(
                        format!("stat-value-{n}"),
                        format!("Valeur · {name}"),
                        [start, y + 5, 88, h - 10],
                        "group",
                    );
                    for (suffix, label, offset, width) in [
                        ("current", "Valeur actuelle", 0, 34),
                        ("divider", "Séparateur", 37, 14),
                        ("max", "Maximum", 54, 34),
                    ] {
                        add(
                            format!("stat-value-{n}-{suffix}"),
                            format!("{label} · {name}"),
                            [start + offset, y + 5, width, h - 10],
                            "caption",
                        );
                    }
                } else if screen != 3 || n != "0" {
                    add(
                        format!("stat-value-{n}"),
                        format!("Valeur · {name}"),
                        [x + w * 6 / 10, y + 5, w * 4 / 10 - 8, h - 10],
                        "caption",
                    );
                }
            }
            _ => {}
        }
    }
}

fn detail_parent(id: &str) -> Option<String> {
    if let Some(parent) = id.strip_prefix("trim-") {
        return Some(parent.to_owned());
    }
    match id {
        "deck" | "vital-bar" => Some("portrait-panel".into()),
        "vitals" => Some("vital-bar".into()),
        "windrose" => Some("deck".into()),
        "vital-life" | "vital-energy" | "vital-mark" => Some("vitals".into()),
        _ if id.starts_with("vital-life-") => Some("vital-life".into()),
        _ if id.starts_with("vital-energy-") => Some("vital-energy".into()),
        _ if id.starts_with("stat-value-1-") => Some("stat-value-1".into()),
        _ if id.starts_with("stat-value-2-") => Some("stat-value-2".into()),
        "close-symbol" => Some("close".into()),
        "bag-heading" => Some("bag".into()),
        "capacity" => Some("bag-heading".into()),
        "bag-rule" => Some("bag-heading".into()),
        "left-gem" => Some("left-rule".into()),
        "right-gem" => Some("right-rule".into()),
        _ if id.starts_with("capacity-") => Some("capacity".into()),
        _ if id.starts_with("item-line-") => Some("item-info".into()),
        _ if id.starts_with("spell-line-") || id.starts_with("quest-line-") => Some("body".into()),
        _ => {
            let (prefix, n) = id.rsplit_once('-')?;
            let parent = match prefix {
                "gear" => return Some("deck".into()),
                "gear-art" | "gear-label" => "gear",
                "tab-label" | "tab-mark" => "tab",
                "entry-label" | "entry-symbol" => "entry",
                "cell-art" | "cell-count" => "slot",
                "stat-label" | "stat-value" | "meter" | "meter-border" | "meter-icon" => "stat",
                "action-icon" | "action-text" => "action",
                _ => return None,
            };
            Some(format!("{parent}-{n}"))
        }
    }
}

fn detail_caption(id: &str) -> Option<&'static str> {
    Some(match id {
        "capacity-used" => "0",
        "capacity-max" => "24",
        "capacity-divider" => "/",
        "left-gem" | "right-gem" => "◆",
        "quest-line-0" => "Retrouver le sceau et le rapporter au port.",
        "spell-line-0" => "Une douce lumière éclaire les alentours.",
        _ if id.starts_with("item-line-")
            || id.starts_with("quest-line-")
            || id.starts_with("spell-line-") =>
        {
            ""
        }
        "gear-label-0" => "Tête",
        "gear-label-1" => "Corps",
        "gear-label-2" => "Main",
        "gear-label-3" => "Accessoire",
        "tab-label-0" => "Personnage",
        "tab-label-1" => "Inventaire",
        "tab-label-2" => "Journal",
        "tab-label-3" => "Techniques",
        "tab-label-4" => "Grimoire",
        "close-symbol" => "×",
        "vital-life-label" => "Vie",
        "vital-energy-label" => "Endurance",
        "vital-life-current" | "vital-life-max" | "vital-energy-current" | "vital-energy-max" => {
            "100"
        }
        "vital-life-divider" | "vital-energy-divider" => "/",
        "stat-value-1-current"
        | "stat-value-2-current"
        | "stat-value-1-max"
        | "stat-value-2-max" => "100",
        "stat-value-1-divider" | "stat-value-2-divider" => "/",
        "meter-border-1" | "meter-border-2" => "",
        "vital-mark" => "·",
        "entry-symbol-0" => "◆",
        _ if id.starts_with("entry-symbol-") => "",
        _ => return None,
    })
}
