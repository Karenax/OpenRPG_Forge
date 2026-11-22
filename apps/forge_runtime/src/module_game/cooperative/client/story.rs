use super::{
    CampaignQuest, Client, DialogueChoice, DialogueOffer, Intent, JournalPage, JournalStamp, Npc,
};
use bevy::prelude::*;
use forge_gameplay::{DialogueDefinition, DialogueNode, GameplayDocument, QuestStatus};
use std::time::Instant;

const PAGE_CHARS: usize = 340;

#[derive(Component)]
pub(super) struct StoryPanel;

enum Panel {
    Dialogue { offer: DialogueOffer, choice: usize },
    Journal { quest: usize },
}

pub(super) struct Story {
    dialogues: Vec<DialogueDefinition>,
    quests: Vec<String>,
    has_speakers: bool,
    range_squared: f32,
    pub(super) states: Option<Vec<QuestStatus>>,
    campaign: Option<JournalStamp>,
    pub(super) campaign_entry: Option<CampaignQuest>,
    pub(super) journal_request: Option<u32>,
    waiting: bool,
    panel: Option<Panel>,
    page: usize,
}

impl Story {
    pub(super) fn new(document: &GameplayDocument) -> Self {
        Self {
            dialogues: document.dialogues.clone(),
            quests: document
                .quests
                .iter()
                .map(|quest| quest.name.clone())
                .collect(),
            has_speakers: document.actors.iter().any(|actor| {
                actor.role != forge_gameplay::ActorRole::Player && actor.dialogue.is_some()
            }),
            range_squared: document.profile.interaction_range_m.powi(2),
            states: None,
            campaign: None,
            campaign_entry: None,
            journal_request: None,
            waiting: false,
            panel: None,
            page: 0,
        }
    }

    pub(super) fn blocks_movement(&self) -> bool {
        self.waiting || self.panel.is_some()
    }

    pub(super) fn quest_count(&self) -> usize {
        self.campaign
            .map_or_else(|| self.local_quest_count(), |stamp| stamp.total as usize)
    }

    pub(super) fn local_quest_count(&self) -> usize {
        self.quests.len()
    }

    pub(super) fn close(&mut self) {
        self.waiting = false;
        self.panel = None;
        self.page = 0;
        self.campaign_entry = None;
        self.journal_request = None;
    }

    pub(super) fn reset_connection(&mut self) {
        self.close();
        self.states = None;
        self.campaign = None;
    }

    fn request_quest(&mut self) {
        if self.campaign.is_some()
            && let Some(Panel::Journal { quest }) = self.panel
        {
            self.campaign_entry = None;
            self.journal_request = Some(u32::try_from(quest).expect("campaign quest index"));
        }
    }

    pub(super) fn receive_stamp(&mut self, stamp: JournalStamp) {
        if self.campaign == Some(stamp) {
            return;
        }
        self.campaign = Some(stamp);
        if let Some(Panel::Journal { quest }) = self.panel.as_mut() {
            if stamp.total == 0 {
                self.close();
            } else {
                *quest = (*quest).min(stamp.total as usize - 1);
                self.request_quest();
            }
        }
    }

    pub(super) fn receive_journal(&mut self, page: JournalPage) -> bool {
        if self.campaign == Some(page.stamp)
            && let Some(Panel::Journal { quest }) = self.panel
            && quest == page.index as usize
            && let Some(entry) = page.entry
        {
            self.campaign_entry = Some(entry);
            return true;
        }
        false
    }

    fn node(&self, npc: &Npc, offer: &DialogueOffer) -> Option<&DialogueNode> {
        let definition = self
            .dialogues
            .iter()
            .find(|item| Some(item.id) == npc.dialogue)?;
        definition.nodes.iter().find(|node| node.id == offer.node)
    }
}

impl Client {
    pub(super) fn story_input(&mut self, keys: &ButtonInput<KeyCode>) -> bool {
        if self.story.blocks_movement() {
            if keys.just_pressed(KeyCode::Escape) {
                self.story.close();
                return true;
            }
            let movement = if keys.just_pressed(KeyCode::ArrowDown) {
                Some(true)
            } else if keys.just_pressed(KeyCode::ArrowUp) {
                Some(false)
            } else {
                None
            };
            if let Some(forward) = movement {
                let quests = self.story.quest_count();
                let shift = |index: &mut usize, count: usize| {
                    *index = if forward {
                        (*index + 1).min(count.saturating_sub(1))
                    } else {
                        index.saturating_sub(1)
                    };
                };
                match &mut self.story.panel {
                    Some(Panel::Dialogue { offer, choice }) => shift(choice, offer.choices.len()),
                    Some(Panel::Journal { quest }) => {
                        let previous = *quest;
                        shift(quest, quests);
                        if *quest != previous {
                            self.story.request_quest();
                        }
                    }
                    None => (),
                }
                self.story.page = 0;
            }
            if keys.just_pressed(KeyCode::PageDown) {
                self.story.page = self.story.page.saturating_add(1);
            } else if keys.just_pressed(KeyCode::PageUp) {
                self.story.page = self.story.page.saturating_sub(1);
            }
            if keys.just_pressed(KeyCode::Enter)
                && let Some(Panel::Dialogue { choice, .. }) = &self.story.panel
            {
                self.choose_dialogue(*choice);
            }
            return true;
        }
        if keys.just_pressed(KeyCode::KeyT) && self.has_speakers() {
            self.open_dialogue();
            return true;
        }
        if keys.just_pressed(KeyCode::KeyJ) && self.story.quest_count() > 0 {
            self.open_journal(0);
            return true;
        }
        false
    }

    pub(super) fn has_speakers(&self) -> bool {
        self.story.has_speakers
    }

    pub(super) fn open_dialogue(&mut self) {
        if self.pending_action.is_some() || self.awaiting_action.is_some() {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        let target = self
            .npcs
            .iter()
            .filter(|npc| npc.dialogue.is_some())
            .filter_map(|npc| {
                if let Some(index) = npc.enemy_index
                    && self
                        .combat
                        .as_ref()
                        .and_then(|view| view.enemy_vitality.get(index))
                        == Some(&0)
                {
                    return None;
                }
                let distance = npc.position.distance_squared(position);
                (distance <= self.story.range_squared).then_some((npc.id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((speaker, _)) = target {
            self.story.waiting = true;
            self.pending_action = Some((Intent::Talk(speaker), Instant::now()));
        } else {
            self.status = "Aucun personnage à portée.".into();
        }
    }

    pub(super) fn open_journal(&mut self, index: usize) {
        let count = self.story.quest_count();
        if count > 0 {
            self.story.close();
            self.story.panel = Some(Panel::Journal {
                quest: index.min(count - 1),
            });
            self.story.request_quest();
            self.event("journal_open", None);
        }
    }

    pub(super) fn choose_dialogue(&mut self, index: usize) {
        if self.pending_action.is_some() || self.awaiting_action.is_some() {
            return;
        }
        let Some(Panel::Dialogue { offer, .. }) = &self.story.panel else {
            return;
        };
        let Some(choice) = offer.choices.get(index).copied() else {
            return;
        };
        self.pending_action = Some((
            Intent::ChooseDialogue(DialogueChoice {
                speaker: offer.speaker,
                node: offer.node,
                choice,
            }),
            Instant::now(),
        ));
        self.story.close();
        self.status = "Enregistrement du choix…".into();
    }

    pub(super) fn receive_dialogue(&mut self, sequence: u64, offer: Option<DialogueOffer>) {
        if self
            .awaiting_action
            .is_none_or(|(request, _)| request != sequence)
        {
            return;
        }
        self.awaiting_action = None;
        if !self.story.waiting {
            return;
        }
        self.story.close();
        let Some(offer) = offer else {
            self.status = "Dialogue indisponible. Rapprochez-vous du personnage.".into();
            self.event("dialogue_open", Some(false));
            return;
        };
        let valid = self
            .npcs
            .iter()
            .find(|npc| npc.id == offer.speaker)
            .and_then(|npc| self.story.node(npc, &offer))
            .is_some_and(|node| {
                offer
                    .choices
                    .iter()
                    .all(|offered| node.choices.iter().any(|choice| choice.id == *offered))
            });
        if valid {
            self.story.panel = Some(Panel::Dialogue { offer, choice: 0 });
            self.event("dialogue_open", Some(true));
        } else {
            self.status = "Dialogue incompatible avec cette zone.".into();
        }
    }
}

pub(super) fn render_story(
    mut client: ResMut<Client>,
    mut menu: Query<(&mut Text, &mut Visibility), With<StoryPanel>>,
) {
    let Ok((mut label, mut visibility)) = menu.single_mut() else {
        return;
    };
    if !client.story.blocks_movement() {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    let value = match &client.story.panel {
        Some(Panel::Dialogue { offer, choice }) => {
            let Some(npc) = client.npcs.iter().find(|npc| npc.id == offer.speaker) else {
                return;
            };
            let Some(node) = client.story.node(npc, offer) else {
                return;
            };
            let body = offer
                .choices
                .get(*choice)
                .and_then(|id| node.choices.iter().find(|item| item.id == *id))
                .map_or_else(
                    || format!("{}\n\nAucune réponse disponible.", node.text),
                    |item| {
                        format!(
                            "{}\n\nRéponse {}/{}\n{}",
                            node.text,
                            choice + 1,
                            offer.choices.len(),
                            item.text
                        )
                    },
                );
            let keys = if offer.choices.is_empty() {
                "Échap Fermer"
            } else {
                "↑ ↓ Réponse · Entrée Choisir · Échap Fermer"
            };
            panel_text(&npc.name, &body, keys, client.story.page)
        }
        Some(Panel::Journal { quest }) => {
            let body = if client.story.campaign.is_some() {
                client.story.campaign_entry.as_ref().map_or_else(
                    || "Chargement de la quête…".into(),
                    |entry| {
                        format!(
                            "{}\n{} · {}",
                            entry.name,
                            entry.area_name,
                            entry.status.label()
                        )
                    },
                )
            } else {
                let name = &client.story.quests[*quest];
                let state = client
                    .story
                    .states
                    .as_ref()
                    .and_then(|states| states.get(*quest))
                    .map_or("Chargement de la progression…", |status| status.label());
                format!("{name}\n{state}")
            };
            let title = format!("Journal · {}/{}", quest + 1, client.story.quest_count());
            let controls = if client.story.quest_count() > 1 {
                "↑ ↓ Quête · Échap Fermer"
            } else {
                "Échap Fermer"
            };
            panel_text(&title, &body, controls, client.story.page)
        }
        None => ("Ouverture du dialogue…\nÉchap Fermer".into(), 0),
    };
    if client.story.page != value.1 {
        client.story.page = value.1;
    }
    if label.0 != value.0 {
        label.0 = value.0;
    }
    if *visibility != Visibility::Visible {
        *visibility = Visibility::Visible;
    }
}

fn panel_text(title: &str, body: &str, controls: &str, page: usize) -> (String, usize) {
    let count = body.chars().count().div_ceil(PAGE_CHARS).max(1);
    let page = page.min(count - 1);
    let fragment: String = body
        .chars()
        .skip(page * PAGE_CHARS)
        .take(PAGE_CHARS)
        .collect();
    let mut value = format!("{title}\n\n{fragment}\n\n{controls}");
    if count > 1 {
        use std::fmt::Write as _;
        let _ = write!(value, " · Page préc./suiv. {}/{}", page + 1, count);
    }
    (value, page)
}
