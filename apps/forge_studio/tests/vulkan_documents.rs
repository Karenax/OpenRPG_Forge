//! One offline authoring round trip with the supplied, read-only project.
#![cfg(windows)]
#[path = "../src/native_vulkan/snapshot.rs"]
mod snapshot;
use forge_core::{CommandId, document_store::DocumentStore};
use forge_project::{
    authoring::{AuthoringRequest as A, host::AuthoringHost},
    terrain_edit::TerrainAction,
    zone_authoring::{
        ZoneAuthoringHead as Head,
        session::{ZoneAction, ZoneEditSession as Session, ZoneRequest},
    },
};
use forge_world::{
    sampled_terrain::SampledTerrainPlan,
    terrain_brush::{BrushOperation, TerrainBrush},
    terrain_brush_stroke::TerrainBrushStroke,
};
use std::{fs, path::PathBuf};
type Answer<T> = Result<T, Box<dyn std::error::Error>>;

/// Reuse an existing exported document, never save over the original project.
#[test]
#[ignore = "requires FORGE_INTERFACE_ZONE pointing to an exported zone.json"]
fn all_interface_edits_survive_history_and_reopening() -> Answer<()> {
    let path = PathBuf::from(std::env::var_os("FORGE_INTERFACE_ZONE").ok_or("zone absente")?);
    let mut session = Session::from_archive_bytes(&fs::read(path)?)?;
    let initial = session.head().corrections.clone();
    let doc = initial.gameplay.as_deref().ok_or("gameplay absent")?;
    let mut style = doc.game_interface().cloned().unwrap_or_default();
    for id in 1..=34 {
        let screen = style.screens.entry(id).or_default();
        screen.title = format!("Écran {id} du port");
        screen.accent = [80, 120 + id, 215];
        screen.width_percent = 95;
        let key = (1..=64)
            .map(|i| format!("custom-{i}"))
            .find(|key| !screen.parts.contains_key(key))
            .ok_or("écran plein")?;
        let part = screen.parts.entry(key).or_default();
        part.custom = 1;
        part.caption = Some(format!("Repère {id}"));
        part.offset = [15, -12];
        part.size = [120, 110];
        part.rotation = 5;
        part.opacity = 88;
        part.layer = 2;
        part.shadow = true;
        part.version = part.edit_version();
    }
    let modified = doc.with_game_interface(Some(style.clone()))?;
    let edit = session
        .head()
        .prepare_gameplay(Some(modified), CommandId::deterministic("n41-edit"))?;
    let mut stale = edit.clone();
    stale.command_id = CommandId::deterministic("n41-stale");
    let preview = session.preview(&edit)?;
    assert_eq!(session.head().corrections, initial);
    session.execute(&edit)?;
    assert_eq!(session.head().content_hash()?, preview.resulting_hash);
    let changed = session.head().corrections.clone();
    assert!(session.execute(&stale).is_err());
    assert_eq!(session.head().corrections, changed);
    session.execute(&request(session.head(), ZoneAction::Undo)?)?;
    assert_eq!(session.head().corrections, initial);
    let mut reopened = Session::from_archive_bytes(&session.archive_bytes()?)?;
    reopened.execute(&request(reopened.head(), ZoneAction::Redo)?)?;
    let saved = Session::from_archive_bytes(&reopened.archive_bytes()?)?;
    assert_eq!(saved.head().corrections, changed);
    let current = saved
        .head()
        .corrections
        .gameplay
        .as_ref()
        .ok_or("gameplay absent")?;
    assert_eq!(current.game_interface(), Some(&style));
    style.screens.entry(34).or_default().width_percent = 126;
    assert!(current.with_game_interface(Some(style)).is_err());
    Ok(())
}

fn request(h: &Head, action: ZoneAction) -> Answer<ZoneRequest> {
    let hash = h.content_hash()?;
    Ok(ZoneRequest {
        command_id: CommandId::deterministic(format!("roundtrip-{hash}")),
        expected_hash: hash,
        expected_revision: h.revision,
        action,
    })
}
fn ui(h: &Head, screen: u8) -> Answer<ZoneRequest> {
    let mut c = h.corrections.clone();
    let doc = c.gameplay.as_mut().ok_or("gameplay absent")?;
    let mut style = doc.game_interface().cloned().unwrap_or_default();
    let design = style.screens.entry(screen).or_default();
    if screen == 2 {
        design.parts.entry("vital-life".into()).or_default().offset = [12, 8];
        let image = design.parts.entry("custom-1".into()).or_default();
        image.picture=Some("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGMwmHDgPwgzwBgAVLQJ/cVgjd4AAAAASUVORK5CYII=".into());
        image.source_name = Some("sac.png".into());
        image.custom = 2;
        image.version = image.edit_version();
    } else {
        design.title = "Le retour des marées".into();
    }
    **doc = doc.with_game_interface(Some(style))?;
    request(h, ZoneAction::edit(c))
}
fn apply(host: &mut AuthoringHost, h: &Head, request: ZoneRequest) -> Answer<Head> {
    let preview = host.execute(A::PreviewZone {
        request: request.clone(),
    })?;
    assert_eq!(preview.zone_head.as_ref(), Some(h));
    let receipt = preview.zone_receipt.ok_or("aperçu absent")?;
    assert_eq!(receipt.inverse, h.corrections);
    let next = host
        .execute(A::ApplyZone { request })?
        .zone_head
        .ok_or("carte absente")?;
    assert_eq!(next.content_hash()?, receipt.resulting_hash);
    assert_eq!(next.revision, receipt.resulting_revision);
    Ok(next)
}
fn stroke(session: &mut Session, samples: &[u8], x: f32) -> Answer<()> {
    let h = session.head();
    let doc = forge_world::river_projection::project(h)?.terrain;
    let plan = SampledTerrainPlan::from_document(&doc, samples)?;
    let brush = TerrainBrushStroke::single(TerrainBrush {
        x_m: x,
        z_m: 0.,
        radius_m: 12.,
        strength: 1.,
        operation: BrushOperation::RaiseLower { metres: 1. },
    });
    let edit = forge_world::river_projection::prepare_sampled_brush(h, &brush, &plan)?;
    let r = h.prepare_terrain_action(
        TerrainAction::Edit(edit),
        CommandId::deterministic(format!("probe-{x}")),
    )?;
    session.execute(&r)?;
    Ok(())
}

#[test]
#[ignore = "Requires saved N24 scene and FORGE_N28_SOURCE pointing to a local module export"]
fn documents_in_both_orders() -> Answer<()> {
    let export = PathBuf::from(std::env::var_os("FORGE_N28_SOURCE").ok_or("export absent")?);
    let saved = fs::read("../../Preuves-et-analyses/gate10/N24/reprise.json")?;
    let data: serde_json::Value = serde_json::from_slice(&saved)?;
    let zone = data["zone"].as_str().ok_or("zone absente")?.as_bytes();
    assert!(snapshot::proposals(zone, zone)?.is_empty());
    let bytes = fs::read(export.join("zone.json"))?;
    let base = Session::from_archive_bytes(&bytes)?;
    let area_id = base.head().base.terrain.area_id;
    let hash = base
        .head()
        .base
        .terrain
        .sampled_source
        .as_ref()
        .ok_or("relief absent")?
        .samples_sha256;
    let samples = fs::read(export.join("source-blobs").join(format!("{hash}.bin")))?;
    let root = std::env::temp_dir().join(format!("n28-test-{}", std::process::id()));
    fs::create_dir(&root)?;
    let dir = root.join(area_id.to_string());
    fs::create_dir(&dir)?;
    DocumentStore::open(&dir)?.save(None, &bytes)?;
    {
        let mut host = AuthoringHost::new(&root)?;
        let mut h = host
            .execute(A::Open { area_id })?
            .zone_head
            .ok_or("carte absente")?;
        h = apply(&mut host, &h, ui(&h, 2)?)?;
        let initial = snapshot::capture(&mut host, h.content_hash()?)?;
        let mut native = Session::from_archive_bytes(&initial)?;
        stroke(&mut native, &samples, 0.)?;
        let one = native.head().clone();
        stroke(&mut native, &samples, 32.)?;
        let mut queue = snapshot::proposals(&initial, &native.archive_bytes()?)?;
        assert_eq!(queue.len(), 2);
        let first = queue.pop_front().ok_or("commande absente")?;
        snapshot::verify_active(&mut host, &first)?;
        let before = h.clone();
        h = apply(&mut host, &h, first.clone())?;
        assert_eq!(h, one);
        assert!(snapshot::verify_active(&mut host, &first).is_err());
        let next = queue.pop_front().ok_or("suite absente")?;
        snapshot::verify_active(&mut host, &next)?;
        h = apply(&mut host, &h, next.clone())?;
        assert_eq!(&h, native.head());
        h = apply(&mut host, &h, request(&h, ZoneAction::Undo)?)?;
        assert_eq!(h.corrections, one.corrections);
        h = apply(&mut host, &h, request(&h, ZoneAction::Undo)?)?;
        assert_eq!(h.corrections, before.corrections);
        assert!(snapshot::verify_active(&mut host, &next).is_err());
        h = apply(&mut host, &h, request(&h, ZoneAction::Redo)?)?;
        assert_eq!(h.corrections, one.corrections);
        assert_eq!(h.corrections.gameplay, before.corrections.gameplay);
        for screen in [2, 15] {
            if screen == 15 {
                let ground = h.corrections.height_deltas.clone();
                h = apply(&mut host, &h, ui(&h, 15)?)?;
                assert_eq!(h.corrections.height_deltas, ground);
            }
            host.execute(A::Save)?;
            host.execute(A::Close)?;
            let reopened = host
                .execute(A::Open { area_id })?
                .zone_head
                .ok_or("carte absente")?;
            assert_eq!(h, reopened);
            assert_eq!(h.content_hash()?, reopened.content_hash()?);
            h = reopened;
        }
        let mut invalid: serde_json::Value = serde_json::from_slice(&initial)?;
        invalid["head"]["unexpected"] = true.into();
        assert!(snapshot::proposals(&initial, &serde_json::to_vec(&invalid)?).is_err());
        host.execute(A::Close)?;
    }
    fs::remove_dir_all(&root)?;
    Ok(())
}
