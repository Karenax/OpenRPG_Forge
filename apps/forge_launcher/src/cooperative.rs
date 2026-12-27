mod invitation;
mod metrics;

use crate::play::{self, GameProcess};
use forge_core::document_store::{DocumentStore, StoreError};
use forge_delivery::{
    cooperative_status::{
        CampaignRecovery, CampaignRestore, TELEMETRY_ENV,
        authority::{
            AUTHORITY_TOKEN_ENV, AuthorityRecord, AuthorityState, FOUR_PLAYERS,
            HOST_UNTIL_STOP_ENV, SESSION_INVITATIONS_ENV, STOP_FILE, TWO_PLAYERS, campaign_series,
            named_campaign, party_campaign, read_authority, valid_player_count,
        },
        invitations::{
            DISCONNECT_GUEST_ENV, InvitationCommand, InvitationReply, LIVE_INVITATIONS_ENV,
            MAX_LIFETIME_SECONDS,
        },
        polling::StatusReader,
        recovery,
    },
    installed_modules::{ModuleSelection, start_local_cooperative_for_profile},
    manifest,
    standalone::{self, ProjectId},
};
use forge_launcher_frontend::{CooperativeInternet, CooperativeServerStatus, LauncherResponse};
use metrics::{AttachedObservation, Observation, ResourceProbe};
use serde::Serialize;
use std::{
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Cooperative {
    authority: Option<Authority>,
    attachment_scope: Option<(ProjectId, String, ModuleSelection, PathBuf)>,
    notice: String,
}

struct Authority {
    child: Option<Child>,
    pid: u32,
    selection: ModuleSelection,
    endpoint: HostEndpoint,
    keys: Vec<String>,
    stop: PathBuf,
    stopping: bool,
    campaign: PathBuf,
    scope: PathBuf,
    observation: Option<Observation>,
    record: Option<AuthorityRecord>,
    attached_observation: Option<AttachedObservation>,
    resources: ResourceProbe,
    code_digest: Option<[u8; 32]>,
}

struct HostEndpoint {
    address: SocketAddr,
    certificate: Option<String>,
    internet: Option<SocketAddr>,
}

impl HostEndpoint {
    fn invitation(&self, key: &str, seat: usize, player_count: usize) -> String {
        if !matches!(player_count, TWO_PLAYERS | FOUR_PLAYERS) {
            return invitation::plain(self, key, seat, player_count).unwrap_or_default();
        }
        if let (Some(address), Some(certificate)) = (self.internet, &self.certificate) {
            return if player_count == FOUR_PLAYERS {
                format!("fi2~{address}~{key}~{certificate}~{seat}")
            } else {
                format!("fi1~{address}~{key}~{certificate}")
            };
        }
        match (&self.certificate, player_count) {
            (Some(certificate), FOUR_PLAYERS) => {
                format!("fq2~{}~{key}~{certificate}~{seat}", self.address)
            }
            (None, FOUR_PLAYERS) => format!("fc2~{}~{key}~{seat}", self.address),
            (Some(certificate), _) => format!("fq1~{}~{key}~{certificate}", self.address),
            (None, _) => format!("{}~{key}", self.address),
        }
    }
}

const INTERNET_SESSION_FILE: &str = "cooperative-internet";

fn internet_settings(
    local_ip: Ipv4Addr,
    internet: &CooperativeInternet,
) -> Result<(SocketAddr, SocketAddr), String> {
    let public_ip = internet
        .public_address
        .trim()
        .parse::<Ipv4Addr>()
        .ok()
        .filter(|ip| public_ipv4(*ip))
        .ok_or("Indiquez l’adresse IPv4 publique du routeur.")?;
    if internet.port == 0 {
        return Err("Choisissez un port UDP entre 1 et 65535.".into());
    }
    Ok((
        SocketAddr::from((local_ip, internet.port)),
        SocketAddr::from((public_ip, internet.port)),
    ))
}

fn public_ipv4(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    let reserved = (first == 100 && (64..=127).contains(&second))
        || (first == 198 && matches!(second, 18 | 19));
    (1..224).contains(&first)
        && !reserved
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
}

fn read_internet_endpoint(
    stop: &Path,
    record: &AuthorityRecord,
) -> Result<Option<SocketAddr>, String> {
    let path = stop.with_file_name(INTERNET_SESSION_FILE);
    if !path.try_exists().map_err(|error| error.to_string())? {
        return Ok(None);
    }
    manifest::safe_chain(&path)?;
    let mut value = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(32).read_to_string(&mut value))
        .map_err(|error| error.to_string())?;
    let address: SocketAddr = value
        .parse()
        .map_err(|_| "L’adresse d’invitation de cette partie est illisible.")?;
    if !matches!(address.ip(), IpAddr::V4(ip) if public_ipv4(ip))
        || !matches!(record.game.ip(), IpAddr::V4(ip) if ip.is_private())
        || address.port() != record.game.port()
        || record.certificate.is_none()
    {
        return Err("L’adresse d’invitation ne correspond plus au serveur.".into());
    }
    Ok(Some(address))
}

#[derive(Serialize)]
struct ServerConfig {
    address: String,
    keys: Vec<String>,
    // Kept for compatibility with runtimes that predate HOST_UNTIL_STOP_ENV.
    seconds: u32,
    campaign: PathBuf,
    stop: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    quic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery: Option<CampaignRecovery>,
}

#[derive(Serialize)]
pub(super) struct ClientConfig {
    address: SocketAddr,
    seat: usize,
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    quic_certificate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quic_certificate_pin: Option<[u8; 16]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    player_count: Option<usize>,
}

impl Cooperative {
    fn observe(&mut self) -> Result<(), String> {
        let outcome = match self.authority.as_mut() {
            Some(host) => host.outcome()?,
            None => None,
        };
        if let Some(saved) = outcome {
            if let Some(host) = self.authority.take()
                && host.code_digest.is_some()
            {
                invitation::clear_code_digest(&host.stop);
            }
            self.notice = if saved {
                "Partie fermée. Campagne enregistrée.".into()
            } else {
                "La partie s’est arrêtée avec une erreur. Vérifiez le journal du jeu avant de reprendre.".into()
            };
        }
        Ok(())
    }

    pub(super) fn reattach(&mut self, id: ProjectId, profile: Option<&str>) -> Result<(), String> {
        self.observe()?;
        let Some(profile) = profile.filter(|_| self.authority.is_none()) else {
            return Ok(());
        };
        if !self
            .attachment_scope
            .as_ref()
            .is_some_and(|(game, user, _, _)| *game == id && user == profile)
        {
            let root = play::distribution_root()?;
            let game = standalone::game_view_for_profile(&root, Some(id), Some(profile))?;
            let campaign = campaign_directory(Path::new(profile), id, game.entry)?;
            self.attachment_scope = Some((id, profile.to_owned(), game.entry, campaign));
        }
        let (_, _, selection, scope) = self.attachment_scope.as_ref().expect("installed scope");
        let AuthorityState::Held(record) = read_authority(scope)? else {
            return Ok(());
        };
        let record = record
            .filter(|record| !record.saved)
            .ok_or("La partie est en cours d’ouverture ou de fermeture.")?;
        let campaign = active_campaign(scope, record.player_count)?;
        let observation = AttachedObservation::attach(&record)?;
        let stop = record.stop_path(Path::new(profile))?;
        let stopping = stop.try_exists().map_err(|error| error.to_string())?;
        let internet = read_internet_endpoint(&stop, &record)?;
        let code_digest = invitation::read_code_digest(&stop)?;
        self.authority = Some(Authority {
            child: None,
            pid: record.pid,
            selection: *selection,
            endpoint: HostEndpoint {
                address: record.game,
                certificate: record.certificate.clone(),
                internet,
            },
            keys: match record.session_invitations() {
                Some(keys) => keys.to_vec(),
                None => existing_campaign_keys(&campaign, record.player_count)?,
            },
            stop,
            stopping,
            campaign,
            scope: scope.clone(),
            observation: None,
            record: Some(record),
            attached_observation: Some(observation),
            resources: ResourceProbe::default(),
            code_digest,
        });
        self.notice = if stopping {
            "Fermeture de la partie et enregistrement de la campagne…".into()
        } else {
            "Administration de la partie reprise.".into()
        };
        Ok(())
    }

    pub(super) fn observe_status(
        &mut self,
        requested_players: usize,
    ) -> Result<LauncherResponse, String> {
        self.observe()?;
        let server = self.authority.as_mut().map(|host| {
            let pid = host.pid;
            let sample = host
                .attached_observation
                .as_mut()
                .and_then(AttachedObservation::latest)
                .or_else(|| {
                    host.observation
                        .as_mut()
                        .and_then(|observation| observation.latest(pid))
                });
            CooperativeServerStatus {
                simulation_sampled_at_ms: sample.as_ref().map(|sample| sample.sampled_at_ms),
                timing_diagnostics: (std::env::var_os("FORGE_COOPERATIVE_TIMING_DIAGNOSTICS")
                    .as_deref()
                    == Some(std::ffi::OsStr::new("1")))
                .then_some(true),
                simulation: sample.map(|sample| sample.simulation),
                resources: host.resources.read(pid, &host.campaign),
            }
        });
        let player_count = self
            .authority
            .as_ref()
            .map_or(requested_players, |host| host.keys.len());
        let recovery = match (self.authority.as_ref(), self.attachment_scope.as_ref()) {
            (None, Some((_, _, _, scope))) => {
                inspect_campaign_recovery(&active_campaign(scope, player_count)?)?
            }
            _ => None,
        };
        let (invitations, can_replace_invitation) = self
            .authority
            .as_ref()
            .filter(|host| !host.stopping)
            .map_or_else(|| (Vec::new(), false), Authority::display_invitations);
        let custom_code = self
            .authority
            .as_ref()
            .is_some_and(|host| host.code_digest.is_some());
        Ok(LauncherResponse::CooperativeStatus {
            hosted: self.authority.is_some(),
            stopping: self.authority.as_ref().is_some_and(|host| host.stopping),
            player_count,
            invitation: invitations.first().filter(|key| !key.is_empty()).cloned(),
            guest_invitations: if player_count > TWO_PLAYERS {
                invitations
            } else {
                Vec::new()
            },
            custom_code,
            can_replace_invitation,
            can_disconnect_guest: can_replace_invitation
                && self
                    .authority
                    .as_ref()
                    .is_some_and(Authority::can_disconnect_guest),
            message: self.notice.clone(),
            server,
            recovery,
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Host settings are shared with legacy launch commands"
    )]
    #[allow(
        clippy::too_many_lines,
        reason = "Host startup stays one transactional sequence from validation to authority attachment"
    )]
    pub(super) fn start_host(
        &mut self,
        id: ProjectId,
        profile: Option<&str>,
        lan_address: Option<&str>,
        internet: Option<&CooperativeInternet>,
        player_count: usize,
        recovery: Option<CampaignRecovery>,
        restore: CampaignRestore,
        code: Option<&str>,
        new_campaign: bool,
    ) -> Result<LauncherResponse, String> {
        if !valid_player_count(player_count) || (new_campaign && recovery.is_some()) {
            return Err(
                "Choisissez de deux à huit places et une seule action sur la campagne.".into(),
            );
        }
        // The runtime receives the chosen copy first and verifies both exact hashes.
        let recovery = recovery.map(|pins| pins.selecting(restore));
        self.reattach(id, profile)?;
        if self.authority.is_some() {
            if new_campaign {
                return Err(
                    "Fermez la partie hébergée avant de commencer une nouvelle campagne.".into(),
                );
            }
            if recovery.is_some() {
                return Err("Fermez la partie hébergée avant de reprendre une sauvegarde.".into());
            }
            return self.observe_status(player_count);
        }
        let (bind, advertised) = match (lan_address, internet) {
            (Some(address), Some(internet)) => {
                let (bind, public) = internet_settings(parse_lan_address(address)?, internet)?;
                (bind, Some(public))
            }
            (Some(address), None) => (SocketAddr::from((parse_lan_address(address)?, 0)), None),
            (None, Some(_)) => return Err("Indiquez l’adresse IPv4 locale de ce PC.".into()),
            (None, None) => (SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), None),
        };
        let root = play::distribution_root()?;
        let game = standalone::game_view_for_profile(&root, Some(id), profile)?;
        let maximum = usize::from(game.max_cooperative_places.unwrap_or(4));
        if !game.local_cooperative || player_count > maximum {
            return Err(format!(
                "Ce jeu autorise au maximum {maximum} places en multijoueur."
            ));
        }
        let selection = game.entry;
        let observation = Observation::new();
        let destination = observation
            .as_ref()
            .and_then(|(_, destination)| serde_json::to_string(destination).ok());
        let mut token = [0; 16];
        getrandom::fill(&mut token).map_err(|error| error.to_string())?;
        let token_argument = serde_json::to_string(&token).map_err(|error| error.to_string())?;
        let (mut child, session, keys, campaign, scope, _start_lock) =
            start_local_cooperative_for_profile(
                &root,
                selection,
                id,
                profile,
                |mut command, user| {
                    let scope = campaign_directory(user, id, selection)?;
                    let start = manifest::confined(&scope, "launcher-start")?;
                    fs::create_dir_all(&start).map_err(|error| error.to_string())?;
                    let start_lock =
                        DocumentStore::open(&start).map_err(|error| error.to_string())?;
                    if matches!(read_authority(&scope)?, AuthorityState::Held(_)) {
                        return Err("Une partie est déjà ouverte.".into());
                    }
                    let campaign = select_campaign(&scope, player_count, new_campaign)?;
                    let keys = campaign_keys(&campaign, player_count)?;
                    let session = working_directory(&command)?;
                    if let Some(address) = advertised {
                        OpenOptions::new()
                            .create_new(true)
                            .write(true)
                            .open(session.join(INTERNET_SESSION_FILE))
                            .and_then(|mut file| file.write_all(address.to_string().as_bytes()))
                            .map_err(|error| error.to_string())?;
                    }
                    let session_invitations = serde_json::to_string(&random_keys(player_count)?)
                        .map_err(|error| error.to_string())?;
                    let launch_config = configure(
                        &mut command,
                        "server",
                        &ServerConfig {
                            address: bind.to_string(),
                            keys: keys.clone(),
                            seconds: 3600,
                            campaign: campaign.join("state"),
                            stop: session.join(STOP_FILE),
                            quic: lan_address.map(|_| true),
                            recovery,
                        },
                    )?;
                    if let Some(destination) = &destination {
                        command.env(TELEMETRY_ENV, destination);
                    }
                    command.env(AUTHORITY_TOKEN_ENV, &token_argument);
                    command.env(HOST_UNTIL_STOP_ENV, "1");
                    command.env(LIVE_INVITATIONS_ENV, MAX_LIFETIME_SECONDS.to_string());
                    command.env(DISCONNECT_GUEST_ENV, "1");
                    command.env(SESSION_INVITATIONS_ENV, session_invitations);
                    let child = spawn_with_launch_config(command, &launch_config)?;
                    Ok((child, session, keys, campaign, scope, start_lock))
                },
            )?;
        let mut endpoint = match read_endpoint(&mut child, &session.join("game.log"), bind) {
            Ok(endpoint) => endpoint,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        endpoint.internet = advertised;
        let code_digest = if let Some(code) = code {
            match invitation::prepare(&session, &endpoint, code) {
                Ok(digest) => Some(digest),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error);
                }
            }
        } else {
            None
        };
        let pid = child.id();
        let record = match read_authority(&scope) {
            Ok(AuthorityState::Held(Some(record)))
                if record.pid == pid
                    && record.token == token
                    && record.player_count == player_count =>
            {
                Some(record)
            }
            Ok(AuthorityState::Idle(_))
                if player_count == TWO_PLAYERS
                    && child.try_wait().is_ok_and(|exit| exit.is_none()) =>
            {
                None
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Le registre de la partie ouverte est indisponible. Vérifiez la version du jeu installé.".into());
            }
        };
        let attached_observation = record
            .as_ref()
            .and_then(|record| AttachedObservation::attach(record).ok());
        let keys = match record
            .as_ref()
            .and_then(AuthorityRecord::session_invitations)
        {
            Some(keys) => keys.to_vec(),
            None => keys,
        };
        self.authority = Some(Authority {
            child: Some(child),
            pid,
            selection,
            endpoint,
            keys,
            stop: session.join(STOP_FILE),
            stopping: false,
            campaign,
            scope,
            observation: observation.map(|(observation, _)| observation),
            record,
            attached_observation,
            resources: ResourceProbe::default(),
            code_digest,
        });
        let opened = if advertised.is_some() {
            "Serveur ouvert. Le code utilise l’adresse Internet indiquée."
        } else if lan_address.is_some() {
            "Partie ouverte sur le réseau local."
        } else {
            "Partie ouverte sur ce PC."
        };
        self.notice = if new_campaign {
            format!("Nouvelle campagne ouverte. La précédente est conservée. {opened}")
        } else if recovery.is_some() && restore == CampaignRestore::Interrupted {
            format!(
                "Copie interrompue restaurée. Elle peut contenir des modifications non confirmées ; vérifiez la partie. {opened}"
            )
        } else if recovery.is_some() {
            format!("Sauvegarde reprise. {opened}")
        } else {
            opened.into()
        };
        self.observe_status(player_count)
    }

    pub(super) fn play_host(
        &mut self,
        game: &Mutex<GameProcess>,
        id: ProjectId,
        profile: Option<&str>,
    ) -> Result<LauncherResponse, String> {
        self.observe()?;
        let host = self
            .authority
            .as_ref()
            .filter(|host| !host.stopping)
            .ok_or("Ouvrez d’abord une partie.")?;
        let key = if host.live_invitation_control() {
            host.invitation_command(&InvitationCommand::Read)?[0]
                .key
                .clone()
        } else {
            host.keys[0].clone()
        };
        Ok(play::launch_cooperative(
            game,
            host.selection,
            id,
            profile,
            &ClientConfig {
                address: host.endpoint.address,
                seat: 0,
                key,
                quic_certificate: host.endpoint.certificate.clone(),
                quic_certificate_pin: None,
                player_count: (host.keys.len() > TWO_PLAYERS).then_some(host.keys.len()),
            },
        ))
    }

    pub(super) fn change_guest_invitation(
        &mut self,
        seat: usize,
        disconnect: bool,
    ) -> Result<LauncherResponse, String> {
        self.observe()?;
        let host = self
            .authority
            .as_ref()
            .filter(|host| !host.stopping)
            .ok_or("Ouvrez d’abord une partie.")?;
        if seat == 0 || seat >= host.keys.len() {
            return Err("Choisissez une place invitée valide.".into());
        }
        if disconnect && !host.can_disconnect_guest() {
            return Err("Cette partie ne permet pas de déconnecter un invité.".into());
        }
        let current = host.invitation_command(&InvitationCommand::Read)?;
        let expected = current[seat].key.clone();
        let key = random_keys(1)?.pop().expect("one invitation");
        let command = if disconnect {
            InvitationCommand::Disconnect {
                seat,
                expected,
                key,
            }
        } else {
            InvitationCommand::Replace {
                seat,
                expected,
                key,
            }
        };
        host.invitation_command(&command)?;
        let player_count = host.keys.len();
        self.notice = if host.code_digest.is_some() && disconnect {
            "Déconnexion demandée. Nouvelle adresse disponible.".into()
        } else if host.code_digest.is_some() {
            "Nouvelle adresse disponible pour l’invité.".into()
        } else if disconnect {
            "Déconnexion demandée. Nouveau code disponible.".into()
        } else {
            "Nouveau code disponible pour l’invité.".into()
        };
        self.observe_status(player_count)
    }

    pub(super) fn stop(&mut self) -> Result<LauncherResponse, String> {
        self.observe()?;
        let player_count = self
            .authority
            .as_ref()
            .map_or(TWO_PLAYERS, |host| host.keys.len());
        if let Some(host) = &mut self.authority
            && !host.stopping
        {
            signal_stop(&host.stop)?;
            host.stopping = true;
            self.notice = "Fermeture de la partie et enregistrement de la campagne…".into();
        }
        self.observe_status(player_count)
    }

    pub(super) fn require_stopped(&mut self) -> Result<(), String> {
        self.observe()?;
        if self.authority.is_some() {
            return Err("Fermez la partie hébergée avant de modifier le jeu.".into());
        }
        Ok(())
    }
}

impl Authority {
    fn guest_address(&self, key: &str, seat: usize) -> String {
        if let Some(digest) = &self.code_digest {
            invitation::encode(&self.endpoint, key, seat, self.keys.len(), digest)
                .unwrap_or_default()
        } else {
            self.endpoint.invitation(key, seat, self.keys.len())
        }
    }

    fn can_disconnect_guest(&self) -> bool {
        self.record
            .as_ref()
            .is_some_and(AuthorityRecord::can_disconnect_guest)
    }

    fn live_invitation_control(&self) -> bool {
        self.record
            .as_ref()
            .is_some_and(AuthorityRecord::live_invitations)
    }

    fn invitation_command(&self, command: &InvitationCommand) -> InvitationReply {
        let record = self
            .record
            .as_ref()
            .filter(|record| record.live_invitations())
            .ok_or("Cette partie ne permet pas de remplacer le code.")?;
        let mut reader = StatusReader::connect(record.status, record.token)
            .map_err(|_| "Le contrôle des invitations est indisponible.")?;
        let mut challenge = [0; 16];
        getrandom::fill(&mut challenge).map_err(|error| error.to_string())?;
        let invitations = reader.invitation(challenge, command)?;
        if invitations.len() != self.keys.len()
            || invitations.iter().any(|entry| !valid_key(&entry.key))
        {
            return Err("Réponse d’invitation illisible.".into());
        }
        Ok(invitations)
    }

    fn display_invitations(&self) -> (Vec<String>, bool) {
        if self.live_invitation_control() {
            return self
                .invitation_command(&InvitationCommand::Read)
                .map_or_else(
                    |_| (Vec::new(), false),
                    |entries| {
                        (
                            entries
                                .into_iter()
                                .enumerate()
                                .skip(1)
                                .map(|(seat, entry)| {
                                    if entry.expired {
                                        String::new()
                                    } else {
                                        self.guest_address(&entry.key, seat)
                                    }
                                })
                                .collect(),
                            true,
                        )
                    },
                );
        }
        (
            self.keys
                .iter()
                .enumerate()
                .skip(1)
                .map(|(seat, key)| self.guest_address(key, seat))
                .collect(),
            false,
        )
    }

    fn outcome(&mut self) -> Result<Option<bool>, String> {
        if let Some(child) = &mut self.child {
            return child
                .try_wait()
                .map(|exit| exit.map(|status| status.success()))
                .map_err(|error| error.to_string());
        }
        let Some(expected) = &self.record else {
            return Ok(Some(false));
        };
        let matches =
            |record: &AuthorityRecord| record.pid == expected.pid && record.token == expected.token;
        match read_authority(&self.scope)? {
            AuthorityState::Held(Some(record)) if matches(&record) => {
                self.stopping |=
                    record.saved || self.stop.try_exists().map_err(|error| error.to_string())?;
                Ok(None)
            }
            AuthorityState::Idle(record) => Ok(Some(
                record.is_some_and(|record| matches(&record) && record.saved),
            )),
            AuthorityState::Held(_) => Ok(Some(false)),
        }
    }
}

fn inspect_campaign_recovery(campaign: &Path) -> Result<Option<CampaignRecovery>, String> {
    let state = manifest::confined(campaign, "state")?;
    let pending = manifest::confined(&state, "authoring.pending")?;
    if !pending.try_exists().map_err(|error| error.to_string())? {
        return Ok(None);
    }
    let store = match DocumentStore::open(&state) {
        Ok(store) => store,
        Err(StoreError::Busy) => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let committed = store.load().map_err(|error| error.to_string())?;
    let interrupted = store.pending().map_err(|error| error.to_string())?;
    Ok(committed
        .zip(interrupted)
        .map(|(committed, interrupted)| CampaignRecovery {
            committed: committed.hash,
            interrupted: interrupted.hash,
            restore: CampaignRestore::Committed,
        }))
}

fn campaign_directory(
    user: &Path,
    id: ProjectId,
    selection: ModuleSelection,
) -> Result<PathBuf, String> {
    manifest::confined(
        user,
        &format!(
            "games/{id}/cooperative/{}/{}",
            selection.module_id, selection.area_id
        ),
    )
}

pub(super) fn join(
    game: &Mutex<GameProcess>,
    id: ProjectId,
    profile: Option<&str>,
    invitation: &str,
    code: Option<&str>,
) -> Result<LauncherResponse, String> {
    let config = if let Some(ticket) = invitation.trim().strip_prefix("forge~") {
        invitation::decode(ticket, "")?
    } else if invitation.contains('#') {
        invitation::decode(invitation, code.unwrap_or_default())?
    } else {
        parse_invitation(invitation)?
    };
    let root = play::distribution_root()?;
    let installed = standalone::game_view_for_profile(&root, Some(id), profile)?;
    Ok(play::launch_cooperative(
        game,
        installed.entry,
        id,
        profile,
        &config,
    ))
}

fn parse_invitation(invitation: &str) -> Result<ClientConfig, String> {
    let mut parts = invitation.trim().split('~');
    let first = parts.next().unwrap_or_default();
    let invalid =
        || "Code d’invitation invalide. Demandez le code complet de la partie en cours.".to_owned();
    let four_players = matches!(first, "fq2" | "fc2" | "fi2");
    let internet = matches!(first, "fi1" | "fi2");
    let network = internet || matches!(first, "fq1" | "fq2");
    let address = if network || four_players {
        parts.next().ok_or_else(invalid)?
    } else {
        first
    };
    let address: SocketAddr = address.parse().map_err(|_| invalid())?;
    let key = parts
        .next()
        .filter(|key| valid_key(key))
        .ok_or_else(invalid)?;
    let certificate = if network {
        if !matches!(address.ip(), IpAddr::V4(ip) if
            if internet { public_ipv4(ip) } else { ip.is_private() })
        {
            return Err(invalid());
        }
        Some(
            parts
                .next()
                .filter(|value| valid_certificate(value))
                .ok_or_else(invalid)?
                .to_owned(),
        )
    } else {
        if !address.ip().is_loopback() {
            return Err(invalid());
        }
        None
    };
    let seat = if four_players {
        parts
            .next()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|seat| (1..FOUR_PLAYERS).contains(seat))
            .ok_or_else(invalid)?
    } else {
        1
    };
    if address.port() == 0 || parts.next().is_some() {
        return Err(invalid());
    }
    Ok(ClientConfig {
        address,
        seat,
        key: key.to_owned(),
        quic_certificate: certificate,
        quic_certificate_pin: None,
        player_count: four_players.then_some(FOUR_PLAYERS),
    })
}

fn parse_lan_address(address: &str) -> Result<Ipv4Addr, String> {
    address
        .trim()
        .parse::<Ipv4Addr>()
        .ok()
        .filter(Ipv4Addr::is_private)
        .ok_or_else(|| {
            "Indiquez l’adresse IPv4 privée de ce PC sur le réseau local, par exemple 192.168.1.20."
                .into()
        })
}

fn valid_certificate(value: &str) -> bool {
    (2..=4096).contains(&value.len())
        && value.len().is_multiple_of(2)
        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn active_campaign(scope: &Path, count: usize) -> Result<PathBuf, String> {
    select_campaign(scope, count, false)
}

fn select_campaign(scope: &Path, count: usize, create: bool) -> Result<PathBuf, String> {
    let series = campaign_series(scope, count)?;
    if create {
        fs::create_dir_all(&series).map_err(|error| error.to_string())?;
    } else if !series.try_exists().map_err(|error| error.to_string())? {
        return party_campaign(scope, count);
    }
    let store = DocumentStore::open(&series).map_err(|error| error.to_string())?;
    let previous = store.load().map_err(|error| error.to_string())?;
    if create {
        let name = forge_delivery::attempt()?.replace('-', "");
        let name = forge_core::bytes_sha256(name.as_bytes()).to_string();
        let name = &name[..32];
        let campaign = named_campaign(&series, name)?;
        fs::create_dir(&campaign).map_err(|error| error.to_string())?;
        store
            .save(previous.map(|value| value.hash), name.as_bytes())
            .map_err(|error| error.to_string())?;
        return Ok(campaign);
    }
    match previous {
        Some(value) => named_campaign(
            &series,
            std::str::from_utf8(&value.bytes).map_err(|error| error.to_string())?,
        ),
        None => party_campaign(scope, count),
    }
}

fn campaign_keys(campaign: &Path, player_count: usize) -> Result<Vec<String>, String> {
    let settings = campaign.join("admission");
    manifest::safe_chain(&settings)?;
    fs::create_dir_all(&settings).map_err(|error| error.to_string())?;
    let store = DocumentStore::open(&settings).map_err(|error| error.to_string())?;
    if let Some(settings) = store.load().map_err(|error| error.to_string())? {
        return decode_campaign_keys(&settings.bytes, player_count);
    }
    let keys = random_keys(player_count)?;
    let bytes = serde_json::to_vec(&keys).map_err(|error| error.to_string())?;
    store
        .save(None, &bytes)
        .map_err(|error| error.to_string())?;
    Ok(keys)
}

fn random_keys(player_count: usize) -> Result<Vec<String>, String> {
    let mut random = vec![0_u8; 16 * player_count];
    getrandom::fill(&mut random).map_err(|error| error.to_string())?;
    let mut keys = vec![String::new(); player_count];
    for (key, bytes) in keys.iter_mut().zip(random.as_chunks::<16>().0) {
        for byte in bytes {
            write!(key, "{byte:02x}").map_err(|error| error.to_string())?;
        }
    }
    Ok(keys)
}

fn existing_campaign_keys(campaign: &Path, player_count: usize) -> Result<Vec<String>, String> {
    let settings = manifest::confined(campaign, "admission")?;
    let store = DocumentStore::open(&settings).map_err(|error| error.to_string())?;
    let stored = store
        .load()
        .map_err(|error| error.to_string())?
        .ok_or("Les accès de la partie en cours sont indisponibles.")?;
    decode_campaign_keys(&stored.bytes, player_count)
}

fn decode_campaign_keys(bytes: &[u8], player_count: usize) -> Result<Vec<String>, String> {
    let keys: Vec<String> = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if keys.len() != player_count
        || !keys
            .iter()
            .enumerate()
            .all(|(seat, key)| valid_key(key) && !keys[..seat].contains(key))
    {
        return Err("Les accès de la campagne sont illisibles.".into());
    }
    Ok(keys)
}

fn working_directory(command: &Command) -> Result<PathBuf, String> {
    command
        .get_current_dir()
        .map(Path::to_owned)
        .ok_or_else(|| "Dossier de session absent.".into())
}

fn configure(
    command: &mut Command,
    role: &str,
    config: &impl Serialize,
) -> Result<PathBuf, String> {
    let path = working_directory(command)?.join("cooperative-launch.json");
    let bytes = serde_json::to_vec(config).map_err(|error| error.to_string())?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|error| error.to_string())?;
    if let Err(error) = file.write_all(&bytes) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(error.to_string());
    }
    command
        .env_remove(TELEMETRY_ENV)
        .env_remove(AUTHORITY_TOKEN_ENV)
        .env_remove(HOST_UNTIL_STOP_ENV)
        .env_remove(SESSION_INVITATIONS_ENV)
        .env_remove(LIVE_INVITATIONS_ENV)
        .env_remove(DISCONNECT_GUEST_ENV)
        .env("FORGE_COOPERATIVE_ROLE", role)
        .env("FORGE_COOPERATIVE_CONFIG", &path);
    Ok(path)
}

fn spawn_with_launch_config(mut command: Command, path: &Path) -> Result<Child, String> {
    command.spawn().map_err(|error| {
        let _ = fs::remove_file(path);
        error.to_string()
    })
}

pub(super) fn start_client(mut command: Command, config: &ClientConfig) -> Result<Child, String> {
    let path = configure(&mut command, "client", config)?;
    spawn_with_launch_config(command, &path)
}

const BIND_FAILED: &str = "FORGE_COOP_SERVER_BIND_FAILED ";

/// Campaign refusals are a closed set of user-facing messages. The launcher
/// echoes only these exact messages; any other child diagnostic stays hidden.
fn campaign_refusal(log: &str) -> Option<&'static str> {
    let line = log
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("Error: "))?
        .trim();
    let line = line
        .strip_prefix('"')
        .and_then(|line| line.strip_suffix('"'))
        .unwrap_or(line);
    recovery::MESSAGES
        .into_iter()
        .find(|message| *message == line)
}

/// The runtime's child status is a closed set. OS error text, including the
/// text of a failed bind, is never parsed or forwarded to the player.
fn bind_failure_message(log: &str, expected: SocketAddr) -> Option<&'static str> {
    let status = log
        .lines()
        .find_map(|line| line.strip_prefix(BIND_FAILED))?
        .trim();
    let fixed_port = expected.port() != 0;
    Some(match status {
        "address-in-use" if fixed_port => {
            "Ce port est déjà utilisé sur ce PC. Choisissez un autre port, puis réessayez."
        }
        "address-in-use" => {
            "Le système n’a pas pu réserver de port pour la partie. Fermez les autres programmes réseau, puis réessayez."
        }
        "address-unavailable" => {
            "Cette adresse réseau n’est pas disponible sur ce PC. Vérifiez l’adresse IPv4 locale de ce PC, puis réessayez."
        }
        "network-unavailable" => {
            "Le réseau n’est pas disponible sur ce PC. Vérifiez la connexion, puis réessayez."
        }
        "permission-denied" if fixed_port => {
            "Le système refuse l’ouverture de ce port. Choisissez un autre port, puis réessayez."
        }
        "permission-denied" => {
            "Le système refuse l’ouverture du réseau. Vérifiez les règles de sécurité, puis réessayez."
        }
        _ => return None,
    })
}

fn read_endpoint(
    child: &mut Child,
    log: &Path,
    expected: SocketAddr,
) -> Result<HostEndpoint, String> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let mut text = String::new();
        fs::File::open(log)
            .and_then(|file| file.take(65536).read_to_string(&mut text))
            .map_err(|error| error.to_string())?;
        if let Some(address) = text.lines().find_map(|line| {
            line.strip_prefix("FORGE_COOP_SERVER_READY ")
                .and_then(|value| value.parse::<SocketAddr>().ok())
        }) {
            if address.ip() != expected.ip()
                || address.port() == 0
                || (expected.port() != 0 && address.port() != expected.port())
            {
                return Err("Le serveur n’a pas ouvert la partie sur l’adresse demandée.".into());
            }
            let certificate = if expected.ip().is_loopback() {
                None
            } else {
                let value = text.lines().find_map(|line| line.strip_prefix("FORGE_COOP_SERVER_CERT "))
                    .filter(|value| valid_certificate(value))
                    .ok_or("Le serveur n’a pas publié son certificat. Vérifiez la version du jeu installé.")?;
                Some(value.to_owned())
            };
            return Ok(HostEndpoint {
                address,
                certificate,
                internet: None,
            });
        }
        if let Some(message) = bind_failure_message(&text, expected) {
            return Err(message.into());
        }
        if child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            if let Some(message) = campaign_refusal(&text) {
                return Err(message.into());
            }
            let message = text
                .lines()
                .rev()
                .find(|line| line.starts_with("Error:"))
                .unwrap_or("Le serveur a quitté pendant son ouverture.");
            return Err(message.chars().take(500).collect());
        }
        if Instant::now() >= until {
            return Err("Le serveur a dépassé le délai d’ouverture.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn signal_stop(path: &Path) -> Result<(), String> {
    manifest::safe_chain(path)?;
    match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && path.is_file() => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_transient_launch_config_when_the_child_fails_to_start() {
        let session = std::env::temp_dir().join(format!(
            "forge-coop-launch-{}",
            forge_delivery::attempt().unwrap()
        ));
        fs::create_dir(&session).unwrap();
        let mut command = Command::new(session.join("missing-runtime.exe"));
        command.current_dir(&session);
        let path = configure(&mut command, "client", &serde_json::json!({})).unwrap();
        assert!(path.is_file());
        assert!(spawn_with_launch_config(command, &path).is_err());
        assert!(!path.exists());
        fs::remove_dir(session).unwrap();
    }

    #[test]
    fn campaign_recovery_refusals_are_echoed_but_other_diagnostics_are_not() {
        for message in recovery::MESSAGES {
            assert_eq!(
                campaign_refusal(&format!("Error: \"{message}\"\n")),
                Some(message)
            );
            assert_eq!(
                campaign_refusal(&format!("Error: {message}\n")),
                Some(message)
            );
        }
        assert_eq!(
            campaign_refusal("Error: Os { code: 5, kind: PermissionDenied }\n"),
            None
        );
        assert_eq!(
            campaign_refusal("Error: \"Campagne incompatible avec le module modifié.\"\n"),
            None
        );
        assert_eq!(campaign_refusal("rien à signaler\n"), None);
    }

    #[test]
    fn bind_failure_marker_is_allowlisted_and_never_echoed() {
        let ephemeral: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let fixed: SocketAddr = "192.168.1.20:46080".parse().unwrap();
        for status in [
            "address-in-use",
            "address-unavailable",
            "network-unavailable",
            "permission-denied",
        ] {
            let message = bind_failure_message(&format!("{BIND_FAILED}{status}\n"), fixed).unwrap();
            assert!(!message.contains(status));
            assert!(!message.contains("Error:"));
        }
        assert!(
            bind_failure_message(&format!("{BIND_FAILED}address-in-use\n"), ephemeral)
                .unwrap()
                .contains("réserver de port")
        );
        assert!(
            bind_failure_message(&format!("{BIND_FAILED}address-in-use\n"), fixed)
                .unwrap()
                .contains("autre port")
        );
        assert!(bind_failure_message(&format!("{BIND_FAILED}inconnu\n"), fixed).is_none());
        assert!(
            bind_failure_message("Error: Os { code: 10048, kind: AddrInUse }\n", fixed).is_none()
        );
    }

    #[test]
    fn new_campaign_keeps_legacy_and_previous_generations() {
        let scope = std::env::temp_dir().join(format!(
            "forge-campaign-{}",
            forge_delivery::attempt().unwrap()
        ));
        fs::create_dir(&scope).unwrap();
        for count in 2..=8 {
            let legacy = party_campaign(&scope, count).unwrap();
            let keys = campaign_keys(&legacy, count).unwrap();
            assert_eq!(active_campaign(&scope, count).unwrap(), legacy);
            let first = select_campaign(&scope, count, true).unwrap();
            let first_keys = campaign_keys(&first, count).unwrap();
            let second = select_campaign(&scope, count, true).unwrap();
            assert_eq!(active_campaign(&scope, count).unwrap(), second);
            assert_ne!(first, second);
            assert_eq!(existing_campaign_keys(&legacy, count).unwrap(), keys);
            assert_eq!(existing_campaign_keys(&first, count).unwrap(), first_keys);
            assert_eq!(
                forge_delivery::cooperative_status::authority::authority_scope(&second, count)
                    .unwrap(),
                scope
            );
        }
        fs::remove_dir_all(scope).unwrap();
    }
    const KEY: &str = "1234567890abcdef1234567890abcdef";

    #[test]
    fn invitations_admit_only_a_local_guest() {
        let invitation = format!("127.0.0.1:4321~{KEY}");
        let guest = parse_invitation(&invitation).unwrap();
        assert_eq!(guest.seat, 1);
        assert_eq!(guest.key, KEY);
        for address in ["0.0.0.0:4321", "127.0.0.1:0", "example.invalid:4321"] {
            assert!(parse_invitation(&format!("{address}~{KEY}")).is_err());
        }
        assert!(parse_invitation("127.0.0.1:4321~trop-court").is_err());
    }

    #[test]
    fn four_player_invitations_preserve_distinct_guest_seats() {
        for (address, certificate) in [
            ("127.0.0.1:4321", None),
            ("192.168.1.20:4321", Some("3042")),
        ] {
            let endpoint = HostEndpoint {
                address: address.parse().unwrap(),
                certificate: certificate.map(str::to_owned),
                internet: None,
            };
            for seat in 1..FOUR_PLAYERS {
                let guest =
                    parse_invitation(&endpoint.invitation(KEY, seat, FOUR_PLAYERS)).unwrap();
                assert_eq!(guest.address, endpoint.address);
                assert_eq!(guest.player_count, Some(FOUR_PLAYERS));
                assert_eq!(guest.seat, seat);
                assert_eq!(guest.quic_certificate, endpoint.certificate);
            }
            for invalid_seat in [0, FOUR_PLAYERS] {
                assert!(
                    parse_invitation(&endpoint.invitation(KEY, invalid_seat, FOUR_PLAYERS))
                        .is_err()
                );
            }
        }
        assert!(parse_invitation(&format!("fc2~192.168.1.20:4321~{KEY}~2")).is_err());
        assert!(parse_invitation(&format!("fq2~203.0.113.2:4321~{KEY}~3042~2")).is_err());
    }

    #[test]
    fn lan_invitation_carries_the_session_certificate_for_the_guest() {
        let endpoint = HostEndpoint {
            address: "192.168.1.20:4321".parse().unwrap(),
            certificate: Some("3042".into()),
            internet: None,
        };
        let guest = parse_invitation(&endpoint.invitation(KEY, 1, TWO_PLAYERS)).unwrap();
        assert_eq!(guest.address, endpoint.address);
        assert_eq!(guest.seat, 1);
        assert_eq!(guest.key, KEY);
        assert_eq!(guest.quic_certificate, endpoint.certificate);
        assert!(parse_invitation(&format!("{}~{KEY}", endpoint.address)).is_err());
        for address in [
            "0.0.0.0:4321",
            "192.168.1.20:0",
            "127.0.0.1:4321",
            "203.0.113.2:4321",
        ] {
            assert!(parse_invitation(&format!("fq1~{address}~{KEY}~3042")).is_err());
        }
        for certificate in ["", "3", "3z", "3042~extra"] {
            assert!(
                parse_invitation(&format!("fq1~{}~{KEY}~{certificate}", endpoint.address)).is_err()
            );
        }
        assert!(parse_lan_address("192.168.1.20").is_ok());
        assert!(parse_lan_address("0.0.0.0").is_err());
    }

    #[test]
    fn internet_invitation_routes_guests_to_the_public_address_and_fixed_port() {
        let internet = CooperativeInternet {
            public_address: "93.184.216.34".into(),
            port: 46080,
        };
        let (bind, address) =
            internet_settings("192.168.1.20".parse().unwrap(), &internet).unwrap();
        assert_eq!(bind.to_string(), "192.168.1.20:46080");
        assert_eq!(address.to_string(), "93.184.216.34:46080");
        let endpoint = HostEndpoint {
            address: bind,
            certificate: Some("3042".into()),
            internet: Some(address),
        };
        for (count, seat) in [(TWO_PLAYERS, 1), (FOUR_PLAYERS, 3)] {
            let invitation = endpoint.invitation(KEY, seat, count);
            let config = parse_invitation(&invitation).unwrap();
            assert_eq!(config.address, address);
            assert_eq!(config.seat, seat);
            assert_eq!(config.quic_certificate, endpoint.certificate);
        }
        for destination in ["192.168.1.20:46080", "100.64.1.50:46080", "93.184.216.34:0"] {
            assert!(parse_invitation(&format!("fi1~{destination}~{KEY}~3042")).is_err());
        }
        assert!(parse_invitation(&format!("fi1~{address}~{KEY}")).is_err());
    }

    #[test]
    fn reopened_launcher_reuses_the_public_address_of_the_running_server() {
        let mut suffix = [0; 8];
        getrandom::fill(&mut suffix).unwrap();
        let path = std::env::temp_dir().join(format!("forge-wan-{}", u64::from_le_bytes(suffix)));
        fs::create_dir(&path).unwrap();
        let stop = path.join(STOP_FILE);
        let record = AuthorityRecord::running(
            [1; 16],
            123,
            "module-123-456".into(),
            "127.0.0.1:40001".parse().unwrap(),
            "192.168.1.20:46080".parse().unwrap(),
            Some("3042".into()),
            TWO_PLAYERS,
        )
        .unwrap();
        assert_eq!(read_internet_endpoint(&stop, &record).unwrap(), None);
        let file = path.join(INTERNET_SESSION_FILE);
        fs::write(&file, "93.184.216.34:46080").unwrap();
        assert_eq!(
            read_internet_endpoint(&stop, &record).unwrap(),
            Some("93.184.216.34:46080".parse().unwrap())
        );
        fs::write(&file, "93.184.216.34:46081").unwrap();
        assert!(read_internet_endpoint(&stop, &record).is_err());
        fs::remove_file(file).unwrap();
        fs::remove_dir(path).unwrap();
    }

    fn running_host_fixture() -> (
        PathBuf,
        forge_delivery::cooperative_status::authority::AuthorityLease,
        Cooperative,
    ) {
        let root = std::env::temp_dir().join(format!(
            "forge-coop-admin-{}",
            forge_delivery::attempt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let record = AuthorityRecord::running(
            [7; 16],
            u32::MAX - 5,
            format!("module-{}-1234567890123456789", u32::MAX - 5),
            "127.0.0.1:40100".parse().unwrap(),
            "127.0.0.1:40101".parse().unwrap(),
            None,
            TWO_PLAYERS,
        )
        .unwrap();
        let lease = forge_delivery::cooperative_status::authority::AuthorityLease::register(
            &root,
            record.clone(),
        )
        .unwrap();
        let cooperative = Cooperative {
            authority: Some(Authority {
                child: None,
                pid: record.pid,
                selection: ModuleSelection {
                    module_id: forge_core::ModuleId::deterministic("admin"),
                    area_id: forge_core::AreaId::deterministic("admin"),
                },
                endpoint: HostEndpoint {
                    address: record.game,
                    certificate: None,
                    internet: None,
                },
                keys: vec![KEY.to_owned(), "b".repeat(32)],
                stop: root.join(STOP_FILE),
                stopping: false,
                campaign: root.join("campaign"),
                scope: root.clone(),
                observation: None,
                record: Some(record),
                attached_observation: None,
                resources: ResourceProbe::default(),
                code_digest: None,
            }),
            ..Cooperative::default()
        };
        (root, lease, cooperative)
    }

    #[test]
    fn a_running_host_refuses_to_replace_the_campaign_or_restore_one() {
        let (root, lease, mut cooperative) = running_host_fixture();
        let project = ProjectId::deterministic("admin");
        let start = |cooperative: &mut Cooperative,
                     new_campaign: bool,
                     recovery: Option<CampaignRecovery>,
                     restore: CampaignRestore| {
            cooperative.start_host(
                project,
                None,
                None,
                None,
                TWO_PLAYERS,
                recovery,
                restore,
                None,
                new_campaign,
            )
        };
        assert_eq!(
            start(&mut cooperative, true, None, CampaignRestore::Committed)
                .err()
                .as_deref(),
            Some("Fermez la partie hébergée avant de commencer une nouvelle campagne.")
        );
        let recovery = CampaignRecovery {
            committed: forge_core::ContentHash::parse(&"c".repeat(64)).unwrap(),
            interrupted: forge_core::ContentHash::parse(&"d".repeat(64)).unwrap(),
            restore: CampaignRestore::Committed,
        };
        assert_eq!(
            start(
                &mut cooperative,
                false,
                Some(recovery),
                CampaignRestore::Committed
            )
            .err()
            .as_deref(),
            Some("Fermez la partie hébergée avant de reprendre une sauvegarde.")
        );
        assert_eq!(
            start(
                &mut cooperative,
                false,
                Some(recovery),
                CampaignRestore::Interrupted
            )
            .err()
            .as_deref(),
            Some("Fermez la partie hébergée avant de reprendre une sauvegarde.")
        );
        assert!(cooperative.authority.is_some());
        assert!(matches!(
            start(&mut cooperative, false, None, CampaignRestore::Committed),
            Ok(LauncherResponse::CooperativeStatus { hosted: true, .. })
        ));
        drop(lease);
        fs::remove_dir_all(root).unwrap();
    }
}
