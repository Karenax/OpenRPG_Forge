#![cfg(not(target_arch = "wasm32"))]
//! Author and admit the Tidewater quest playtest using the same zone commands as Studio.
use forge_core::{CommandId, EntityId, Transform, Vec3, bytes_sha256, canonical_json_sha256};
use forge_delivery::{manifest::Descriptor, orpmod};
use forge_gameplay::{
    ActorDefinition, ActorRole, Condition, DialogueChoice, DialogueDefinition, DialogueEffect,
    DialogueNode, GameplayDocument, ItemDefinition, ObjectDefinition, ObjectKind, ObjectPhysics,
    QuestDefinition, QuestStatus,
};
use forge_project::{
    audit::AuditStamp,
    module_gameplay_visuals::{GameplayVisualBinding, VisualAssetPin},
    module_package::{ModuleAsset, ModuleFile, ModuleFileRole, ModulePackageManifest},
    workspace::file_session::FileWorkspaceSession,
    zone_authoring::session::ZoneEditSession,
};
use forge_studio_frontend::module_workspace_bootstrap::import_module_into_workspace;
use serde_json::json;
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

fn id(name: &str) -> EntityId {
    EntityId::deterministic(format!("tidewater/harbour-lantern/{name}"))
}

fn quest_audit() -> Result<AuditStamp, Box<dyn Error>> {
    let utc = std::env::var("FORGE_TIDEWATER_QUEST_AUDIT_UTC")?;
    Ok(AuditStamp::ai("Codex", utc)?)
}

#[expect(
    clippy::too_many_lines,
    reason = "The example quest fixture shares its entity IDs and dialogue links."
)]
fn add_quest(doc: &mut GameplayDocument) {
    let quest = id("quest");
    let lantern = id("item");
    let status = |status| Condition::Quest { quest, status };
    let response = |key: &str, text: &str, condition, effects| DialogueChoice {
        id: id(key),
        text: text.into(),
        condition,
        effects,
        next: None,
    };
    let giver_choices = vec![
        response(
            "accept",
            "Je vais chercher la lanterne.",
            status(QuestStatus::Available),
            vec![DialogueEffect::AcceptQuest { quest }],
        ),
        response(
            "return",
            "J’ai retrouvé la lanterne.",
            Condition::All {
                conditions: vec![
                    status(QuestStatus::Active),
                    Condition::HasItem {
                        item: lantern,
                        quantity: 1,
                    },
                ],
            },
            vec![DialogueEffect::CompleteQuest { quest }],
        ),
        response(
            "thanks",
            "Le port peut compter sur nous.",
            status(QuestStatus::Completed),
            vec![],
        ),
    ];
    for (name, display, position, words, choices) in [
        (
            "keeper",
            "Maëlle, gardienne du port",
            Vec3::new(42.0, 4.15, -116.0),
            "La lanterne du port a disparu. Suis le chemin qui monte vers le village et cherche Noé. Rapporte-moi la lanterne avant que les barques ne rentrent.",
            giver_choices,
        ),
        (
            "lookout",
            "Noé, veilleur du village",
            Vec3::new(48.0, 5.21, -123.0),
            "J’ai posé la lanterne sur le bord du chemin, quelques pas derrière moi. Prends-la et rapporte-la à Maëlle.",
            vec![],
        ),
    ] {
        let dialogue = id(&format!("{name}-dialogue"));
        let node = id(&format!("{name}-greeting"));
        doc.actors.push(ActorDefinition {
            id: id(name),
            name: display.into(),
            role: ActorRole::Friendly,
            position,
            max_vitality: 100,
            protection: 0,
            inventory_capacity: 0,
            dialogue: Some(dialogue),
            patrol: vec![],
            flees_danger: false,
        });
        doc.dialogues.push(DialogueDefinition {
            id: dialogue,
            start: node,
            nodes: vec![DialogueNode {
                id: node,
                text: words.into(),
                choices,
            }],
        });
    }
    let reward = id("reward");
    doc.items.extend([
        ItemDefinition {
            rules: None,
            id: lantern,
            name: "Lanterne du port".into(),
            max_stack: 1,
        },
        ItemDefinition {
            rules: None,
            id: reward,
            name: "Insigne des veilleurs".into(),
            max_stack: 1,
        },
    ]);
    doc.objects.push(ObjectDefinition {
        id: id("pickup"),
        name: "Lanterne du port".into(),
        position: Vec3::new(50.0, 5.15, -125.0),
        kind: ObjectKind::Pickup {
            item: lantern,
            quantity: 1,
        },
        physics: ObjectPhysics {
            body_half_extents_m: Vec3::new(0.24, 0.35, 0.24),
            ..Default::default()
        },
    });
    doc.quests.push(QuestDefinition {
        id: quest,
        name: "La lanterne du port".into(),
        giver: id("keeper"),
        required_item: lantern,
        required_quantity: 1,
        reward_item: Some(reward),
        reward_quantity: 1,
    });
}

fn upsert_payload(
    root: &Path,
    module: &mut ModulePackageManifest,
    path: &str,
    bytes: &[u8],
    role: ModuleFileRole,
) -> Result<(), Box<dyn Error>> {
    let target = forge_delivery::manifest::confined(root, path)?;
    fs::create_dir_all(target.parent().ok_or("Missing asset directory")?)?;
    fs::write(target, bytes)?;
    module.files.retain(|file| file.path != path);
    module.files.push(ModuleFile {
        path: path.into(),
        bytes: bytes.len() as u64,
        sha256: bytes_sha256(bytes),
        role,
    });
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "The staging probe keeps the generated scene, gameplay fixture and inspection output together."
)]
fn stage(
    root: &Path,
    descriptor: &Path,
    lantern: &Path,
    output: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut module = orpmod::validate_directory(root, true)?;
    if output.try_exists()? {
        if module == orpmod::inspect(output, true)? && module.module_version == "1.1.0" {
            return Ok(());
        }
        return Err("Choose a fresh quest package path".into());
    }
    let mut descriptor: Descriptor = forge_delivery::read_json(descriptor)?;
    let zone = module
        .zones
        .first()
        .ok_or("Missing Tidewater area")?
        .clone();
    let mut session =
        ZoneEditSession::from_archive_bytes(&fs::read(root.join(&zone.archive_path))?)?;
    let mut doc = session
        .head()
        .corrections
        .gameplay
        .as_deref()
        .ok_or("Missing gameplay")?
        .clone();
    add_quest(&mut doc);
    let audit = quest_audit()?;
    let request = session.head().prepare_gameplay(
        Some(doc.clone()),
        CommandId::deterministic("tidewater/harbour-lantern/gameplay"),
    )?;
    session.preview_with_audit(&request, audit.clone())?;
    session.execute_with_audit(&request, audit.clone())?;

    let asset = forge_core::AssetId::deterministic("tidewater/harbour-lantern/model");
    let model = fs::read(lantern)?;
    let path = format!("assets/{}.glb", bytes_sha256(&model));
    let notice = "licenses/tidewater-harbour-lantern.txt";
    upsert_payload(root, &mut module, &path, &model, ModuleFileRole::Asset)?;
    upsert_payload(root, &mut module, notice,
        b"OpenRPG Forge contributors. Original procedural harbour lantern. SPDX-License-Identifier: CC0-1.0\nSource: scripts/tidewater/make-harbour-lantern.py\n",
        ModuleFileRole::License)?;
    module.provenance.license_paths.push(notice.into());
    descriptor.license_paths.push(notice.into());
    let model_hash = bytes_sha256(&model);
    module.assets.push(ModuleAsset {
        asset_id: asset,
        file_path: path.clone(),
        sha256: model_hash,
        dependencies: vec![],
    });
    let catalog_path = module.asset_catalog_path.clone();
    let mut catalog: serde_json::Value = forge_delivery::read_json(&root.join(&catalog_path))?;
    catalog["assets"]
        .as_array_mut()
        .ok_or("Missing catalogue inventory")?
        .push(json!({
            "id": asset, "name": "Lanterne du port", "kind": "mesh",
            "payload": {"path": path, "sha256": model_hash, "bytes": model.len()},
            "provenance": {"source": "scripts/tidewater/make-harbour-lantern.py",
                "author": "OpenRPG Forge contributors", "license": "CC0-1.0", "evidence": notice,
                "acquired_on": "2026-11-25", "rights": {"local_use": true,
                    "redistribution": "allowed", "redistribution_evidence": notice}},
            "derived_from": null, "transformations": [], "authored_changes": false,
            "durable_source": null, "thumbnail": null
        }));
    let mut bindings = module.gameplay_visuals.clone();
    let recipe_path = "asset-sources/harbour-idle.json";
    let recipe = serde_json::to_vec(&json!({
        "tool": "scripts/tidewater/prepare-harbour-poses.py", "version": 1,
        "clip": "Idle", "key": 0,
        "inputs": {"keeper": "avatars/party-04.glb", "lookout": "avatars/party-03.glb"},
    }))?;
    upsert_payload(
        root,
        &mut module,
        recipe_path,
        &recipe,
        ModuleFileRole::AssetAuxiliary,
    )?;
    for (name, display, seat) in [
        ("keeper", "Maëlle · posture de repos", "04"),
        ("lookout", "Noé · posture de repos", "03"),
    ] {
        let original = format!("avatars/party-{seat}.glb");
        let parent = module
            .assets
            .iter()
            .find(|entry| entry.file_path == original)
            .ok_or("Missing admitted KayKit model")?
            .asset_id;
        let bytes = fs::read(
            lantern
                .parent()
                .ok_or("Lantern folder absent")?
                .join("poses")
                .join(format!("{name}.glb")),
        )?;
        let hash = bytes_sha256(&bytes);
        let path = format!("assets/{hash}.glb");
        let asset_id = forge_core::AssetId::deterministic(format!(
            "tidewater/harbour-lantern/{name}-idle-pose"
        ));
        upsert_payload(root, &mut module, &path, &bytes, ModuleFileRole::Asset)?;
        module.assets.push(ModuleAsset {
            asset_id,
            file_path: path.clone(),
            sha256: hash,
            dependencies: vec![parent],
        });
        let catalogue = catalog["assets"]
            .as_array_mut()
            .ok_or("Missing catalogue inventory")?;
        let provenance = catalogue
            .iter()
            .find(|entry| entry["id"] == json!(parent))
            .ok_or("Missing parent KayKit provenance")?["provenance"]
            .clone();
        catalogue.push(json!({
            "id": asset_id, "name": display, "kind": "mesh", "derived_from": parent,
            "payload": {"path": path, "sha256": hash, "bytes": bytes.len()},
            "provenance": provenance, "authored_changes": true, "thumbnail": null,
            "durable_source": {"kind": "recipe", "file": {
                "path": recipe_path, "sha256": bytes_sha256(&recipe), "bytes": recipe.len()}},
            "transformations": [{"tool": "scripts/tidewater/prepare-harbour-poses.py", "version": "1",
                "parameters_sha256": bytes_sha256(b"Idle/first_key/default_node_trs") }]
        }));
        bindings.push(GameplayVisualBinding {
            contact_anchor: None,
            animation: None,
            area_id: zone.area_id,
            entity_id: id(name),
            asset: VisualAssetPin {
                asset_id,
                sha256: hash,
            },
            local_transform: Transform::from_translation(Vec3::new(0.0, -0.45, 0.0)),
        });
    }
    bindings.push(GameplayVisualBinding {
        contact_anchor: None,
        animation: None,
        area_id: zone.area_id,
        entity_id: id("pickup"),
        asset: VisualAssetPin {
            asset_id: asset,
            sha256: model_hash,
        },
        local_transform: Transform::IDENTITY,
    });
    upsert_payload(
        root,
        &mut module,
        &catalog_path,
        &serde_json::to_vec(&catalog)?,
        ModuleFileRole::AssetCatalog,
    )?;
    let pins = module
        .assets
        .iter()
        .map(|entry| VisualAssetPin {
            asset_id: entry.asset_id,
            sha256: entry.sha256,
        })
        .collect::<Vec<_>>();
    let request = session.head().prepare_gameplay_visuals(
        Some(bindings.clone()),
        &pins,
        CommandId::deterministic("tidewater/harbour-lantern/visuals"),
    )?;
    session.preview_with_audit(&request, audit.clone())?;
    session.execute_with_audit(&request, audit)?;
    let archive = session.archive_bytes()?;
    upsert_payload(
        root,
        &mut module,
        &zone.archive_path,
        &archive,
        ModuleFileRole::ZoneArchive,
    )?;
    module.gameplay_visuals = bindings;
    module.zones[0].archive_sha256 = bytes_sha256(&archive);
    module.zones[0].head_hash = session.head().content_hash()?;
    module.zones[0].gameplay_sha256 = Some(canonical_json_sha256(&doc)?);
    if let Some(binding) = module
        .vegetation
        .iter_mut()
        .find(|binding| binding.area_id == zone.area_id)
    {
        binding.vegetation_sha256 = session
            .head()
            .effective()?
            .1
            .ok_or("The authored vegetation is missing")?
            .content_hash()?;
    }
    module
        .files
        .sort_by(|left, right| left.path.cmp(&right.path));
    module.module_version = "1.1.0".into();
    descriptor.version.clone_from(&module.module_version);
    descriptor.files.clear();
    module.validate_zone_archive(zone.area_id, &archive)?;
    fs::write(root.join("module.json"), module.to_bytes()?)?;
    orpmod::pack(root, descriptor, output, true)?;
    Ok(())
}

fn reopen(package: &Path, workspace: &Path) -> Result<(), Box<dyn Error>> {
    let module = orpmod::inspect(package, true)?;
    let zone = &module.zones[0];
    fs::create_dir(workspace)?;
    {
        let mut session = FileWorkspaceSession::create(workspace)?;
        import_module_into_workspace(workspace, &mut session, fs::read(package)?, quest_audit()?)?;
        session.save()?;
    }
    let reopened = FileWorkspaceSession::open(workspace)?;
    let saved = reopened.read_zone(zone.area_id)?;
    if saved.head().content_hash()? != zone.head_hash {
        return Err("Studio reopened a different quest revision".into());
    }
    let document = saved
        .head()
        .corrections
        .gameplay
        .as_deref()
        .ok_or("Missing imported quest")?;
    let mut edited = document.clone();
    edited
        .dialogues
        .iter_mut()
        .find(|dialogue| dialogue.id == id("keeper-dialogue"))
        .ok_or("Missing quest dialogue")?
        .nodes[0]
        .text
        .push_str(" Les barques ne vont pas tarder.");
    let command = saved.head().prepare_gameplay(
        Some(edited),
        CommandId::deterministic("tidewater/harbour-lantern/reopen-preview"),
    )?;
    reopened.preview_zone_edit(
        zone.area_id,
        &command,
        CommandId::deterministic("tidewater/harbour-lantern/workspace-preview"),
    )?;
    let pins = module
        .assets
        .iter()
        .map(|entry| VisualAssetPin {
            asset_id: entry.asset_id,
            sha256: entry.sha256,
        })
        .collect::<Vec<_>>();
    let mut visuals = saved
        .head()
        .corrections
        .gameplay_visuals
        .clone()
        .ok_or("Missing quest models")?;
    visuals
        .iter_mut()
        .find(|binding| binding.entity_id == id("pickup"))
        .ok_or("Missing lantern binding")?
        .local_transform
        .translation_m
        .y += 0.1;
    let command = saved.head().prepare_gameplay_visuals(
        Some(visuals),
        &pins,
        CommandId::deterministic("tidewater/harbour-lantern/reopen-model-preview"),
    )?;
    reopened.preview_zone_edit(
        zone.area_id,
        &command,
        CommandId::deterministic("tidewater/harbour-lantern/workspace-model-preview"),
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "workspace": workspace, "area": zone.area_id, "zone_head": zone.head_hash,
            "quests": document.quests.len(), "dialogue_edit_preview": true, "model_edit_preview": true,
        }))?
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    match args.as_slice() {
        [root, descriptor, lantern, output] => stage(root, descriptor, lantern, output),
        [package, workspace] => reopen(package, workspace),
        _ => Err("Expected STAGE DESCRIPTOR LANTERN OUTPUT or PACKAGE WORKSPACE".into()),
    }
}
