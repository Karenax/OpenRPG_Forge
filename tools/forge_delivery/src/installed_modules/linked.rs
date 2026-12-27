//! Shared admission for the launcher and the installed module runtime.
//! Never trust a save to select its package, path, door or destination.
use super::{ModuleSelection, path_text, prospective_path, read_state};
use crate::{Result, install, manifest, module_runtime, standalone};
use forge_core::{AreaId, ContentHash, bytes_sha256};
use forge_gameplay::linked_solo::{Rules, Scope};
use forge_project::{authoring::playtest::PlaytestSnapshot, module_package::ModulePackageManifest};
use std::path::Path;

/// Confirm the linked capability independently of the flag passed by a
/// launcher. A raw export/cache, older coop game or foreign profile is not
/// the active installed solo game. The child never relies on save metadata
/// or shell input to infer authority.
#[derive(Clone, Debug)]
pub enum AdmittedSoloRoute {
    OneWay(forge_gameplay::linked_solo::Rules),
    RoundTrip(forge_gameplay::linked_solo_v2::RulesV2),
}

pub fn admit_linked_solo_start(
    loaded: &module_runtime::LoadedModuleZone,
    save_root: &Path,
    entry: AreaId,
    manifest_hash: ContentHash,
) -> Result<Rules> {
    match admit_linked_solo_route(loaded, save_root, entry, manifest_hash)? {
        AdmittedSoloRoute::OneWay(rules) => Ok(rules),
        AdmittedSoloRoute::RoundTrip(_) => {
            Err("Cette route exige le contrat solo aller-retour.".into())
        }
    }
}

pub fn admit_linked_solo_route(
    loaded: &module_runtime::LoadedModuleZone,
    save_root: &Path,
    entry: AreaId,
    manifest_hash: ContentHash,
) -> Result<AdmittedSoloRoute> {
    let package = &loaded.package_root;
    let module = &loaded.manifest;
    let root = package
        .ancestors()
        .nth(3)
        .filter(|root| root.is_absolute())
        .ok_or("Ce passage exige le jeu solo installé.")?;
    // The launcher holds this lock across spawn, so the child does not take
    // it again: read an immutable snapshot, checking the same head afterwards.
    install::state(root)?;
    let (state, head) = read_state(root)?;
    let pack = state
        .active
        .packs
        .get(&module.module_id.to_string())
        .filter(|pack| {
            pack.kind == manifest::Kind::Module
                && pack.id == module.module_id.to_string()
                && pack.revision == manifest_hash.to_string()
        })
        .ok_or("Cette révision n’est pas le module actif du jeu installé.")?;
    if install::package_root(root, pack)?
        .canonicalize()
        .map_err(|e| e.to_string())?
        != *package
    {
        return Err("Le module n’est pas à son emplacement installé.".into());
    }
    let (app, modules) = standalone::verified_snapshot(root, &state.active)?;
    if !modules
        .iter()
        .any(|candidate| candidate.module_manifest() == module)
        || loaded.zone.head().base.terrain.area_id != entry
    {
        return Err("Les cartes chargées diffèrent du module installé.".into());
    }
    let selection = ModuleSelection {
        module_id: module.module_id,
        area_id: entry,
    };
    if prospective_path(save_root)?.starts_with(
        root.join("packages")
            .canonicalize()
            .map_err(|e| e.to_string())?,
    ) || !app.allows_linked_solo(selection, module)
        || prospective_path(&app.save_root(Path::new(&state.user_root))?)?
            != prospective_path(save_root)?
    {
        return Err(
            "Le passage ne correspond pas au départ ou au profil du jeu solo installé.".into(),
        );
    }
    let rules = from_admitted_route(package, module, save_root, entry, manifest_hash)?
        .ok_or("Le passage vérifié n’est plus disponible.")?;
    install::state(root)?;
    if read_state(root)?.1 != head {
        return Err("L’installation a changé pendant la vérification du passage.".into());
    }
    Ok(rules)
}

/// Reconstruct both documents from the pinned *installed* module. The digest
/// here is the package-manifest revision, never the compressed .orpmod hash.
/// A selection with no outgoing door remains an independent single-zone game.
pub fn linked_solo_rules(
    package: &Path,
    save_root: &Path,
    entry: AreaId,
    manifest: ContentHash,
) -> Result<Option<Rules>> {
    match linked_solo_route(package, save_root, entry, manifest)? {
        Some(AdmittedSoloRoute::OneWay(rules)) => Ok(Some(rules)),
        Some(AdmittedSoloRoute::RoundTrip(_)) => {
            Err("Cette route exige le contrat solo aller-retour.".into())
        }
        None => Ok(None),
    }
}

/// Resolve a pinned package for inspection. This does not grant installed-game
/// authority; runtime callers must use `admit_linked_solo_route`.
pub fn linked_solo_route(
    package: &Path,
    save_root: &Path,
    entry: AreaId,
    manifest: ContentHash,
) -> Result<Option<AdmittedSoloRoute>> {
    manifest::safe_chain(package)?;
    let module = module_runtime::inspect_installed(package, &manifest.to_string())?;
    from_admitted_route(package, &module, save_root, entry, manifest)
}

/// Only for callers which have already admitted the module at this revision.
pub(crate) fn from_admitted_route(
    package: &Path,
    module: &ModulePackageManifest,
    save_root: &Path,
    entry: AreaId,
    package_manifest_sha256: ContentHash,
) -> Result<Option<AdmittedSoloRoute>> {
    if !module.zones.iter().any(|zone| zone.area_id == entry) {
        return Err("La carte de départ ne figure pas dans le module installé.".into());
    }
    if !module.passages.iter().any(|link| link.source == entry) {
        return Ok(None);
    }
    let (link, roundtrip) =
        crate::standalone::VerifiedGameApplication::solo_entry_edge(module, entry)
            .ok_or("Le passage solo doit relier le départ et, si présent, une porte de retour.")?;
    // V1 has no authored-arrival transaction. Only the exact reciprocal V2
    // route may carry these poses; runtime pre-admits and rechecks them live.
    if !roundtrip && link.arrival.is_some() {
        return Err("Cette arrivée exige un passage solo aller-retour.".into());
    }
    // The verified game's save namespace is games/<project>/saves. Bind the
    // owner to the resolved profile without writing its native path to disk.
    manifest::safe_chain(save_root)?;
    let game = module.project_id.to_string();
    let profile_root = save_root
        .ancestors()
        .nth(3)
        .filter(|root| {
            root.is_absolute() && root.join("games").join(&game).join("saves") == save_root
        })
        .ok_or("Le dossier de sauvegarde ne correspond pas au jeu installé.")?;
    let profile = bytes_sha256(path_text(&prospective_path(profile_root)?)?.as_bytes()).to_string();
    let document = |area| -> Result<_> {
        // read_zone checks archive length, SHA-256, canonical head, ownership,
        // authored door and gameplay before we derive a runtime snapshot.
        let (archive, zone) = module_runtime::read_zone(package, module, area)?;
        let source = zone.head().content_hash()?;
        let snapshot = PlaytestSnapshot::from_zone(zone.head(), source)?;
        let rules = snapshot
            .gameplay()
            .ok_or("Une carte du passage ne contient pas de règles de jeu.")?;
        Ok((rules.clone(), source, bytes_sha256(&archive)))
    };
    let (from, entry_head, entry_archive_sha256) = document(entry)?;
    let (to, target_head, target_archive_sha256) = document(link.destination)?;
    if from.module_id != module.module_id
        || to.module_id != module.module_id
        || from.area_id != entry
        || to.area_id != link.destination
    {
        return Err("Les deux cartes ne correspondent pas au passage du module.".into());
    }
    let forward = Rules {
        scope: Scope {
            game,
            profile,
            campaign: format!("{}/{entry}", module.module_id),
            module: module.module_id,
            package_manifest_sha256,
            entry_archive_sha256,
            target_archive_sha256,
            entry,
            door: link.door,
            target: link.destination,
            entry_head,
            target_head,
        },
        from,
        to,
        required_quest: link.required_quest,
    };
    if roundtrip {
        let reverse = module
            .passages
            .iter()
            .find(|candidate| {
                candidate.source == link.destination && candidate.destination == entry
            })
            .ok_or("Porte de retour absente.")?;
        Ok(Some(AdmittedSoloRoute::RoundTrip(
            forge_gameplay::linked_solo_v2::RulesV2 {
                forward,
                return_door: reverse.door,
                return_required_quest: reverse.required_quest,
                arrivals: [link.arrival, reverse.arrival].map(|arrival| {
                    arrival.map(|pose| forge_gameplay::linked_solo_v2::ArrivalV2 {
                        position_mm: pose.position_mm,
                        facing_millidegrees: pose.facing_millidegrees,
                    })
                }),
            },
        )))
    } else {
        Ok(Some(AdmittedSoloRoute::OneWay(forward)))
    }
}
