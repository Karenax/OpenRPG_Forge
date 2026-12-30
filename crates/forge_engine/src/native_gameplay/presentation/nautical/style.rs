//! Rendering-only derivatives of author settings. No handle is written to the game.
use super::{UiFont, chrome::LayoutPart};
use bevy::prelude::*;
use forge_gameplay::ScreenPart;
use std::collections::HashMap;

#[derive(Component)]
pub(in crate::native_gameplay) struct FreeLayer {
    screen: u8,
    key: String,
    kind: u8,
}

// One viewport-sized flex parent per free element keeps its origin independent of
// the panel scroll, zoom, and any transformations applied to other free elements.
#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy system parameters"
)]
pub(in crate::native_gameplay) fn free_layers(
    mut commands: Commands,
    runtime: Option<Res<crate::gameplay::GameplayRuntime>>,
    ui: Option<Res<super::super::NativeGameplayUi>>,
    font: Option<Res<UiFont>>,
    panels: Query<(Entity, &LayoutPart)>,
    visibility: Query<(&Visibility, &Node, Option<&GlobalZIndex>), Without<FreeLayer>>,
    parents: Query<&ChildOf>,
    mut layers: Query<(Entity, &FreeLayer, &mut GlobalZIndex), Without<LayoutPart>>,
) {
    let profile = runtime
        .as_deref()
        .and_then(|rt| rt.session().document().game_interface());
    if layers.is_empty()
        && profile.is_none_or(|p| {
            !p.screens
                .values()
                .any(|d| d.parts.values().any(|p| p.custom != 0))
        })
    {
        return;
    }
    let active = ui
        .as_ref()
        .and_then(|ui| {
            let view = ui.last_view.as_ref()?;
            if view.suspended || ui.recovery.is_some() {
                return None;
            }
            Some(if ui.open {
                view.sheet.as_ref().map_or(1, |s| s.screen)
            } else {
                1
            })
        })
        .unwrap_or(0);
    let (screen, z) = panels
        .iter()
        .filter_map(|(id, part)| {
            if !matches!(part.screen, 14 | 16..=23)
                || !matches!(part.key.as_str(), "panel" | "graphics-panel")
            {
                return None;
            }
            let mut depth = 0;
            for ancestor in std::iter::once(id).chain(parents.iter_ancestors::<ChildOf>(id)) {
                let Ok((visible, node, layer)) = visibility.get(ancestor) else {
                    continue;
                };
                if *visible == Visibility::Hidden || node.display == Display::None {
                    return None;
                }
                if let Some(layer) = layer {
                    depth = depth.max(layer.0);
                }
            }
            Some((part.screen, depth))
        })
        .max_by_key(|(_, z)| *z)
        .unwrap_or((active, 0));
    let mut desired = profile
        .and_then(|p| p.screen(screen))
        .into_iter()
        .flat_map(|d| &d.parts)
        .filter(|(_, p)| p.custom != 0 && !p.hidden)
        .map(|(key, p)| (key.as_str(), p))
        .collect::<std::collections::BTreeMap<_, _>>();
    for (entity, layer, mut depth) in &mut layers {
        if layer.screen == screen
            && let Some(p) = desired.get(layer.key.as_str())
            && p.custom == layer.kind
        {
            depth.set_if_neq(GlobalZIndex(z + i32::from(p.layer)));
            desired.remove(layer.key.as_str());
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (key, p) in desired {
        spawn_free(&mut commands, font.as_deref(), screen, z, key, p);
    }
}

/// One viewport-sized parent per free element, independent of panel scrolling.
fn spawn_free(
    commands: &mut Commands,
    font: Option<&UiFont>,
    screen: u8,
    z: i32,
    key: &str,
    part: &ScreenPart,
) {
    commands
        .spawn((
            FreeLayer {
                screen,
                key: key.to_owned(),
                kind: part.custom,
            },
            GlobalZIndex(z + i32::from(part.layer)),
            bevy::ui::FocusPolicy::Pass,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            let mut item = root.spawn((LayoutPart::new(screen, key), bevy::ui::FocusPolicy::Pass));
            if part.custom == 1 {
                item.insert((
                    Text::new(""),
                    TextLayout::no_wrap(),
                    TextFont {
                        font: font.map(|f| f.0.clone()).unwrap_or_default(),
                        font_size: FontSize::Vh(26. / 10.8),
                        ..default()
                    },
                    TextColor(super::PEARL),
                ));
            } else {
                item.insert((
                    ImageNode::default(),
                    Node {
                        height: Val::Vh(120. / 10.8),
                        flex_shrink: 0.,
                        ..default()
                    },
                ));
            }
        });
}

pub(super) fn motion(p: &ScreenPart, elapsed: f64, mut transform: UiTransform) -> UiTransform {
    if p.motion == 0 || p.amplitude == 0 {
        return transform;
    }
    let phase = std::f64::consts::TAU * elapsed * 1000. / f64::from(p.period_ms.max(1));
    #[allow(clippy::cast_possible_truncation, reason = "Sine is bounded by one")]
    let wave = phase.sin() as f32 * f32::from(p.amplitude);
    match p.motion {
        1 => transform.scale *= 1. + wave / 100.,
        2 => transform.translation.y = Val::Vh(f32::from(p.offset[1]) / 10. + wave / 10.8),
        3 => transform.rotation *= Rot2::degrees(wave),
        _ => {}
    }
    transform
}

#[derive(Hash, PartialEq, Eq)]
struct Ornament {
    source: AssetId<Image>,
    corners: [u8; 4],
    edges: [u8; 4],
}

impl Ornament {
    fn bake(&self, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        // Follow the exact nine-slice cuts used in frame(). Preserve RGB and
        // the centre, including the transparent pixels beyond the brass corners.
        let mut copy = images.get(self.source)?.clone();
        let width = usize::try_from(copy.width()).ok()?;
        let height = usize::try_from(copy.height()).ok()?;
        let bytes = copy.data.as_mut()?;
        if width < 500 || height < 500 || bytes.len() != width * height * 4 {
            return None;
        }
        let [tl, tr, br, bl] = self.corners;
        let [top, right, bottom, left] = self.edges;
        for (y, row) in bytes.chunks_exact_mut(width * 4).enumerate() {
            let values = if y < 250 {
                [tl, top, tr]
            } else if y >= height - 250 {
                [bl, bottom, br]
            } else {
                [left, 100, right]
            };
            let (start, rest) = row.split_at_mut(250 * 4);
            let (center, end) = rest.split_at_mut((width - 500) * 4);
            for (section, factor) in [start, center, end].into_iter().zip(values) {
                if factor == 100 {
                    continue;
                }
                for px in section.as_chunks_mut::<4>().0 {
                    px[3] = u8::try_from((u16::from(px[3]) * u16::from(factor) + 50) / 100)
                        .unwrap_or(255);
                }
            }
        }
        Some(images.add(copy))
    }
}

#[derive(Default)]
pub(in crate::native_gameplay) struct ArtCache {
    pictures: HashMap<String, (Option<Handle<Image>>, bool)>,
    ornaments: HashMap<Ornament, (Option<Handle<Image>>, bool)>,
}
impl ArtCache {
    pub(super) fn picture(
        &mut self,
        images: &mut Assets<Image>,
        p: &ScreenPart,
    ) -> Option<Handle<Image>> {
        let key = p.picture.as_deref()?;
        if let Some((image, used)) = self.pictures.get_mut(key) {
            *used = true;
            return image.clone();
        }
        let image = p
            .picture_bytes()
            .and_then(|bytes| super::decode(images, &bytes));
        self.pictures.insert(key.to_owned(), (image.clone(), true));
        image
    }

    pub(super) fn frame(
        &mut self,
        images: &mut Assets<Image>,
        p: &ScreenPart,
        base: &Handle<Image>,
    ) -> Option<Handle<Image>> {
        if p.corners == [100; 4] && p.edges == [100; 4] {
            return None;
        }
        let key = Ornament {
            source: base.id(),
            corners: p.corners,
            edges: p.edges,
        };
        let (image, used) = self
            .ornaments
            .entry(key)
            .or_insert_with_key(|k| (k.bake(images), true));
        *used = true;
        image.clone()
    }
    pub(super) fn finish_frame(&mut self) {
        self.pictures.retain(|_, (_, used)| std::mem::take(used));
        self.ornaments.retain(|_, (_, used)| std::mem::take(used));
    }
}
