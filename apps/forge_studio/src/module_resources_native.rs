//! Native restoration from the open module's admitted immutable origin.
//! Cache ownership follows the canonical module pin; a view cannot choose paths.
use crate::module_resources_protocol::{CHUNK_BYTES, Chunk, Reply, Request, Snapshot};
use forge_core::ModuleId;
use forge_delivery::orpmod::OriginDocuments;
use forge_project::{
    authoring::host::AuthoringHost,
    module_package::{ModuleFilePin, ModulePackageManifest, ModuleVegetationSource},
    workspace::ModuleOriginPin,
    zone_authoring::{ZoneAuthoringHead, session::ZoneEditSession},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
mod legacy;

struct Cached {
    root: PathBuf,
    module: ModuleId,
    pin: ModuleOriginPin,
    origin: OriginDocuments,
    snapshot: Option<Snapshot>,
    payload: Option<(usize, Vec<u8>)>,
}

/// At most one admitted origin and one decoded payload are retained.
#[derive(Default)]
pub struct Resources {
    cached: Option<Cached>,
    legacy: Option<legacy::Cached>,
}

impl Resources {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cached: None,
            legacy: None,
        }
    }

    pub fn execute(
        &mut self,
        root: &Path,
        host: &mut AuthoringHost,
        request: Request,
    ) -> Result<Reply, String> {
        let expected_head = request.expected_head();
        let Some((module, pin)) = host.module_origin_snapshot(expected_head)? else {
            self.cached = None;
            return legacy::execute(&mut self.legacy, root, host, request);
        };
        self.legacy = None;
        let cache = self.origin(root, module, pin)?;
        match request {
            Request::Describe { .. } => {
                if cache
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.head_hash == expected_head)
                {
                    return Ok(Reply::Description {
                        snapshot: cache.snapshot.clone().map(Box::new),
                    });
                }
                let archive = host.game_archive(expected_head)?;
                let zone = ZoneEditSession::from_archive_bytes(&archive)?;
                cache.snapshot = None;
                cache.payload = None;
                let snapshot = restore(&cache.origin, pin.package_sha256, &zone)?;
                cache.snapshot.clone_from(&snapshot);
                Ok(Reply::Description {
                    snapshot: snapshot.map(Box::new),
                })
            }
            Request::Read {
                expected_package,
                resource_index,
                offset,
                ..
            } => {
                if expected_package != pin.package_sha256 {
                    return Err("Module resource package request is stale".into());
                }
                read_chunk(
                    cache.snapshot.as_ref(),
                    &mut cache.payload,
                    expected_head,
                    resource_index,
                    offset,
                    |path, size| cache.origin.read_payload(path, size),
                )
                .map(|chunk| Reply::Resource { chunk })
            }
        }
    }

    /// Read a model from the current module's admitted origin during journal replay.
    pub fn read_historical_model(
        &mut self,
        root: &Path,
        host: &AuthoringHost,
        asset_id: forge_core::AssetId,
        sha256: forge_core::ContentHash,
    ) -> Result<Option<crate::asset_library_protocol::ModuleModel>, String> {
        use crate::asset_library_protocol::{ModuleCollisionPolicy, ModuleModel};
        let Some((module, pin)) = host.current_module_origin()? else {
            return Ok(None);
        };
        let cache = self.origin(root, module, pin)?;
        let Some(model) = cache
            .origin
            .module
            .historical_models
            .iter()
            .find(|model| model.asset_id == asset_id && model.payload.sha256 == sha256)
        else {
            return Ok(None);
        };
        let bytes = cache.origin.read_payload(
            &model.payload.path,
            crate::asset_library_model_wire::MAX_MODEL_BYTES,
        )?;
        Ok(Some(ModuleModel {
            asset_id,
            sha256,
            catalog_sha256: pin.package_sha256,
            collision: model
                .static_triangle_meshes
                .then_some(ModuleCollisionPolicy::StaticTriangleMeshes),
            bytes,
        }))
    }

    fn origin(
        &mut self,
        root: &Path,
        module: ModuleId,
        pin: ModuleOriginPin,
    ) -> Result<&mut Cached, String> {
        let root = root.canonicalize().map_err(|error| error.to_string())?;
        if !self
            .cached
            .as_ref()
            .is_some_and(|cache| cache.root == root && cache.module == module && cache.pin == pin)
        {
            // Never retain another module after an origin admission fails.
            self.cached = None;
            let origin = crate::module_workspace_bootstrap::read_export_origin(&root, module, pin)?;
            self.cached = Some(Cached {
                root,
                module,
                pin,
                origin: forge_delivery::orpmod::read_origin_documents(origin.package_bytes)?,
                snapshot: None,
                payload: None,
            });
        }
        self.cached
            .as_mut()
            .ok_or("Module resource cache absent".into())
    }
}

fn read_chunk(
    snapshot: Option<&Snapshot>,
    payload: &mut Option<(usize, Vec<u8>)>,
    expected_head: forge_core::ContentHash,
    index: usize,
    offset: usize,
    read: impl FnOnce(&str, usize) -> Result<Vec<u8>, String>,
) -> Result<Chunk, String> {
    let snapshot = snapshot
        .filter(|snapshot| snapshot.head_hash == expected_head)
        .ok_or("Describe module resources for the current head before reading")?;
    let file = snapshot
        .files
        .get(index)
        .ok_or("Module resource ordinal absent")?;
    let total = usize::try_from(file.bytes).map_err(|error| error.to_string())?;
    if file.bytes > crate::module_resources_protocol::MAX_RESOURCE_BYTES
        || offset >= total
        || !offset.is_multiple_of(CHUNK_BYTES)
    {
        return Err("Invalid module resource chunk offset".into());
    }
    if payload.as_ref().is_none_or(|(actual, _)| *actual != index) {
        *payload = Some((index, read(&file.path, total)?));
    }
    let bytes = &payload.as_ref().ok_or("Module resource bytes absent")?.1;
    Ok(Chunk {
        head_hash: snapshot.head_hash,
        package_sha256: snapshot.package_sha256,
        resource_index: index,
        resource_sha256: file.sha256,
        total_bytes: total,
        offset,
        bytes: bytes[offset..(offset + CHUNK_BYTES).min(total)].to_vec(),
    })
}

/// Resolve both existing source families using the delivery codecs. This does
/// not publish renderer readiness, mutate a zone or reinterpret source rights.
fn restore_vegetation(
    origin: &OriginDocuments,
    package_sha256: forge_core::ContentHash,
    head: &ZoneAuthoringHead,
) -> Result<Option<Snapshot>, String> {
    restore_vegetation_from_module(&origin.module, package_sha256, head, |path, maximum| {
        origin.read_payload(path, maximum)
    })
}

fn restore_vegetation_from_module(
    module: &ModulePackageManifest,
    package_sha256: forge_core::ContentHash,
    head: &ZoneAuthoringHead,
    read_payload: impl Fn(&str, usize) -> Result<Vec<u8>, String>,
) -> Result<Option<Snapshot>, String> {
    let area = head.base.terrain.area_id;
    if head.base.terrain.project_id != module.project_id {
        return Err("Module vegetation project differs from its authoring authority".into());
    }
    let Some(original) = module.zones.iter().find(|zone| zone.area_id == area) else {
        // A workspace may attach a new zone after the admitted module was
        // opened.  It is safe to omit only an actually empty effective
        // vegetation document.  A declared document remains fail-closed:
        // it must still have an exact admitted origin zone.
        let (_, vegetation) = head.effective()?;
        if vegetation.is_none() {
            return Ok(None);
        }
        return Err("Current vegetation area is absent from the original module".into());
    };
    let archive = read_payload(
        &original.archive_path,
        forge_project::zone_authoring::MAX_ZONE_HEAD_BYTES,
    )?;
    let original = ZoneEditSession::from_archive_bytes(&archive)?;
    let catalog: forge_assets::governed_import::GovernedImportCatalog =
        serde_json::from_slice(&read_payload(&module.asset_catalog_path, 16 * 1024 * 1024)?)
            .map_err(|error| error.to_string())?;
    let restored = forge_delivery::module_vegetation::restore_authoring(
        module,
        original.head(),
        head,
        &catalog,
        |path, maximum| read_payload(path, maximum),
    )?;
    let Some(binding) = restored.binding else {
        return Ok(None);
    };
    let resolved = restored.species;
    let mut paths = BTreeSet::new();
    for source in &binding.sources {
        match source {
            ModuleVegetationSource::ImportedPrototypes { index, resources } => {
                insert(&mut paths, index);
                for resource in resources {
                    insert(&mut paths, resource);
                }
            }
            ModuleVegetationSource::GovernedSpecies {
                catalogs,
                asset_kit,
            } => {
                insert(&mut paths, asset_kit);
                for catalog in catalogs {
                    insert(&mut paths, catalog);
                }
            }
        }
    }
    if let Some(resolved) = &resolved {
        for resource in resolved.assets.values() {
            insert(&mut paths, resource);
        }
    }
    let files = paths
        .into_iter()
        .map(|path| {
            module
                .files
                .iter()
                .find(|file| file.path == path)
                .cloned()
                .ok_or_else(|| {
                    "Restored vegetation resource is outside the admitted inventory".to_owned()
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(Snapshot {
        head_hash: head.content_hash()?,
        package_sha256,
        legacy_reference: false,
        module_id: module.module_id,
        area_id: area,
        vegetation: Some(binding),
        objects: None,
        fish_profiles: Vec::new(),
        environment: None,
        terrain: None,
        ocean: None,
        local_lights: Vec::new(),
        placement_companions: Vec::new(),
        species: resolved.map(|value| {
            Box::new(crate::module_resources_protocol::Species {
                catalog: value.catalog,
                asset_kit: value.asset_kit,
                assets: value.assets,
            })
        }),
        files,
    }))
}

fn insert(paths: &mut BTreeSet<String>, pin: &ModuleFilePin) {
    paths.insert(pin.path.clone());
}

/// One admitted origin and one ordinal/chunk channel serve every declared
/// render companion. Absence never imports a reference library.
pub fn restore(
    origin: &OriginDocuments,
    package_sha256: forge_core::ContentHash,
    zone: &ZoneEditSession,
) -> Result<Option<Snapshot>, String> {
    use forge_project::module_package::{ModuleEnvironmentSource, ModuleObjectSource};
    let head = zone.head();
    let area = head.base.terrain.area_id;
    let module = &origin.module;
    // Vegetation restoration also verifies the original project/area authority
    // and the current effective document, including author corrections.
    let mut snapshot = restore_vegetation(origin, package_sha256, head)?.unwrap_or(Snapshot {
        head_hash: head.content_hash()?,
        package_sha256,
        legacy_reference: false,
        module_id: module.module_id,
        area_id: area,
        vegetation: None,
        objects: None,
        fish_profiles: Vec::new(),
        environment: None,
        terrain: None,
        ocean: None,
        local_lights: Vec::new(),
        placement_companions: Vec::new(),
        species: None,
        files: Vec::new(),
    });
    let mut paths: BTreeSet<_> = snapshot
        .files
        .iter()
        .map(|file| file.path.clone())
        .collect();
    if let Some(binding) = module
        .objects
        .iter()
        .find(|binding| binding.area_id == area)
    {
        forge_delivery::module_objects::resolve(module, area, |path, maximum| {
            origin.read_payload(path, maximum)
        })?
        .ok_or("Declared module objects disappeared")?;
        let ModuleObjectSource::SourceSurfaces { package, .. } = &binding.source;
        insert(&mut paths, &package.manifest);
        for pin in &package.resources {
            insert(&mut paths, pin);
        }
        snapshot.objects = Some(binding.clone());
    }
    restore_fish(origin, area, &mut snapshot, &mut paths)?;
    if let Some(binding) = module
        .environments
        .iter()
        .find(|binding| binding.area_id == area)
    {
        forge_delivery::module_environment::resolve(module, area, |path, maximum| {
            origin.read_payload(path, maximum)
        })?
        .ok_or("Declared module environment disappeared")?;
        let ModuleEnvironmentSource::SourceProfile {
            environment,
            programs,
        } = &binding.source;
        for package in std::iter::once(environment).chain(programs.iter()) {
            insert(&mut paths, &package.manifest);
            for pin in &package.resources {
                insert(&mut paths, pin);
            }
        }
        snapshot.environment = Some(binding.clone());
    }
    restore_terrain(origin, head, &mut snapshot, &mut paths)?;
    restore_ocean(origin, area, &mut snapshot, &mut paths)?;
    restore_local_lights(origin, area, &mut snapshot, &mut paths)?;
    // A head hash does not identify undo/redo history. Expose the admitted
    // origin inventory for the whole module so a cached description cannot
    // mistake a retained revision for an absent one after history changes.
    // The reader below still requires the complete companion pin to select it.
    for companion in &module.placement_companions {
        insert(&mut paths, &companion.package);
        insert(&mut paths, &companion.proof);
        snapshot.placement_companions.push(companion.clone());
    }
    if snapshot.vegetation.is_none()
        && snapshot.objects.is_none()
        && snapshot.fish_profiles.is_empty()
        && snapshot.environment.is_none()
        && snapshot.terrain.is_none()
        && snapshot.ocean.is_none()
        && snapshot.local_lights.is_empty()
        && snapshot.placement_companions.is_empty()
    {
        return Ok(None);
    }
    snapshot.files = paths
        .into_iter()
        .map(|path| {
            module
                .files
                .iter()
                .find(|file| file.path == path)
                .cloned()
                .ok_or_else(|| "Module resource is outside its admitted inventory".to_owned())
        })
        .collect::<Result<_, _>>()?;
    Ok(Some(snapshot))
}

fn restore_ocean(
    origin: &OriginDocuments,
    area: forge_core::AreaId,
    snapshot: &mut Snapshot,
    paths: &mut BTreeSet<String>,
) -> Result<(), String> {
    let Some(binding) = origin
        .module
        .ocean_inputs
        .iter()
        .find(|binding| binding.area_id == area)
    else {
        return Ok(());
    };
    forge_delivery::module_ocean::resolve(&origin.module, area, |path, maximum| {
        origin.read_payload(path, maximum)
    })?
    .ok_or("Declared module ocean disappeared")?;
    for package in std::iter::once(&binding.package)
        .chain(binding.surface.iter())
        .chain(binding.shore_sim.iter())
    {
        insert(paths, &package.manifest);
        for pin in &package.resources {
            insert(paths, pin);
        }
    }
    snapshot.ocean = Some(binding.clone());
    Ok(())
}

fn restore_local_lights(
    origin: &OriginDocuments,
    area: forge_core::AreaId,
    snapshot: &mut Snapshot,
    paths: &mut BTreeSet<String>,
) -> Result<(), String> {
    let module = &origin.module;
    // Reuse admission of source descriptors, original inputs and licences.
    forge_delivery::module_local_lights::resolve(module, area, |path, maximum| {
        origin.read_payload(path, maximum)
    })?;
    for package in module
        .local_light_packages
        .iter()
        .filter(|package| package.areas.contains(&area))
    {
        insert(paths, &package.manifest);
        for pin in &package.resources {
            insert(paths, pin);
        }
        snapshot.local_lights.push(package.clone());
    }
    Ok(())
}

fn restore_fish(
    origin: &OriginDocuments,
    area: forge_core::AreaId,
    snapshot: &mut Snapshot,
    paths: &mut BTreeSet<String>,
) -> Result<(), String> {
    let module = &origin.module;
    let fish: Vec<_> = module
        .fish_profiles
        .iter()
        .filter(|binding| binding.area_id == area)
        .cloned()
        .collect();
    if !fish.is_empty() {
        let resolved = forge_delivery::module_fish::resolve(module, area, |path, maximum| {
            origin.read_payload(path, maximum)
        })?;
        if resolved.len() != fish.len() {
            return Err("Declared module fish profiles disappeared".into());
        }
        for binding in &fish {
            insert(paths, &binding.package.manifest);
            insert(paths, &binding.catalog);
            for pin in &binding.package.resources {
                insert(paths, pin);
            }
        }
        snapshot.fish_profiles = fish;
    }
    Ok(())
}

fn restore_terrain(
    origin: &OriginDocuments,
    head: &ZoneAuthoringHead,
    snapshot: &mut Snapshot,
    paths: &mut BTreeSet<String>,
) -> Result<(), String> {
    let module = &origin.module;
    let area = head.base.terrain.area_id;
    if let Some(binding) = module
        .terrain_surfaces
        .iter()
        .find(|binding| binding.area_id == area)
    {
        let document = head.effective()?.0;
        forge_delivery::module_terrain::resolve(module, area, &document, |path, maximum| {
            origin.read_payload(path, maximum)
        })?
        .ok_or("Declared module terrain disappeared")?;
        let forge_project::module_package::ModuleTerrainSource::SourceRaster { package, .. } =
            &binding.source;
        insert(paths, &package.manifest);
        for pin in &package.resources {
            insert(paths, pin);
        }
        snapshot.terrain = Some(binding.clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::restore_vegetation_from_module;
    use forge_core::{CommandId, ContentHash, ModuleId, bytes_sha256};
    use forge_project::{
        VegetationDocument,
        authoring::new_terrain,
        module_package::{
            ModuleCompatibility, ModuleFile, ModuleFileRole, ModulePackageManifest,
            ModuleProvenance, ModuleRights, ModuleZone,
        },
        zone_authoring::{ZoneAuthoringHead, session::ZoneEditSession},
    };
    use std::{cell::RefCell, collections::BTreeMap};

    fn session(area_key: &str, with_vegetation: bool) -> ZoneEditSession {
        let mut session = ZoneEditSession::from_initial_terrain(
            new_terrain("module-resources-native", area_key, "Zone").unwrap(),
        )
        .unwrap();
        if with_vegetation {
            let mut vegetation = VegetationDocument::from_json(include_str!(
                "../../../examples/visual_valley/vegetation.v1.json"
            ))
            .unwrap();
            vegetation.project_id = session.head().base.terrain.project_id;
            vegetation.area_id = session.head().base.terrain.area_id;
            vegetation.extent_m.size_x_m = session.head().base.terrain.extent_m.size_x_m;
            vegetation.extent_m.size_z_m = session.head().base.terrain.extent_m.size_z_m;
            vegetation.layers.truncate(1);
            vegetation.layers[0].material_filter = None;
            let mut base = session.head().base.clone();
            base.vegetation = Some(vegetation);
            let request = session
                .head()
                .prepare_regeneration(
                    base,
                    CommandId::deterministic("module-resources-native vegetation"),
                )
                .unwrap();
            session.execute(&request).unwrap();
        }
        session
    }

    fn file(path: &str, bytes: &[u8], role: ModuleFileRole) -> ModuleFile {
        ModuleFile {
            path: path.into(),
            bytes: bytes.len() as u64,
            sha256: bytes_sha256(bytes),
            role,
        }
    }

    fn module(
        head: &ZoneAuthoringHead,
        zone: ModuleZone,
        archive: &[u8],
        catalog: &[u8],
    ) -> ModulePackageManifest {
        let module = ModulePackageManifest {
            schema: forge_project::module_package::MODULE_PACKAGE_SCHEMA.into(),
            version: forge_project::module_package::MODULE_PACKAGE_VERSION,
            project_id: head.base.terrain.project_id,
            module_id: ModuleId::deterministic("module-resources-native-test"),
            name: "Module resources native test".into(),
            module_version: "test".into(),
            compatibility: ModuleCompatibility {
                engine_version: "test".into(),
                module_api_version: forge_project::module_package::MODULE_VEGETATION_API_VERSION,
            },
            provenance: ModuleProvenance {
                publisher: "test".into(),
                source: "test".into(),
                source_revision: "test".into(),
                rights: ModuleRights::PrivateLocalOnly,
                license_paths: vec!["license.txt".into()],
                proof_paths: vec!["proof.txt".into()],
                credits_path: "credits.txt".into(),
            },
            asset_catalog_path: "catalog.json".into(),
            files: vec![
                file("catalog.json", catalog, ModuleFileRole::AssetCatalog),
                file("license.txt", b"license", ModuleFileRole::License),
                file("proof.txt", b"proof", ModuleFileRole::Provenance),
                file("credits.txt", b"credits", ModuleFileRole::Credits),
                file("zone.archive", archive, ModuleFileRole::ZoneArchive),
            ],
            zones: vec![zone],
            passages: Vec::new(),
            assets: Vec::new(),
            historical_models: Vec::new(),
            gameplay_visuals: Vec::new(),
            vegetation: Vec::new(),
            environments: Vec::new(),
            objects: Vec::new(),
            scanned_debris: Vec::new(),
            source_stalls: Vec::new(),
            fish_profiles: Vec::new(),
            terrain_surfaces: Vec::new(),
            ocean_inputs: Vec::new(),
            local_light_packages: Vec::new(),
            placement_companions: Vec::new(),
            creator: None,
        };
        module.validate().unwrap();
        module
    }

    fn origin_zone(head: &ZoneAuthoringHead, archive: &[u8]) -> ModuleZone {
        ModuleZone {
            area_id: head.base.terrain.area_id,
            archive_path: "zone.archive".into(),
            archive_sha256: bytes_sha256(archive),
            head_hash: head.content_hash().unwrap(),
            gameplay_sha256: None,
            source_blobs: Vec::new(),
        }
    }

    fn catalog() -> Vec<u8> {
        serde_json::to_vec(&forge_assets::governed_import::GovernedImportCatalog {
            schema: forge_assets::governed_import::GOVERNED_IMPORT_SCHEMA.into(),
            schema_version: forge_assets::governed_import::GOVERNED_IMPORT_VERSION,
            assets: Vec::new(),
        })
        .unwrap()
    }

    #[test]
    fn restore_omits_only_an_absent_origin_for_an_empty_new_zone() {
        let current = session("zone", false);
        let foreign = session("foreign-zone", false);
        let head = current.head();
        let archive = foreign.archive_bytes().unwrap();
        let catalog = catalog();
        let module = module(
            head,
            origin_zone(foreign.head(), &archive),
            &archive,
            &catalog,
        );
        let reads = RefCell::new(0);
        let result = restore_vegetation_from_module(
            &module,
            ContentHash::from_bytes([7; 32]),
            head,
            |_, _| {
                *reads.borrow_mut() += 1;
                Err("payload must not be read".into())
            },
        )
        .unwrap();
        assert!(result.is_none());
        assert_eq!(*reads.borrow(), 0);
    }

    #[test]
    fn restore_keeps_origin_validation_for_an_existing_empty_zone() {
        let session = session("zone", false);
        let head = session.head();
        let archive = session.archive_bytes().unwrap();
        let catalog = catalog();
        let module = module(head, origin_zone(head, &archive), &archive, &catalog);
        let reads = RefCell::new(BTreeMap::new());
        let result = restore_vegetation_from_module(
            &module,
            ContentHash::from_bytes([8; 32]),
            head,
            |path, _| {
                *reads.borrow_mut().entry(path.to_owned()).or_insert(0) += 1;
                match path {
                    "zone.archive" => Ok(archive.clone()),
                    "catalog.json" => Ok(catalog.clone()),
                    _ => Err(format!("unexpected payload {path}")),
                }
            },
        )
        .unwrap();
        assert!(result.is_none());
        assert_eq!(reads.borrow().get("zone.archive"), Some(&1));
        assert_eq!(reads.borrow().get("catalog.json"), Some(&1));
    }

    #[test]
    fn restore_keeps_origin_validation_for_existing_vegetation_data() {
        let session = session("zone", true);
        let head = session.head();
        let archive = session.archive_bytes().unwrap();
        let catalog = catalog();
        let module = module(head, origin_zone(head, &archive), &archive, &catalog);
        let reads = RefCell::new(BTreeMap::new());
        let result = restore_vegetation_from_module(
            &module,
            ContentHash::from_bytes([10; 32]),
            head,
            |path, _| {
                *reads.borrow_mut().entry(path.to_owned()).or_insert(0) += 1;
                match path {
                    "zone.archive" => Ok(archive.clone()),
                    "catalog.json" => Ok(catalog.clone()),
                    _ => Err(format!("unexpected payload {path}")),
                }
            },
        )
        .unwrap();
        assert!(result.is_none());
        assert_eq!(reads.borrow().get("zone.archive"), Some(&1));
        assert_eq!(reads.borrow().get("catalog.json"), Some(&1));
    }

    #[test]
    fn restore_rejects_data_without_an_admitted_origin_zone() {
        let current = session("zone", true);
        let foreign = session("foreign-zone", false);
        let head = current.head();
        let archive = foreign.archive_bytes().unwrap();
        let catalog = catalog();
        let module = module(
            head,
            origin_zone(foreign.head(), &archive),
            &archive,
            &catalog,
        );
        let reads = RefCell::new(0);
        let error = restore_vegetation_from_module(
            &module,
            ContentHash::from_bytes([9; 32]),
            head,
            |_, _| {
                *reads.borrow_mut() += 1;
                Err("payload must not be read".into())
            },
        )
        .unwrap_err();
        assert_eq!(
            error,
            "Current vegetation area is absent from the original module"
        );
        assert_eq!(*reads.borrow(), 0);
    }
}
