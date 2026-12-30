//! Read-only party panels and commands backed by the authoritative trade ledger.
use super::{GameView, Page};
use forge_core::EntityId;
use forge_gameplay::{ActorRole, GameAction, GameSession, RescuePhase, TacticalOrder, TradeStatus};
use std::fmt::Write as _;

fn actor_name(session: &GameSession, id: EntityId) -> &str {
    session
        .document()
        .actor(id)
        .map_or("Personnage inconnu", |actor| actor.name.as_str())
}

fn item_name(session: &GameSession, id: EntityId) -> &str {
    session
        .document()
        .item(id)
        .map_or("Objet inconnu", |item| item.name.as_str())
}

pub(super) fn append(session: &GameSession, view: &mut GameView) {
    let player = session.document().player;
    append_camp(session, view, player);
    append_companions(session, view, player);
    append_trades(session, view, player);
}

fn append_camp(session: &GameSession, view: &mut GameView, player: EntityId) {
    if session
        .document()
        .party_combat_rules()
        .is_some_and(|rules| rules.camp.is_some())
    {
        match session.long_rest_progress(player) {
            None => view.actions.push((
                "Commencer un repos long de 8 heures".into(),
                GameAction::BeginLongRest {
                    duration_minutes: 480,
                },
            )),
            Some((elapsed, duration)) => {
                if elapsed >= duration {
                    view.actions
                        .push(("Terminer le repos".into(), GameAction::FinishLongRest));
                }
                view.actions
                    .push(("Interrompre le repos".into(), GameAction::InterruptLongRest));
            }
        }
    }
}

fn append_companions(session: &GameSession, view: &mut GameView, player: EntityId) {
    if let Some(simulation) = &session.document().simulation {
        for companion in simulation.player_followers.keys().copied() {
            let recruitable = session
                .document()
                .party_combat_rules()
                .is_some_and(|rules| rules.recruitable.contains(&companion));
            if recruitable && !session.companion_recruited(companion) {
                if let (Some(owner), Some(member)) = (
                    session.state().actors.get(&player),
                    session.state().actors.get(&companion),
                ) {
                    let dx = owner.position.x - member.position.x;
                    let dy = owner.position.y - member.position.y;
                    let dz = owner.position.z - member.position.z;
                    if member.active
                        && member.vitality > 0
                        && dx * dx + dy * dy + dz * dz
                            <= session.document().profile.interaction_range_m.powi(2)
                    {
                        view.actions.push((
                            format!("Inviter {} dans le groupe", actor_name(session, companion)),
                            GameAction::RecruitCompanion { companion },
                        ));
                    }
                }
                continue;
            }
            if recruitable {
                view.actions.push((
                    format!("Laisser partir {}", actor_name(session, companion)),
                    GameAction::DismissCompanion { companion },
                ));
            }
            if session
                .state()
                .actors
                .get(&companion)
                .is_some_and(|actor| actor.active && actor.vitality > 0)
            {
                for (label, order) in [
                    ("Suivre", TacticalOrder::Follow),
                    ("Attendre ici", TacticalOrder::Hold),
                ] {
                    view.actions.push((
                        format!("{} : {}", actor_name(session, companion), label),
                        GameAction::SetTacticalOrder {
                            companion,
                            order: Some(order),
                        },
                    ));
                }
            } else {
                let action = match session.rescue_phase(companion) {
                    Some(RescuePhase::Downed { .. }) => {
                        Some(("Stabiliser", GameAction::Stabilize { target: companion }))
                    }
                    Some(RescuePhase::Stabilized) => {
                        Some(("Relever", GameAction::Raise { target: companion }))
                    }
                    _ => None,
                };
                if let Some((label, action)) = action {
                    view.actions.push((
                        format!("{} {}", label, actor_name(session, companion)),
                        action,
                    ));
                }
            }
        }
    }
}

fn append_trades(session: &GameSession, view: &mut GameView, player: EntityId) {
    if let Ok(offers) = session.trade_offers_for(player) {
        for entry in offers {
            if entry.status != TradeStatus::Open {
                continue;
            }
            let offer = entry.offer;
            let consideration = offer.requested.map_or_else(
                || "don".to_owned(),
                |stack| {
                    format!(
                        "contre {} × {}",
                        stack.quantity,
                        item_name(session, stack.item)
                    )
                },
            );
            if offer.sender == player {
                view.actions.push((
                    format!(
                        "Annuler : {} × {} à {} · {}",
                        offer.offered.quantity,
                        item_name(session, offer.offered.item),
                        actor_name(session, offer.recipient),
                        consideration
                    ),
                    GameAction::CancelTrade { offer: offer.id },
                ));
            } else if offer.recipient == player {
                view.actions.push((
                    format!(
                        "Accepter de {} : {} × {} · {}",
                        actor_name(session, offer.sender),
                        offer.offered.quantity,
                        item_name(session, offer.offered.item),
                        consideration
                    ),
                    GameAction::AcceptTrade { offer: offer.id },
                ));
            }
        }
    }
}

pub(super) fn pages(session: &GameSession) -> Vec<(Page, String)> {
    let document = session.document();
    let mut pages = vec![(Page::Party, group_page(session))];
    if let Some(relations) = relations_page(session) {
        pages.push((Page::Relations, relations));
    }
    if document
        .party_combat_rules()
        .is_some_and(|rules| rules.camp.is_some())
    {
        pages.push((Page::Camp, camp_page(session)));
    }
    if let Some(rescue) = rescue_page(session) {
        pages.push((Page::Rescue, rescue));
    }
    if let Some(orders) = orders_page(session) {
        pages.push((Page::Orders, orders));
    }
    if document.factions.is_some() {
        pages.push((Page::Factions, factions_page(session)));
    }
    if document
        .actors
        .iter()
        .filter(|actor| actor.role == ActorRole::Player)
        .count()
        > 1
    {
        pages.push((Page::Trade, trade_page(session)));
    }
    pages
}

fn group_page(session: &GameSession) -> String {
    let document = session.document();
    let state = session.state();
    let mut group = String::new();
    for actor in document
        .actors
        .iter()
        .filter(|actor| actor.role == ActorRole::Player || session.companion_recruited(actor.id))
    {
        if let Some(current) = state.actors.get(&actor.id) {
            let availability = if !current.active {
                "absent"
            } else if current.vitality == 0 {
                "hors combat"
            } else {
                "disponible"
            };
            let _ = writeln!(
                group,
                "{} · {} · santé {}/{}",
                actor.name, availability, current.vitality, actor.max_vitality
            );
        }
    }
    if group.is_empty() {
        group.push_str("Aucun membre disponible.");
    }
    group
}

fn factions_page(session: &GameSession) -> String {
    let document = session.document();
    let state = session.state();
    let mut factions = String::new();
    if let Some(definitions) = &document.factions {
        if let Some(own) = definitions.actor_faction(document.player) {
            let _ = writeln!(factions, "Votre faction : {}", own.name);
        }
        if let Some(opinions) = state
            .factions
            .as_ref()
            .and_then(|f| f.opinions.get(&document.player))
        {
            for (subject, value) in opinions {
                let _ = writeln!(
                    factions,
                    "Votre opinion de {} : {}",
                    actor_name(session, *subject),
                    value
                );
            }
        }
    }
    if factions.is_empty() {
        factions.push_str("Aucune opinion connue.");
    }
    factions
}

fn trade_page(session: &GameSession) -> String {
    let document = session.document();
    let mut trade = String::new();
    match session.trade_offers_for(document.player) {
        Ok(offers) => {
            for entry in offers
                .into_iter()
                .filter(|entry| entry.status == TradeStatus::Open)
            {
                let offer = entry.offer;
                let _ = write!(
                    trade,
                    "{} propose à {} : {} × {}",
                    actor_name(session, offer.sender),
                    actor_name(session, offer.recipient),
                    offer.offered.quantity,
                    item_name(session, offer.offered.item)
                );
                if let Some(requested) = offer.requested {
                    let _ = write!(
                        trade,
                        " contre {} × {}",
                        requested.quantity,
                        item_name(session, requested.item)
                    );
                } else {
                    trade.push_str(" · don");
                }
                trade.push('\n');
            }
            if trade.is_empty() {
                trade.push_str("Aucune offre en attente.");
            }
        }
        Err(_) => trade.push_str("Les offres sont momentanément indisponibles."),
    }
    trade
}

fn relations_page(session: &GameSession) -> Option<String> {
    let document = session.document();
    let rules = document.party_combat_rules()?;
    let mut relations = String::new();
    for rule in &rules.companion_relations {
        let member = |actor| actor == document.player || session.companion_recruited(actor);
        if !rule.visible || !member(rule.observer) || !member(rule.subject) {
            continue;
        }
        let value = session
            .companion_relation(rule.observer, rule.subject)
            .map_or_else(|| "inconnue".to_owned(), |value| value.to_string());
        let _ = writeln!(
            relations,
            "{} envers {} : {}",
            actor_name(session, rule.observer),
            actor_name(session, rule.subject),
            value
        );
    }
    (!relations.is_empty()).then_some(relations)
}

fn camp_page(session: &GameSession) -> String {
    let document = session.document();
    let mut camp = session.long_rest_progress(document.player).map_or_else(
        || "Repos long disponible lorsque le lieu est sûr.".to_owned(),
        |(elapsed, duration)| format!("Repos long : {elapsed} / {duration} minutes écoulées."),
    );
    if let Some(guard) = session.long_rest_guard(document.player) {
        let _ = write!(camp, "\nDe garde : {}", actor_name(session, guard));
    }
    camp
}

fn rescue_page(session: &GameSession) -> Option<String> {
    let simulation = session.document().simulation.as_ref()?;
    let mut rescue = String::new();
    for companion in simulation.player_followers.keys().copied() {
        let label = match session.rescue_phase(companion) {
            Some(RescuePhase::Downed { .. }) => "à terre : peut être stabilisé",
            Some(RescuePhase::Stabilized) => "stabilisé : peut être relevé",
            Some(RescuePhase::Dead) => "décédé",
            _ => continue,
        };
        let _ = writeln!(rescue, "{} · {}", actor_name(session, companion), label);
    }
    (!rescue.is_empty()).then_some(rescue)
}

fn orders_page(session: &GameSession) -> Option<String> {
    let simulation = session.document().simulation.as_ref()?;
    let mut orders = String::new();
    for companion in simulation.player_followers.keys().copied() {
        let label = match session.tactical_order(companion) {
            Some(TacticalOrder::Follow) => "suit le groupe".to_owned(),
            Some(TacticalOrder::Hold) => "attend sur place".to_owned(),
            Some(TacticalOrder::Attack { target }) => {
                format!("attaque {}", actor_name(session, target))
            }
            None => continue,
        };
        let _ = writeln!(orders, "{} · {}", actor_name(session, companion), label);
    }
    (!orders.is_empty()).then_some(orders)
}
