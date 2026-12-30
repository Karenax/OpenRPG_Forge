//! Availability of document tabs while preserving active or unfinished work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DocumentKind {
    Map,
    Gameplay,
    Dialogue,
    Quest,
    Script,
}

impl DocumentKind {
    pub(crate) const ALL: [Self; 5] = [
        Self::Map,
        Self::Gameplay,
        Self::Dialogue,
        Self::Quest,
        Self::Script,
    ];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Gameplay => "gameplay",
            Self::Dialogue => "dialogue",
            Self::Quest => "quest",
            Self::Script => "script",
        }
    }

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Map => 0,
            Self::Gameplay => 1,
            Self::Dialogue => 2,
            Self::Quest => 3,
            Self::Script => 4,
        }
    }

    pub(crate) fn available(
        self,
        source: Option<&forge_gameplay::GameplayDocument>,
        active: bool,
        dirty: bool,
    ) -> bool {
        use forge_gameplay::CreatorSurface;
        let surface = match self {
            Self::Map | Self::Gameplay => return true,
            Self::Dialogue => CreatorSurface::Dialogues,
            Self::Quest => CreatorSurface::Quests,
            Self::Script => CreatorSurface::SandboxedScripts,
        };
        active || dirty || source.is_some_and(|source| source.surface_visible(surface))
    }

    pub(crate) const fn draft_prefixes(self) -> &'static [&'static str] {
        match self {
            Self::Dialogue => &["editor.dialogue_controls."],
            Self::Quest => &[
                "editor.quest_definition_controls.",
                "editor.quest_flow_controls.",
            ],
            Self::Script => &["editor.script_controls."],
            Self::Map | Self::Gameplay => &[],
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Map => "Carte",
            Self::Gameplay => "Personnages et objets",
            Self::Dialogue => "Dialogue",
            Self::Quest => "Quête et journal",
            Self::Script => "Script",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DocumentKind;

    #[test]
    fn profile_controls_each_document_independently() {
        use forge_core::{AreaId, EntityId, ModuleId};
        use forge_gameplay::{CreatorConfiguration, CreatorSurface, GameplayDocument};
        let mut document: GameplayDocument = serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1,
            "module_id":ModuleId::deterministic("profile-module"),
            "area_id":AreaId::deterministic("profile-area"),
            "player":EntityId::deterministic("profile-player"),
            "profile":{"id":"test","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
                "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,
                "max_action_receipts":512,"max_events_per_tick":128},
            "actors":[],"items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
        }))
        .unwrap();
        document.creator = Some(CreatorConfiguration {
            schema: "forge.creator".into(),
            version: 1,
            required_capabilities: vec![],
            surfaces: vec![],
            blueprints: None,
            interface: None,
            reputation: None,
            character_creation: None,
        });
        let cases = [
            (DocumentKind::Dialogue, CreatorSurface::Dialogues),
            (DocumentKind::Quest, CreatorSurface::Quests),
            (DocumentKind::Script, CreatorSurface::SandboxedScripts),
        ];
        for (kind, surface) in cases {
            assert!(!kind.available(Some(&document), false, false));
            document.creator.as_mut().unwrap().surfaces.push(surface);
            assert!(kind.available(Some(&document), false, false));
            document.creator.as_mut().unwrap().surfaces.clear();
            assert!(kind.available(Some(&document), false, true));
            assert!(!kind.available(Some(&document), false, false));
        }
        document.creator = None;
        assert!(DocumentKind::Dialogue.available(Some(&document), false, false));
    }

    #[test]
    fn hidden_documents_reject_opening_but_keep_active_or_dirty_work() {
        for kind in [
            DocumentKind::Dialogue,
            DocumentKind::Quest,
            DocumentKind::Script,
        ] {
            assert!(!kind.available(None, false, false));
            assert!(kind.available(None, true, false));
            assert!(kind.available(None, false, true));
            assert!(!kind.draft_prefixes().is_empty());
        }
        assert!(DocumentKind::Map.available(None, false, false));
        assert!(DocumentKind::Gameplay.available(None, false, false));
        assert!(DocumentKind::Map.draft_prefixes().is_empty());
        assert_ne!(
            DocumentKind::Dialogue.draft_prefixes(),
            DocumentKind::Quest.draft_prefixes()
        );
        assert_ne!(
            DocumentKind::Quest.draft_prefixes(),
            DocumentKind::Script.draft_prefixes()
        );
    }
}
