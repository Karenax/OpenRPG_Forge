//! Author-owned display choices, independent of the player's save and local preferences.
use crate::{GameplayDocument, GameplayError};
use forge_core::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterfaceStyle {
    #[default]
    Marine,
    Forest,
    Slate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentAttachment {
    pub pickup: EntityId,
    pub joint: String,
    pub offset_mm: [i16; 3],
    pub degrees: [i16; 3],
    pub scale_percent: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silhouette: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvatarFit {
    pub height_percent: u16,
    pub build_percent: u16,
    /// Optional tint, restricted to an explicitly named mesh in the model.
    pub mesh_name: String,
    pub tint: [u8; 3],
}
impl Default for AvatarFit {
    fn default() -> Self {
        Self {
            height_percent: 100,
            build_percent: 100,
            mesh_name: String::new(),
            tint: [255; 3],
        }
    }
}

/// Offset in thousandths of the viewport, size relative to the native widget.
/// The same widget keeps its input, focus and dynamic game data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenPart {
    pub version: u8,
    pub offset: [i16; 2],
    pub size: [u16; 2],
    pub layer: i16,
    pub tint: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "is_zero_angle")]
    pub rotation: i16,
    #[serde(default = "opaque", skip_serializing_if = "is_opaque")]
    pub opacity: u8,
    #[serde(default = "natural_font", skip_serializing_if = "is_natural_font")]
    pub font_percent: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadow: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u8>,
    #[serde(default, skip_serializing_if = "part_default")]
    pub font: u8,
    #[serde(default, skip_serializing_if = "part_default")]
    pub motion: u8,
    #[serde(default, skip_serializing_if = "part_default")]
    pub amplitude: u8,
    #[serde(default = "two_seconds", skip_serializing_if = "default_period")]
    pub period_ms: u16,
    #[serde(default, skip_serializing_if = "part_default")]
    pub hover: Option<[u8; 3]>,
    #[serde(default = "whole_frame", skip_serializing_if = "full_frame")]
    pub corners: [u8; 4],
    #[serde(default = "whole_frame", skip_serializing_if = "full_frame")]
    pub edges: [u8; 4],
    #[serde(default, skip_serializing_if = "part_default")]
    pub picture: Option<String>,
    #[serde(default, skip_serializing_if = "part_default")]
    pub source_name: Option<String>,
    #[serde(default, skip_serializing_if = "part_default")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "part_default")]
    pub group: u16,
    #[serde(default, skip_serializing_if = "part_default")]
    pub custom: u8,
    #[serde(default, skip_serializing_if = "part_default")]
    pub yaw: i16,
    #[serde(default, skip_serializing_if = "part_default")]
    pub pitch: i16,
    #[serde(default = "natural_font", skip_serializing_if = "is_natural_font")]
    pub zoom: u16,
    #[serde(default = "natural_font", skip_serializing_if = "is_natural_font")]
    pub light: u16,
    #[serde(default, skip_serializing_if = "part_default")]
    pub spin: i16,
}
fn part_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}
fn two_seconds() -> u16 {
    2000
}
fn default_period(value: &u16) -> bool {
    *value == two_seconds()
}
fn whole_frame() -> [u8; 4] {
    [100; 4]
}
fn full_frame(value: &[u8; 4]) -> bool {
    *value == whole_frame()
}
fn opaque() -> u8 {
    100
}
fn natural_font() -> u16 {
    100
}
fn is_zero_angle(value: &i16) -> bool {
    *value == 0
}
fn is_opaque(value: &u8) -> bool {
    *value == opaque()
}
fn is_natural_font(value: &u16) -> bool {
    *value == natural_font()
}
impl Default for ScreenPart {
    fn default() -> Self {
        Self {
            version: 1,
            offset: [0, 0],
            size: [100, 100],
            layer: 0,
            tint: None,
            rotation: 0,
            opacity: opaque(),
            font_percent: natural_font(),
            caption: None,
            shadow: false,
            icon: None,
            font: 0,
            motion: 0,
            amplitude: 0,
            period_ms: 2000,
            hover: None,
            corners: [100; 4],
            edges: [100; 4],
            picture: None,
            source_name: None,
            hidden: false,
            group: 0,
            custom: 0,
            yaw: 0,
            pitch: 0,
            zoom: 100,
            light: 100,
            spin: 0,
        }
    }
}
impl ScreenPart {
    /// Avoid changing legacy documents when an author restores all advanced properties.
    pub fn edit_version(&self) -> u8 {
        if self.font != 0
            || self.motion != 0
            || self.amplitude != 0
            || self.period_ms != 2000
            || self.hover.is_some()
            || self.corners != [100; 4]
            || self.edges != [100; 4]
            || self.picture.is_some()
            || self.source_name.is_some()
            || self.hidden
            || self.group != 0
            || self.custom != 0
            || self.yaw != 0
            || self.pitch != 0
            || self.zoom != 100
            || self.light != 100
            || self.spin != 0
        {
            return 3;
        }
        if self.rotation == 0
            && self.opacity == 100
            && self.font_percent == 100
            && self.caption.is_none()
            && self.icon.is_none()
            && !self.shadow
        {
            1
        } else {
            2
        }
    }

    /// Overrides are literal labels, never substitutes for live values or transaction details.
    pub fn allows_caption(screen: u8, key: &str) -> bool {
        if key.starts_with("custom-") {
            return true;
        }
        match screen {
            15 => matches!(
                key,
                "title"
                    | "summary"
                    | "refresh"
                    | "new-caption"
                    | "resume-caption"
                    | "load-caption"
                    | "multiplayer-caption"
                    | "settings-caption"
                    | "quit-caption"
            ),
            14 => {
                matches!(
                    key,
                    "graphics-advice"
                        | "graphics-help"
                        | "setting-help"
                        | "graphics-4-caption"
                        | "graphics-5-caption"
                        | "graphics-6-caption"
                        | "graphics-8-caption"
                        | "graphics-9-caption"
                        | "graphics-18-caption"
                ) || ((key.starts_with("adjust-") || key.starts_with("setting-"))
                    && key.ends_with("-caption"))
            }
            16..=23 => {
                key == "help"
                    || ((key.starts_with("option-") || key.starts_with("phase-"))
                        && key.ends_with("-caption"))
            }
            _ => {
                matches!(
                    key,
                    "category"
                        | "back-help"
                        | "keys-help"
                        | "vital-life-label"
                        | "vital-energy-label"
                        | "empty"
                        | "save-caption"
                        | "resume-caption"
                        | "quit-caption"
                        | "compatible-caption"
                        | "fresh-caption"
                ) || (key == "title" && screen != 8)
                    || key.starts_with("tab-label-")
                    || key.starts_with("gear-label-")
                    || (screen == 3 && matches!(key, "stat-label-1" | "stat-label-2"))
            }
        }
    }

    pub fn allows_icon(screen: u8, key: &str) -> bool {
        match screen {
            15 => matches!(
                key,
                "new-icon"
                    | "resume-icon"
                    | "load-icon"
                    | "multiplayer-icon"
                    | "settings-icon"
                    | "quit-icon"
            ),
            14 => key == "graphics-emblem",
            _ => {
                matches!(
                    key,
                    "capacity-icon"
                        | "emblem"
                        | "shop-seal-0"
                        | "shop-seal-1"
                        | "seal"
                        | "windrose"
                        | "item-art"
                ) || (screen == 5 && key == "engraving")
                    || (screen != 3 && key == "illustration")
                    || ["action-icon-", "gear-art-", "cell-art-", "meter-icon-"]
                        .iter()
                        .any(|k| key.starts_with(k))
                    || (key.starts_with("goods-") && key.ends_with("-icon"))
            }
        }
    }

    pub fn allows_picture(screen: u8, key: &str) -> bool {
        Self::allows_icon(screen, key) || (screen == 15 && matches!(key, "logo" | "compass"))
    }
    pub fn allows_hiding(screen: u8, key: &str) -> bool {
        key.starts_with("custom-")
            || Self::allows_picture(screen, key)
            || key.starts_with("trim-")
            || matches!(
                key,
                "category"
                    | "bag-rule"
                    | "left-rule"
                    | "right-rule"
                    | "left-gem"
                    | "right-gem"
                    | "shop-rule-0"
                    | "shop-rule-1"
            )
            || (screen == 15 && key == "summary")
    }
    pub fn picture_bytes(&self) -> Option<Vec<u8>> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let data = self
            .picture
            .as_ref()?
            .strip_prefix("data:image/png;base64,")?;
        if data.len() > 349_528 {
            return None;
        }
        STANDARD.decode(data).ok().filter(|v| v.len() <= 262_144)
    }
    /// Validate the complete image before it enters the project or renderer.
    pub fn valid_picture(&self) -> bool {
        let Some(bytes) = self.picture_bytes() else {
            return false;
        };
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_limits(png::Limits {
            bytes: 4 * 1024 * 1024,
        });
        let Ok(mut reader) = decoder.read_info() else {
            return false;
        };
        let info = reader.info();
        if info.width > 512
            || info.height > 512
            || info.animation_control.is_some()
            || info.bit_depth != png::BitDepth::Eight
        {
            return false;
        }
        let Some(len) = reader.output_buffer_size() else {
            return false;
        };
        reader.next_frame(&mut vec![0; len]).is_ok() && reader.finish().is_ok()
    }
    fn invalid_extras(&self, screen: u8, key: &str) -> bool {
        if let Some(n) = key.strip_prefix("custom-") {
            if !n
                .parse::<u8>()
                .is_ok_and(|v| (1..=64).contains(&v) && v.to_string() == n)
            {
                return true;
            }
            match self.custom {
                1 if self.caption.is_some() && self.picture.is_none() => {}
                2 if self.picture.is_some() && self.caption.is_none() => {}
                _ => return true,
            }
        } else if self.custom != 0 {
            return true;
        }
        if let Some(name) = &self.source_name {
            if self.picture.is_none()
                || name.trim().is_empty()
                || name.chars().count() > 128
                || name
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '/' | '\\'))
            {
                return true;
            }
        }
        self.font > 3
            || self.motion > 3
            || self.amplitude > 30
            || !(400..=10000).contains(&self.period_ms)
            || self.corners.iter().chain(&self.edges).any(|x| *x > 100)
            || self.group > 512
            || (self.hidden && !Self::allows_hiding(screen, key))
            || self.picture.is_some()
                && (self.source_name.is_none()
                    || self.icon.is_some()
                    || (self.custom != 2 && !Self::allows_picture(screen, key))
                    || !self.valid_picture())
            || !(-180..=180).contains(&self.yaw)
            || !(-40..=40).contains(&self.pitch)
            || !(50..=200).contains(&self.zoom)
            || !(20..=200).contains(&self.light)
            || !(-90..=90).contains(&self.spin)
            || (key != "avatar"
                && (self.yaw != 0
                    || self.pitch != 0
                    || self.zoom != 100
                    || self.light != 100
                    || self.spin != 0))
    }
    fn invalid(&self, screen: u8, key: &str) -> bool {
        self.version != self.edit_version()
            || self.invalid_extras(screen, key)
            || !(-180..=180).contains(&self.rotation)
            || !(10..=100).contains(&self.opacity)
            || !(50..=200).contains(&self.font_percent)
            || self
                .icon
                .is_some_and(|n| n > 15 || !Self::allows_icon(screen, key))
            || self.caption.as_deref().is_some_and(|s| {
                !Self::allows_caption(screen, key)
                    || s.trim().is_empty()
                    || s.chars().count() > 80
                    || s.chars().any(char::is_control)
            })
            || self.offset.iter().any(|v| !(-1000..=1000).contains(v))
            || self.size.iter().any(|v| !(25..=300).contains(v))
            || !(-20..=20).contains(&self.layer)
    }
}

/// Presentation overrides keyed by stable screen number, independent of game rules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenDesign {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, ScreenPart>,
    pub title: String,
    pub accent: [u8; 3],
    pub width_percent: u8,
    pub show_art: bool,
}
impl Default for ScreenDesign {
    fn default() -> Self {
        Self {
            parts: BTreeMap::new(),
            title: String::new(),
            accent: [241, 202, 135],
            width_percent: 100,
            show_art: true,
        }
    }
}

// Internally tagged command envelopes buffer JSON object keys as strings.
fn screen_map<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<u8, ScreenDesign>, D::Error> {
    use serde::de::{Error, MapAccess, Visitor};
    struct Screens;
    impl<'de> Visitor<'de> for Screens {
        type Value = BTreeMap<u8, ScreenDesign>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("screen numbers and designs")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut screens = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                let id = key.parse::<u8>().map_err(M::Error::custom)?;
                if key != id.to_string() || screens.contains_key(&id) || !(1..=34).contains(&id) {
                    return Err(M::Error::custom("invalid or duplicate screen number"));
                }
                screens.insert(id, map.next_value()?);
            }
            Ok(screens)
        }
    }
    deserializer.deserialize_map(Screens)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameInterface {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "screen_map")]
    pub screens: BTreeMap<u8, ScreenDesign>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<String, BTreeMap<String, AvatarFit>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attachments: BTreeMap<EntityId, EquipmentAttachment>,
    pub version: u32,
    pub style: InterfaceStyle,
    pub show_hints: bool,
    pub show_vitals: bool,
    pub show_tracker: bool,
    /// Optional groups on the character sheet. Vitality and total protection remain visible.
    #[serde(default = "sheet_defaults")]
    pub sheet_groups: [bool; 5],
    #[serde(default)]
    pub vital_percent: bool,
    /// Physical keys for bag, character, journal, map, techniques and spellbook.
    pub shortcuts: [char; 6],
    #[serde(default = "combat_defaults")]
    pub combat_keys: [char; 3],
    #[serde(default = "range_default")]
    pub target_range_m: u16,
    /// Known abilities not in this set remain techniques.
    pub spells: BTreeSet<EntityId>,
    #[serde(default, skip_serializing_if = "no_slots")]
    pub preparation_slots: u8,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schools: BTreeMap<EntityId, String>,
    /// Optional floor labels. Unlisted places belong to the ground floor.
    pub floors: BTreeMap<EntityId, i16>,
    pub discovery_radius_m: u16,
    /// Optional rendezvous. Neither the name nor the position reveals an unexplored place.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub objectives: BTreeMap<EntityId, EntityId>,
}

fn no_slots(value: &u8) -> bool {
    *value == 0
}

fn sheet_defaults() -> [bool; 5] {
    [true; 5]
}

fn combat_defaults() -> [char; 3] {
    ['T', 'X', 'F']
}
fn range_default() -> u16 {
    35
}

impl Default for GameInterface {
    fn default() -> Self {
        Self {
            version: 1,
            screens: BTreeMap::new(),
            attachments: BTreeMap::new(),
            looks: BTreeMap::new(),
            style: InterfaceStyle::Marine,
            show_hints: true,
            show_vitals: true,
            show_tracker: true,
            sheet_groups: sheet_defaults(),
            vital_percent: false,
            combat_keys: combat_defaults(),
            target_range_m: range_default(),
            shortcuts: ['I', 'C', 'J', 'M', 'K', 'L'],
            spells: BTreeSet::new(),
            preparation_slots: 0,
            schools: BTreeMap::new(),
            floors: BTreeMap::new(),
            discovery_radius_m: 12,
            objectives: BTreeMap::new(),
        }
    }
}

impl GameInterface {
    pub fn screen(&self, id: u8) -> Option<&ScreenDesign> {
        self.screens.get(&id)
    }

    pub fn nearby_places<'a>(
        &'a self,
        doc: &'a GameplayDocument,
        position: forge_core::Vec3,
    ) -> impl Iterator<Item = EntityId> + 'a {
        let distance = move |p: forge_core::Vec3| {
            (p.x - position.x).powi(2) + (p.y - position.y).powi(2) + (p.z - position.z).powi(2)
        };
        let floor = move |id| self.floors.get(&id).copied().unwrap_or_default();
        let current = doc
            .places
            .iter()
            .min_by(|a, b| distance(a.position).total_cmp(&distance(b.position)))
            .map(|p| floor(p.id));
        let radius = f32::from(self.discovery_radius_m).powi(2);
        doc.places
            .iter()
            .filter(move |p| {
                Some(floor(p.id)) == current
                    && (position.y - p.position.y).abs() <= 2.0
                    && distance(p.position) <= radius
            })
            .map(|p| p.id)
    }

    pub fn avatar_fit(&self, shape: &str, variant: Option<&str>) -> Option<&AvatarFit> {
        let choices = self.looks.get(shape)?;
        variant
            .and_then(|id| choices.get(id))
            .or_else(|| choices.get(""))
    }

    pub const COMMANDS: [&'static str; 6] = [
        "Inventaire",
        "Personnage",
        "Journal",
        "Carte",
        "Techniques",
        "Grimoire",
    ];
    // Reserved movement, interaction, graphics, menu and recovery keys are excluded.
    pub const KEYS: [char; 9] = ['I', 'C', 'J', 'M', 'K', 'L', 'B', 'N', 'U'];

    pub fn validate(&self, document: &GameplayDocument) -> Result<(), GameplayError> {
        let invalid = |message: &str| GameplayError::InvalidDocument(message.to_owned());
        if self.screens.iter().any(|(id, screen)| {
            !(1..=34).contains(id)
                || !(75..=125).contains(&screen.width_percent)
                || screen.parts.len() > 512
                || screen.parts.iter().any(|(key, part)| {
                    key.is_empty()
                        || key.len() > 64
                        || !key
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                        || part.invalid(*id, key)
                })
                || screen.title.chars().count() > 48
                || screen.title.chars().any(char::is_control)
                || screen.accent.iter().copied().max().unwrap_or_default() < 128
        }) {
            return Err(invalid(
                "Vérifiez la position, les dimensions, le titre et la couleur des éléments de chaque écran.",
            ));
        }
        if self.version != 1 {
            return Err(invalid("Version de l’interface de jeu inconnue."));
        }
        for (index, key) in self.shortcuts.iter().enumerate() {
            if !Self::KEYS.contains(key) {
                return Err(invalid(
                    "Cette touche est réservée. Choisissez une autre touche.",
                ));
            }
            if let Some(other) = self.shortcuts[..index].iter().position(|k| k == key) {
                return Err(invalid(&format!(
                    "La touche {key} est affectée à « {} » et « {} ». Choisissez deux touches différentes.",
                    Self::COMMANDS[other],
                    Self::COMMANDS[index]
                )));
            }
        }
        if !(1..=100).contains(&self.target_range_m)
            || self.combat_keys.iter().enumerate().any(|(i, k)| {
                !['T', 'X', 'F', 'H', 'Y'].contains(k) || self.combat_keys[..i].contains(k)
            })
        {
            return Err(invalid(
                "Utilisez trois touches distinctes pour le combat et une portée de sélection de 1 à 100 mètres.",
            ));
        }
        if !(1..=250).contains(&self.discovery_radius_m) {
            return Err(invalid(
                "Le rayon de découverte doit être compris entre 1 et 250 m.",
            ));
        }
        if self.floors.iter().any(|(id, floor)| {
            !(-99..=99).contains(floor) || !document.places.iter().any(|p| p.id == *id)
        }) {
            return Err(invalid("Vérifiez les lieux et leurs étages, de −99 à 99."));
        }
        for (shape, variants) in &self.looks {
            let allowed = document
                .creator
                .as_ref()
                .and_then(|c| c.character_creation.as_ref())
                .and_then(|p| p.appearances.get(shape));
            if allowed.is_none()
                || variants.iter().any(|(id, fit)| {
                    (!id.is_empty() && !allowed.is_some_and(|ids| ids.contains(id)))
                        || !(75..=125).contains(&fit.height_percent)
                        || !(75..=125).contains(&fit.build_percent)
                        || fit.mesh_name.len() > 128
                        || fit.mesh_name.chars().any(char::is_control)
                })
            {
                return Err(invalid(
                    "Vérifiez les silhouettes, variantes et proportions du personnage.",
                ));
            }
        }
        for (item, binding) in &self.attachments {
            if document.item(*item).and_then(|i| i.equipment()).is_none()
                || !document.object(binding.pickup).is_some_and(
                    |o| matches!(&o.kind,crate::ObjectKind::Pickup{item:key,..} if key==item),
                )
                || binding.joint.trim().is_empty()
                || binding.joint.len() > 128
                || binding.joint.chars().any(char::is_control)
                || !(1..=1000).contains(&binding.scale_percent)
                || binding
                    .offset_mm
                    .iter()
                    .any(|v| !(-3000..=3000).contains(v))
                || binding.degrees.iter().any(|v| !(-360..=360).contains(v))
                || binding.silhouette.as_ref().is_some_and(|key| {
                    document
                        .creator
                        .as_ref()
                        .and_then(|c| c.character_creation.as_ref())
                        .is_none_or(|p| !p.appearances.contains_key(key))
                })
            {
                return Err(invalid(
                    "Vérifiez le modèle, la silhouette et le point d’attache de l’équipement.",
                ));
            }
        }
        if self.objectives.iter().any(|(quest, place)| {
            document.quest(*quest).is_none() || !document.places.iter().any(|p| p.id == *place)
        }) {
            return Err(invalid(
                "Un objectif de la carte se réfère à une quête ou un lieu absent.",
            ));
        }
        if self.preparation_slots > 32
            || (self.preparation_slots > 0 && self.spells.is_empty())
            || self.schools.iter().any(|(id, name)| {
                !self.spells.contains(id)
                    || name.trim().is_empty()
                    || name.len() > 96
                    || name.chars().any(char::is_control)
            })
        {
            return Err(invalid(
                "Vérifiez les écoles de magie, les sorts et le nombre d’emplacements de préparation.",
            ));
        }
        if self.spells.iter().any(|id| {
            document
                .simulation
                .as_ref()
                .and_then(|s| s.ability(*id))
                .is_none()
        }) {
            return Err(invalid(
                "Un sort du grimoire est absent des capacités de cette carte.",
            ));
        }
        Ok(())
    }
}

impl GameplayDocument {
    #[must_use]
    pub fn game_interface(&self) -> Option<&GameInterface> {
        self.creator.as_ref()?.interface.as_ref()
    }

    pub fn with_game_interface(
        &self,
        interface: Option<GameInterface>,
    ) -> Result<Self, GameplayError> {
        if self.creator.is_none() && interface.is_none() {
            return Ok(self.clone());
        }
        let mut creator = self.creator_configuration();
        creator.interface = interface;
        self.with_creator_configuration(creator)
    }
}
