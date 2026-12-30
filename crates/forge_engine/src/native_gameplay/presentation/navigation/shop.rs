use super::{EntityId, GameAction, GameSession, GameView, Intent, Navigation, Sheet, item_name};
use forge_gameplay::{EquipmentSlot, ItemDefinition, ShopDirection, ShopQuote};
use std::fmt::Write as _;

const CATEGORIES: [&str; 5] = ["Tout", "Armes", "Armures", "Potions", "Divers"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_gameplay) enum Change {
    Filter(usize, usize),
    Sort(usize),
    Page(usize, usize),
    Select(EntityId, ShopQuote),
    Cancel,
}

#[derive(Default)]
pub(super) struct Catalog {
    category: [usize; 2],
    by_price: [bool; 2],
    page: [usize; 2],
    proposal: Option<(EntityId, ShopQuote)>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub(in crate::native_gameplay::presentation) struct Grid {
    pub title: String,
    pub filters: Vec<(String, Intent)>,
    pub cells: Vec<(String, Intent)>,
}

impl Catalog {
    pub fn edit(&mut self, change: Change) {
        self.proposal = None;
        match change {
            Change::Filter(side, value) => {
                self.category[side] = value;
                self.page[side] = 0;
            }
            Change::Sort(side) => {
                self.by_price[side] = !self.by_price[side];
                self.page[side] = 0;
            }
            Change::Page(side, index) => self.page[side] = index,
            Change::Select(vendor, quote) => self.proposal = Some((vendor, quote)),
            Change::Cancel => {}
        }
    }
}

fn category(session: &GameSession, id: EntityId) -> usize {
    let doc = session.document();
    if doc
        .simulation
        .as_ref()
        .and_then(|s| s.workshop.as_ref())
        .is_some_and(|w| w.potions.contains_key(&id))
    {
        return 3;
    }
    match doc
        .item(id)
        .and_then(ItemDefinition::equipment)
        .map(|g| g.slot)
    {
        Some(EquipmentSlot::Hand) => 1,
        Some(EquipmentSlot::Head | EquipmentSlot::Body) => 2,
        _ => 4,
    }
}

pub(super) fn project(
    session: &GameSession,
    nav: &mut Navigation,
    sheet: &mut Sheet,
    view: &GameView,
) {
    let quantity = nav.lot.max(1);
    let deals = std::mem::take(&mut sheet.actions);
    let _ = writeln!(sheet.text, "Quantité par échange   ·   {quantity}");
    proposal(session, &mut nav.catalog, sheet, view, &deals);
    for n in super::BTreeSet::from([
        1,
        quantity.saturating_sub(1).max(1),
        quantity + 1,
        quantity + 10,
    ]) {
        if n != quantity && n <= 999 {
            sheet.choices.push((format!("Choisir {n}"), Intent::Lot(n)));
        }
    }
    for side in 0..2 {
        sheet
            .grids
            .push(grid(session, &mut nav.catalog, view, &deals, side));
    }
}

fn proposal(
    session: &GameSession,
    catalog: &mut Catalog,
    sheet: &mut Sheet,
    view: &GameView,
    deals: &[usize],
) {
    let Some((id, deal)) = catalog.proposal else {
        return;
    };
    let doc = session.document();
    let player = &session.state().actors[&doc.player];
    let Some(&index) = deals.iter().find(|i| {
        matches!(&view.actions[**i].1,
            GameAction::BuyFromShop{vendor,quote} if *vendor==id && *quote==deal)
    }) else {
        sheet
            .text
            .push_str("Ce devis n’est plus disponible. Choisissez à nouveau un article.");
        catalog.proposal = None;
        return;
    };
    let _ = writeln!(
        sheet.text,
        "Confirmer cet échange ?   ·   {} en réserve",
        player
            .inventory
            .get(&deal.currency)
            .copied()
            .unwrap_or_default()
    );
    sheet.actions.push(index);
    sheet
        .choices
        .push(("Annuler le devis".into(), Intent::Shop(Change::Cancel)));
}

fn grid(
    session: &GameSession,
    catalog: &mut Catalog,
    view: &GameView,
    deals: &[usize],
    side: usize,
) -> Grid {
    let doc = session.document();
    let player = &session.state().actors[&doc.player];
    let mut rows = Vec::new();
    for index in deals {
        let GameAction::BuyFromShop { vendor, quote } = &view.actions[*index].1 else {
            continue;
        };
        if (side == 1) != (quote.direction == ShopDirection::Sell) {
            continue;
        }
        if catalog.category[side] != 0 && category(session, quote.item) != catalog.category[side] {
            continue;
        }
        let name = item_name(session, quote.item);
        let stock = if side == 1 {
            player.inventory.get(&quote.item).copied()
        } else {
            session
                .state()
                .simulation
                .as_ref()
                .and_then(|s| s.workshop.as_ref())
                .and_then(|w| w.shops.get(vendor))
                .and_then(|s| s.stock.get(&quote.item))
                .copied()
        }
        .unwrap_or_default();
        if stock < quote.quantity {
            continue;
        }
        let vendor_name = doc.actor(*vendor).map_or("", |a| a.name.as_str());
        let text = format!(
            "{name} × {stock}\n{} {}\n{vendor_name}",
            quote.total,
            item_name(session, quote.currency)
        );
        rows.push((
            name.to_lowercase(),
            quote.total,
            text,
            Intent::Shop(Change::Select(*vendor, *quote)),
        ));
    }
    if catalog.by_price[side] {
        rows.sort_by_key(|r| r.1);
    } else {
        rows.sort_by(|a, b| a.0.cmp(&b.0));
    }
    let pages = rows.len().div_ceil(30).max(1);
    let page = catalog.page[side].min(pages - 1);
    catalog.page[side] = page;
    let mut grid = frame(catalog, pages, page, side);
    grid.cells = rows
        .into_iter()
        .skip(page * 30)
        .take(30)
        .map(|(_, _, text, intent)| (text, intent))
        .collect();
    if grid.cells.is_empty() {
        grid.title.push_str("   ·   Aucun article");
    }
    grid
}

fn frame(catalog: &Catalog, pages: usize, page: usize, side: usize) -> Grid {
    let mut grid = Grid {
        title: format!(
            "{}   ·   {} / {pages}",
            if side == 0 {
                "Marchand"
            } else {
                "Votre sac · Reprise"
            },
            page + 1
        ),
        ..Default::default()
    };
    for (i, label) in CATEGORIES.iter().enumerate() {
        let mark = if catalog.category[side] == i {
            "◆ "
        } else {
            ""
        };
        grid.filters.push((
            format!("{mark}{label}"),
            Intent::Shop(Change::Filter(side, i)),
        ));
    }
    grid.filters.push((
        (if catalog.by_price[side] {
            "Tri · Prix"
        } else {
            "Tri · Nom"
        })
        .into(),
        Intent::Shop(Change::Sort(side)),
    ));
    if page > 0 {
        grid.filters.push((
            "Précédent".into(),
            Intent::Shop(Change::Page(side, page - 1)),
        ));
    }
    if page + 1 < pages {
        grid.filters
            .push(("Suivant".into(), Intent::Shop(Change::Page(side, page + 1))));
    }
    grid
}
