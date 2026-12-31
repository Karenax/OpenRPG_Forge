//! Only the shared Studio library resolves Vault paths. The view receives card
//! data and small previews. Accepted GLBs travel directly to Bevy in memory.
use super::*;
#[path = "../../src/authoring_assets/foliage.rs"]
mod foliage;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bevy::asset::{
    AssetApp,
    io::{
        AssetSourceBuilder,
        memory::{Dir, MemoryAssetReader},
    },
};
use forge_studio_frontend::{
    asset_library_native::Library,
    asset_library_protocol::{
        LibraryCard, LibraryModel, LibraryQuery, LibraryRequest as Read, LibraryResponse as Reply,
    },
};
use forge_world::{TerrainGenerationPlan, placement_snap::PlacementSnap};
use serde_json::Value;
use std::{
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
};
enum Task {
    Query(Value),
    Inspect {
        revision: String,
        id: String,
        pack: String,
        token: u64,
        index: usize,
    },
    Place {
        revision: String,
        id: String,
    },
    Restore(Vec<Key>),
}
enum ReplyMsg {
    Page(Answer<Value>),
    Details(Value),
    Models(Answer<Vec<Verified>>),
}
struct Verified {
    foliage: bool,
    #[cfg(atelier)]
    special: bool,
    key: Key,
    bytes: Vec<u8>,
    name: String,
    size: Vec3,
    base: Vec3,
}
enum Action {
    Add(Point, f32, f32),
    Swap(EntityId),
    Open(Box<ZoneEditSession>, ContentHash),
    Replay(Box<ZoneRequest>, Option<EntityId>, String),
}
#[derive(Clone)]
struct Entry {
    foliage: bool,
    #[cfg(atelier)]
    special: bool,
    key: Key,
    name: String,
    size: Vec3,
    base: Vec3,
    scene: Handle<bevy::world_serialization::WorldAsset>,
}
pub(super) struct Catalog {
    send: Sender<Task>,
    receive: Receiver<ReplyMsg>,
    dir: Dir,
    pending: Option<Action>,
    loading: Option<Vec<Entry>>,
    models: std::collections::HashMap<Key, Entry>,
    pub(super) page: Option<Value>,
    pub(super) searches: usize,
}
fn query_str(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_owned()
}
fn search(lib: &mut Library, v: &Value) -> Answer<Value> {
    let query = LibraryQuery {
        text: query_str(v, "text"),
        pack: query_str(v, "pack"),
        family: query_str(v, "family"),
        availability: query_str(v, "availability"),
        sort: query_str(v, "sort"),
        offset: v["offset"].as_u64().unwrap_or_default() as usize,
        limit: 8,
        refresh: v["refresh"] == true,
        ..default()
    };
    let Reply::Page { page } = lib.execute(Read::Search { query })? else {
        return Err("Page du catalogue absente.".into());
    };
    let rev = &page.revision;
    let mut rows = vec![];
    for card in &page.assets {
        let image = if card.has_thumbnail {
            match lib.execute(Read::Thumbnail {
                id: card.id.clone(),
                revision: rev.clone(),
            }) {
                Ok(Reply::Thumbnail { bytes }) => Some(STANDARD.encode(bytes)),
                Err(e) => {
                    eprintln!("N4 vignette {} {e}", card.id);
                    None
                }
                _ => None,
            }
        } else {
            None
        };
        rows.push(json!({"id":card.id,"name":card.name,"pack":card.pack,"family":card.family,"dimensions":card.size.metres,"known":card.size.known,"triangles":card.triangles,"image":image,"place":card.availability=="converted_model","description":card.description}));
    }
    println!(
        "N4 catalogue={} résultats={} vignettes={} révision={rev}",
        page.total_assets,
        page.matched_assets,
        rows.iter().filter(|v| v["image"].is_string()).count()
    );
    Ok(
        json!({"token":v["token"],"revision":rev,"packs":page.facets.packs,"families":page.facets.families,"total":page.total_assets,"count":page.matched_assets,"offset":page.offset,"limit":page.limit,"rows":rows}),
    )
}
fn inspect_card(lib: &mut Library, id: String, pack: String, revision: String) -> Answer<Value> {
    let Reply::Details { detail } = lib.execute(Read::Details {
        id: id.clone(),
        revision: revision.clone(),
    })?
    else {
        return Err("Fiche absente.".into());
    };
    if detail.card.id != id || detail.card.pack != pack {
        return Err("La fiche a changé. Actualisez le catalogue.".into());
    }
    let mut info = json!({"license":detail.license,"revision":revision,"tags":detail.card.tags,"qualified":detail.card.runtime_qualified});
    if detail.card.availability == "converted_model" {
        match lib.execute(Read::Attestations { pack, id, revision }) {
            Ok(Reply::Attestations { attestations }) => {
                info["textures"] = json!(
                    attestations
                        .entries
                        .iter()
                        .map(|a| json!({"family":a.family,"slot":a.slot,"identity":a.identity}))
                        .collect::<Vec<_>>()
                );
                info["packRevision"] = json!(attestations.pack_revision);
                info["hash"] = json!(attestations.model_sha256);
            }
            Err(reason) => {
                eprintln!("N30 attestation: {reason}");
                info["unavailable"] = json!(true);
            }
            _ => return Err("Réponse de provenance inattendue.".into()),
        }
    }
    Ok(info)
}

fn validate(model: LibraryModel, card: &LibraryCard, base: Vec3) -> Answer<Verified> {
    let bytes = model.bytes;
    let key: Key = (
        model.asset_id.to_string().parse().map_err(err)?,
        model.sha256.to_string().parse().map_err(err)?,
    );
    if forge_core::bytes_sha256(&bytes) != key.1
        || forge_assets::governed_import::vault_asset_id(&card.id) != key.0
    {
        return Err("La fiche a changé. Actualisez la bibliothèque.".into());
    }
    let header = bytes
        .get(..20)
        .and_then(|b| b.try_into().ok())
        .ok_or("Modèle incomplet.")?;
    let n = forge_assets::governed_glb_json_length(header, bytes.len() as u64).map_err(err)?;
    forge_assets::validate_governed_glb_json(bytes.get(20..20 + n).ok_or("Modèle tronqué.")?)
        .map_err(err)?;
    let (bytes, foliage) = foliage::adapt(bytes, n)?;
    let budget = forge_engine::source_graph_route::carrier_budget();
    let special =
        forge_assets::source_fragment_glb::source_fragment_declared_in_glb(&bytes, budget)?;
    if (special && !cfg!(atelier))
        || forge_assets::source_decal_glb::source_decal_declared_in_glb(&bytes, budget)?
        || forge_assets::source_graph_glb::source_graph_declared_in_glb(&bytes, budget)?
    {
        return Err("Ce modèle utilise un matériau spécialisé. Ouvrez-le dans le Studio.".into());
    }
    if special {
        if !forge_assets::source_fragment_glb::source_fragment_has_only_lod0_in_glb(&bytes, budget)?
        {
            return Err("Niveaux de détail spécialisés non pris en charge.".into());
        }
        forge_assets::source_fragment_glb::prepare(&bytes)?;
    } else {
        forge_assets::ordinary_texture_roles::validate_bevy_ordinary_glb(&bytes)?;
    }
    let size = Vec3::from_array(card.size.metres.map(|n| n as f32));
    if !card.size.known || !size.is_finite() || size.min_element() <= 0. || !base.is_finite() {
        return Err("Dimensions du modèle à vérifier dans le Studio.".into());
    }
    println!(
        "N4 modèle {} {:?} {} octets {}",
        card.id,
        size,
        bytes.len(),
        key.1
    );
    Ok(Verified {
        foliage,
        #[cfg(atelier)]
        special,
        key,
        bytes,
        name: card.name.clone(),
        size,
        base,
    })
}
fn fetch(lib: &mut Library, req: Read, revision: &str) -> Answer<Verified> {
    let Reply::Model { model } = lib.execute(req)? else {
        return Err("Modèle absent.".into());
    };
    let Reply::Details { detail } = lib.execute(Read::Details {
        id: model.id.clone(),
        revision: revision.to_owned(),
    })?
    else {
        return Err("Fiche absente.".into());
    };
    let base = Vec3::from_array([0, 1, 2].map(|i| {
        detail.details["base_center_meters"][i]
            .as_f64()
            .unwrap_or(0.) as f32
    }));
    validate(model, &detail.card, base)
}
fn restore(lib: &mut Library, refs: Vec<Key>) -> Answer<Vec<Verified>> {
    let Reply::Page { page } = lib.execute(Read::Search {
        query: LibraryQuery {
            limit: 1,
            availability: "converted_model".into(),
            ..default()
        },
    })?
    else {
        return Err("Catalogue indisponible.".into());
    };
    let mut models = vec![];
    for key in refs {
        let req = Read::ModelReference {
            asset_id: key.0.to_string().parse().map_err(err)?,
            sha256: key.1.to_string().parse().map_err(err)?,
        };
        let data = fetch(lib, req, &page.revision)?;
        if data.key != key {
            return Err("La référence sauvegardée a changé.".into());
        }
        models.push(data);
    }
    Ok(models)
}
impl Catalog {
    #[cfg(atelier)]
    pub(super) fn is_special(&self, k: Key) -> bool {
        self.models.get(&k).is_none_or(|m| m.special)
    }
    pub(super) fn new() -> Answer<Self> {
        let (send, tasks) = mpsc::channel();
        let (respond, receive) = mpsc::channel();
        let mut library = Library::new(&vault_root());
        std::thread::Builder::new()
            .name("catalogue-studio".into())
            .spawn(move || {
                while let Ok(task) = tasks.recv() {
                    let reply = match (library.as_mut(), task) {
                        (Err(reason), Task::Query(_)) => ReplyMsg::Page(Err(reason.clone())),
                        (Err(reason), _) => ReplyMsg::Models(Err(reason.clone())),
                        (Ok(lib), task) => match task {
                            Task::Query(v) => ReplyMsg::Page(search(lib, &v)),
                            Task::Inspect {
                                revision,
                                id,
                                pack,
                                token,
                                index,
                            } => {
                                let asset = forge_assets::governed_import::vault_asset_id(&id);
                                let info = inspect_card(lib, id, pack, revision)
                                    .unwrap_or_else(|reason| json!({"error":reason}));
                                ReplyMsg::Details(json!({"token":token,"index":index,"info":info,"asset":asset.to_string()}))
                            }
                            Task::Place { revision, id } => ReplyMsg::Models(
                                fetch(
                                    lib,
                                    Read::Model {
                                        id,
                                        revision: revision.clone(),
                                    },
                                    &revision,
                                )
                                .map(|m| vec![m]),
                            ),
                            Task::Restore(pins) => ReplyMsg::Models(restore(lib, pins)),
                        },
                    };
                    if respond.send(reply).is_err() {
                        break;
                    }
                }
            })
            .map_err(err)?;
        Ok(Self {
            models: default(),
            send,
            receive,
            dir: default(),
            pending: None,
            loading: None,
            page: None,
            searches: 0,
        })
    }
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn search(&mut self, query: &str) -> Answer<()> {
        let v = serde_json::from_str(query).map_err(err)?;
        self.send.send(Task::Query(v)).map_err(err)?;
        self.searches += 1;
        Ok(())
    }
    pub(super) fn inspect(&mut self, query: &str) -> Answer<()> {
        let v: Value = serde_json::from_str(query).map_err(err)?;
        let page = self.page.as_ref().ok_or("Actualisez le catalogue.")?;
        let token = v["token"].as_u64().ok_or("Page absente.")?;
        let index = v["index"].as_u64().ok_or("Choisissez un modèle.")? as usize;
        if page["token"] != token {
            return Ok(());
        }
        let card = page["rows"].get(index).ok_or("Fiche absente.")?;
        self.send
            .send(Task::Inspect {
                revision: query_str(page, "revision"),
                id: query_str(card, "id"),
                pack: query_str(card, "pack"),
                token,
                index,
            })
            .map_err(err)
    }
    pub(super) fn place(
        &mut self,
        request: &str,
        at: Option<Point>,
        selected: Option<EntityId>,
    ) -> Answer<()> {
        let v: Value = serde_json::from_str(request).map_err(err)?;
        let page = self.page.as_ref().ok_or("Actualisez le catalogue.")?;
        if page["token"] != v["token"] {
            return Err("Cette page a changé. Choisissez un modèle.".into());
        }
        let ix = v["index"].as_u64().ok_or("Choisissez un modèle.")? as usize;
        let row = &page["rows"][ix];
        if row["place"] != true {
            return Err("Cette source ne fournit pas de modèle plaçable.".into());
        }
        let action = match at {
            Some(p) => Action::Add(
                p,
                v["scale"].as_f64().unwrap_or(1.) as f32,
                v["grid"].as_f64().unwrap_or_default() as f32,
            ),
            None => Action::Swap(selected.ok_or("Sélectionnez un objet.")?),
        };
        self.send
            .send(Task::Place {
                id: query_str(row, "id"),
                revision: query_str(page, "revision"),
            })
            .map_err(err)?;
        self.pending = Some(action);
        Ok(())
    }
    // A cold reopen may have dropped the last instance of an older model.
    // Resolve only the pins an undo/redo is about to bring back.
    pub(super) fn replay(
        &mut self,
        refs: Vec<Key>,
        request: ZoneRequest,
        selection: Option<EntityId>,
        message: &str,
    ) -> Answer<()> {
        self.send.send(Task::Restore(refs)).map_err(err)?;
        self.pending = Some(Action::Replay(
            Box::new(request),
            selection,
            message.to_owned(),
        ));
        Ok(())
    }
    pub(super) fn reopen(
        &mut self,
        s: ZoneEditSession,
        hash: ContentHash,
        #[cfg(batch)] extra: Vec<Key>,
    ) -> Answer<()> {
        #[cfg(not(batch))]
        let mut refs = vec![];
        #[cfg(batch)]
        let mut refs = extra;
        for t in objects(s.head()) {
            let k = pin(t);
            if !refs.contains(&k) {
                refs.push(k);
            }
        }
        self.send.send(Task::Restore(refs)).map_err(err)?;
        self.pending = Some(Action::Open(Box::new(s), hash));
        Ok(())
    }
}
fn snap(
    w: &World,
    mut t: forge_core::Transform,
    p: Point,
    grid: f32,
    base: Vec3,
) -> Answer<forge_core::Transform> {
    let pos = Quat::from_xyzw(t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w)
        * (base * Vec3::new(t.scale.x, t.scale.y, t.scale.z));
    t.translation_m = p;
    let snap = PlacementSnap {
        grid_step_m: (grid > 0.).then_some(grid),
        surface_offset_m: Some(0.),
    };
    let mut v = if let Some(terrain) =
        w.get_resource::<forge_engine::cell_streaming::ResidentSampledTerrain>()
    {
        snap.resolve_sampled(t, terrain.plan())?
    } else {
        let plan =
            TerrainGenerationPlan::from_document(w.resource::<TerrainRuntimeState>().document())
                .map_err(err)?;
        snap.resolve(t, &plan)?
    };
    v.translation_m = Point::new(
        v.translation_m.x - pos.x,
        v.translation_m.y - pos.y,
        v.translation_m.z - pos.z,
    );
    Ok(v)
}
impl Editor {
    #[cfg(studio24)]
    pub(crate) fn vault_resolver(&self) -> impl FnMut(&ManualPlacement) -> Answer<String> + use<> {
        let dir = self.catalog.dir.clone();
        let mut library = None;
        let mut restored = std::collections::HashSet::new();
        move |placement| {
            let key = pin(placement);
            let name = format!("{}.glb", key.1);
            if !restored.contains(&key) {
                let lib = library
                    .get_or_insert_with(|| Library::new(&vault_root()))
                    .as_mut()
                    .map_err(|e| e.clone())?;
                let model = restore(lib, vec![key])?
                    .pop()
                    .ok_or("Modèle absent du catalogue.")?;
                dir.insert_asset(Path::new(&name), model.bytes);
                restored.insert(key);
            }
            Ok(format!("vault://{name}"))
        }
    }

    pub fn register(&self, app: &mut App) {
        // The imported terrain's opaque shadow pass cannot represent leaf
        // coverage. Never feed it the rectangular backing of a masked leaf.
        foliage::install(app);
        let root = self.catalog.dir.clone();
        #[cfg(studio24)]
        if let Ok(bytes) = std::fs::read(
            vault_root().join("normalized/kaykit/character-pack-adventures-1.0/KayKit-Character-Pack-Adventures-1.0-672074b73ba276876a19e8816ecdc5241817ab47/addons/kaykit_character_pack_adventures/Characters/gltf/Knight.glb"),
        ) && forge_core::bytes_sha256(&bytes).to_string()
            == "60428e3abc09ba83e595d256e3af8c5c976b46cdae599f0802fc82b4a3445168"
        {
            root.insert_asset(Path::new("knight24.glb"), bytes);
        }
        app.register_asset_source(
            "vault",
            AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: root.clone() })),
        );
    }
    pub(super) fn poll_catalog(&mut self, w: &mut World, web: &wry::WebView) -> Answer<()> {
        while let Ok(reply) = self.catalog.receive.try_recv() {
            match reply {
                ReplyMsg::Details(mut data) => {
                    let uses: Vec<_> = objects(self.session.head())
                        .iter()
                        .filter(|p| p.asset_id.to_string() == data["asset"])
                        .map(|p| &p.name)
                        .collect();
                    data["info"]["uses"] = json!(uses.len());
                    data["info"]["examples"] = json!(uses.iter().take(3).collect::<Vec<_>>());
                    web.evaluate_script(&format!("libraryDetail({data})"))
                        .map_err(err)?;
                }
                ReplyMsg::Page(result) => {
                    self.catalog.searches -= 1;
                    let page = result?;
                    web.evaluate_script(&format!("libraryPage({page})"))
                        .map_err(err)?;
                    self.catalog.page = Some(page);
                }
                ReplyMsg::Models(result) => {
                    let mut ready = vec![];
                    for m in result? {
                        let name = format!("{}.glb", m.key.1);
                        self.catalog.dir.insert_asset(Path::new(&name), m.bytes);
                        let scene = w
                            .resource::<AssetServer>()
                            .load(format!("vault://{name}#Scene0"));
                        ready.push(Entry {
                            foliage: m.foliage,
                            #[cfg(atelier)]
                            special: m.special,
                            key: m.key,
                            name: m.name,
                            size: m.size,
                            base: m.base,
                            scene,
                        });
                    }
                    self.catalog.loading = Some(ready);
                }
            }
        }
        let Some(loading) = &self.catalog.loading else {
            return Ok(());
        };
        let server = w.resource::<AssetServer>();
        for m in loading {
            if let Some(bevy::asset::LoadState::Failed(e)) = server.get_load_state(m.scene.id()) {
                eprintln!("Catalogue · échec du modèle {} : {e}", m.key.1);
                return Err(
                    if e.to_string().contains("OPENRPG_source_fragment_program") {
                        "Le matériau de ce modèle nécessite une extension indisponible. Choisissez une autre variante.".into()
                    } else {
                        "Impossible de charger ce modèle. Vérifiez sa fiche dans la bibliothèque du Studio ou choisissez une autre variante.".into()
                    },
                );
            }
            if let Some(bevy::asset::RecursiveDependencyLoadState::Failed(e)) =
                server.get_recursive_dependency_load_state(m.scene.id())
            {
                eprintln!("Catalogue · dépendance du modèle {} : {e}", m.key.1);
                return Err("Texture ou maillage indisponible. Vérifiez les ressources du modèle dans le Studio.".into());
            }
            if !server.is_loaded_with_dependencies(m.scene.id()) {
                return Ok(());
            }
        }
        let ready = self.catalog.loading.take().ok_or("Lecture interrompue.")?;
        let action = self
            .catalog
            .pending
            .take()
            .ok_or("Aucune commande en cours.")?;
        for m in &ready {
            self.catalog
                .dir
                .remove_asset(Path::new(&format!("{}.glb", m.key.1)));
            self.sizes.insert(m.key, (m.size, m.base));
            self.catalog.models.insert(m.key, m.clone());
        }
        if let Action::Replay(request, selection, message) = action {
            return self.apply(w, Change::Edit(*request), selection, &message);
        }
        if let Action::Open(s, hash) = action {
            return self.apply(w, Change::Read(s, hash), None, "Carte rouverte");
        }
        let model = ready.first().ok_or("Modèle absent.")?;
        let h = self.session.head();
        let key = format!("vault:{}:{}", h.content_hash()?, self.session.audit().len());
        #[cfg(studio24)]
        let is_add = matches!(action, Action::Add(..));
        let (sel, edit, msg) = match action {
            Action::Add(p, scale, grid) => {
                let id = EntityId::deterministic(&key);
                let transform = snap(w, tree_transform(p, 0., scale), p, grid, model.base)?;
                let name = model
                    .name
                    .chars()
                    .take(60)
                    .collect::<String>()
                    .trim()
                    .to_owned();
                let placement = ManualPlacement {
                    id,
                    name,
                    asset_id: model.key.0,
                    asset_hash: model.key.1,
                    physics: None,
                    particles: None,
                    local_lights: None,
                    transform,
                    locked: false,
                };
                (id, PlacementEdit::Insert { placement }, "Objet ajouté")
            }
            Action::Swap(id) => {
                let p = objects(h)
                    .iter()
                    .find(|p| p.id == id)
                    .ok_or("Sélectionnez un objet.")?;
                (
                    id,
                    PlacementEdit::ReplaceAsset {
                        ids: vec![id],
                        expected_asset_id: p.asset_id,
                        expected_asset_hash: p.asset_hash,
                        asset_id: model.key.0,
                        asset_hash: model.key.1,
                    },
                    "Modèle remplacé",
                )
            }
            Action::Open(..) | Action::Replay(..) => return Err("Relecture interrompue.".into()),
        };
        let r = h.prepare_placement(CommandId::deterministic(key), edit)?;
        #[cfg(studio24)]
        if h.base.terrain.sampled_source.is_some() {
            let mut candidate =
                ZoneEditSession::from_archive_bytes(&self.session.archive_bytes()?)?;
            candidate.execute(&r)?;
            let archive = candidate.archive_bytes()?;
            if is_add {
                let item = objects(candidate.head())
                    .iter()
                    .find(|p| p.id == sel)
                    .ok_or("Objet absent.")?;
                let entity = w
                    .spawn((
                        bevy::world_serialization::WorldAssetRoot(model.scene.clone()),
                        render_pose(item),
                    ))
                    .id();
                self.pose31 = Some((entity, archive, model.foliage));
                self.refresh = true;
            } else {
                self.transmit(&archive)?;
            }
            return Ok(());
        }
        self.apply(w, Change::Edit(r), Some(sel), msg)
    }
    pub(super) fn vault_tick(&mut self, w: &mut World, web: &wry::WebView) -> Answer<()> {
        let status = self.poll_catalog(w, web);
        if status.is_err() {
            self.catalog.pending = None;
            self.catalog.loading = None;
        }
        status?;
        if !self.catalog.busy() {
            self.advance(w)?
        }
        Ok(())
    }
    pub(super) fn scene(
        &self,
        p: &ManualPlacement,
    ) -> Answer<Handle<bevy::world_serialization::WorldAsset>> {
        self.catalog
            .models
            .get(&pin(p))
            .map(|m| m.scene.clone())
            .ok_or("Ce modèle n’est plus disponible en mémoire.".into())
    }
    pub(super) fn name_for<'a>(&'a self, id: EntityId, default: &'a str) -> &'a str {
        objects(self.session.head())
            .iter()
            .find(|t| t.id == id)
            .and_then(|p| self.catalog.models.get(&pin(p)))
            .map_or(default, |m| &m.name)
    }
    pub(super) fn precision(
        &mut self,
        w: &mut World,
        cmd: &str,
        c: CommandId,
        new_id: EntityId,
    ) -> Answer<()> {
        use forge_world::placement_transform::{self, Axis, RotationSpace};
        let h = self.session.head();
        let id = self.selected.ok_or("Sélectionnez un élément.")?;
        let mut parts = cmd.split_whitespace();
        let op = parts.next().ok_or("Action absente.")?;
        let mut number = || {
            parts
                .next()
                .and_then(|n| n.parse::<f32>().ok())
                .filter(|n| n.is_finite())
                .ok_or("Valeur incorrecte.")
        };
        let mut sel = id;
        let duplicate = op == "copy";
        let req = if let Some(b) = buildings(h).iter().find(|b| b.id == id) {
            let edit = match op {
                "lock" => BuildingEdit::SetLocked {
                    id,
                    locked: !b.locked,
                },
                "copy" => {
                    sel = new_id;
                    let mut p = b.origin_m;
                    p.x += b.dimensions.width_m + 1.;
                    BuildingEdit::Duplicate {
                        id,
                        new_id,
                        name: format!("Maison · {}", self.session.audit().len() + 1),
                        origin_m: p,
                    }
                }
                _ => BuildingEdit::SetPose {
                    id,
                    origin_m: Point::new(number()?, number()?, number()?),
                    yaw_degrees: number()?,
                },
            };
            h.prepare_building(c, edit)?
        } else {
            let t = objects(h)
                .iter()
                .find(|p| p.id == id)
                .ok_or("Objet absent.")?;
            let edit = match op {
                "lock" => PlacementEdit::SetLocked {
                    id,
                    locked: !t.locked,
                },
                "copy" => {
                    sel = new_id;
                    let mut transform = t.transform;
                    let offset = self.sizes[&pin(t)].0.x * t.transform.scale.x + 0.5;
                    transform.translation_m.x += offset;
                    PlacementEdit::Duplicate {
                        source_id: id,
                        id: new_id,
                        transform,
                    }
                }
                _ => {
                    let mut transform = t.transform;
                    transform.translation_m = Point::new(number()?, number()?, number()?);
                    let delta = number()? - angle(t);
                    transform = placement_transform::rotate(
                        transform,
                        Axis::Y,
                        delta,
                        RotationSpace::World,
                    )?;
                    let grid = number()?;
                    if grid >= 0. {
                        let base = self.sizes[&pin(t)].1;
                        transform = snap(w, transform, transform.translation_m, grid, base)?
                    }
                    PlacementEdit::Transform { id, transform }
                }
            };
            h.prepare_placement(c, edit)?
        };
        self.apply(
            w,
            Change::Edit(req),
            Some(sel),
            if duplicate {
                "Copie ajoutée"
            } else if op == "lock" {
                "Verrouillage modifié"
            } else {
                "Position ajustée"
            },
        )
    }
}

impl Editor {
    #[cfg(not(atelier))]
    pub(super) fn check_catalog(
        &mut self,
        w: &mut World,
        web: &wry::WebView,
        work: &Path,
    ) -> Answer<()> {
        if self.step >= 16 {
            return Ok(());
        }
        self.age += 1;
        if self.age < if self.step == 0 { 60 } else { 15 } {
            return Ok(());
        }
        let h = self.session.head();
        let n = self.session.audit().len();
        let expected = [0, 0, 1, 2, 3, 4, 5, 6, 7, 7, 7, 7, 8, 7, 7, 7];
        if expected[self.step] != n && self.age < 90 {
            return Ok(());
        }
        if expected[self.step] != n {
            return Err(format!("Étape {} historique inattendu {n}", self.step));
        }
        let script = match self.step {
            0 => "tool('objects');$('term').value='wooden-barrels-01';browse(0)",
            1 => {
                let page = self.catalog.page.as_ref().ok_or("Catalogue absent.")?;
                let rows = page["rows"].as_array().ok_or("Page absente.")?;
                println!(
                    "N4 sélection {:?}",
                    rows.iter().map(|r| &r["id"]).collect::<Vec<_>>()
                );
                if rows.len() < 2 {
                    return Err("Modèles de contrôle absents.".into());
                }
                "send('zoom -1');send('zoom -1');send('zoom -1');$('factor').value='2';{const dataTransfer=new DataTransfer();$('cards').children[0].dispatchEvent(new DragEvent('dragstart',{dataTransfer}));scene.dispatchEvent(new DragEvent('drop',{dataTransfer,clientX:innerWidth*.53,clientY:innerHeight*.63}))}"
            }
            2 => "$('copy').click()",
            3 => "$('grid').value='0.5';$('ry').value='30';$('pose').click()",
            4 => "tool('objects');$('cards').children[1].click();$('swap').click()",
            5 => "$('lock').click()",
            6 => "$('undo').click()",
            7 => "$('redo').click()",
            8 => {
                self.checkpoint = Some(h.content_hash()?);
                self.terrain_stamp = Some(ground_hash(w)?);
                "$('save').click();tool('objects');$('term').value='barrel';browse(0)"
            }
            9 => {
                if self.saved.is_none() {
                    return Err("Sauvegarde manquante.".into());
                }
                println!("N2 ready 0");
                ""
            }
            10 => {
                if !work.join("ack0").exists() {
                    return Ok(());
                }
                "tool('select')"
            }
            11 => "$('undo').click()",
            12 => "$('open').click();$('confirm').click()",
            13 => {
                let models = objects(h);
                let aligned = models.iter().any(|t| {
                    let p = t.transform.translation_m;
                    (angle(t) - 30.).abs() < 0.01
                        && (p.x * 2. - (p.x * 2.).round()).abs() < 0.01
                        && (p.z * 2. - (p.z * 2.).round()).abs() < 0.01
                });
                if !aligned {
                    return Err("Orientation ou grille non restituée.".into());
                }

                if Some(h.content_hash()?) != self.checkpoint
                    || self.terrain_stamp != Some(ground_hash(w)?)
                    || models.len() != 2
                    || models[0].asset_id == models[1].asset_id
                    || !models.iter().any(|m| m.locked)
                    || self.instances.len() != 2
                {
                    return Err("Réouverture incomplète.".into());
                }
                for (_, entity, _) in &self.instances {
                    let mut nodes = vec![*entity];
                    let mut mesh = false;
                    while let Some(node) = nodes.pop() {
                        mesh |= w.get::<Mesh3d>(node).is_some();
                        if let Some(children) = w.get::<Children>(node) {
                            nodes.extend(children.iter());
                        }
                    }
                    if !mesh {
                        return Err("Maillage absent.".into());
                    }
                }
                println!("N4 références, maillages et verrouillage vérifiés");
                "document.querySelector('#list button').click()"
            }
            14 => {
                if self.selected.is_none() {
                    return Err("Sélection absente.".into());
                }
                println!("N2 ready 1");
                ""
            }
            15 => {
                if !work.join("ack1").exists() {
                    return Ok(());
                }
                "$('close').click()"
            }
            _ => return Ok(()),
        };
        println!("N4 étape {}", self.step);
        self.step += 1;
        self.age = 0;
        web.evaluate_script(script).map_err(err)
    }
}

fn vault_root() -> std::path::PathBuf {
    std::env::var_os("OPENRPG_ASSET_VAULT")
        .unwrap_or_else(|| "OpenRPG_AssetVault".into())
        .into()
}
