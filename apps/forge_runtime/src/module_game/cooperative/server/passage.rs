//! A route changes only after the campaign writer confirms the destination.
use super::{
    CampaignState, HostedZone, Identity, Input, MAX_COOPERATIVE_PLAYERS, Response, SeatProgress,
    Server, Worlds, Zone, identity, redirect,
};
use crate::module_game::cooperative::zone::PreparedTerrain;
use bevy::prelude::{default, warn};
use forge_core::{AreaId, ContentHash, EntityId};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_gameplay::{CampaignInventoryTransfer, GameSession};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError, sync_channel},
    thread,
};

pub(super) struct PassageHost {
    package_root: PathBuf,
    manifest: ContentHash,
    doors: BTreeMap<(AreaId, EntityId), AreaId>,
    preparing: Option<Preparation>,
}

impl PassageHost {
    pub(super) fn new(loaded: &LoadedModuleZone, manifest: ContentHash) -> Self {
        Self {
            package_root: loaded.package_root.clone(),
            manifest,
            doors: loaded
                .manifest
                .passages
                .iter()
                .map(|passage| ((passage.source, passage.door), passage.destination))
                .collect(),
            preparing: None,
        }
    }

    fn load(
        &self,
        destination: AreaId,
        player_count: usize,
    ) -> io::Result<Receiver<Result<PreparedArea, String>>> {
        let path = self.package_root.clone();
        let manifest = self.manifest;
        let (output, result) = sync_channel(1);
        thread::Builder::new()
            .name("forge-coop-zone-loader".into())
            .spawn(move || {
                let prepared = PreparedArea::load(&path, destination, manifest, player_count);
                let _ = output.send(prepared);
            })?;
        Ok(result)
    }
}

struct PreparedArea {
    loaded: LoadedModuleZone,
    roster: Vec<EntityId>,
    session: GameSession,
    terrain: PreparedTerrain,
    identity: Identity,
}

impl PreparedArea {
    fn load(
        path: &Path,
        area: AreaId,
        manifest: ContentHash,
        player_count: usize,
    ) -> Result<Self, String> {
        let loaded = forge_delivery::module_runtime::load(path, area, None)?;
        let identity = identity(&loaded)?;
        if identity.manifest != manifest {
            return Err("Le module a changé depuis l’ouverture de la partie.".into());
        }
        let (session, roster) = forge_delivery::module_runtime::prepare_cooperative_party(
            loaded.zone.head(),
            identity.head,
            player_count,
        )?;
        let terrain = Zone::prepare_terrain(&loaded)?;
        Ok(Self {
            loaded,
            roster,
            session,
            terrain,
            identity,
        })
    }

    fn instantiate(self, residence: &[AreaId]) -> Result<HostedZone, String> {
        let progress = [SeatProgress::default(); MAX_COOPERATIVE_PLAYERS];
        let zone = Zone::from_prepared(
            &self.loaded,
            self.session,
            self.roster,
            &progress[..residence.len()],
            residence,
            self.terrain,
        )?;
        Ok(HostedZone::new(self.identity, zone, false))
    }
}

#[derive(Clone, Copy)]
struct Crossing {
    seat: usize,
    admission_revision: u64,
    sequence: u64,
    origin: AreaId,
    destination: AreaId,
}

struct Preparation {
    crossing: Crossing,
    job: Option<Receiver<Result<PreparedArea, String>>>,
}

pub(super) struct CommittedCrossing {
    crossing: Crossing,
    progress: SeatProgress,
    inventory: Vec<CampaignInventoryTransfer>,
}

impl CommittedCrossing {
    pub(super) fn stage(
        &mut self,
        state: &mut CampaignState,
        worlds: &Worlds,
    ) -> Result<(), String> {
        let mut sequence = state
            .sessions
            .values()
            .filter_map(|session| session.campaign_inventory_transfers().next_back())
            .map(|record| record.sequence)
            .max()
            .unwrap_or_default();
        let mut target = state
            .sessions
            .remove(&self.crossing.destination)
            .expect("prepared destination");
        let arriving_actor =
            worlds.areas[&self.crossing.destination].zone.state().seats[self.crossing.seat].actor;
        for (area, session) in &mut state.sessions {
            let departing_actor = worlds.areas[area].zone.state().seats[self.crossing.seat].actor;
            let next = sequence
                .checked_add(1)
                .ok_or("Historique d’inventaire trop long.")?;
            if let Some(transfer) = session
                .carry_campaign_inventory_to(&mut target, departing_actor, arriving_actor, next)
                .map_err(|error| error.to_string())?
            {
                self.inventory.push(transfer);
                sequence = next;
            }
        }
        state.sessions.insert(self.crossing.destination, target);
        state.residence[self.crossing.seat] = self.crossing.destination;
        state.seats[self.crossing.seat] = self.progress;
        Ok(())
    }
}

impl Server {
    pub(super) fn prepare_crossing(&mut self) -> Option<CommittedCrossing> {
        for index in 0..self.keys.len() {
            let origin = self.worlds.residence[index];
            let check = self.worlds.area_mut(index).zone.state_mut().seats[index]
                .passage
                .take();
            let Some(check) = check else { continue };
            let route = self.passages.doors.get(&(origin, check.door)).copied();
            let peer = self.peers.iter().find(|peer| peer.seat == Some(index));
            let (true, Some(destination), Some(peer), None) =
                (check.permitted, route, peer, &self.passages.preparing)
            else {
                self.refuse_crossing(index, check.sequence);
                continue;
            };
            let crossing = Crossing {
                seat: index,
                admission_revision: peer.admission_revision,
                sequence: check.sequence,
                origin,
                destination,
            };
            let job = if self.worlds.areas.contains_key(&destination) {
                None
            } else {
                match self.passages.load(destination, self.keys.len()) {
                    Ok(job) => Some(job),
                    Err(error) => {
                        warn!(%error, "Cooperative zone preparation unavailable");
                        self.refuse_crossing(index, check.sequence);
                        continue;
                    }
                }
            };
            let mut state = self.worlds.area_mut(index).zone.state_mut();
            let seat = &mut state.seats[index];
            seat.frozen = true;
            seat.input = Input {
                sequence: seat.input.sequence,
                heading: seat.input.heading,
                ..default()
            };
            self.passages.preparing = Some(Preparation { crossing, job });
        }

        let preparing = self.passages.preparing.take()?;
        let crossing = preparing.crossing;
        let still_admitted = self.peers.iter().any(|peer| {
            peer.seat == Some(crossing.seat)
                && peer.admission_revision == crossing.admission_revision
        });
        if !still_admitted {
            self.worlds.area_mut(crossing.seat).zone.state_mut().seats[crossing.seat].frozen =
                false;
        }
        if let Some(job) = &preparing.job {
            let prepared = match job.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    self.passages.preparing = Some(preparing);
                    return None;
                }
                Err(TryRecvError::Disconnected) => {
                    Err("Le chargement de la zone s’est arrêté.".into())
                }
            };
            if !still_admitted {
                return None;
            }
            match prepared.and_then(|prepared| prepared.instantiate(&self.worlds.residence)) {
                Ok(area) => {
                    self.worlds.areas.insert(crossing.destination, area);
                }
                Err(error) => {
                    warn!(%error, "Cooperative destination refused");
                    self.refuse_crossing(crossing.seat, crossing.sequence);
                    return None;
                }
            }
        }
        if !still_admitted {
            return None;
        }
        let origin = self
            .worlds
            .areas
            .get(&crossing.origin)
            .expect("passage origin");
        let seat = &origin.zone.state().seats[crossing.seat];
        let progress = SeatProgress {
            applied: seat.input.sequence,
            heading: seat.input.heading,
            action: None,
            arrival: true,
        };
        Some(CommittedCrossing {
            crossing,
            progress,
            inventory: Vec::new(),
        })
    }

    fn refuse_crossing(&mut self, index: usize, sequence: u64) {
        self.worlds.area_mut(index).zone.state_mut().seats[index].frozen = false;
        if let Some(peer) = self.peers.iter_mut().find(|peer| peer.seat == Some(index)) {
            let _ = peer.link.queue(&Response::Passage {
                sequence,
                destination: None,
            });
        }
    }

    pub(super) fn confirm_crossing(&mut self, committed: CommittedCrossing) -> Result<(), String> {
        let crossing = committed.crossing;
        let mut target = self
            .worlds
            .areas
            .remove(&crossing.destination)
            .expect("prepared destination");
        for transfer in &committed.inventory {
            let origin = self
                .worlds
                .areas
                .get_mut(&transfer.origin)
                .expect("inventory origin");
            origin
                .zone
                .state_mut()
                .session
                .apply_campaign_inventory_transfer(&mut target.zone.state_mut().session, transfer)
                .map_err(|error| error.to_string())?;
            origin.published.inventory = origin.zone.state().inventory_counts();
        }
        if !committed.inventory.is_empty() {
            target.published.inventory = target.zone.state().inventory_counts();
        }
        self.worlds.residence[crossing.seat] = crossing.destination;
        let origin = self
            .worlds
            .areas
            .get_mut(&crossing.origin)
            .expect("passage origin");
        origin.zone.depart(crossing.seat);
        origin.occupied = self.worlds.residence.contains(&crossing.origin);
        target.zone.arrive(crossing.seat, committed.progress);
        target.occupied = true;
        self.presence_revision += 1;
        let identity = target.identity.on_wire(self.keys.len());
        self.worlds.areas.insert(crossing.destination, target);
        self.peers.retain_mut(|peer| {
            peer.seat != Some(crossing.seat) || redirect(peer, crossing.sequence, identity)
        });
        Ok(())
    }
}
