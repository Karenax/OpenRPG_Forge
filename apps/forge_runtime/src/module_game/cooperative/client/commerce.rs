//! Consent-based player commerce over the existing cooperative party wire.
//!
//! The panel only prepares `PartyIntent` values. The host remains responsible
//! for range, stock, prices, capacities, cancellation and atomic settlement.
use super::super::party_wire::{
    MAX_PARTY_PAGE, PARTY_INVENTORY_PAGE, PARTY_OFFER_PAGE, PartyCatalog, PartyIntent, PartyReply,
    PartyRequest, PartyView,
};
use super::Client;
use bevy::prelude::*;
use forge_core::{CommandId, EntityId};
use forge_gameplay::{GameplayDocument, ItemDefinition, TradeOffer, TradeStack};
use std::fmt::Write as _;

const QUANTITY_STEP: u32 = 10;

#[derive(Component)]
pub(super) struct CommercePanel;

#[derive(Component)]
pub(super) enum CommerceLine {
    Title,
    Body,
    Controls,
}

#[derive(Component)]
pub(super) struct CommerceButton(KeyCode);

pub(super) fn pointer(
    gameplay: Option<Res<forge_engine::native_gameplay::NativeGameplayUi>>,
    mut client: ResMut<Client>,
    mouse: Res<ButtonInput<MouseButton>>,
    buttons: Query<(&CommerceButton, &Interaction), Changed<Interaction>>,
) {
    if gameplay.as_ref().is_some_and(|panel| panel.is_open())
        || !client.commerce.is_open()
        || !mouse.just_pressed(MouseButton::Left)
    {
        return;
    }
    if let Some((action, _)) = buttons
        .iter()
        .find(|(_, interaction)| **interaction == Interaction::Pressed)
    {
        let mut keys = ButtonInput::default();
        keys.press(action.0);
        let _ = client.commerce.input(&keys);
    }
}

pub(super) fn spawn_panel(commands: &mut Commands, font: FontSource) {
    commands
        .spawn((
            CommercePanel,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(24.0),
                left: percent(4.0),
                width: percent(60.0),
                max_width: px(760.0),
                padding: UiRect::all(px(18.0)),
                border: UiRect::all(px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8.0),
                ..default()
            },
            BorderColor::all(Color::srgb(0.56, 0.46, 0.29)),
            BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.97)),
            Visibility::Hidden,
            GlobalZIndex(3),
        ))
        .with_children(|panel| {
            for (line, size, color) in [
                (CommerceLine::Title, 22.0, Color::srgb(1.0, 0.85, 0.58)),
                (CommerceLine::Body, 16.0, Color::srgb(0.97, 0.97, 0.95)),
                (CommerceLine::Controls, 14.0, Color::srgb(0.76, 0.83, 0.88)),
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
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(6.),
                    row_gap: px(5.),
                    ..default()
                })
                .with_children(|buttons| {
                    for (key, label) in [
                        (KeyCode::ArrowUp, "Précédent / +"),
                        (KeyCode::ArrowDown, "Suivant / −"),
                        (KeyCode::PageUp, "Page précédente"),
                        (KeyCode::PageDown, "Page suivante"),
                        (KeyCode::Escape, "Retour"),
                        (KeyCode::Enter, "Valider"),
                    ] {
                        buttons
                            .spawn((
                                Button,
                                CommerceButton(key),
                                bevy::ui::prelude::AccessibleLabel::new(label),
                                Node {
                                    min_height: px(36.),
                                    padding: UiRect::all(px(8.)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.10, 0.24, 0.28)),
                            ))
                            .with_child((
                                Text::new(label),
                                TextColor(Color::WHITE),
                                TextFont {
                                    font: font.clone(),
                                    font_size: FontSize::Px(15.),
                                    ..default()
                                },
                            ));
                    }
                });
        });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RootEntry {
    Propose,
    Offers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Screen {
    Root {
        cursor: usize,
    },
    Recipients {
        cursor: usize,
    },
    OfferedItems {
        recipient: EntityId,
        cursor: usize,
    },
    OfferedQuantity {
        recipient: EntityId,
        offered: TradeStack,
    },
    Counterparties {
        recipient: EntityId,
        offered: TradeStack,
        cursor: usize,
    },
    CounterpartyQuantity {
        recipient: EntityId,
        offered: TradeStack,
        item: EntityId,
        quantity: u32,
    },
    ConfirmProposal {
        recipient: EntityId,
        offered: TradeStack,
        requested: Option<TradeStack>,
        confirm: bool,
    },
    Offers {
        cursor: usize,
    },
    ConfirmOffer {
        offer: CommandId,
        accept: bool,
        confirm: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntentKind {
    Propose,
    Accept,
    Cancel,
}

impl IntentKind {
    fn of(intent: &PartyIntent) -> Self {
        match intent {
            PartyIntent::AcceptTrade { .. } => Self::Accept,
            PartyIntent::CancelTrade { .. } => Self::Cancel,
            _ => Self::Propose,
        }
    }

    fn message(self, outcome: super::super::party_wire::PartyOutcome) -> &'static str {
        use super::super::party_wire::PartyOutcome;
        match (self, outcome) {
            (Self::Propose, PartyOutcome::Accepted) => {
                "Offre envoyée. Aucun transfert avant acceptation."
            }
            (Self::Propose, PartyOutcome::Refused) => {
                "Offre refusée. Vérifiez la portée, les objets, le prix et l’inventaire."
            }
            (Self::Accept, PartyOutcome::Accepted) => "Échange accepté et appliqué ensemble.",
            (Self::Accept, PartyOutcome::Refused) => {
                "Échange refusé : offre annulée, inventaire plein ou capacité insuffisante."
            }
            (Self::Cancel, PartyOutcome::Accepted) => {
                "Offre annulée. Aucun objet n’a été transféré."
            }
            (Self::Cancel, PartyOutcome::Refused) => "Cette offre ne peut plus être annulée.",
        }
    }
}

struct Waiting {
    sequence: u64,
    kind: IntentKind,
}

pub(super) struct Commerce {
    catalog: PartyCatalog,
    proposal: Option<forge_gameplay::ScreenDesign>,
    offers: Option<forge_gameplay::ScreenDesign>,
    view: Option<PartyView>,
    screen: Option<Screen>,
    page: u32,
    queued_intent: Option<PartyIntent>,
    waiting: Option<Waiting>,
    refresh: bool,
    status: String,
}

impl Commerce {
    pub(super) fn new(document: &GameplayDocument) -> Self {
        Self {
            catalog: PartyCatalog::new(document),
            proposal: document
                .game_interface()
                .and_then(|ui| ui.screen(30))
                .cloned(),
            offers: document
                .game_interface()
                .and_then(|ui| ui.screen(31))
                .cloned(),
            view: None,
            screen: None,
            page: 0,
            queued_intent: None,
            waiting: None,
            refresh: false,
            status: String::new(),
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.screen.is_some()
    }

    pub(super) fn blocks_movement(&self) -> bool {
        self.screen.is_some()
    }

    pub(super) fn open(&mut self) {
        if self.screen.is_some() {
            return;
        }
        self.screen = Some(Screen::Root { cursor: 0 });
        self.page = 0;
        self.status.clear();
        self.refresh = true;
    }

    pub(super) fn close(&mut self) {
        self.screen = None;
        self.queued_intent = None;
        self.waiting = None;
        self.refresh = false;
        self.page = 0;
        self.status.clear();
    }

    pub(super) fn reset_connection(&mut self) {
        self.close();
        self.view = None;
    }

    pub(super) fn receive(&mut self, reply: PartyReply) -> Result<(), String> {
        reply.view.validate(&self.catalog)?;
        let newest = self
            .view
            .as_ref()
            .is_none_or(|current| reply.view.revision >= current.revision);
        let page = reply.view.page;
        let sequence = reply.sequence;
        let outcome = reply.outcome;
        if newest {
            self.view = Some(reply.view);
            self.page = page;
            self.clamp_page();
        }
        if self
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.sequence == sequence)
            && let Some(waiting) = self.waiting.take()
        {
            if let Some(outcome) = outcome {
                self.status = waiting.kind.message(outcome).into();
            }
            if !matches!(self.screen.as_ref(), Some(Screen::Root { .. }) | None) {
                self.screen = Some(Screen::Root { cursor: 0 });
            }
        }
        Ok(())
    }

    pub(super) fn take_request(&mut self, sequence: u64) -> Option<PartyRequest> {
        if self.screen.is_none() || self.waiting.is_some() {
            return None;
        }
        let intent = self.queued_intent.take();
        if intent.is_none() && !self.refresh {
            return None;
        }
        self.refresh = false;
        if let Some(intent) = &intent {
            self.waiting = Some(Waiting {
                sequence,
                kind: IntentKind::of(intent),
            });
        }
        Some(PartyRequest {
            sequence,
            page: self.page,
            intent,
        })
    }

    pub(super) fn input(&mut self, keys: &ButtonInput<KeyCode>) -> Option<PartyIntent> {
        self.screen.as_ref()?;
        if keys.just_pressed(KeyCode::Escape)
            && (self.waiting.is_some() || self.queued_intent.is_some())
        {
            self.close();
            return None;
        }
        if self.waiting.is_some() || self.queued_intent.is_some() {
            return None;
        }
        if keys.just_pressed(KeyCode::Escape) {
            self.back();
            return None;
        }
        let screen = self.screen.take()?;
        self.screen = Some(self.handle(screen, keys));
        self.queued_intent
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Each commerce screen keeps its keyboard transition beside its authoritative intent."
    )]
    fn handle(&mut self, screen: Screen, keys: &ButtonInput<KeyCode>) -> Screen {
        let enter = keys.just_pressed(KeyCode::Enter);
        match screen {
            Screen::Root { mut cursor } => {
                let entries = self.root_entries();
                step_cursor(&mut cursor, keys, entries.len());
                if enter {
                    match entries.get(cursor).copied() {
                        Some(RootEntry::Propose) => {
                            if !self.can_act() {
                                self.status =
                                    "Vous êtes à terre. Les échanges sont indisponibles.".into();
                            } else if self.recipients().is_empty() {
                                self.status = "Aucun compagnon à portée pour un échange.".into();
                            } else {
                                self.reset_page();
                                return Screen::Recipients { cursor: 0 };
                            }
                        }
                        Some(RootEntry::Offers) => {
                            self.reset_page();
                            return Screen::Offers { cursor: 0 };
                        }
                        None => (),
                    }
                }
                Screen::Root { cursor }
            }
            Screen::Recipients { mut cursor } => {
                let recipients = self.recipients();
                step_cursor(&mut cursor, keys, recipients.len());
                if enter && let Some(&recipient) = recipients.get(cursor) {
                    if self.can_act() {
                        self.reset_page();
                        return Screen::OfferedItems {
                            recipient,
                            cursor: 0,
                        };
                    }
                    self.status = "Vous êtes à terre. Les échanges sont indisponibles.".into();
                }
                Screen::Recipients { cursor }
            }
            Screen::OfferedItems {
                recipient,
                mut cursor,
            } => {
                if self.navigate_page(keys) {
                    return Screen::OfferedItems {
                        recipient,
                        cursor: 0,
                    };
                }
                let stacks = self.offered_stacks();
                step_cursor(&mut cursor, keys, stacks.len());
                if enter && let Some(offered) = stacks.get(cursor).copied() {
                    return Screen::OfferedQuantity {
                        recipient,
                        offered: TradeStack::new(offered.item, 1),
                    };
                }
                Screen::OfferedItems { recipient, cursor }
            }
            Screen::OfferedQuantity {
                recipient,
                mut offered,
            } => {
                let Some(maximum) = self.offered_maximum(offered.item) else {
                    self.status = "Cet objet n’est plus dans la page confirmée.".into();
                    return Screen::OfferedItems {
                        recipient,
                        cursor: 0,
                    };
                };
                offered.quantity = quantity_keys(keys, offered.quantity, maximum);
                if enter {
                    return Screen::Counterparties {
                        recipient,
                        offered,
                        cursor: 0,
                    };
                }
                Screen::OfferedQuantity { recipient, offered }
            }
            Screen::Counterparties {
                recipient,
                offered,
                mut cursor,
            } => {
                let choices = self.requested_choices(offered);
                step_cursor(&mut cursor, keys, choices.len());
                if enter && let Some(choice) = choices.get(cursor).copied() {
                    match choice {
                        None => {
                            return Screen::ConfirmProposal {
                                recipient,
                                offered,
                                requested: None,
                                confirm: false,
                            };
                        }
                        Some(item) => {
                            return Screen::CounterpartyQuantity {
                                recipient,
                                offered,
                                item,
                                quantity: 1,
                            };
                        }
                    }
                }
                Screen::Counterparties {
                    recipient,
                    offered,
                    cursor,
                }
            }
            Screen::CounterpartyQuantity {
                recipient,
                offered,
                item,
                mut quantity,
            } => {
                let maximum = self
                    .catalog
                    .items
                    .get(&item)
                    .map_or(1, |definition| definition.max_stack.max(1));
                quantity = quantity_keys(keys, quantity, maximum);
                if enter {
                    return Screen::ConfirmProposal {
                        recipient,
                        offered,
                        requested: Some(TradeStack::new(item, quantity)),
                        confirm: false,
                    };
                }
                Screen::CounterpartyQuantity {
                    recipient,
                    offered,
                    item,
                    quantity,
                }
            }
            Screen::ConfirmProposal {
                recipient,
                offered,
                requested,
                confirm,
            } => {
                let confirm = confirm_choice(keys, confirm);
                if enter {
                    if confirm {
                        if !self.recipients().contains(&recipient) {
                            self.status = "Le destinataire n’est plus à portée.".into();
                            return Screen::Recipients { cursor: 0 };
                        }
                        if self
                            .offered_maximum(offered.item)
                            .is_none_or(|maximum| offered.quantity > maximum)
                        {
                            self.status = "La pile offerte a changé dans l’inventaire.".into();
                            return Screen::OfferedItems {
                                recipient,
                                cursor: 0,
                            };
                        }
                        if let Err(message) = self.check_proposal_price(offered, requested) {
                            self.status = message;
                            return Screen::ConfirmProposal {
                                recipient,
                                offered,
                                requested,
                                confirm: false,
                            };
                        }
                        self.queued_intent = Some(PartyIntent::ProposeTrade {
                            recipient,
                            offered,
                            requested,
                        });
                        self.status = "Envoi de l’offre…".into();
                        return Screen::Root { cursor: 0 };
                    }
                    let cursor = requested
                        .map_or(0, |requested| self.requested_index(offered, requested.item));
                    return Screen::Counterparties {
                        recipient,
                        offered,
                        cursor,
                    };
                }
                Screen::ConfirmProposal {
                    recipient,
                    offered,
                    requested,
                    confirm,
                }
            }
            Screen::Offers { mut cursor } => {
                if self.navigate_page(keys) {
                    return Screen::Offers { cursor: 0 };
                }
                let offers = self.offers().to_vec();
                step_cursor(&mut cursor, keys, offers.len());
                if enter && let Some(offer) = offers.get(cursor).cloned() {
                    let Some(viewer) = self.viewer() else {
                        return Screen::Offers { cursor };
                    };
                    if offer.recipient == viewer {
                        return Screen::ConfirmOffer {
                            offer: offer.id,
                            accept: true,
                            confirm: false,
                        };
                    }
                    if offer.sender == viewer {
                        return Screen::ConfirmOffer {
                            offer: offer.id,
                            accept: false,
                            confirm: false,
                        };
                    }
                    self.status = "Cette offre ne concerne pas votre personnage.".into();
                }
                Screen::Offers { cursor }
            }
            Screen::ConfirmOffer {
                offer,
                accept,
                confirm,
            } => {
                let confirm = confirm_choice(keys, confirm);
                if enter {
                    if confirm {
                        self.queued_intent = Some(if accept {
                            PartyIntent::AcceptTrade { offer }
                        } else {
                            PartyIntent::CancelTrade { offer }
                        });
                        self.status = if accept {
                            "Acceptation de l’offre…".into()
                        } else {
                            "Annulation de l’offre…".into()
                        };
                        return Screen::Root { cursor: 0 };
                    }
                    return Screen::Offers { cursor: 0 };
                }
                if self.offer(offer).is_none() {
                    self.status = "Cette offre n’est plus ouverte.".into();
                    return Screen::Offers { cursor: 0 };
                }
                Screen::ConfirmOffer {
                    offer,
                    accept,
                    confirm,
                }
            }
        }
    }

    fn back(&mut self) {
        let Some(screen) = self.screen.take() else {
            return;
        };
        self.screen = match screen {
            Screen::Root { .. } => None,
            Screen::Recipients { .. } | Screen::Offers { .. } => Some(Screen::Root { cursor: 0 }),
            Screen::OfferedItems { .. } => Some(Screen::Recipients { cursor: 0 }),
            Screen::OfferedQuantity { recipient, offered } => Some(Screen::OfferedItems {
                recipient,
                cursor: self
                    .offered_stacks()
                    .iter()
                    .position(|stack| stack.item == offered.item)
                    .unwrap_or(0),
            }),
            Screen::Counterparties {
                recipient, offered, ..
            } => Some(Screen::OfferedQuantity { recipient, offered }),
            Screen::CounterpartyQuantity {
                recipient,
                offered,
                item,
                ..
            } => Some(Screen::Counterparties {
                recipient,
                offered,
                cursor: self.requested_index(offered, item),
            }),
            Screen::ConfirmProposal {
                recipient,
                offered,
                requested,
                ..
            } => Some(Screen::Counterparties {
                recipient,
                offered,
                cursor: requested
                    .map_or(0, |requested| self.requested_index(offered, requested.item)),
            }),
            Screen::ConfirmOffer { .. } => Some(Screen::Offers { cursor: 0 }),
        };
    }

    fn navigate_page(&mut self, keys: &ButtonInput<KeyCode>) -> bool {
        let page = if keys.just_pressed(KeyCode::PageDown) {
            self.page.saturating_add(1)
        } else if keys.just_pressed(KeyCode::PageUp) {
            self.page.saturating_sub(1)
        } else {
            return false;
        };
        let page = page.min(MAX_PARTY_PAGE);
        if page != self.page {
            self.page = page;
            self.refresh = true;
        }
        true
    }

    fn reset_page(&mut self) {
        self.page = 0;
        self.refresh = true;
    }

    fn clamp_page(&mut self) {
        let last = [
            page_count(
                self.view.as_ref().map_or(0, |view| view.inventory_total),
                PARTY_INVENTORY_PAGE,
            ),
            page_count(
                self.view.as_ref().map_or(0, |view| view.offers_total),
                PARTY_OFFER_PAGE,
            ),
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        if self.page > last {
            self.page = last;
            self.refresh = true;
        }
    }

    fn root_entries(&self) -> Vec<RootEntry> {
        let mut entries = vec![RootEntry::Propose];
        if self.view.as_ref().is_some_and(|view| view.offers_total > 0) {
            entries.push(RootEntry::Offers);
        }
        entries
    }

    fn viewer(&self) -> Option<EntityId> {
        self.view.as_ref().map(|view| view.viewer)
    }

    fn can_act(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.vitality > 0)
    }

    fn recipients(&self) -> Vec<EntityId> {
        let Some(view) = &self.view else {
            return Vec::new();
        };
        let mut recipients = view
            .actors
            .iter()
            .filter(|actor| actor.actor != view.viewer && actor.vitality > 0)
            .map(|actor| actor.actor)
            .collect::<Vec<_>>();
        recipients.sort_by(|left, right| self.actor_name(*left).cmp(self.actor_name(*right)));
        recipients
    }

    fn offered_stacks(&self) -> Vec<TradeStack> {
        let mut stacks = self
            .view
            .as_ref()
            .map(|view| view.inventory.clone())
            .unwrap_or_default();
        stacks.sort_by(|left, right| self.item_name(left.item).cmp(self.item_name(right.item)));
        stacks
    }

    fn offered_maximum(&self, item: EntityId) -> Option<u32> {
        let view = self.view.as_ref()?;
        let stack = view.inventory.iter().find(|stack| stack.item == item)?;
        let definition = self.catalog.items.get(&item)?;
        Some(stack.quantity.min(definition.max_stack))
    }

    fn requested_choices(&self, offered: TradeStack) -> Vec<Option<EntityId>> {
        let mut choices = Vec::new();
        // A fixed unit price makes the gift invalid; the same document rule is
        // checked again when the proposal is confirmed and by the host.
        if self.check_proposal_price(offered, None).is_ok() {
            choices.push(None);
        }
        let mut items = self.catalog.items.iter().collect::<Vec<_>>();
        items.sort_by(|(_, left), (_, right)| left.name.cmp(&right.name));
        choices.extend(items.into_iter().map(|(id, _)| Some(*id)));
        choices
    }

    fn requested_index(&self, offered: TradeStack, item: EntityId) -> usize {
        self.requested_choices(offered)
            .iter()
            .position(|choice| *choice == Some(item))
            .unwrap_or(0)
    }

    fn offers(&self) -> &[TradeOffer] {
        self.view
            .as_ref()
            .map_or(&[], |view| view.offers.as_slice())
    }

    fn offer(&self, id: CommandId) -> Option<&TradeOffer> {
        self.offers().iter().find(|offer| offer.id == id)
    }

    fn actor_name(&self, actor: EntityId) -> &str {
        self.view
            .as_ref()
            .and_then(|view| {
                view.actors
                    .iter()
                    .find(|entry| entry.actor == actor)
                    .map(|entry| entry.name.as_str())
            })
            .or_else(|| {
                self.catalog
                    .actors
                    .get(&actor)
                    .map(|definition| definition.name.as_str())
            })
            .unwrap_or("Compagnon")
    }

    fn actor_label(&self, actor: EntityId) -> String {
        let name = self.actor_name(actor);
        let Some(view) = &self.view else {
            return name.to_owned();
        };
        let Some(entry) = view.actors.iter().find(|entry| entry.actor == actor) else {
            return name.to_owned();
        };
        let duplicated = view
            .actors
            .iter()
            .filter(|other| other.name == entry.name)
            .count()
            > 1;
        if duplicated {
            format!("{name} · joueur {}", entry.slot)
        } else {
            name.to_owned()
        }
    }

    fn item_name(&self, item: EntityId) -> &str {
        self.catalog
            .items
            .get(&item)
            .map_or("Objet", |definition| definition.name.as_str())
    }

    fn stack_label(&self, stack: &TradeStack) -> String {
        format!("{} ×{}", self.item_name(stack.item), stack.quantity)
    }

    fn offer_label(&self, offer: &TradeOffer) -> String {
        let direction = if self.viewer() == Some(offer.sender) {
            format!("Envoyée à {}", self.actor_label(offer.recipient))
        } else {
            format!("Reçue de {}", self.actor_label(offer.sender))
        };
        match offer.requested {
            Some(requested) => format!(
                "{direction} · {} contre {}",
                self.stack_label(&offer.offered),
                self.stack_label(&requested)
            ),
            None => format!(
                "{direction} · {} · sans contrepartie",
                self.stack_label(&offer.offered)
            ),
        }
    }

    fn check_proposal_price(
        &self,
        offered: TradeStack,
        requested: Option<TradeStack>,
    ) -> Result<(), String> {
        let Some(document) = &self.catalog.source else {
            return Ok(());
        };
        document
            .check_trade_price(offered, requested)
            .map_err(|_| "Le montant demandé ne correspond pas au prix du jeu.".to_owned())?;
        if let Some(requested) = requested {
            document
                .check_trade_price(requested, Some(offered))
                .map_err(|_| "Le montant offert ne correspond pas au prix du jeu.".to_owned())?;
        }
        Ok(())
    }

    fn write_price_preview(
        &self,
        body: &mut String,
        offered: TradeStack,
        requested: Option<TradeStack>,
    ) {
        let Some(document) = &self.catalog.source else {
            return;
        };
        if let Some(price) = document
            .item(offered.item)
            .and_then(ItemDefinition::unit_price)
        {
            match price.quantity.checked_mul(offered.quantity) {
                Some(total) => {
                    let _ = writeln!(
                        body,
                        "Prix du module pour la pile offerte : {} ×{total}",
                        self.item_name(price.item)
                    );
                }
                None => body.push_str("Prix hors limite.\n"),
            }
        }
        if let Some(requested) = requested
            && let Some(price) = document
                .item(requested.item)
                .and_then(ItemDefinition::unit_price)
        {
            match price.quantity.checked_mul(requested.quantity) {
                Some(total) => {
                    let _ = writeln!(
                        body,
                        "Prix du module pour la contrepartie : {} ×{total}",
                        self.item_name(price.item)
                    );
                }
                None => body.push_str("Prix hors limite.\n"),
            }
        }
    }

    fn write_capacity_preview(&self, body: &mut String, recipient: EntityId) {
        let Some(document) = &self.catalog.source else {
            return;
        };
        let Some(sender) = self.viewer() else {
            return;
        };
        let (Some(sender_definition), Some(recipient_definition)) =
            (document.actor(sender), document.actor(recipient))
        else {
            return;
        };
        let _ = writeln!(
            body,
            "Capacités maximales : {} / {} unités",
            sender_definition.inventory_capacity, recipient_definition.inventory_capacity
        );
        body.push_str("Le serveur revérifie les stocks et les capacités à l’acceptation.\n");
    }

    fn design(&self) -> Option<&forge_gameplay::ScreenDesign> {
        match self.screen.as_ref()? {
            Screen::Offers { .. } | Screen::ConfirmOffer { .. } => self.offers.as_ref(),
            _ => self.proposal.as_ref(),
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "The proposal and reception recaps are kept beside their keyboard state machine."
    )]
    fn display(&self) -> (String, String, String) {
        let Some(screen) = &self.screen else {
            return (String::new(), String::new(), String::new());
        };
        let mut body = String::new();
        let (context, controls) = match screen {
            Screen::Root { cursor } => {
                body.push_str("Commerce entre joueurs\n");
                if let Some(view) = &self.view {
                    let _ = writeln!(
                        body,
                        "{} · Vitalité {}/{}",
                        self.actor_label(view.viewer),
                        view.vitality,
                        view.actors
                            .iter()
                            .find(|actor| actor.actor == view.viewer)
                            .map_or(0, |actor| actor.max_vitality)
                    );
                    if view.offers_total > 0 {
                        let _ = writeln!(body, "Offres ouvertes : {}", view.offers_total);
                    }
                } else {
                    body.push_str("État confirmé en attente…\n");
                }
                body.push('\n');
                for (index, entry) in self.root_entries().iter().enumerate() {
                    let label = match entry {
                        RootEntry::Propose => "Proposer un échange".to_owned(),
                        RootEntry::Offers => format!(
                            "Offres reçues ou envoyées ({})",
                            self.view.as_ref().map_or(0, |view| view.offers_total)
                        ),
                    };
                    push_choice(&mut body, *cursor == index, &label);
                }
                ("", "Haut/Bas Choisir · Entrée Ouvrir · Échap Fermer")
            }
            Screen::Recipients { cursor } => {
                let recipients = self.recipients();
                body.push_str("Proposer un échange à\n");
                for (index, recipient) in recipients.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, &self.actor_label(*recipient));
                }
                if recipients.is_empty() {
                    body.push_str("Aucun compagnon à portée.\n");
                }
                (
                    " · Destinataire",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::OfferedItems { cursor, .. } => {
                let stacks = self.offered_stacks();
                let total = self.view.as_ref().map_or(0, |view| view.inventory_total);
                if total > u32::try_from(PARTY_INVENTORY_PAGE).unwrap_or(u32::MAX) {
                    let _ = writeln!(
                        body,
                        "Objet offert · {}",
                        page_label(self.page, total, PARTY_INVENTORY_PAGE)
                    );
                } else {
                    body.push_str("Objet offert\n");
                }
                for (index, stack) in stacks.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, &self.stack_label(stack));
                }
                if stacks.is_empty() {
                    body.push_str("Inventaire vide sur cette page.\n");
                }
                (
                    " · Pile offerte",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::OfferedQuantity { offered, .. } => {
                let stock = self
                    .view
                    .as_ref()
                    .and_then(|view| {
                        view.inventory
                            .iter()
                            .find(|stack| stack.item == offered.item)
                    })
                    .map_or(0, |stack| stack.quantity);
                let maximum = self
                    .catalog
                    .items
                    .get(&offered.item)
                    .map_or(1, |item| item.max_stack);
                let _ = writeln!(
                    body,
                    "{} · {} en stock\nCapacité de pile : {}\nQuantité offerte : {}",
                    self.item_name(offered.item),
                    stock,
                    maximum,
                    offered.quantity
                );
                (
                    " · Quantité offerte",
                    "Haut/Bas ou Gauche/Droite ±1 · Page préc./suiv. ±10 · Entrée Valider · Échap Retour",
                )
            }
            Screen::Counterparties {
                offered, cursor, ..
            } => {
                let _ = writeln!(body, "Vous offrez {}\n", self.stack_label(offered));
                if self.check_proposal_price(*offered, None).is_err() {
                    body.push_str(
                        "Le prix du module impose une contrepartie : le don est masqué.\n\n",
                    );
                }
                let choices = self.requested_choices(*offered);
                for (index, choice) in choices.iter().enumerate() {
                    let label = choice.map_or_else(
                        || "Aucune contrepartie (don)".to_owned(),
                        |item| self.item_name(item).to_owned(),
                    );
                    push_choice(&mut body, *cursor == index, &label);
                }
                if choices.is_empty() {
                    body.push_str("Aucune contrepartie compatible.\n");
                }
                (
                    " · Contrepartie",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::CounterpartyQuantity {
                offered,
                item,
                quantity,
                ..
            } => {
                let maximum = self
                    .catalog
                    .items
                    .get(item)
                    .map_or(1, |item| item.max_stack);
                let _ = writeln!(
                    body,
                    "Vous offrez {}\n\n{} · maximum {}\nQuantité demandée : {}",
                    self.stack_label(offered),
                    self.item_name(*item),
                    maximum,
                    quantity
                );
                (
                    " · Quantité demandée",
                    "Haut/Bas ou Gauche/Droite ±1 · Page préc./suiv. ±10 · Entrée Valider · Échap Retour",
                )
            }
            Screen::ConfirmProposal {
                recipient,
                offered,
                requested,
                confirm,
            } => {
                let _ = writeln!(
                    body,
                    "Proposer à {}\n\nCôté émetteur : {}",
                    self.actor_label(*recipient),
                    self.stack_label(offered)
                );
                body.push_str("Côté destinataire : ");
                match requested {
                    Some(requested) => {
                        let _ = writeln!(body, "{}", self.stack_label(requested));
                    }
                    None => body.push_str("aucune contrepartie (don)\n"),
                }
                self.write_price_preview(&mut body, *offered, *requested);
                self.write_capacity_preview(&mut body, *recipient);
                if let Err(message) = self.check_proposal_price(*offered, *requested) {
                    let _ = writeln!(body, "{message}");
                }
                body.push_str("Aucun objet n’est déplacé avant l’acceptation.\n\n");
                push_confirm(&mut body, *confirm);
                (
                    " · Confirmation",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::Offers { cursor } => {
                let offers = self.offers();
                let total = self.view.as_ref().map_or(0, |view| view.offers_total);
                if total > u32::try_from(PARTY_OFFER_PAGE).unwrap_or(u32::MAX) {
                    let _ = writeln!(
                        body,
                        "Offres ouvertes · {}",
                        page_label(self.page, total, PARTY_OFFER_PAGE)
                    );
                } else {
                    body.push_str("Offres ouvertes\n");
                }
                for (index, offer) in offers.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, &self.offer_label(offer));
                }
                if offers.is_empty() {
                    body.push_str("Aucune offre sur cette page.\n");
                }
                (
                    " · Offres",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::ConfirmOffer {
                offer,
                accept,
                confirm,
            } => {
                if let Some(offer) = self.offer(*offer) {
                    if *accept {
                        let _ = writeln!(
                            body,
                            "Accepter l’offre de {} ?\n\nCôté émetteur : {}\nCôté destinataire : {}",
                            self.actor_label(offer.sender),
                            self.stack_label(&offer.offered),
                            self.actor_label(offer.recipient)
                        );
                        body.push_str("Vous recevez : ");
                        let _ = writeln!(body, "{}", self.stack_label(&offer.offered));
                        body.push_str("Vous donnez : ");
                        match offer.requested {
                            Some(requested) => {
                                let _ = writeln!(body, "{}", self.stack_label(&requested));
                            }
                            None => body.push_str("rien (don)\n"),
                        }
                    } else {
                        let _ = writeln!(
                            body,
                            "Annuler l’offre à {} ?\nObjet offert : {}",
                            self.actor_label(offer.recipient),
                            self.stack_label(&offer.offered)
                        );
                        match offer.requested {
                            Some(requested) => {
                                let _ =
                                    writeln!(body, "Demande : {}", self.stack_label(&requested));
                            }
                            None => body.push_str("Demande : aucune.\n"),
                        }
                        body.push_str("Aucun objet n’est déplacé.\n");
                    }
                    self.write_price_preview(&mut body, offer.offered, offer.requested);
                    self.write_capacity_preview(&mut body, offer.recipient);
                    body.push('\n');
                    push_confirm(&mut body, *confirm);
                } else {
                    body.push_str("Cette offre n’est plus ouverte.\n");
                }
                (
                    " · Confirmation",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
        };
        if !self.status.is_empty() {
            if !body.ends_with('\n') && !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&self.status);
        }
        let heading = self
            .design()
            .map(|d| d.title.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("Commerce");
        let title = format!("{heading}{context}");
        let controls = if self.waiting.is_some() {
            "Envoi en cours · Échap Fermer".to_owned()
        } else {
            controls.to_owned()
        };
        (title, body, controls)
    }
}

fn page_count(total: u32, size: usize) -> u32 {
    let size = u32::try_from(size).unwrap_or(1).max(1);
    total.saturating_sub(1) / size
}

fn page_label(page: u32, total: u32, size: usize) -> String {
    let pages = page_count(total, size).saturating_add(1);
    format!("page {}/{}", page.saturating_add(1), pages)
}

fn step_cursor(cursor: &mut usize, keys: &ButtonInput<KeyCode>, len: usize) {
    if len == 0 {
        *cursor = 0;
        return;
    }
    *cursor = (*cursor).min(len - 1);
    if keys.just_pressed(KeyCode::ArrowDown) {
        *cursor = (*cursor + 1).min(len - 1);
    } else if keys.just_pressed(KeyCode::ArrowUp) {
        *cursor = cursor.saturating_sub(1);
    }
}

fn confirm_choice(keys: &ButtonInput<KeyCode>, current: bool) -> bool {
    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::ArrowLeft) {
        true
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::ArrowRight) {
        false
    } else {
        current
    }
}

fn quantity_keys(keys: &ButtonInput<KeyCode>, current: u32, maximum: u32) -> u32 {
    let page = keys.just_pressed(KeyCode::PageUp) || keys.just_pressed(KeyCode::PageDown);
    let step = if page { QUANTITY_STEP } else { 1 };
    let upward = keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::PageUp);
    let downward = keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::ArrowLeft)
        || keys.just_pressed(KeyCode::PageDown);
    let next = if upward {
        current.saturating_add(step)
    } else if downward {
        current.saturating_sub(step)
    } else {
        current
    };
    next.clamp(1, maximum.max(1))
}

fn push_choice(body: &mut String, selected: bool, label: &str) {
    body.push_str(if selected { "› " } else { "  " });
    body.push_str(label);
    body.push('\n');
}

fn push_confirm(body: &mut String, confirm: bool) {
    push_choice(body, confirm, "Confirmer");
    push_choice(body, !confirm, "Retour");
}

// Scale both constraints so that the authored percentage still applies
// when the pixel cap takes precedence over the viewport width.
fn commerce_width(design: Option<&forge_gameplay::ScreenDesign>) -> (Val, Val) {
    let factor = design.map_or(1.0, |d| f32::from(d.width_percent) / 100.0);
    (percent(60.0 * factor), px(760.0 * factor))
}

pub(super) fn render_commerce(
    client: Res<Client>,
    menu: Query<(&mut Visibility, &mut Node), With<CommercePanel>>,
    labels: Query<(&CommerceLine, &mut Text, &mut TextColor)>,
) {
    present(&client.commerce, menu, labels);
}

fn present(
    commerce: &Commerce,
    mut menu: Query<(&mut Visibility, &mut Node), With<CommercePanel>>,
    mut labels: Query<(&CommerceLine, &mut Text, &mut TextColor)>,
) {
    let Ok((mut visibility, mut panel)) = menu.single_mut() else {
        return;
    };
    if !commerce.is_open() {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    let (width, limit) = commerce_width(commerce.design());
    if panel.width != width || panel.max_width != limit {
        panel.width = width;
        panel.max_width = limit;
    }
    let (title, body, controls) = commerce.display();
    for (line, mut label, mut color) in &mut labels {
        let value = match line {
            CommerceLine::Title => {
                let accent = commerce.design().map_or_else(
                    || Color::srgb(1.0, 0.85, 0.58),
                    |design| {
                        let [r, g, b] = design.accent;
                        Color::srgb_u8(r, g, b)
                    },
                );
                if color.0 != accent {
                    color.0 = accent;
                }
                &title
            }
            CommerceLine::Body => &body,
            CommerceLine::Controls => &controls,
        };
        if &label.0 != value {
            label.0.clone_from(value);
        }
    }
    if *visibility != Visibility::Visible {
        *visibility = Visibility::Visible;
    }
}

#[test]
fn refresh_clamps_trade_cursor_before_confirmation() {
    let mut cursor = 8;
    let keys = ButtonInput::default();
    step_cursor(&mut cursor, &keys, 2);
    assert_eq!(cursor, 1);
    step_cursor(&mut cursor, &keys, 0);
    assert_eq!(cursor, 0);
}

#[test]
fn commerce_respects_authored_width_and_restores_the_default() {
    for (width_percent, width, limit) in [(75, 45., 570.), (125, 75., 950.)] {
        let design = forge_gameplay::ScreenDesign {
            width_percent,
            ..default()
        };
        assert_eq!(commerce_width(Some(&design)), (percent(width), px(limit)));
    }
    assert_eq!(commerce_width(None), (percent(60.), px(760.)));
}

/// Show the real cooperative panel without connecting or generating a trade.
#[test]
#[ignore = "requires a verified adapter and an interface document on stdin"]
fn cooperative_frame() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{Read, Write};
    let (doc, screen, band, size): (GameplayDocument, u8, usize, [u32; 2]) =
        serde_json::from_reader(std::io::stdin().lock().take(67_108_864))?;
    assert!(matches!(screen, 30 | 31) && band == 0);
    let mut commerce = Commerce::new(&doc);
    commerce.screen = Some(if screen == 30 {
        Screen::Recipients { cursor: 0 }
    } else {
        Screen::Offers { cursor: 0 }
    });
    let overlay = move |app: &mut App| {
        app.add_systems(
            Startup,
            |mut commands: Commands, mut fonts: ResMut<Assets<Font>>| {
                spawn_panel(
                    &mut commands,
                    forge_engine::native_gameplay::native_ui_font(&mut fonts),
                );
            },
        )
        .add_systems(
            Update,
            move |menu: Query<(&mut Visibility, &mut Node), With<CommercePanel>>,
                  labels: Query<(&CommerceLine, &mut Text, &mut TextColor)>| {
                present(&commerce, menu, labels);
            },
        );
    };
    let frame = forge_engine::native_gameplay::render_interface_preview_at(
        doc,
        screen,
        band,
        size,
        Some(overlay),
    )?;
    let mut out = std::io::stdout().lock();
    out.write_all(b"FORGE-PREVIEW-1\n")?;
    out.write_all(&frame)?;
    Ok(())
}
