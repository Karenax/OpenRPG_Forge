use super::campaign::{Campaign, CampaignState, SeatProgress};
use super::party_wire::{PartyCatalog, PartyOutcome, PartyReply, PartyRequest, PartyView};
use super::status::StatusPublisher;
use super::zone::{DurableView, PERIOD, PartyResult, Seat, Zone, ZoneState};
use super::{
    CLOSE_NOTICE_DEADLINE, CampaignQuest, Identity, Input, Intent, JournalPage, JournalStamp, Link,
    PartyClose, Player, ProgressionView, QuestStates, Request, Response, Snapshot, identity,
    motion::{MotionDatagram, MotionState},
    quic, read_config, valid_key,
};
use bevy::prelude::{Vec2, Vec3, default, warn};
use forge_core::AreaId;
use forge_delivery::cooperative_status::{
    CampaignRecovery,
    authority::{
        AUTHORITY_TOKEN_ENV, AuthorityLease, AuthorityRecord, HOST_UNTIL_STOP_ENV,
        SESSION_INVITATIONS_ENV, STOP_FILE, authority_scope,
    },
    invitations::{DISCONNECT_GUEST_ENV, LIVE_INVITATIONS_ENV, LiveInvitations},
    polling::{StatusServer, Token},
};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_gameplay::{MAX_COOPERATIVE_PLAYERS, MIN_COOPERATIVE_PLAYERS};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    ffi::OsStr,
    fs::File,
    hash::{Hash, Hasher},
    io,
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

mod passage;
use passage::{CommittedCrossing, PassageHost};

const PEER_TIMEOUT: Duration = Duration::from_secs(5);
const POSITION_CHECKPOINT_INTERVAL: u64 = 120;
const POSITION_CHECKPOINT_DISTANCE_M: f32 = 0.05;
const STEP_TRACE_ENV: &str = "FORGE_COOP_TRACE_STEPS";
const STEP_TRACE_FILE: &str = "cooperative-steps.jsonl";
const BIND_FAILED: &str = "FORGE_COOP_SERVER_BIND_FAILED";
const JOIN_CODE_REFUSED_REASON: &str =
    "Code d’invitation refusé. Demandez à l’hôte un code à jour pour cette partie.";
const JOIN_COMPATIBILITY_REFUSED_REASON: &str = "Version ou module incompatibles avec la partie. Utilisez la même version du jeu et du module que l’hôte.";
const JOIN_SEAT_TAKEN_REASON: &str =
    "Cette place est déjà occupée. Réessayez plus tard ou demandez à l’hôte de la libérer.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    address: SocketAddr,
    keys: Vec<String>,
    seconds: u32,
    campaign: PathBuf,
    stop: Option<PathBuf>,
    #[serde(default)]
    quic: bool,
    #[serde(default)]
    recovery: Option<CampaignRecovery>,
}

impl Config {
    fn time_limit(
        &self,
        managed: bool,
        until_stop: bool,
    ) -> Result<Option<Duration>, &'static str> {
        if !(1..=3600).contains(&self.seconds) {
            return Err("La durée de session doit être comprise entre 1 et 3 600 secondes.");
        }
        if until_stop {
            return if managed && self.stop.is_some() {
                Ok(None)
            } else {
                Err("Une partie sans limite exige la commande d’arrêt du lanceur.")
            };
        }
        Ok(Some(Duration::from_secs(u64::from(self.seconds))))
    }
}

enum Listener {
    Tcp(TcpListener),
    Quic(quic::Listener),
}

impl Listener {
    fn accept(&mut self) -> io::Result<Option<Link>> {
        match self {
            Self::Tcp(listener) => match listener.accept() {
                Ok((socket, peer)) if peer.ip().is_loopback() => Link::new(socket).map(Some),
                Ok(_) => Ok(None),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(error) => Err(error),
            },
            Self::Quic(listener) => listener.accept().map(|link| link.map(Link::Quic)),
        }
    }
}

struct Peer {
    link: Link,
    seat: Option<usize>,
    admission_revision: u64,
    invitation_admission: u64,
    seen: Instant,
    combat_revision: Option<u64>,
    published_quests: Option<QuestStates>,
    published_progression: Option<ProgressionView>,
    door_revision: Option<u64>,
    reliable_input_sequence: u64,
    published_revisions: Option<(u64, u64)>,
    last_gesture_tick: Option<u64>,
    follows_passages: bool,
    campaign_journal: bool,
    journal_revision: Option<u64>,
    redirected: bool,
    party: PartyPeer,
}

#[derive(Default)]
struct PartyPeer {
    /// Latest validated request; kept while a checkpoint or an action defers it.
    request: Option<PartyRequest>,
    /// Last request sequence accepted from this connection.
    sequence: u64,
    /// Page used for the next confirmed view.
    page: u32,
    /// The request was handed to the zone and awaits its result.
    handed: bool,
    /// Mutation result waiting for its checkpoint and the next snapshot.
    pending: Option<PartyPending>,
    /// Last content sent, with a neutral revision for comparison.
    sent: Option<PartyView>,
    sent_revision: Option<u64>,
    /// The peer opened the overlay at least once on this connection.
    watch: bool,
    /// Push the next view even without a page request (offer participant).
    notify: bool,
}

struct PartyPending {
    sequence: u64,
    outcome: PartyOutcome,
    page: u32,
    notify: Option<usize>,
    confirmed: bool,
}

struct ZoneCheckpoint {
    area: AreaId,
    positions: Vec<forge_core::Vec3>,
    effects: Option<DurableView>,
}

struct StagedCheckpoint {
    zones: Vec<ZoneCheckpoint>,
    crossing: Option<CommittedCrossing>,
}

struct HostedZone {
    identity: Identity,
    zone: Zone,
    party: PartyCatalog,
    published: DurableView,
    combat_revision: u64,
    door_revision: u64,
    durable_revision: u64,
    checkpoint_positions: Vec<forge_core::Vec3>,
    checkpoint_tick: u64,
    occupied: bool,
    stepped: bool,
    effects_pending: bool,
}

impl HostedZone {
    fn new(identity: Identity, zone: Zone, occupied: bool) -> Self {
        let state = zone.state();
        let party = PartyCatalog::new(state.session.document());
        Self {
            identity,
            party,
            published: state.durable_view(),
            combat_revision: 0,
            door_revision: 0,
            durable_revision: 0,
            checkpoint_positions: state.positions().collect(),
            checkpoint_tick: state.tick(),
            zone,
            occupied,
            stepped: false,
            effects_pending: false,
        }
    }

    fn position_checkpoint_due(&self) -> bool {
        let state = self.zone.state();
        state.tick() - self.checkpoint_tick >= POSITION_CHECKPOINT_INTERVAL
            && state
                .positions()
                .zip(&self.checkpoint_positions)
                .any(|(current, saved)| {
                    let delta = Vec3::new(
                        current.x - saved.x,
                        current.y - saved.y,
                        current.z - saved.z,
                    );
                    delta.length_squared() >= POSITION_CHECKPOINT_DISTANCE_M.powi(2)
                })
    }

    fn confirm(&mut self, saved: ZoneCheckpoint) -> bool {
        self.checkpoint_positions = saved.positions;
        if let Some(effects) = saved.effects {
            if effects.combat != self.published.combat {
                self.zone
                    .confirm_combat(&self.published.combat, &effects.combat);
                self.combat_revision += 1;
            }
            let quests_changed = effects.quests != self.published.quests;
            if effects.doors != self.published.doors {
                self.zone.confirm_doors();
                self.door_revision += 1;
            }
            self.published = effects;
            self.durable_revision += 1;
            return quests_changed;
        }
        false
    }
}

#[derive(Default)]
struct CampaignJournal {
    // Exclusive upper bound of each area's entries in the confirmed journal.
    sections: Vec<(u32, AreaId)>,
}

impl CampaignJournal {
    fn total(&self) -> u32 {
        self.sections.last().map_or(0, |&(end, _)| end)
    }
}

struct Worlds {
    residence: Vec<AreaId>,
    areas: BTreeMap<AreaId, HostedZone>,
    journal: CampaignJournal,
    /// Content fingerprint and monotone revision per seat, refreshed only when
    /// the confirmed quest projection changes.
    journal_fingerprints: Vec<u64>,
    journal_revisions: Vec<u64>,
    #[cfg(feature = "qualification")]
    scripted: BTreeSet<usize>,
}

impl Worlds {
    fn refresh_journal(&mut self) {
        let mut end = 0;
        self.journal.sections.clear();
        for (&area, host) in &self.areas {
            let count = host.zone.state().session.document().quests.len();
            if count != 0 {
                end += u32::try_from(count).expect("authored quest count");
                self.journal.sections.push((end, area));
            }
        }
        self.refresh_journal_revisions();
    }

    fn refresh_journal_revisions(&mut self) {
        self.journal_fingerprints.resize(self.residence.len(), 0);
        self.journal_revisions.resize(self.residence.len(), 0);
        for seat in 0..self.residence.len() {
            let fingerprint = self.journal_fingerprint(seat);
            if self.journal_fingerprints[seat] != fingerprint {
                self.journal_fingerprints[seat] = fingerprint;
                self.journal_revisions[seat] = self.journal_revisions[seat].saturating_add(1);
            }
        }
    }

    fn journal_fingerprint(&self, seat: usize) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (&area, host) in &self.areas {
            area.hash(&mut hasher);
            host.zone.name().hash(&mut hasher);
            let quests = &host.zone.state().session.document().quests;
            quests.len().hash(&mut hasher);
            for (index, quest) in quests.iter().enumerate() {
                quest.id.hash(&mut hasher);
                quest.name.hash(&mut hasher);
                host.published
                    .quests
                    .get(seat)
                    .and_then(|states| states.code_at(index))
                    .unwrap_or(u8::MAX)
                    .hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// A seat's own projection. The revision only moves when its group or
    /// personal statuses change, so one seat's change never pushes its status
    /// to another seat.
    fn journal_revision(&self, seat: usize) -> u64 {
        self.journal_revisions
            .get(seat)
            .copied()
            .unwrap_or_default()
    }

    fn journal_stamp(&self, seat: usize) -> JournalStamp {
        JournalStamp {
            revision: self.journal_revision(seat),
            total: self.journal.total(),
        }
    }

    fn journal_stamps(&self) -> Vec<JournalStamp> {
        (0..self.residence.len())
            .map(|seat| self.journal_stamp(seat))
            .collect()
    }

    fn journal_page(&self, seat: usize, index: u32) -> JournalPage {
        JournalPage {
            stamp: self.journal_stamp(seat),
            index,
            entry: self.journal_entry(seat, index),
        }
    }

    fn journal_entry(&self, seat: usize, index: u32) -> Option<CampaignQuest> {
        let sections = &self.journal.sections;
        let section = sections.partition_point(|&(end, _)| end <= index);
        let &(_, area) = sections.get(section)?;
        let start = section
            .checked_sub(1)
            .map_or(0, |previous| sections[previous].0);
        let offset = (index - start) as usize;
        let host = self.areas.get(&area)?;
        let quest = host.zone.state().session.document().quests.get(offset)?;
        Some(CampaignQuest {
            area,
            area_name: host.zone.name().into(),
            quest: quest.id,
            name: quest.name.clone(),
            status: host.published.quests.get(seat)?.status_at(offset)?,
        })
    }

    fn checkpoint(&self) -> CampaignState {
        CampaignState {
            residence: self.residence.clone(),
            sessions: self
                .areas
                .iter()
                .map(|(&id, area)| (id, area.zone.state().session.clone()))
                .collect(),
            seats: self
                .residence
                .iter()
                .enumerate()
                .map(|(seat, area)| self.areas[area].zone.state().seats[seat].progress())
                .collect(),
        }
    }

    fn area_mut(&mut self, seat: usize) -> &mut HostedZone {
        self.areas
            .get_mut(&self.residence[seat])
            .expect("resident area")
    }

    fn online(&self) -> impl Iterator<Item = bool> + '_ {
        self.residence
            .iter()
            .enumerate()
            .map(|(seat, area)| self.areas[area].zone.state().seats[seat].online)
    }
}

struct Server {
    listener: Listener,
    keys: Vec<String>,
    live_invitations: Option<LiveInvitations>,
    peers: Vec<Peer>,
    worlds: Worlds,
    campaign: Campaign,
    presence_revision: u64,
    staged: Option<StagedCheckpoint>,
    passages: PassageHost,
    last_save: Option<Instant>,
    tick: u64,
    #[cfg(feature = "qualification")]
    script: Option<qualification::Script>,
    #[cfg(feature = "qualification")]
    trace_path: Option<PathBuf>,
    #[cfg(feature = "qualification")]
    authority_trace: Vec<qualification::AuthorityTick>,
}

impl Server {
    fn open(
        listener: Listener,
        loaded: &LoadedModuleZone,
        config: &Config,
        session_invitations: Option<&[String]>,
    ) -> Result<Self, String> {
        let identity = identity(loaded)?;
        let head = loaded.zone.head();
        let (initial, roster) = forge_delivery::module_runtime::prepare_cooperative_party(
            head,
            identity.head,
            config.keys.len(),
        )?;
        let standing_height = initial.document().player_standing_height_m().to_bits();
        let reachable = reachable_areas(loaded, identity.area);
        let mut prepared = BTreeMap::new();
        let (campaign, state) = Campaign::open(
            &config.campaign,
            identity,
            &config.keys,
            roster.clone(),
            initial,
            config.recovery,
            |area| {
                if !reachable.contains(&area) {
                    return Err(
                        "Une zone de reprise est inaccessible depuis l’entrée du module.".into(),
                    );
                }
                let source =
                    forge_delivery::module_runtime::load(&loaded.package_root, area, None)?;
                if source.manifest != loaded.manifest {
                    return Err("Le module a changé pendant la préparation des zones.".into());
                }
                let head = source.zone.head();
                let (session, area_roster) =
                    forge_delivery::module_runtime::prepare_cooperative_party(
                        head,
                        head.content_hash()?,
                        config.keys.len(),
                    )?;
                if session.document().player_standing_height_m().to_bits() != standing_height {
                    return Err(
                        "La hauteur du joueur diffère entre les cartes de la partie.".into(),
                    );
                }
                prepared.insert(area, (source, area_roster));
                Ok(session)
            },
        )?;
        let CampaignState {
            residence,
            sessions,
            seats,
        } = state;
        let tick = sessions[&identity.area].state().tick;
        let mut areas = BTreeMap::new();
        for (area, session) in sessions {
            let occupied = residence.contains(&area);
            let host = if area == identity.area {
                HostedZone::new(
                    identity,
                    Zone::new(loaded, session, roster.clone(), &seats, &residence)?,
                    occupied,
                )
            } else {
                let (source, roster) = prepared.remove(&area).expect("prepared resume area");
                let area_identity = super::identity(&source)?;
                HostedZone::new(
                    area_identity,
                    Zone::new(&source, session, roster, &seats, &residence)?,
                    occupied,
                )
            };
            areas.insert(area, host);
        }
        let mut worlds = Worlds {
            residence,
            areas,
            journal: CampaignJournal::default(),
            journal_fingerprints: Vec::new(),
            journal_revisions: Vec::new(),
            #[cfg(feature = "qualification")]
            scripted: BTreeSet::new(),
        };
        worlds.refresh_journal();
        Ok(Self {
            listener,
            keys: session_invitations.unwrap_or(&config.keys).to_vec(),
            live_invitations: None,
            peers: Vec::new(),
            worlds,
            campaign,
            presence_revision: 0,
            staged: None,
            passages: PassageHost::new(loaded, identity.manifest),
            last_save: None,
            tick,
            #[cfg(feature = "qualification")]
            script: None,
            #[cfg(feature = "qualification")]
            trace_path: None,
            #[cfg(feature = "qualification")]
            authority_trace: Vec::new(),
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "The authority tick keeps confirmation, party hand-off, stepping and publication in one auditable order."
    )]
    fn advance(&mut self) -> Result<(), String> {
        #[cfg(feature = "qualification")]
        if self.script.is_some() && self.staged.is_some() {
            // A tick script cannot depend on the storage worker's timing.
            self.campaign.wait()?;
            self.confirm_checkpoint()?;
        } else if self.staged.is_some() && self.campaign.poll()? {
            self.confirm_checkpoint()?;
        }
        #[cfg(not(feature = "qualification"))]
        if self.staged.is_some() && self.campaign.poll()? {
            self.confirm_checkpoint()?;
        }

        receive(self);
        #[cfg(feature = "qualification")]
        let scripted_tick = self.apply_script()?;
        let allow_actions = self.staged.is_none();
        if allow_actions && self.worlds.areas.values().all(|host| !host.effects_pending) {
            self.hand_off_party();
        }
        let mut changed = Vec::new();
        let mut checkpoint = false;
        for (&area, host) in &mut self.worlds.areas {
            let step = (host.occupied || host.zone.state().awaits_physics_revalidation())
                .then(|| host.zone.step(allow_actions && host.occupied))
                .transpose()?
                .flatten();
            host.stepped = step.is_some();
            if let Some(effects_changed) = step {
                host.effects_pending |= effects_changed;
            }
            if host.effects_pending {
                changed.push(area);
            }
            checkpoint |= allow_actions
                && (host.effects_pending || (host.stepped && host.position_checkpoint_due()));
        }
        // An encounter activation moves the canonical actors; hold the campaign
        // write until the next authoritative tick observes that projection.
        let revalidating = self
            .worlds
            .areas
            .values()
            .any(|host| host.zone.state().awaits_physics_revalidation());
        checkpoint |= self.collect_party_results();
        let mut crossing = (allow_actions && !revalidating)
            .then(|| self.prepare_crossing())
            .flatten();
        if !revalidating && (checkpoint || crossing.is_some()) {
            let mut state = self.worlds.checkpoint();
            if let Some(crossing) = &mut crossing {
                crossing.stage(&mut state, &self.worlds)?;
            }
            self.campaign.stage(state)?;
            self.staged = Some(StagedCheckpoint {
                crossing,
                zones: self
                    .worlds
                    .areas
                    .iter_mut()
                    .map(|(&area, host)| {
                        let state = host.zone.state();
                        host.checkpoint_tick = state.tick();
                        host.effects_pending = false;
                        ZoneCheckpoint {
                            area,
                            positions: state.positions().collect(),
                            effects: changed.contains(&area).then(|| state.durable_view()),
                        }
                    })
                    .collect(),
            });
        }
        self.tick = self.tick.saturating_add(1);
        #[cfg(feature = "qualification")]
        if let Some(tick) = scripted_tick {
            let trace = qualification::AuthorityTick::capture(
                tick,
                allow_actions,
                self.staged.is_some(),
                &self.worlds,
                &self.peers,
                self.script
                    .as_ref()
                    .is_some_and(qualification::Script::is_v2),
            )?;
            self.authority_trace.push(trace);
        }
        let residence = &self.worlds.residence;
        let journal = self.worlds.journal_stamps();
        let party_ready =
            self.staged.is_none() && self.worlds.areas.values().all(|host| !host.effects_pending);
        let mut inventory = [0u64; MAX_COOPERATIVE_PLAYERS];
        for host in self.worlds.areas.values() {
            for (total, count) in inventory.iter_mut().zip(&host.published.inventory) {
                *total = total.saturating_add(*count);
            }
        }
        for (&area, host) in &mut self.worlds.areas {
            if host.stepped {
                send_snapshot(
                    host,
                    residence,
                    &mut self.peers,
                    &mut self.presence_revision,
                    area,
                    &inventory,
                    &journal,
                    party_ready,
                );
            }
        }
        Ok(())
    }

    fn confirm_checkpoint(&mut self) -> Result<(), String> {
        let staged = self.staged.take().expect("pending campaign write");
        let mut refresh_journal = staged.crossing.is_some();
        for saved in staged.zones {
            let host = self.worlds.areas.get_mut(&saved.area).expect("staged area");
            refresh_journal |= host.confirm(saved);
            host.zone.commit_returns();
        }
        if let Some(crossing) = staged.crossing {
            self.confirm_crossing(crossing)?;
        }
        if refresh_journal {
            self.worlds.refresh_journal();
        }
        self.confirm_party_pending();
        self.last_save = Some(Instant::now());
        Ok(())
    }

    /// Hand one decoded request to its authenticated seat. Page-only requests
    /// are recorded at once; mutations wait for a free action slot and execute
    /// on the same tick, so their effects enter the campaign checkpoint.
    fn hand_off_party(&mut self) {
        for peer in &mut self.peers {
            let Some(seat) = peer.seat else { continue };
            if peer.party.handed || peer.party.pending.is_some() {
                continue;
            }
            let Some(request) = peer.party.request.clone() else {
                continue;
            };
            if request.sequence <= peer.party.sequence {
                peer.party.request = None;
                continue;
            }
            let Some(area) = self.worlds.residence.get(seat).copied() else {
                continue;
            };
            let present = self.worlds.areas.get(&area).is_some_and(|host| {
                host.zone.state().seats.get(seat).is_some_and(|resident| {
                    resident.body.is_some() && resident.online && !resident.frozen
                })
            });
            if !present {
                continue;
            }
            if request.intent.is_none() {
                peer.party.sequence = request.sequence;
                // Paging changes the projection even at a fixed campaign revision.
                if peer.party.page != request.page {
                    peer.party.sent_revision = None;
                }
                peer.party.page = request.page;
                peer.party.watch = true;
                peer.party.request = None;
                continue;
            }
            let Some(host) = self.worlds.areas.get_mut(&area) else {
                continue;
            };
            if host.zone.state().seats[seat].pending_action.is_some() {
                continue;
            }
            let Some(intent) = request.intent else {
                continue;
            };
            let mut state = host.zone.state_mut();
            let resident = &mut state.seats[seat];
            resident.pending_action = Some((request.sequence, super::Intent::Party(intent)));
            resident.input.sequence = resident.input.sequence.max(request.sequence);
            peer.reliable_input_sequence = peer.reliable_input_sequence.max(request.sequence);
            peer.party.sequence = request.sequence;
            peer.party.page = request.page;
            peer.party.handed = true;
        }
    }

    /// Consume one executed party mutation per seat. Only an accepted mutation
    /// must reach a campaign checkpoint; a refusal has no durable effect.
    fn collect_party_results(&mut self) -> bool {
        let mut results = Vec::new();
        for host in self.worlds.areas.values_mut() {
            for (index, seat) in host.zone.state_mut().seats.iter_mut().enumerate() {
                if let Some(result) = seat.party.take() {
                    results.push((index, result));
                } else if seat.frozen
                    && let Some((sequence, Intent::Party(_))) = seat.pending_action.take()
                {
                    // A defeat-return or passage froze the seat before its queued
                    // party action ran. Answer explicitly instead of leaving the
                    // peer's request in flight forever.
                    results.push((
                        index,
                        PartyResult {
                            sequence,
                            accepted: false,
                            notify: None,
                        },
                    ));
                }
            }
        }
        let mut accepted = false;
        for (seat, result) in results {
            accepted |= result.accepted;
            let Some(peer) = self.peers.iter_mut().find(|peer| peer.seat == Some(seat)) else {
                continue;
            };
            let page = peer
                .party
                .request
                .as_ref()
                .filter(|request| request.sequence == result.sequence)
                .map_or(peer.party.page, |request| request.page);
            peer.party.handed = false;
            peer.party.request = None;
            peer.party.pending = Some(PartyPending {
                sequence: result.sequence,
                outcome: if result.accepted {
                    PartyOutcome::Accepted
                } else {
                    PartyOutcome::Refused
                },
                page,
                notify: result.notify,
                confirmed: !result.accepted,
            });
        }
        accepted
    }

    /// A checkpoint that carries an accepted party mutation releases its reply.
    /// The other participant is notified even when its overlay stays closed.
    fn confirm_party_pending(&mut self) {
        let mut notifications = Vec::new();
        for peer in &mut self.peers {
            if let Some(pending) = &mut peer.party.pending {
                pending.confirmed = true;
                if let Some(seat) = pending.notify.take() {
                    notifications.push(seat);
                }
            }
        }
        for seat in notifications {
            if let Some(peer) = self.peers.iter_mut().find(|peer| peer.seat == Some(seat)) {
                peer.party.notify = true;
            }
        }
    }

    #[cfg(feature = "qualification")]
    fn install_script(&mut self, script: Option<qualification::Script>) {
        if script.is_some() {
            for host in self.worlds.areas.values_mut() {
                host.zone.prime_qualification_clock();
            }
        }
        self.worlds.scripted = script
            .as_ref()
            .map_or_else(BTreeSet::<usize>::new, |script| {
                script.steps.iter().map(|step| step.seat).collect()
            });
        self.script = script;
    }

    #[cfg(feature = "qualification")]
    fn apply_script(&mut self) -> Result<Option<u64>, String> {
        let Some(script) = self.script.as_mut() else {
            return Ok(None);
        };
        if script.is_v2()
            && script.cursor < script.steps.len()
            && self.peers.iter().any(|peer| {
                peer.seat
                    .is_some_and(|seat| self.worlds.scripted.contains(&seat))
                    && peer.party.request.is_some()
            })
        {
            return Err("Une requête de groupe concurrente vise une place scriptée.".into());
        }
        let mut applied = None;
        while let Some(step) = script.steps.get(script.cursor).cloned() {
            let Some(&area) = self.worlds.residence.get(step.seat) else {
                return Err(format!(
                    "La place {} du script de qualification n’existe pas.",
                    step.seat + 1
                ));
            };
            let next = self
                .worlds
                .areas
                .get(&area)
                .ok_or("La zone de la place scriptée n’est pas hébergée.")?
                .zone
                .state()
                .tick()
                .checked_add(1)
                .ok_or("Le tick de la zone autoritaire est saturé.")?;
            if next < script.first_tick {
                break;
            }
            if step.tick < next {
                return Err(format!(
                    "Le script de qualification a manqué le tick {} alors que l’autorité avance vers {}.",
                    step.tick, next
                ));
            }
            if step.tick > next {
                break;
            }
            if self.staged.is_some()
                && (step.pickup.is_some()
                    || step.attack.is_some()
                    || step.talk.is_some()
                    || step.dialogue_choice.is_some()
                    || step.party.is_some())
            {
                return Err(format!(
                    "Le pas {} du script de qualification demande une action pendant une sauvegarde de campagne.",
                    step.tick
                ));
            }
            qualification::validate_step_context(
                &self.worlds,
                &self.peers,
                area,
                &step,
                script.is_v2(),
            )?;
            let Some(host) = self.worlds.areas.get_mut(&area) else {
                return Err("La zone de la place scriptée n’est pas hébergée.".into());
            };
            // The script owns this seat; receive_peer ignores its network input.
            qualification::apply_step(&mut host.zone, &step, Instant::now())?;
            if let Some(intent) = step.party.value {
                let peer = self
                    .peers
                    .iter_mut()
                    .find(|peer| peer.seat == Some(step.seat))
                    .ok_or("La connexion de groupe scriptée a disparu.")?;
                peer.party.request = Some(PartyRequest {
                    sequence: step.sequence,
                    page: 0,
                    intent: Some(intent),
                });
            }
            script.cursor += 1;
            applied = Some(next);
        }
        Ok(applied)
    }

    #[cfg(feature = "qualification")]
    fn finish_qualification(&self) -> Result<(), String> {
        if let Some(script) = &self.script
            && script.cursor != script.steps.len()
        {
            return Err(format!(
                "Le script de qualification n’a exécuté que {} pas sur {}.",
                script.cursor,
                script.steps.len()
            ));
        }
        if let Some(path) = &self.trace_path {
            qualification::write_trace(path, &self.authority_trace)?;
        }
        Ok(())
    }
}

fn reachable_areas(module: &LoadedModuleZone, entry: AreaId) -> BTreeSet<AreaId> {
    let mut outbound = BTreeMap::<AreaId, Vec<AreaId>>::new();
    for passage in &module.manifest.passages {
        outbound
            .entry(passage.source)
            .or_default()
            .push(passage.destination);
    }
    let mut reachable = BTreeSet::from([entry]);
    let mut frontier = VecDeque::from([entry]);
    while let Some(source) = frontier.pop_front() {
        for &destination in outbound.get(&source).into_iter().flatten() {
            if reachable.insert(destination) {
                frontier.push_back(destination);
            }
        }
    }
    reachable
}

/// The launcher maps these stable child statuses to its own recovery text.
/// Only a real bind cause detected from `ErrorKind` is reported; OS error text
/// is never parsed or forwarded.
fn bind_failure(kind: io::ErrorKind) -> String {
    if let Some(status) = bind_status(kind) {
        println!("{BIND_FAILED} {status}");
    }
    bind_message(kind).into()
}

const fn bind_status(kind: io::ErrorKind) -> Option<&'static str> {
    match kind {
        io::ErrorKind::AddrInUse => Some("address-in-use"),
        io::ErrorKind::AddrNotAvailable => Some("address-unavailable"),
        io::ErrorKind::NetworkDown | io::ErrorKind::NetworkUnreachable => {
            Some("network-unavailable")
        }
        io::ErrorKind::PermissionDenied => Some("permission-denied"),
        _ => None,
    }
}

const fn bind_message(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::AddrInUse => {
            "Ce port est déjà utilisé sur ce PC. Choisissez un autre port, puis réessayez."
        }
        io::ErrorKind::AddrNotAvailable => {
            "Cette adresse réseau n’est pas disponible sur ce PC. Vérifiez l’adresse indiquée, puis réessayez."
        }
        io::ErrorKind::NetworkDown | io::ErrorKind::NetworkUnreachable => {
            "Le réseau n’est pas disponible sur ce PC. Vérifiez la connexion, puis réessayez."
        }
        io::ErrorKind::PermissionDenied => {
            "Le système refuse l’ouverture de ce port. Choisissez un autre port, puis réessayez."
        }
        _ => {
            "La partie n’a pas pu ouvrir son adresse réseau. Vérifiez l’adresse et le port choisis, puis réessayez."
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "The authority owns the listener, campaign lease and shutdown lifecycle together."
)]
pub(in crate::module_game) fn run(
    path: &Path,
    loaded: &LoadedModuleZone,
) -> Result<(), Box<dyn std::error::Error>> {
    let config: Config = read_config(path)?;
    if (!config.quic && !config.address.ip().is_loopback())
        || !(MIN_COOPERATIVE_PLAYERS..=MAX_COOPERATIVE_PLAYERS).contains(&config.keys.len())
        || !config
            .keys
            .iter()
            .enumerate()
            .all(|(seat, key)| valid_key(key) && !config.keys[..seat].contains(key))
        || !config.campaign.is_absolute()
    {
        return Err(
            "La partie exige de deux à huit clés distinctes et un dossier absolu de campagne. Une adresse hors boucle locale exige QUIC."
                .into(),
        );
    }
    let authority_token = std::env::var_os(AUTHORITY_TOKEN_ENV);
    let until_stop = std::env::var_os(HOST_UNTIL_STOP_ENV).as_deref() == Some(OsStr::new("1"));
    let time_limit = config.time_limit(authority_token.is_some(), until_stop)?;
    #[cfg(feature = "qualification")]
    let (script, authority_trace_path) =
        qualification::from_environment(loaded, config.keys.len())?;
    if let Some(stop) = &config.stop {
        let parent = path.parent().ok_or("Dossier de configuration absent")?;
        if stop != &parent.join(STOP_FILE) {
            return Err("Arrêt réservé à la session de lancement.".into());
        }
        forge_delivery::manifest::safe_chain(stop)?;
        if stop.try_exists()? {
            return Err("La session de lancement porte déjà une demande d’arrêt.".into());
        }
    }
    let trace_path = (std::env::var_os(STEP_TRACE_ENV).as_deref() == Some(OsStr::new("1")))
        .then(|| path.with_file_name(STEP_TRACE_FILE));
    super::super::output::prepare(
        &config.campaign,
        trace_path.as_deref(),
        &loaded.package_root,
    )?;
    let trace = trace_path.map(File::create_new).transpose()?;
    let (listener, address, certificate) = if config.quic {
        let (listener, certificate) = match quic::Listener::bind(config.address) {
            Ok(bound) => bound,
            Err(error) => {
                warn!(%error, "Coop QUIC listener unavailable");
                let kind = error
                    .downcast_ref::<quic::BindFailure>()
                    .map(|failure| failure.0.kind());
                if let Some(kind) = kind {
                    return Err(bind_failure(kind).into());
                }
                return Err(error);
            }
        };
        let address = listener.local_addr();
        (Listener::Quic(listener), address, Some(certificate))
    } else {
        let listener = match TcpListener::bind(config.address) {
            Ok(listener) => listener,
            Err(error) => {
                warn!(%error, "Coop TCP listener unavailable");
                return Err(bind_failure(error.kind()).into());
            }
        };
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        (Listener::Tcp(listener), address, None)
    };
    let control = authority_control(
        path,
        &config,
        address,
        certificate.clone(),
        authority_token.as_deref(),
    )?;
    let (lease, status_endpoint, live_invitations) = match control {
        Some(control) => (
            Some(control.lease),
            Some(control.status),
            control.live_invitations,
        ),
        None => (None, None, None),
    };
    let mut server = Server::open(
        listener,
        loaded,
        &config,
        lease.as_ref().and_then(AuthorityLease::session_invitations),
    )?;
    server.live_invitations = live_invitations;
    #[cfg(feature = "qualification")]
    {
        server.install_script(script);
        server.trace_path = authority_trace_path;
    }
    let tick = server.tick;
    let started = Instant::now();
    let has_authority = status_endpoint.is_some();
    let requires_status = has_authority || trace.is_some();
    let mut status = match StatusPublisher::new(started, tick, status_endpoint, trace) {
        Ok(status) => status,
        Err(error) if requires_status => {
            return Err(
                format!("Le service de suivi de la partie est indisponible. {error}").into(),
            );
        }
        Err(_) => None,
    };
    if let Some(certificate) = &certificate {
        println!("FORGE_COOP_SERVER_CERT {certificate}");
    }
    println!("FORGE_COOP_SERVER_READY {address}");
    let mut next = started;
    while time_limit.is_none_or(|limit| started.elapsed() < limit) {
        let step_started = status.as_ref().map(|_| Instant::now());
        if let Err(error) = server.advance() {
            announce_party_close(&mut server.peers, PartyClose::Unconfirmed);
            return Err(format!("La campagne s’est arrêtée avant confirmation. {error}").into());
        }
        let tick = server.tick;
        if let Some(signal) = &config.stop
            && tick % 15 == 0
        {
            match signal.try_exists() {
                Ok(true) => break,
                Ok(false) => (),
                Err(error) => {
                    announce_party_close(&mut server.peers, PartyClose::Unconfirmed);
                    return Err(error.into());
                }
            }
        }
        next += PERIOD;
        if let (Some(status), Some(step_started)) = (&mut status, step_started) {
            let now = Instant::now();
            status.record_step(tick, now.duration_since(step_started), now > next);
            status.publish(
                now,
                server.worlds.online(),
                server.staged.is_some(),
                server.last_save,
                server.peers.iter().filter_map(|peer| match &peer.link {
                    Link::Quic(link) if peer.seat.is_some() => {
                        Some((peer.admission_revision, link.connection()))
                    }
                    _ => None,
                }),
            );
        }
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > PERIOD {
            next = now;
        }
    }
    let prepared = (|| -> Result<(), String> {
        #[cfg(feature = "qualification")]
        server.finish_qualification()?;
        if server.staged.is_some() {
            server.campaign.wait()?;
            server.confirm_checkpoint()?;
        }
        for host in server.worlds.areas.values_mut() {
            if host.zone.state().awaits_physics_revalidation() {
                host.zone.step(false)?;
            }
        }
        server.campaign.stage(server.worlds.checkpoint())
    })();
    if let Err(error) = prepared {
        announce_party_close(&mut server.peers, PartyClose::Unconfirmed);
        return Err(error.into());
    }
    if let Err(error) = server.campaign.finish() {
        announce_party_close(&mut server.peers, PartyClose::Unconfirmed);
        return Err(error.into());
    }
    if let Some(lease) = lease
        && let Err(error) = lease.saved()
    {
        announce_party_close(&mut server.peers, PartyClose::Unconfirmed);
        return Err(error.into());
    }
    announce_party_close(&mut server.peers, PartyClose::Saved);
    if let Some(status) = status {
        status
            .finish()
            .map_err(|error| format!("La trace des pas de simulation est incomplète. {error}"))?;
    }
    Ok(())
}

struct AuthorityControl {
    lease: AuthorityLease,
    status: (Token, StatusServer),
    live_invitations: Option<LiveInvitations>,
}

fn authority_control(
    launch_path: &Path,
    config: &Config,
    address: SocketAddr,
    certificate: Option<String>,
    raw_token: Option<&OsStr>,
) -> Result<Option<AuthorityControl>, Box<dyn std::error::Error>> {
    let raw_invitations = std::env::var_os(SESSION_INVITATIONS_ENV);
    let lifetime = std::env::var_os(LIVE_INVITATIONS_ENV);
    let supports_disconnect =
        std::env::var_os(DISCONNECT_GUEST_ENV).as_deref() == Some(OsStr::new("1"));
    let Some(raw) = raw_token else {
        if raw_invitations.is_some() || lifetime.is_some() || supports_disconnect {
            return Err("Les invitations de session exigent l’administration du lanceur.".into());
        }
        return Ok(None);
    };
    let token: Token = serde_json::from_str(
        raw.to_str()
            .filter(|value| value.len() <= 80)
            .ok_or("Jeton d’administration invalide.")?,
    )?;
    let session = launch_path
        .parent()
        .ok_or("Session de lancement absente.")?;
    let name = session
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Session illisible.")?;
    let profile = session
        .parent()
        .and_then(Path::parent)
        .ok_or("Profil de jeu absent.")?;
    let campaign = config.campaign.parent().ok_or("Campagne absente.")?;
    if config.stop.is_none()
        || session.parent() != Some(profile.join("game-sessions").as_path())
        || config.campaign.file_name().and_then(|name| name.to_str()) != Some("state")
        || !campaign.starts_with(profile.join("games"))
    {
        return Err("L’administration est réservée à la campagne du profil installé.".into());
    }
    let scope = authority_scope(campaign, config.keys.len())?;
    let session_keys = if let Some(raw) = raw_invitations.as_ref() {
        let keys: Vec<String> = serde_json::from_str(
            raw.to_str()
                .filter(|value| value.len() <= 1 + 35 * MAX_COOPERATIVE_PLAYERS)
                .ok_or("Invitations de session invalides.")?,
        )
        .map_err(|_| "Invitations de session invalides.")?;
        if keys.iter().any(|key| config.keys.contains(key)) {
            return Err("Les invitations de session doivent être propres à cette partie.".into());
        }
        Some(keys)
    } else {
        None
    };
    let live_invitations = if let Some(lifetime) = lifetime {
        let seconds: u64 = lifetime
            .to_str()
            .and_then(|value| value.parse().ok())
            .ok_or("Durée des invitations invalide.")?;
        let keys = session_keys
            .clone()
            .filter(|keys| keys.len() == config.keys.len())
            .ok_or("Invitations de session manquantes.")?;
        Some(LiveInvitations::new(
            keys,
            Duration::from_secs(seconds),
            supports_disconnect,
        )?)
    } else {
        if supports_disconnect {
            return Err("La déconnexion exige les invitations de session.".into());
        }
        None
    };
    let status = if let Some(invites) = &live_invitations {
        StatusServer::bind_with_invitations(token, invites.clone())?
    } else {
        StatusServer::bind(token)?
    };
    let mut record = AuthorityRecord::running(
        token,
        std::process::id(),
        name.to_owned(),
        status.address(),
        address,
        certificate,
        config.keys.len(),
    )?;
    if live_invitations.is_some() {
        record = record.with_live_invitations(supports_disconnect)?;
    } else if let Some(keys) = session_keys {
        record = record.with_session_invitations(keys)?;
    }
    let lease = AuthorityLease::register(scope, record)?;
    Ok(Some(AuthorityControl {
        lease,
        status: (token, status),
        live_invitations,
    }))
}

fn receive(server: &mut Server) {
    if server.peers.len() < server.keys.len() * 2 {
        match server.listener.accept() {
            Ok(Some(link)) => server.peers.push(Peer {
                link,
                seat: None,
                admission_revision: 0,
                invitation_admission: 0,
                seen: Instant::now(),
                combat_revision: None,
                published_quests: None,
                published_progression: None,
                door_revision: None,
                reliable_input_sequence: 0,
                published_revisions: None,
                last_gesture_tick: None,
                follows_passages: false,
                campaign_journal: false,
                journal_revision: None,
                redirected: false,
                party: PartyPeer::default(),
            }),
            Ok(None) => (),
            Err(error) => warn!(%error, "Coop accept"),
        }
    }
    #[cfg(feature = "qualification")]
    let mut claimed = server
        .peers
        .iter()
        .filter_map(|peer| peer.seat)
        .collect::<BTreeSet<_>>();
    server.peers.retain_mut(|peer| {
        #[cfg(feature = "qualification")]
        let accepted = receive_peer(
            peer,
            &server.keys,
            server.live_invitations.as_ref(),
            &mut server.worlds,
            &mut server.presence_revision,
            &mut claimed,
        );
        #[cfg(not(feature = "qualification"))]
        let accepted = receive_peer(
            peer,
            &server.keys,
            server.live_invitations.as_ref(),
            &mut server.worlds,
            &mut server.presence_revision,
        );
        if accepted {
            return true;
        }
        if let Some(seat) = peer.seat {
            #[cfg(feature = "qualification")]
            claimed.remove(&seat);
            let mut state = server.worlds.area_mut(seat).zone.state_mut();
            disconnect(&mut state.seats[seat], &mut server.presence_revision);
        }
        false
    });
}

#[expect(
    clippy::too_many_lines,
    reason = "Admission and input are handled in wire order against the same authoritative peer state."
)]
fn receive_peer(
    peer: &mut Peer,
    keys: &[String],
    live_invitations: Option<&LiveInvitations>,
    worlds: &mut Worlds,
    presence_revision: &mut u64,
    #[cfg(feature = "qualification")] claimed: &mut BTreeSet<usize>,
) -> bool {
    if let (Some(invitations), Some(seat)) = (live_invitations, peer.seat)
        && !invitations.is_current_admission(seat, peer.invitation_admission)
    {
        peer.link.disconnect_by_host();
        return false;
    }
    if peer.seen.elapsed() > PEER_TIMEOUT {
        return false;
    }
    let Ok(requests) = peer.link.receive::<Request>() else {
        return false;
    };
    if peer.redirected {
        return true;
    }
    let now = Instant::now();
    let split = peer.link.supports_motion_datagrams();
    let mut requested_page = None;
    for request in requests {
        match request {
            Request::Join {
                identity: offered,
                seat,
                key,
                player_count,
                follow_passages,
                campaign_journal,
            } if peer.seat.is_none() => {
                // An out-of-roster seat cannot authenticate anything and must not
                // index the party or a live invitation table of another size.
                if seat >= keys.len() || seat >= worlds.residence.len() {
                    return refuse(peer, JOIN_CODE_REFUSED_REASON);
                }
                let admission = if let Some(invitations) = live_invitations {
                    invitations.admission(seat, &key, now)
                } else {
                    keys.get(seat)
                        .filter(|expected| **expected == key)
                        .map(|_| 0)
                };
                // The invitation is the only secret. Until it matches a current,
                // unexpired seat, every cause gets the same neutral answer so an
                // unauthenticated client cannot probe seats, versions or presence.
                let Some(admission) = admission else {
                    return refuse(peer, JOIN_CODE_REFUSED_REASON);
                };
                if player_count.unwrap_or(2) != keys.len() {
                    return refuse(peer, JOIN_COMPATIBILITY_REFUSED_REASON);
                }
                let host = &worlds.areas[&worlds.residence[seat]];
                if follow_passages
                    && offered != host.identity.on_wire(keys.len())
                    && worlds
                        .areas
                        .get(&offered.area)
                        .is_some_and(|area| offered == area.identity.on_wire(keys.len()))
                {
                    if !peer.link.complete_admission() {
                        return false;
                    }
                    return redirect(peer, 0, host.identity.on_wire(keys.len()));
                }
                if offered != host.identity.on_wire(keys.len()) {
                    return refuse(peer, JOIN_COMPATIBILITY_REFUSED_REASON);
                }
                #[cfg(feature = "qualification")]
                let seat_available = !host.zone.state().seats[seat].online
                    || (worlds.scripted.contains(&seat) && !claimed.contains(&seat));
                #[cfg(not(feature = "qualification"))]
                let seat_available = !host.zone.state().seats[seat].online;
                if !seat_available {
                    return refuse(peer, JOIN_SEAT_TAKEN_REASON);
                }
                if !peer.link.complete_admission() {
                    return false;
                }
                let host = worlds.area_mut(seat);
                let interrupted_door = {
                    let mut state = host.zone.state_mut();
                    let Ok(interrupted) = state.interrupt_reconnecting_door(seat) else {
                        return refuse(
                            peer,
                            "Impossible de reprendre le geste de porte ; réessayez après vérification de la partie.",
                        );
                    };
                    let resident = &mut state.seats[seat];
                    resident.input = Input {
                        sequence: resident.input.sequence,
                        heading: resident.input.heading,
                        ..default()
                    };
                    resident.online = true;
                    resident.seen = now;
                    peer.reliable_input_sequence = resident.input.sequence;
                    peer.party.sequence = resident.input.sequence;
                    interrupted
                };
                if interrupted_door {
                    host.effects_pending = true;
                }
                peer.seat = Some(seat);
                #[cfg(feature = "qualification")]
                claimed.insert(seat);
                peer.invitation_admission = admission;
                peer.follows_passages = follow_passages;
                peer.campaign_journal = follow_passages && campaign_journal;
                *presence_revision += 1;
                peer.admission_revision = *presence_revision;
            }
            Request::Input(input) if peer.seat.is_some() => {
                let index = peer.seat.expect("admitted peer");
                #[cfg(feature = "qualification")]
                if worlds.scripted.contains(&index) {
                    peer.seen = now;
                    continue;
                }
                let mut state = worlds.area_mut(index).zone.state_mut();
                let seat = &mut state.seats[index];
                if !seat.frozen
                    && !apply_reliable_input(
                        seat,
                        &mut peer.reliable_input_sequence,
                        split,
                        input,
                        now,
                    )
                {
                    continue;
                }
            }
            Request::CancelDoor {
                sequence,
                door,
                open,
            } if peer.seat.is_some() => {
                let index = peer.seat.expect("admitted peer");
                let mut state = worlds.area_mut(index).zone.state_mut();
                let seat = &mut state.seats[index];
                if sequence > peer.reliable_input_sequence && !seat.frozen {
                    peer.reliable_input_sequence = sequence;
                    seat.input.sequence = seat.input.sequence.max(sequence);
                    if seat.pending_action.is_none() {
                        seat.pending_action =
                            Some((sequence, super::Intent::CancelDoor { door, open }));
                    } else {
                        seat.action = Some(super::ActionResult {
                            sequence,
                            accepted: false,
                            attack_target: None,
                            dialogue_speaker: None,
                        });
                        seat.last_door = Some(super::DoorResult {
                            object: door,
                            open,
                            cancelled: true,
                        });
                        state.actions_changed = true;
                    }
                }
            }
            Request::Cross { sequence, door } if peer.follows_passages && peer.seat.is_some() => {
                let index = peer.seat.expect("admitted peer");
                #[cfg(feature = "qualification")]
                if worlds.scripted.contains(&index) {
                    peer.seen = now;
                    continue;
                }
                let mut state = worlds.area_mut(index).zone.state_mut();
                let seat = &mut state.seats[index];
                if sequence > peer.reliable_input_sequence && !seat.frozen {
                    peer.reliable_input_sequence = sequence;
                    seat.input.sequence = seat.input.sequence.max(sequence);
                    if seat.pending_action.is_none() {
                        seat.pending_action = Some((sequence, Intent::Cross(door)));
                    } else {
                        let _ = peer.link.queue(&Response::Passage {
                            sequence,
                            destination: None,
                        });
                    }
                }
            }
            Request::Journal { index } if peer.campaign_journal && peer.seat.is_some() => {
                requested_page = Some(index);
            }
            Request::Party(request) if peer.seat.is_some() => {
                if let Err(reason) = request.validate() {
                    return refuse(peer, &reason);
                }
                // Stale duplicates never execute twice; the original reply is
                // already on the reliable stream.
                if request.sequence > peer.party.sequence {
                    peer.party.request = Some(request);
                }
            }
            _ => return false,
        }
        peer.seen = now;
    }
    if let Some(index) = requested_page
        && let Some(seat) = peer.seat
        && peer
            .link
            .queue(&Response::Journal(worlds.journal_page(seat, index)))
            .is_err()
    {
        return false;
    }
    if let Some(MotionDatagram::Input(input)) = peer.link.receive_motion()
        && let Some(seat) = peer.seat
    {
        #[cfg(feature = "qualification")]
        if worlds.scripted.contains(&seat) {
            peer.seen = now;
            return true;
        }
        let input = Input {
            sequence: input.sequence,
            axis: input.axis,
            heading: input.heading,
            sprint: input.sprint,
            motion_started_us: input.motion_started_us,
            ..default()
        };
        let mut state = worlds.area_mut(seat).zone.state_mut();
        if state.seats[seat].frozen || apply_motion_input(&mut state.seats[seat], input, now) {
            peer.seen = now;
        }
    }
    true
}

fn refuse(peer: &mut Peer, reason: &str) -> bool {
    let _ = peer.link.queue(&Response::Refused {
        reason: reason.into(),
    });
    false
}

fn announce_party_close(peers: &mut [Peer], outcome: PartyClose) {
    for peer in peers.iter_mut().filter(|peer| peer.seat.is_some()) {
        let _ = peer.link.queue(&Response::Refused {
            reason: outcome.reason().into(),
        });
        if let Link::Quic(link) = &mut peer.link {
            link.begin_finish_notice();
        }
    }
    let deadline = Instant::now() + CLOSE_NOTICE_DEADLINE;
    for peer in peers.iter_mut().filter(|peer| peer.seat.is_some()) {
        let _ = peer.link.finish_notice(deadline);
    }
}

fn redirect(peer: &mut Peer, sequence: u64, destination: Identity) -> bool {
    peer.seat = None;
    peer.redirected = true;
    peer.seen = Instant::now();
    peer.link
        .queue(&Response::Passage {
            sequence,
            destination: Some(destination),
        })
        .is_ok()
}

fn apply_reliable_input(
    seat: &mut Seat,
    sequence: &mut u64,
    split: bool,
    input: Input,
    now: Instant,
) -> bool {
    let axis = Vec2::from_array(input.axis);
    if input.sequence <= *sequence
        || (!split && input.sequence <= seat.input.sequence)
        || !input.heading.is_finite()
        || !axis.is_finite()
        || axis.length_squared() > 1.01
    {
        return false;
    }
    *sequence = input.sequence;
    apply_motion_input(seat, input, now);
    // A newer datagram can arrive before the reliable jump or action.
    seat.input.jump |= input.jump;
    if let Some(intent) = input.intent()
        && seat.pending_action.is_none()
    {
        seat.pending_action = Some((input.sequence, intent));
    }
    true
}

fn apply_motion_input(seat: &mut Seat, mut input: Input, now: Instant) -> bool {
    if input.sequence <= seat.input.sequence {
        return false;
    }
    input.jump |= seat.input.jump;
    seat.input = input;
    seat.seen = now;
    true
}

fn disconnect(seat: &mut Seat, presence_revision: &mut u64) {
    seat.online = false;
    seat.pending_action = None;
    seat.passage = None;
    seat.dialogue_reply = None;
    *presence_revision += 1;
}

#[expect(
    clippy::too_many_arguments,
    reason = "The publication pass keeps the authority revision, resident peers and confirmed party gate together."
)]
#[expect(
    clippy::too_many_lines,
    reason = "One peer publication keeps snapshot, doors, dialogue and confirmed party state in wire order."
)]
fn send_snapshot(
    host: &mut HostedZone,
    residence: &[AreaId],
    peers: &mut Vec<Peer>,
    revision: &mut u64,
    area: AreaId,
    inventory: &[u64; MAX_COOPERATIVE_PLAYERS],
    journal: &[JournalStamp],
    party_ready: bool,
) {
    let mut zone = host.zone.state_mut();
    let tick = zone.tick();
    let gesture_clock = zone
        .session
        .state()
        .simulation
        .as_ref()
        .map(|simulation| simulation.elapsed_ns);
    let presence_revision = *revision;
    let mut slots = [Player::default(); MAX_COOPERATIVE_PLAYERS];
    for (index, (seat, slot)) in zone.seats.iter().zip(&mut slots).enumerate() {
        if seat.body.is_none() {
            continue;
        }
        let actor = &zone.session.state().actors[&seat.actor];
        let position = seat
            .return_pending
            .as_ref()
            .map_or(actor.position, |pending| pending.position);
        *slot = Player {
            online: seat.online,
            position: [position.x, position.y, position.z],
            heading: seat.input.heading,
            applied: seat.input.sequence,
            motion_started_us: seat.input.motion_started_us,
            inventory: inventory[index],
            action: host.published.action[index],
            door: host.published.door_action[index],
            pending_door: seat.pending_door.map(|pending| super::DoorIntent {
                object: pending.door,
                open: pending.open,
            }),
            gesture: if host.identity.gesture && seat.online {
                host.published
                    .gestures
                    .get(index)
                    .copied()
                    .flatten()
                    .and_then(|mut sample| {
                        let elapsed = gesture_clock?
                            .checked_sub(host.published.gesture_clock_ns?)?
                            / 1_000_000;
                        sample.elapsed_ms = sample
                            .elapsed_ms
                            .saturating_add(u32::try_from(elapsed).unwrap_or(u32::MAX));
                        sample.revision = tick;
                        (sample.elapsed_ms < sample.duration_ms).then_some(sample)
                    })
            } else {
                None
            },
        };
    }
    let players = &slots[..zone.seats.len()];
    let gesture_active = players.iter().any(|player| player.gesture.is_some());
    let motion = MotionDatagram::State(
        MotionState::new(
            tick,
            presence_revision,
            players.iter().copied().map(Player::motion),
        )
        .expect("admitted party size"),
    );
    let revisions = (presence_revision, host.durable_revision);
    let door_revision = host.door_revision;
    peers.retain_mut(|peer| {
        let Some(seat) = peer.seat else { return true };
        if residence[seat] != area {
            return true;
        }
        let stamp = journal[seat];
        let split = peer.link.supports_motion_datagrams();
        let journal_changed =
            peer.campaign_journal && peer.journal_revision != Some(stamp.revision);
        let projected_quests = host.published.quests.get(seat);
        let quests = match projected_quests {
            Some(states) if peer.published_quests.as_ref() != Some(states) => Some(states.clone()),
            _ => None,
        };
        let projected_progression = host
            .published
            .progression
            .get(seat)
            .map(|&(experience, rank)| ProgressionView { experience, rank });
        let progression = (peer.published_progression != projected_progression)
            .then_some(projected_progression)
            .flatten();
        let doors =
            (peer.door_revision != Some(door_revision)).then(|| host.published.doors.clone());
        let party_due = party_ready
            && (peer
                .party
                .pending
                .as_ref()
                .is_some_and(|pending| pending.confirmed)
                || peer.party.notify
                || (peer.party.watch && peer.party.sent_revision != Some(host.durable_revision)));
        let send_snapshot = !split
            || peer.published_revisions != Some(revisions)
            || quests.is_some()
            || journal_changed
            || progression.is_some()
            || party_due
            || (host.identity.gesture
                && ((gesture_active && tick.is_multiple_of(6))
                    || (!gesture_active && peer.last_gesture_tick.is_some())));
        let result = if send_snapshot {
            let combat = (peer.combat_revision != Some(host.combat_revision))
                .then(|| host.published.combat.clone());
            peer.link.queue(&Response::Snapshot(Snapshot {
                tick,
                gesture_revision: host.identity.gesture.then_some(tick),
                presence_revision: split.then_some(presence_revision),
                players: players.to_vec(),
                taken: host.published.taken.clone(),
                combat,
                quests,
                progression,
                journal: journal_changed.then_some(stamp),
            }))
        } else {
            Ok(())
        };
        let result = match (result, doors) {
            (Ok(()), Some(states)) => peer.link.queue(&Response::Doors {
                revision: door_revision,
                states,
            }),
            (result, _) => result,
        };
        if result.is_err()
            || (split && peer.link.queue_motion(&motion).is_err())
            || zone.seats[seat]
                .dialogue_reply
                .take()
                .is_some_and(|(sequence, offer)| {
                    peer.link
                        .queue(&Response::Dialogue { sequence, offer })
                        .is_err()
                })
        {
            disconnect(&mut zone.seats[seat], revision);
            return false;
        }
        peer.combat_revision = Some(host.combat_revision);
        peer.published_quests = projected_quests.cloned();
        peer.published_progression = projected_progression;
        peer.door_revision = Some(door_revision);
        if send_snapshot {
            peer.last_gesture_tick = gesture_active.then_some(tick);
        }
        peer.published_revisions = Some(revisions);
        if journal_changed {
            peer.journal_revision = Some(stamp.revision);
        }
        if party_due {
            let page = peer
                .party
                .pending
                .as_ref()
                .map_or(peer.party.page, |p| p.page);
            match party_reply(&host.party, &zone, seat, host.durable_revision, page) {
                Ok(view) => {
                    let mut key = view.clone();
                    key.revision = 0;
                    let changed = peer.party.sent.as_ref() != Some(&key);
                    let outcome = peer
                        .party
                        .pending
                        .as_ref()
                        .filter(|pending| pending.confirmed)
                        .map(|pending| (pending.sequence, pending.outcome));
                    if outcome.is_some() || peer.party.notify || changed {
                        let reply = PartyReply {
                            sequence: outcome.map_or(0, |(sequence, _)| sequence),
                            outcome: outcome.map(|(_, outcome)| outcome),
                            view,
                        };
                        if peer.link.queue(&Response::Party(reply)).is_err() {
                            disconnect(&mut zone.seats[seat], revision);
                            return false;
                        }
                        peer.party.sent = Some(key);
                        peer.party.pending = None;
                        peer.party.notify = false;
                    }
                    peer.party.sent_revision = Some(host.durable_revision);
                }
                Err(error) => {
                    warn!(%error, seat, "Cooperative party view refused");
                    disconnect(&mut zone.seats[seat], revision);
                    return false;
                }
            }
        }
        true
    });
}

/// Build one seat's confirmed overlay from the durable authority state. The
/// roster is the set of connected seats with a physical body in this area.
fn party_reply(
    catalog: &PartyCatalog,
    zone: &ZoneState,
    seat: usize,
    revision: u64,
    page: u32,
) -> Result<PartyView, String> {
    let online = zone
        .seats
        .iter()
        .enumerate()
        .filter_map(|(index, resident)| {
            if !(resident.body.is_some() && resident.online) {
                return None;
            }
            let slot = u8::try_from(index + 1).ok()?;
            Some((slot, resident.actor))
        })
        .collect::<Vec<_>>();
    let viewer = zone.seats.get(seat).ok_or("party seat is absent")?.actor;
    PartyView::confirmed(catalog, &zone.session, &online, viewer, revision, page)
}

/// Opt-in tick script and authority trace for the SIM-31 qualification runs.
/// The module is absent from delivered builds and inactive without both
/// `FORGE_COOP_QUALIFY_INPUT_SCRIPT` and `FORGE_COOP_QUALIFY_AUTHORITY_TRACE`.
#[cfg(feature = "qualification")]
mod qualification {
    use super::super::party_wire::{PartyIntent, PartyRequest};
    use super::super::zone::{SeatContacts, Zone};
    use super::super::{ActionResult, CombatView, DialogueChoice, Input, Intent, QuestStates};
    use super::Worlds;
    use forge_core::{AreaId, ContentHash, EntityId, ModuleId};
    use forge_delivery::module_runtime::LoadedModuleZone;
    use forge_gameplay::GameplayEvent;
    use serde::{Deserialize, Serialize};
    use std::{
        collections::BTreeMap,
        fs::{self, File},
        io::{BufWriter, Write},
        path::{Path, PathBuf},
        time::Instant,
    };

    const SCRIPT_SCHEMA: &str = "forge.cooperative-script.v1";
    const SCRIPT_SCHEMA_V2: &str = "forge.cooperative-script.v2";
    const MAX_SCRIPT_BYTES: u64 = 4 * 1024 * 1024;
    const MAX_SCRIPT_STEPS: usize = 20_000;

    #[derive(Clone, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(super) struct Script {
        pub(super) schema: String,
        pub(super) module: ModuleId,
        pub(super) area: AreaId,
        pub(super) first_tick: u64,
        pub(super) steps: Vec<ScriptStep>,
        #[serde(skip)]
        pub(super) cursor: usize,
    }

    #[derive(Clone, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(super) struct ScriptStep {
        pub(super) tick: u64,
        pub(super) seat: usize,
        pub(super) sequence: u64,
        pub(super) axis: [f32; 2],
        pub(super) heading: f32,
        #[serde(default)]
        pub(super) sprint: bool,
        #[serde(default)]
        pub(super) jump: bool,
        #[serde(default)]
        pub(super) pickup: Option<EntityId>,
        #[serde(default)]
        pub(super) attack: Option<EntityId>,
        #[serde(default)]
        pub(super) talk: Option<EntityId>,
        #[serde(default)]
        pub(super) dialogue_choice: Option<DialogueChoice>,
        // Preserve the difference between an omitted field and an explicit null.
        #[serde(default, deserialize_with = "present_party")]
        pub(super) party: PartyField,
    }

    #[derive(Clone, Copy, Default)]
    pub(super) struct PartyField {
        present: bool,
        pub(super) value: Option<PartyIntent>,
    }

    impl PartyField {
        pub(super) fn is_some(self) -> bool {
            self.present
        }

        #[cfg(test)]
        pub(super) fn new(value: PartyIntent) -> Self {
            Self {
                present: true,
                value: Some(value),
            }
        }
    }

    fn present_party<'de, D>(deserializer: D) -> Result<PartyField, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Option::<PartyIntent>::deserialize(deserializer).map(|value| PartyField {
            present: true,
            value,
        })
    }

    impl Script {
        pub(super) fn is_v2(&self) -> bool {
            self.schema == SCRIPT_SCHEMA_V2
        }

        fn read(path: &Path, loaded: &LoadedModuleZone, seats: usize) -> Result<Self, String> {
            if !path.is_absolute() {
                return Err("Le script de qualification exige un chemin absolu.".into());
            }
            let metadata = fs::metadata(path)
                .map_err(|error| format!("Le script de qualification est illisible. {error}"))?;
            if !metadata.is_file() || metadata.len() > MAX_SCRIPT_BYTES {
                return Err(
                    "Le script de qualification doit être un fichier de 4 Mio au plus.".into(),
                );
            }
            let bytes = fs::read(path)
                .map_err(|error| format!("Le script de qualification est illisible. {error}"))?;
            let script: Self = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Le script de qualification est invalide. {error}"))?;
            script.validate(loaded, seats)?;
            Ok(script)
        }

        fn validate(&self, loaded: &LoadedModuleZone, seats: usize) -> Result<(), String> {
            if self.schema != SCRIPT_SCHEMA && !self.is_v2() {
                return Err("Schéma du script de qualification non pris en charge.".into());
            }
            if self.module != loaded.manifest.module_id {
                return Err(
                    "Le script de qualification ne correspond pas au module chargé.".into(),
                );
            }
            if self.area != loaded.zone.head().base.terrain.area_id {
                return Err(
                    "Le script de qualification ne correspond pas à la zone ouverte.".into(),
                );
            }
            if self.steps.is_empty() || self.steps.len() > MAX_SCRIPT_STEPS {
                return Err("Le script de qualification doit contenir de 1 à 20 000 pas.".into());
            }
            if self.is_v2() && self.steps.len() > 512 {
                return Err("Le script de groupe dépasse 512 pas.".into());
            }
            if self.first_tick == 0 {
                return Err("Le script de qualification doit commencer au tick 1 ou après.".into());
            }
            let mut sequences = BTreeMap::new();
            for (index, step) in self.steps.iter().enumerate() {
                let offset = u64::try_from(index)
                    .map_err(|_| "Le script de qualification est trop long.".to_string())?;
                let expected = self
                    .first_tick
                    .checked_add(offset)
                    .ok_or("Le script de qualification dépasse le tick maximal.")?;
                if step.tick != expected {
                    return Err(format!(
                        "Les ticks du script de qualification doivent être contigus à partir de {}.",
                        self.first_tick
                    ));
                }
                if step.seat >= seats {
                    return Err(format!(
                        "La place {} du script de qualification n’existe pas.",
                        step.seat + 1
                    ));
                }
                if step.sequence == 0 {
                    return Err(format!(
                        "La séquence du pas {} doit être strictement positive.",
                        step.tick
                    ));
                }
                if !step.axis[0].is_finite()
                    || !step.axis[1].is_finite()
                    || !step.heading.is_finite()
                    || step.axis[0] * step.axis[0] + step.axis[1] * step.axis[1] > 1.01
                {
                    return Err(format!(
                        "Le pas {} du script de qualification contient un axe ou un cap invalide.",
                        step.tick
                    ));
                }
                let intentions = usize::from(step.pickup.is_some())
                    + usize::from(step.attack.is_some())
                    + usize::from(step.talk.is_some())
                    + usize::from(step.dialogue_choice.is_some())
                    + usize::from(step.party.is_some());
                validate_script_party(self.is_v2(), step)?;
                if intentions > 1 {
                    return Err(format!(
                        "Le pas {} du script de qualification contient plusieurs intentions.",
                        step.tick
                    ));
                }
                match sequences.get(&step.seat) {
                    Some(&previous) if step.sequence <= previous => {
                        return Err(format!(
                            "Les séquences de la place {} doivent strictement croître.",
                            step.seat + 1
                        ));
                    }
                    _ => {
                        sequences.insert(step.seat, step.sequence);
                    }
                }
            }
            Ok(())
        }
    }

    fn validate_script_party(is_v2: bool, step: &ScriptStep) -> Result<(), String> {
        if step.party.present {
            let intent = step
                .party
                .value
                .ok_or("Une intention de groupe ne peut pas être nulle.")?;
            if !is_v2
                || !matches!(
                    intent,
                    PartyIntent::ProposeTrade { .. } | PartyIntent::AcceptTrade { .. }
                )
            {
                return Err("Intention de groupe incompatible avec le script.".into());
            }
            PartyRequest {
                sequence: step.sequence,
                page: 0,
                intent: Some(intent),
            }
            .validate()?;
        }
        Ok(())
    }

    impl ScriptStep {
        fn intent(&self) -> Option<Intent> {
            match (self.pickup, self.attack, self.talk, self.dialogue_choice) {
                (Some(object), None, None, None) => Some(Intent::Pickup(object)),
                (None, Some(target), None, None) => Some(Intent::Attack(target)),
                (None, None, Some(speaker), None) => Some(Intent::Talk(speaker)),
                (None, None, None, Some(choice)) => Some(Intent::ChooseDialogue(choice)),
                _ => None,
            }
        }
    }

    fn validate_party_step(
        worlds: &Worlds,
        peers: &[super::Peer],
        area: AreaId,
        step: &ScriptStep,
        intent: PartyIntent,
    ) -> Result<(), String> {
        if worlds.areas.values().any(|host| host.effects_pending) {
            return Err("La campagne attend encore une confirmation.".into());
        }
        let peer = peers
            .iter()
            .find(|peer| peer.seat == Some(step.seat))
            .ok_or("La place de groupe scriptée n’est pas connectée.")?;
        let zone = worlds
            .areas
            .get(&area)
            .ok_or("La zone de la place scriptée n’est pas hébergée.")?
            .zone
            .state();
        let resident = zone
            .seats
            .get(step.seat)
            .ok_or("La place de groupe scriptée est absente.")?;
        if resident.pending_action.is_some()
            || peer.party.request.is_some()
            || peer.party.pending.is_some()
            || peer.party.handed
            || step.sequence <= peer.party.sequence
        {
            return Err("La place de groupe scriptée n’est pas disponible.".into());
        }
        let other = match intent {
            PartyIntent::ProposeTrade { recipient, .. } => Some(recipient),
            PartyIntent::AcceptTrade { offer } => zone
                .session
                .trade_offers_for(resident.actor)
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|view| view.offer.id == offer)
                .map(|view| view.offer.sender),
            _ => None,
        };
        if let Some(other) = other {
            let other_seat = zone
                .seats
                .iter()
                .position(|seat| {
                    seat.actor == other && seat.body.is_some() && seat.online && !seat.frozen
                })
                .ok_or("L’autre acteur n’est pas une place présente.")?;
            if worlds.residence.get(other_seat) != Some(&area)
                || peers
                    .iter()
                    .filter(|peer| peer.seat == Some(other_seat))
                    .count()
                    != 1
            {
                return Err("L’autre acteur n’est pas authentifié dans cette zone.".into());
            }
        }
        PartyRequest {
            sequence: step.sequence,
            page: 0,
            intent: Some(intent),
        }
        .validate()
    }

    pub(super) fn validate_step_context(
        worlds: &Worlds,
        peers: &[super::Peer],
        area: AreaId,
        step: &ScriptStep,
        is_v2: bool,
    ) -> Result<(), String> {
        if is_v2 {
            let connections = peers
                .iter()
                .filter(|peer| peer.seat == Some(step.seat))
                .count();
            let resident = worlds
                .areas
                .get(&area)
                .ok_or("La zone de la place scriptée n’est pas hébergée.")?
                .zone
                .state()
                .seats
                .get(step.seat)
                .ok_or("La place scriptée est absente.")?;
            if connections != 1 || resident.body.is_none() || !resident.online || resident.frozen {
                return Err("La place scriptée n’est pas authentifiée et présente.".into());
            }
        }
        if let Some(intent) = step.party.value {
            validate_party_step(worlds, peers, area, step, intent)?;
        }
        Ok(())
    }

    pub(super) fn apply_step(
        zone: &mut Zone,
        step: &ScriptStep,
        now: Instant,
    ) -> Result<(), String> {
        let mut state = zone.state_mut();
        let Some(seat) = state.seats.get_mut(step.seat) else {
            return Err(format!(
                "La place {} du script de qualification n’existe pas.",
                step.seat + 1
            ));
        };
        if seat.body.is_none() {
            return Err(format!(
                "La place {} du script de qualification n’est pas résidente dans la zone autoritaire.",
                step.seat + 1
            ));
        }
        if step.sequence <= seat.input.sequence {
            return Err(format!(
                "La séquence {} du script de qualification doit dépasser l’entrée appliquée {} de la place {}.",
                step.sequence,
                seat.input.sequence,
                step.seat + 1
            ));
        }
        if seat.pending_action.is_some() {
            return Err(format!(
                "Une action de la place {} n’a pas été consommée avant le pas {}.",
                step.seat + 1,
                step.tick
            ));
        }
        seat.online = true;
        seat.seen = now;
        seat.input = Input {
            sequence: step.sequence,
            axis: step.axis,
            heading: step.heading,
            sprint: step.sprint,
            jump: step.jump,
            pickup: None,
            attack: None,
            talk: None,
            dialogue_choice: None,
            door: None,
            motion_started_us: 0,
        };
        seat.pending_action = step.intent().map(|intent| (step.sequence, intent));
        Ok(())
    }

    pub(super) fn from_environment(
        loaded: &LoadedModuleZone,
        seats: usize,
    ) -> Result<(Option<Script>, Option<PathBuf>), String> {
        let script_path = std::env::var_os("FORGE_COOP_QUALIFY_INPUT_SCRIPT").map(PathBuf::from);
        let trace_path = std::env::var_os("FORGE_COOP_QUALIFY_AUTHORITY_TRACE").map(PathBuf::from);
        match (&script_path, &trace_path) {
            (None, None) => return Ok((None, None)),
            (None, Some(_)) => {
                return Err(
                    "La trace autoritaire de qualification exige un script d’entrées.".into(),
                );
            }
            (Some(_), None) => {
                return Err("Le script de qualification exige une trace autoritaire.".into());
            }
            (Some(_), Some(path)) => {
                if !path.is_absolute() {
                    return Err(
                        "La trace autoritaire de qualification exige un chemin absolu.".into(),
                    );
                }
                if path.exists() {
                    return Err("La trace autoritaire de qualification existe déjà.".into());
                }
            }
        }
        let script = script_path
            .as_deref()
            .map(|path| Script::read(path, loaded, seats))
            .transpose()?;
        Ok((script, trace_path))
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
    pub(super) struct ActionTrace {
        pub(super) sequence: u64,
        pub(super) accepted: bool,
        pub(super) attack_target: Option<EntityId>,
        pub(super) dialogue_speaker: Option<EntityId>,
    }

    impl From<ActionResult> for ActionTrace {
        fn from(action: ActionResult) -> Self {
            Self {
                sequence: action.sequence,
                accepted: action.accepted,
                attack_target: action.attack_target,
                dialogue_speaker: action.dialogue_speaker,
            }
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize)]
    pub(super) struct AreaTrace {
        pub(super) area: AreaId,
        pub(super) tick: u64,
        pub(super) source_hash: ContentHash,
        pub(super) positions: Vec<[u32; 3]>,
        pub(super) contacts: Vec<SeatContacts>,
        pub(super) online: Vec<bool>,
        pub(super) applied: Vec<u64>,
        pub(super) inventory: Vec<u64>,
        pub(super) action: Vec<Option<ActionTrace>>,
        pub(super) taken: Vec<EntityId>,
        pub(super) combat: CombatView,
        pub(super) quests: QuestStates,
        pub(super) events: Vec<GameplayEvent>,
        pub(super) action_events: Vec<GameplayEvent>,
        /// Live state only; a staged tick is not a confirmed checkpoint.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(super) party_inventory: Option<Vec<serde_json::Value>>,
    }

    impl AreaTrace {
        #[must_use]
        pub(super) fn capture(area: AreaId, zone: &Zone, include_party: bool) -> Self {
            let state = zone.state();
            let durable = state.durable_view();
            Self {
                area,
                tick: state.tick(),
                source_hash: state.session.source_hash(),
                positions: state
                    .positions()
                    .map(|position| {
                        [
                            position.x.to_bits(),
                            position.y.to_bits(),
                            position.z.to_bits(),
                        ]
                    })
                    .collect(),
                contacts: zone.qualification_contacts(),
                online: state.seats.iter().map(|seat| seat.online).collect(),
                applied: state.seats.iter().map(|seat| seat.input.sequence).collect(),
                inventory: durable.inventory,
                action: durable
                    .action
                    .into_iter()
                    .map(|action| action.map(ActionTrace::from))
                    .collect(),
                taken: durable.taken,
                combat: durable.combat,
                quests: durable.quests.into_iter().next().expect("admitted party"),
                events: state
                    .session
                    .state()
                    .last_frame
                    .as_ref()
                    .map_or_else(Vec::<GameplayEvent>::new, |receipt| receipt.events.clone()),
                action_events: state
                    .session
                    .state()
                    .receipts
                    .iter()
                    .filter(|receipt| receipt.tick == state.tick())
                    .flat_map(|receipt| receipt.events.clone())
                    .collect(),
                party_inventory: include_party.then(|| state.seats.iter().enumerate().map(|(seat, entry)| {
                    let actor = state.session.state().actors.get(&entry.actor);
                    serde_json::json!({"seat":seat,"actor":entry.actor,"online":entry.online,
                        "inventory":actor.map(|value| &value.inventory),"equipped":actor.map(|value| &value.equipped)})
                }).collect()),
            }
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize)]
    pub(super) struct AuthorityTick {
        pub(super) tick: u64,
        pub(super) allow_actions: bool,
        pub(super) staged: bool,
        pub(super) areas: Vec<AreaTrace>,
        /// Peer results may still be awaiting their campaign checkpoint.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(super) party_results: Option<Vec<serde_json::Value>>,
    }

    impl AuthorityTick {
        pub(super) fn capture(
            tick: u64,
            allow_actions: bool,
            staged: bool,
            worlds: &Worlds,
            peers: &[super::Peer],
            include_party: bool,
        ) -> Result<Self, String> {
            if include_party
                && (worlds.areas.len() != 1
                    || worlds.areas.values().any(|host| {
                        let state = host.zone.state();
                        state.seats.iter().any(|seat| {
                            state
                                .session
                                .state()
                                .actors
                                .get(&seat.actor)
                                .is_none_or(|actor| actor.inventory.len() > 32)
                        })
                    }))
            {
                return Err("La trace de groupe dépasse son périmètre borné.".into());
            }
            let areas = worlds
                .areas
                .iter()
                .filter(|(_, host)| host.stepped)
                .map(|(&area, host)| AreaTrace::capture(area, &host.zone, include_party))
                .collect::<Vec<_>>();
            if areas.is_empty() {
                return Err(
                    "La zone scriptée n’a pas avancé pendant le tick de qualification.".into(),
                );
            }
            if areas.iter().any(|area| area.tick != tick) {
                return Err(format!(
                    "Le script de qualification attend le tick {tick}, mais une zone autoritaire observe un autre tick."
                ));
            }
            Ok(Self {
                tick,
                allow_actions,
                staged,
                areas,
                party_results: include_party.then(|| {
                    peers
                        .iter()
                        .filter_map(|peer| {
                            let seat = peer.seat?;
                            let pending = peer.party.pending.as_ref()?;
                            Some(serde_json::json!({"seat":seat,"sequence":pending.sequence,
                        "outcome":pending.outcome,"confirmed":pending.confirmed}))
                        })
                        .collect()
                }),
            })
        }

        #[cfg(test)]
        #[must_use]
        pub(super) fn single(tick: u64, area: AreaId, zone: &Zone) -> Self {
            Self {
                tick,
                allow_actions: true,
                staged: false,
                areas: vec![AreaTrace::capture(area, zone, false)],
                party_results: None,
            }
        }
    }

    pub(super) fn write_trace(path: &Path, ticks: &[AuthorityTick]) -> Result<(), String> {
        let file = File::create_new(path)
            .map_err(|error| format!("La trace autoritaire ne peut pas être créée. {error}"))?;
        let mut writer = BufWriter::new(file);
        for tick in ticks {
            serde_json::to_writer(&mut writer, tick)
                .map_err(|error| format!("La trace autoritaire est invalide. {error}"))?;
            writer
                .write_all(b"\n")
                .map_err(|error| format!("La trace autoritaire est incomplète. {error}"))?;
        }
        writer
            .flush()
            .map_err(|error| format!("La trace autoritaire est incomplète. {error}"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::module_game::cooperative::zone::tests::linked_fixture;

        fn step(tick: u64, sequence: u64) -> ScriptStep {
            ScriptStep {
                tick,
                seat: 0,
                sequence,
                axis: [0.0, 0.0],
                heading: 0.0,
                sprint: false,
                jump: false,
                pickup: None,
                attack: None,
                talk: None,
                dialogue_choice: None,
                party: PartyField::default(),
            }
        }

        #[test]
        fn v2_party_intent_is_optional_versioned_and_exclusive() {
            let (_fixture, passage, loaded, _) = linked_fixture();
            let mut action = step(1, 1);
            action.party = PartyField::new(PartyIntent::AcceptTrade {
                offer: forge_core::CommandId::deterministic("qualification-offer"),
            });
            let mut script = Script {
                schema: SCRIPT_SCHEMA.into(),
                module: loaded[0].manifest.module_id,
                area: passage.source,
                first_tick: 1,
                steps: vec![action],
                cursor: 0,
            };
            assert!(script.validate(&loaded[0], 2).is_err());
            script.schema = SCRIPT_SCHEMA_V2.into();
            assert!(script.validate(&loaded[0], 2).is_ok());
            script.steps[0].pickup = Some(forge_core::EntityId::deterministic("pickup"));
            assert!(script.validate(&loaded[0], 2).is_err());
        }

        #[test]
        fn v1_rejects_present_null_party_field() {
            let (_fixture, passage, loaded, _) = linked_fixture();
            let mut row =
                serde_json::json!({"tick":1,"seat":0,"sequence":1,"axis":[0.0,0.0],"heading":0.0});
            let absent: ScriptStep = serde_json::from_value(row.clone()).unwrap();
            assert!(!absent.party.is_some());
            let mut script = Script {
                schema: SCRIPT_SCHEMA.into(),
                module: loaded[0].manifest.module_id,
                area: passage.source,
                first_tick: 1,
                steps: vec![absent],
                cursor: 0,
            };
            assert!(script.validate(&loaded[0], 2).is_ok());
            row["party"] = serde_json::Value::Null;
            let present_null: ScriptStep = serde_json::from_value(row).unwrap();
            assert!(present_null.party.is_some());
            assert!(present_null.party.value.is_none());
            script.steps[0] = present_null;
            assert!(script.validate(&loaded[0], 2).is_err());
            script.schema = SCRIPT_SCHEMA_V2.into();
            assert!(script.validate(&loaded[0], 2).is_err());
        }

        #[test]
        fn script_requires_contiguous_ticks_and_forward_sequences() {
            let (_fixture, passage, loaded, _) = linked_fixture();
            let valid = Script {
                schema: SCRIPT_SCHEMA.into(),
                module: loaded[0].manifest.module_id,
                area: passage.source,
                first_tick: 1,
                steps: vec![step(1, 1), step(2, 2)],
                cursor: 0,
            };
            assert!(valid.validate(&loaded[0], 2).is_ok());

            let mut gap = valid.clone();
            gap.steps[1].tick = 3;
            assert!(gap.validate(&loaded[0], 2).is_err());

            let mut regression = valid.clone();
            regression.steps[1].sequence = 1;
            assert!(regression.validate(&loaded[0], 2).is_err());

            let mut duplicate_tick = valid.clone();
            duplicate_tick.steps[1].tick = 1;
            assert!(duplicate_tick.validate(&loaded[0], 2).is_err());
        }
    }
}

#[cfg(test)]
mod tests;
