//! The campaign lease and durable effects are owned by one storage worker.
use super::{ActionResult, Identity};
use forge_core::{
    AreaId, ContentHash, EntityId, bytes_sha256, canonical_json_bytes, canonical_json_sha256,
    document_store::DocumentStore,
};
use forge_delivery::cooperative_status::CampaignRecovery;
use forge_gameplay::{ActorRole, CampaignInventoryTransfer, GameSession};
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
        let revision = saved.as_ref().map(|value| value.hash);
        if let Some(selection) = recovery {
            if revision != Some(selection.committed)
                || pending.as_ref().map(|value| value.hash) != Some(selection.interrupted)
            {
                return Err("Les fichiers de campagne ont changé. Vérifiez la sauvegarde avant de reprendre.".into());
            }
        } else if pending.is_some() {
            return Err("Une écriture de campagne a été interrompue. Examinez le fichier en attente avant de reprendre.".into());
        }
        let owners = keys
            .iter()
            .map(|key| bytes_sha256(key.as_bytes()))
            .collect::<Vec<_>>();
        let state = if let Some(stored) = saved {
            let envelope: Envelope = json(&stored.bytes)?;
            let actual =
                canonical_json_sha256(&envelope.checkpoint).map_err(|error| error.to_string())?;
            let saved = envelope.checkpoint;
            if envelope.sha256 != actual
                || saved.identity != identity
                || saved.owners != owners
                || saved.roster != roster
                || !valid_progress(&saved.seats, roster.len())
            {
                return Err(
                    "Campagne incompatible avec le module, les places ou leur état enregistré."
                        .into(),
                );
            }
            let world = match (saved.schema.as_str(), saved.session, saved.world) {
                (SCHEMA, Some(session), None) => WorldSave {
                    residence: vec![identity.area; roster.len()],
                    sessions: BTreeMap::from([(identity.area, session)]),
                },
                (MULTI_ZONE_SCHEMA, None, Some(world)) => world,
                _ => return Err("Format de campagne coopérative invalide.".into()),
            };
            validate_residence(
                identity.area,
                roster.len(),
                &world.residence,
                &world.sessions,
            )?;
            let mut sessions = BTreeMap::new();
            let mut entry = Some(initial);
            for (area, saved) in world.sessions {
                let area_initial = if area == identity.area {
                    entry.take().expect("one saved entry area")
                } else {
                    open_area(area)?
                };
                let bytes = canonical_json_bytes(&saved).map_err(|error| error.to_string())?;
                let session = area_initial
                    .resume_cooperative(&bytes)
                    .map_err(|error| error.to_string())?;
                sessions.insert(area, session);
            }
            CampaignState {
                residence: world.residence,
                sessions,
                seats: saved.seats,
            }
        } else {
            CampaignState {
                residence: vec![identity.area; roster.len()],
                sessions: BTreeMap::from([(identity.area, initial)]),
                seats: vec![SeatProgress::default(); roster.len()],
            }
        };
        validate_inventory_transfers(&state.sessions)?;
        if let Some(selection) = recovery {
            store
                .recover(revision, selection.interrupted, false)
                .map_err(|error| error.to_string())?;
        }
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
                    .is_none_or(|(left, right)| left.max_stack != right.max_stack)
            })
        {
            return Err(invalid());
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
        })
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
