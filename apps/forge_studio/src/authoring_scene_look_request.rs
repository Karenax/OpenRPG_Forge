//! Edition locale du style d’une zone. La prévisualisation ne touche pas aux sources.
use forge_project::{
    authoring::AuthoringRequest,
    zone_authoring::{
        ZoneAuthoringHead,
        look::{BuildingPalette, Finish, MaterialKind, SceneAtmosphere, SceneLook, Weather},
    },
};

#[derive(Clone, Debug)]
pub(super) struct FinishForm {
    pub material: String,
    pub color: String,
}

#[derive(Clone, Debug)]
pub(super) struct LookForm {
    pub use_palette: bool,
    pub name: String,
    pub walls: FinishForm,
    pub lintel: FinishForm,
    pub use_atmosphere: bool,
    pub time: String,
    pub weather: String,
    pub exposure: String,
    pub indoor: String,
}

impl From<Finish> for FinishForm {
    fn from(value: Finish) -> Self {
        let [r, g, b] = value.color_srgb;
        Self {
            material: match value.material {
                MaterialKind::Stone => "stone",
                MaterialKind::Timber => "timber",
                MaterialKind::Metal => "metal",
                MaterialKind::Plaster => "plaster",
            }
            .into(),
            color: format!("#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

impl FinishForm {
    fn parse(&self) -> Result<Finish, String> {
        let hex = self
            .color
            .strip_prefix('#')
            .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("Choisissez une couleur pour chaque matière.")?;
        let [_, r, g, b] = u32::from_str_radix(hex, 16)
            .map_err(|_| "Couleur invalide.")?
            .to_be_bytes();
        Ok(Finish {
            material: match self.material.as_str() {
                "stone" => MaterialKind::Stone,
                "timber" => MaterialKind::Timber,
                "metal" => MaterialKind::Metal,
                "plaster" => MaterialKind::Plaster,
                _ => return Err("Choisissez une matière dans la liste.".into()),
            },
            color_srgb: [r, g, b],
        })
    }
}

impl LookForm {
    pub fn from_look(value: Option<&SceneLook>) -> Self {
        let palette = value.and_then(|v| v.palette.as_ref());
        let weather = value.and_then(|v| v.atmosphere);
        let minute = weather.map_or(720, |v| v.minute);
        Self {
            use_palette: palette.is_some(),
            name: palette.map(|p| p.name.clone()).unwrap_or_default(),
            walls: palette
                .map_or(
                    Finish {
                        material: MaterialKind::Stone,
                        color_srgb: [166, 157, 145],
                    },
                    |p| p.walls,
                )
                .into(),
            lintel: palette
                .map_or(
                    Finish {
                        material: MaterialKind::Timber,
                        color_srgb: [107, 68, 45],
                    },
                    |p| p.lintel,
                )
                .into(),
            use_atmosphere: weather.is_some(),
            time: format!("{:02}:{:02}", minute / 60, minute % 60),
            weather: match weather.map_or(Weather::Clear, |v| v.weather) {
                Weather::Clear => "clear",
                Weather::Overcast => "overcast",
                Weather::Mist => "mist",
            }
            .into(),
            exposure: weather.map_or(0, |v| v.exposure_tenths).to_string(),
            indoor: weather.map_or(250, |v| v.indoor_brightness).to_string(),
        }
    }

    fn atmosphere(&self) -> Result<SceneAtmosphere, String> {
        let bad_time = "Choisissez une heure entre 00 h 00 et 23 h 59.";
        let (hours, minutes) = self.time.split_once(':').ok_or(bad_time)?;
        let parse = |text: &str, max| {
            text.parse::<u16>()
                .ok()
                .filter(|v| text.len() == 2 && text.bytes().all(|c| c.is_ascii_digit()) && *v < max)
                .ok_or(bad_time)
        };
        Ok(SceneAtmosphere {
            minute: parse(hours, 24)? * 60 + parse(minutes, 60)?,
            weather: match self.weather.as_str() {
                "clear" => Weather::Clear,
                "overcast" => Weather::Overcast,
                "mist" => Weather::Mist,
                _ => return Err("Choisissez un temps dans la liste.".into()),
            },
            exposure_tenths: self.exposure.parse().map_err(|_| "Exposition invalide.")?,
            indoor_brightness: self
                .indoor
                .parse()
                .map_err(|_| "Lumière intérieure invalide.")?,
        })
    }

    fn parse(&self, head: &ZoneAuthoringHead) -> Result<SceneLook, String> {
        Ok(SceneLook {
            version: 1,
            project_id: head.base.terrain.project_id,
            palette: if self.use_palette {
                Some(BuildingPalette {
                    name: self.name.trim().to_owned(),
                    walls: self.walls.parse()?,
                    lintel: self.lintel.parse()?,
                })
            } else {
                None
            },
            atmosphere: self.use_atmosphere.then(|| self.atmosphere()).transpose()?,
        })
    }
}

pub(super) fn preview(
    head: &ZoneAuthoringHead,
    form: Option<&LookForm>,
) -> Result<AuthoringRequest, String> {
    let look = form.map(|v| v.parse(head)).transpose()?;
    let identity = forge_core::canonical_json_sha256(&(head.content_hash()?, &look))
        .map_err(|error| error.to_string())?;
    Ok(AuthoringRequest::PreviewZone {
        request: head.prepare_scene_look(
            look,
            forge_core::CommandId::deterministic(format!("scene-look:{identity}")),
        )?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_project::{authoring::new_terrain, zone_authoring::session::ZoneEditSession};

    #[test]
    fn style_fields_round_trip_preserve_source_and_reject_bad_hours_and_colours() {
        let mut zone = ZoneEditSession::from_initial_terrain(
            new_terrain("look-ui", "look-ui-zone", "Ferme").unwrap(),
        )
        .unwrap();
        let original = zone.archive_bytes().unwrap();
        let mut draft = LookForm::from_look(None);
        assert!(preview(zone.head(), Some(&draft)).is_err());
        draft.use_palette = true;
        draft.use_atmosphere = true;
        draft.name = "  Terres rouges  ".into();
        draft.walls.color = "#dd5402".into();
        draft.lintel.material = "metal".into();
        draft.indoor = "2000".into();
        draft.exposure = "-30".into();
        draft.weather = "mist".into();
        for bad in ["00:60", "24:00", "0:00", "+1:00", "13:45:00"] {
            draft.time = bad.into();
            assert!(preview(zone.head(), Some(&draft)).is_err());
        }
        draft.time = "23:59".into();
        draft.lintel.color = "#a0éff".into();
        assert!(preview(zone.head(), Some(&draft)).is_err());
        draft.lintel.color = "#eeabcd".into();
        let AuthoringRequest::PreviewZone { request } = preview(zone.head(), Some(&draft)).unwrap()
        else {
            panic!("Le style doit passer par l’aperçu");
        };
        let applied = zone.preview(&request).unwrap().applied.scene_look.unwrap();
        assert_eq!(zone.archive_bytes().unwrap(), original);
        assert_eq!(applied.atmosphere.unwrap().minute, 1439);
        let palette = applied.palette.as_ref().unwrap();
        assert_eq!(palette.name, "Terres rouges");
        assert_eq!(palette.walls.color_srgb, [221, 84, 2]);
        assert_eq!(palette.lintel.material, MaterialKind::Metal);
        zone.execute(&request).unwrap();
        let restored = LookForm::from_look(zone.head().corrections.scene_look.as_ref());
        assert_eq!(restored.parse(zone.head()).unwrap(), applied);
        let AuthoringRequest::PreviewZone { request } = preview(zone.head(), None).unwrap() else {
            panic!("Le retrait doit passer par l’aperçu");
        };
        zone.execute(&request).unwrap();
        assert_eq!(zone.head().corrections.scene_look, None);
    }
}
