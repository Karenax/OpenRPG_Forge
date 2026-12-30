//! Screen navigation is local to this player. Only live gameplay commands cross
//! the simulation boundary; changing a page or a tracked goal cannot grant items.
mod bookmarks;
mod factions;
mod shop;
mod trade;
use super::{GameView, NativeGameplayUi, distance_squared, party, target};
use bevy::prelude::*;
use forge_core::EntityId;
use forge_gameplay::{
    GameAction, GameInterface, GameSession, InterfaceStyle, ItemDefinition, QuestStatus,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::native_gameplay) enum Page {
    #[default]
    Explore,
    Bag,
    Character,
    Journal,
    Map,
    Techniques,
    Spellbook,
    Dialogue,
    Combat,
    Storage,
    Loot,
    Trade,
    Party,
    Factions,
    Orders,
    Relations,
    Camp,
    Rescue,
    Merchant,
    Craft,
    Alchemy,
    Pause,
    Saves,
}

impl Page {
    pub(super) const fn screen_id(self) -> u8 {
        match self {
            Self::Explore => 1,
            Self::Bag => 2,
            Self::Character => 3,
            Self::Techniques => 4,
            Self::Spellbook => 5,
            Self::Journal => 6,
            Self::Map => 7,
            Self::Dialogue => 8,
            Self::Merchant => 9,
            Self::Craft => 10,
            Self::Alchemy => 11,
            Self::Pause => 12,
            Self::Saves => 13,
            Self::Party => 24,
            Self::Orders => 25,
            Self::Relations => 26,
            Self::Combat => 27,
            Self::Loot => 28,
            Self::Storage => 29,
            Self::Trade => 30,
            Self::Camp => 32,
            Self::Rescue => 33,
            Self::Factions => 34,
        }
    }

    const DIRECT: [Self; 6] = [
        Self::Bag,
        Self::Character,
        Self::Journal,
        Self::Map,
        Self::Techniques,
        Self::Spellbook,
    ];
    const SECTIONS: [Self; 21] = [
        Self::Dialogue,
        Self::Combat,
        Self::Loot,
        Self::Storage,
        Self::Bag,
        Self::Character,
        Self::Journal,
        Self::Map,
        Self::Techniques,
        Self::Spellbook,
        Self::Party,
        Self::Orders,
        Self::Relations,
        Self::Trade,
        Self::Merchant,
        Self::Craft,
        Self::Alchemy,
        Self::Camp,
        Self::Rescue,
        Self::Factions,
        Self::Saves,
    ];
    pub(super) const fn title(self) -> &'static str {
        match self {
            Self::Explore => "Exploration",
            Self::Bag => "Inventaire et équipement",
            Self::Character => "Personnage",
            Self::Journal => "Journal",
            Self::Map => "Carte locale",
            Self::Techniques => "Techniques",
            Self::Spellbook => "Grimoire",
            Self::Dialogue => "Dialogue",
            Self::Combat => "Combat",
            Self::Storage => "Coffre",
            Self::Loot => "Fouille",
            Self::Trade => "Échanges",
            Self::Party => "Groupe",
            Self::Factions => "Factions",
            Self::Orders => "Ordres",
            Self::Relations => "Relations",
            Self::Camp => "Campement",
            Self::Rescue => "Secours",
            Self::Merchant => "Commerce",
            Self::Craft => "Artisanat",
            Self::Alchemy => "Alchimie",
            Self::Pause => "Pause",
            Self::Saves => "Sauvegardes",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_gameplay) enum Intent {
    Settings(bool),
    ConfirmSave,
    ClearSearch,
    FilterFactions,
    Letter(char),
    FollowFaction(EntityId),
    Shop(shop::Change),
    Lot(u32),
    Offer(trade::Choose),
    Locate(i16),
    Visit(Page),
    Turn(usize),
    Close,
    Speak(EntityId),
    Focus(EntityId),
    Track(EntityId),
    Bind(EntityId),
    Floor(i16),
    Inspect(EntityId),
    ClearTarget,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Sheet {
    pub screen: u8,
    pub page: Page,
    pub leaf: usize,
    pub design: forge_gameplay::ScreenDesign,
    pub contents: Vec<String>,
    pub tabs: Vec<Page>,
    pub hero: String,
    pub vitals: String,
    pub readings: [(u32, u32); 2],
    pub gear: Vec<(&'static str, Option<String>)>,
    pub capacity: Option<(u64, u32)>,
    pub text: String,
    pub choices: Vec<(String, Intent)>,
    pub actions: Vec<usize>,
    pub hud: String,
    pub grids: Vec<shop::Grid>,
    pub style: InterfaceStyle,
    pub inspect: Option<EntityId>,
    pub markers: Vec<(String, f32, f32)>,
}

// A deferred request belongs to one open save panel and one admitted scene.
// Never hold an encoded snapshot or bypass the fixed-step checkpoint barrier.
pub(super) struct PendingSave {
    pub source: forge_core::ContentHash,
    pub replacing: bool,
    pub started: u64,
    pub still_since: Option<u64>,
}

impl PendingSave {
    pub fn settled(&mut self, tick: u64, moving: bool) -> bool {
        if moving {
            self.still_since = None;
            return false;
        }
        // Avoid a single quiet sample at a bounce or a change of support.
        tick.saturating_sub(*self.still_since.get_or_insert(tick)) >= 12
    }
}

#[derive(Resource, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent screen flags toggled one at a time, not a state machine"
)]
pub(super) struct Navigation {
    pub page: Page,
    pub leaf: usize,
    pub enemy: Option<EntityId>,
    speaker: Option<EntityId>,
    selected: Option<EntityId>,
    tracked: Option<EntityId>,
    floor: Option<i16>,
    inspected: Option<EntityId>,
    discovered: BTreeSet<EntityId>,
    pinned: Vec<EntityId>,
    bookmarks: Option<bookmarks::LocalBookmarks>,
    notice: Option<String>,
    offer: trade::Draft,
    lot: u32,
    catalog: shop::Catalog,
    followed: BTreeSet<EntityId>,
    search: String,
    only_followed: bool,
    pub confirm_save: bool,
    pub pending_save: Option<PendingSave>,
    pub owns_pause: bool,
    pub reset_scroll: bool,
}

impl Navigation {
    pub(super) fn attach(
        &mut self,
        root: &std::path::Path,
        doc: &forge_gameplay::GameplayDocument,
    ) {
        match bookmarks::LocalBookmarks::open(root, doc) {
            Ok(bookmarks) => {
                (self.pinned, self.tracked, self.followed) = bookmarks.read();
                self.bookmarks = Some(bookmarks);
            }
            Err(error) => {
                tracing::warn!(%error,"Cannot read player bookmarks");
                self.notice = Some(
                    "Raccourcis illisibles. Les changements resteront temporaires.".to_owned(),
                );
            }
        }
    }

    pub(super) fn append_offer(&self, session: &GameSession, view: &mut GameView) {
        if matches!(self.page, Page::Storage | Page::Loot) && self.lot > 1 {
            super::workshop::expand_transfers(session, view, self.lot);
        }
        if self.page == Page::Merchant && self.lot > 1 {
            view.actions
                .retain(|(_, action)| !matches!(action, GameAction::BuyFromShop { .. }));
            super::workshop::append_lots(session, view, self.lot);
        }
        if self.page == Page::Trade
            && let Some(proposal) = self.offer.offer(session)
        {
            view.actions.push(proposal);
        }
    }

    fn visit(&mut self, page: Page) {
        self.catalog = shop::Catalog::default();
        self.confirm_save = false;
        self.pending_save = None;
        self.lot = 1;
        self.offer = trade::Draft::default();
        self.page = page;
        self.leaf = 0;
        self.reset_scroll = true;
        self.inspected = None;
        self.selected = None;
        self.speaker = None;
        self.floor = None;
    }

    pub fn apply(&mut self, intent: Intent, ui: &mut NativeGameplayUi) {
        match intent {
            Intent::Turn(index) => {
                self.leaf = index;
                self.reset_scroll = true;
            }
            Intent::Locate(floor) => {
                self.visit(Page::Map);
                self.floor = Some(floor);
            }
            Intent::Settings(_) => {}
            Intent::ConfirmSave => {
                self.visit(Page::Saves);
                self.confirm_save = true;
                ui.open = true;
            }
            Intent::ClearSearch => self.search.clear(),
            Intent::FilterFactions => self.only_followed = !self.only_followed,
            Intent::Letter(c) => self.search.push(c),
            Intent::FollowFaction(id) => {
                if !self.followed.remove(&id) {
                    self.followed.insert(id);
                }
            }
            Intent::Shop(change) => self.catalog.edit(change),
            Intent::Lot(n) => self.lot = n.clamp(1, 10_000),
            Intent::Offer(choice) => self.offer.edit(choice),
            Intent::Visit(page) => self.visit(page),
            Intent::Close => {
                self.visit(Page::Explore);
                ui.open = false;
            }
            Intent::Speak(id) => {
                self.visit(Page::Dialogue);
                self.speaker = Some(id);
            }
            Intent::Focus(id) => self.selected = Some(id),
            Intent::ClearTarget => self.selected = None,
            Intent::Inspect(id) => self.inspected = (self.inspected != Some(id)).then_some(id),
            Intent::Track(id) => self.tracked = (self.tracked != Some(id)).then_some(id),
            Intent::Floor(floor) => self.floor = Some(floor),
            Intent::Bind(id) => {
                if self.pinned.contains(&id) {
                    self.pinned.retain(|p| *p != id);
                } else if self.pinned.len() < 9 {
                    self.pinned.push(id);
                }
            }
        }
        if matches!(
            intent,
            Intent::Track(_) | Intent::Bind(_) | Intent::FollowFaction(_)
        ) && let Some(local) = &mut self.bookmarks
        {
            self.notice = match local.write(&self.pinned, self.tracked, &self.followed) {
                Ok(()) => None,
                Err(error) => {
                    tracing::warn!(%error,"Cannot save player bookmarks");
                    Some("Raccourcis et suivi modifiés pour cette session seulement.".to_owned())
                }
            };
        }
    }

    pub fn shortcut(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        ui: &mut NativeGameplayUi,
        session: &GameSession,
    ) -> bool {
        if ui.open
            && matches!(self.page, Page::Journal | Page::Spellbook)
            && let Some(sheet) = ui.last_view.as_ref().and_then(|v| v.sheet.as_ref())
            && sheet.page == self.page
            && sheet.contents.len() > 1
        {
            let at = sheet.leaf;
            if keys.just_pressed(KeyCode::PageUp) && at > 0 {
                self.apply(Intent::Turn(at - 1), ui);
                return true;
            }
            if keys.just_pressed(KeyCode::PageDown) && at + 1 < sheet.contents.len() {
                self.apply(Intent::Turn(at + 1), ui);
                return true;
            }
        }
        if ui.open && keys.just_pressed(KeyCode::Escape) {
            self.apply(Intent::Close, ui);
            return true;
        }
        let doc = session.document();
        let defaults = GameInterface::default();
        let profile = doc.game_interface().unwrap_or(&defaults);
        let mut requested = keys
            .any_just_pressed([KeyCode::KeyP, KeyCode::Escape])
            .then_some(Page::Pause);
        for (page, key) in Page::DIRECT.into_iter().zip(profile.shortcuts) {
            if keys.just_pressed(physical(key)) {
                requested = Some(page);
                break;
            }
        }
        let Some(page) = requested else {
            return false;
        };
        let empty = match page {
            Page::Techniques | Page::Spellbook => {
                !known(session).any(|id| ability_page(session, id) == page)
            }
            Page::Map => doc.places.is_empty(),
            Page::Journal => doc.quests.is_empty(),
            _ => false,
        };
        if empty {
            return false;
        }
        ui.open = !ui.open || self.page != page;
        self.visit(if ui.open { page } else { Page::Explore });
        true
    }

    pub fn toggle(&mut self) {
        self.visit(Page::Explore);
    }

    pub fn pin_shortcut(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        ui: &mut NativeGameplayUi,
        session: &GameSession,
    ) -> bool {
        let digits = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        let Some(id) = digits
            .iter()
            .position(|key| keys.just_pressed(*key))
            .and_then(|i| self.pinned.get(i))
            .copied()
        else {
            return false;
        };
        if !known(session).any(|key| key == id) {
            return false;
        }
        self.visit(ability_page(session, id));
        self.inspected = Some(id);
        ui.open = true;
        true
    }

    pub fn dialogue(&mut self, view: &mut GameView, ui: &mut NativeGameplayUi) {
        if !ui.open || self.page != Page::Dialogue {
            return;
        }
        if let Some(id) = self.speaker {
            view.dialogues.retain(|(speaker, _)| *speaker == id);
        }
        if view.dialogues.is_empty() && !view.suspended && ui.recovery.is_none() {
            self.apply(Intent::Close, ui);
        }
    }
}

fn physical(key: char) -> KeyCode {
    match key {
        'I' => KeyCode::KeyI,
        'C' => KeyCode::KeyC,
        'J' => KeyCode::KeyJ,
        'M' => KeyCode::KeyM,
        'K' => KeyCode::KeyK,
        'L' => KeyCode::KeyL,
        'B' => KeyCode::KeyB,
        'N' => KeyCode::KeyN,
        _ => KeyCode::KeyU,
    }
}

fn known(session: &GameSession) -> impl Iterator<Item = EntityId> + '_ {
    let doc = session.document();
    doc.ability_ids_for(doc.player).iter().copied()
}

fn ability_page(session: &GameSession, id: EntityId) -> Page {
    if session
        .document()
        .game_interface()
        .is_some_and(|p| p.spells.contains(&id))
    {
        Page::Spellbook
    } else {
        Page::Techniques
    }
}

fn category(session: &GameSession, action: &GameAction) -> Page {
    if let Some(page) = super::workshop::category(session, action) {
        return page;
    }
    match action {
        GameAction::BeginLongRest { .. }
        | GameAction::FinishLongRest
        | GameAction::InterruptLongRest => Page::Camp,
        GameAction::RecruitCompanion { .. } | GameAction::DismissCompanion { .. } => Page::Party,
        GameAction::SetTacticalOrder { .. } => Page::Orders,
        GameAction::ChooseDialogue { .. } => Page::Dialogue,
        GameAction::Attack { .. } => Page::Combat,
        GameAction::SetEquipment { .. } => Page::Bag,
        GameAction::PrepareSpell { .. } => Page::Spellbook,
        GameAction::UseAbility { ability, .. } => ability_page(session, *ability),
        GameAction::TransferItem { object, .. } | GameAction::SetContainerLocked { object, .. } => {
            if session.document().corpse_source(*object).is_some() {
                Page::Loot
            } else {
                Page::Storage
            }
        }
        GameAction::ProposeTrade { .. }
        | GameAction::AcceptTrade { .. }
        | GameAction::CancelTrade { .. } => Page::Trade,
        GameAction::CancelEffect { .. } => Page::Character,
        GameAction::Stabilize { .. } | GameAction::Raise { .. } | GameAction::RecoverDefeated => {
            Page::Rescue
        }
        _ => Page::Explore,
    }
}

fn item_name(session: &GameSession, id: EntityId) -> &str {
    session
        .document()
        .item(id)
        .map_or("Objet", |item| item.name.as_str())
}

fn bag(session: &GameSession, nav: &Navigation, sheet: &mut Sheet) {
    let doc = session.document();
    let actor = &session.state().actors[&doc.player];
    let carried = actor.inventory.values().map(|n| u64::from(*n)).sum::<u64>();
    sheet.gear = forge_gameplay::EquipmentSlot::ALL
        .into_iter()
        .map(|slot| {
            (
                slot.label(),
                actor
                    .equipped
                    .get(&slot)
                    .and_then(|id| doc.item(*id))
                    .map(|item| item.name.clone()),
            )
        })
        .collect();
    sheet.capacity = doc
        .actor(doc.player)
        .map(|p| (carried, p.inventory_capacity));
    if actor.inventory.is_empty() {
        sheet.text.push_str("Votre sac est vide.\n");
    }
    for (id, count) in &actor.inventory {
        let Some(item) = doc.item(*id) else {
            continue;
        };
        let equipped = actor.equipped.values().any(|e| e == id);
        let marker = if equipped { "   ·   équipé" } else { "" };
        sheet.choices.push((
            format!("{}   × {count}{marker}", item.name),
            Intent::Inspect(*id),
        ));
        if nav.inspected == Some(*id) {
            sheet.inspect = Some(*id);
            let _ = writeln!(
                sheet.text,
                "{}   ·   {count} / {} par pile",
                item.name, item.max_stack
            );
            if let Some(gear) = item.equipment() {
                let old = actor
                    .equipped
                    .get(&gear.slot)
                    .and_then(|key| doc.item(*key))
                    .and_then(ItemDefinition::equipment)
                    .map_or(0, |g| g.attack_protection_bonus);
                let delta = if equipped {
                    -i64::from(old)
                } else {
                    i64::from(gear.attack_protection_bonus) - i64::from(old)
                };
                let _ = writeln!(
                    sheet.text,
                    "{}   ·   Protection {delta:+} après changement",
                    gear.slot.label()
                );
                if !equipped
                    && gear
                        .required_ability
                        .is_some_and(|a| !known(session).any(|key| key == a))
                {
                    sheet.text.push_str("Capacité requise non acquise.\n");
                }
            }
        }
    }
    for (slot, item) in &actor.equipped {
        let _ = writeln!(
            sheet.text,
            "{}   ·   {}",
            slot.label(),
            item_name(session, *item)
        );
    }
}

fn character(session: &GameSession, sheet: &mut Sheet) {
    let doc = session.document();
    let actor = &session.state().actors[&doc.player];
    let Some(player) = doc.actor(doc.player) else {
        return;
    };
    let config = doc.game_interface();
    let groups = config.map_or([true; 5], |c| c.sheet_groups);
    let measure = |value: u32, maximum: u32| {
        if config.is_some_and(|c| c.vital_percent) && maximum > 0 {
            format!("{} %", u64::from(value) * 100 / u64::from(maximum))
        } else {
            format!("{value} / {maximum}")
        }
    };
    let name = session
        .state()
        .characters
        .get(&doc.player)
        .map_or(player.name.as_str(), |p| p.draft.name.as_str());
    let _ = writeln!(
        sheet.text,
        "{name}\nVitalité   {}     Endurance   {}",
        measure(actor.vitality, player.max_vitality),
        measure(actor.stamina, doc.profile.max_stamina)
    );
    if groups[0] {
        origin(session, sheet);
    }
    let toxicity = session.alchemy_toxicity(doc.player);
    if toxicity > 0 {
        let _ = writeln!(sheet.text, "Toxicité temporaire   {toxicity}");
    }
    if let Some((elapsed, total)) = session.long_rest_progress(doc.player) {
        let _ = writeln!(sheet.text, "Repos en cours   {elapsed} / {total} minutes");
    }
    let _ = writeln!(
        sheet.text,
        "Protection   {}   ·   base {}",
        session
            .effective_attack_protection(doc.player)
            .unwrap_or_default(),
        player.protection
    );
    for id in actor.equipped.values().filter(|_| groups[1]) {
        if let Some(item) = doc.item(*id)
            && let Some(gear) = item.equipment()
        {
            let _ = writeln!(
                sheet.text,
                "{}   +{}",
                item.name, gear.attack_protection_bonus
            );
        }
    }
    training(session, sheet, groups[2], groups[3]);
    effects_and_rank(session, sheet, groups[4]);
}

fn origin(session: &GameSession, sheet: &mut Sheet) {
    let doc = session.document();
    if let Some(person) = session.state().characters.get(&doc.player) {
        let _ = writeln!(sheet.text, "Origine · {}", person.draft.origin);
        for (attribute, value) in &person.progress.attributes {
            let base = person
                .draft
                .attributes
                .get(attribute)
                .copied()
                .unwrap_or_default();
            let _ = writeln!(sheet.text, "{attribute}  {value}   ·   départ {base}");
        }
        let _ = writeln!(
            sheet.text,
            "Points de talent {} · Caractéristiques {}",
            person.progress.talent_points, person.progress.attribute_points
        );
    }
}

fn training(session: &GameSession, sheet: &mut Sheet, skills: bool, talents: bool) {
    let doc = session.document();
    if let Some(person) = session.state().characters.get(&doc.player)
        && let Some(profile) = doc
            .creator
            .as_ref()
            .and_then(|c| c.character_creation.as_ref())
    {
        for (key, value) in person.progress.skills.iter().filter(|_| skills) {
            if *value > 0
                && let Some(rule) = profile.skills.get(key)
            {
                let _ = writeln!(sheet.text, "{}   {value}", rule.name);
            }
        }
        for (key, rank) in person.progress.talents.iter().filter(|_| talents) {
            if let Some(talent) = profile.talents.get(key) {
                let _ = writeln!(sheet.text, "{}   ·   rang {rank}", talent.name);
            }
        }
    }
}

fn effects_and_rank(session: &GameSession, sheet: &mut Sheet, shown: bool) {
    let doc = session.document();
    if let Some((rules, state)) = doc
        .simulation
        .as_ref()
        .zip(session.state().simulation.as_ref())
    {
        for active in state
            .effects
            .values()
            .filter(|e| shown && e.target == doc.player && e.expires_at_ns > state.elapsed_ns)
        {
            if let Some(effect) = rules.effect(active.effect) {
                let _ = writeln!(
                    sheet.text,
                    "{}   +{}   ·   {} s",
                    effect.name,
                    effect.attack_protection_bonus,
                    (active.expires_at_ns - state.elapsed_ns).div_ceil(1_000_000_000)
                );
            }
        }
        if rules.progression.is_some() {
            let _ = writeln!(
                sheet.text,
                "Rang {}   ·   {} XP",
                session.actor_rank(doc.player).unwrap_or(1),
                session.actor_experience(doc.player).unwrap_or_default()
            );
        }
    }
}

fn paginate(nav: &Navigation, sheet: &mut Sheet) {
    sheet.leaf = nav.leaf.min(sheet.contents.len().saturating_sub(1));
    if sheet.leaf > 0 {
        sheet
            .choices
            .push(("Page précédente".into(), Intent::Turn(sheet.leaf - 1)));
    }
    if sheet.leaf + 1 < sheet.contents.len() {
        sheet
            .choices
            .push(("Page suivante".into(), Intent::Turn(sheet.leaf + 1)));
    }
}

fn journal(session: &GameSession, nav: &Navigation, sheet: &mut Sheet) {
    let doc = session.document();
    let mut entries = session.quest_journal();
    entries.retain(|entry| entry.status != QuestStatus::Available);
    if entries.is_empty() {
        sheet.text.push_str("Aucune quête commencée.");
    }
    sheet.contents = entries.iter().map(|e| e.name.clone()).collect();
    paginate(nav, sheet);
    for entry in entries.into_iter().skip(sheet.leaf).take(1) {
        let _ = writeln!(sheet.text, "{}   ·   {}", entry.name, entry.status.label());
        if !entry.text.is_empty() && entry.text != entry.name {
            let _ = writeln!(sheet.text, "{}", entry.text);
        }
        if let Some(solution) = entry.solution.and_then(|id| {
            doc.quest_flow(entry.quest)
                .and_then(|flow| flow.solutions.iter().find(|solution| solution.id == id))
        }) {
            let _ = writeln!(sheet.text, "Issue   ·   {}", solution.name);
        }
        if entry.status == QuestStatus::Active {
            if doc.quest_flow(entry.quest).is_none()
                && let Some(quest) = doc.quests.iter().find(|q| q.id == entry.quest)
            {
                let current = session.state().actors[&doc.player]
                    .inventory
                    .get(&quest.required_item)
                    .copied()
                    .unwrap_or_default();
                let _ = writeln!(
                    sheet.text,
                    "{}   {current} / {}",
                    item_name(session, quest.required_item),
                    quest.required_quantity
                );
            }
            if nav.tracked == Some(entry.quest)
                && let Some(place) = doc
                    .game_interface()
                    .and_then(|i| i.objectives.get(&entry.quest))
                && nav.discovered.contains(place)
                && let Some(location) = doc.places.iter().find(|p| p.id == *place)
            {
                let floor = doc
                    .game_interface()
                    .and_then(|i| i.floors.get(place))
                    .copied()
                    .unwrap_or_default();
                sheet.choices.push((
                    format!("Voir sur la carte · {}", location.name),
                    Intent::Locate(floor),
                ));
            }
            let verb = if nav.tracked == Some(entry.quest) {
                "Ne plus suivre"
            } else {
                "Suivre"
            };
            sheet.choices.push((
                format!("{verb} · {}", entry.name),
                Intent::Track(entry.quest),
            ));
        } else if entry.status == QuestStatus::Completed
            && let Some(quest) = doc.quests.iter().find(|q| q.id == entry.quest)
            && let Some(item) = quest.reward_item
        {
            let _ = writeln!(
                sheet.text,
                "Récompense reçue   ·   {} × {}",
                item_name(session, item),
                quest.reward_quantity
            );
        }
    }
}

fn abilities(session: &GameSession, nav: &Navigation, sheet: &mut Sheet) {
    let doc = session.document();
    let actor = &session.state().actors[&doc.player];
    let Some(rules) = &doc.simulation else {
        return;
    };
    let prepared = session.prepared_spells(doc.player);
    if sheet.page == Page::Spellbook
        && let Some(profile) = doc.game_interface().filter(|p| p.preparation_slots > 0)
    {
        let _ = writeln!(
            sheet.text,
            "Sorts préparés   {} / {}",
            prepared.len(),
            profile.preparation_slots
        );
    }
    let ids: Vec<_> = known(session)
        .filter(|id| ability_page(session, *id) == sheet.page && rules.ability(*id).is_some())
        .collect();
    if sheet.page == Page::Spellbook {
        sheet.contents = ids
            .iter()
            .filter_map(|id| rules.ability(*id).map(|a| a.name.clone()))
            .collect();
        paginate(nav, sheet);
    }
    for (index, id) in ids.into_iter().enumerate() {
        if sheet.page == Page::Spellbook && index != sheet.leaf {
            continue;
        }
        let Some(skill) = rules.ability(id) else {
            continue;
        };

        let _ = writeln!(
            sheet.text,
            "{}   ·   {} endurance   ·   {:.1} m",
            skill.name, skill.stamina_cost, skill.range_m
        );
        if let Some(school) = doc.game_interface().and_then(|i| i.schools.get(&id)) {
            let _ = writeln!(sheet.text, "École · {school}");
        }
        if session.requires_preparation(doc.player, id) {
            sheet.text.push_str(if prepared.contains(&id) {
                "Préparé\n"
            } else {
                "À préparer\n"
            });
        }
        let mut missing = false;
        for cost in &skill.item_costs {
            let have = actor.inventory.get(&cost.item).copied().unwrap_or_default();
            missing |= have < cost.quantity;
            let _ = writeln!(
                sheet.text,
                "{}   {have} / {}",
                item_name(session, cost.item),
                cost.quantity
            );
        }
        let reason = if !session.condition(doc.player, &skill.condition) {
            Some("Condition non remplie")
        } else if missing {
            Some("Composants insuffisants")
        } else if actor.stamina < skill.stamina_cost {
            Some("Endurance insuffisante")
        } else {
            None
        };
        if let Some(text) = reason {
            let _ = writeln!(sheet.text, "{text}");
        }
        if let Some(index) = nav.pinned.iter().position(|p| *p == id) {
            sheet.choices.push((
                format!("Retirer du raccourci {} · {}", index + 1, skill.name),
                Intent::Bind(id),
            ));
        } else if nav.pinned.len() < 9 {
            sheet.choices.push((
                format!("Raccourci {} · {}", nav.pinned.len() + 1, skill.name),
                Intent::Bind(id),
            ));
        }
    }
    if nav.inspected.is_some() {
        sheet.choices.push((
            "Toutes les capacités".into(),
            Intent::Inspect(nav.inspected.unwrap_or(doc.player)),
        ));
    }
}

fn cartography(session: &GameSession, nav: &Navigation, sheet: &mut Sheet, config: &GameInterface) {
    let doc = session.document();
    let player = session.state().actors[&doc.player].position;
    let mut floors = BTreeSet::new();
    let mut nearest = None;
    let mut dist = f32::INFINITY;
    for place in doc
        .places
        .iter()
        .filter(|place| nav.discovered.contains(&place.id))
    {
        let floor = config.floors.get(&place.id).copied().unwrap_or_default();
        floors.insert(floor);
        let d = distance_squared(player, place.position);
        if d < dist {
            nearest = Some(floor);
            dist = d;
        }
    }
    let Some(floor) = nav.floor.filter(|f| floors.contains(f)).or(nearest) else {
        sheet.text.push_str("Aucun lieu découvert dans cette zone.");
        return;
    };
    let _ = writeln!(sheet.text, "Étage {floor}    ·    Nord en haut");
    for other in floors.into_iter().filter(|v| *v != floor) {
        sheet
            .choices
            .push((format!("Voir l’étage {other}"), Intent::Floor(other)));
    }
    let mut marks = Vec::new();
    if nearest == Some(floor) {
        marks.push(("Vous".to_owned(), player.x, player.z));
    }
    for place in doc.places.iter().filter(|place| {
        nav.discovered.contains(&place.id)
            && config.floors.get(&place.id).copied().unwrap_or_default() == floor
    }) {
        let tracked = nav.tracked.and_then(|id| config.objectives.get(&id)) == Some(&place.id);
        let label = if tracked {
            format!("◆ {}", place.name)
        } else {
            place.name.clone()
        };
        marks.push((label, place.position.x, place.position.z));
        for destination in &place.links {
            if nav.discovered.contains(destination)
                && let Some(other) = doc.places.iter().find(|p| p.id == *destination)
            {
                let level = config.floors.get(destination).copied().unwrap_or_default();
                let _ = writeln!(
                    sheet.text,
                    "{} → {}   ·   étage {level}",
                    place.name, other.name
                );
            }
        }
        let _ = writeln!(
            sheet.text,
            "{}    ·    {:.0} m",
            place.name,
            distance_squared(player, place.position).sqrt()
        );
    }
    let min_x = marks.iter().map(|m| m.1).fold(f32::INFINITY, f32::min);
    let min_z = marks.iter().map(|m| m.2).fold(f32::INFINITY, f32::min);
    let max_x = marks.iter().map(|m| m.1).fold(f32::NEG_INFINITY, f32::max);
    let max_z = marks.iter().map(|m| m.2).fold(f32::NEG_INFINITY, f32::max);
    let width = (max_x - min_x).max(max_z - min_z).max(1.0);
    for (name, x, z) in marks {
        sheet.markers.push((
            name,
            50. + 76. * (x - max_x.midpoint(min_x)) / width,
            50. + 76. * (z - max_z.midpoint(min_z)) / width,
        ));
    }
}

fn action_usable(session: &GameSession, action: &GameAction) -> bool {
    let GameAction::UseAbility { ability, .. } = action else {
        return true;
    };
    let doc = session.document();
    let actor = &session.state().actors[&doc.player];
    if session.requires_preparation(doc.player, *ability)
        && !session.prepared_spells(doc.player).contains(ability)
    {
        return false;
    }
    doc.simulation
        .as_ref()
        .and_then(|s| s.ability(*ability))
        .is_some_and(|skill| {
            actor.stamina >= skill.stamina_cost
                && skill.item_costs.iter().all(|c| {
                    actor.inventory.get(&c.item).copied().unwrap_or_default() >= c.quantity
                })
        })
}

fn target_list(session: &GameSession, sheet: &mut Sheet, view: &GameView, nav: &mut Navigation) {
    let mut ids = Vec::new();
    for index in &sheet.actions {
        if let Some(id) = target(&view.actions[*index].1)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    let doc = session.document();
    let player = session.state().actors[&doc.player].position;
    if !ids.is_empty() && matches!(sheet.page, Page::Storage | Page::Loot) {
        let n = nav.lot.max(1);
        let _ = writeln!(sheet.text, "Quantité souhaitée   ·   {n}");
        for step in BTreeSet::from([1, n.saturating_sub(1).max(1), n + 1, n + 10, n + 100]) {
            if step != n && step <= 10_000 {
                sheet
                    .choices
                    .push((format!("Choisir {step}"), Intent::Lot(step)));
            }
        }
    }
    if nav.selected.is_some_and(|id| !ids.contains(&id)) {
        nav.selected = None;
        sheet.text.push_str("La cible n’est plus disponible.\n");
    }
    if let Some(id) = nav.selected {
        sheet
            .actions
            .retain(|i| target(&view.actions[*i].1) == Some(id));
        if let Ok(container) = session.container_content_view(doc.player, id) {
            let _ = writeln!(
                sheet.text,
                "{}   ·   Sac {} / {}",
                container.name, container.carried_units, container.capacity_units
            );
            for pile in container.items {
                let _ = writeln!(
                    sheet.text,
                    "{} × {}   ·   {} à prendre",
                    pile.name, pile.quantity, pile.transferable
                );
            }
        }
        sheet
            .choices
            .push(("Toutes les cibles".into(), Intent::ClearTarget));
    } else if ids.len() > 1 {
        sheet.actions.clear();
    }
    for (n, id) in ids.into_iter().enumerate() {
        if let Some((actor, current)) = doc.actor(id).zip(session.state().actors.get(&id)) {
            let distance = distance_squared(player, current.position).sqrt();
            sheet.choices.push((
                format!(
                    "{} · {}   {:.1} m   ·   Vitalité {}",
                    n + 1,
                    actor.name,
                    distance,
                    current.vitality
                ),
                Intent::Focus(id),
            ));
        } else if let Some(object) = doc.object(id) {
            sheet
                .choices
                .push((format!("{} · {}", n + 1, object.name), Intent::Focus(id)));
        }
    }
}

fn priority(session: &GameSession, action: &GameAction) -> (u8, u32) {
    let doc = session.document();
    let state = session.state();
    let position = target(action).and_then(|id| {
        state
            .actors
            .get(&id)
            .map(|a| a.position)
            .or_else(|| state.objects.get(&id).map(|o| o.position))
    });
    let distance = position.map_or(u32::MAX, |p| {
        distance_squared(state.actors[&doc.player].position, p).to_bits()
    });
    let rank = match action {
        GameAction::InterruptDoorGesture | GameAction::InterruptCinematic => 0,
        GameAction::Pickup { .. } | GameAction::SetDoor { .. } => 1,
        GameAction::ChooseDialogue { .. }
        | GameAction::TransferItem { .. }
        | GameAction::SetContainerLocked { .. } => 2,
        GameAction::Attack { .. } => 3,
        _ => 4,
    };
    (rank, distance)
}

impl Navigation {
    pub fn project(
        &mut self,
        session: &GameSession,
        view: &GameView,
        open: bool,
        resume: Option<&str>,
        preferences: bool,
    ) -> Sheet {
        let doc = session.document();
        let fallback = GameInterface::default();
        let config = doc.game_interface().unwrap_or(&fallback);
        let screen = if self.page == Page::Trade
            && view
                .actions
                .iter()
                .any(|(_, a)| matches!(a, GameAction::AcceptTrade { .. }))
        {
            31
        } else {
            self.page.screen_id()
        };
        let mut sheet = Sheet {
            screen,
            design: config.screen(screen).cloned().unwrap_or_default(),
            page: self.page,
            style: config.style,
            ..default()
        };
        self.refresh_discovered(session, config);
        self.hud(&mut sheet, session, view, config, preferences);
        if !open {
            return sheet;
        }
        let pages = self.pages(session, view, &mut sheet);
        header(&mut sheet, session, &pages);
        if let Some(label) = pages.get(&self.page) {
            sheet.text.push_str(label);
        }
        match self.page {
            Page::Explore => {
                sheet
                    .actions
                    .sort_by_key(|i| priority(session, &view.actions[*i].1));
                for (id, _) in &view.dialogues {
                    if let Some(actor) = doc.actor(*id) {
                        sheet
                            .choices
                            .push((format!("Parler à {}", actor.name), Intent::Speak(*id)));
                    }
                }
                for page in Page::SECTIONS {
                    if !pages.contains_key(&page) || page == Page::Dialogue {
                        continue;
                    }
                    let label = Page::DIRECT.iter().position(|p| *p == page).map_or_else(
                        || page.title().to_owned(),
                        |i| format!("{}    ·    {}", config.shortcuts[i], page.title()),
                    );
                    sheet.choices.push((label, Intent::Visit(page)));
                }
                sheet
                    .choices
                    .push(("P    ·    Pause".into(), Intent::Visit(Page::Pause)));
            }
            Page::Factions => factions::project(session, self, &mut sheet),
            Page::Craft | Page::Alchemy => sheet
                .text
                .push_str(&super::workshop::describe(session, self.page)),
            Page::Merchant => shop::project(session, self, &mut sheet, view),
            Page::Trade => self.offer.project(session, &mut sheet),
            Page::Bag => bag(session, self, &mut sheet),
            Page::Character => character(session, &mut sheet),
            Page::Map => cartography(session, self, &mut sheet, config),
            Page::Journal => journal(session, self, &mut sheet),
            Page::Techniques | Page::Spellbook => abilities(session, self, &mut sheet),
            Page::Dialogue => {
                for (_, line) in &view.dialogues {
                    let _ = writeln!(sheet.text, "{line}");
                }
            }
            Page::Combat | Page::Storage | Page::Loot => {
                target_list(session, &mut sheet, view, self);
            }
            Page::Saves | Page::Pause => saves(&mut sheet, self, resume, preferences),
            _ => {}
        }
        if self.page != Page::Explore && self.page != Page::Dialogue {
            sheet.choices.push((
                "Retour aux actions".to_owned(),
                Intent::Visit(Page::Explore),
            ));
        }
        if let Some(notice) = &self.notice {
            let _ = write!(sheet.text, "\n{notice}");
        }
        sheet.choices.push(("Revenir au jeu".into(), Intent::Close));
        sheet
    }

    fn refresh_discovered(&mut self, session: &GameSession, config: &GameInterface) {
        let doc = session.document();
        if doc.game_interface().is_some() {
            if self.discovered != session.state().explored_places {
                self.discovered.clone_from(&session.state().explored_places);
            }
        } else if let Some(actor) = session.state().actors.get(&doc.player)
            && actor.active
            && actor.vitality > 0
        {
            self.discovered
                .extend(config.nearby_places(doc, actor.position));
        }
    }

    fn hud(
        &mut self,
        sheet: &mut Sheet,
        session: &GameSession,
        view: &GameView,
        config: &GameInterface,
        preferences: bool,
    ) {
        let doc = session.document();
        let actor = &session.state().actors[&doc.player];
        if config.show_vitals {
            sheet
                .hud
                .push_str(view.summary.lines().next().unwrap_or_default());
        }
        if let Some(id) = self.tracked {
            let entry = session
                .quest_journal()
                .into_iter()
                .find(|e| e.quest == id && e.status == QuestStatus::Active);
            if let Some(entry) = entry {
                if config.show_tracker && self.enemy.is_none() {
                    let _ = write!(sheet.hud, "\n◆  {}", entry.text);
                }
            } else {
                self.tracked = None;
            }
        }
        if let Some((_, label)) = &view.crossing {
            let _ = write!(sheet.hud, "\nG   ·   {label}");
        } else if let Some((label, action)) = view
            .actions
            .iter()
            .filter(|(_, a)| priority(session, a).0 < 4)
            .min_by_key(|(_, a)| priority(session, a))
        {
            let prompt = match action {
                GameAction::ChooseDialogue { speaker, .. } => {
                    doc.actor(*speaker).map(|a| format!("Parler à {}", a.name))
                }
                GameAction::TransferItem { object, .. } => {
                    doc.object(*object).map(|o| format!("Ouvrir {}", o.name))
                }
                _ => None,
            };
            let _ = write!(
                sheet.hud,
                "\nG   ·   {}",
                prompt.as_deref().unwrap_or(label)
            );
        }
        // Preserve scripted notices, subtitles, time, defeat and traversal messages.
        if let Some(extra) = view
            .summary
            .get(view.status_start..)
            .filter(|_| view.status_start > 0)
        {
            sheet.hud.push_str(extra);
            if self.page == Page::Explore && !extra.is_empty() {
                let _ = writeln!(sheet.text, "{}", extra.trim());
            }
        }
        if !actor.active || actor.vitality == 0 {
            sheet
                .hud
                .push_str("\nÀ terre · G pour les actions disponibles");
        }
        if !view.feedback.is_empty() {
            let _ = write!(sheet.hud, "\n{}", view.feedback);
        }
        if config.show_hints {
            let _ = write!(
                sheet.hud,
                "\nG  Actions     {}  Sac     P  Pause",
                config.shortcuts[0]
            );
            if !doc.quests.is_empty() {
                let _ = write!(sheet.hud, "     {}  Journal", config.shortcuts[2]);
            }
            if doc
                .actors
                .iter()
                .any(|a| a.role == forge_gameplay::ActorRole::Enemy)
            {
                let _ = write!(
                    sheet.hud,
                    "     {}  Cibler   {}  Effacer",
                    config.combat_keys[0], config.combat_keys[1]
                );
            }
            if preferences {
                sheet.hud.push_str("     F3  Réglages");
            }
        }
    }

    fn pages(
        &mut self,
        session: &GameSession,
        view: &GameView,
        sheet: &mut Sheet,
    ) -> BTreeMap<Page, String> {
        let doc = session.document();
        let mut pages = BTreeMap::<Page, String>::new();
        for page in [Page::Bag, Page::Character, Page::Saves] {
            pages.insert(page, String::new());
        }
        if !doc.quests.is_empty() {
            pages.insert(Page::Journal, String::new());
        }
        if !doc.places.is_empty() {
            pages.insert(Page::Map, String::new());
        }
        for id in known(session) {
            pages.entry(ability_page(session, id)).or_default();
        }
        pages.extend(party::pages(session));
        if !view.dialogues.is_empty() {
            pages.entry(Page::Dialogue).or_default();
        }
        for (index, (_, action)) in view.actions.iter().enumerate() {
            let page = category(session, action);
            pages.entry(page).or_default();
            if page != self.page || !action_usable(session, action) {
                continue;
            }
            if let GameAction::ChooseDialogue { speaker, .. } = action
                && self.speaker.is_some_and(|id| id != *speaker)
            {
                continue;
            }
            if let GameAction::UseAbility { ability, .. } = action
                && self.inspected.is_some_and(|id| id != *ability)
            {
                continue;
            }
            sheet.actions.push(index);
        }
        pages
    }
}

fn header(sheet: &mut Sheet, session: &GameSession, pages: &BTreeMap<Page, String>) {
    if !matches!(
        sheet.page,
        Page::Bag | Page::Spellbook | Page::Journal | Page::Character | Page::Techniques
    ) {
        return;
    }
    sheet.tabs = [
        Page::Character,
        Page::Bag,
        Page::Techniques,
        Page::Spellbook,
        Page::Journal,
    ]
    .into_iter()
    .filter(|p| pages.contains_key(p))
    .collect();
    let doc = session.document();
    let Some(player) = doc.actor(doc.player) else {
        return;
    };
    let actor = &session.state().actors[&doc.player];
    sheet.hero = session
        .state()
        .characters
        .get(&doc.player)
        .map_or_else(|| player.name.clone(), |p| p.draft.name.clone());
    sheet.readings = [
        (actor.vitality, player.max_vitality),
        (actor.stamina, doc.profile.max_stamina),
    ];
    sheet.vitals = format!(
        "Vie   {} / {}      ·      Endurance   {} / {}",
        actor.vitality, player.max_vitality, actor.stamina, doc.profile.max_stamina
    );
}

fn saves(sheet: &mut Sheet, nav: &Navigation, resume: Option<&str>, preferences: bool) {
    if nav.page == Page::Pause {
        sheet.text.push_str("Partie solo suspendue.\n");
    }
    if let Some(message) = resume {
        sheet.text.push_str(message);
    }
    if nav.pending_save.is_some() {
        sheet.text.push_str("\nSauvegarde en attente de stabilisation des objets. Restez ici pour enregistrer automatiquement.");
        sheet
            .choices
            .push(("Annuler la sauvegarde".into(), Intent::Visit(Page::Saves)));
    } else if nav.confirm_save {
        sheet.text.push_str("\nRemplacer la sauvegarde par la partie actuelle ? La progression enregistrée sera remplacée.");
        sheet
            .choices
            .push(("Conserver la sauvegarde".into(), Intent::Visit(Page::Saves)));
    } else {
        sheet.text.push_str("\nF5   ·   Enregistrer la progression");
    }
    if preferences {
        sheet.choices.push((
            "F3   ·   Préférences du joueur".into(),
            Intent::Settings(false),
        ));
        sheet
            .choices
            .push(("F2   ·   Affichage".into(), Intent::Settings(true)));
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are owned wrappers"
)]
pub(super) fn pause(
    ui: Res<NativeGameplayUi>,
    mut nav: ResMut<Navigation>,
    clock: Option<ResMut<Time<Virtual>>>,
) {
    let Some(mut clock) = clock else {
        return;
    };
    let requested = ui.open && ui.recovery.is_none() && nav.page == Page::Pause;
    if requested && !clock.is_paused() {
        clock.pause();
        nav.owns_pause = true;
    }
    if !requested && nav.owns_pause {
        clock.unpause();
        nav.owns_pause = false;
    }
}

pub(super) fn palette(style: InterfaceStyle) -> (Color, Color, Color) {
    match style {
        InterfaceStyle::Marine => (
            Color::srgba(0.019, 0.077, 0.112, 0.965),
            Color::srgb(0.102, 0.236, 0.277),
            Color::srgb(0.96, 0.80, 0.51),
        ),
        InterfaceStyle::Forest => (
            Color::srgba(0.046, 0.117, 0.090, 0.965),
            Color::srgb(0.104, 0.24, 0.16),
            Color::srgb(1.0, 0.85, 0.56),
        ),
        InterfaceStyle::Slate => (
            Color::srgba(0.085, 0.10, 0.14, 0.965),
            Color::srgb(0.17, 0.20, 0.28),
            Color::srgb(0.84, 0.91, 1.0),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_page_cancels_pending_save_and_stale_selection() {
        let mut nav = Navigation::default();
        let mut ui = NativeGameplayUi {
            open: false,
            feedback: String::new(),
            last_view: None,
            recovery: None,
        };
        nav.apply(Intent::ConfirmSave, &mut ui);
        assert!(ui.is_open() && nav.confirm_save);
        nav.apply(Intent::Locate(-1), &mut ui);
        assert_eq!(nav.floor, Some(-1));
        assert!(!nav.confirm_save);
        nav.apply(Intent::Lot(0), &mut ui);
        assert_eq!(nav.lot, 1);
        nav.apply(Intent::Lot(u32::MAX), &mut ui);
        assert_eq!(nav.lot, 10_000);
        nav.selected = Some(EntityId::deterministic("test/selection"));
        nav.apply(Intent::Close, &mut ui);
        assert!(!ui.is_open());
        assert_eq!(nav.page, Page::Explore);
        assert_eq!(nav.lot, 1);
        assert_eq!(nav.selected, None);
        assert_eq!(nav.floor, None);
    }

    #[test]
    fn deferred_save_waits_out_bounces_and_cancels_on_navigation() {
        let mut nav = Navigation::default();
        nav.visit(Page::Saves);
        let pending = nav.pending_save.insert(PendingSave {
            source: forge_core::ContentHash::from_bytes([1; 32]),
            replacing: false,
            started: 0,
            still_since: None,
        });
        assert!(!pending.settled(1, false));
        assert!(!pending.settled(10, true));
        assert!(!pending.settled(14, false));
        assert!(!pending.settled(25, false));
        assert!(pending.settled(26, false));
        nav.visit(Page::Explore);
        assert!(nav.pending_save.is_none());
    }

    #[test]
    fn every_allowed_shortcut_maps_to_a_different_key() {
        let keys = GameInterface::KEYS.map(physical);
        for (index, key) in keys.iter().enumerate() {
            assert!(!keys[..index].contains(key));
        }
    }
}
