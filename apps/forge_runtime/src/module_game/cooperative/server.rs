use super::campaign::{Campaign, CampaignState, SeatProgress};
use super::status::StatusPublisher;
use super::zone::{DurableView, PERIOD, Seat, Zone};
use super::{
    CampaignQuest, Identity, Input, Intent, JournalPage, JournalStamp, Link, Player, Request,
    Response, Snapshot, identity,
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
    quest_revision: Option<u64>,
    reliable_input_sequence: u64,
    published_revisions: Option<(u64, u64)>,
    follows_passages: bool,
    campaign_journal: bool,
    journal_revision: Option<u64>,
    redirected: bool,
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
    published: DurableView,
    combat_revision: u64,
    quest_revision: u64,
    durable_revision: u64,
    checkpoint_positions: Vec<forge_core::Vec3>,
    checkpoint_tick: u64,
    occupied: bool,
    stepped: bool,
}

impl HostedZone {
    fn new(identity: Identity, zone: Zone, occupied: bool) -> Self {
        let state = zone.state();
        Self {
            identity,
            published: state.durable_view(),
            combat_revision: 0,
            quest_revision: 0,
            durable_revision: 0,
            checkpoint_positions: state.positions().collect(),
            checkpoint_tick: state.tick(),
            zone,
            occupied,
            stepped: false,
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
            if quests_changed {
                self.quest_revision += 1;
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
    revision: u64,
    // Exclusive upper bound of each area's entries in the confirmed journal.
    sections: Vec<(u32, AreaId)>,
}

impl CampaignJournal {
    fn stamp(&self) -> JournalStamp {
        JournalStamp {
            revision: self.revision,
            total: self.sections.last().map_or(0, |&(end, _)| end),
        }
    }
}

struct Worlds {
    residence: Vec<AreaId>,
    areas: BTreeMap<AreaId, HostedZone>,
    journal: CampaignJournal,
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
        self.journal.revision = self.journal.revision.saturating_add(1);
    }

    fn journal_page(&self, index: u32) -> JournalPage {
        JournalPage {
            stamp: self.journal.stamp(),
            index,
            entry: self.journal_entry(index),
        }
    }

    fn journal_entry(&self, index: u32) -> Option<CampaignQuest> {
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
            status: host.published.quests.status_at(offset)?,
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
        })
    }

    fn advance(&mut self) -> Result<(), String> {
        if self.staged.is_some() && self.campaign.poll()? {
            self.confirm_checkpoint()?;
        }

        receive(self);
        let allow_actions = self.staged.is_none();
        let mut changed = Vec::new();
        let mut checkpoint = false;
        for (&area, host) in &mut self.worlds.areas {
            let step = host
                .occupied
                .then(|| host.zone.step(allow_actions))
                .transpose()?
                .flatten();
            host.stepped = step.is_some();
            if let Some(effects_changed) = step {
                if effects_changed {
                    changed.push(area);
                }
                checkpoint |= allow_actions && (effects_changed || host.position_checkpoint_due());
            }
        }
        let mut crossing = allow_actions.then(|| self.prepare_crossing()).flatten();
        if checkpoint || crossing.is_some() {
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
        let residence = &self.worlds.residence;
        let journal = self.worlds.journal.stamp();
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
                    journal,
                );
            }
        }
        Ok(())
    }

    fn confirm_checkpoint(&mut self) -> Result<(), String> {
        let staged = self.staged.take().expect("pending campaign write");
        let mut refresh_journal = staged.crossing.is_some();
        for saved in staged.zones {
            refresh_journal |= self
                .worlds
                .areas
                .get_mut(&saved.area)
                .expect("staged area")
                .confirm(saved);
        }
        if let Some(crossing) = staged.crossing {
            self.confirm_crossing(crossing)?;
        }
        if refresh_journal {
            self.worlds.refresh_journal();
        }
        self.last_save = Some(Instant::now());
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
        let (listener, certificate) = quic::Listener::bind(config.address)?;
        let address = listener.local_addr();
        (Listener::Quic(listener), address, Some(certificate))
    } else {
        let listener = TcpListener::bind(config.address)?;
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
        server
            .advance()
            .map_err(|error| format!("La campagne s’est arrêtée avant confirmation. {error}"))?;
        let tick = server.tick;
        if let Some(signal) = &config.stop
            && tick % 15 == 0
            && signal.try_exists()?
        {
            break;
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
    if server.staged.is_some() {
        server.campaign.wait()?;
        server.confirm_checkpoint()?;
    }
    server.campaign.stage(server.worlds.checkpoint())?;
    server.campaign.finish()?;
    if let Some(lease) = lease {
        lease.saved()?;
    }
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
                quest_revision: None,
                reliable_input_sequence: 0,
                published_revisions: None,
                follows_passages: false,
                campaign_journal: false,
                journal_revision: None,
                redirected: false,
            }),
            Ok(None) => (),
            Err(error) => warn!(%error, "Coop accept"),
        }
    }
    server.peers.retain_mut(|peer| {
        if receive_peer(
            peer,
            &server.keys,
            server.live_invitations.as_ref(),
            &mut server.worlds,
            &mut server.presence_revision,
        ) {
            return true;
        }
        if let Some(seat) = peer.seat {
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
                let admission = if player_count.unwrap_or(2) == keys.len() {
                    match live_invitations {
                        Some(invitations) => invitations.admission(seat, &key, now),
                        None => keys
                            .get(seat)
                            .filter(|expected| **expected == key)
                            .map(|_| 0),
                    }
                } else {
                    None
                };
                let route = admission.map(|_| &worlds.areas[&worlds.residence[seat]]);
                if let Some(host) = route
                    && follow_passages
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
                if !route.is_some_and(|host| {
                    offered == host.identity.on_wire(keys.len())
                        && !host.zone.state().seats[seat].online
                }) {
                    let _ = peer.link.queue(&Response::Refused {
                        reason: "Partie, version ou place indisponible".into(),
                    });
                    return false;
                }
                if !peer.link.complete_admission() {
                    return false;
                }
                let mut state = worlds.area_mut(seat).zone.state_mut();
                let resident = &mut state.seats[seat];
                resident.input = Input {
                    sequence: resident.input.sequence,
                    heading: resident.input.heading,
                    ..default()
                };
                resident.online = true;
                resident.seen = now;
                peer.reliable_input_sequence = resident.input.sequence;
                peer.seat = Some(seat);
                peer.invitation_admission = admission.expect("authenticated seat");
                peer.follows_passages = follow_passages;
                peer.campaign_journal = follow_passages && campaign_journal;
                *presence_revision += 1;
                peer.admission_revision = *presence_revision;
            }
            Request::Input(input) if peer.seat.is_some() => {
                let index = peer.seat.expect("admitted peer");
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
            Request::Cross { sequence, door } if peer.follows_passages && peer.seat.is_some() => {
                let index = peer.seat.expect("admitted peer");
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
            _ => return false,
        }
        peer.seen = now;
    }
    if let Some(index) = requested_page
        && peer
            .link
            .queue(&Response::Journal(worlds.journal_page(index)))
            .is_err()
    {
        return false;
    }
    if let Some(MotionDatagram::Input(input)) = peer.link.receive_motion()
        && let Some(seat) = peer.seat
    {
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

fn send_snapshot(
    host: &mut HostedZone,
    residence: &[AreaId],
    peers: &mut Vec<Peer>,
    revision: &mut u64,
    area: AreaId,
    inventory: &[u64; MAX_COOPERATIVE_PLAYERS],
    journal: JournalStamp,
) {
    let mut zone = host.zone.state_mut();
    let tick = zone.tick();
    let presence_revision = *revision;
    let mut slots = [Player::default(); MAX_COOPERATIVE_PLAYERS];
    for (index, (seat, slot)) in zone.seats.iter().zip(&mut slots).enumerate() {
        if seat.body.is_none() {
            continue;
        }
        let actor = &zone.session.state().actors[&seat.actor];
        *slot = Player {
            online: seat.online,
            position: [actor.position.x, actor.position.y, actor.position.z],
            heading: seat.input.heading,
            applied: seat.input.sequence,
            motion_started_us: seat.input.motion_started_us,
            inventory: inventory[index],
            action: host.published.action[index],
        };
    }
    let players = &slots[..zone.seats.len()];
    let motion = MotionDatagram::State(
        MotionState::new(
            tick,
            presence_revision,
            players.iter().copied().map(Player::motion),
        )
        .expect("admitted party size"),
    );
    let revisions = (presence_revision, host.durable_revision);
    peers.retain_mut(|peer| {
        let Some(seat) = peer.seat else { return true };
        if residence[seat] != area {
            return true;
        }
        let split = peer.link.supports_motion_datagrams();
        let journal_changed =
            peer.campaign_journal && peer.journal_revision != Some(journal.revision);
        let send_snapshot =
            !split || peer.published_revisions != Some(revisions) || journal_changed;
        let result = if send_snapshot {
            let combat = (peer.combat_revision != Some(host.combat_revision))
                .then(|| host.published.combat.clone());
            let quests = (peer.quest_revision != Some(host.quest_revision))
                .then(|| host.published.quests.clone());
            peer.link.queue(&Response::Snapshot(Snapshot {
                tick,
                presence_revision: split.then_some(presence_revision),
                players: players.to_vec(),
                taken: host.published.taken.clone(),
                combat,
                quests,
                journal: journal_changed.then_some(journal),
            }))
        } else {
            Ok(())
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
        peer.quest_revision = Some(host.quest_revision);
        peer.published_revisions = Some(revisions);
        if journal_changed {
            peer.journal_revision = Some(journal.revision);
        }
        true
    });
}

#[cfg(test)]
mod tests;
