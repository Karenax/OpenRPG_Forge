//! Adapter for the local Visual Valley editing probe. Only Forge owns the zone.
use super::{Tools, feedback};
use bevy::prelude::*;
use forge_core::{CommandId, ContentHash, EntityId, Vec3 as Point, document_store::DocumentStore};
use forge_engine::{
    PendingTerrainPartialUpdate, TerrainBrushCursor, TerrainRuntimeState,
    TerrainRuntimeUpdateOutcome, authoring_buildings::BuildingProjection, scene_look::SceneMood,
};
use forge_project::{
    TerrainDocument,
    building::RoomDimensions,
    terrain_edit::{TerrainAction, TerrainEdit, TerrainEditSession},
    zone_authoring::{
        GeneratorStamp, ZoneAuthoringHead,
        buildings::{AuthoredBuilding, BuildingEdit},
        look::{SceneAtmosphere, SceneLook, Weather},
        migration::ZoneMigrationProposal,
        placements::{ManualPlacement, PlacementEdit},
        session::{ZoneEditSession, ZoneRequest},
    },
};
use forge_world::{
    TerrainPartialUpdateRequest,
    terrain_brush::{BrushOperation, TerrainBrush},
    terrain_brush_stroke::TerrainBrushStroke,
    terrain_material_brush::{MaterialBrushOperation, TerrainMaterialBrushStroke},
};
use serde_json::json;
use std::{collections::VecDeque, path::PathBuf};
type Answer<T> = std::result::Result<T, String>;
#[cfg(atelier)]
#[path = "../N5/atelier.rs"]
mod atelier;
#[cfg(catalog)]
#[path = "../N4/catalog.rs"]
mod catalog;
#[cfg(atelier)]
pub fn install_atelier(app: &mut App) {
    atelier::install(app)
}
fn render_pose(t: &ManualPlacement) -> Transform {
    let q = t.transform.rotation;
    Transform::from_translation(pos(t.transform.translation_m))
        .with_rotation(Quat::from_xyzw(q.x, q.y, q.z, q.w))
        .with_scale(pos(t.transform.scale))
}
type Key = (forge_core::AssetId, ContentHash);
type Sizes = std::collections::HashMap<Key, (Vec3, Vec3)>;
fn pin(p: &ManualPlacement) -> Key {
    (p.asset_id, p.asset_hash)
}
#[cfg(not(catalog))]
const PINE: &str = "tree_pineDefaultA.glb";
const PIN: &str = "60d8f352fa3659ed275e06cbddfecf8f92c8effe2977c2f2d7b29b6c9b582e46";
fn asset() -> forge_core::AssetId {
    forge_core::AssetId::deterministic("kenney/nature-kit/tree_pineDefaultA.glb")
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn buildings(h: &ZoneAuthoringHead) -> &[AuthoredBuilding] {
    h.corrections.buildings.as_deref().unwrap_or_default()
}
fn objects(h: &ZoneAuthoringHead) -> &[ManualPlacement] {
    h.corrections.placements.as_deref().unwrap_or_default()
}
fn pos(p: Point) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}
fn angle(p: &ManualPlacement) -> f32 {
    2. * p
        .transform
        .rotation
        .y
        .atan2(p.transform.rotation.w)
        .to_degrees()
}
fn tree_transform(origin: Point, yaw: f32, scale: f32) -> forge_core::Transform {
    let (y, w) = (yaw.to_radians() / 2.).sin_cos();
    forge_core::Transform {
        translation_m: origin,
        rotation: forge_core::UnitQuaternion::new(0., y, 0., w),
        scale: Point::new(scale, scale, scale),
    }
}
fn items<'a>(
    h: &'a ZoneAuthoringHead,
    sizes: &'a Sizes,
) -> impl Iterator<Item = (EntityId, &'a str, Vec3, f32, Vec3)> {
    buildings(h)
        .iter()
        .map(|b| {
            (
                b.id,
                b.name.as_str(),
                pos(b.origin_m),
                b.yaw_degrees,
                Vec3::new(
                    b.dimensions.width_m,
                    b.dimensions.clear_height_m + 0.4,
                    b.dimensions.depth_m,
                ),
            )
        })
        .chain(objects(h).iter().map(move |p| {
            let (size, base) = sizes
                .get(&pin(p))
                .copied()
                .unwrap_or((Vec3::new(0.54, 1.55, 0.54), Vec3::ZERO));
            (
                p.id,
                p.name.as_str(),
                pos(p.transform.translation_m)
                    + render_pose(p).rotation * (base * p.transform.scale.x),
                angle(p),
                size * p.transform.scale.x,
            )
        }))
}
fn pick(
    world: &mut World,
    h: &ZoneAuthoringHead,
    sizes: &Sizes,
    screen: Vec2,
) -> Answer<Option<EntityId>> {
    let (cam, t) = world
        .query_filtered::<(&Camera, &GlobalTransform), (
            With<Camera3d>,
            Without<forge_engine::scene_camera::OffscreenSceneCamera>,
        )>()
        .single(world)
        .map_err(err)?;
    let ray = cam
        .viewport_to_world(
            t,
            screen * cam.logical_viewport_size().ok_or("Vue indisponible")?,
        )
        .map_err(err)?;
    let limit = world
        .resource::<TerrainBrushCursor>()
        .hit
        .map_or(f32::INFINITY, |p| p.distance(ray.origin) + 0.1);
    Ok(items(h, sizes)
        .filter_map(|(id, _, at, yaw, size)| {
            let q = objects(h).iter().find(|p| p.id == id).map_or_else(
                || Quat::from_rotation_y(-yaw.to_radians()),
                |p| render_pose(p).rotation.inverse(),
            );
            let o = q * (ray.origin - at) - Vec3::Y * size.y / 2.;
            let d = q * ray.direction.as_vec3();
            let a = (-size / 2. - o) / d;
            let b = (size / 2. - o) / d;
            let near = a.min(b).max_element().max(0.);
            (near <= a.max(b).min_element() && near < limit).then_some((near, id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id))
}
enum Change {
    Edit(ZoneRequest),
    Read(Box<ZoneEditSession>, ContentHash),
}
struct Pending {
    seq: u64,
    change: Change,
    selected: Option<EntityId>,
    message: String,
}
// WorldSketch is immutable. The gesture archive carries only edits relative to
// its hash-pinned carving, so migration need not duplicate the whole height grid.
use forge_project::TerrainHeightDelta;
fn combine(
    a: &[TerrainHeightDelta],
    b: &[TerrainHeightDelta],
    sign: f32,
) -> Vec<TerrainHeightDelta> {
    let mut grid = std::collections::BTreeMap::new();
    for p in a {
        grid.insert((p.sample_z, p.sample_x), p.delta_m);
    }
    for p in b {
        *grid.entry((p.sample_z, p.sample_x)).or_insert(0.) += sign * p.delta_m;
    }
    grid.into_iter()
        .filter(|(_, v)| *v != 0.)
        .map(|((z, x), v)| TerrainHeightDelta::new(x, z, v))
        .collect()
}
#[cfg(land)]
#[derive(Resource)]
pub struct ValleyRoad(pub Vec<Vec2>);
#[cfg(works)]
#[path = "../N9/works.rs"]
mod works;
#[cfg(studio24)]
pub fn studio_zone() -> Answer<Option<(ZoneEditSession, ContentHash)>> {
    if std::env::var_os("N2_CHECK").is_some() && std::env::var_os("N24_DOCK_CHECK").is_none() {
        return Ok(None);
    }
    let Some(src) = std::env::var_os("FORGE_VULKAN_SNAPSHOT") else {
        return Ok(None);
    };
    let path = PathBuf::from(src).canonicalize().map_err(err)?;
    let tmp = PathBuf::from(std::env::var_os("FORGE_VULKAN_TMP").ok_or("Session Studio absente.")?)
        .canonicalize()
        .map_err(err)?;
    if path.parent() != Some(tmp.as_path()) {
        return Err("Emplacement non autorisé.".into());
    }
    let bytes = std::fs::read(&path).map_err(err)?;
    let stamp = forge_core::bytes_sha256(&bytes);
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    if !name.starts_with("studio-vulkan-") || !name.ends_with(&format!("-{stamp}.json")) {
        return Err("La carte du Studio a changé.".into());
    }
    Ok(Some((ZoneEditSession::from_archive_bytes(&bytes)?, stamp)))
}
pub struct Editor {
    #[cfg(studio24)]
    returning: bool,
    #[cfg(studio24)]
    pose31: Option<(Entity, Vec<u8>, bool)>,
    #[cfg(works)]
    civil: works::Civil,
    sizes: Sizes,
    #[cfg(catalog)]
    catalog: catalog::Catalog,
    #[cfg(atelier)]
    atelier: atelier::Atelier,
    carving: Vec<TerrainHeightDelta>,
    pub(super) session: ZoneEditSession,
    storage: DocumentStore,
    saved: Option<ContentHash>,
    #[cfg(studio24)]
    incoming: Option<ZoneEditSession>,
    #[cfg(studio24)]
    importing: bool,
    clean: ContentHash,
    buildings: BuildingProjection,
    instances: Vec<(EntityId, Entity, Key)>,
    selected: Option<EntityId>,
    queue: VecDeque<String>,
    gesture: Option<String>,
    waiting: Option<Pending>,
    refresh: bool,
    show_selection: bool,
    message: String,
    age: u32,
    step: usize,
    checkpoint: Option<ContentHash>,
    terrain_stamp: Option<ContentHash>,
}
pub fn install(app: &mut App) {
    #[cfg(simulation)]
    works::walk::install(app);
    forge_engine::scene_look::install(app, SceneMood::default());
    app.add_systems(Update, request_close)
        .add_systems(PostUpdate, outline)
        .init_resource::<TerrainBrushCursor>()
        .add_systems(
            PostUpdate,
            forge_engine::update_terrain_brush_cursor.after(TransformSystems::Propagate),
        )
        .add_systems(Last, tick.before(feedback));
}
impl Editor {
    pub fn new(
        terrain: &TerrainDocument,
        #[cfg(land)] recipe: forge_project::VegetationDocument,
        dir: PathBuf,
        #[cfg(studio24)] incoming: Option<(ZoneEditSession, ContentHash)>,
    ) -> Answer<Self> {
        #[cfg(not(catalog))]
        {
            let pin = forge_core::bytes_sha256(
                &std::fs::read(format!(
                    "OpenRPG_AssetVault/normalized/kenney/nature-kit/Models/GLTF format/{PINE}"
                ))
                .map_err(err)?,
            );
            if pin.to_string() != PIN {
                return Err("Le modèle de pin a changé.".into());
            }
        }
        #[cfg(studio24)]
        let source = incoming.as_ref().map(|(zone, _)| &zone.head().base);
        let hash = terrain.content_hash().map_err(err)?;
        let mut seed = terrain.clone();
        let carving = std::mem::take(&mut seed.height_deltas);
        let seed_hash = seed.content_hash().map_err(err)?;
        let archive = TerrainEditSession::new(seed)
            .map_err(err)?
            .archive_bytes()
            .map_err(err)?;
        #[cfg(studio24)]
        let recipe_override = source.map(|base| base.vegetation.clone());
        #[cfg(all(land, not(studio24)))]
        let recipe_override: Option<Option<forge_project::VegetationDocument>> = None;
        let session = ZoneEditSession::from_migration(ZoneMigrationProposal::prepare(
            &archive,
            seed_hash,
            GeneratorStamp {
                name: "WorldSketch-relative".into(),
                version: "1".into(),
                inputs_hash: hash,
            },
            #[cfg(land)]
            recipe_override.unwrap_or(Some(recipe)),
            #[cfg(not(land))]
            None,
        )?)?;
        #[cfg(studio24)]
        let session = if let Some(base) = source
            && base != &session.head().base
        {
            ZoneEditSession::from_migration(ZoneMigrationProposal::prepare(
                &archive,
                seed_hash,
                base.generator.clone(),
                base.vegetation.clone(),
            )?)?
        } else {
            session
        };
        let clean = session.head().content_hash()?;
        #[cfg(studio24)]
        let (dir, incoming) = match incoming {
            Some((zone, stamp)) => {
                if zone.head().base != session.head().base {
                    return Err("Base de terrain incompatible avec cette vue.".into());
                }
                (dir.join("studio").join(stamp.to_string()), Some(zone))
            }
            None => (dir, None),
        };
        std::fs::create_dir_all(&dir).map_err(err)?;
        let storage = DocumentStore::open(&dir).map_err(err)?;
        if storage.pending().map_err(err)?.is_some() {
            return Err("Sauvegarde en attente de récupération.".into());
        }
        let has_save = storage.load().map_err(err)?.is_some();
        #[cfg(studio24)]
        let (session, incoming) = if terrain.sampled_source.is_some() {
            (incoming.ok_or("Révision de terrain absente.")?, None)
        } else {
            (session, incoming)
        };
        let mut queue = VecDeque::new();
        if has_save && terrain.sampled_source.is_none() {
            queue.push_back("open".into());
        }
        #[cfg(studio24)]
        let importing = !has_save && incoming.is_some();
        #[cfg(studio24)]
        if importing {
            queue.push_back("incoming".into());
        }
        println!(
            "N3 base {clean} schéma {} couches {:?}",
            terrain.schema_version,
            terrain
                .material_layers
                .iter()
                .map(|m| &m.id)
                .collect::<Vec<_>>()
        );
        Ok(Self {
            #[cfg(works)]
            civil: default(),
            session,
            storage,
            saved: None,
            #[cfg(studio24)]
            returning: false,
            #[cfg(studio24)]
            pose31: None,
            #[cfg(studio24)]
            incoming: if importing { incoming } else { None },
            #[cfg(studio24)]
            importing,
            clean,
            buildings: default(),
            instances: vec![],
            sizes: default(),
            #[cfg(catalog)]
            catalog: catalog::Catalog::new()?,
            #[cfg(atelier)]
            atelier: Default::default(),
            selected: None,
            queue,
            gesture: None,
            waiting: None,
            refresh: true,
            show_selection: true,
            message: "Carte prête".into(),
            age: 0,
            step: if cfg!(works) { 100 } else { 0 },
            checkpoint: None,
            terrain_stamp: None,
            carving,
        })
    }
    pub fn push(&mut self, s: &str) {
        if let Some(mode) = s.strip_prefix("mode ") {
            self.show_selection = mode == "select";
            #[cfg(works)]
            {
                self.civil.active = mode == "works";
            }
            return;
        }
        if ["aim ", "preview ", "slide "]
            .iter()
            .any(|k| s.starts_with(k) && self.queue.back().is_some_and(|v| v.starts_with(k)))
        {
            self.queue.pop_back();
        }
        self.queue.push_back(s.into());
    }
    fn project(&mut self, w: &mut World) -> Answer<()> {
        let h = self.session.head();
        self.buildings.replace(w, h, false)?;
        w.insert_resource(SceneMood::from_head(h)?);
        self.instances.retain(|(id, e, k)| {
            if objects(h).iter().any(|t| t.id == *id && pin(t) == *k) {
                true
            } else {
                w.despawn(*e);
                false
            }
        });
        for tree in objects(h) {
            let transform = render_pose(tree);
            if let Some((_, e, _)) = self.instances.iter().find(|(id, _, _)| *id == tree.id) {
                w.entity_mut(*e).insert(transform);
            } else {
                #[cfg(catalog)]
                let scene = self.scene(tree)?;
                #[cfg(not(catalog))]
                let scene = w.resource::<AssetServer>().load(format!("{PINE}#Scene0"));
                let e = w
                    .spawn((
                        bevy::world_serialization::WorldAssetRoot(scene),
                        transform,
                        forge_engine::ManualPlacementPart(tree.id),
                    ))
                    .id();
                self.instances.push((tree.id, e, pin(tree)));
            }
        }
        self.selected = self
            .selected
            .filter(|s| items(h, &self.sizes).any(|i| i.0 == *s));
        Ok(())
    }
    fn finish(
        &mut self,
        w: &mut World,
        change: Change,
        selected: Option<EntityId>,
        msg: String,
    ) -> Answer<()> {
        #[cfg(atelier)]
        let opened = matches!(&change, Change::Read(..));
        match change {
            Change::Edit(r) => {
                self.session.execute(&r)?;
                #[cfg(atelier)]
                self.record(Some(&r.action))?;
            }
            Change::Read(session, hash) => {
                self.session = *session;
                #[cfg(atelier)]
                self.record(None)?;
                self.saved = Some(hash);
                #[cfg(studio24)]
                if self.importing {
                    self.importing = false;
                    self.saved = None;
                }
                self.clean = self.session.head().content_hash()?;
            }
        }
        self.selected = selected;
        #[cfg(works)]
        self.publish_works(w)?;
        #[cfg(land)]
        self.project_land(w)?;
        self.project(w)?;
        #[cfg(atelier)]
        self.after_change(opened);
        self.message = msg;
        self.refresh = true;
        println!(
            "N3 {} • {} commandes • {} pièces • {} objets • {}",
            self.message,
            self.session.audit().len(),
            self.buildings.part_count(),
            self.instances.len(),
            self.session.head().content_hash()?
        );
        Ok(())
    }
    fn apply(
        &mut self,
        w: &mut World,
        change: Change,
        selection: Option<EntityId>,
        msg: &str,
    ) -> Answer<()> {
        let h = self.session.head();
        let next = match &change {
            Change::Edit(request) => {
                let receipt = self.session.preview(request)?;
                ZoneAuthoringHead {
                    version: receipt.applied.schema_version(),
                    revision: receipt.resulting_revision,
                    corrections: receipt.applied,
                    ..h.clone()
                }
            }
            Change::Read(s, _) => s.head().clone(),
        };
        #[cfg(catalog)]
        if let Change::Edit(request) = &change
            && matches!(
                request.action,
                forge_project::zone_authoring::session::ZoneAction::Undo
                    | forge_project::zone_authoring::session::ZoneAction::Redo
            )
        {
            let mut missing = Vec::new();
            for placement in objects(&next) {
                let k = pin(placement);
                if !self.sizes.contains_key(&k) && !missing.contains(&k) {
                    missing.push(k)
                }
            }
            if !missing.is_empty() {
                return self
                    .catalog
                    .replay(missing, request.clone(), selection, msg);
            }
        }
        if next.base != h.base
            || objects(&next).iter().any(|t| {
                if cfg!(catalog) {
                    !self.sizes.contains_key(&pin(t))
                } else {
                    t.asset_id != asset() || t.asset_hash.to_string() != PIN
                }
            })
        {
            return Err(
                "Cette sauvegarde ne correspond pas à la vallée ou à son catalogue.".into(),
            );
        }
        SceneMood::from_head(&next)?;
        let effective = next.effective()?;
        #[cfg(land)]
        if h.corrections.density != next.corrections.density {
            w.resource::<forge_engine::VegetationQualityRequest>()
                .validate_vegetation(effective.1.as_ref().ok_or("Végétation absente.")?)
                .map_err(err)?;
        }
        let mut target = effective.0;
        target.height_deltas = combine(&self.carving, &target.height_deltas, 1.);
        let state = w.resource::<TerrainRuntimeState>();
        let doc = state.document();
        #[cfg(works)]
        let target = self.stage_works(&next, target, doc)?;
        if doc.height_deltas == target.height_deltas
            && doc.material_overrides == target.material_overrides
        {
            return self.finish(w, change, selection, msg.to_owned());
        }
        let req = TerrainPartialUpdateRequest {
            base_revision: doc.revision,
            base_document_hash: state.cache().source_document_hash,
            target_document: target,
        };
        let seq = w
            .resource_mut::<PendingTerrainPartialUpdate>()
            .submit_authoring_snapshot(req)
            .map_err(err)?;
        self.waiting = Some(Pending {
            seq,
            change,
            selected: selection,
            message: msg.into(),
        });
        Ok(())
    }
    #[cfg(studio24)]
    fn review31(&mut self, request: &ZoneRequest) -> Answer<()> {
        let mut candidate = ZoneEditSession::from_archive_bytes(&self.session.archive_bytes()?)?;
        candidate.execute(request)?;
        self.transmit(&candidate.archive_bytes()?)
    }

    #[cfg(studio24)]
    fn object31(&mut self, w: &World, body: &str, hits: &[Vec3]) -> Answer<()> {
        use forge_world::placement_transform::{self, Axis, RotationSpace};
        #[derive(serde::Deserialize)]
        struct Edit {
            target: usize,
            op: String,
            yaw: f32,
            factor: f32,
            offset: f32,
        }
        let Edit {
            target,
            op,
            yaw,
            factor,
            offset,
        } = serde_json::from_str(body).map_err(err)?;
        let h = self.session.head();
        let p = objects(h).get(target).ok_or("Sélectionnez un objet.")?;
        let id = p.id;
        let key = format!("object31:{}:{body}:{hits:?}", h.content_hash()?);
        let change = match op.as_str() {
            "lock" => PlacementEdit::SetLocked {
                id,
                locked: !p.locked,
            },
            _ if p.locked => return Err("Déverrouillez cet objet pour le modifier.".into()),
            "remove" => PlacementEdit::Remove { id },
            "adjust" | "move" | "copy" => {
                let mut transform =
                    placement_transform::rotate(p.transform, Axis::Y, yaw, RotationSpace::World)?;
                let s = transform.scale;
                if !(0.05..=30.).contains(&factor) {
                    return Err("Vérifiez le facteur d’échelle.".into());
                }
                transform = placement_transform::set_scale(
                    transform,
                    Point::new(s.x * factor, s.y * factor, s.z * factor),
                )?;
                let at = &mut transform.translation_m;
                if op != "adjust" {
                    let hit = hits.last().ok_or("Cliquez sur le terrain.")?;
                    let terrain =
                        w.resource::<forge_engine::cell_streaming::ResidentSampledTerrain>();
                    let old = terrain
                        .plan()
                        .height_at(at.x.into(), at.z.into())
                        .map_err(err)? as f32;
                    *at = Point::new(hit.x, hit.y + (at.y - old), hit.z);
                }
                at.y += offset;
                if op == "copy" {
                    PlacementEdit::Duplicate {
                        source_id: id,
                        id: EntityId::deterministic(&key),
                        transform,
                    }
                } else {
                    PlacementEdit::Transform { id, transform }
                }
            }
            _ => return Err("Action inconnue.".into()),
        };
        self.review31(&h.prepare_placement(CommandId::deterministic(key), change)?)
    }
    fn action(&mut self, w: &mut World, cmd: &str, hits: &[Vec3]) -> Answer<()> {
        #[cfg(studio24)]
        if self.session.head().base.terrain.sampled_source.is_some() {
            if let Some((entity, bytes, foliage)) = &self.pose31 {
                match cmd {
                    "breeze32" | "calm32" | "map32" if *foliage => {
                        let map = self.session.head().corrections.wind;
                        let wind = if cmd == "map32" {
                            map
                        } else {
                            Some(forge_project::zone_authoring::wind::SceneWindSettings {
                                schema_version: 1,
                                heading_degrees: map.map_or(90., |s| s.heading_degrees),
                                speed_mps: if cmd == "breeze32" { 6. } else { 0. },
                            })
                        };
                        return forge_engine::source_wind::SceneWind::publish(w, wind);
                    }
                    "keep31" => {
                        let data = bytes.clone();
                        return self.transmit(&data);
                    }
                    "cancel31" => {
                        if *foliage {
                            forge_engine::source_wind::SceneWind::publish(
                                w,
                                self.session.head().corrections.wind,
                            )?;
                        }
                        w.despawn(*entity);
                        self.pose31 = None;
                        self.refresh = true;
                        return Ok(());
                    }
                    _ => return Err("Terminez la pose en cours.".into()),
                }
            }
            if let Some(body) = cmd.strip_prefix("object31 ") {
                return self.object31(w, body, hits);
            }
            if let Some(result) = self.works_action(w, cmd, hits) {
                return result;
            }
        }
        #[cfg(simulation)]
        if let Some(result) = self.demo_action(w, cmd) {
            return result;
        }
        let mut args = cmd.split_whitespace();
        let op = args.next().ok_or("Choisissez une action.")?;
        #[cfg(studio24)]
        if self.session.head().base.terrain.sampled_source.is_some()
            && !matches!(
                op,
                "raise"
                    | "lower"
                    | "smooth"
                    | "level"
                    | "paint"
                    | "erase"
                    | "browse"
                    | "place"
                    | "swap"
                    | "inspect30"
            )
        {
            return Err("Cet outil reste disponible dans le Studio.".into());
        }
        let mut number = || {
            args.next()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .ok_or("Vérifiez la valeur saisie.")
        };
        #[cfg(atelier)]
        {
            #[cfg(batch)]
            if let Some(result) = self.batch_action(w, cmd, hits) {
                return result;
            }
            if !matches!(op, "slide" | "release") {
                self.cancel_drag(w);
            }
            #[cfg(scene)]
            if matches!(op, "focus" | "folder" | "branch" | "frameItem") {
                return self.tree_action(w, cmd);
            }
            if matches!(
                op,
                "grab"
                    | "slide"
                    | "release"
                    | "cancel3"
                    | "mode3"
                    | "all"
                    | "plus"
                    | "toggle"
                    | "box"
                    | "clear"
                    | "preview"
                    | "coat"
                    | "discard"
                    | "lock"
                    | "delete"
            ) {
                let id = if matches!(op, "release" | "delete" | "lock" | "coat") {
                    CommandId::deterministic(format!(
                        "n5:{}:{}:{cmd}",
                        self.session.head().content_hash()?,
                        self.session.audit().len()
                    ))
                } else {
                    CommandId::deterministic("n5:preview")
                };
                return self.gesture(w, cmd, id);
            }
            if matches!(op, "undo" | "redo") && self.material_history(op == "redo")? {
                return Ok(());
            }
            if matches!(op, "select" | "item") {
                self.single_selection();
            }
        }
        #[cfg(works)]
        if let Some(result) = self.works_action(w, cmd, hits) {
            return result;
        }
        #[cfg(land)]
        if let Some(result) = self.land_action(w, cmd, hits) {
            return result;
        }
        let h = self.session.head();
        let hash = h.content_hash()?;
        let label = |kind: &str| {
            let mut index = 1;
            while items(h, &self.sizes).any(|(_, name, _, _, _)| name == format!("{kind} {index}"))
            {
                index += 1;
            }
            format!("{kind} {index}")
        };
        let key = format!("n3:{hash}:{}", self.session.audit().len());
        let id = EntityId::deterministic(&key);
        let c = CommandId::deterministic(&key);
        let mut sel = self.selected;
        let point = || {
            hits.last()
                .map(|p| Point::new(p.x, p.y, p.z))
                .ok_or("Visez une surface de terrain.")
        };
        let (r, msg) = match op {
            #[cfg(studio24)]
            "incoming" => {
                let zone = self.incoming.take().ok_or("Carte du Studio absente.")?;
                self.studio_history(&zone)?;
                let stamp = zone.head().content_hash()?;
                if !objects(zone.head()).is_empty() {
                    return self.catalog.reopen(zone, stamp, self.prefab_pins());
                }
                return self.apply(
                    w,
                    Change::Read(Box::new(zone), stamp),
                    None,
                    "Carte du Studio ouverte",
                );
            }
            #[cfg(studio24)]
            "review" => {
                if self.importing || self.waiting.is_some() {
                    return Err("Attendez la fin de la modification.".into());
                }
                let data = if std::env::var_os("FORGE_VULKAN_EMBEDDED").is_some() {
                    self.session.archive_bytes()?
                } else {
                    self.session.head().to_bytes()?
                };
                self.action(w, "save", &[])?;
                self.transmit(&data)?;
                return Ok(());
            }
            "save" => {
                #[cfg(studio24)]
                if self.importing {
                    return Err("Attendez la fin de l’ouverture de la carte.".into());
                }
                #[cfg(atelier)]
                let data = self.envelope()?;
                #[cfg(not(atelier))]
                let data = self.session.archive_bytes()?;
                self.saved = Some(self.storage.save(self.saved, &data).map_err(err)?);
                self.clean = hash;
                #[cfg(atelier)]
                self.stored()?;
                self.message = "Carte enregistrée".into();
                self.refresh = true;
                println!("N3 sauvegarde {hash} {} octets", data.len());
                return Ok(());
            }
            "open" => {
                let record = self
                    .storage
                    .load()
                    .map_err(err)?
                    .ok_or("Aucune sauvegarde.")?;
                #[cfg(atelier)]
                let s = self.restore_envelope(&record.bytes)?;
                #[cfg(not(atelier))]
                let s = ZoneEditSession::from_archive_bytes(&record.bytes)?;
                #[cfg(batch)]
                let extra = self.prefab_pins();
                #[cfg(catalog)]
                let has_objects = !objects(s.head()).is_empty();
                #[cfg(batch)]
                let has_objects = has_objects || !extra.is_empty();
                #[cfg(catalog)]
                if has_objects {
                    if s.head().base != self.session.head().base {
                        return Err("La carte d’origine diffère.".into());
                    }
                    return self.catalog.reopen(
                        s,
                        record.hash,
                        #[cfg(batch)]
                        extra,
                    );
                }
                return self.apply(
                    w,
                    Change::Read(Box::new(s), record.hash),
                    None,
                    "Carte rouverte",
                );
            }
            "select" => {
                let p = Vec2::new(number()?, number()?);
                self.selected = pick(w, h, &self.sizes, p)?;
                self.refresh = true;
                self.message = if self.selected.is_some() {
                    "Sélection active"
                } else {
                    "Sélection effacée"
                }
                .into();
                return Ok(());
            }
            "item" => {
                self.selected = items(h, &self.sizes).nth(number()? as usize).map(|i| i.0);
                self.refresh = true;
                self.message = "Sélection active".into();
                return Ok(());
            }
            "undo" => (
                h.prepare_terrain_action(TerrainAction::Undo, c)?,
                "Modification annulée",
            ),
            "redo" => (
                h.prepare_terrain_action(TerrainAction::Redo, c)?,
                "Modification rétablie",
            ),
            "light" => {
                let minute = number()? as u16;
                let weather = match number()? as u8 {
                    0 => Weather::Clear,
                    1 => Weather::Overcast,
                    _ => Weather::Mist,
                };
                let look = SceneLook {
                    version: 1,
                    project_id: h.base.terrain.project_id,
                    palette: None,
                    atmosphere: Some(SceneAtmosphere {
                        minute,
                        weather,
                        exposure_tenths: number()? as i16,
                        indoor_brightness: 700,
                    }),
                };
                (h.prepare_scene_look(Some(look), c)?, "Ambiance appliquée")
            }
            "house" => {
                let b = AuthoredBuilding {
                    id,
                    name: label("Maison"),
                    generator_version: 1,
                    origin_m: point()?,
                    yaw_degrees: 0.,
                    locked: false,
                    door_offset_override_m: None,
                    dimensions: RoomDimensions {
                        width_m: number()?,
                        depth_m: number()?,
                        clear_height_m: 3.,
                        wall_m: 0.25,
                        slab_m: 0.2,
                        door_width_m: 1.4,
                        door_height_m: 2.2,
                        door_offset_x_m: 0.,
                    },
                };
                sel = Some(id);
                (
                    h.prepare_building(c, BuildingEdit::Insert { building: b })?,
                    "Maison ajoutée",
                )
            }
            #[cfg(catalog)]
            "browse" => {
                return self
                    .catalog
                    .search(cmd.strip_prefix("browse ").ok_or("Recherche absente.")?);
            }
            #[cfg(catalog)]
            "inspect30" => {
                return self
                    .catalog
                    .inspect(cmd.strip_prefix("inspect30 ").ok_or("Fiche absente.")?);
            }
            #[cfg(catalog)]
            "place" | "swap" => {
                let payload = cmd.split_once(' ').ok_or("Action absente.")?.1;
                if op == "swap" && h.base.terrain.sampled_source.is_some() {
                    let v: serde_json::Value = serde_json::from_str(payload).map_err(err)?;
                    let index = v["target"]
                        .as_u64()
                        .ok_or("Sélectionnez un objet dans la scène.")?;
                    let target = objects(h).get(index as usize).ok_or("Sélection périmée.")?;
                    if target.locked
                        || target.physics.is_some()
                        || target.particles.is_some()
                        || target.local_lights.is_some()
                    {
                        return Err("Cet objet est verrouillé ou possède des ressources liées. Examinez-le dans le Studio.".into());
                    }
                    sel = Some(target.id);
                }
                return self.catalog.place(
                    payload,
                    if op == "place" { Some(point()?) } else { None },
                    sel,
                );
            }
            #[cfg(catalog)]
            "copy" | "lock" | "pose" => return self.precision(w, cmd, c, id),
            #[cfg(not(catalog))]
            "pine" => {
                let p = ManualPlacement {
                    id,
                    name: label("Pin"),
                    asset_id: asset(),
                    asset_hash: ContentHash::parse(PIN).map_err(err)?,
                    physics: None,
                    particles: None,
                    local_lights: None,
                    transform: tree_transform(point()?, 0., number()?),
                    locked: false,
                };
                sel = Some(id);
                (
                    h.prepare_placement(c, PlacementEdit::Insert { placement: p })?,
                    "Pin ajouté",
                )
            }
            "rotate" | "move" | "delete" | "resize" => {
                let id = sel.ok_or("Sélectionnez un élément de la carte.")?;
                let delta = if op == "rotate" { number()? } else { 0. };
                let request = if let Some(b) = buildings(h).iter().find(|b| b.id == id) {
                    let edit = match op {
                        "delete" => BuildingEdit::Remove { id },
                        "resize" => BuildingEdit::SetDimensions {
                            id,
                            dimensions: RoomDimensions {
                                width_m: number()?,
                                depth_m: number()?,
                                ..b.dimensions
                            },
                        },
                        _ => BuildingEdit::SetPose {
                            id,
                            origin_m: if op == "move" { point()? } else { b.origin_m },
                            yaw_degrees: (b.yaw_degrees + delta).rem_euclid(360.),
                        },
                    };
                    h.prepare_building(c, edit)?
                } else {
                    let t = objects(h)
                        .iter()
                        .find(|p| p.id == id)
                        .ok_or("Sélection introuvable.")?;
                    let edit = if op == "delete" {
                        PlacementEdit::Remove { id }
                    } else {
                        PlacementEdit::Transform {
                            id,
                            transform: {
                                let mut pose = t.transform;
                                if op == "move" {
                                    pose.translation_m = point()?
                                }
                                if op == "rotate" {
                                    use forge_world::placement_transform::{
                                        Axis, RotationSpace, rotate,
                                    };
                                    pose = rotate(pose, Axis::Y, delta, RotationSpace::World)?;
                                }
                                if op == "resize" {
                                    let n = number()?;
                                    pose.scale = Point::new(n, n, n);
                                }
                                pose
                            },
                        }
                    };
                    h.prepare_placement(c, edit)?
                };
                (
                    request,
                    match op {
                        "delete" => "Élément retiré",
                        "move" => "Élément déplacé",
                        "rotate" => "Orientation modifiée",
                        _ => "Dimensions modifiées",
                    },
                )
            }
            "raise" | "lower" | "smooth" | "level" | "paint" | "erase" => {
                // Even before the first sculpt, the brush must see the migrated schema.
                let raster =
                    w.get_resource::<forge_engine::cell_streaming::ResidentSampledTerrain>();
                let effective;
                if h.base.terrain.sampled_source.is_some() && raster.is_none() {
                    return Err("Patientez pendant le chargement du relief.".into());
                }
                let source = if raster.is_some() {
                    effective = h.effective()?.0;
                    &effective
                } else {
                    w.resource::<TerrainRuntimeState>().document()
                };
                let mut authoring = source.clone();
                authoring.schema_version = h.base.terrain.schema_version;
                let terrain = &authoring;
                let p = point()?;
                let radius_m = number()?;
                let strength = number()?;
                let points = hits.iter().map(|p| [p.x, p.z]).collect();
                let material = matches!(op, "paint" | "erase");
                let edit = if material {
                    let operation = if op == "paint" {
                        MaterialBrushOperation::Paint(
                            terrain
                                .material_layers
                                .get(number()? as usize)
                                .ok_or("Matière inconnue.")?
                                .id
                                .clone(),
                        )
                    } else {
                        MaterialBrushOperation::Erase
                    };
                    let stroke = TerrainMaterialBrushStroke {
                        radius_m,
                        strength,
                        points,
                        operation,
                    };
                    match raster {
                        Some(resident) => stroke.prepare_sampled(resident.plan())?,
                        None => stroke.prepare(terrain)?,
                    }
                } else {
                    let operation = match op {
                        "smooth" => BrushOperation::Smooth,
                        "level" => BrushOperation::Flatten {
                            height_m: hits[0].y,
                        },
                        _ => BrushOperation::RaiseLower {
                            metres: if op == "raise" { 1.5 } else { -1.5 },
                        },
                    };
                    let stroke = TerrainBrushStroke {
                        brush: TerrainBrush {
                            x_m: p.x,
                            z_m: p.z,
                            radius_m,
                            strength,
                            operation,
                        },
                        points,
                    };
                    match raster {
                        Some(resident) => forge_world::river_projection::prepare_sampled_brush(
                            h,
                            &stroke,
                            resident.plan(),
                        )?,
                        None => stroke.prepare(terrain)?,
                    }
                };
                (
                    h.prepare_terrain_action(
                        TerrainAction::Edit(match edit {
                            TerrainEdit::SetHeightDeltas { samples } if raster.is_none() => {
                                TerrainEdit::SetHeightDeltas {
                                    #[cfg(works)]
                                    samples: self.manual_samples(&samples, source)?,
                                    #[cfg(not(works))]
                                    samples: combine(&samples, &self.carving, -1.),
                                }
                            }
                            other => other,
                        }),
                        c,
                    )?,
                    if material {
                        "Sol peint"
                    } else {
                        "Relief modifié"
                    },
                )
            }
            _ => return Err("Action inconnue.".into()),
        };
        #[cfg(studio24)]
        if h.base.terrain.sampled_source.is_some() {
            let mut candidate =
                ZoneEditSession::from_archive_bytes(&self.session.archive_bytes()?)?;
            candidate.execute(&r)?;
            self.transmit(&candidate.archive_bytes()?)?;
            return Ok(());
        }
        self.apply(w, Change::Edit(r), sel, msg)
    }
    #[cfg(studio24)]
    fn transmit(&mut self, data: &[u8]) -> Answer<()> {
        let src = std::env::var_os("FORGE_VULKAN_SNAPSHOT").ok_or("Session Studio absente.")?;
        let dest = PathBuf::from(src).with_extension("review");
        use std::io::Write;
        let mut file = std::fs::File::create_new(&dest).map_err(err)?;
        if let Err(error) = file.write_all(data) {
            drop(file);
            let _ = std::fs::remove_file(dest);
            return Err(err(error));
        }
        self.returning = true;
        Ok(())
    }
    fn advance(&mut self, w: &mut World) -> Answer<()> {
        if let Some(p) = &self.waiting {
            let result = w.resource::<TerrainRuntimeUpdateOutcome>();
            if result.sequence() != Some(p.seq) {
                return Ok(());
            }
            let p = self.waiting.take().ok_or("Commande absente.")?;
            let report = result
                .report()
                .ok_or_else(|| result.error().unwrap_or("Projection refusée.").to_owned())?;
            println!(
                "N3 maillages={} collision={} Rapier={} hash={}",
                report.mesh_chunks().len(),
                report.collider_chunks().len(),
                report.rapier_backends_verified(),
                report.target_document_hash()
            );
            return self.finish(w, p.change, p.selected, p.message);
        }
        if let Some(cmd) = self.gesture.take() {
            let cursor = w.resource::<TerrainBrushCursor>();
            let hits = cursor
                .path_hits
                .iter()
                .copied()
                .collect::<Option<Vec<_>>>()
                .ok_or("Restez sur le terrain pendant le tracé.")?;
            return self.action(w, &cmd, &hits);
        }
        while let Some(cmd) = self.queue.pop_front() {
            if let Some(coords) = cmd.strip_prefix("aim ") {
                let [x, y, r] = numbers(coords)?
                    .try_into()
                    .map_err(|_| "Pointeur invalide.")?;
                let mut cursor = w.resource_mut::<TerrainBrushCursor>();
                cursor.normalized_position = (x >= 0.).then_some(Vec2::new(x, y));
                cursor.radius_m = r;
            } else if cmd.starts_with("browse ") {
                return self.action(w, &cmd, &[]);
            } else if let Some((action, path)) = cmd.split_once('|') {
                let values = numbers(path)?;
                if values.is_empty() || values.len() % 2 != 0 || values.len() > 2048 {
                    return Err("Tracé trop long ou incomplet.".into());
                }
                let mut cursor = w.resource_mut::<TerrainBrushCursor>();
                cursor.pending_positions = values
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| Vec2::new(p[0], p[1]))
                    .collect();
                cursor.normalized_position = cursor.pending_positions.last().copied();
                self.gesture = Some(action.to_owned());
                break;
            } else {
                return self.action(w, &cmd, &[]);
            }
        }
        Ok(())
    }
    fn ready_for_review(&self) -> bool {
        #[cfg(studio24)]
        if self.importing || self.waiting.is_some() {
            return false;
        }
        true
    }
    fn state(&self) -> Answer<String> {
        let h = self.session.head();
        let rows=items(h,&self.sizes).map(|(id,name,p,yaw,size)|{
 #[cfg(catalog)] let name=self.name_for(id,name);
 let object=objects(h).iter().find(|t|t.id==id);
 let locked=object.is_some_and(|t|t.locked)||buildings(h).iter().any(|b|b.id==id&&b.locked);
 let p=object.map_or(p,|t|pos(t.transform.translation_m));
 json!({"locked":locked,"selected":Some(id)==self.selected,"name":name,"at":p.to_array(),"yaw":yaw,"size":size.to_array(),"scale":objects(h).iter().find(|t|t.id==id).map(|t|t.transform.scale.x)})}).collect::<Vec<_>>();
        let a = h.corrections.scene_look.as_ref().and_then(|l| l.atmosphere);
        let light = a.map(|a| {
            [
                i32::from(a.minute),
                a.weather as i32,
                i32::from(a.exposure_tenths),
            ]
        });
        let state = json!({"mapName":crate::map_label(h),"reviewReady":self.ready_for_review(),"rows":rows,"dirty":h.content_hash()?!=self.clean,"saved":self.saved.is_some(),"undo":self.session.can_undo(),"redo":self.session.can_redo(),"label":self.message,"light":light});
        #[cfg(works)]
        let state = self.works_state(state);
        #[cfg(atelier)]
        return self.decorate(state);
        #[cfg(not(atelier))]
        Ok(state.to_string())
    }
}
fn numbers(path: &str) -> Answer<Vec<f32>> {
    path.split_whitespace()
        .map(|x| {
            x.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "Coordonnées invalides.".to_owned())
        })
        .collect()
}
pub(super) fn tick(w: &mut World) -> bevy::prelude::Result {
    let Some(mut t) = w.remove_non_send::<Tools>() else {
        return Ok(());
    };
    let result = tick_tools(w, &mut t);
    w.insert_non_send(t);
    result
}
fn tick_tools(w: &mut World, t: &mut Tools) -> bevy::prelude::Result {
    if t.verified
        && let Some(web) = &t.browser
    {
        let e = &mut t.editor;
        #[cfg(studio24)]
        if t.sampled {
            if e.returning {
                web.evaluate_script("send('close')")?;
            } else if let Err(error) = e.vault_tick(w, web).and_then(|_| e.draw_works(w, web)) {
                web.evaluate_script(&format!("failure({})", json!(error)))?;
            } else if e.refresh {
                let info = e.works_state(json!({"pose":e.pose31.as_ref().map(|p|p.2)}));
                web.evaluate_script(&format!("update31({info})"))?;
                e.refresh = false;
            }
            return Ok(());
        }
        #[cfg(studio24)]
        crate::light::preview(w, e.session.head(), web)?;
        #[cfg(catalog)]
        let outcome = e.vault_tick(w, web);
        #[cfg(not(catalog))]
        let outcome = e.advance(w);
        #[cfg(atelier)]
        let outcome = outcome.and_then(|_| e.render_tools(w, web));
        #[cfg(works)]
        let outcome = outcome.and_then(|_| e.draw_works(w, web));
        #[cfg(simulation)]
        let outcome = outcome.and_then(|_| e.tick_demo(w, web));
        if let Err(error) = outcome {
            eprintln!("N3 {error}");
            if t.check {
                return Err(error.into());
            }
            web.evaluate_script(&format!("failure({})", json!(error)))?;
        }
        #[cfg(studio24)]
        if e.returning {
            web.evaluate_script("send('close')")?;
            return Ok(());
        }
        if e.refresh {
            web.evaluate_script(&format!("sync({})", e.state()?))?;
            e.refresh = false;
        }
        if t.check && e.waiting.is_none() && e.gesture.is_none() && e.queue.is_empty() {
            #[cfg(not(catalog))]
            e.check(w, web, &t.work)?;
            #[cfg(catalog)]
            if !e.catalog.busy() && e.catalog.searches == 0 {
                #[cfg(atelier)]
                e.check_atelier(w, web, &t.work)?;
                #[cfg(not(atelier))]
                e.check_catalog(w, web, &t.work)?;
            }
        }
    }
    Ok(())
}
impl Editor {
    #[cfg(not(catalog))]
    fn check(&mut self, w: &mut World, web: &wry::WebView, work: &std::path::Path) -> Answer<()> {
        if self.step >= 15 {
            return Ok(());
        }
        self.age += 1;
        if self.age < if self.step == 0 { 105 } else { 14 } {
            return Ok(());
        }
        let h = self.session.head();
        let n = self.session.audit().len();
        let expected = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9, 10, 9, 9];
        if n != expected[self.step] {
            return Err(format!("Étape {} historique inattendu {n}", self.step));
        }
        let script = match self.step {
            0 => {
                "tool('soil');document.querySelectorAll('#mats button')[2].click();stroke(.63,.68,.66,.68)"
            }
            1 => "tool('relief');stroke(.63,.68,.66,.68)",
            2 => {
                "tool('objects');{let dataTransfer=new DataTransfer();$('card').dispatchEvent(new DragEvent('dragstart',{dataTransfer}));scene.dispatchEvent(new DragEvent('drop',{dataTransfer,clientX:innerWidth*.32,clientY:innerHeight*.55}))}"
            }
            3 => "tool('build');stroke(.45,.59)",
            4 => "document.getElementById('right').click()",
            5 => "document.getElementById('moveIt').click();stroke(.46,.60)",
            6 => "document.getElementById('undo').click()",
            7 => "document.getElementById('redo').click()",
            8 => "tool('sky');document.getElementById('apply').click()",
            9 => {
                self.checkpoint = Some(h.content_hash()?);
                self.terrain_stamp = Some(ground_hash(w)?);
                "document.getElementById('save').click();tool('soil');aim(.65,.68)"
            }
            10 => {
                if self.saved.is_none() {
                    return Err("Sauvegarde absente".into());
                }
                println!("N2 ready 0");
                ""
            }
            11 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "tool('relief');stroke(.72,.74)"
            }
            12 => {
                "document.getElementById('open').click();document.getElementById('confirm').click()"
            }
            13 => {
                if self.terrain_stamp != Some(ground_hash(w)?)
                    || Some(h.content_hash()?) != self.checkpoint
                    || !self.buildings.ready(w, h.content_hash()?, 1)
                    || self.instances.len() != 1
                    || !w
                        .get::<Children>(self.instances[0].1)
                        .is_some_and(|c| !c.is_empty())
                    || h.corrections.scene_look.is_none()
                    || h.corrections.height_deltas.is_none()
                    || h.corrections.material_overrides.is_none()
                {
                    return Err("Réouverture ou projection incomplète".into());
                }
                "tool('select');stroke(.46,.51)"
            }
            14 => {
                if self.selected != buildings(h).first().map(|b| b.id) {
                    return Err("Sélection absente".into());
                }
                if !work.join("ack1").exists() {
                    if self.age == 14 {
                        println!("N3 réouverture et projection vérifiées");
                        println!("N2 ready 1");
                    }
                    return Ok(());
                }
                "document.getElementById('close').click()"
            }
            _ => return Ok(()),
        };
        println!("N3 étape {}", self.step);
        self.step += 1;
        self.age = 0;
        let drive = r#"window.stroke=(x,y,u=x,v=y)=>{for(const [kind,a,b] of [['pointerdown',x,y],['pointermove',u,v],['pointerup',u,v]]) scene.dispatchEvent(new PointerEvent(kind,{clientX:a*innerWidth,clientY:b*innerHeight,pointerId:1,button:0}))};"#;
        web.evaluate_script(&format!("{drive}{script}"))
            .map_err(err)
    }
}

fn request_close(
    mut requests: MessageReader<bevy::window::WindowCloseRequested>,
    t: NonSend<Tools>,
) -> bevy::prelude::Result {
    if requests.read().count() > 0
        && let Some(web) = &t.browser
    {
        web.evaluate_script("guard('close')")?;
    }
    Ok(())
}
#[cfg_attr(atelier, allow(unused_mut))]
pub(super) fn outline(t: NonSend<Tools>, mut gizmos: Gizmos) {
    #[cfg(studio24)]
    if t.sampled {
        if t.editor.civil.active {
            t.editor.works_outline(&mut gizmos)
        }
        return;
    }
    if !t.editor.show_selection {
        #[cfg(works)]
        if t.editor.civil.active {
            t.editor.works_outline(&mut gizmos);
            return;
        }
        #[cfg(land)]
        t.editor.land_outline(&mut gizmos);
        return;
    }
    let e = &t.editor;
    #[cfg(atelier)]
    e.frame_outline(gizmos);
    #[cfg(not(atelier))]
    if let Some((_, _, at, yaw, size)) =
        items(e.session.head(), &e.sizes).find(|i| Some(i.0) == e.selected)
    {
        let frame = Transform::from_translation(at + Vec3::Y * size.y / 2.)
            .with_rotation(Quat::from_rotation_y(yaw.to_radians()))
            .with_scale(size + Vec3::splat(0.11));
        gizmos.cube(frame, Color::srgb(1., 0.74, 0.28));
    }
}

fn ground_hash(w: &World) -> Answer<ContentHash> {
    let d = w.resource::<TerrainRuntimeState>().document();
    forge_core::canonical_json_sha256(&(&d.height_deltas, &d.material_overrides)).map_err(err)
}
