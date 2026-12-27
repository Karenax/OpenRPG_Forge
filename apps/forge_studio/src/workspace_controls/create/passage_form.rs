//! A passage links one authored door to another included map of the same module.
use forge_core::{AreaId, EntityId, ModuleId, ProjectId, Vec3};
use forge_project::{
    authoring::workspace::WorkspaceHostState,
    module_package::{ModulePassage, PassageArrival},
    workspace::session::WorkspaceAction,
};

/// Unedited fields retain their value. An explicit replacement may clear it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FieldEdit<T> {
    Keep,
    Replace(Option<T>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PassageSource {
    pub area_id: AreaId,
    pub name: String,
    pub doors: Vec<(EntityId, String)>,
    pub quests: Vec<(EntityId, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PassageForm {
    pub project_id: ProjectId,
    pub(super) module_id: ModuleId,
    pub title: String,
    entry: AreaId,
    pub sources: Vec<PassageSource>,
    pub targets: Vec<(AreaId, String)>,
    passages: Vec<ModulePassage>,
}

fn label(name: &str, position: Vec3) -> String {
    format!(
        "{name} · X {} / Y {} / Z {} m",
        position.x, position.y, position.z
    )
}

impl PassageForm {
    pub fn read(state: Option<&WorkspaceHostState>, selected: &str) -> Result<Self, &'static str> {
        let state = state.ok_or("Ouvrez un espace de travail.")?;
        let (project, module) = state
            .head
            .as_ref()
            .and_then(|head| {
                head.projects.iter().find_map(|project| {
                    project
                        .modules
                        .iter()
                        .find(|module| module.id.to_string() == selected)
                        .map(|module| (project, module))
                })
            })
            .ok_or("Choisissez un module dans la liste Module.")?;
        let game = project
            .game
            .as_ref()
            .ok_or("Configurez d’abord le jeu avec les cartes du module à relier.")?;
        let maps = &state
            .modules
            .iter()
            .find(|item| item.id == module.id)
            .ok_or("Les cartes du module sont indisponibles.")?
            .maps;
        let areas = &game
            .contents
            .iter()
            .find(|item| item.module_id == module.id)
            .ok_or("Le module n’est pas inclus dans le jeu.")?
            .areas;
        let mut sources: Vec<PassageSource> = maps
            .iter()
            .filter(|map| areas.contains(&map.area_id))
            .map(|map| PassageSource {
                area_id: map.area_id,
                name: map.name.clone(),
                quests: map
                    .quests
                    .iter()
                    .map(|quest| (quest.id, quest.name.clone()))
                    .collect(),
                doors: map
                    .doors
                    .iter()
                    .map(|door| (door.id, label(&door.name, door.position)))
                    .collect(),
            })
            .collect();
        for link in &module.passages {
            if sources.iter().all(|source| source.area_id != link.source) {
                let name = maps
                    .iter()
                    .find(|map| map.area_id == link.source)
                    .map_or_else(
                        || "Carte indisponible".to_owned(),
                        |map| format!("{} · hors configuration", map.name),
                    );
                sources.push(PassageSource {
                    area_id: link.source,
                    name,
                    doors: Vec::new(),
                    quests: Vec::new(),
                });
            }
        }
        if sources.is_empty() {
            return Err("Incluez au moins une carte de ce module dans la configuration du jeu.");
        }
        let targets = maps
            .iter()
            .filter(|map| areas.contains(&map.area_id))
            .filter_map(|map| Some((map.area_id, label(&map.name, map.player_start?))))
            .collect();
        Ok(Self {
            project_id: project.id,
            module_id: module.id,
            title: format!("{} · {}", project.name, module.name),
            entry: game.entry.area_id,
            sources,
            targets,
            passages: module.passages.clone(),
        })
    }

    pub fn doors(&self, source: &str) -> &[(EntityId, String)] {
        self.source(source)
            .map_or(&[], |item| item.doors.as_slice())
    }

    pub fn quests(&self, source: &str) -> &[(EntityId, String)] {
        self.source(source)
            .map_or(&[], |item| item.quests.as_slice())
    }

    pub fn quest_choices(&self, source: &str, door: &str) -> Vec<(EntityId, String)> {
        let mut choices = self.quests(source).to_vec();
        if let Some(quest) = self.link(source, door).and_then(|link| link.required_quest)
            && choices.iter().all(|(id, _)| *id != quest)
        {
            choices.push((quest, "Quête indisponible · passage enregistré".into()));
        }
        choices
    }

    pub fn door_choices(&self, source: &str) -> Vec<(EntityId, String)> {
        let mut choices = self.doors(source).to_vec();
        for link in &self.passages {
            if link.source.to_string() == source
                && choices.iter().all(|(door, _)| *door != link.door)
            {
                choices.push((link.door, "Porte indisponible · passage enregistré".into()));
            }
        }
        choices
    }

    pub fn targets_for<'a>(
        &'a self,
        source: &'a str,
    ) -> impl Iterator<Item = &'a (AreaId, String)> + 'a {
        self.targets
            .iter()
            .filter(move |item| item.0.to_string() != source)
    }

    pub fn selection(&self) -> (String, String, String) {
        let source = self.default_source();
        let link = self.passages.iter().find(|link| link.source == source);
        (
            source.to_string(),
            link.map_or_else(String::new, |link| link.door.to_string()),
            link.map_or_else(String::new, |link| link.destination.to_string()),
        )
    }

    pub fn first_link(&self, source: &str) -> Option<ModulePassage> {
        self.passages
            .iter()
            .copied()
            .find(|link| link.source.to_string() == source)
    }

    pub fn link(&self, source: &str, door: &str) -> Option<ModulePassage> {
        self.passages
            .iter()
            .copied()
            .find(|link| link.source.to_string() == source && link.door.to_string() == door)
    }

    /// Replace or remove only the passage bound to this exact source door.
    pub fn review(
        &self,
        source: &str,
        door: &str,
        target: Option<&str>,
    ) -> Result<WorkspaceAction, &'static str> {
        self.review_with_arrival(source, door, target, FieldEdit::Keep)
    }

    pub fn review_with_arrival(
        &self,
        source: &str,
        door: &str,
        target: Option<&str>,
        arrival: FieldEdit<PassageArrival>,
    ) -> Result<WorkspaceAction, &'static str> {
        self.review_with_requirements(source, door, target, arrival, FieldEdit::Keep)
    }

    pub fn review_with_requirements(
        &self,
        source: &str,
        door: &str,
        target: Option<&str>,
        arrival: FieldEdit<PassageArrival>,
        required_quest: FieldEdit<&str>,
    ) -> Result<WorkspaceAction, &'static str> {
        let source_map = self
            .source(source)
            .ok_or("Choisissez la carte de départ parmi les cartes incluses du module.")?;
        let mut passages = self.passages.clone();
        let Some(target) = target else {
            if !passages
                .iter()
                .any(|link| link.source == source_map.area_id && link.door.to_string() == door)
            {
                return Err("Aucun passage à retirer pour cette porte.");
            }
            passages
                .retain(|link| link.source != source_map.area_id || link.door.to_string() != door);
            return Ok(WorkspaceAction::ConfigurePassages {
                project_id: self.project_id,
                module_id: self.module_id,
                passages,
            });
        };
        let &(door, _) = source_map
            .doors
            .iter()
            .find(|(id, _)| id.to_string() == door)
            .ok_or("Choisissez une porte de la carte de départ.")?;
        let existing = self
            .passages
            .iter()
            .find(|link| link.source == source_map.area_id && link.door == door)
            .copied();
        let &(destination, _) = self
            .targets
            .iter()
            .find(|(id, _)| id.to_string() == target)
            .ok_or("Choisissez une autre carte du module avec une position de joueur.")?;
        if destination == source_map.area_id {
            return Err("La carte d’arrivée doit être différente de la carte de départ.");
        }
        let next = ModulePassage {
            source: source_map.area_id,
            door,
            destination,
            required_quest: match required_quest {
                FieldEdit::Keep => existing.and_then(|link| link.required_quest),
                FieldEdit::Replace(None) => None,
                FieldEdit::Replace(Some(quest)) => Some(
                    source_map
                        .quests
                        .iter()
                        .find(|(id, _)| id.to_string() == quest)
                        .ok_or("Choisissez une quête de la carte de départ.")?
                        .0,
                ),
            },
            arrival: match arrival {
                FieldEdit::Keep => existing
                    .filter(|link| link.destination == destination)
                    .and_then(|link| link.arrival),
                FieldEdit::Replace(value) => value,
            },
        };
        if existing == Some(next) {
            return Err("Aucun changement de passage à examiner.");
        }
        match passages
            .iter_mut()
            .find(|link| link.source == source_map.area_id && link.door == door)
        {
            Some(slot) => *slot = next,
            None => passages.push(next),
        }
        Ok(WorkspaceAction::ConfigurePassages {
            project_id: self.project_id,
            module_id: self.module_id,
            passages,
        })
    }

    fn source(&self, area: &str) -> Option<&PassageSource> {
        self.sources
            .iter()
            .find(|source| source.area_id.to_string() == area)
    }

    fn default_source(&self) -> AreaId {
        let included = |area: AreaId| self.sources.iter().any(|item| item.area_id == area);
        if included(self.entry) {
            return self.entry;
        }
        let first_link = self
            .passages
            .iter()
            .find(|link| included(link.source))
            .map(|link| link.source);
        let first_source = self.sources.first().map(|item| item.area_id);
        first_link.or(first_source).unwrap_or(self.entry)
    }
}
