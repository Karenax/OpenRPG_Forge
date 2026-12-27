//! Registration diagnostics only: accepted-source and transform gating are separate.
use bevy::prelude::Query;
use forge_engine::ManualPlacementCollisionStatus as Status;
use leptos::prelude::*;
use std::{cell::RefCell, collections::BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CollisionReport {
    details: String,
    faults: usize,
    preparing: bool,
}

thread_local! {
    static REPORT: RefCell<CollisionReport> = RefCell::new(CollisionReport::default());
    static OUTPUT: RefCell<Option<WriteSignal<CollisionReport>>> = const { RefCell::new(None) };
    static IMPORTED: RefCell<String> = const { RefCell::new(String::new()) };
    static IMPORTED_OUTPUT: RefCell<Option<WriteSignal<String>>> = const { RefCell::new(None) };
}

fn publish(report: CollisionReport) {
    let updated = REPORT.with(|slot| {
        let mut current = slot.borrow_mut();
        if *current == report {
            return false;
        }
        current.clone_from(&report);
        true
    });
    if updated {
        OUTPUT.with(|slot| {
            if let Some(output) = *slot.borrow() {
                output.set(report);
            }
        });
    }
}

pub(super) fn preparing(details: String) {
    publish(CollisionReport {
        details,
        preparing: true,
        ..CollisionReport::default()
    });
}

pub(in crate::authoring_assets) fn imported(details: String) {
    IMPORTED.with(|slot| slot.replace(details.clone()));
    IMPORTED_OUTPUT.with(|slot| {
        if let Some(output) = *slot.borrow() {
            output.set(details);
        }
    });
}

#[component]
pub(super) fn CollisionStatus() -> impl IntoView {
    let (report, output) = signal(REPORT.with(|s| s.borrow().clone()));
    let (imported, imported_output) = signal(IMPORTED.with(|s| s.borrow().clone()));
    OUTPUT.with(|slot| slot.replace(Some(output)));
    IMPORTED_OUTPUT.with(|slot| slot.replace(Some(imported_output)));
    on_cleanup(|| {
        OUTPUT.with(|slot| slot.replace(None));
        IMPORTED_OUTPUT.with(|slot| slot.replace(None));
    });
    view! {
        <output role="status" hidden=move || report.with(|value| value.faults == 0 && !value.preparing)>
            {move || report.with(|value| match value.faults {
                0 if value.preparing => "Vérification des collisions des objets…".to_owned(),
                0 => String::new(),
                1 => "Un objet a des collisions indisponibles. Consulter le diagnostic.".to_owned(),
                count => format!("{count} objets ont des collisions indisponibles. Consulter le diagnostic."),
            })}
        </output>
        <details hidden=move || report.with(|value| value.details.is_empty()) && imported.with(String::is_empty)>
            <summary>"Diagnostic des collisions"</summary>
            <output aria-live="off">{move || report.with(|value| value.details.clone())}</output>
            <p hidden=move || imported.with(String::is_empty)>{move || imported.get()}</p>
        </details>
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
pub(super) fn report_status(statuses: Query<&Status>) {
    if statuses.is_empty() {
        publish(CollisionReport::default());
        return;
    }
    let mut objects = 0;
    let mut registered = 0;
    let mut waiting = 0;
    let mut faults = 0;
    let mut failures = BTreeSet::new();
    for status in &statuses {
        objects += 1;
        match status {
            Status::Registered { primitives } => registered += primitives,
            Status::Waiting {
                registered: count,
                expected,
            } => {
                registered += count;
                waiting += expected - count;
            }
            Status::MissingPrimitives => {
                faults += 1;
                failures.insert("aucune primitive UCX");
            }
            Status::Failed(reason) => {
                faults += 1;
                failures.insert(*reason);
            }
        }
    }
    let mut details = format!(
        "{objects} placements · {registered} primitives synchronisées dans Rapier · {waiting} en attente"
    );
    for reason in failures {
        use std::fmt::Write as _;
        let _ = write!(details, " · erreur : {reason}");
    }
    details.push_str(" · Jouer vérifie aussi la source acceptée.");
    publish(CollisionReport {
        details,
        faults,
        preparing: waiting > 0,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::{App, Update};

    #[test]
    fn same_count_reprojection_restores_registered_status() {
        let mut app = App::new();
        app.add_systems(Update, report_status);
        app.world_mut().spawn(Status::Registered { primitives: 3 });
        app.update();
        let registered = REPORT.with(|slot| slot.borrow().clone());
        assert!(
            registered
                .details
                .starts_with("1 placements · 3 primitives synchronisées")
        );
        super::super::report("Cliquer le terrain ou saisir X et Z. Échap annule.");
        preparing(
            "1 placements projetés · préparation des collisions demandée ; Jouer attend leur synchronisation.".into(),
        );
        app.update();
        assert_eq!(REPORT.with(|slot| slot.borrow().clone()), registered);
        assert_eq!(
            super::super::STATUS.with(|slot| slot.borrow().clone()),
            "Cliquer le terrain ou saisir X et Z. Échap annule."
        );
    }

    #[test]
    fn distinct_faults_remain_in_details_and_clear_with_the_projection() {
        let mut app = App::new();
        app.add_systems(Update, report_status);
        let missing = app.world_mut().spawn(Status::MissingPrimitives).id();
        let failed = app
            .world_mut()
            .spawn(Status::Failed("maillage invalide"))
            .id();
        app.update();
        REPORT.with(|slot| {
            let report = slot.borrow();
            assert_eq!(report.faults, 2);
            assert!(report.details.contains("aucune primitive UCX"));
            assert!(report.details.contains("maillage invalide"));
        });
        app.world_mut().despawn(missing);
        app.world_mut().despawn(failed);
        app.update();
        assert_eq!(
            REPORT.with(|slot| slot.borrow().clone()),
            CollisionReport::default()
        );
    }
}
