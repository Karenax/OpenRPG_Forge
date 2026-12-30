//! Offers are built from the current bag and the module's actual terms.
//! Only a confirmation is a gameplay command. An offer never commits a transfer.
use super::{EntityId, GameAction, GameSession, Intent, Sheet, distance_squared, item_name};
use forge_gameplay::{ActorRole, TradeStack};
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct Draft {
    recipient: Option<EntityId>,
    item: Option<EntityId>,
    quantity: u32,
    requested: Option<EntityId>,
    price: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_gameplay) enum Choose {
    Recipient(EntityId),
    Item(EntityId),
    Units(u32),
    Payment(Option<EntityId>),
    Price(u32),
    Reset,
}

impl Draft {
    pub fn edit(&mut self, choice: Choose) {
        match choice {
            Choose::Recipient(id) => {
                *self = Self {
                    recipient: Some(id),
                    ..Self::default()
                };
            }
            Choose::Item(id) => {
                self.item = Some(id);
                self.quantity = 1;
                self.requested = None;
                self.price = 1;
            }
            Choose::Units(n) => self.quantity = n,
            Choose::Payment(id) => {
                self.requested = id;
                self.price = 1;
            }
            Choose::Price(n) => self.price = n,
            Choose::Reset => *self = Self::default(),
        }
    }

    fn recipient(&self, session: &GameSession) -> Option<EntityId> {
        let id = self.recipient?;
        let doc = session.document();
        let state = session.state();
        let receiver = state.actors.get(&id)?;
        let sender = state.actors.get(&doc.player)?;
        (id != doc.player
            && doc.actor(id)?.role == ActorRole::Player
            && receiver.active
            && receiver.vitality > 0
            && sender.active
            && sender.vitality > 0
            && distance_squared(receiver.position, sender.position)
                <= doc.profile.interaction_range_m.powi(2))
        .then_some(id)
    }

    pub fn offer(&self, session: &GameSession) -> Option<(String, GameAction)> {
        let doc = session.document();
        let recipient = self.recipient(session)?;
        let item = doc.item(self.item?)?;
        let offered = TradeStack::new(item.id, self.quantity);
        if self.quantity
            > *session
                .state()
                .actors
                .get(&doc.player)?
                .inventory
                .get(&item.id)?
        {
            return None;
        }
        offered.validate(doc).ok()?;
        let requested = if let Some(rate) = item.unit_price() {
            Some(TradeStack::new(
                rate.item,
                rate.quantity.checked_mul(self.quantity)?,
            ))
        } else {
            self.requested.map(|key| TradeStack::new(key, self.price))
        };
        doc.check_trade_price(offered, requested).ok()?;
        let terms = if let Some(cost) = requested {
            if cost.item == offered.item {
                return None;
            }
            cost.validate(doc).ok()?;
            doc.check_trade_price(cost, Some(offered)).ok()?;
            format!(
                "contre {} × {}",
                cost.quantity,
                item_name(session, cost.item)
            )
        } else {
            "en don".to_owned()
        };
        Some((
            format!(
                "Proposer {} × {} à {} {terms}",
                offered.quantity,
                item.name,
                doc.actor(recipient)?.name
            ),
            GameAction::ProposeTrade {
                recipient,
                offered,
                requested,
            },
        ))
    }

    pub fn project(&self, session: &GameSession, sheet: &mut Sheet) {
        let doc = session.document();
        let state = session.state();
        let bag = &state.actors[&doc.player].inventory;
        let mut rows = Vec::new();
        if self.recipient.is_some() {
            rows.push(("Recommencer l’offre".to_string(), Choose::Reset));
        }
        if let Some(person) = self.recipient(session).and_then(|id| doc.actor(id)) {
            let _ = writeln!(sheet.text, "\nDestinataire   ·   {}", person.name);
            if let Some(item) = self
                .item
                .and_then(|id| doc.item(id))
                .filter(|item| bag.contains_key(&item.id))
            {
                let available = bag[&item.id].min(item.max_stack);
                let _ = writeln!(
                    sheet.text,
                    "{}   × {} / {}",
                    item.name, self.quantity, available
                );
                quantities(&mut rows, self.quantity, available, false);
                if let Some(rate) = item.unit_price() {
                    let _ = writeln!(
                        sheet.text,
                        "Prix imposé   ·   {} × {} par unité",
                        rate.quantity,
                        item_name(session, rate.item)
                    );
                } else {
                    rows.push(("Donner sans contrepartie".to_owned(), Choose::Payment(None)));
                    for other in doc.items.iter().filter(|o| o.id != item.id) {
                        rows.push((
                            format!("Demander {}", other.name),
                            Choose::Payment(Some(other.id)),
                        ));
                    }
                    if let Some(cost) = self.requested.and_then(|id| doc.item(id)) {
                        let _ = writeln!(
                            sheet.text,
                            "En échange   ·   {} × {}",
                            self.price, cost.name
                        );
                        quantities(&mut rows, self.price, cost.max_stack, true);
                    }
                }
                if self.offer(session).is_none() {
                    sheet.text.push_str("Revoyez le prix ou la quantité.\n");
                }
            } else {
                for (&id, n) in bag {
                    rows.push((
                        format!("Proposer {}   ·   {n} en réserve", item_name(session, id)),
                        Choose::Item(id),
                    ));
                }
            }
        } else {
            for player in doc
                .actors
                .iter()
                .filter(|p| p.role == ActorRole::Player && p.id != doc.player)
            {
                let draft = Self {
                    recipient: Some(player.id),
                    ..Self::default()
                };
                if draft.recipient(session).is_some() {
                    rows.push((
                        format!("Échanger avec {}", player.name),
                        Choose::Recipient(player.id),
                    ));
                }
            }
            if rows.is_empty() {
                sheet
                    .text
                    .push_str("\nApprochez un autre joueur pour proposer un échange.");
            }
        }
        sheet.choices.extend(
            rows.into_iter()
                .map(|(text, choice)| (text, Intent::Offer(choice))),
        );
    }
}

fn quantities(rows: &mut Vec<(String, Choose)>, n: u32, limit: u32, price: bool) {
    let label = if price { "Contrepartie" } else { "Quantité" };
    let mut values = vec![1, n.saturating_sub(1), n.saturating_add(1), limit];
    values.sort_unstable();
    values.dedup();
    for value in values
        .into_iter()
        .filter(|v| *v != n && *v > 0 && *v <= limit)
    {
        rows.push((
            format!("{label}   ·   {value}"),
            if price {
                Choose::Price(value)
            } else {
                Choose::Units(value)
            },
        ));
    }
}
