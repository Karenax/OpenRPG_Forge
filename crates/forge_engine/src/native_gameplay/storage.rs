//! One Bevy owner. A resident with transfer receipts is never a standalone save.
use super::solo_passage::LinkedSolo;
use crate::gameplay::GameplayRuntime;
use bevy::prelude::Resource;
use forge_core::ContentHash;
use forge_gameplay::{
    GameplayDocument,
    native_storage::{self, StartIntent},
};
use serde_json::Value;
use std::path::Path;

#[derive(Resource)]
pub(super) enum GameStorage {
    Single(native_storage::GameStorage),
    Linked(Box<LinkedSolo>),
}

impl GameStorage {
    pub(super) fn open(root: &Path, document: &GameplayDocument) -> Result<Self, String> {
        native_storage::GameStorage::open(root, document).map(Self::Single)
    }

    pub(super) fn linked(&self) -> Option<&LinkedSolo> {
        match self {
            Self::Single(_) => None,
            Self::Linked(linked) => Some(linked),
        }
    }

    pub(super) fn blocked(&self) -> bool {
        self.linked().is_some_and(|linked| linked.passage.blocked())
    }

    pub(super) fn has_saved_checkpoint(&self) -> bool {
        match self {
            Self::Single(slot) => slot.has_saved_checkpoint(),
            Self::Linked(linked) => linked.slot.has_saved_checkpoint(),
        }
    }

    /// Inspect the admitted slot only on opening the list or replacing a save.
    /// No resume intent is written until the player explicitly requests one.
    pub(super) fn resume_summary(&self, runtime: &GameplayRuntime) -> (bool, bool, &'static str) {
        if self.blocked() {
            return (
                false,
                false,
                "Terminez le passage pour reprendre la partie.",
            );
        }
        let live = runtime.session();
        let readable = match self {
            Self::Single(slot) => slot
                .resume_candidate(live.document(), live.source_hash(), false)
                .map(|v| v.is_some()),
            Self::Linked(linked) => linked.slot.metadata().map(|v| v.is_some()),
        };
        match readable {
            Ok(true) => (
                true,
                false,
                "Partie enregistrée · F9 pour la reprendre au prochain lancement.",
            ),
            Ok(false) => (
                false,
                false,
                "Aucune partie enregistrée pour cette aventure.",
            ),
            Err(reason) => {
                if let Self::Single(slot) = self
                    && matches!(
                        slot.resume_candidate(live.document(), live.source_hash(), true),
                        Ok(Some(_))
                    )
                {
                    return (
                        false,
                        true,
                        "Le jeu a été retouché. Choisissez la reprise après retouches compatibles pour continuer.",
                    );
                }
                tracing::warn!(%reason,"Cannot resume current game");
                (
                    false,
                    false,
                    "Reprise indisponible. La sauvegarde est illisible ou incompatible avec cette version du jeu.",
                )
            }
        }
    }

    pub(super) fn metadata(&self) -> Result<Option<Value>, String> {
        match self {
            Self::Single(slot) => slot.metadata(),
            Self::Linked(linked) => linked.slot.metadata(),
        }
    }

    pub(super) fn copy_committed_save(&self, output: &Path) -> Result<Value, String> {
        match self {
            Self::Single(slot) => slot.copy_committed_save(output),
            Self::Linked(linked) => linked.slot.copy_committed_save(output),
        }
    }

    #[cfg(test)]
    pub(super) fn save_live(&mut self, runtime: &GameplayRuntime) -> Result<(), String> {
        self.save_live_with_facing(runtime, None)
    }

    pub(super) fn save_live_with_facing(
        &mut self,
        runtime: &GameplayRuntime,
        facing: Option<i32>,
    ) -> Result<(), String> {
        match self {
            Self::Single(_) => self.save(&runtime.save_bytes()?),
            Self::Linked(linked) => {
                if linked.passage.blocked() {
                    return Err("Le passage doit être vérifié avant de sauvegarder.".into());
                }
                runtime.ensure_checkpoint_ready()?;
                linked
                    .slot
                    .save_with_facing(runtime.session(), facing)
                    .map(|_| ())
            }
        }
    }

    pub(super) fn save(&mut self, bytes: &[u8]) -> Result<(), String> {
        let Self::Single(slot) = self else {
            return Err("Une sauvegarde de zone isolée ne peut pas remplacer la campagne.".into());
        };
        slot.save_with_diagnostic(bytes, |error| {
            tracing::warn!(target: "forge::save", %error, "Could not commit gameplay checkpoint");
        })
    }

    #[cfg(test)]
    pub(super) fn requested_resume(
        &mut self,
        document: &GameplayDocument,
    ) -> Result<(Option<Vec<u8>>, bool), String> {
        self.requested_resume_with_intent(document, StartIntent::Legacy)
    }

    pub(super) fn requested_resume_with_intent(
        &mut self,
        document: &GameplayDocument,
        intent: StartIntent,
    ) -> Result<(Option<Vec<u8>>, bool), String> {
        let Self::Single(slot) = self else {
            return Err("La campagne doit être reprise avec les deux cartes vérifiées.".into());
        };
        slot.requested_resume_with_intent(document, intent)
    }

    pub(super) fn consume_resume_request(&mut self) -> Result<(), String> {
        match self {
            Self::Single(slot) => slot.consume_resume_request(),
            Self::Linked(linked) => linked.slot.consume_resume_request(),
        }
    }

    pub(super) fn request_resume(
        &mut self,
        document: &GameplayDocument,
        source: ContentHash,
        compatible: bool,
    ) -> Result<(), String> {
        match self {
            Self::Single(slot) => slot.request_resume(document, source, compatible),
            Self::Linked(linked) if !compatible && !linked.passage.blocked() => {
                linked.slot.request_resume()
            }
            Self::Linked(_) => {
                Err("Cette campagne exige une reprise exacte et un passage confirmé.".into())
            }
        }
    }

    pub(super) fn cancel_resume(&mut self, document: &GameplayDocument) -> Result<(), String> {
        match self {
            Self::Single(slot) => slot.cancel_resume(document),
            Self::Linked(_) => {
                Err("Conservez cette campagne et relancez-la depuis le lanceur.".into())
            }
        }
    }
}
