//! Script de référence du forgeron et comparaison à horloge contrôlée.
//! Les propositions sont des entrées locales. Aucun réseau ni chronomètre de fournisseur.
use super::*;
use std::hint::black_box;
use std::time::Instant;

type Reactions = (Option<VillageIntent>, Option<VillageIntent>);

fn written_script(seen: bool, beat: usize) -> Reactions {
    use VillageIntent::{Reconcile, Report, Warn};
    if !seen {
        return (None, None);
    }
    match beat {
        0 => (Some(Warn), None),
        1 => (Some(Warn), Some(Report)),
        2 => (Some(Report), Some(Report)),
        3 => (Some(Report), Some(Reconcile)),
        _ => unreachable!(),
    }
}

fn reactions(game: &GameSession) -> Reactions {
    let line = |name| game.village_reply(person(name), None).map(|r| r.intent);
    (line("smith"), line("elder"))
}

fn elapsed(label: &str, mut work: impl FnMut()) {
    // Measured observations are printed on request. Machine load is not an acceptance criterion.
    let mut samples = [0_u128; 101];
    for ns in &mut samples {
        let start = Instant::now();
        for _ in 0..64 {
            work();
        }
        *ns = start.elapsed().as_nanos() / 64;
    }
    samples.sort_unstable();
    println!(
        "{label} ns/appel médiane={} p95={} max={}",
        samples[50], samples[95], samples[100]
    );
}

#[test]
fn three_reply_sources_share_the_same_fact_and_budget_no_external_call() {
    let (doc, ids) = settlement();
    let mut game = session(doc);
    let first = observe(&mut game, ids, TransferDirection::Take, true);
    let smith = person("smith");
    let proposal = VillageProposal {
        resident: smith,
        sequence: game.state().sequence,
        cause: first.request.command_id,
        latency_ms: VILLAGE_REPLY_TIMEOUT_MS,
        suggestion: VillageSuggestion::Intent(VillageIntent::Report),
    };
    let before = game.save_bytes().unwrap();
    let preferred = game.village_reply(smith, Some(proposal)).unwrap();
    for (name, input, origin) in [
        ("local", None, ReplyOrigin::Local),
        ("intention", Some(proposal), ReplyOrigin::ApprovedIntent),
        (
            "texte",
            Some(VillageProposal {
                suggestion: VillageSuggestion::Wording(&preferred.text),
                ..proposal
            }),
            ReplyOrigin::ApprovedWording,
        ),
        (
            "hors délai",
            Some(VillageProposal {
                latency_ms: VILLAGE_REPLY_TIMEOUT_MS + 1,
                ..proposal
            }),
            ReplyOrigin::Fallback,
        ),
        (
            "secret inventé",
            Some(VillageProposal {
                suggestion: VillageSuggestion::Wording("La clé est sous la pierre."),
                ..proposal
            }),
            ReplyOrigin::Fallback,
        ),
    ] {
        let line = game.village_reply(smith, input).unwrap();
        assert_eq!(line.cause, preferred.cause);
        assert_eq!(line.origin, origin);
        assert_eq!(
            line.intent,
            if matches!(origin, ReplyOrigin::Local | ReplyOrigin::Fallback) {
                VillageIntent::Warn
            } else {
                VillageIntent::Report
            }
        );
        elapsed(name, || {
            black_box(game.village_reply(smith, black_box(input)));
        });
        assert_eq!(game.save_bytes().unwrap(), before);
    }
}

#[test]
fn scripted_and_inferred_reactions_agree_across_four_reopenings() {
    for seen in [true, false] {
        let (doc, ids) = settlement();
        let mut game = session(doc);
        let mut record = Vec::new();
        for beat in 0..4 {
            match beat {
                0 => {
                    observe(&mut game, ids, TransferDirection::Take, seen);
                }
                2 => {
                    observe(&mut game, ids, TransferDirection::Put, seen);
                }
                _ => advance(&mut game, 10),
            }
            game = reopen(&game);
            assert_eq!(reactions(&game), written_script(seen, beat));
            assert!(game.village_reply(person("keeper"), None).is_none());
            assert!(game.village_reply(person("visitor"), None).is_none());
            if beat >= 2 {
                assert_eq!(
                    game.villager_memory(person("smith")).len(),
                    if seen { 2 } else { 0 }
                );
            }
            record.push(game.clone());
        }
        assert_eq!(contents(&game, ids.chest).items[&ids.token], 4);
        if seen {
            elapsed("script écrit, quatre étapes", || {
                for beat in 0..4 {
                    black_box(written_script(black_box(seen), black_box(beat)));
                }
            });
            elapsed("souvenirs, quatre étapes", || {
                for session in &record {
                    black_box(reactions(black_box(session)));
                }
            });
        }
    }
}

#[test]
fn village_balance_remains_bounded_with_sixteen_jobs_over_many_years() {
    let (doc, _) = settlement();
    let clock = &doc.simulation.as_ref().unwrap().clock;
    let mut village = doc.village().unwrap().clone();
    village.residents.clear();
    let ids: Vec<_> = (0..MAX_VILLAGERS)
        .map(|n| person(&format!("shop-{n}")))
        .collect();
    for (idx, id) in ids.iter().enumerate() {
        village.residents.insert(
            *id,
            Villager {
                work: Some(job(4, 3, 2, Some(ids[(idx + 1) % ids.len()]))),
                ..Villager::default()
            },
        );
    }
    for days in [3, 65_535] {
        let summary = village.after_days(clock, days).unwrap();
        assert_eq!(summary.closed_days, u64::from(days));
        for record in summary.stocks.values() {
            assert_eq!(record.remaining, 4 + u64::from(days));
            assert_eq!(record.received, record.delivered);
            assert_eq!(record.unmet, 0);
        }
        elapsed(&format!("16 métiers, {days} jours"), || {
            black_box(village.after_days(clock, black_box(days)));
        });
    }
}
