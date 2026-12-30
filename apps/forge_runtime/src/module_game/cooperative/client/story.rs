use super::{
    CampaignQuest, Client, DialogueChoice, DialogueOffer, Intent, JournalPage, JournalStamp, Npc,
};
use bevy::prelude::*;
use forge_gameplay::{DialogueDefinition, DialogueNode, GameplayDocument, QuestStatus};
use std::{fmt::Write as _, time::Instant};

const PAGE_CHARS: usize = 340;

#[derive(Component)]
pub(super) struct StoryPanel;

#[derive(Component)]
pub(super) enum StoryLine {
    Title,
    Body,
    Controls,
}

pub(super) fn spawn_panel(commands: &mut Commands, font: FontSource) {
    commands
        .spawn((
            StoryPanel,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(24.0),
                left: percent(8.0),
                width: percent(84.0),
                max_width: px(720.0),
                padding: UiRect::all(px(20.0)),
                border: UiRect::all(px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(10.0),
                ..default()
            },
            BorderColor::all(Color::srgb(0.56, 0.46, 0.29)),
            BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.97)),
            Visibility::Hidden,
            GlobalZIndex(2),
        ))
        .with_children(|panel| {
            for (line, size, color) in [
                (StoryLine::Title, 24.0, Color::srgb(1.0, 0.85, 0.58)),
                (StoryLine::Body, 18.0, Color::srgb(0.97, 0.97, 0.95)),
                (StoryLine::Controls, 15.0, Color::srgb(0.76, 0.83, 0.88)),
            ] {
                panel.spawn((
                    line,
                    Text::new(""),
                    TextColor(color),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(size),
                        ..default()
                    },
                ));
            }
        });
}

enum Panel {
    Dialogue { offer: DialogueOffer, choice: usize },
    Journal { quest: usize },
}

pub(super) struct Story {
    dialogues: Vec<DialogueDefinition>,
    audio: Option<forge_gameplay::ZoneAudio>,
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
            audio: document.audio.clone(),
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

    pub(super) fn confirm_choice(&mut self) {
        if matches!(self.panel, Some(Panel::Dialogue { .. })) {
            self.close();
        }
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
            if matches!(self.story.panel, Some(Panel::Dialogue { .. }))
                && (self.pending_action.is_some() || self.awaiting_action.is_some())
            {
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
                && let Some(Panel::Dialogue { offer, choice }) = &self.story.panel
            {
                if offer.choices.is_empty() {
                    self.story.close();
                } else {
                    self.choose_dialogue(*choice);
                }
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
        if let Some(speaker) = self.nearest_speaker().map(|npc| npc.id) {
            self.story.waiting = true;
            self.pending_action = Some((Intent::Talk(speaker), Instant::now()));
        } else {
            self.status = "Aucun personnage à portée.".into();
        }
    }

    pub(super) fn nearest_speaker(&self) -> Option<&Npc> {
        let snapshot = self.snapshot.as_ref()?;
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        self.npcs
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
                (distance <= self.story.range_squared).then_some((npc, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(npc, _)| npc)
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

fn dialogue_body(
    text: &str,
    responses: &[&forge_gameplay::DialogueChoice],
    choice: usize,
) -> String {
    let mut body = text.to_owned();
    if responses.len() <= 4
        && responses.iter().all(|item| item.text.chars().count() <= 64)
        && body.chars().count()
            + responses
                .iter()
                .map(|item| item.text.chars().count() + 4)
                .sum::<usize>()
            + 2
            <= PAGE_CHARS
    {
        for (index, item) in responses.iter().enumerate() {
            let prefix = if index == choice { "\n› " } else { "\n  " };
            body.push_str(prefix);
            body.push_str(&item.text);
        }
    } else if let Some(item) = responses.get(choice) {
        let _ = write!(
            body,
            "\n\nRéponse {}/{}\n{}",
            choice + 1,
            responses.len(),
            item.text
        );
    }
    body
}

pub(super) fn render_story(
    mut client: ResMut<Client>,
    mut menu: Query<&mut Visibility, With<StoryPanel>>,
    preferences: Option<Res<forge_engine::player_controller::LocalPlayerPreferences>>,
    mut labels: Query<(&StoryLine, &mut Text, &mut TextFont)>,
) {
    let Ok(mut visibility) = menu.single_mut() else {
        return;
    };
    if !client.story.blocks_movement() {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    let Some((title, body, controls)) = story_content(&client, preferences.as_deref()) else {
        return;
    };
    let (body, controls, page) = panel_text(&body, controls, client.story.page);
    client.story.page = page;
    let scale = preferences.as_deref().map_or(1.0, |preferences| {
        f32::from(preferences.get().text_scale_percent) / 100.0
    });
    for (line, mut label, mut font) in &mut labels {
        let size = match line {
            StoryLine::Title => 24.0,
            StoryLine::Body => 18.0,
            StoryLine::Controls => 15.0,
        } * scale;
        if !matches!(font.font_size, FontSize::Px(current) if current.to_bits() == size.to_bits()) {
            font.font_size = FontSize::Px(size);
        }
        let value = match line {
            StoryLine::Title => &title,
            StoryLine::Body => &body,
            StoryLine::Controls => &controls,
        };
        if &label.0 != value {
            label.0.clone_from(value);
        }
    }
    if *visibility != Visibility::Visible {
        *visibility = Visibility::Visible;
    }
}

fn story_content(
    client: &Client,
    preferences: Option<&forge_engine::player_controller::LocalPlayerPreferences>,
) -> Option<(String, String, &'static str)> {
    Some(match &client.story.panel {
        Some(Panel::Dialogue { offer, choice }) => {
            let npc = client.npcs.iter().find(|npc| npc.id == offer.speaker)?;
            let node = client.story.node(npc, offer)?;
            let responses = offer
                .choices
                .iter()
                .filter_map(|id| node.choices.iter().find(|item| item.id == *id))
                .collect::<Vec<_>>();
            let language = preferences.map_or("fr", |preferences| {
                preferences.get().audio.language.as_str()
            });
            let text = client
                .story
                .audio
                .as_ref()
                .and_then(|audio| {
                    audio.binding(
                        forge_gameplay::SoundTarget::Dialogue { node: node.id },
                        language,
                    )
                })
                .and_then(|binding| binding.subtitle.as_deref())
                .unwrap_or(&node.text);
            let mut body = dialogue_body(text, &responses, *choice);
            if preferences.is_some_and(|prefs| {
                prefs.get().narrative.mode != forge_core::player_preferences::NarrativeMode::Local
            }) {
                body.push('\n');
                body.push_str(&forge_core::localization::text(
                    language,
                    "village.service.coop",
                    &[],
                    None,
                ));
            }
            let keys = if offer.choices.is_empty() {
                "Entrée ou Échap pour fermer"
            } else {
                "Haut/Bas Réponse · Entrée Choisir · Échap Fermer"
            };
            let title = if preferences.is_none_or(|preferences| preferences.get().show_speaker) {
                npc.name.clone()
            } else {
                "Dialogue".into()
            };
            (title, body, keys)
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
                "Haut/Bas Quête · Échap Fermer"
            } else {
                "Échap Fermer"
            };
            (title, body, controls)
        }
        None => (
            "Discussion".into(),
            "Ouverture du dialogue…".into(),
            "Échap Fermer",
        ),
    })
}

fn panel_text(body: &str, controls: &str, page: usize) -> (String, String, usize) {
    let count = body.chars().count().div_ceil(PAGE_CHARS).max(1);
    let page = page.min(count - 1);
    let fragment: String = body
        .chars()
        .skip(page * PAGE_CHARS)
        .take(PAGE_CHARS)
        .collect();
    let mut value = controls.to_owned();
    if count > 1 {
        use std::fmt::Write as _;
        let _ = write!(value, " · Page préc./suiv. {}/{}", page + 1, count);
    }
    (fragment, value, page)
}

impl Client {
    /// Audio reads only the confirmed local seat and an offer already visible
    /// in this client's dialogue panel. Reconnection starts a new baseline.
    pub(in crate::module_game) fn audio_listener(
        &self,
        area: forge_core::AreaId,
    ) -> Option<(u32, forge_core::Vec3, Option<forge_core::EntityId>)> {
        if self.identity.area != area || self.session_end.is_some() || self.link.is_none() {
            return None;
        }
        let seat = self.snapshot.as_ref()?.players.get(self.config.seat)?;
        if !seat.online {
            return None;
        }
        let [x, y, z] = seat.position;
        let node = match &self.story.panel {
            Some(Panel::Dialogue { offer, .. }) => self
                .npcs
                .iter()
                .find(|npc| npc.id == offer.speaker)
                .and_then(|npc| self.story.node(npc, offer))
                .map(|n| n.id),
            _ => None,
        };
        Some((self.joined, forge_core::Vec3::new(x, y, z), node))
    }

    pub(in crate::module_game) fn audio_object_state(
        &self,
        id: forge_core::EntityId,
    ) -> Option<bool> {
        if let Some(index) = self.doors.iter().position(|door| door.id == id) {
            self.door_revision?;
            return self.door_states.get(index).copied();
        }
        if self.objects.iter().any(|object| object.id == id) {
            return Some(self.snapshot.as_ref()?.taken.contains(&id));
        }
        None
    }
}
