//! Keyboard cooperative overlay: abilities, cancellations and consensual trades.
//!
//! The component is autonomous: it owns its screen state, reads only the
//! confirmed `PartyView` and the authored catalog, and returns a `PartyIntent`
//! without computing any consequence. The host revalidates and the reply updates
//! the displayed confirmation.
//!
//! Integration (see the hand-off for the exact code):
//! - `Client` gains `party: PartyActions`, built from the zone document;
//! - `spawn` calls [`spawn_panel`];
//! - `Update` adds [`render_party`];
//! - a confirmed intent is sent as `Request::Party` and `PartyReply` is passed
//!   to [`PartyActions::receive`].
//!
//! No debug identifiers are rendered. Item, ability and effect names come from
//! the authored catalog; actor names and seats come from the confirmed roster.
//! A value the catalog cannot explain is rejected by the wire validator before
//! it reaches this overlay.

use super::super::party_wire::{
    MAX_PARTY_PAGE, PARTY_ABILITY_PAGE, PARTY_EFFECT_PAGE, PARTY_INVENTORY_PAGE, PARTY_OFFER_PAGE,
    PartyActor, PartyCatalog, PartyIntent, PartyOutcome, PartyReply, PartyRequest, PartyView,
};
use super::Client;
use bevy::prelude::*;
use forge_core::{CommandId, EntityId};
use forge_gameplay::{
    AbilityTarget, EquipmentSlot, GameplayDocument, RescuePhase, TradeOffer, TradeStack,
};
use std::fmt::Write as _;

const CHOICE_WINDOW: usize = 10;
const QUANTITY_STEP: u32 = 10;

#[derive(Component)]
pub(super) struct PartyPanel;

#[derive(Component)]
pub(super) enum PartyLine {
    Title,
    Body,
    Controls,
}

pub(super) fn spawn_panel(commands: &mut Commands, font: FontSource) {
    commands
        .spawn((
            PartyPanel,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(24.0),
                left: percent(4.0),
                width: percent(52.0),
                max_width: px(680.0),
                padding: UiRect::all(px(18.0)),
                border: UiRect::all(px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8.0),
                ..default()
            },
            BorderColor::all(Color::srgb(0.56, 0.46, 0.29)),
            BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.97)),
            Visibility::Hidden,
            GlobalZIndex(2),
        ))
        .with_children(|panel| {
            for (line, size, color) in [
                (
                    PartyLine::Title,
                    FontSize::Px(22.0),
                    Color::srgb(1.0, 0.85, 0.58),
                ),
                (
                    PartyLine::Body,
                    FontSize::Px(16.0),
                    Color::srgb(0.97, 0.97, 0.95),
                ),
                (
                    PartyLine::Controls,
                    FontSize::Px(14.0),
                    Color::srgb(0.76, 0.83, 0.88),
                ),
            ] {
                panel.spawn((
                    line,
                    Text::new(""),
                    TextColor(color),
                    TextFont {
                        font: font.clone(),
                        font_size: size,
                        ..default()
                    },
                ));
            }
        });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RootEntry {
    Rescue,
    Ability,
    Cancel,
    Propose,
    Offers,
    Inventory,
    Equipment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Screen {
    Rescue {
        cursor: usize,
    },
    Root {
        cursor: usize,
    },
    Abilities {
        cursor: usize,
    },
    Targets {
        ability: EntityId,
        cursor: usize,
    },
    ConfirmCast {
        ability: EntityId,
        target: EntityId,
        confirm: bool,
    },
    Cancels {
        cursor: usize,
    },
    ConfirmCancel {
        instance: EntityId,
        confirm: bool,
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
        item: EntityId,
        quantity: u32,
    },
    RequestedItems {
        recipient: EntityId,
        offered: EntityId,
        offered_quantity: u32,
        cursor: usize,
    },
    RequestedQuantity {
        recipient: EntityId,
        offered: EntityId,
        offered_quantity: u32,
        item: EntityId,
        quantity: u32,
    },
    ConfirmProposal {
        recipient: EntityId,
        offered: EntityId,
        offered_quantity: u32,
        requested: Option<(EntityId, u32)>,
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
    Inventory,
    Equipment {
        cursor: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntentKind {
    Rescue,
    Ability,
    Cancel,
    Propose,
    Accept,
    CancelTrade,
    Equipment,
}

impl IntentKind {
    fn of(intent: &PartyIntent) -> Self {
        match intent {
            PartyIntent::Stabilize { .. } | PartyIntent::Raise { .. } => Self::Rescue,
            PartyIntent::SetEquipment { .. } => Self::Equipment,
            PartyIntent::UseAbility { .. } => Self::Ability,
            PartyIntent::CancelEffect { .. } => Self::Cancel,
            PartyIntent::ProposeTrade { .. } => Self::Propose,
            PartyIntent::AcceptTrade { .. } => Self::Accept,
            PartyIntent::CancelTrade { .. } => Self::CancelTrade,
        }
    }

    fn message(self, outcome: PartyOutcome) -> &'static str {
        match (self, outcome) {
            (Self::Rescue, PartyOutcome::Accepted) => "Secours effectué.",
            (Self::Rescue, PartyOutcome::Refused) => {
                "Secours impossible : vérifiez la portée et l'état de la personne."
            }
            (Self::Ability, PartyOutcome::Accepted) => "Capacité lancée.",
            (Self::Ability, PartyOutcome::Refused) => {
                "Capacité refusée. Vérifiez la cible, la portée et vos ressources."
            }
            (Self::Cancel, PartyOutcome::Accepted) => "Annulation confirmée.",
            (Self::Cancel, PartyOutcome::Refused) => {
                "Annulation impossible : l’incantation ou l’effet a déjà changé."
            }
            (Self::Propose, PartyOutcome::Accepted) => "Offre envoyée.",
            (Self::Propose, PartyOutcome::Refused) => {
                "Offre refusée. Vérifiez la portée, les objets et l’inventaire."
            }
            (Self::Accept, PartyOutcome::Accepted) => "Échange accepté.",
            (Self::Accept, PartyOutcome::Refused) => {
                "Échange impossible : offre annulée, objets ou place manquants."
            }
            (Self::CancelTrade, PartyOutcome::Accepted) => "Offre annulée.",
            (Self::CancelTrade, PartyOutcome::Refused) => "Cette offre ne peut plus être annulée.",
            (Self::Equipment, PartyOutcome::Accepted) => "Équipement modifié.",
            (Self::Equipment, PartyOutcome::Refused) => {
                "Équipement refusé. Vérifiez l’objet et les conditions requises."
            }
        }
    }
}

struct Waiting {
    sequence: u64,
    kind: IntentKind,
}

pub(super) struct PartyActions {
    catalog: PartyCatalog,
    view: Option<PartyView>,
    screen: Option<Screen>,
    page: u32,
    queued_intent: Option<PartyIntent>,
    waiting: Option<Waiting>,
    refresh: bool,
    status: String,
}

impl PartyActions {
    #[must_use]
    pub(super) fn new(document: &GameplayDocument) -> Self {
        Self::from_catalog(PartyCatalog::new(document))
    }

    fn from_catalog(catalog: PartyCatalog) -> Self {
        Self {
            catalog,
            view: None,
            screen: None,
            page: 0,
            queued_intent: None,
            waiting: None,
            refresh: false,
            status: String::new(),
        }
    }

    #[must_use]
    pub(super) fn is_open(&self) -> bool {
        self.screen.is_some()
    }

    /// Derive the notice from the latest validated page, never a delayed packet.
    #[must_use]
    pub(super) fn exchange_notice(&self) -> Option<&'static str> {
        let view = self.view.as_ref()?;
        if self.is_open() || view.offers_total == 0 {
            return None;
        }
        if view
            .offers
            .iter()
            .any(|offer| offer.recipient == view.viewer)
        {
            Some("Une offre d’échange attend votre réponse.")
        } else if view.offers.len() == 1 && view.offers_total == 1 {
            Some("Offre envoyée. En attente de réponse.")
        } else {
            // Offers on other pages can be incoming or outgoing.
            Some("Des offres d’échange sont en cours.")
        }
    }

    #[must_use]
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

    /// Consume one confirmed reply. An incomplete or foreign view is an error
    /// for the transport, never a silently displayed fallback.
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

    /// Next request for the host, if the page changed or a validated intent is
    /// queued. The request is formed only once per action.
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

    /// Keyboard mapping. Returns the confirmed intent (also queued for the next
    /// request) so the caller can measure or log it without reimplementing the
    /// selection rules.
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
        reason = "One exhaustive keyboard state machine keeps transitions auditable beside their labels."
    )]
    fn handle(&mut self, screen: Screen, keys: &ButtonInput<KeyCode>) -> Screen {
        let enter = keys.just_pressed(KeyCode::Enter);
        match screen {
            Screen::Root { mut cursor } => {
                let entries = self.root_entries();
                step_cursor(&mut cursor, keys, entries.len());
                if enter {
                    match entries.get(cursor).copied() {
                        Some(RootEntry::Rescue) => return Screen::Rescue { cursor: 0 },
                        Some(RootEntry::Ability) => {
                            if self.can_act() {
                                self.reset_page();
                                return Screen::Abilities { cursor: 0 };
                            }
                            self.status =
                                "Vous êtes à terre. Les capacités sont indisponibles.".into();
                        }
                        Some(RootEntry::Cancel) => {
                            self.reset_page();
                            return Screen::Cancels { cursor: 0 };
                        }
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
                        Some(RootEntry::Inventory) => {
                            self.reset_page();
                            return Screen::Inventory;
                        }
                        Some(RootEntry::Equipment) => {
                            self.reset_page();
                            return Screen::Equipment { cursor: 0 };
                        }
                        None => (),
                    }
                }
                Screen::Root { cursor }
            }
            Screen::Rescue { mut cursor } => {
                let targets = self.rescue_targets();
                step_cursor(&mut cursor, keys, targets.len());
                if enter && self.can_act() {
                    if let Some(&(target, raise)) = targets.get(cursor) {
                        self.queued_intent = Some(if raise {
                            PartyIntent::Raise { target }
                        } else {
                            PartyIntent::Stabilize { target }
                        });
                        self.status = "Secours en cours…".into();
                        return Screen::Root { cursor: 0 };
                    }
                }
                Screen::Rescue { cursor }
            }
            Screen::Abilities { mut cursor } => {
                if self.navigate_page(keys) {
                    return Screen::Abilities { cursor: 0 };
                }
                let abilities = self.abilities();
                step_cursor(&mut cursor, keys, abilities.len());
                if enter && let Some(&ability) = abilities.get(cursor) {
                    if !self.can_act() {
                        self.status = "Vous êtes à terre. Les capacités sont indisponibles.".into();
                    } else if self.targets(ability).is_empty() {
                        self.status = "Aucune cible autorisée pour cette capacité.".into();
                    } else {
                        return Screen::Targets { ability, cursor: 0 };
                    }
                }
                Screen::Abilities { cursor }
            }
            Screen::Targets {
                ability,
                mut cursor,
            } => {
                let targets = self.targets(ability);
                step_cursor(&mut cursor, keys, targets.len());
                if enter && let Some(&target) = targets.get(cursor) {
                    return Screen::ConfirmCast {
                        ability,
                        target,
                        confirm: false,
                    };
                }
                Screen::Targets { ability, cursor }
            }
            Screen::ConfirmCast {
                ability,
                target,
                confirm,
            } => {
                let confirm = confirm_choice(keys, confirm);
                if enter {
                    if confirm {
                        self.queued_intent = Some(PartyIntent::UseAbility { ability, target });
                        self.status = "Lancement de la capacité…".into();
                        return Screen::Root { cursor: 0 };
                    }
                    return Screen::Targets { ability, cursor: 0 };
                }
                Screen::ConfirmCast {
                    ability,
                    target,
                    confirm,
                }
            }
            Screen::Cancels { mut cursor } => {
                if self.navigate_page(keys) {
                    return Screen::Cancels { cursor: 0 };
                }
                let options = self.cancel_options();
                step_cursor(&mut cursor, keys, options.len());
                if enter && let Some(&instance) = options.get(cursor) {
                    return Screen::ConfirmCancel {
                        instance,
                        confirm: false,
                    };
                }
                Screen::Cancels { cursor }
            }
            Screen::ConfirmCancel { instance, confirm } => {
                let confirm = confirm_choice(keys, confirm);
                if enter {
                    if confirm {
                        self.queued_intent = Some(PartyIntent::CancelEffect { instance });
                        self.status = "Annulation en cours…".into();
                        return Screen::Root { cursor: 0 };
                    }
                    return Screen::Cancels { cursor: 0 };
                }
                Screen::ConfirmCancel { instance, confirm }
            }
            Screen::Recipients { mut cursor } => {
                let recipients = self.recipients();
                step_cursor(&mut cursor, keys, recipients.len());
                if enter && let Some(&recipient) = recipients.get(cursor) {
                    if self.can_act() {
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
                if enter && let Some(stack) = stacks.get(cursor) {
                    return Screen::OfferedQuantity {
                        recipient,
                        item: stack.item,
                        quantity: 1,
                    };
                }
                Screen::OfferedItems { recipient, cursor }
            }
            Screen::OfferedQuantity {
                recipient,
                item,
                mut quantity,
            } => {
                let Some(maximum) = self.offered_maximum(item) else {
                    self.status = "Cet objet n’est plus dans la page confirmée.".into();
                    return Screen::OfferedItems {
                        recipient,
                        cursor: 0,
                    };
                };
                quantity = quantity_keys(keys, quantity, maximum);
                if enter {
                    return Screen::RequestedItems {
                        recipient,
                        offered: item,
                        offered_quantity: quantity,
                        cursor: 0,
                    };
                }
                Screen::OfferedQuantity {
                    recipient,
                    item,
                    quantity,
                }
            }
            Screen::RequestedItems {
                recipient,
                offered,
                offered_quantity,
                mut cursor,
            } => {
                let choices = self.requested_choices();
                if keys.just_pressed(KeyCode::PageDown) {
                    cursor = (cursor + CHOICE_WINDOW).min(choices.len().saturating_sub(1));
                } else if keys.just_pressed(KeyCode::PageUp) {
                    cursor = cursor.saturating_sub(CHOICE_WINDOW);
                }
                step_cursor(&mut cursor, keys, choices.len());
                if enter {
                    match choices.get(cursor).copied().flatten() {
                        None => {
                            return Screen::ConfirmProposal {
                                recipient,
                                offered,
                                offered_quantity,
                                requested: None,
                                confirm: false,
                            };
                        }
                        Some(item) => {
                            return Screen::RequestedQuantity {
                                recipient,
                                offered,
                                offered_quantity,
                                item,
                                quantity: 1,
                            };
                        }
                    }
                }
                Screen::RequestedItems {
                    recipient,
                    offered,
                    offered_quantity,
                    cursor,
                }
            }
            Screen::RequestedQuantity {
                recipient,
                offered,
                offered_quantity,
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
                        offered_quantity,
                        requested: Some((item, quantity)),
                        confirm: false,
                    };
                }
                Screen::RequestedQuantity {
                    recipient,
                    offered,
                    offered_quantity,
                    item,
                    quantity,
                }
            }
            Screen::ConfirmProposal {
                recipient,
                offered,
                offered_quantity,
                requested,
                confirm,
            } => {
                let confirm = confirm_choice(keys, confirm);
                if enter {
                    if confirm {
                        if let Err(message) =
                            self.check_proposal_price(offered, offered_quantity, requested)
                        {
                            self.status = message;
                            return Screen::ConfirmProposal {
                                recipient,
                                offered,
                                offered_quantity,
                                requested,
                                confirm: false,
                            };
                        }
                        self.queued_intent = Some(PartyIntent::ProposeTrade {
                            recipient,
                            offered: TradeStack::new(offered, offered_quantity),
                            requested: requested
                                .map(|(item, quantity)| TradeStack::new(item, quantity)),
                        });
                        self.status = "Envoi de l’offre…".into();
                        return Screen::Root { cursor: 0 };
                    }
                    return Screen::RequestedItems {
                        recipient,
                        offered,
                        offered_quantity,
                        cursor: requested.map_or(0, |(item, _)| self.requested_index(item)),
                    };
                }
                Screen::ConfirmProposal {
                    recipient,
                    offered,
                    offered_quantity,
                    requested,
                    confirm,
                }
            }
            Screen::Offers { mut cursor } => {
                if self.navigate_page(keys) {
                    return Screen::Offers { cursor: 0 };
                }
                let offers = self.offers();
                step_cursor(&mut cursor, keys, offers.len());
                if enter && let Some(offer) = offers.get(cursor) {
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
            Screen::Inventory => {
                if self.navigate_page(keys) {
                    return Screen::Inventory;
                }
                Screen::Inventory
            }
            Screen::Equipment { mut cursor } => {
                if self.navigate_page(keys) {
                    return Screen::Equipment { cursor: 0 };
                }
                let choices = self.equipment_choices();
                step_cursor(&mut cursor, keys, choices.len());
                if enter && let Some((slot, item, _)) = choices.get(cursor) {
                    if self.can_act() {
                        self.queued_intent = Some(PartyIntent::SetEquipment {
                            slot: *slot,
                            item: *item,
                        });
                        self.status = "Modification de l’équipement…".into();
                        return Screen::Root { cursor: 0 };
                    }
                    self.status = "Vous êtes à terre. L’équipement est indisponible.".into();
                }
                Screen::Equipment { cursor }
            }
        }
    }

    fn back(&mut self) {
        let Some(screen) = self.screen.take() else {
            return;
        };
        self.screen = match screen {
            Screen::Root { .. } => None,
            Screen::Abilities { .. }
            | Screen::Rescue { .. }
            | Screen::Cancels { .. }
            | Screen::Recipients { .. }
            | Screen::Offers { .. }
            | Screen::Inventory
            | Screen::Equipment { .. } => Some(Screen::Root { cursor: 0 }),
            Screen::Targets { .. } => Some(Screen::Abilities { cursor: 0 }),
            Screen::ConfirmCast { ability, .. } => Some(Screen::Targets { ability, cursor: 0 }),
            Screen::ConfirmCancel { .. } => Some(Screen::Cancels { cursor: 0 }),
            Screen::OfferedItems { .. } => Some(Screen::Recipients { cursor: 0 }),
            Screen::OfferedQuantity { recipient, .. } => Some(Screen::OfferedItems {
                recipient,
                cursor: 0,
            }),
            Screen::RequestedItems {
                recipient,
                offered,
                offered_quantity,
                ..
            } => Some(Screen::OfferedQuantity {
                recipient,
                item: offered,
                quantity: offered_quantity,
            }),
            Screen::RequestedQuantity {
                recipient,
                offered,
                offered_quantity,
                item,
                ..
            } => Some(Screen::RequestedItems {
                recipient,
                offered,
                offered_quantity,
                cursor: self.requested_index(item),
            }),
            Screen::ConfirmProposal {
                recipient,
                offered,
                offered_quantity,
                requested,
                ..
            } => Some(Screen::RequestedItems {
                recipient,
                offered,
                offered_quantity,
                cursor: requested.map_or(0, |(item, _)| self.requested_index(item)),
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
            page_count(
                self.view.as_ref().map_or(0, |view| view.abilities_total),
                PARTY_ABILITY_PAGE,
            ),
            page_count(
                self.view.as_ref().map_or(0, |view| view.effects_total),
                PARTY_EFFECT_PAGE,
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
        let mut entries = vec![RootEntry::Ability];
        if self.can_act()
            && self
                .catalog
                .source
                .as_ref()
                .and_then(|document| document.party_combat_rules())
                .is_some_and(|rules| rules.rescue.is_some())
            && !self.rescue_targets().is_empty()
        {
            entries.push(RootEntry::Rescue);
        }
        if self.has_cancels() {
            entries.push(RootEntry::Cancel);
        }
        entries.push(RootEntry::Propose);
        if self.view.as_ref().is_some_and(|view| view.offers_total > 0) {
            entries.push(RootEntry::Offers);
        }
        entries.push(RootEntry::Inventory);
        if self
            .catalog
            .source
            .as_ref()
            .is_some_and(|document| document.items.iter().any(|item| item.equipment().is_some()))
        {
            entries.push(RootEntry::Equipment);
        }
        entries
    }

    fn equipment_choices(&self) -> Vec<(EquipmentSlot, Option<EntityId>, String)> {
        let Some(view) = &self.view else {
            return Vec::new();
        };
        let Some(document) = &self.catalog.source else {
            return Vec::new();
        };
        let mut choices = Vec::new();
        for (&slot, &item) in &view.equipped {
            choices.push((
                slot,
                None,
                format!("Retirer {} · {}", self.item_name(item), slot.label()),
            ));
        }
        for stack in &view.inventory {
            if let Some(gear) = document
                .item(stack.item)
                .and_then(forge_gameplay::ItemDefinition::equipment)
                && view.equipped.get(&gear.slot) != Some(&stack.item)
            {
                choices.push((
                    gear.slot,
                    Some(stack.item),
                    format!(
                        "Équiper {} · {}",
                        self.item_name(stack.item),
                        gear.slot.label()
                    ),
                ));
            }
        }
        choices
    }

    fn check_proposal_price(
        &self,
        offered: EntityId,
        quantity: u32,
        requested: Option<(EntityId, u32)>,
    ) -> Result<(), String> {
        let Some(document) = &self.catalog.source else {
            return Ok(());
        };
        let offered = TradeStack::new(offered, quantity);
        let payment = requested.map(|(item, quantity)| TradeStack::new(item, quantity));
        document
            .check_trade_price(offered, payment)
            .map_err(|_| "Le montant demandé ne correspond pas au prix du jeu.".to_owned())?;
        if let Some(requested) = payment {
            document
                .check_trade_price(requested, Some(offered))
                .map_err(|_| "Le montant offert ne correspond pas au prix du jeu.".to_owned())?;
        }
        Ok(())
    }

    fn has_cancels(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.pending_cast.is_some() || view.effects_total > 0)
    }

    #[must_use]
    fn viewer(&self) -> Option<EntityId> {
        self.view.as_ref().map(|view| view.viewer)
    }

    #[must_use]
    fn can_act(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.vitality > 0)
    }

    fn rescue_targets(&self) -> Vec<(EntityId, bool)> {
        self.view
            .as_ref()
            .map(|view| {
                view.actors
                    .iter()
                    .filter(|actor| {
                        actor.actor != view.viewer && actor.online && actor.vitality == 0
                    })
                    .filter_map(|actor| match actor.rescue {
                        Some(RescuePhase::Downed { .. }) => Some((actor.actor, false)),
                        Some(RescuePhase::Stabilized) => Some((actor.actor, true)),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn abilities(&self) -> Vec<EntityId> {
        self.view
            .as_ref()
            .map(|view| view.abilities.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|ability| self.catalog.abilities.contains_key(ability))
            .collect()
    }

    fn targets(&self, ability: EntityId) -> Vec<EntityId> {
        let Some(definition) = self.catalog.abilities.get(&ability) else {
            return Vec::new();
        };
        let Some(view) = &self.view else {
            return Vec::new();
        };
        let mut targets = Vec::new();
        if view.vitality > 0 {
            targets.push(view.viewer);
        }
        if definition.target == AbilityTarget::AnyLivingActor {
            let mut others = view
                .actors
                .iter()
                .filter(|actor| actor.actor != view.viewer && actor.vitality > 0)
                .map(|actor| actor.actor)
                .collect::<Vec<_>>();
            others.sort_by(|left, right| self.actor_name(*left).cmp(self.actor_name(*right)));
            targets.extend(others);
        }
        targets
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
        Some(stack.quantity.min(definition.max_stack).max(1))
    }

    fn requested_choices(&self) -> Vec<Option<EntityId>> {
        let mut items = self.catalog.items.iter().collect::<Vec<_>>();
        items.sort_by(|(_, left), (_, right)| left.name.cmp(&right.name));
        let mut choices = vec![None];
        choices.extend(items.iter().map(|(id, _)| Some(**id)));
        choices
    }

    fn requested_index(&self, item: EntityId) -> usize {
        self.requested_choices()
            .iter()
            .position(|choice| *choice == Some(item))
            .unwrap_or(0)
    }

    fn cancel_options(&self) -> Vec<EntityId> {
        let Some(view) = &self.view else {
            return Vec::new();
        };
        let mut options = Vec::new();
        if let Some(cast) = &view.pending_cast {
            options.push(cast.id);
        }
        options.extend(view.effects.iter().map(|effect| effect.instance));
        options
    }

    fn offers(&self) -> &[TradeOffer] {
        match &self.view {
            Some(view) => view.offers.as_slice(),
            None => &[],
        }
    }

    fn offer(&self, id: CommandId) -> Option<&TradeOffer> {
        self.offers().iter().find(|offer| offer.id == id)
    }

    fn roster(&self, actor: EntityId) -> Option<&PartyActor> {
        self.view
            .as_ref()?
            .actors
            .iter()
            .find(|entry| entry.actor == actor)
    }

    fn actor_name(&self, actor: EntityId) -> &str {
        if let Some(entry) = self.roster(actor) {
            return entry.name.as_str();
        }
        self.catalog
            .actors
            .get(&actor)
            .map_or("Compagnon", |definition| definition.name.as_str())
    }

    fn actor_label(&self, actor: EntityId) -> String {
        let name = self.actor_name(actor);
        let Some(entry) = self.roster(actor) else {
            return name.to_owned();
        };
        let duplicated = self.view.as_ref().is_some_and(|view| {
            view.actors
                .iter()
                .filter(|other| other.name == entry.name)
                .count()
                > 1
        });
        if duplicated {
            format!("{name} · joueur {}", entry.slot)
        } else {
            name.to_owned()
        }
    }

    fn actor_max(&self, actor: EntityId) -> u32 {
        if let Some(entry) = self.roster(actor) {
            return entry.max_vitality;
        }
        self.catalog
            .actors
            .get(&actor)
            .map_or(0, |definition| definition.max_vitality)
    }

    fn actor_vitality(&self, actor: EntityId) -> u32 {
        self.view
            .as_ref()
            .and_then(|view| view.actors.iter().find(|entry| entry.actor == actor))
            .map_or(0, |entry| entry.vitality)
    }

    fn item_name(&self, item: EntityId) -> &str {
        self.catalog
            .items
            .get(&item)
            .map_or("Objet", |definition| definition.name.as_str())
    }

    fn ability_name(&self, ability: EntityId) -> &str {
        self.catalog
            .abilities
            .get(&ability)
            .map_or("Capacité", |definition| definition.name.as_str())
    }

    fn effect_name(&self, effect: EntityId) -> &str {
        self.catalog
            .effects
            .get(&effect)
            .map_or("Effet", |name| name.as_str())
    }

    fn stack_label(&self, stack: &TradeStack) -> String {
        format!("{} ×{}", self.item_name(stack.item), stack.quantity)
    }

    fn cancel_label(&self, instance: EntityId) -> String {
        let Some(view) = &self.view else {
            return "Effet".into();
        };
        if let Some(cast) = &view.pending_cast
            && cast.id == instance
        {
            return format!(
                "Incantation : {} sur {}",
                self.ability_name(cast.ability),
                self.actor_label(cast.target)
            );
        }
        if let Some(effect) = view
            .effects
            .iter()
            .find(|effect| effect.instance == instance)
        {
            return format!("Effet : {} sur vous", self.effect_name(effect.effect));
        }
        "Effet".into()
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

    fn ability_label(&self, ability: EntityId) -> String {
        let Some(definition) = self.catalog.abilities.get(&ability) else {
            return "Capacité".into();
        };
        let target = if definition.target == AbilityTarget::SelfOnly {
            "soi-même"
        } else {
            "un allié vivant"
        };
        let mut label = format!(
            "{} · {} · {} endurance",
            definition.name, target, definition.stamina_cost
        );
        for cost in &definition.item_costs {
            let _ = write!(label, " · {} {}", cost.quantity, self.item_name(cost.item));
        }
        label
    }

    fn target_label(&self, target: EntityId) -> String {
        if self.viewer() == Some(target) {
            return format!(
                "Soi-même · {}/{}",
                self.actor_vitality(target),
                self.actor_max(target)
            );
        }
        format!(
            "{} · {}/{}",
            self.actor_label(target),
            self.actor_vitality(target),
            self.actor_max(target)
        )
    }

    fn target_subject(&self, target: EntityId) -> String {
        if self.viewer() == Some(target) {
            "vous".into()
        } else {
            self.actor_label(target)
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Each screen has one compact French rendering kept beside its keyboard transitions."
    )]
    fn display(&self) -> (String, String, String) {
        let Some(screen) = &self.screen else {
            return (String::new(), String::new(), String::new());
        };
        let mut body = String::new();
        let (context, controls) = match screen {
            Screen::Root { cursor } => {
                if let Some(view) = &self.view {
                    let _ = writeln!(
                        body,
                        "{} · Vitalité {}/{} · {}",
                        self.actor_label(view.viewer),
                        view.vitality,
                        self.actor_max(view.viewer),
                        types_label(view.inventory_total)
                    );
                    if let Some(cast) = &view.pending_cast {
                        let _ = writeln!(
                            body,
                            "Incantation en cours : {} sur {}",
                            self.ability_name(cast.ability),
                            self.actor_label(cast.target)
                        );
                    }
                    if view.offers_total > 0 {
                        let _ = writeln!(body, "Offres ouvertes : {}", view.offers_total);
                    }
                } else {
                    body.push_str("État d’équipe en attente…\n");
                }
                body.push('\n');
                for (index, entry) in self.root_entries().iter().enumerate() {
                    let label = match entry {
                        RootEntry::Rescue => "Porter secours".to_owned(),
                        RootEntry::Ability => "Lancer une capacité".to_owned(),
                        RootEntry::Cancel => "Annuler une incantation ou un effet".to_owned(),
                        RootEntry::Propose => "Proposer un échange".to_owned(),
                        RootEntry::Offers => format!(
                            "Offres reçues ou envoyées ({})",
                            self.view.as_ref().map_or(0, |view| view.offers_total)
                        ),
                        RootEntry::Inventory => "Inventaire et vitalité".to_owned(),
                        RootEntry::Equipment => "Équipement".to_owned(),
                    };
                    push_choice(&mut body, *cursor == index, &label);
                }
                ("", "Haut/Bas Choisir · Entrée Ouvrir · Échap Fermer")
            }
            Screen::Rescue { cursor } => {
                for (index, (actor, raise)) in self.rescue_targets().iter().enumerate() {
                    let label = if *raise { "Relever" } else { "Stabiliser" };
                    push_choice(
                        &mut body,
                        *cursor == index,
                        &format!("{} {}", label, self.actor_label(*actor)),
                    );
                }
                (
                    " · Secours",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::Abilities { cursor } => {
                let abilities = self.abilities();
                let total = self.view.as_ref().map_or(0, |view| view.abilities_total);
                if abilities.is_empty() {
                    body.push_str("Aucune capacité acquise.\n");
                } else {
                    if total > u32::try_from(PARTY_ABILITY_PAGE).unwrap_or(u32::MAX) {
                        let _ = writeln!(
                            body,
                            "Capacités · {}",
                            page_label(self.page, total, PARTY_ABILITY_PAGE)
                        );
                    }
                    let (start, end) = window(*cursor, abilities.len(), CHOICE_WINDOW);
                    for (index, ability) in
                        abilities.iter().enumerate().skip(start).take(end - start)
                    {
                        push_choice(&mut body, *cursor == index, &self.ability_label(*ability));
                    }
                }
                (
                    " · Capacités",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::Targets { ability, cursor } => {
                let targets = self.targets(*ability);
                let _ = writeln!(body, "{} — cible", self.ability_name(*ability));
                for (index, target) in targets.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, &self.target_label(*target));
                }
                if targets.is_empty() {
                    body.push_str("Aucune cible autorisée.\n");
                }
                (
                    " · Cible",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::ConfirmCast {
                ability,
                target,
                confirm,
            } => {
                let _ = writeln!(
                    body,
                    "Lancer {} sur {} ?\nCible : {}\n",
                    self.ability_name(*ability),
                    self.target_subject(*target),
                    self.target_label(*target)
                );
                push_confirm(&mut body, *confirm);
                (
                    " · Confirmation",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::Cancels { cursor } => {
                let options = self.cancel_options();
                if options.is_empty() {
                    body.push_str("Aucune incantation ni effet à annuler.\n");
                } else {
                    let total = self.view.as_ref().map_or(0, |view| {
                        view.effects_total
                            .saturating_add(u32::from(view.pending_cast.is_some()))
                    });
                    let _ = writeln!(
                        body,
                        "Annulations · {}",
                        page_label(self.page, total, PARTY_EFFECT_PAGE)
                    );
                    for (index, instance) in options.iter().enumerate() {
                        push_choice(&mut body, *cursor == index, &self.cancel_label(*instance));
                    }
                }
                (
                    " · Annulations",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::ConfirmCancel { instance, confirm } => {
                let cast = self
                    .view
                    .as_ref()
                    .and_then(|view| view.pending_cast.as_ref())
                    .is_some_and(|cast| cast.id == *instance);
                let _ = writeln!(body, "Annuler {} ?\n", self.cancel_label(*instance));
                body.push_str(if cast {
                    "L’incantation sera interrompue sans coût ni effet.\n\n"
                } else {
                    "Cet effet prendra fin immédiatement.\n\n"
                });
                push_confirm(&mut body, *confirm);
                (
                    " · Confirmation",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::Recipients { cursor } => {
                let recipients = self.recipients();
                body.push_str("Proposer un échange à\n");
                for (index, recipient) in recipients.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, &self.target_label(*recipient));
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
                        "Objet offert · {} · {}",
                        page_label(self.page, total, PARTY_INVENTORY_PAGE),
                        types_label(total)
                    );
                } else {
                    let _ = writeln!(body, "Objet offert · {}", types_label(total));
                }
                for (index, stack) in stacks.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, &self.stack_label(stack));
                }
                if stacks.is_empty() {
                    body.push_str("Inventaire vide sur cette page.\n");
                }
                (
                    " · Objet offert",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::OfferedQuantity { item, quantity, .. } => {
                let stock = self
                    .view
                    .as_ref()
                    .and_then(|view| view.inventory.iter().find(|stack| stack.item == *item))
                    .map_or(0, |stack| stack.quantity);
                let _ = writeln!(
                    body,
                    "{} · {} en stock\n\nQuantité offerte : {}",
                    self.item_name(*item),
                    stock,
                    quantity
                );
                (
                    " · Quantité offerte",
                    "Haut/Bas ou Gauche/Droite ±1 · Page préc./suiv. ±10 · Entrée Valider · Échap Retour",
                )
            }
            Screen::RequestedItems {
                offered,
                offered_quantity,
                cursor,
                ..
            } => {
                let choices = self.requested_choices();
                let _ = writeln!(
                    body,
                    "Vous offrez {} ×{}\n",
                    self.item_name(*offered),
                    offered_quantity
                );
                let (start, end) = window(*cursor, choices.len(), CHOICE_WINDOW);
                if start > 0 || end < choices.len() {
                    let _ = writeln!(body, "Demande · {}/{}", cursor + 1, choices.len());
                }
                for (index, choice) in choices.iter().enumerate().skip(start).take(end - start) {
                    let label = choice.map_or_else(
                        || "Aucune demande (don)".to_owned(),
                        |item| self.item_name(item).to_owned(),
                    );
                    push_choice(&mut body, *cursor == index, &label);
                }
                (
                    " · Demande",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::RequestedQuantity {
                offered,
                offered_quantity,
                item,
                quantity,
                ..
            } => {
                let maximum = self
                    .catalog
                    .items
                    .get(item)
                    .map_or(1, |definition| definition.max_stack);
                let _ = writeln!(
                    body,
                    "Vous offrez {} ×{}\n\n{} · maximum {}\nQuantité demandée : {}",
                    self.item_name(*offered),
                    offered_quantity,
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
                offered_quantity,
                requested,
                confirm,
            } => {
                let _ = writeln!(
                    body,
                    "Proposer à {}\nVous offrez : {} ×{}",
                    self.actor_label(*recipient),
                    self.item_name(*offered),
                    offered_quantity
                );
                match requested {
                    Some((item, quantity)) => {
                        let _ = writeln!(
                            body,
                            "Vous demandez : {} ×{quantity}",
                            self.item_name(*item)
                        );
                    }
                    None => body.push_str("Vous ne demandez rien.\n"),
                }
                if let Some(price) = self
                    .catalog
                    .source
                    .as_ref()
                    .and_then(|document| document.item(*offered))
                    .and_then(forge_gameplay::ItemDefinition::unit_price)
                {
                    match price.quantity.checked_mul(*offered_quantity) {
                        Some(total) => {
                            let _ = writeln!(
                                body,
                                "Prix du jeu : {} ×{total}",
                                self.item_name(price.item)
                            );
                        }
                        None => body.push_str("Prix hors limite.\n"),
                    }
                }
                if let Some((item, quantity)) = requested
                    && let Some(price) = self
                        .catalog
                        .source
                        .as_ref()
                        .and_then(|document| document.item(*item))
                        .and_then(forge_gameplay::ItemDefinition::unit_price)
                {
                    match price.quantity.checked_mul(*quantity) {
                        Some(total) => {
                            let _ = writeln!(
                                body,
                                "Prix demandé par le jeu : {} ×{total}",
                                self.item_name(price.item)
                            );
                        }
                        None => body.push_str("Prix hors limite.\n"),
                    }
                }
                if let Err(message) =
                    self.check_proposal_price(*offered, *offered_quantity, *requested)
                {
                    let _ = writeln!(body, "{message}");
                }
                body.push('\n');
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
                        "Offres ouvertes · {} · {}",
                        page_label(self.page, total, PARTY_OFFER_PAGE),
                        total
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
                let Some(offer) = self.offer(*offer) else {
                    return (
                        "Coopération · Offres".into(),
                        "Cette offre n’est plus ouverte.\n".into(),
                        "Échap Retour".into(),
                    );
                };
                if *accept {
                    let _ = writeln!(
                        body,
                        "Accepter l’offre de {} ?\nVous recevez : {}",
                        self.actor_label(offer.sender),
                        self.stack_label(&offer.offered)
                    );
                    match offer.requested {
                        Some(requested) => {
                            let _ =
                                writeln!(body, "Vous donnez : {}", self.stack_label(&requested));
                        }
                        None => body.push_str("Vous ne donnez rien.\n"),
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
                            let _ = writeln!(body, "Demande : {}", self.stack_label(&requested));
                        }
                        None => body.push_str("Demande : aucune.\n"),
                    }
                    body.push_str("Aucun objet n’est déplacé.\n");
                }
                body.push('\n');
                push_confirm(&mut body, *confirm);
                (
                    " · Confirmation",
                    "Haut/Bas Choisir · Entrée Valider · Échap Retour",
                )
            }
            Screen::Equipment { cursor } => {
                let choices = self.equipment_choices();
                body.push_str("Équipement confirmé\n");
                for (index, (_, _, label)) in choices.iter().enumerate() {
                    push_choice(&mut body, *cursor == index, label);
                }
                if choices.is_empty() {
                    body.push_str("Aucun équipement sur cette page.\n");
                }
                (
                    " · Équipement",
                    "Haut/Bas Choisir · Page préc./suiv. · Entrée Valider · Échap Retour",
                )
            }
            Screen::Inventory => {
                let total = self.view.as_ref().map_or(0, |view| view.inventory_total);
                if total > u32::try_from(PARTY_INVENTORY_PAGE).unwrap_or(u32::MAX) {
                    let _ = writeln!(
                        body,
                        "Inventaire · {} · {}",
                        page_label(self.page, total, PARTY_INVENTORY_PAGE),
                        types_label(total)
                    );
                } else {
                    let _ = writeln!(body, "Inventaire · {}", types_label(total));
                }
                if let Some(view) = &self.view {
                    for stack in &view.inventory {
                        let _ = writeln!(body, "  {}", self.stack_label(stack));
                    }
                    if view.inventory.is_empty() {
                        body.push_str("Inventaire vide.\n");
                    }
                    let _ = writeln!(
                        body,
                        "\nVitalité {}/{}",
                        view.vitality,
                        self.actor_max(view.viewer)
                    );
                } else {
                    body.push_str("État d’équipe en attente…\n");
                }
                (" · Inventaire", "Page préc./suiv. Pages · Échap Retour")
            }
        };
        if !self.status.is_empty() {
            if !body.ends_with('\n') && !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&self.status);
        }
        let title = if context.is_empty() {
            "Coopération".to_owned()
        } else {
            format!("Coopération{context}")
        };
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

fn types_label(total: u32) -> String {
    if total == 1 {
        "1 type d’objet".into()
    } else {
        format!("{total} types d’objets")
    }
}

fn step_cursor(cursor: &mut usize, keys: &ButtonInput<KeyCode>, len: usize) {
    if len == 0 {
        *cursor = 0;
        return;
    }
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

fn window(cursor: usize, len: usize, size: usize) -> (usize, usize) {
    if len <= size {
        return (0, len);
    }
    let half = size / 2;
    let start = cursor.saturating_sub(half).min(len - size);
    (start, start + size)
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

pub(super) fn render_party(
    client: Res<Client>,
    mut menu: Query<&mut Visibility, With<PartyPanel>>,
    mut labels: Query<(&PartyLine, &mut Text)>,
) {
    let Ok(mut visibility) = menu.single_mut() else {
        return;
    };
    if !client.party.is_open() {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    let (title, body, controls) = client.party.display();
    for (line, mut label) in &mut labels {
        let value = match line {
            PartyLine::Title => &title,
            PartyLine::Body => &body,
            PartyLine::Controls => &controls,
        };
        if &label.0 != value {
            label.0.clone_from(value);
        }
    }
    if *visibility != Visibility::Visible {
        *visibility = Visibility::Visible;
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::party_wire::{
        PartyAbilityDefinition, PartyActor, PartyActorDefinition, PartyItemDefinition,
    };
    use super::*;

    fn id(name: &str) -> EntityId {
        EntityId::deterministic(name)
    }

    #[test]
    fn equipment_menu_and_price_preview_use_the_admitted_module_rules() {
        use forge_core::{AreaId, ModuleId};
        use forge_gameplay::{EquipmentDefinition, ItemDefinition, ItemRules};
        let token = id("token");
        let coin = id("coin");
        let mut document: GameplayDocument = serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1, "module_id":ModuleId::deterministic("party/menu"), "area_id":AreaId::deterministic("party/menu"), "player":id("viewer"),
            "profile":{"id":"party.menu","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,"attack_damage":1,"attack_stamina_cost":1,"max_stamina":10,"max_action_receipts":64,"max_events_per_tick":64},
            "actors":[], "items":[], "objects":[], "places":[], "dialogues":[], "quests":[]
        })).unwrap();
        document.items = vec![
            ItemDefinition {
                id: token,
                name: "Lame".into(),
                max_stack: 10,
                rules: Some(ItemRules {
                    version: 1,
                    equipment: Some(EquipmentDefinition {
                        slot: EquipmentSlot::Hand,
                        attack_protection_bonus: 4,
                        required_ability: None,
                    }),
                    unit_price: Some(TradeStack::new(coin, 3)),
                }),
            },
            ItemDefinition {
                id: coin,
                name: "Pièce".into(),
                max_stack: 100,
                rules: None,
            },
        ];
        let mut catalog = catalog();
        catalog.source = Some(document);
        let mut actions = PartyActions::from_catalog(catalog);
        actions.view = Some(view());
        assert!(actions.root_entries().contains(&RootEntry::Equipment));
        let choices = actions.equipment_choices();
        assert_eq!(choices[0].0, EquipmentSlot::Hand);
        assert_eq!(choices[0].1, Some(token));
        assert!(
            actions
                .check_proposal_price(token, 2, Some((coin, 6)))
                .is_ok()
        );
        assert!(
            actions
                .check_proposal_price(token, 2, Some((coin, 5)))
                .is_err()
        );
        let mut keys = new_keys();
        keys.press(KeyCode::Enter);
        actions.handle(Screen::Equipment { cursor: 0 }, &keys);
        assert!(
            matches!(actions.queued_intent, Some(PartyIntent::SetEquipment { slot: EquipmentSlot::Hand, item: Some(item) }) if item == token)
        );
        actions
            .view
            .as_mut()
            .unwrap()
            .equipped
            .insert(EquipmentSlot::Hand, token);
        assert!(
            actions
                .equipment_choices()
                .iter()
                .any(|(slot, item, _)| *slot == EquipmentSlot::Hand && item.is_none())
        );
    }

    fn new_keys() -> ButtonInput<KeyCode> {
        ButtonInput::default()
    }

    #[test]
    fn rescue_choices_follow_confirmed_phase() {
        let mut actions = PartyActions::from_catalog(catalog());
        let mut state = view();
        let fallen = state
            .actors
            .iter_mut()
            .find(|actor| actor.actor == id("fallen"))
            .unwrap();
        fallen.rescue = Some(RescuePhase::Downed { deadline_ns: 100 });
        actions.view = Some(state);
        assert_eq!(actions.rescue_targets(), vec![(id("fallen"), false)]);
        actions
            .view
            .as_mut()
            .unwrap()
            .actors
            .iter_mut()
            .find(|actor| actor.actor == id("fallen"))
            .unwrap()
            .rescue = Some(RescuePhase::Stabilized);
        assert_eq!(actions.rescue_targets(), vec![(id("fallen"), true)]);
        actions
            .view
            .as_mut()
            .unwrap()
            .actors
            .iter_mut()
            .find(|actor| actor.actor == id("fallen"))
            .unwrap()
            .rescue = Some(RescuePhase::Dead);
        assert!(actions.rescue_targets().is_empty());
    }

    fn catalog() -> PartyCatalog {
        let mut catalog = PartyCatalog::default();
        for name in ["viewer", "guest", "fallen"] {
            catalog.actors.insert(
                id(name),
                PartyActorDefinition {
                    name: name.into(),
                    max_vitality: 10,
                },
            );
        }
        catalog.items.insert(
            id("token"),
            PartyItemDefinition {
                name: "Jeton".into(),
                max_stack: 9,
            },
        );
        catalog.items.insert(
            id("coin"),
            PartyItemDefinition {
                name: "Pièce".into(),
                max_stack: 99,
            },
        );
        catalog.effects.insert(id("ward"), "Protection".into());
        catalog.abilities.insert(
            id("heal"),
            PartyAbilityDefinition {
                name: "Soin".into(),
                target: AbilityTarget::AnyLivingActor,
                stamina_cost: 4,
                item_costs: Vec::new(),
            },
        );
        catalog
    }

    fn view() -> PartyView {
        PartyView {
            viewer: id("viewer"),
            revision: 4,
            page: 0,
            vitality: 8,
            inventory: vec![TradeStack::new(id("token"), 2)],
            inventory_total: 1,
            equipped: std::collections::BTreeMap::new(),
            actors: vec![
                PartyActor {
                    actor: id("viewer"),
                    slot: 1,
                    online: true,
                    name: "Voyageur".into(),
                    max_vitality: 10,
                    vitality: 8,
                    rescue: None,
                },
                PartyActor {
                    actor: id("guest"),
                    slot: 2,
                    online: true,
                    name: "Aube".into(),
                    max_vitality: 10,
                    vitality: 5,
                    rescue: None,
                },
                PartyActor {
                    actor: id("fallen"),
                    slot: 3,
                    online: true,
                    name: "Brume".into(),
                    max_vitality: 10,
                    vitality: 0,
                    rescue: None,
                },
            ],
            offers: Vec::new(),
            offers_total: 0,
            abilities: vec![id("heal")],
            abilities_total: 1,
            effects: Vec::new(),
            effects_total: 0,
            pending_cast: None,
        }
    }

    fn actions() -> PartyActions {
        let mut actions = PartyActions::from_catalog(catalog());
        actions.view = Some(view());
        actions
    }

    #[test]
    fn exchange_notice_distinguishes_the_recipient_and_clears_after_settlement() {
        let mut actions = actions();
        let reply = |view| PartyReply {
            sequence: 0,
            outcome: None,
            view,
        };
        let mut pending = view();
        pending.offers = vec![TradeOffer {
            id: CommandId::deterministic("market-offer"),
            sender: id("viewer"),
            recipient: id("guest"),
            offered: TradeStack::new(id("token"), 1),
            requested: Some(TradeStack::new(id("coin"), 4)),
        }];
        pending.offers_total = 1;
        pending.revision += 1;
        actions.receive(reply(pending.clone())).unwrap();
        assert_eq!(
            actions.exchange_notice(),
            Some("Offre envoyée. En attente de réponse.")
        );
        pending.offers[0].sender = id("guest");
        pending.offers[0].recipient = id("viewer");
        pending.revision += 1;
        actions.receive(reply(pending.clone())).unwrap();
        assert_eq!(
            actions.exchange_notice(),
            Some("Une offre d’échange attend votre réponse.")
        );
        actions.open();
        assert_eq!(actions.exchange_notice(), None);
        actions.screen = None;
        let mut settled = view();
        settled.revision = pending.revision + 1;
        actions.receive(reply(settled)).unwrap();
        actions.receive(reply(pending)).unwrap();
        assert_eq!(actions.exchange_notice(), None);
    }

    #[test]
    fn root_entries_follow_confirmed_state() {
        let mut actions = actions();
        assert_eq!(
            actions.root_entries(),
            vec![RootEntry::Ability, RootEntry::Propose, RootEntry::Inventory]
        );
        actions.view.as_mut().expect("view").offers_total = 2;
        actions.view.as_mut().expect("view").effects_total = 1;
        assert_eq!(
            actions.root_entries(),
            vec![
                RootEntry::Ability,
                RootEntry::Cancel,
                RootEntry::Propose,
                RootEntry::Offers,
                RootEntry::Inventory
            ]
        );
    }

    #[test]
    fn recipients_exclude_self_and_the_fallen() {
        let actions = actions();
        assert_eq!(actions.recipients(), vec![id("guest")]);
    }

    #[test]
    fn a_dead_viewer_cannot_act() {
        let mut actions = actions();
        let view = actions.view.as_mut().expect("view");
        view.vitality = 0;
        view.actors[0].vitality = 0;
        assert!(!actions.can_act());
    }

    #[test]
    fn duplicate_names_are_disambiguated_by_slot() {
        let mut actions = actions();
        actions.view.as_mut().expect("view").actors[1].name = "Voyageur".into();
        assert_eq!(
            actions.actor_label(id("viewer")).as_str(),
            "Voyageur · joueur 1"
        );
        assert_eq!(
            actions.actor_label(id("guest")).as_str(),
            "Voyageur · joueur 2"
        );
    }

    #[test]
    fn requested_choices_start_with_a_gift() {
        let actions = actions();
        let choices = actions.requested_choices();
        assert_eq!(choices.first(), Some(&None));
        assert!(choices.contains(&Some(id("coin"))));
        assert!(choices.contains(&Some(id("token"))));
    }

    #[test]
    fn quantities_stay_positive_and_bounded() {
        assert_eq!(quantity_keys(&new_keys(), 1, 9), 1);
        let mut keys = new_keys();
        keys.press(KeyCode::ArrowUp);
        assert_eq!(quantity_keys(&keys, 9, 9), 9);
        let mut keys = new_keys();
        keys.press(KeyCode::ArrowDown);
        assert_eq!(quantity_keys(&keys, 1, 9), 1);
        let mut keys = new_keys();
        keys.press(KeyCode::PageUp);
        assert_eq!(quantity_keys(&keys, 1, 30), 11);
    }

    #[test]
    fn display_names_objects_and_never_exposes_ids() {
        let mut actions = actions();
        actions.screen = Some(Screen::Root { cursor: 0 });
        let (title, body, _) = actions.display();
        assert_eq!(title, "Coopération");
        assert!(body.contains("Vitalité 8/10"));
        assert!(body.contains("Proposer un échange"));
        assert!(!body.contains(&id("viewer").to_string()));
        actions.screen = Some(Screen::Inventory);
        let (_, body, controls) = actions.display();
        assert!(body.contains("Jeton ×2"));
        assert!(controls.contains("Page préc./suiv."));
    }

    #[test]
    fn a_request_is_formed_once_then_waits_for_the_reply() {
        let mut actions = actions();
        actions.open();
        let first = actions.take_request(3).expect("initial view request");
        assert_eq!(first.page, 0);
        assert!(first.intent.is_none());
        assert!(actions.take_request(4).is_none());
    }

    #[test]
    fn a_confirmed_intent_is_queued_for_the_next_request() {
        let mut actions = actions();
        actions.open();
        actions.queued_intent = Some(PartyIntent::CancelEffect {
            instance: id("ward-instance"),
        });
        let request = actions.take_request(9).expect("intent request");
        assert_eq!(request.sequence, 9);
        assert_eq!(
            request.intent,
            Some(PartyIntent::CancelEffect {
                instance: id("ward-instance")
            })
        );
        assert!(actions.take_request(10).is_none());
    }

    #[test]
    fn incomplete_replies_are_rejected() {
        let mut actions = actions();
        let mut view = view();
        view.inventory_total = 13;
        let reply = PartyReply {
            sequence: 2,
            outcome: None,
            view,
        };
        assert!(actions.receive(reply).is_err());
        assert!(actions.view.is_some());
    }
}
