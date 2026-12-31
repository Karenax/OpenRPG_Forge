//! Illustrated common PC menus. Shared textures, no model or module identity.
use super::{Intent, Page, PanelChoice, Sheet, UiFont, button_outline};
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};
use forge_gameplay::ScreenDesign;
pub(super) mod style;
type ChildrenUi<'a> = bevy::ecs::hierarchy::ChildSpawnerCommands<'a>;

const GOLD: Color = Color::srgb(0.65, 0.49, 0.28);
const INK: Color = Color::srgb(0.023, 0.077, 0.103);
const TEAL: Color = Color::srgb(0.06, 0.21, 0.236);
const PEARL: Color = Color::srgb(0.92, 0.93, 0.87);

pub fn load(images: &mut Assets<Image>) -> Option<Handle<Image>> {
    decode(images, include_bytes!("nautical.png"))
}
pub(super) fn decode(images: &mut Assets<Image>, bytes: &[u8]) -> Option<Handle<Image>> {
    match Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    ) {
        Ok(image) => Some(images.add(image)),
        Err(error) => {
            tracing::warn!("Interface illustration: {error}");
            None
        }
    }
}
#[must_use]
pub fn accent(design: &ScreenDesign) -> Color {
    let [r, g, b] = design.accent;
    Color::srgb_u8(r, g, b)
}
#[must_use]
pub fn icon(id: u8) -> u8 {
    match id {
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
    }
}
#[must_use]
pub fn tile(texture: &Handle<Image>, index: u8) -> ImageNode {
    let base = Vec2::new(f32::from(index % 4), f32::from(index / 4)) * 313.5;
    ImageNode {
        image: texture.clone(),
        rect: Some(Rect::from_corners(
            base + Vec2::splat(3.),
            base + Vec2::splat(310.),
        )),
        ..default()
    }
}
pub(super) fn part(key: impl Into<String>) -> chrome::LayoutPart {
    chrome::LayoutPart::new(0, key)
}
fn picture_part(parent: &mut ChildrenUi, ui: &UiFont, index: u8, side: f32, key: Option<String>) {
    if let Some(texture) = &ui.1 {
        let mut picture = parent.spawn((
            tile(texture, index),
            Node {
                width: px(side),
                height: px(side),
                flex_shrink: 0.,
                border: UiRect::all(px(1.)),
                ..default()
            },
            BorderColor::all(GOLD),
        ));
        if let Some(key) = key {
            picture.insert(part(key));
        }
    }
}
fn face(ui: &UiFont, size: f32) -> TextFont {
    TextFont {
        font: ui.0.clone(),
        font_size: FontSize::Px(size),
        ..default()
    }
}

pub(super) fn banner(parent: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    let title = sheet.design.title.trim();
    let id = sheet.screen;
    let heading = match (title, id) {
        ("", 30) => "Proposer un échange",
        ("", 31) => "Offres reçues",
        ("", _) => sheet.page.title(),
        _ => title,
    };
    let tint = accent(&sheet.design);
    if sheet.page != Page::Dialogue {
        parent
            .spawn((
                Node {
                    width: percent(100.),
                    padding: UiRect::all(px(9.)),
                    column_gap: px(18.),
                    align_items: AlignItems::Center,
                    border: UiRect::bottom(px(1.)),
                    flex_shrink: 0.,
                    ..default()
                },
                BackgroundColor(INK),
                BorderColor::all(GOLD),
            ))
            .with_children(|bar| {
                if sheet.design.show_art {
                    picture_part(bar, ui, icon(id), 76. * scale, Some("emblem".to_owned()));
                }
                bar.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4.),
                    min_width: px(0.),
                    flex_grow: 1.,
                    ..default()
                })
                .with_children(|text| {
                    let category = match id {
                        1 | 6 | 7 => "AVENTURE",
                        2..=5 => "PERSONNAGE",
                        9..=11 => "MARCHÉ  &  MÉTIERS",
                        12 | 13 => "PARTIE",
                        24..=27 | 32 | 33 => "COMPAGNIE",
                        34 => "INFLUENCE",
                        _ => "BIENS  &  ÉCHANGES",
                    };
                    text.spawn((
                        part("category"),
                        Text::new(category),
                        face(ui, 12. * scale),
                        TextColor(Color::srgb(0.46, 0.81, 0.79)),
                    ));
                    text.spawn((
                        part("title"),
                        Text::new(heading),
                        title_face(ui, 39. * scale),
                        TextColor(tint),
                    ));
                });
            });
    } else if !title.is_empty() {
        parent.spawn((
            part("title"),
            Text::new(title),
            face(ui, 20. * scale),
            TextColor(tint),
        ));
    }
}

pub(super) fn title_face(ui: &UiFont, size: f32) -> TextFont {
    TextFont {
        font: ui.4.clone(),
        font_size: FontSize::Vh(size / 10.8),
        ..default()
    }
}
fn trim(ui: &UiFont, enabled: bool, corner: f32) -> ImageNode {
    let mut img = frame(ui.3.clone());
    if !enabled || ui.3.is_none() {
        img.color = Color::NONE;
    }
    if let NodeImageMode::Sliced(ref mut s) = img.image_mode {
        s.max_corner_scale = corner;
    }
    img
}
const SEA: Color = Color::srgb(0.26, 0.96, 0.91);
pub(super) fn tabs(parent: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    let accent = accent(&sheet.design);
    parent
        .spawn((
            part("tabs"),
            Node {
                width: percent(100.),
                padding: UiRect::axes(px(36.), px(10.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                flex_wrap: FlexWrap::Wrap,
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(INK),
        ))
        .with_children(|bar| {
            edging(bar, ui, sheet.design.show_art, 0.115).insert(part("trim-tabs"));
            bar.spawn((
                part("hero"),
                Text::new(&sheet.hero),
                title_face(ui, 30. * scale),
                TextColor(accent),
            ));
            for page in &sheet.tabs {
                let active = sheet.page == *page;
                let label = if *page == Page::Bag {
                    "Inventaire"
                } else {
                    page.title()
                };
                let key = match page {
                    Page::Character => "tab-0",
                    Page::Bag => "tab-1",
                    Page::Journal => "tab-2",
                    Page::Techniques => "tab-3",
                    _ => "tab-4",
                };
                let mut tab = bar.spawn((
                    part(key),
                    Node {
                        border: UiRect::bottom(px(3.)),
                        padding: UiRect::axes(px(16.), px(7.)),
                        ..default()
                    },
                    BorderColor::all(Color::NONE),
                ));
                if active {
                    tab.with_child((
                        part(key.replacen("tab-", "tab-mark-", 1)),
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0.),
                            bottom: px(-3.),
                            width: percent(100.),
                            height: px(3.),
                            ..default()
                        },
                        BackgroundColor(accent),
                        bevy::ui::FocusPolicy::Pass,
                    ));
                } else {
                    tab.insert((
                        Button,
                        PanelChoice::Navigate(Intent::Visit(*page)),
                        button_outline(false),
                    ));
                }
                tab.with_child((
                    part(key.replacen("tab-", "tab-label-", 1)),
                    Text::new(label),
                    title_face(ui, 25. * scale),
                    TextColor(if active { accent } else { PEARL }),
                ));
            }
            bar.spawn((
                part("close"),
                Button,
                PanelChoice::Navigate(Intent::Close),
                button_outline(false),
                bevy::ui::prelude::AccessibleLabel::new("Fermer".to_string()),
                Node {
                    padding: UiRect::horizontal(px(10.)),
                    border: UiRect::all(px(2.)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(accent),
            ))
            .with_child((
                part("close-symbol"),
                Text::new("×"),
                face(ui, 26.),
                TextColor(accent),
            ));
        });
}

// The sliced artwork owns its silhouette. A rectangular fill behind it
// would show through all four transparent corners.
#[derive(Component, Default)]
pub(in crate::native_gameplay) struct FrameBacking {
    backdrop: Option<(Color, BorderColor)>,
    ornament: bool,
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::type_complexity,
    reason = "Bevy presentation system"
)]
pub(super) fn mask_frame_corners(
    ui: Option<Res<UiFont>>,
    mut edges: Query<(
        &ChildOf,
        &mut FrameBacking,
        &mut ImageNode,
        Option<&chrome::LayoutPart>,
        Option<&chrome::MarineFrame>,
    )>,
    mut parents: Query<(
        &mut BackgroundColor,
        &mut BorderColor,
        Option<&chrome::LayoutPart>,
        Has<super::Panel>,
    )>,
) {
    for (parent, mut saved, mut image, edge, dynamic) in &mut edges {
        let Ok((mut fill, mut line, part, page)) = parents.get_mut(parent.parent()) else {
            continue;
        };
        // An authored tint cannot enable a hidden ornament or expose a missing texture.
        let enabled = dynamic.map_or(saved.ornament, |frame| {
            frame.0 && ui.as_ref().is_some_and(|font| font.3.is_some())
        });
        if !enabled {
            if image.color != Color::NONE {
                image.color = Color::NONE;
            }
            if let Some((base, stroke)) = saved.backdrop.take() {
                // place_panel has already set the new page fill, including transparent spreads.
                if !page && fill.0 == Color::NONE {
                    fill.0 = base;
                }
                if *line == BorderColor::all(Color::NONE) {
                    *line = stroke;
                }
            }
            continue;
        }
        if saved.backdrop.is_none() {
            saved.backdrop = Some((fill.0, *line));
        }
        if fill.0 != Color::NONE {
            fill.0 = Color::NONE;
        }
        if *line != BorderColor::all(Color::NONE) {
            *line = BorderColor::all(Color::NONE);
        }
        let ink = edge
            .and_then(|p| p.frame_tint)
            .or_else(|| part.and_then(|p| p.frame_tint))
            .unwrap_or(Color::WHITE)
            .with_alpha(edge.or(part).map_or(1., |p| p.alpha));
        if image.color != ink {
            image.color = ink;
        }
    }
}

pub(super) fn edging<'a>(
    p: &'a mut ChildrenUi,
    ui: &UiFont,
    enabled: bool,
    corner: f32,
) -> bevy::ecs::system::EntityCommands<'a> {
    p.spawn((
        FrameBacking {
            backdrop: None,
            ornament: enabled && ui.3.is_some(),
        },
        trim(ui, enabled, corner),
        Node {
            position_type: PositionType::Absolute,
            left: px(0.),
            top: px(0.),
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
    ))
}
pub(super) fn inventory(parent: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    parent
        .spawn(Node {
            width: percent(100.),
            flex_shrink: 0.,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            dress_player(row, sheet, ui, scale);
            satchel(row, sheet, ui, scale);
        });
}

#[expect(
    clippy::too_many_lines,
    reason = "The nested character portrait hierarchy defines paint order"
)]
fn dress_player(row: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    let tint = accent(&sheet.design);
    let art = sheet.design.show_art;
    row.spawn((
        part("portrait-panel"),
        Node {
            width: percent(48.),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
    ))
    .with_children(|stage| {
        stage
            .spawn((
                part("deck"),
                Node {
                    width: percent(100.),
                    height: Val::Vh(69.),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.005, 0.035, 0.054, 0.98)),
            ))
            .with_children(|deck| {
                if art {
                    edging(deck, ui, art, 0.27).insert(part("trim-deck"));
                    if let Some(texture) = &ui.1 {
                        let mut rose = tile(texture, 1);
                        rose.color = Color::srgba(0.84, 0.79, 0.56, 0.22);
                        deck.spawn((
                            part("windrose"),
                            rose,
                            Node {
                                position_type: PositionType::Absolute,
                                width: Val::Vh(55.),
                                height: Val::Vh(55.),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                        ));
                    }
                }
                deck.spawn((
                    part("avatar"),
                    PlayerPortrait,
                    super::AvatarPreview(0.23),
                    Visibility::Inherited,
                    Node {
                        height: percent(100.),
                        width: Val::Vh(48.),
                        display: Display::None,
                        ..default()
                    },
                ));
                for (i, (slot, name)) in sheet.gear.iter().enumerate() {
                    let left = i % 2 == 0;
                    deck.spawn((
                        part(format!("gear-{i}")),
                        Node {
                            position_type: PositionType::Absolute,
                            top: percent(if i < 2 { 14. } else { 57. }),
                            left: if left { percent(3.) } else { Val::Auto },
                            right: if left { Val::Auto } else { percent(2.) },
                            width: percent(19.),
                            padding: UiRect::all(px(14.)),
                            align_items: AlignItems::Center,
                            flex_direction: FlexDirection::Column,
                            row_gap: px(6.),
                            ..default()
                        },
                        BackgroundColor(INK),
                    ))
                    .with_children(|slot_ui| {
                        edging(slot_ui, ui, art, 0.105).insert(part(format!("trim-gear-{i}")));
                        if art && let Some(texture) = &ui.6 {
                            let mut badge = tile(texture, u8::try_from(i % 4).unwrap_or_default());
                            if name.is_none() {
                                badge.color = Color::srgb(0.57, 0.63, 0.66);
                            }
                            slot_ui.spawn((
                                part(format!("gear-art-{i}")),
                                badge,
                                Node {
                                    width: percent(62.),
                                    aspect_ratio: Some(1.),
                                    ..default()
                                },
                            ));
                        }
                        slot_ui.spawn((
                            part(format!("gear-label-{i}")),
                            Text::new(name.as_deref().unwrap_or(slot)),
                            title_face(ui, 20. * scale),
                            TextColor(if name.is_some() { SEA } else { tint }),
                        ));
                    });
                }
            });

        stage
            .spawn((
                part("vital-bar"),
                Node {
                    width: percent(100.),
                    justify_content: JustifyContent::Center,
                    padding: UiRect::all(px(19.)),
                    ..default()
                },
                BackgroundColor(INK),
            ))
            .with_children(|v| {
                edging(v, ui, art, 0.14).insert(part("trim-vital-bar"));
                v.spawn((
                    part("vitals"),
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::Center,
                        column_gap: px(21. * scale),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    if sheet.vitals.is_empty() {
                        return;
                    }
                    for (i, (key, label)) in [("vital-life", "Vie"), ("vital-energy", "Endurance")]
                        .into_iter()
                        .enumerate()
                    {
                        if i == 1 {
                            row.spawn((
                                part("vital-mark"),
                                Text::new("·"),
                                title_face(ui, 23. * scale),
                                TextColor(PEARL),
                            ));
                        }
                        let (value, limit) = sheet.readings[i];
                        // Old edits still position, scale and tint the whole reading.
                        // Explicit child colours override this inherited text colour.
                        let ink = sheet
                            .design
                            .parts
                            .get(key)
                            .and_then(|part| part.tint)
                            .map_or(PEARL, |[r, g, b]| Color::srgb_u8(r, g, b));
                        row.spawn((
                            part(key),
                            Node {
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                column_gap: Val::Vh(0.64 * scale),
                                flex_shrink: 0.,
                                ..default()
                            },
                        ))
                        .with_children(|reading| {
                            for (suffix, caption) in [
                                ("label", label.to_owned()),
                                ("current", value.to_string()),
                                ("divider", "/".to_owned()),
                                ("max", limit.to_string()),
                            ] {
                                reading.spawn((
                                    part(format!("{key}-{suffix}")),
                                    Text::new(caption),
                                    title_face(ui, 23. * scale),
                                    TextColor(ink),
                                ));
                            }
                        });
                    }
                });
            });
    });
}
fn satchel(row: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    row.spawn((
        part("bag"),
        Node {
            width: percent(51.),
            padding: UiRect::all(px(39.)),
            flex_direction: FlexDirection::Column,
            row_gap: px(16.),
            ..default()
        },
        BackgroundColor(INK),
    ))
    .with_children(|right| {
        fill_satchel(right, sheet, ui, scale);
    });
}
fn fill_satchel(right: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    let art = sheet.design.show_art;
    let tint = accent(&sheet.design);
    edging(right, ui, art, 0.32).insert(part("trim-bag"));
    let (taken, total) = sheet.capacity.unwrap_or_default();
    right
        .spawn((
            part("bag-heading"),
            Node {
                width: percent(100.),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::new(px(36.), px(36.), px(0.), px(14.)),
                column_gap: px(14.),
                ..default()
            },
        ))
        .with_children(|head| {
            head.spawn((
                part("bag-rule"),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.),
                    bottom: px(0.),
                    width: percent(100.),
                    height: px(2.),
                    ..default()
                },
                BackgroundColor(GOLD),
            ));
            head.spawn((
                part("title"),
                Text::new(if sheet.design.title.is_empty() {
                    "Sac"
                } else {
                    &sheet.design.title
                }),
                title_face(ui, 35. * scale),
                TextColor(tint),
                Node {
                    width: percent(64.),
                    ..default()
                },
            ));
            let ink = reading_tint(sheet, "capacity", PEARL);
            head.spawn((
                part("capacity"),
                Node {
                    flex_shrink: 0.,
                    align_items: AlignItems::Center,
                    column_gap: Val::Vh(0.65 * scale),
                    ..default()
                },
            ))
            .with_children(|numbers| {
                if art && let Some(texture) = &ui.1 {
                    numbers.spawn((
                        part("capacity-icon"),
                        tile(texture, 9),
                        Node {
                            width: Val::Vh(3.7 * scale),
                            aspect_ratio: Some(1.),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                    ));
                }
                for (id, text) in [
                    ("capacity-used", taken.to_string()),
                    ("capacity-divider", "/".to_owned()),
                    ("capacity-max", total.to_string()),
                ] {
                    numbers.spawn((
                        part(id),
                        Text::new(text),
                        title_face(ui, 24. * scale),
                        TextColor(ink),
                    ));
                }
            });
        });

    satchel_items(right, sheet, ui, scale, art, taken > 0);
}

fn satchel_items(
    right: &mut ChildrenUi,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
    art: bool,
    occupied: bool,
) {
    let items: Vec<_> = sheet
        .choices
        .iter()
        .filter(|(_, i)| matches!(i, Intent::Inspect(_)))
        .collect();
    right
        .spawn((
            part("grid"),
            Node {
                width: percent(100.),
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::SpaceBetween,
                row_gap: px(7.),
                ..default()
            },
        ))
        .with_children(|grid| {
            item_cells(grid, sheet, ui, scale, &items);
        });

    right
        .spawn((
            part("detail"),
            Node {
                width: percent(100.),
                padding: UiRect::all(px(26.)),
                flex_grow: 1.,
                align_items: AlignItems::Center,
                column_gap: px(25.),
                ..default()
            },
            BackgroundColor(INK),
        ))
        .with_children(|detail| {
            edging(detail, ui, art, 0.155).insert(part("trim-detail"));
            let shown = items
                .iter()
                .find(
                    |(_, intent)| matches!(intent,Intent::Inspect(id) if sheet.inspect==Some(*id)),
                )
                .or_else(|| items.first());
            if art {
                let key = Some("item-art".to_owned());
                if let Some((label, _)) = shown {
                    object_part(detail, ui, label, 110. * scale, key);
                } else {
                    picture_part(detail, ui, 0, 110. * scale, key);
                }
            }
            detail
                .spawn(Node {
                    min_width: px(0.),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10.),
                    ..default()
                })
                .with_children(|body| {
                    body.spawn((
                        part("item-name"),
                        Text::new(shown.map_or("Votre sac est vide", |(label, _)| label.as_str())),
                        title_face(ui, 27. * scale),
                        TextColor(SEA),
                    ));
                    if occupied && !sheet.text.is_empty() {
                        reading_lines(
                            body,
                            sheet,
                            "item-info",
                            "item-line",
                            &face(ui, 18. * scale),
                            PEARL,
                        );
                    }
                });
        });
}

fn reading_tint(sheet: &Sheet, id: &str, base: Color) -> Color {
    sheet
        .design
        .parts
        .get(id)
        .and_then(|part| part.tint)
        .map_or(base, |[r, g, b]| Color::srgb_u8(r, g, b))
}

// A record often combines the name, status, objective and progress. Keep the
// existing transform and ink on the group. Never truncate a long final entry.
fn reading_lines(
    parent: &mut ChildrenUi,
    sheet: &Sheet,
    group: &str,
    prefix: &str,
    font: &TextFont,
    base: Color,
) {
    let ink = reading_tint(sheet, group, base);
    let book = group == "body";
    parent
        .spawn((
            part(group),
            Node {
                min_width: px(0.),
                max_width: percent(100.),
                flex_direction: FlexDirection::Column,
                align_items: if book {
                    AlignItems::Center
                } else {
                    AlignItems::Start
                },
                ..default()
            },
        ))
        .with_children(|lines| {
            for (index, line) in sheet.text.trim().splitn(6, '\n').enumerate() {
                lines.spawn((
                    part(format!("{prefix}-{index}")),
                    Text::new(line.trim_end()),
                    font.clone(),
                    TextColor(ink),
                    Node {
                        max_width: percent(100.),
                        ..default()
                    },
                ));
            }
        });
}
fn item_cells(
    grid: &mut ChildrenUi,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
    items: &[&(String, Intent)],
) {
    let art = sheet.design.show_art;
    let tint = accent(&sheet.design);
    for i in 0..items.len().max(24).next_multiple_of(8) {
        let item = items.get(i).copied();
        let selected = item.is_some_and(
            |(_, intent)| matches!(intent,Intent::Inspect(id) if sheet.inspect==Some(*id)),
        );
        let mut cell = grid.spawn((
            part(format!("slot-{i}")),
            Node {
                width: percent(11.8),
                aspect_ratio: Some(1.),
                border: UiRect::all(px(if selected { 3. } else { 1. })),
                border_radius: BorderRadius::all(px(7.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BorderColor::all(if selected {
                SEA
            } else if item.is_some() {
                tint
            } else {
                Color::srgb(0.47, 0.40, 0.31)
            }),
            BackgroundColor(if selected {
                TEAL
            } else {
                Color::srgb(0.02, 0.046, 0.061)
            }),
        ));
        if let Some((label, intent)) = item {
            cell.insert((
                Button,
                PanelChoice::Navigate(*intent),
                bevy::ui::prelude::AccessibleLabel::new(label.clone()),
                button_outline(false),
            ));
            if art && ui.6.is_some() {
                cell.with_children(|v| {
                    object_part(v, ui, label, 49. * scale, Some(format!("cell-art-{i}")));
                    if let Some(count) = label
                        .split_once('×')
                        .and_then(|(_, part)| part.split_whitespace().next())
                    {
                        v.spawn((
                            part(format!("cell-count-{i}")),
                            Text::new(count),
                            face(ui, 14. * scale),
                            TextColor(PEARL),
                            BackgroundColor(INK),
                            Node {
                                position_type: PositionType::Absolute,
                                bottom: px(1.),
                                right: px(1.),
                                padding: UiRect::horizontal(px(4.)),
                                ..default()
                            },
                        ));
                    }
                });
            } else {
                cell.with_child((
                    part(format!("cell-art-{i}")),
                    Text::new(label),
                    face(ui, 14. * scale),
                    TextColor(PEARL),
                ));
            }
        } else {
            cell.with_child((
                part(format!("cell-art-{i}")),
                Node {
                    width: px(5.),
                    height: px(5.),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.25, 0.22, 0.16)),
            ));
        }
    }
}
/// Visual vocabulary shared by the standalone settings and character screens.
pub mod chrome {
    /// Parts follow screen 0 (the active adventure page) or a standalone overlay.
    #[derive(Component)]
    pub struct LayoutPart {
        pub screen: u8,
        pub(in crate::native_gameplay::presentation) key: String,
        style: Option<Box<StyleState>>,
        pub(super) alpha: f32,
        pub(super) frame_tint: Option<Color>,
    }
    // Remember both ends of a style override. A change by the game (focus,
    // a resized viewport, a new label) becomes the new base, never a multiplier.
    struct Override<T> {
        original: T,
        applied: T,
    }

    fn resolve<T: Clone + PartialEq>(
        slot: &mut Option<Override<T>>,
        current: &T,
        apply: impl FnOnce(&T) -> Option<T>,
    ) -> Option<T> {
        let saved = slot.take().filter(|v| v.applied == *current);
        let base = saved.as_ref().map_or(current, |v| &v.original);
        if let Some(next) = apply(base) {
            *slot = Some(Override {
                original: base.clone(),
                applied: next.clone(),
            });
            (next != *current).then_some(next)
        } else {
            saved.map(|v| v.original).filter(|v| v != current)
        }
    }

    #[derive(Default)]
    struct StyleState {
        pose: Option<Override<UiTransform>>,
        layer: Option<Override<i32>>,
        ink: Option<Override<Color>>,
        rim: Option<Override<BorderColor>>,
        outline: Option<Override<Color>>,
        font: Option<Override<FontSize>>,
        face: Option<Override<FontSource>>,
        visible: Option<Override<Visibility>>,
        caption: Option<Override<String>>,
        shadow: Option<Override<Option<TextShadow>>>,
        sprite: Option<Override<(Handle<Image>, Option<Rect>)>>,
    }

    impl LayoutPart {
        pub fn new(screen: u8, key: impl Into<String>) -> Self {
            Self {
                screen,
                key: key.into(),
                style: None,
                frame_tint: None,
                alpha: 1.,
            }
        }
    }
    #[allow(
        clippy::type_complexity,
        clippy::needless_pass_by_value,
        clippy::too_many_arguments,
        reason = "Bevy UI components are optional on each kind of widget"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "Layout overrides run in order over one Bevy query with shared mutable components"
    )]
    pub(in crate::native_gameplay) fn apply_layout(
        mut commands: Commands,
        runtime: Option<Res<GameplayRuntime>>,
        ui: Option<Res<super::super::NativeGameplayUi>>,
        atlas: Option<Res<super::UiFont>>,
        parents: Query<&ChildOf>,
        time: Option<Res<Time<Real>>>,
        hover: Query<&Interaction>,
        mut images: Option<ResMut<Assets<Image>>>,
        mut cache: Local<super::style::ArtCache>,
        mut parts: Query<(
            Entity,
            Has<bevy::ui::OverrideClip>,
            &mut LayoutPart,
            &mut UiTransform,
            &mut ZIndex,
            Option<&mut TextColor>,
            Option<&mut ImageNode>,
            Option<&mut BackgroundColor>,
            Option<&mut BorderColor>,
            Option<&mut Text>,
            Option<&mut TextFont>,
            Option<&TextShadow>,
            Option<&mut Outline>,
            Option<&mut Visibility>,
            Has<super::FrameBacking>,
        )>,
    ) {
        let profile = runtime
            .as_deref()
            .and_then(|rt| rt.session().document().game_interface());
        let active = ui
            .as_deref()
            .and_then(|ui| ui.last_view.as_ref()?.sheet.as_ref())
            .map(|sheet| sheet.screen)
            .unwrap_or_default();
        let design = |part: &LayoutPart| {
            let screen = if part.screen == 0 || (active == 8 && part.key == "hud") {
                active
            } else {
                part.screen
            };
            (
                screen,
                profile
                    .and_then(|f| f.screen(screen))
                    .and_then(|d| d.parts.get(&part.key)),
            )
        };
        // Bevy propagates UI transforms, but not the alpha of a widget group.
        let mut fades = std::collections::HashMap::new();
        if profile.is_some_and(|profile| {
            profile
                .screens
                .values()
                .any(|d| d.parts.values().any(|p| p.opacity < 100))
        }) {
            for (entity, _, part, ..) in &parts {
                if let Some(p) = design(part).1.filter(|p| p.opacity < 100) {
                    fades.insert(entity, f32::from(p.opacity) / 100.);
                }
            }
        }
        for (
            entity,
            unclipped,
            mut part,
            mut pose,
            mut layer,
            text,
            mut image,
            bg,
            border,
            label,
            font,
            shadow,
            outline,
            visibility,
            frame,
        ) in &mut parts
        {
            let (screen, edit) = design(&part);
            let alpha = if fades.is_empty() {
                1.
            } else {
                std::iter::once(entity)
                    .chain(parents.iter_ancestors::<ChildOf>(entity))
                    .filter_map(|ancestor| fades.get(&ancestor))
                    .product::<f32>()
            };
            if edit.is_none() && part.style.is_none() && alpha >= 1. {
                continue;
            }
            part.alpha = alpha;
            let mut style = part.style.take().unwrap_or_default();
            if let Some(mut visible) = visibility
                && let Some(next) = resolve(&mut style.visible, &*visible, |_| {
                    edit.filter(|p| p.hidden).map(|_| Visibility::Hidden)
                })
            {
                *visible = next;
            }
            let lift = edit.is_some_and(|p| {
                p.offset != [0, 0]
                    || p.size != [100, 100]
                    || p.rotation != 0
                    || (p.motion != 0 && p.amplitude != 0)
            });
            if lift != unclipped {
                if lift {
                    commands.entity(entity).insert(bevy::ui::OverrideClip);
                } else {
                    commands.entity(entity).remove::<bevy::ui::OverrideClip>();
                }
            }
            if let Some(next) = resolve(&mut style.pose, &*pose, |base| {
                edit.filter(|_| lift).map(|p| {
                    super::style::motion(
                        p,
                        time.as_ref().map_or(0., |t| t.elapsed_secs_f64()),
                        UiTransform {
                            translation: if p.offset == [0, 0] {
                                base.translation
                            } else {
                                bevy::ui::Val2 {
                                    x: Val::Vw(f32::from(p.offset[0]) / 10.),
                                    y: Val::Vh(f32::from(p.offset[1]) / 10.),
                                }
                            },
                            scale: base.scale
                                * (Vec2::new(f32::from(p.size[0]), f32::from(p.size[1])) / 100.),
                            rotation: base.rotation * Rot2::degrees(f32::from(p.rotation)),
                        },
                    )
                })
            }) {
                *pose = next;
            }
            if let Some(next) = resolve(&mut style.layer, &layer.0, |_| {
                edit.filter(|p| p.layer != 0).map(|p| i32::from(p.layer))
            }) {
                layer.0 = next;
            }
            if let Some(mut label) = label {
                if let Some(next) = resolve(&mut style.caption, &label.0, |_| {
                    edit.and_then(|p| p.caption.clone())
                }) {
                    label.0 = next;
                }
                if let Some(mut font) = font {
                    if let Some(next) = resolve(&mut style.face, &font.font, |_| match edit?.font {
                        1 => Some(
                            atlas
                                .as_ref()
                                .map_or(FontSource::SansSerif, |ui| ui.0.clone()),
                        ),
                        2 => Some(atlas.as_ref().map_or(FontSource::Serif, |ui| ui.4.clone())),
                        3 => Some(FontSource::Monospace),
                        _ => None,
                    }) {
                        font.font = next;
                    }
                    if let Some(next) = resolve(&mut style.font, &font.font_size, |base| {
                        edit.filter(|p| p.font_percent != 100)
                            .map(|p| *base * (f32::from(p.font_percent) / 100.))
                    }) {
                        font.font_size = next;
                    }
                }
                if let Some(next) = resolve(&mut style.shadow, &shadow.copied(), |base| {
                    if edit.is_some_and(|p| p.shadow) {
                        Some(Some(TextShadow {
                            offset: Vec2::new(1.5, 2.),
                            color: Color::srgba(0., 0., 0., 0.82 * alpha),
                        }))
                    } else if alpha < 1. {
                        base.map(|mut s| {
                            s.color = s.color.with_alpha(s.color.alpha() * alpha);
                            Some(s)
                        })
                    } else {
                        None
                    }
                }) {
                    if let Some(next) = next {
                        commands.entity(entity).insert(next);
                    } else {
                        commands.entity(entity).remove::<TextShadow>();
                    }
                }
            }
            if let Some(node) = image.as_mut()
                && (style.sprite.is_some()
                    || edit.is_some_and(|p| {
                        p.icon.is_some()
                            || p.picture.is_some()
                            || (frame && (p.corners != [100; 4] || p.edges != [100; 4]))
                    }))
                && let Some((texture, rect)) = resolve(
                    &mut style.sprite,
                    &(node.image.clone(), node.rect),
                    |base| {
                        let p = edit?;
                        if p.picture.is_some() {
                            return cache
                                .picture(images.as_deref_mut()?, p)
                                .map(|handle| (handle, None));
                        }
                        if frame {
                            return cache
                                .frame(images.as_deref_mut()?, p, &base.0)
                                .map(|handle| (handle, base.1));
                        }
                        base.1?;
                        let icon = p.icon?;
                        // Standalone launch and graphics menus can own their own nautical atlas.
                        let source = atlas
                            .as_ref()
                            .and_then(|ui| ui.1.as_ref())
                            .or_else(|| matches!(screen, 14 | 15).then_some(&base.0))?;
                        let replacement = super::tile(source, icon);
                        Some((replacement.image, replacement.rect))
                    },
                )
            {
                node.image = texture;
                node.rect = rect;
            }
            if let Some(mut line) = outline
                && let Some(next) = resolve(&mut style.outline, &line.color, |base| {
                    (alpha < 1.).then(|| base.with_alpha(base.alpha() * alpha))
                })
            {
                line.color = next;
            }
            if let Some(mut line) = border
                && let Some(next) = resolve(&mut style.rim, &*line, |base| {
                    (alpha < 1.).then(|| {
                        let mut edge = *base;
                        for c in [
                            &mut edge.top,
                            &mut edge.right,
                            &mut edge.bottom,
                            &mut edge.left,
                        ] {
                            *c = c.with_alpha(c.alpha() * alpha);
                        }
                        edge
                    })
                })
            {
                *line = next;
            }
            let inherited_ink = matches!(part.key.as_str(), "vital-life" | "vital-energy")
                || (screen == 2 && matches!(part.key.as_str(), "item-info" | "capacity"))
                || (matches!(screen, 5 | 6) && part.key == "body" && text.is_none())
                || (screen == 3
                    && (part.key.starts_with("meter-border-")
                        || (text.is_none()
                            && matches!(part.key.as_str(), "stat-value-1" | "stat-value-2"))));
            let tint = edit
                .filter(|_| !inherited_ink)
                .and_then(|p| {
                    p.hover
                        .filter(|_| {
                            std::iter::once(entity)
                                .chain(parents.iter_ancestors::<ChildOf>(entity))
                                .any(|id| {
                                    hover.get(id).is_ok_and(|state| *state != Interaction::None)
                                })
                        })
                        .or(p.tint)
                })
                .map(|[r, g, b]| Color::srgb_u8(r, g, b));
            part.frame_tint = tint;
            if tint.is_some() || style.ink.is_some() || alpha < 1. {
                let mut paint = |current: &Color| {
                    resolve(&mut style.ink, current, |base| {
                        (tint.is_some() || alpha < 1.).then(|| {
                            let ink = tint.unwrap_or(*base);
                            ink.with_alpha(ink.alpha() * alpha)
                        })
                    })
                };
                if let Some(mut text) = text {
                    if let Some(next) = paint(&text.0) {
                        text.0 = next;
                    }
                } else if let Some(mut image) = image {
                    if let Some(next) = paint(&image.color) {
                        image.color = next;
                    }
                } else if let Some(mut bg) = bg
                    && let Some(next) = paint(&bg.0)
                {
                    bg.0 = next;
                }
            }
            if edit.is_some() || alpha < 1. {
                part.style = Some(style);
            }
        }
        cache.finish_frame();
    }

    #[derive(Component)]
    pub struct MarineFrame(pub bool);
    pub fn surround<'a>(
        p: &'a mut super::ChildrenUi,
        enabled: bool,
    ) -> bevy::ecs::system::EntityCommands<'a> {
        p.spawn((
            super::FrameBacking::default(),
            MarineFrame(enabled),
            ImageNode {
                color: Color::NONE,
                ..default()
            },
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                top: px(0.),
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
    }

    use crate::gameplay::GameplayRuntime;
    use bevy::prelude::*;
    pub const BRASS: Color = Color::srgb(0.95, 0.79, 0.53);
    pub const BRASS_DIM: Color = Color::srgb(0.49, 0.38, 0.23);
    pub const PETROLEUM_BACKDROP: Color = Color::srgba(0.006, 0.024, 0.035, 0.56);
    pub const PETROLEUM_DEEP: Color = Color::srgba(0.017, 0.065, 0.093, 0.975);
    pub const PETROLEUM_ROW: Color = Color::srgb(0.05, 0.145, 0.175);
    pub const PETROLEUM_ROW_ALT: Color = Color::srgb(0.035, 0.104, 0.14);
    pub const TURQUOISE_SELECT: Color = Color::srgb(0.065, 0.295, 0.307);
    pub const TURQUOISE_FOCUS: Color = TURQUOISE_SELECT;
    pub const TURQUOISE_SELECTED: Color = Color::srgb(0.045, 0.223, 0.25);
    pub const TURQUOISE_ACCENT: Color = Color::srgb(0.48, 0.86, 0.8);
    pub const IVORY: Color = super::PEARL;
    pub const IVORY_DIM: Color = Color::srgb(0.72, 0.77, 0.76);
    pub struct ScreenTheme {
        pub title: Option<String>,
        pub width_percent: f32,
        pub accent: Color,
        pub show_art: bool,
    }
    pub fn screen_theme(runtime: Option<&GameplayRuntime>) -> ScreenTheme {
        let design = runtime.and_then(|rt| rt.session().document().game_interface()?.screen(14));
        ScreenTheme {
            title: design
                .map(|d| d.title.trim())
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            width_percent: design.map_or(100., |d| f32::from(d.width_percent)),
            accent: design.map_or(BRASS, super::accent),
            show_art: design.is_none_or(|d| d.show_art),
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "The two facing pages and turn overlay form one nested Bevy hierarchy"
)]
pub(super) fn book(parent: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) -> bool {
    let Some(texture) = &ui.2 else { return false };
    if !matches!(sheet.page, Page::Journal | Page::Spellbook) || !sheet.design.show_art {
        return false;
    }
    let journal = sheet.page == Page::Journal;
    let chapter = if sheet.design.title.trim().is_empty() {
        if journal {
            "Journal de quêtes"
        } else {
            "Sorts"
        }
    } else {
        sheet.design.title.trim()
    };
    let ink = Color::srgb(0.135, 0.105, 0.071);
    let heading = Color::srgb(0.03, 0.245, 0.24);
    parent
        .spawn((
            part("book"),
            Node {
                width: percent(100.),
                aspect_ratio: Some(2.2),
                min_height: px(445. * scale),
                flex_shrink: 0.,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::new(percent(14.), percent(14.), percent(6.), percent(6.)),
                ..default()
            },
        ))
        .with_children(|spread| {
            spread.spawn((
                part("parchment"),
                ImageNode::new(texture.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.),
                    top: px(0.),
                    width: percent(100.),
                    height: percent(100.),
                    ..default()
                },
            ));
            let leaf = || Node {
                width: percent(43.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                min_width: px(0.),
                flex_direction: FlexDirection::Column,
                row_gap: px(12.),
                ..default()
            };
            spread.spawn((part("left"), leaf())).with_children(|left| {
                left.spawn((
                    part("title"),
                    Text::new(chapter),
                    title_face(ui, 39. * scale),
                    TextColor(heading),
                ));
                left.spawn((
                    part("left-rule"),
                    Node {
                        width: percent(95.),
                        height: px(1.),
                        ..default()
                    },
                    BackgroundColor(GOLD),
                ))
                .with_child((
                    part("left-gem"),
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(49.),
                        top: Val::Vh(-0.41 * scale),
                        width: Val::Vh(0.85 * scale),
                        aspect_ratio: Some(1.),
                        border: UiRect::all(px(1.)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(GOLD),
                    BackgroundColor(heading),
                    bevy::ui::FocusPolicy::Pass,
                ));
                let start = sheet.leaf / 7 * 7;
                for (i, name) in sheet.contents.iter().enumerate().skip(start).take(7) {
                    let active = i == sheet.leaf;
                    left.spawn((
                        part(format!("entry-{}", i - start)),
                        Button,
                        PanelChoice::Navigate(Intent::Turn(i)),
                        bevy::ui::prelude::AccessibleLabel::new(name.clone()),
                        Node {
                            width: percent(100.),
                            padding: UiRect::all(px(5.)),
                            ..default()
                        },
                        BackgroundColor(if active { heading } else { Color::NONE }),
                        button_outline(false),
                    ))
                    .with_children(|row| {
                        if active {
                            row.spawn((
                                part(format!("entry-symbol-{}", i - start)),
                                Text::new("◆  "),
                                title_face(ui, 24. * scale),
                                TextColor(PEARL),
                            ));
                        }
                        row.spawn((
                            part(format!("entry-label-{}", i - start)),
                            Text::new(name),
                            title_face(ui, 24. * scale),
                            TextColor(if active { PEARL } else { ink }),
                            Node {
                                min_width: px(0.),
                                ..default()
                            },
                        ));
                    });
                }
                if sheet.contents.is_empty() {
                    if journal && let Some(texture) = &ui.1 {
                        left.spawn((
                            part("seal"),
                            tile(texture, 1),
                            Node {
                                width: percent(32.),
                                aspect_ratio: Some(1.),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                        ));
                    }
                    left.spawn((
                        part("empty"),
                        Text::new(if journal {
                            "Les quêtes que vous acceptez apparaîtront ici."
                        } else {
                            "Vous ne connaissez encore aucun sort."
                        }),
                        title_face(ui, 23. * scale),
                        TextColor(ink),
                    ));
                }
            });
            spread
                .spawn((part("right"), leaf()))
                .with_children(|right| {
                    let index = if journal { 10 } else { 5 };
                    if let Some(name) = sheet.contents.get(sheet.leaf) {
                        right.spawn((
                            part("chapter"),
                            Text::new(name),
                            title_face(ui, 32. * scale),
                            TextColor(heading),
                        ));
                    }

                    if journal && let Some(engraving) = &ui.5 {
                        right.spawn((
                            part("engraving"),
                            ImageNode::new(engraving.clone()),
                            Node {
                                width: percent(98.),
                                aspect_ratio: Some(2.),
                                ..default()
                            },
                        ));
                    } else {
                        picture_part(right, ui, index, 193. * scale, Some("engraving".to_owned()));
                    }
                    right
                        .spawn((
                            part("right-rule"),
                            Node {
                                width: percent(80.),
                                height: px(1.),
                                ..default()
                            },
                            BackgroundColor(GOLD),
                        ))
                        .with_child((
                            part("right-gem"),
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(49.),
                                top: Val::Vh(-0.41 * scale),
                                width: Val::Vh(0.85 * scale),
                                aspect_ratio: Some(1.),
                                border: UiRect::all(px(1.)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BorderColor::all(GOLD),
                            BackgroundColor(heading),
                            bevy::ui::FocusPolicy::Pass,
                        ));
                    reading_lines(
                        right,
                        sheet,
                        "body",
                        if journal { "quest-line" } else { "spell-line" },
                        &title_face(ui, 23. * scale),
                        ink,
                    );
                });
            spread.spawn((
                super::page_turn::LeafSurface,
                ImageNode {
                    color: Color::NONE,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.),
                    top: px(0.),
                    width: percent(100.),
                    height: percent(100.),
                    ..default()
                },
                bevy::ui::FocusPolicy::Pass,
            ));
        });
    true
}

#[must_use]
pub fn frame(cover: Option<Handle<Image>>) -> ImageNode {
    ImageNode {
        image: cover.unwrap_or_default(),
        image_mode: NodeImageMode::Sliced(bevy::sprite::TextureSlicer {
            border: 250.0.into(),
            max_corner_scale: 0.26,
            ..default()
        }),
        ..default()
    }
}

#[derive(Component)]
pub(super) struct PlayerPortrait;

#[allow(
    clippy::needless_pass_by_value,
    reason = "The viewer controls the portrait independently of gameplay"
)]
pub(super) fn pose(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut portraits: Query<
        (&mut super::AvatarPreview, &mut Node, Has<ImageNode>),
        With<PlayerPortrait>,
    >,
) {
    for (mut angle, mut layout, ready) in &mut portraits {
        let mode = if ready { Display::Flex } else { Display::None };
        if layout.display != mode {
            layout.display = mode;
        }
        let delta = i8::from(keys.pressed(KeyCode::ArrowRight))
            - i8::from(keys.pressed(KeyCode::ArrowLeft));
        if delta != 0 {
            angle.0 = (angle.0 + f32::from(delta) * time.delta_secs().min(0.1) * 2.)
                .rem_euclid(std::f32::consts::TAU);
        }
    }
}

#[derive(Component)]
pub(super) struct Gauge(bool);
pub(super) fn gauges(commands: &mut Commands) {
    for (life, top, fill) in [
        (true, 24., Color::srgb(0.82, 0.18, 0.18)),
        (false, 34., Color::srgb(0.12, 0.72, 0.63)),
    ] {
        commands
            .spawn((
                chrome::LayoutPart::new(1, if life { "life" } else { "energy" }),
                Gauge(life),
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(top),
                    left: px(22.),
                    height: px(8.),
                    width: px(281.),
                    border: UiRect::all(px(1.)),
                    ..default()
                },
                BackgroundColor(INK),
                BorderColor::all(GOLD),
            ))
            .with_child((
                Node {
                    height: percent(100.),
                    width: percent(100.),
                    ..default()
                },
                BackgroundColor(fill),
            ));
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Read-only player and HUD projection"
)]
pub(super) fn update_gauges(
    runtime: Res<super::GameplayRuntime>,
    ui: Res<super::NativeGameplayUi>,
    mut bars: Query<(&Gauge, &Children, &mut Visibility)>,
    mut nodes: Query<&mut Node, Without<Gauge>>,
) {
    let game = runtime.session();
    let doc = game.document();
    let Some(player) = doc.actor(doc.player) else {
        return;
    };
    let actor = &game.state().actors[&doc.player];
    let show =
        runtime.is_ready() && !ui.open && doc.game_interface().is_none_or(|cfg| cfg.show_vitals);
    for (gauge, children, mut visibility) in &mut bars {
        visibility.set_if_neq(if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if !show {
            continue;
        }
        let (value, total) = if gauge.0 {
            (actor.vitality, player.max_vitality)
        } else {
            (actor.stamina, doc.profile.max_stamina)
        };
        let ratio = (value.saturating_mul(100) / total.max(1)).min(100);
        if let Some(first) = children.first()
            && let Ok(mut node) = nodes.get_mut(*first)
        {
            let width = percent(f32::from(u8::try_from(ratio).unwrap_or(100)));
            if node.width != width {
                node.width = width;
            }
        }
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy resource parameter")]
pub(super) fn line_frames(
    ui: Option<Res<UiFont>>,
    mut frames: Query<(&chrome::MarineFrame, &mut ImageNode)>,
) {
    let Some(ui) = ui else { return };
    for (flag, mut img) in &mut frames {
        if flag.0
            && let Some(texture) = &ui.3
        {
            if img.image != *texture || img.color == Color::NONE {
                *img = frame(Some(texture.clone()));
            }
        } else if img.color != Color::NONE {
            img.color = Color::NONE;
        }
    }
}
pub(super) fn object_part(
    p: &mut ChildrenUi,
    ui: &UiFont,
    label: &str,
    size: f32,
    key: Option<String>,
) {
    let Some(atlas) = &ui.6 else { return };
    let name = label.to_lowercase();
    let index = [
        "coiffe|capuche|casque",
        "cuirasse|armure|tunique",
        "épée|lame|sabre|dague",
        "anneau|bague",
        "sceau|lettre|parchemin|contrat",
        "clé|clef",
        "soin|vie|rouge",
        "potion|mana|élixir",
        "herbe|plante|fleur",
        "pain|miche",
        "poisson|hareng",
        "pomme|fruit",
        "pièce|couronne|écu",
        "corde|ficelle",
        "minerai|pierre|charbon",
        "bois|bûche|planche",
    ]
    .iter()
    .position(|set| set.split('|').any(|term| name.contains(term)));
    let image = if let Some(i) = index {
        tile(atlas, u8::try_from(i).unwrap_or_default())
    } else {
        picture_part(p, ui, 0, size, key);
        return;
    };
    let mut object = p.spawn((
        image,
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
    ));
    if let Some(key) = key {
        object.insert(part(key));
    }
}

pub(super) fn command(
    ordinal: usize,
    parent: &mut ChildrenUi,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
    label: &str,
    choice: PanelChoice,
) {
    let destination = match &choice {
        PanelChoice::Navigate(Intent::Visit(page)) => Some(icon(page.screen_id())),
        PanelChoice::Navigate(Intent::Settings(_)) => Some(1),
        PanelChoice::Navigate(Intent::Close) => None,
        _ => Some(icon(sheet.page.screen_id())),
    };
    let dialogue = sheet.page == Page::Dialogue;
    let accent = accent(&sheet.design);
    let primary = matches!(
        choice,
        PanelChoice::Navigate(Intent::Close | Intent::Visit(Page::Explore))
    );
    let tall = matches!(sheet.page, Page::Pause | Page::Saves);
    let (deep, surface, _) = super::navigation::palette(sheet.style);
    parent
        .spawn((
            part(format!("action-{ordinal}")),
            Button,
            choice,
            bevy::ui::prelude::AccessibleLabel::new(label.to_owned()),
            Node {
                width: percent(100.),
                min_height: px(if tall { 56. } else { 41. } * scale),
                flex_shrink: 0.,
                padding: UiRect::axes(px(14.), px(6.)),
                border: UiRect::all(px(1.)),
                column_gap: px(15.),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(if primary {
                TEAL
            } else if dialogue {
                deep
            } else {
                surface
            }),
            BorderColor::all(if primary { accent } else { chrome::BRASS_DIM }),
            button_outline(false),
        ))
        .with_children(|row| {
            if !dialogue
                && sheet.design.show_art
                && let Some(i) = destination
            {
                picture_part(
                    row,
                    ui,
                    i,
                    if tall { 38. } else { 28. } * scale,
                    Some(format!("action-icon-{ordinal}")),
                );
            } else {
                row.spawn((
                    part(format!("action-icon-{ordinal}")),
                    Node {
                        width: px(6.),
                        height: px(6.),
                        flex_shrink: 0.,
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::degrees(45.)),
                    BackgroundColor(accent),
                ));
            }
            row.spawn((
                part(format!("action-text-{ordinal}")),
                Text::new(label),
                face(ui, if tall || dialogue { 19. } else { 17. } * scale),
                TextColor(if primary { accent } else { PEARL }),
                Node {
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    ..default()
                },
            ));
        });
}

fn wing(
    key: &str,
    p: &mut ChildrenUi,
    ui: &UiFont,
    art: bool,
    width: f32,
    contents: impl FnOnce(&mut ChildrenUi),
) {
    p.spawn((
        part(key),
        Node {
            width: percent(width),
            flex_direction: FlexDirection::Column,
            row_gap: px(7.),
            padding: UiRect::all(px(36.)),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(INK),
    ))
    .with_children(|side| {
        edging(side, ui, art, 0.27).insert(part(format!("trim-{key}")));
        contents(side);
    });
}
#[expect(
    clippy::too_many_lines,
    reason = "The meter layers share one local palette and paint order"
)]
fn character_gauges(side: &mut ChildrenUi, sheet: &Sheet, ui: &UiFont, scale: f32) {
    let tint = |key: &str, fallback: Color| {
        sheet
            .design
            .parts
            .get(key)
            .and_then(|part| part.tint)
            .map_or(fallback, |[r, g, b]| Color::srgb_u8(r, g, b))
    };
    for (index, (value, maximum)) in sheet.readings.iter().copied().enumerate() {
        let n = index + 1;
        let (caption, fill) = if index == 0 {
            ("Vitalité", Color::srgb(0.64, 0.038, 0.072))
        } else {
            ("Endurance", Color::srgb(0.01, 0.39, 0.42))
        };
        side.spawn((
            part(format!("stat-{n}")),
            Node {
                width: percent(100.),
                // Include the former 2 px rim in the padding to keep the original geometry.
                padding: UiRect::axes(px(22.), px(9.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(INK),
        ))
        .with_children(|g| {
            let surface = || Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                top: px(0.),
                width: percent(100.),
                height: percent(100.),
                border_radius: BorderRadius::MAX,
                ..default()
            };
            g.spawn((
                part(format!("meter-{n}")),
                Node {
                    width: percent(meter_percent(value, maximum)),
                    ..surface()
                },
                BackgroundColor(fill),
            ));
            let edge = format!("meter-border-{n}");
            let stroke = tint(&edge, GOLD);
            g.spawn((
                part(edge),
                Node {
                    border: UiRect::all(px(2.)),
                    ..surface()
                },
                BorderColor::all(stroke),
                bevy::ui::FocusPolicy::Pass,
            ));
            let badge = sheet.design.show_art.then_some(ui.6.as_ref()).flatten();
            if let Some(items) = badge {
                g.spawn((
                    part(format!("meter-icon-{n}")),
                    tile(items, if index == 0 { 6 } else { 7 }),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(9.),
                        width: Val::Vh(2.8 * scale),
                        aspect_ratio: Some(1.),
                        border_radius: BorderRadius::MAX,
                        border: UiRect::all(px(1.)),
                        ..default()
                    },
                    BorderColor::all(GOLD),
                    bevy::ui::FocusPolicy::Pass,
                ));
            }
            g.spawn((
                part(format!("stat-label-{n}")),
                Node {
                    margin: UiRect::left(if badge.is_some() {
                        Val::Vh(2.95 * scale)
                    } else {
                        px(0.)
                    }),
                    ..default()
                },
                Text::new(caption),
                title_face(ui, 21. * scale),
                TextColor(Color::WHITE),
            ));
            let group = format!("stat-value-{n}");
            let ink = tint(&group, Color::WHITE);
            g.spawn((
                part(group.clone()),
                Node {
                    flex_shrink: 0.,
                    align_items: AlignItems::Center,
                    column_gap: Val::Vh(0.56 * scale),
                    ..default()
                },
            ))
            .with_children(|numbers| {
                for (suffix, text) in [
                    ("current", value.to_string()),
                    ("divider", "/".to_owned()),
                    ("max", maximum.to_string()),
                ] {
                    numbers.spawn((
                        part(format!("{group}-{suffix}")),
                        Text::new(text),
                        title_face(ui, 21. * scale),
                        TextColor(ink),
                    ));
                }
            });
        });
    }
}
#[expect(
    clippy::too_many_lines,
    reason = "The two page columns share one nested layout and choice callback"
)]
pub(super) fn columns(
    p: &mut ChildrenUi,
    sheet: &Sheet,
    ui: &UiFont,
    scale: f32,
    choices: impl Fn(&mut ChildrenUi),
) {
    let hero = sheet.page == Page::Character;
    let art = sheet.design.show_art;
    let tint = accent(&sheet.design);
    p.spawn(Node {
        width: percent(100.),
        flex_shrink: 0.,
        align_items: AlignItems::Start,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    })
    .with_children(|row| {
        if hero {
            dress_player(row, sheet, ui, scale);
        } else {
            wing("list", row, ui, art, 32., |side| {
                banner(side, sheet, ui, scale);
                choices(side);
            });
        }
        wing(
            "details",
            row,
            ui,
            art,
            if hero { 49. } else { 34. },
            |side| {
                if hero {
                    banner(side, sheet, ui, scale);
                } else if art {
                    side.spawn(Node {
                        width: percent(100.),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|center| {
                        picture_part(
                            center,
                            ui,
                            icon(sheet.page.screen_id()),
                            108. * scale,
                            Some("illustration".to_owned()),
                        );
                    });
                }
                if let Some(id) = sheet.inspect {
                    side.spawn((
                        super::inspection::Inspect(id),
                        Node {
                            align_self: AlignSelf::Center,
                            ..default()
                        },
                    ));
                }
                for (index, line) in sheet
                    .text
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .enumerate()
                {
                    if hero && index == 1 && sheet.readings[0].1 > 0 {
                        character_gauges(side, sheet, ui, scale);
                        continue;
                    }
                    let index = if hero && index > 1 && sheet.readings[0].1 > 0 {
                        index + 1
                    } else {
                        index
                    };
                    let lead = index == 0;
                    side.spawn((
                        part(format!("stat-{index}")),
                        Node {
                            width: percent(100.),
                            padding: UiRect::axes(px(12.), px(7.)),
                            border: UiRect::bottom(px(1.)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: px(12.),
                            ..default()
                        },
                        BorderColor::all(if lead { GOLD } else { TEAL }),
                        BackgroundColor(if lead { TEAL } else { INK }),
                    ))
                    .with_children(|stat| {
                        let (name, value) = line.split_once("   ").unwrap_or((line, ""));
                        stat.spawn((
                            part(format!("stat-label-{index}")),
                            Text::new(name),
                            title_face(ui, if lead { 25. } else { 19. } * scale),
                            TextColor(if lead { tint } else { PEARL }),
                            Node {
                                flex_basis: px(0.),
                                flex_grow: 1.,
                                min_width: px(0.),
                                ..default()
                            },
                        ));
                        if !value.is_empty() {
                            stat.spawn((
                                part(format!("stat-value-{index}")),
                                Text::new(value.trim()),
                                face(ui, 17. * scale),
                                TextColor(SEA),
                                Node {
                                    flex_basis: px(0.),
                                    flex_grow: 1.,
                                    min_width: px(0.),
                                    ..default()
                                },
                            ));
                        }
                    });
                }
                if hero
                    && art
                    && let Some(texture) = &ui.5
                {
                    let mut harbour = ImageNode::new(texture.clone());
                    harbour.color = Color::srgba(0.96, 0.82, 0.56, 0.88);
                    side.spawn((
                        part("illustration"),
                        harbour,
                        Node {
                            align_self: AlignSelf::Center,
                            width: percent(48.),
                            aspect_ratio: Some(2.),
                            ..default()
                        },
                    ));
                }
                if hero {
                    choices(side);
                }
            },
        );
    });
}

fn meter_percent(value: u32, maximum: u32) -> f32 {
    let hundredths = 10_000 * u64::from(value.min(maximum)) / u64::from(maximum.max(1));
    f32::from(u16::try_from(hundredths).unwrap_or(10_000)) / 100.0
}

#[test]
fn meter_percent_handles_empty_and_full_width_counters() {
    for (value, limit, expected) in [
        (0, 0, 0.),
        (3, 0, 0.),
        (3, 4, 75.),
        (u32::MAX, 1, 100.),
        (u32::MAX, u32::MAX, 100.),
    ] {
        assert!((meter_percent(value, limit) - expected).abs() < f32::EPSILON);
    }
}
