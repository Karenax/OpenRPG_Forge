use super::*;
use forge_delivery::module_runtime;
use forge_gameplay::{
    GameplayCapability, MODULE_CREATOR_SCHEMA, MODULE_CREATOR_VERSION, ModuleCreatorProfile,
    RulesProfile,
};

fn declare_pair(f: &mut Fixture, reverse: bool) {
    let first = f.manifest.assets[0].asset_id;
    let second = AssetId::deterministic("load-order/second");
    let mut catalog: GovernedImportCatalog =
        serde_json::from_slice(&fs::read(f.source.join("assets/catalog.json")).unwrap()).unwrap();
    let mut additional = catalog.assets[0].clone();
    additional.id = second;
    additional.name = "Second authored identity".into();
    catalog.assets.push(additional);
    let mut dependency = f.manifest.assets[0].clone();
    dependency.asset_id = second;
    dependency.dependencies = vec![first];
    f.manifest.assets.push(dependency);
    if reverse {
        catalog.assets.reverse();
        f.manifest.assets.reverse();
    }
    f.replace(
        "assets/catalog.json",
        &serde_json::to_vec(&catalog).unwrap(),
    );
}

#[test]
fn declared_dependencies_install_equivalently_in_either_inventory_order() {
    let mut projections = Vec::new();
    for reverse in [false, true] {
        let mut f = Fixture::new("load-order");
        declare_pair(&mut f, reverse);
        let root = install_core(&f);
        let package = f.root.join("pair.orpmod");
        orpmod::pack(&f.source, f.descriptor(), &package, false).unwrap();
        let plan = install::prepare(&root, &[package]).unwrap();
        let state = install::apply(&plan).unwrap();
        let installed = install::package_root(
            &root,
            &state.active.packs[&f.manifest.module_id.to_string()],
        )
        .unwrap();
        let loaded = module_runtime::load(&installed, f.manifest.zones[0].area_id, None).unwrap();
        let mut assets = loaded.manifest.assets;
        assets.sort_unstable_by_key(|asset| asset.asset_id);
        projections.push((assets, loaded.zone.head().content_hash().unwrap()));
    }
    assert_eq!(projections[0], projections[1]);
}

#[test]
fn cycles_versions_and_unknown_capabilities_do_not_activate() {
    for fault in ["cycle", "engine", "api", "transport-version", "capability"] {
        let mut f = Fixture::new("load-order");
        declare_pair(&mut f, false);
        let root = install_core(&f);
        let before = fs::read(root.join("installation.json")).unwrap();
        match fault {
            "cycle" => {
                f.manifest.assets[0].dependencies = vec![f.manifest.assets[1].asset_id];
                f.save();
            }
            "engine" => {
                f.manifest.compatibility.engine_version = "99.0.0".into();
                f.save();
            }
            "api" => {
                f.manifest.compatibility.module_api_version = MAX_SUPPORTED_MODULE_API_VERSION + 1;
                f.save();
            }
            "transport-version" => {}
            "capability" => {
                let creator = ModuleCreatorProfile {
                    schema: MODULE_CREATOR_SCHEMA.into(),
                    version: MODULE_CREATOR_VERSION,
                    module_id: f.manifest.module_id,
                    profile: RulesProfile {
                        id: "forge.test".into(),
                        version: 1,
                        interaction_range_m: 3.0,
                        attack_range_m: 2.0,
                        attack_damage: 10,
                        attack_stamina_cost: 1,
                        max_stamina: 100,
                        max_action_receipts: 128,
                        max_events_per_tick: 64,
                        environment: None,
                    },
                    required_capabilities: vec![GameplayCapability::Actors],
                    surfaces: vec![],
                };
                creator.validate().unwrap();
                let mut raw = serde_json::to_value(&f.manifest).unwrap();
                raw["version"] = MODULE_PACKAGE_CREATOR_VERSION.into();
                raw["creator"] = serde_json::to_value(creator).unwrap();
                raw["creator"]["required_capabilities"] = serde_json::json!(["unknown_extension"]);
                fs::write(
                    f.source.join("module.json"),
                    serde_json::to_vec(&raw).unwrap(),
                )
                .unwrap();
            }
            _ => unreachable!(),
        }
        if fault == "transport-version" {
            assert!(orpmod::validate_directory(&f.source, false).is_ok());
        } else {
            assert!(
                orpmod::validate_directory(&f.source, false).is_err(),
                "{fault}"
            );
        }
        let package = f.root.join("invalid.orpmod");
        let mut descriptor = f.descriptor();
        if fault == "transport-version" {
            descriptor.version = "99.0.0".into();
        }
        archive::pack(&f.source, descriptor, &package).unwrap();
        assert!(orpmod::inspect(&package, false).is_err(), "{fault}");
        let plan = install::prepare(&root, &[package]).unwrap();
        assert!(install::apply(&plan).is_err(), "{fault}");
        assert_eq!(
            fs::read(root.join("installation.json")).unwrap(),
            before,
            "{fault}"
        );
        assert!(install::verify(&root).unwrap().active.packs.is_empty());
    }
}
