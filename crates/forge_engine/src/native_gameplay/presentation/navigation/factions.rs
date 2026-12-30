//! This list only displays factions published by the author or the player's own.
use super::{BTreeMap, BTreeSet, EntityId, GameSession, Intent, Navigation, Sheet};
use forge_gameplay::{FactionDefinition, FactionsDefinition, REPUTATION_AXES, ReputationView};
use std::fmt::Write as _;

pub(super) fn project(session: &GameSession, nav: &Navigation, sheet: &mut Sheet) {
    let doc = session.document();
    let Some(defs) = doc.factions.as_ref() else {
        return;
    };
    let own = defs.actor_faction(doc.player).map(|f| f.id);
    let public = session.public_reputation(doc.player);
    let known = |id: EntityId| own == Some(id) || public.contains_key(&id);
    let mut list = defs
        .factions
        .iter()
        .filter(|f| known(f.id))
        .collect::<Vec<_>>();
    list.sort_by_key(|f| f.name.to_lowercase());
    if list.is_empty() {
        sheet.text.push_str("\nAucune faction connue.");
        return;
    }
    let _ = writeln!(sheet.text, "\nRecherche   ·   {}", nav.search);
    if !nav.search.is_empty() {
        sheet
            .choices
            .push(("Effacer la recherche".into(), Intent::ClearSearch));
    }
    sheet.choices.push((
        (if nav.only_followed {
            "Toutes les factions"
        } else {
            "Factions suivies"
        })
        .into(),
        Intent::FilterFactions,
    ));
    let mut letters = BTreeSet::new();
    let mut found = false;
    for faction in list {
        if nav.only_followed && !nav.followed.contains(&faction.id) {
            continue;
        }
        let key = faction.name.to_lowercase();
        let Some(suffix) = key.strip_prefix(&nav.search) else {
            continue;
        };
        if let Some(c) = suffix.chars().next() {
            letters.insert(c);
        }
        found = true;
        let label = if nav.followed.contains(&faction.id) {
            "★ "
        } else {
            ""
        };
        sheet.choices.push((
            format!("{label}{}", faction.name),
            Intent::Focus(faction.id),
        ));
        if nav.selected != Some(faction.id) {
            continue;
        }
        selected(nav, sheet, defs, &public, faction, doc.player);
    }
    if !found {
        sheet.text.push_str("Aucune faction ne correspond.");
    }
    if !letters.is_empty() {
        for c in letters {
            sheet.choices.push((
                format!("Chercher   ·   {}{c}…", nav.search),
                Intent::Letter(c),
            ));
        }
    }
}

fn selected(
    nav: &Navigation,
    sheet: &mut Sheet,
    defs: &FactionsDefinition,
    public: &BTreeMap<EntityId, ReputationView>,
    faction: &FactionDefinition,
    player: EntityId,
) {
    let own = defs.actor_faction(player).map(|f| f.id);
    let known = |id: EntityId| own == Some(id) || public.contains_key(&id);
    let _ = writeln!(sheet.text, "{}", faction.name);
    let verb = if nav.followed.contains(&faction.id) {
        "Ne plus suivre"
    } else {
        "Suivre"
    };
    sheet.choices.push((
        format!("{verb} · {}", faction.name),
        Intent::FollowFaction(faction.id),
    ));
    if let Some(view) = public.get(&faction.id) {
        for (name, value) in REPUTATION_AXES.iter().zip(view.current) {
            let _ = writeln!(
                sheet.text,
                "{name}   {}",
                value.map_or_else(|| "Inconnue".into(), |v| format!("{v:+}"))
            );
        }
        for delta in view.changes.iter().rev().take(5) {
            let changes = REPUTATION_AXES
                .iter()
                .zip(delta)
                .filter(|(_, v)| **v != 0)
                .map(|(name, v)| format!("{name} {v:+}"))
                .collect::<Vec<_>>();
            let _ = writeln!(sheet.text, "Signalement   ·   {}", changes.join(", "));
        }
    }
    for relation in &defs.relations {
        if (relation.from == faction.id || relation.to == faction.id)
            && known(relation.from)
            && known(relation.to)
            && let Some((from, to)) = defs.faction(relation.from).zip(defs.faction(relation.to))
        {
            let _ = writeln!(
                sheet.text,
                "{} → {}   {:+}",
                from.name, to.name, relation.value
            );
        }
    }
    for &protected in &faction.protects_factions {
        if known(protected)
            && let Some(other) = defs.faction(protected)
        {
            let _ = writeln!(sheet.text, "Protège {}", other.name);
        }
    }
}
