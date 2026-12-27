//! Reversible per-zone art direction owned by its project. No renderer handles.
use super::{
    ZoneAuthoringHead,
    session::{ZoneAction, ZoneRequest},
};
use forge_core::{CommandId, ProjectId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneLook {
    pub version: u32,
    pub project_id: ProjectId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<BuildingPalette>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<SceneAtmosphere>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingPalette {
    pub name: String,
    pub walls: Finish,
    /// The lintel above a door is a visual landmark even when sound is off.
    pub lintel: Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finish {
    pub material: MaterialKind,
    pub color_srgb: [u8; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    Stone,
    Timber,
    Metal,
    Plaster,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    Clear,
    Overcast,
    Mist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneAtmosphere {
    /// Local time in the day. An explicit setting freezes the solar preview at this minute.
    pub minute: u16,
    pub weather: Weather,
    /// Offset in tenths of a photographic stop. Positive values brighten the view.
    pub exposure_tenths: i16,
    /// Zero disables the interior fill. The exterior never receives this light.
    pub indoor_brightness: u16,
}

impl SceneLook {
    pub fn validate(&self, project: ProjectId) -> Result<(), String> {
        if self.version != 1 || self.project_id != project {
            return Err("Le style appartient à un autre projet ou à une version inconnue.".into());
        }
        if self.atmosphere.is_none() && self.palette.is_none() {
            return Err("Choisissez une palette ou une ambiance.".into());
        }
        if let Some(palette) = &self.palette
            && (palette.name.trim() != palette.name
                || palette.name.is_empty()
                || palette.name.chars().count() > 64
                || palette.name.chars().any(char::is_control))
        {
            return Err("Nommez la palette en 64 caractères au maximum.".into());
        }
        if let Some(climate) = self.atmosphere
            && (climate.minute >= 1440
                || !(-30..=30).contains(&climate.exposure_tenths)
                || climate.indoor_brightness > 2000)
        {
            return Err("Vérifiez l’heure, l’exposition ou la lumière intérieure.".into());
        }
        Ok(())
    }
}

impl ZoneAuthoringHead {
    pub fn prepare_scene_look(
        &self,
        look: Option<SceneLook>,
        command_id: CommandId,
    ) -> Result<ZoneRequest, String> {
        self.validate()?;
        if let Some(value) = &look {
            value.validate(self.base.terrain.project_id)?;
        }
        let mut corrections = self.corrections.clone();
        corrections.scene_look = look;
        Ok(ZoneRequest {
            command_id,
            expected_hash: self.content_hash()?,
            expected_revision: self.revision,
            action: ZoneAction::edit(corrections),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authoring::new_terrain,
        module_package::{MODULE_SCENE_LOOK_API_VERSION, minimum_zone_api},
        zone_authoring::session::ZoneEditSession,
    };

    fn scene(head: &ZoneAuthoringHead) -> SceneLook {
        SceneLook {
            version: 1,
            project_id: head.base.terrain.project_id,
            palette: Some(BuildingPalette {
                name: "Ardoise".into(),
                walls: Finish {
                    material: MaterialKind::Stone,
                    color_srgb: [53, 65, 92],
                },
                lintel: Finish {
                    material: MaterialKind::Timber,
                    color_srgb: [162, 85, 52],
                },
            }),
            atmosphere: Some(SceneAtmosphere {
                minute: 743,
                weather: Weather::Overcast,
                exposure_tenths: -4,
                indoor_brightness: 256,
            }),
        }
    }

    fn session() -> ZoneEditSession {
        ZoneEditSession::from_initial_terrain(new_terrain("cour", "place", "Place").unwrap())
            .unwrap()
    }

    fn issue(session: &mut ZoneEditSession, action: ZoneAction, key: &str) {
        let request = ZoneRequest {
            command_id: CommandId::deterministic(key),
            expected_revision: session.head().revision,
            expected_hash: session.head().content_hash().unwrap(),
            action,
        };
        session.execute(&request).unwrap();
    }

    #[test]
    fn scene_look_restores_after_undo_in_every_encoding_without_renumbering_legacy_zones() {
        let mut game = session();
        let initial = game.archive_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&initial).contains("scene_look"));
        assert_eq!(
            ZoneEditSession::from_archive_bytes(&initial)
                .unwrap()
                .archive_bytes()
                .unwrap(),
            initial
        );
        assert_eq!(minimum_zone_api(&game), 1);
        let style = scene(game.head());
        let request = game
            .head()
            .prepare_scene_look(Some(style.clone()), CommandId::deterministic("ambiance"))
            .unwrap();
        game.preview(&request).unwrap();
        assert_eq!(initial, game.archive_bytes().unwrap());
        game.execute(&request).unwrap();
        assert_eq!(game.head().version, 21);
        issue(&mut game, ZoneAction::Undo, "undo");
        assert!(game.head().corrections.scene_look.is_none());
        assert_eq!(minimum_zone_api(&game), MODULE_SCENE_LOOK_API_VERSION);
        for (version, bytes) in [
            (58, game.archive_bytes().unwrap()),
            (59, game.compact_archive_bytes().unwrap()),
            (60, game.delta_archive_bytes().unwrap()),
        ] {
            let raw: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(raw["version"], version);
            let mut reopened = ZoneEditSession::from_archive_bytes(&bytes).unwrap();
            issue(&mut reopened, ZoneAction::Redo, "redo");
            assert_eq!(
                reopened.head().corrections.scene_look.as_ref(),
                Some(&style)
            );
            let reset = reopened
                .head()
                .prepare_scene_look(None, CommandId::deterministic("reset"))
                .unwrap();
            reopened.execute(&reset).unwrap();
            let reloaded =
                ZoneEditSession::from_archive_bytes(&reopened.archive_bytes().unwrap()).unwrap();
            assert!(reloaded.head().corrections.scene_look.is_none());
            assert_eq!(minimum_zone_api(&reloaded), MODULE_SCENE_LOOK_API_VERSION);
        }
    }

    #[test]
    fn incomplete_palette_foreign_project_and_bad_weather_leave_original_bytes_untouched() {
        let game = session();
        let initial = game.archive_bytes().unwrap();
        let good = scene(game.head());
        let mut missing = serde_json::to_value(&good).unwrap();
        missing["palette"]["lintel"]
            .as_object_mut()
            .unwrap()
            .remove("material");
        assert!(serde_json::from_value::<SceneLook>(missing).is_err());
        let defaults = good.atmosphere.unwrap();
        for bad in [
            SceneLook {
                version: 2,
                ..good.clone()
            },
            SceneLook {
                project_id: ProjectId::deterministic("other"),
                ..good.clone()
            },
            SceneLook {
                palette: None,
                atmosphere: None,
                ..good.clone()
            },
            SceneLook {
                atmosphere: Some(SceneAtmosphere {
                    minute: 1440,
                    ..defaults
                }),
                ..good.clone()
            },
            SceneLook {
                atmosphere: Some(SceneAtmosphere {
                    exposure_tenths: 31,
                    ..defaults
                }),
                ..good.clone()
            },
            SceneLook {
                atmosphere: Some(SceneAtmosphere {
                    indoor_brightness: 2001,
                    ..defaults
                }),
                ..good
            },
        ] {
            assert!(
                game.head()
                    .prepare_scene_look(Some(bad), CommandId::deterministic("refuse"))
                    .is_err()
            );
            assert_eq!(initial, game.archive_bytes().unwrap());
        }
    }
}
