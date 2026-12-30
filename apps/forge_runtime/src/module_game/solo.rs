//! Single-player hand-off: one installed entry, one directed door, one durable slot.
//! Keep the launcher's entry identity even while rendering the resident target.
mod spawn;
#[cfg(test)]
mod tests;
pub(super) mod worker;

use super::{PreparedModuleStart, input, output, scene};
use forge_core::{ContentHash, EntityId};
use forge_delivery::{
    installed_modules,
    module_runtime::{self, LoadedModuleZone},
};
use forge_engine::native_gameplay::{
    PreparedNativeGameplay, SoloAreaNames, SoloDestination, SoloTransitionError,
};
use forge_gameplay::{
    GameSession, GameplayError,
    linked_solo::{Cross, Rules, Scope, Storage, is_linked_slot},
    native_storage::StartIntent,
};
use std::path::Path;

const UNCERTAIN: &str =
    "Le passage n’a pas pu être confirmé. Quittez et reprenez la sauvegarde depuis le lanceur.";

pub(super) fn rules(start: &PreparedModuleStart) -> Result<Option<Rules>, String> {
    let Some(manifest) = contract(start)? else {
        return Ok(None);
    };
    // Arguments express intent only. An unpacked .orpmod, an inactive kit or
    // a cooperative export cannot grant this capability to itself.
    installed_modules::admit_linked_solo_start(
        &start.loaded,
        &start.options.save_root,
        start.options.area_id,
        manifest,
    )
    .map(Some)
}

pub(super) fn rules_v2(
    start: &PreparedModuleStart,
) -> Result<Option<forge_gameplay::linked_solo_v2::RulesV2>, String> {
    if !start.options.solo_roundtrip {
        return Ok(None);
    }
    let Some(manifest) = contract(start)? else {
        return Ok(None);
    };
    match installed_modules::admit_linked_solo_route(
        &start.loaded,
        &start.options.save_root,
        start.options.area_id,
        manifest,
    )? {
        installed_modules::AdmittedSoloRoute::RoundTrip(rules) => Ok(Some(rules)),
        installed_modules::AdmittedSoloRoute::OneWay(_) => {
            Err("Le contrat aller-retour ne correspond pas au module installé.".into())
        }
    }
}

fn contract(start: &PreparedModuleStart) -> Result<Option<ContentHash>, String> {
    let opts = &start.options;
    let module = &start.loaded.manifest;
    forge_delivery::manifest::safe_chain(&opts.save_root)?;
    if !opts.solo_passage && opts.start_intent == StartIntent::Legacy && legacy_staging_only(start)?
    {
        return Ok(None);
    }
    let previous = is_linked_slot(&opts.save_root, module.module_id, opts.area_id)?;
    if !opts.solo_passage {
        if previous == Some(true) {
            return Err("Reprenez cette partie dans le jeu solo d’origine.".into());
        }
        // Even old cooperative modules with multiple passages can still
        // open a separate monozone game. Do not infer the mode from a door.
        return Ok(None);
    }
    let valid_route = if opts.solo_roundtrip {
        matches!(module.passages.as_slice(), [a, b] if a.source == b.destination && b.source == a.destination && (a.source == opts.area_id || b.source == opts.area_id))
    } else {
        matches!(module.passages.as_slice(), [link] if link.source == opts.area_id)
    };
    if opts.start_intent == StartIntent::Legacy || previous == Some(false) || !valid_route {
        return Err("Cette carte ou cette sauvegarde ne permet pas le passage solo.".into());
    }
    let (Some(_), Some(manifest)) = (opts.expected_zone, opts.expected_package_manifest) else {
        return Err("Le passage nécessite les cartes vérifiées du jeu installé.".into());
    };
    Ok(Some(manifest))
}

// Old single-area launches could play without loading an interrupted *first*
// save. Preserve that only for an exact, intact solo candidate, never by
// ignoring an error from the linked dispatcher. No recovery or promotion:
// ordinary F5 still uses create_new and cannot overwrite the candidate.
fn legacy_staging_only(start: &PreparedModuleStart) -> Result<bool, String> {
    let root = &start.options.save_root;
    let module = start.loaded.manifest.module_id;
    let area = start.options.area_id;
    let directory = root.join(module.to_string()).join(area.to_string());
    let staging = directory.join("authoring.pending");
    forge_delivery::manifest::safe_chain(&staging)?;
    match std::fs::symlink_metadata(&staging) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let store =
        forge_core::document_store::DocumentStore::open(&directory).map_err(|e| e.to_string())?;
    if store.load().map_err(|e| e.to_string())?.is_some() {
        return Ok(false);
    }
    let invalid = "Sauvegarde interrompue. Vérifiez la partie avant de la relancer.";
    if forge_gameplay::native_storage::has_pending_resume(root, module, area)? {
        return Err(invalid.into());
    }
    let pending = store.pending().map_err(|e| e.to_string())?.ok_or(invalid)?;
    let head = start.loaded.zone.head();
    let source = head.content_hash()?;
    let snapshot = forge_project::authoring::playtest::PlaytestSnapshot::from_zone(head, source)?;
    let document = snapshot.gameplay().ok_or(invalid)?;
    if document.module_id != module || document.area_id != area {
        return Err(invalid.into());
    }
    GameSession::resume(document.clone(), source, &pending.bytes, false).map_err(|_| invalid)?;
    Ok(true)
}

pub(super) struct Launch {
    gameplay: PreparedNativeGameplay,
    destination: SoloDestination,
}

impl Launch {
    pub(super) fn destination(&self) -> SoloDestination {
        self.destination.clone()
    }

    pub(super) fn render(self, start: PreparedModuleStart) -> Result<(), String> {
        scene::run(
            start.options,
            start.loaded,
            false,
            false,
            start.default_display_mode,
            None,
            Some(self.gameplay),
        )
    }
}

fn target_pins(scope: &Scope) -> input::ExpectedZonePins {
    input::ExpectedZonePins {
        head_hash: scope.target_head,
        archive_sha256: scope.target_archive_sha256,
    }
}

fn display_name(zone: &LoadedModuleZone) -> String {
    let head = zone.zone.head();
    head.corrections
        .name
        .as_ref()
        .unwrap_or(&head.base.terrain.name)
        .clone()
}

fn load_target(root: &Path, scope: &Scope) -> Result<LoadedModuleZone, String> {
    let loaded = module_runtime::load(root, scope.target, None)?;
    module_runtime::verify_transport_revision(&loaded, scope.package_manifest_sha256)?;
    input::verify_expected_zone(
        Some(target_pins(scope)),
        loaded.zone.head().content_hash()?,
        &loaded.archive,
    )?;
    if loaded.manifest.module_id != scope.module
        || !loaded
            .manifest
            .passages
            .iter()
            .any(|p| (p.source, p.door, p.destination) == (scope.entry, scope.door, scope.target))
    {
        return Err("La porte n’est plus reliée à cette destination.".into());
    }
    Ok(loaded)
}

pub(super) fn prepare(
    start: &mut PreparedModuleStart,
    rules: Rules,
    committed: Option<ContentHash>,
) -> Result<Launch, String> {
    let opts = &mut start.options;
    let root = start.loaded.package_root.clone();
    output::prepare(&opts.save_root, None, &root)?;
    let scope = &rules.scope;
    let (storage, session) = match committed {
        Some(revision) => Storage::reopen(&opts.save_root, &rules, revision)?,
        None => Storage::open(&opts.save_root, &rules, opts.start_intent)?,
    };
    let target = load_target(&root, scope)?;
    let name = display_name(&target);
    let resident = session.document().area_id;
    let door = if resident == scope.target {
        // A launcher resume follows the resident, never the stale --zone.
        // Do not force the initial spawn again after a later save in this scene.
        opts.area_id = scope.target;
        opts.expected_zone = Some(target_pins(scope));
        start.loaded = target;
        None
    } else if resident == scope.entry && committed.is_none() {
        let pristine = GameSession::new(rules.to.clone(), scope.target_head)
            .map_err(|error| error.to_string())?;
        match spawn::admit(&target, &pristine) {
            Ok(()) => Some(scope.door),
            Err(error) => {
                tracing::warn!(%error, "Solo passage unavailable: destination refused");
                None
            }
        }
    } else {
        return Err("La carte active ne correspond pas à la sauvegarde.".into());
    };
    let archive = forge_core::bytes_sha256(&start.loaded.archive);
    let gameplay = PreparedNativeGameplay::from_linked_solo(
        session,
        storage,
        door,
        name,
        archive,
        move |storage, live, selected| {
            if Some(selected) != door {
                return Err(SoloTransitionError::Refused("Passage indisponible.".into()));
            }
            let (order, target) = prepare_cross(&root, &rules, storage, live, selected)?;
            commit_cross(&target, &order, storage, live).map(|_| ())
        },
    )?;
    // Only the engine can arm this read-only hand-off after its final
    // confirmation. Quit or an uncertain transaction must never start B.
    let destination = gameplay
        .linked_destination()
        .ok_or("Passage non initialisé.")?;
    Ok(Launch {
        gameplay,
        destination,
    })
}

fn prepare_cross(
    root: &Path,
    rules: &Rules,
    storage: &mut Storage,
    live: &GameSession,
    door: EntityId,
) -> Result<(Cross, LoadedModuleZone), SoloTransitionError> {
    use SoloTransitionError::Refused;
    let scope = &rules.scope;
    if door != scope.door
        || live.document().area_id != scope.entry
        || live.source_hash() != scope.entry_head
    {
        return Err(Refused(
            "Ce passage ne correspond pas à la carte active.".into(),
        ));
    }
    // The engine checked the live Rapier view, stable support and all pending
    // actions at this fixed step. Do not disable simulation before this copy.
    let target = load_target(root, scope).map_err(|error| {
        tracing::warn!(%error, "Solo destination changed before checkpoint");
        Refused("Destination indisponible. Vérifiez les fichiers du jeu.".into())
    })?;
    // Validate the full order in memory before replacing a previous manual
    // save. At commit the domain rechecks both residents from the actual CAS.
    let checkpoint = rules
        .checkpoint(live.clone())
        .map_err(|e| Refused(e.to_string()))?;
    let preview = rules
        .prepare(&checkpoint)
        .map_err(|e| Refused(e.to_string()))?;
    rules
        .plan(&checkpoint, &preview, |_, arrival| {
            spawn::admit(&target, arrival).map_err(GameplayError::ActionRefused)
        })
        .map_err(|error| {
            tracing::warn!(%error, "Solo admission refused");
            Refused("Vérifiez le point d’arrivée et la place dans le sac.".into())
        })?;
    let order = storage.prepare(live).map_err(Refused)?;
    if order != preview {
        return Err(Refused("La partie a changé. Vérifiez le passage.".into()));
    }
    Ok((order, target))
}

fn commit_cross(
    target: &LoadedModuleZone,
    order: &Cross,
    storage: &mut Storage,
    live: &GameSession,
) -> Result<ContentHash, SoloTransitionError> {
    use SoloTransitionError::{Refused, Uncertain};
    let scope = &order.scope;
    let outcome = storage.commit(order, |origin, arrival| {
        module_runtime::verify_transport_revision(target, scope.package_manifest_sha256)
            .map_err(GameplayError::ActionRefused)?;
        if origin.state() != live.state()
            || origin.source_hash() != scope.entry_head
            || arrival.source_hash() != scope.target_head
        {
            return Err(GameplayError::ActionRefused("La partie a changé.".into()));
        }
        spawn::admit(target, arrival).map_err(GameplayError::ActionRefused)
    });
    let outcome = match outcome {
        Ok(session) => session,
        Err(error) => {
            tracing::warn!(%error, "Solo commit refused");
            // If CAS may already have linearized, never allow the old scene to
            // save, retry, or thaw. Only a verified unchanged origin may resume.
            return if storage.hash() == Some(order.expected)
                && storage.resident().is_ok_and(|session| {
                    session.document().area_id == scope.entry && session.state() == live.state()
                }) {
                Err(Refused(
                    "Passage refusé. Votre partie reste sur cette carte.".into(),
                ))
            } else {
                Err(Uncertain(UNCERTAIN.into()))
            };
        }
    };
    let revision = storage.hash().ok_or_else(|| Uncertain(UNCERTAIN.into()))?;
    let confirmed = storage
        .resident()
        .map_err(|_| Uncertain(UNCERTAIN.into()))?;
    if revision == order.expected
        || confirmed.document().area_id != scope.target
        || confirmed.source_hash() != scope.target_head
        || confirmed.state() != outcome.state()
    {
        return Err(Uncertain(UNCERTAIN.into()));
    }
    Ok(revision)
}

fn load_pinned_v2(
    root: &Path,
    rules: &forge_gameplay::linked_solo_v2::RulesV2,
    area: forge_core::AreaId,
) -> Result<LoadedModuleZone, String> {
    let scope = &rules.forward.scope;
    let (head, archive) = if area == scope.entry {
        (scope.entry_head, scope.entry_archive_sha256)
    } else if area == scope.target {
        (scope.target_head, scope.target_archive_sha256)
    } else {
        return Err("Carte absente du parcours vérifié.".into());
    };
    let loaded = module_runtime::load(root, area, None)?;
    module_runtime::verify_transport_revision(&loaded, scope.package_manifest_sha256)?;
    input::verify_expected_zone(
        Some(input::ExpectedZonePins {
            head_hash: head,
            archive_sha256: archive,
        }),
        loaded.zone.head().content_hash()?,
        &loaded.archive,
    )?;
    let links = &loaded.manifest.passages;
    if loaded.manifest.module_id != scope.module
        || !links.iter().any(|link| {
            (link.source, link.door, link.destination) == (scope.entry, scope.door, scope.target)
        })
        || !links.iter().any(|link| {
            (link.source, link.door, link.destination)
                == (scope.target, rules.return_door, scope.entry)
        })
    {
        return Err("Les portes ne correspondent plus au parcours installé.".into());
    }
    Ok(loaded)
}

fn pre_admit_door(
    destination: &LoadedModuleZone,
    storage: &forge_gameplay::linked_solo_v2::StorageV2,
    session: &GameSession,
    door: EntityId,
) -> Result<Option<EntityId>, String> {
    let candidate = storage.arrival_candidate(session)?;
    Ok(match spawn::admit_saved_v2(destination, &candidate) {
        Ok(()) => Some(door),
        Err(error) => {
            tracing::warn!(%error, "Solo passage unavailable: destination refused");
            None
        }
    })
}

struct RoundTripTransition {
    root: std::path::PathBuf,
    rules: forge_gameplay::linked_solo_v2::RulesV2,
    next: forge_core::AreaId,
    door: EntityId,
    resident: forge_core::AreaId,
    current_head: ContentHash,
}

impl RoundTripTransition {
    fn execute(
        &self,
        storage: &mut forge_gameplay::linked_solo_v2::StorageV2,
        live: &GameSession,
        selected: EntityId,
        facing: Option<i32>,
    ) -> Result<(), SoloTransitionError> {
        use SoloTransitionError::{Refused, Uncertain};
        let root = &self.root;
        let rules = &self.rules;
        let (next, door, resident, current_head) =
            (self.next, self.door, self.resident, self.current_head);
        if selected != door
            || live.document().area_id != resident
            || live.source_hash() != current_head
        {
            return Err(Refused(
                "Ce passage ne correspond pas à la carte active.".into(),
            ));
        }
        let destination = load_pinned_v2(root, rules, next).map_err(|_| {
            Refused("Destination indisponible. Vérifiez les fichiers du jeu.".into())
        })?;
        let preview = storage
            .preview_with_facing(live, facing, |_, arrival| {
                spawn::admit_saved_v2(&destination, arrival).map_err(GameplayError::ActionRefused)
            })
            .map_err(|_| Refused("Vérifiez le point d’arrivée et la place dans le sac.".into()))?;
        let previous_hash = storage.hash();
        let outcome = storage.commit_live_with_facing(live, &preview, facing, |origin, arrival| {
            module_runtime::verify_transport_revision(
                &destination,
                rules.forward.scope.package_manifest_sha256,
            )
            .map_err(GameplayError::ActionRefused)?;
            if origin.state() != live.state() || origin.source_hash() != current_head {
                return Err(GameplayError::ActionRefused("La partie a changé.".into()));
            }
            spawn::admit_saved_v2(&destination, arrival).map_err(GameplayError::ActionRefused)
        });
        let Ok(outcome) = outcome else {
            return if storage.unchanged(previous_hash) {
                Err(Refused(
                    "Passage refusé. Votre partie reste sur cette carte.".into(),
                ))
            } else {
                Err(Uncertain(UNCERTAIN.into()))
            };
        };
        let confirmed = storage
            .resident()
            .map_err(|_| Uncertain(UNCERTAIN.into()))?;
        if storage.hash() == previous_hash
            || confirmed.document().area_id != next
            || confirmed.state() != outcome.state()
        {
            return Err(Uncertain(UNCERTAIN.into()));
        }
        Ok(())
    }
}

pub(super) fn prepare_v2(
    start: &mut PreparedModuleStart,
    rules: forge_gameplay::linked_solo_v2::RulesV2,
    committed: Option<ContentHash>,
) -> Result<Launch, String> {
    use forge_gameplay::linked_solo_v2::StorageV2;
    let root = start.loaded.package_root.clone();
    output::prepare(&start.options.save_root, None, &root)?;
    let scope = &rules.forward.scope;
    let (storage, session) = match committed {
        Some(revision) => StorageV2::reopen(&start.options.save_root, &rules, revision)?,
        None => StorageV2::open(&start.options.save_root, &rules, start.options.start_intent)?,
    };
    let resident = session.document().area_id;
    let (next, door, current_head, current_archive) = if resident == scope.entry {
        (
            scope.target,
            scope.door,
            scope.entry_head,
            scope.entry_archive_sha256,
        )
    } else if resident == scope.target {
        (
            scope.entry,
            rules.return_door,
            scope.target_head,
            scope.target_archive_sha256,
        )
    } else {
        return Err("La carte active ne correspond pas à la sauvegarde.".into());
    };
    let current = load_pinned_v2(&root, &rules, resident)?;
    if storage.has_saved_checkpoint() {
        spawn::admit_checkpoint(&current, &session)?;
    }
    let destination_zone = load_pinned_v2(&root, &rules, next)?;
    let names = SoloAreaNames {
        current: display_name(&current),
        destination: display_name(&destination_zone),
    };
    let admitted_door = pre_admit_door(&destination_zone, &storage, &session, door)?;
    start.options.area_id = resident;
    start.options.expected_zone = Some(input::ExpectedZonePins {
        head_hash: current_head,
        archive_sha256: current_archive,
    });
    start.loaded = current;
    let archive = forge_core::bytes_sha256(&start.loaded.archive);
    let transition = RoundTripTransition {
        root,
        rules,
        next,
        door,
        resident,
        current_head,
    };
    let gameplay = PreparedNativeGameplay::from_linked_solo_v2(
        session,
        storage,
        admitted_door,
        names,
        archive,
        move |storage, live, selected, facing| transition.execute(storage, live, selected, facing),
    )?;
    let destination = gameplay
        .linked_destination()
        .ok_or("Passage non initialisé.")?;
    Ok(Launch {
        gameplay,
        destination,
    })
}
