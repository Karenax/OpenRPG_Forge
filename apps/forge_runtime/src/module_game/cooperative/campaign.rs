//! The campaign lease and durable effects are owned by one storage worker.
use super::{ActionResult, Identity};
use forge_core::{
    AreaId, ContentHash, EntityId, bytes_sha256, canonical_json_bytes, canonical_json_sha256,
    document_store::{DocumentStore, StoredDocument},
};
use forge_delivery::cooperative_status::{
    CampaignRecovery, CampaignRestore,
    recovery::{
        BOTH_DAMAGED, CHANGED, FORMAT, INCOMPATIBLE, INCOMPATIBLE_KEPT, INTACT, INTERRUPTED,
        PENDING_INCOMPATIBLE,
    },
};
use forge_gameplay::{
    ActorRole, CampaignInventoryTransfer, CampaignProgressionTransfer, GameSession, GameState,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Mutex,
        mpsc::{Receiver, SyncSender, TryRecvError, channel, sync_channel},
    },
    thread::{self, JoinHandle},
};

const SCHEMA: &str = "forge.cooperative-campaign.v1";
const MULTI_ZONE_SCHEMA: &str = "forge.cooperative-campaign.v2";

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeatProgress {
    pub(super) applied: u64,
    pub(super) heading: f32,
    pub(super) action: Option<ActionResult>,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub(super) arrival: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) pending_door: Option<PendingDoorRequest>,
}

/// Reliable input awaiting a timed gameplay confirmation. Kept in the campaign
/// so reconnect cannot invent a new cause or repeat a confirmed door effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PendingDoorRequest {
    pub(super) sequence: u64,
    pub(super) door: EntityId,
    pub(super) open: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    schema: String,
    identity: Identity,
    owners: Vec<ContentHash>,
    roster: Vec<EntityId>,
    seats: Vec<SeatProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    world: Option<WorldSave>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WorldSave {
    residence: Vec<AreaId>,
    sessions: BTreeMap<AreaId, serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    sha256: ContentHash,
    checkpoint: Checkpoint,
}

pub(super) struct Campaign {
    requests: SyncSender<CampaignState>,
    results: Mutex<Receiver<Result<(), String>>>,
    worker: JoinHandle<()>,
}

pub(super) struct CampaignState {
    pub(super) residence: Vec<AreaId>,
    pub(super) sessions: BTreeMap<AreaId, GameSession>,
    pub(super) seats: Vec<SeatProgress>,
}

enum SavedCopy {
    Healthy(CampaignState),
    Incompatible(String),
    Corrupt(String),
}

impl Campaign {
    pub(super) fn open(
        path: &Path,
        identity: Identity,
        keys: &[String],
        roster: Vec<EntityId>,
        initial: GameSession,
        recovery: Option<CampaignRecovery>,
        mut open_area: impl FnMut(AreaId) -> Result<GameSession, String>,
    ) -> Result<(Self, CampaignState), String> {
        let store = DocumentStore::open(path).map_err(|error| error.to_string())?;
        let pending = store.pending().map_err(|error| error.to_string())?;
        let saved = store.load().map_err(|error| error.to_string())?;
        let source = match (recovery, saved.as_ref(), pending.as_ref()) {
            (None, _, _) => None,
            (Some(pins), Some(saved), Some(pending)) => {
                if saved.hash == pins.committed && pending.hash == pins.interrupted {
                    Some(pins.restore)
                } else {
                    return Err(CHANGED.into());
                }
            }
            (Some(_), _, _) => return Err(CHANGED.into()),
        };
        let owners = keys
            .iter()
            .map(|key| bytes_sha256(key.as_bytes()))
            .collect::<Vec<_>>();
        let mut revision = saved.as_ref().map(|stored| stored.hash);
        let state = match source {
            None => match (&saved, &pending) {
                (Some(saved), None) => {
                    match inspect(saved, identity, &owners, &roster, &initial, &mut open_area)? {
                        SavedCopy::Healthy(state) => state,
                        SavedCopy::Incompatible(message) | SavedCopy::Corrupt(message) => {
                            return Err(message);
                        }
                    }
                }
                (Some(_), Some(_)) => return Err(INTERRUPTED.into()),
                (None, Some(pending)) => {
                    // Une écriture interrompue ne peut remplacer qu'une génération déjà
                    // validée. Sans génération validée, aucun effet n'a jamais été confirmé :
                    // le fichier de travail est archivé au lieu de bloquer toute reprise.
                    store
                        .recover(None, pending.hash, false)
                        .map_err(|error| error.to_string())?;
                    fresh_state(identity, &roster, initial)
                }
                (None, None) => fresh_state(identity, &roster, initial),
            },
            Some(CampaignRestore::Committed) => {
                let (Some(saved), Some(pending)) = (&saved, &pending) else {
                    return Err(CHANGED.into());
                };
                let state =
                    match inspect(saved, identity, &owners, &roster, &initial, &mut open_area)? {
                        SavedCopy::Healthy(state) => state,
                        SavedCopy::Incompatible(message) | SavedCopy::Corrupt(message) => {
                            return Err(message);
                        }
                    };
                store
                    .recover(revision, pending.hash, false)
                    .map_err(|error| error.to_string())?;
                state
            }
            Some(CampaignRestore::Interrupted) => {
                let (Some(saved), Some(pending)) = (&saved, &pending) else {
                    return Err(CHANGED.into());
                };
                match inspect(saved, identity, &owners, &roster, &initial, &mut open_area)? {
                    SavedCopy::Healthy(_) => return Err(INTACT.into()),
                    SavedCopy::Incompatible(_) => return Err(INCOMPATIBLE_KEPT.into()),
                    SavedCopy::Corrupt(_) => {}
                }
                let state = match inspect(
                    pending,
                    identity,
                    &owners,
                    &roster,
                    &initial,
                    &mut open_area,
                )? {
                    SavedCopy::Healthy(state) => state,
                    SavedCopy::Incompatible(_) => return Err(PENDING_INCOMPATIBLE.into()),
                    SavedCopy::Corrupt(_) => return Err(BOTH_DAMAGED.into()),
                };
                // Both copies are archived before the interrupted write replaces the
                // damaged generation. The worker resumes from the promoted hash only.
                store
                    .recover(revision, pending.hash, true)
                    .map_err(|error| error.to_string())?;
                revision = Some(pending.hash);
                state
            }
        };
        let (requests, write_queue) = sync_channel::<CampaignState>(1);
        let (replies, results) = channel();
        let worker = thread::Builder::new()
            .name("forge-campaign-storage".into())
            .spawn(move || {
                write_checkpoints(&store, revision, &write_queue, &replies, |request| {
                    encode_checkpoint(identity, &owners, &roster, request)
                });
            })
            .map_err(|error| error.to_string())?;
        Ok((
            Self {
                requests,
                results: Mutex::new(results),
                worker,
            },
            state,
        ))
    }

    pub(super) fn stage(&self, state: CampaignState) -> Result<(), String> {
        self.requests
            .try_send(state)
            .map_err(|error| error.to_string())
    }

    pub(super) fn poll(&mut self) -> Result<bool, String> {
        match self
            .results
            .get_mut()
            .map_err(|error| error.to_string())?
            .try_recv()
        {
            Ok(result) => result.map(|()| true),
            Err(TryRecvError::Empty) => Ok(false),
            Err(TryRecvError::Disconnected) => Err("Le stockage de campagne s’est arrêté.".into()),
        }
    }

    pub(super) fn wait(&mut self) -> Result<(), String> {
        self.results
            .get_mut()
            .map_err(|error| error.to_string())?
            .recv()
            .map_err(|error| error.to_string())?
    }

    pub(super) fn finish(self) -> Result<(), String> {
        drop(self.requests);
        self.worker
            .join()
            .map_err(|_| "Le stockage de campagne s’est arrêté.".to_owned())?;
        for result in self
            .results
            .into_inner()
            .map_err(|error| error.to_string())?
            .try_iter()
        {
            result?;
        }
        Ok(())
    }
}

/// Inspect one exact copy with the same envelope, identity, roster, residence,
/// inventory and effect checks as the committed path. An environmental failure
/// (module load, unreachable zone) is returned as `Err` so that it can never
/// authorize promoting the other copy.
fn inspect(
    stored: &StoredDocument,
    identity: Identity,
    owners: &[ContentHash],
    roster: &[EntityId],
    initial: &GameSession,
    open_area: &mut impl FnMut(AreaId) -> Result<GameSession, String>,
) -> Result<SavedCopy, String> {
    let Ok(envelope) = serde_json::from_slice::<Envelope>(&stored.bytes) else {
        // A well-formed envelope with an intact checksum may belong to a
        // newer schema that this runtime cannot deserialize.
        if serde_json::from_slice::<RawEnvelope>(&stored.bytes).is_ok_and(|raw| {
            canonical_json_sha256(&raw.checkpoint).is_ok_and(|hash| hash == raw.sha256)
        }) {
            return Ok(SavedCopy::Incompatible(INCOMPATIBLE.into()));
        }
        return Ok(SavedCopy::Corrupt(FORMAT.into()));
    };
    let Ok(actual) = canonical_json_sha256(&envelope.checkpoint) else {
        return Ok(SavedCopy::Corrupt(FORMAT.into()));
    };
    if envelope.sha256 != actual {
        return Ok(SavedCopy::Corrupt(FORMAT.into()));
    }
    let checkpoint = envelope.checkpoint;
    if !matches!(checkpoint.schema.as_str(), SCHEMA | MULTI_ZONE_SCHEMA)
        || checkpoint.identity != identity
        || checkpoint.owners != owners
        || checkpoint.roster != roster
        || checkpoint.seats.len() != roster.len()
    {
        return Ok(SavedCopy::Incompatible(INCOMPATIBLE.into()));
    }
    if !valid_progress(&checkpoint.seats, roster.len()) {
        return Ok(SavedCopy::Corrupt(FORMAT.into()));
    }
    let world = match (
        checkpoint.schema.as_str(),
        checkpoint.session,
        checkpoint.world,
    ) {
        (SCHEMA, Some(session), None) => WorldSave {
            residence: vec![identity.area; roster.len()],
            sessions: BTreeMap::from([(identity.area, session)]),
        },
        (MULTI_ZONE_SCHEMA, None, Some(world)) => world,
        _ => return Ok(SavedCopy::Corrupt(FORMAT.into())),
    };
    if let Err(message) = validate_residence(
        identity.area,
        roster.len(),
        &world.residence,
        &world.sessions,
    ) {
        return Ok(SavedCopy::Corrupt(message));
    }
    let mut sessions = BTreeMap::new();
    for (area, saved) in world.sessions {
        let area_initial = if area == identity.area {
            initial.clone()
        } else {
            open_area(area)?
        };
        let bytes = match canonical_json_bytes(&saved) {
            Ok(bytes) => bytes,
            Err(error) => return Ok(SavedCopy::Corrupt(error.to_string())),
        };
        if let Err(message) = session_integrity(&bytes) {
            return Ok(SavedCopy::Corrupt(message));
        }
        match area_initial.resume_cooperative(&bytes) {
            Ok(session) => {
                sessions.insert(area, session);
            }
            Err(error) => return Ok(SavedCopy::Incompatible(error.to_string())),
        }
    }
    if let Err(message) = validate_inventory_transfers(&sessions) {
        return Ok(SavedCopy::Corrupt(message));
    }
    if let Err(message) = validate_progression_transfers(&sessions, &world.residence) {
        return Ok(SavedCopy::Corrupt(message));
    }
    if !valid_pending_doors(&checkpoint.seats, roster, &world.residence, &sessions) {
        return Ok(SavedCopy::Corrupt(
            "Geste de porte et place de campagne incohérents.".into(),
        ));
    }
    Ok(SavedCopy::Healthy(CampaignState {
        residence: world.residence,
        sessions,
        seats: checkpoint.seats,
    }))
}

#[derive(Deserialize)]
struct RawEnvelope {
    sha256: ContentHash,
    checkpoint: serde_json::Value,
}

/// The nested save carries its own canonical state hash. A mismatch is damage,
/// not a module disagreement, so it must not block the explicit promotion.
#[derive(Deserialize)]
struct NestedSave {
    state_hash: ContentHash,
    state: serde_json::Value,
}

fn session_integrity(bytes: &[u8]) -> Result<(), String> {
    let save: NestedSave = serde_json::from_slice(bytes).map_err(|_| FORMAT.to_owned())?;
    let actual = match serde_json::from_value::<GameState>(save.state.clone()) {
        Ok(state) => canonical_json_sha256(&state),
        Err(_) => canonical_json_sha256(&save.state),
    }
    .map_err(|_| FORMAT.to_owned())?;
    if actual != save.state_hash {
        return Err(FORMAT.to_owned());
    }
    Ok(())
}

fn fresh_state(identity: Identity, roster: &[EntityId], initial: GameSession) -> CampaignState {
    CampaignState {
        residence: vec![identity.area; roster.len()],
        sessions: BTreeMap::from([(identity.area, initial)]),
        seats: vec![SeatProgress::default(); roster.len()],
    }
}

fn write_checkpoints(
    store: &DocumentStore,
    mut revision: Option<ContentHash>,
    requests: &Receiver<CampaignState>,
    replies: &std::sync::mpsc::Sender<Result<(), String>>,
    encode: impl Fn(CampaignState) -> Result<Vec<u8>, String>,
) {
    while let Ok(request) = requests.recv() {
        let saved = encode(request).and_then(|bytes| {
            store
                .save(revision, &bytes)
                .map_err(|error| error.to_string())
        });
        match saved {
            Ok(updated) => {
                revision = Some(updated);
                if replies.send(Ok(())).is_err() {
                    break;
                }
            }
            Err(error) => {
                let _ = replies.send(Err(error));
                break;
            }
        }
    }
}

fn encode_checkpoint(
    identity: Identity,
    owners: &[ContentHash],
    roster: &[EntityId],
    state: CampaignState,
) -> Result<Vec<u8>, String> {
    if !valid_progress(&state.seats, roster.len()) {
        return Err("État des places coopératives invalide.".into());
    }
    validate_residence(
        identity.area,
        roster.len(),
        &state.residence,
        &state.sessions,
    )?;
    validate_inventory_transfers(&state.sessions)?;
    validate_progression_transfers(&state.sessions, &state.residence)?;
    let mut sessions = BTreeMap::new();
    for (area, session) in state.sessions {
        if session.document().area_id != area {
            return Err("Carte incompatible avec son état de jeu.".into());
        }
        let bytes = session
            .save_cooperative_bytes()
            .map_err(|error| error.to_string())?;
        sessions.insert(area, json(&bytes)?);
    }
    let (schema, session, world) = if sessions.len() == 1 {
        (SCHEMA, sessions.remove(&identity.area), None)
    } else {
        (
            MULTI_ZONE_SCHEMA,
            None,
            Some(WorldSave {
                residence: state.residence,
                sessions,
            }),
        )
    };
    let checkpoint = Checkpoint {
        schema: schema.into(),
        identity,
        owners: owners.to_vec(),
        roster: roster.to_vec(),
        seats: state.seats,
        session,
        world,
    };
    let sha256 = canonical_json_sha256(&checkpoint).map_err(|error| error.to_string())?;
    canonical_json_bytes(&Envelope { sha256, checkpoint }).map_err(|error| error.to_string())
}

fn validate_inventory_transfers(sessions: &BTreeMap<AreaId, GameSession>) -> Result<(), String> {
    let invalid = || "Les transferts d’inventaire de la campagne sont incohérents.".to_owned();
    let mut pairs = BTreeMap::<u64, (&CampaignInventoryTransfer, u8)>::new();
    for (&area, session) in sessions {
        for transfer in session.campaign_inventory_transfers() {
            let side = if area == transfer.origin {
                1
            } else if area == transfer.destination {
                2
            } else {
                return Err(invalid());
            };
            let (record, sides) = pairs.entry(transfer.sequence).or_insert((transfer, 0));
            if *record != transfer || *sides & side != 0 {
                return Err(invalid());
            }
            *sides |= side;
        }
    }
    let place = |session: &GameSession, actor| {
        session
            .document()
            .actors
            .iter()
            .filter(|definition| definition.role == ActorRole::Player)
            .position(|definition| definition.id == actor)
    };
    for ((sequence, (transfer, sides)), expected) in pairs.into_iter().zip(1..=u64::MAX) {
        if sequence != expected || sides != 3 {
            return Err(invalid());
        }
        let origin = &sessions[&transfer.origin];
        let destination = &sessions[&transfer.destination];
        if place(origin, transfer.departing_actor)
            .zip(place(destination, transfer.arriving_actor))
            .is_none_or(|(origin, destination)| origin != destination)
            || transfer.items.keys().any(|item| {
                origin
                    .document()
                    .item(*item)
                    .zip(destination.document().item(*item))
                    .is_none_or(|(left, right)| !left.compatible_inventory_item(right))
            })
        {
            return Err(invalid());
        }
    }
    Ok(())
}

/// An experience total crosses only from its residence and is reset at the
/// origin, with or without simulation rules: the ledger lives in the shared game
/// state. Only the residence may own a gained total.
fn validate_progression_transfers(
    sessions: &BTreeMap<AreaId, GameSession>,
    residence: &[AreaId],
) -> Result<(), String> {
    let invalid = || "Les transferts de progression de la campagne sont incohérents.".to_owned();
    let mut pairs = BTreeMap::<u64, (&CampaignProgressionTransfer, u8)>::new();
    for (&area, session) in sessions {
        for transfer in session.campaign_progression_transfers() {
            let side = if area == transfer.origin {
                1
            } else if area == transfer.destination {
                2
            } else {
                return Err(invalid());
            };
            let (record, sides) = pairs.entry(transfer.sequence).or_insert((transfer, 0));
            if *record != transfer || *sides & side != 0 {
                return Err(invalid());
            }
            *sides |= side;
        }
    }
    let place = |session: &GameSession, actor| {
        session
            .document()
            .actors
            .iter()
            .filter(|definition| definition.role == ActorRole::Player)
            .position(|definition| definition.id == actor)
    };
    for ((sequence, (transfer, sides)), expected) in pairs.into_iter().zip(1..=u64::MAX) {
        let (Some(origin), Some(destination)) = (
            sessions.get(&transfer.origin),
            sessions.get(&transfer.destination),
        ) else {
            return Err(invalid());
        };
        if sequence != expected
            || sides != 3
            || transfer.experience == 0
            || transfer.origin == transfer.destination
            || origin.document().area_id != transfer.origin
            || destination.document().area_id != transfer.destination
            || place(origin, transfer.departing_actor)
                .zip(place(destination, transfer.arriving_actor))
                .is_none_or(|(origin, destination)| origin != destination)
        {
            return Err(invalid());
        }
    }
    // Only the residence owns a gained total: every other hosted area must keep
    // that seat at zero, so a later crossing cannot move the same experience.
    for (seat, area) in residence.iter().enumerate() {
        for (&other, session) in sessions {
            if other == *area {
                continue;
            }
            let actor = session
                .document()
                .actors
                .iter()
                .filter(|definition| definition.role == ActorRole::Player)
                .nth(seat)
                .map(|definition| definition.id)
                .ok_or_else(invalid)?;
            if session.actor_experience(actor) != Some(0) {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn valid_progress(seats: &[SeatProgress], count: usize) -> bool {
    seats.len() == count
        && seats.iter().all(|seat| {
            seat.heading.is_finite()
                && seat
                    .action
                    .is_none_or(|action| action.sequence <= seat.applied)
                && seat
                    .pending_door
                    .is_none_or(|pending| pending.sequence > 0 && pending.sequence <= seat.applied)
        })
}

fn valid_pending_doors(
    seats: &[SeatProgress],
    roster: &[EntityId],
    residence: &[AreaId],
    sessions: &BTreeMap<AreaId, GameSession>,
) -> bool {
    if seats.len() != roster.len() || seats.len() != residence.len() {
        return false;
    }
    for (area, session) in sessions {
        let pending = session
            .state()
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.door_gesture.as_ref());
        let matching = seats
            .iter()
            .enumerate()
            .filter(|(index, seat)| residence[*index] == *area && seat.pending_door.is_some())
            .collect::<Vec<_>>();
        match (pending, matching.as_slice()) {
            (None, []) => (),
            (Some(gesture), [(index, seat)]) => {
                let Some(request) = seat.pending_door else {
                    return false;
                };
                if gesture.actor != roster[*index]
                    || gesture.door != request.door
                    || gesture.open != request.open
                    || gesture.cause
                        != forge_core::CommandId::deterministic(format!(
                            "coop:{}:{}",
                            gesture.actor, request.sequence
                        ))
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn validate_residence<T>(
    entry: AreaId,
    seat_count: usize,
    residence: &[AreaId],
    sessions: &BTreeMap<AreaId, T>,
) -> Result<(), String> {
    if residence.len() != seat_count
        || !sessions.contains_key(&entry)
        || residence.iter().any(|area| !sessions.contains_key(area))
    {
        return Err("La campagne doit associer chaque place à une zone enregistrée.".into());
    }
    Ok(())
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{ModuleId, Vec3};
    use forge_delivery::cooperative_status::CampaignRestore;
    use forge_gameplay::{
        ActorDefinition, ActorRole, GAMEPLAY_SCHEMA, GAMEPLAY_VERSION, GameSession,
        GameplayDocument, RulesProfile,
    };
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };

    type Fixture = (Identity, Vec<String>, Vec<EntityId>, GameSession);

    #[test]
    fn legacy_seat_progress_round_trips_without_pending_door_field() {
        let value = serde_json::json!({"applied": 4, "heading": 0.0, "action": null});
        let decoded: SeatProgress = serde_json::from_value(value.clone()).unwrap();
        assert!(decoded.pending_door.is_none());
        assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    }

    fn fixture_keys() -> Vec<String> {
        vec!["a".repeat(32), "b".repeat(32)]
    }

    fn fixture_parts(head: ContentHash, keys: &[String]) -> Fixture {
        let area = AreaId::deterministic("campaign-storage/area");
        let player = EntityId::deterministic("campaign-storage/player");
        let guest = EntityId::deterministic("campaign-storage/guest");
        let document = GameplayDocument {
            narrative: None,
            factions: None,
            simulation: None,
            scripting: None,
            cinematics: None,
            audio: None,
            creator: None,
            schema: GAMEPLAY_SCHEMA.into(),
            version: GAMEPLAY_VERSION,
            module_id: ModuleId::deterministic("campaign-storage/module"),
            area_id: area,
            profile: RulesProfile {
                id: "forge.campaign-storage-test".into(),
                version: 1,
                interaction_range_m: 3.0,
                attack_range_m: 2.0,
                attack_damage: 20,
                attack_stamina_cost: 5,
                max_stamina: 100,
                max_action_receipts: 32,
                max_events_per_tick: 32,
                environment: None,
            },
            player,
            actors: vec![ActorDefinition {
                id: player,
                name: "Joueuse".into(),
                role: ActorRole::Player,
                position: Vec3::ZERO,
                max_vitality: 100,
                protection: 0,
                inventory_capacity: 4,
                dialogue: None,
                patrol: vec![],
                flees_danger: false,
            }],
            items: vec![],
            objects: vec![],
            places: vec![],
            dialogues: vec![],
            quests: vec![],
        };
        let initial = GameSession::new_cooperative_party(document, head, &[(guest, Vec3::ZERO)])
            .expect("deux places coopératives");
        (
            Identity {
                version: 1,
                manifest: bytes_sha256(b"campaign-storage/manifest"),
                area,
                head,
                extended: false,
                gesture: false,
            },
            keys.to_vec(),
            vec![player, guest],
            initial,
        )
    }

    fn fixture() -> Fixture {
        fixture_parts(bytes_sha256(b"campaign-storage/head"), &fixture_keys())
    }

    fn fixture_with_head(seed: &str) -> Fixture {
        fixture_parts(bytes_sha256(seed.as_bytes()), &fixture_keys())
    }

    fn fixture_with_owners(keys: &[String]) -> Fixture {
        fixture_parts(bytes_sha256(b"campaign-storage/head"), keys)
    }

    fn open_with(
        path: &Path,
        fixture: Fixture,
        recovery: Option<CampaignRecovery>,
    ) -> Result<(Campaign, CampaignState), String> {
        let (identity, keys, roster, initial) = fixture;
        Campaign::open(path, identity, &keys, roster, initial, recovery, |_| {
            unreachable!("une seule zone est enregistrée")
        })
    }

    fn open_campaign(path: &Path) -> Result<(Campaign, CampaignState), String> {
        open_with(path, fixture(), None)
    }

    fn save_generation(path: &Path, fixture: Fixture, applied: u64) -> Vec<u8> {
        let (campaign, mut state) = open_with(path, fixture, None).expect("campagne neuve");
        state.seats[0].applied = applied;
        campaign.stage(state).expect("génération préparée");
        campaign.finish().expect("génération enregistrée");
        fs::read(path.join("authoring.json")).expect("génération validée")
    }

    fn other_generation(applied: u64) -> Vec<u8> {
        generation_with(fixture(), applied)
    }

    fn generation_with(fixture: Fixture, applied: u64) -> Vec<u8> {
        let root = directory("generation");
        let bytes = save_generation(&root, fixture, applied);
        fs::remove_dir_all(&root).expect("nettoyage de la génération");
        bytes
    }

    fn recovery_pins(
        committed: &[u8],
        pending: &[u8],
        restore: CampaignRestore,
    ) -> CampaignRecovery {
        CampaignRecovery {
            committed: bytes_sha256(committed),
            interrupted: bytes_sha256(pending),
            restore,
        }
    }

    fn recovery_archives(root: &Path) -> Vec<String> {
        fs::read_dir(root)
            .expect("lecture du dossier de campagne")
            .map(|entry| entry.expect("entrée de campagne").file_name())
            .filter_map(|name| name.into_string().ok())
            .filter(|name| name.starts_with("recovery-"))
            .collect()
    }

    fn directory(name: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "forge-campaign-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("dossier de campagne de test");
        path
    }

    #[test]
    fn interrupted_initial_write_is_archived_instead_of_blocking_every_resume() {
        let root = directory("initial");
        let partial = b"{".to_vec();
        fs::write(root.join("authoring.pending"), &partial).expect("écriture interrompue");

        let (campaign, state) = open_campaign(&root)
            .expect("une écriture initiale interrompue ne bloque pas la partie");
        assert_eq!(state.sessions.len(), 1);
        assert!(
            state
                .residence
                .iter()
                .all(|area| state.sessions.contains_key(area))
        );
        assert!(
            state
                .seats
                .iter()
                .all(|seat| seat.applied == 0 && seat.action.is_none())
        );
        assert!(!root.join("authoring.pending").exists());
        let archives = fs::read_dir(&root)
            .expect("lecture du dossier de campagne")
            .map(|entry| entry.expect("entrée de campagne").file_name())
            .filter(|name| name.to_string_lossy().starts_with("recovery-"))
            .collect::<Vec<_>>();
        assert_eq!(archives.len(), 1);
        assert_eq!(
            fs::read(root.join(&archives[0])).expect("archive de reprise"),
            partial
        );
        campaign.finish().expect("stockage de campagne au repos");
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn interrupted_write_over_a_validated_generation_still_requires_explicit_recovery() {
        let root = directory("validated");
        let (campaign, state) = open_campaign(&root).expect("campagne neuve");
        campaign.stage(state).expect("première génération");
        campaign.finish().expect("première génération enregistrée");
        let committed = fs::read(root.join("authoring.json")).expect("génération validée");
        let partial = b"{".to_vec();
        fs::write(root.join("authoring.pending"), &partial).expect("écriture interrompue");

        match open_campaign(&root) {
            Ok(_) => panic!("une écriture interrompue a ouvert la campagne sans reprise"),
            Err(error) => assert!(error.contains("interrompue"), "{error}"),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération validée"),
            committed
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("écriture interrompue"),
            partial
        );
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn validated_single_zone_campaign_reopens_with_its_confirmed_state() {
        let root = directory("reopen");
        let (campaign, state) = open_campaign(&root).expect("campagne neuve");
        campaign.stage(state).expect("première génération");
        campaign.finish().expect("première génération enregistrée");
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("authoring.json")).expect("génération"))
                .expect("enveloppe de campagne");
        assert_eq!(
            saved["checkpoint"]["schema"].as_str(),
            Some("forge.cooperative-campaign.v1")
        );

        let (campaign, restored) =
            open_campaign(&root).expect("réouverture d'une campagne validée");
        assert_eq!(restored.sessions.len(), 1);
        assert_eq!(restored.residence.len(), 2);
        assert!(
            restored
                .seats
                .iter()
                .all(|seat| seat.applied == 0 && seat.action.is_none())
        );
        campaign.finish().expect("stockage de campagne au repos");
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn explicit_host_choice_restores_a_healthy_interrupted_copy_over_a_damaged_generation() {
        let root = directory("promote");
        let committed = save_generation(&root, fixture(), 0);
        let pending = other_generation(7);
        let damaged = b"{".to_vec();
        fs::write(root.join("authoring.json"), &damaged).expect("génération endommagée");
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");
        assert_ne!(bytes_sha256(&committed), bytes_sha256(&damaged));

        let selection = recovery_pins(&damaged, &pending, CampaignRestore::Interrupted);
        let (campaign, mut restored) =
            open_with(&root, fixture(), Some(selection)).expect("reprise explicite de l’hôte");
        assert_eq!(restored.seats[0].applied, 7);
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération restaurée"),
            pending
        );
        assert!(!root.join("authoring.pending").exists());
        let archives = recovery_archives(&root);
        assert_eq!(archives.len(), 2, "{archives:?}");
        let corrupted_archive = format!("recovery-{}.json", bytes_sha256(&damaged));
        let pending_archive = format!("recovery-{}.json", bytes_sha256(&pending));
        assert!(archives.contains(&corrupted_archive), "{archives:?}");
        assert!(archives.contains(&pending_archive), "{archives:?}");
        assert_eq!(
            fs::read(root.join(&corrupted_archive)).expect("archive de la génération endommagée"),
            damaged
        );
        assert_eq!(
            fs::read(root.join(&pending_archive)).expect("archive de la copie interrompue"),
            pending
        );

        // The storage worker must resume from the promoted hash, not the damaged one.
        restored.seats[0].applied = 9;
        campaign.stage(restored).expect("génération suivante");
        campaign.finish().expect("enregistrement après promotion");
        let (campaign, reopened) = open_campaign(&root).expect("réouverture après promotion");
        assert_eq!(reopened.seats[0].applied, 9);
        campaign.finish().expect("stockage de campagne au repos");
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn interrupted_copy_never_replaces_an_intact_validated_generation() {
        let root = directory("intact");
        let committed = save_generation(&root, fixture(), 0);
        let pending = other_generation(7);
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");

        let selection = recovery_pins(&committed, &pending, CampaignRestore::Interrupted);
        match open_with(&root, fixture(), Some(selection)) {
            Ok(_) => panic!("une copie interrompue a remplacé une sauvegarde intacte"),
            Err(error) => assert!(error.contains("intacte"), "{error}"),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération validée"),
            committed
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie interrompue"),
            pending
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn incompatible_validated_generation_is_never_replaced_by_the_interrupted_copy() {
        let root = directory("foreign-committed");
        let foreign = save_generation(&root, fixture_with_head("campaign-storage/other-head"), 0);
        let pending = other_generation(7);
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");

        let selection = recovery_pins(&foreign, &pending, CampaignRestore::Interrupted);
        match open_with(&root, fixture(), Some(selection)) {
            Ok(_) => panic!("une campagne d’un autre module a été remplacée"),
            Err(error) => assert!(
                error.contains("ne correspond pas à cette partie"),
                "{error}"
            ),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération étrangère"),
            foreign
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie interrompue"),
            pending
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn interrupted_copy_with_other_owners_is_refused_without_mutation() {
        let root = directory("foreign-pending");
        let damaged = b"{".to_vec();
        fs::write(root.join("authoring.json"), &damaged).expect("génération endommagée");
        let foreign = generation_with(fixture_with_owners(&["c".repeat(32), "d".repeat(32)]), 7);
        fs::write(root.join("authoring.pending"), &foreign).expect("copie interrompue");

        let selection = recovery_pins(&damaged, &foreign, CampaignRestore::Interrupted);
        match open_with(&root, fixture(), Some(selection)) {
            Ok(_) => panic!("une copie aux accès différents a été restaurée"),
            Err(error) => assert!(
                error.contains("copie interrompue ne correspond pas"),
                "{error}"
            ),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération endommagée"),
            damaged
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie interrompue"),
            foreign
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn both_damaged_copies_are_refused_without_mutation() {
        let root = directory("both-damaged");
        let committed = b"{".to_vec();
        let pending = b"}".to_vec();
        fs::write(root.join("authoring.json"), &committed).expect("génération endommagée");
        fs::write(root.join("authoring.pending"), &pending).expect("copie endommagée");

        let selection = recovery_pins(&committed, &pending, CampaignRestore::Interrupted);
        match open_with(&root, fixture(), Some(selection)) {
            Ok(_) => panic!("deux copies endommagées ont ouvert la campagne"),
            Err(error) => assert!(error.contains("deux copies"), "{error}"),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération endommagée"),
            committed
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie endommagée"),
            pending
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn interrupted_copy_with_a_broken_effect_state_is_refused_without_mutation() {
        let root = directory("pending-integrity");
        let damaged = b"{".to_vec();
        fs::write(root.join("authoring.json"), &damaged).expect("génération endommagée");
        let mut envelope: serde_json::Value =
            serde_json::from_slice(&other_generation(7)).expect("enveloppe de campagne");
        envelope["checkpoint"]["session"]["state"]["tick"] = 999.into();
        envelope["sha256"] =
            serde_json::json!(canonical_json_sha256(&envelope["checkpoint"]).unwrap());
        let pending = canonical_json_bytes(&envelope).expect("enveloppe recomposée");
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");

        let selection = recovery_pins(&damaged, &pending, CampaignRestore::Interrupted);
        match open_with(&root, fixture(), Some(selection)) {
            Ok(_) => panic!("une copie aux effets incohérents a été restaurée"),
            Err(error) => assert!(error.contains("deux copies"), "{error}"),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération endommagée"),
            damaged
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie interrompue"),
            pending
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn damaged_generation_with_a_healthy_interrupted_copy_stays_closed_without_a_choice() {
        let root = directory("corrupt-no-choice");
        let damaged = b"{".to_vec();
        let pending = other_generation(7);
        fs::write(root.join("authoring.json"), &damaged).expect("génération endommagée");
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");

        match open_campaign(&root) {
            Ok(_) => panic!("une reprise sans choix a restauré la copie interrompue"),
            Err(error) => assert!(error.contains("interrompue"), "{error}"),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération endommagée"),
            damaged
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie interrompue"),
            pending
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn changed_campaign_hash_is_refused_before_archiving_either_copy() {
        let root = directory("changed");
        let committed = save_generation(&root, fixture(), 0);
        let pending = other_generation(7);
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");

        let mut selection = recovery_pins(&committed, &pending, CampaignRestore::Interrupted);
        selection.committed = bytes_sha256(b"not-the-selected-copy");
        match open_with(&root, fixture(), Some(selection)) {
            Ok(_) => panic!("des empreintes changées ont ouvert la campagne"),
            Err(error) => assert!(error.contains("ont changé"), "{error}"),
        }
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération validée"),
            committed
        );
        assert_eq!(
            fs::read(root.join("authoring.pending")).expect("copie interrompue"),
            pending
        );
        assert!(recovery_archives(&root).is_empty());
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }

    #[test]
    fn legacy_recovery_selection_keeps_the_validated_copy_and_archives_both() {
        let root = directory("legacy-choice");
        let committed = save_generation(&root, fixture(), 0);
        let pending = other_generation(7);
        fs::write(root.join("authoring.pending"), &pending).expect("copie interrompue");

        let selection = recovery_pins(&committed, &pending, CampaignRestore::Committed);
        let (campaign, restored) =
            open_with(&root, fixture(), Some(selection)).expect("reprise validée");
        assert_eq!(restored.seats[0].applied, 0);
        assert_eq!(
            fs::read(root.join("authoring.json")).expect("génération validée"),
            committed
        );
        assert!(!root.join("authoring.pending").exists());
        assert_eq!(recovery_archives(&root).len(), 2);
        campaign.finish().expect("stockage de campagne au repos");
        fs::remove_dir_all(&root).expect("nettoyage de la campagne de test");
    }
}
