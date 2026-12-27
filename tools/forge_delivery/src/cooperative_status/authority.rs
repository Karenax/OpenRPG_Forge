//! Locate the running authority from the admitted game profile and campaign.
use super::polling::Token;
use crate::manifest;
use forge_core::{
    ContentHash,
    document_store::{DocumentStore, StoreError},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
};

pub const AUTHORITY_TOKEN_ENV: &str = "FORGE_COOPERATIVE_AUTHORITY_TOKEN";
pub const HOST_UNTIL_STOP_ENV: &str = "FORGE_COOPERATIVE_HOST_UNTIL_STOP";
pub const SESSION_INVITATIONS_ENV: &str = "FORGE_COOPERATIVE_SESSION_INVITATIONS";
pub const STOP_FILE: &str = "cooperative-stop";
const RECORD_VERSION: u8 = 1;
const SESSION_INVITATIONS_VERSION: u8 = 2;
const LIVE_INVITATIONS_VERSION: u8 = 3;
const DISCONNECT_GUEST_VERSION: u8 = 4;
const MAX_RECORD_BYTES: u64 = 8192;
pub const TWO_PLAYERS: usize = 2;
pub const FOUR_PLAYERS: usize = 4;
pub fn valid_player_count(count: usize) -> bool {
    use forge_project::workspace::launcher::{MAX_COOPERATIVE_PLACES, MIN_COOPERATIVE_PLACES};
    (usize::from(MIN_COOPERATIVE_PLACES)..=usize::from(MAX_COOPERATIVE_PLACES)).contains(&count)
}

pub fn campaign_series(scope: &Path, count: usize) -> Result<PathBuf, String> {
    if !valid_player_count(count) {
        return Err("Choisissez de deux à huit places.".into());
    }
    manifest::confined(scope, &format!("campaigns-{count}"))
}

pub fn named_campaign(series: &Path, name: &str) -> Result<PathBuf, String> {
    if name.len() != 32 || !name.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Identifiant de campagne invalide.".into());
    }
    manifest::confined(series, name)
}

const fn legacy_player_count() -> usize {
    TWO_PLAYERS
}

fn is_legacy_party(player_count: &usize) -> bool {
    *player_count == TWO_PLAYERS
}

pub fn party_campaign(scope: &Path, player_count: usize) -> Result<PathBuf, String> {
    match player_count {
        TWO_PLAYERS => {
            manifest::safe_chain(scope)?;
            Ok(scope.to_path_buf())
        }
        count if valid_player_count(count) => manifest::confined(scope, &format!("party-{count}")),
        _ => Err("Choisissez de deux à huit places.".into()),
    }
}

pub fn authority_scope(campaign: &Path, player_count: usize) -> Result<&Path, String> {
    if let Some((series, scope)) = campaign
        .parent()
        .and_then(|series| Some((series, series.parent()?)))
        && campaign_series(scope, player_count)? == series
        && campaign
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| named_campaign(series, name).is_ok())
    {
        return Ok(scope);
    }
    let scope = if player_count == TWO_PLAYERS {
        if is_campaign_generation(campaign) || campaign.parent().is_some_and(is_campaign_generation)
        {
            return Err(invalid_record());
        }
        campaign
    } else {
        campaign.parent().ok_or_else(invalid_record)?
    };
    if party_campaign(scope, player_count)? != campaign {
        return Err(invalid_record());
    }
    Ok(scope)
}

/// A generation directory (`party-4` or `campaigns-4`) must never be mistaken
/// for the legacy two-player scope. Recognition ignores case so a spelling
/// variant on a case-insensitive filesystem cannot fall back to that branch.
fn is_campaign_generation(path: &Path) -> bool {
    path.file_name()
        .and_then(|value| value.to_str())
        .is_some_and(|name| {
            has_generation_prefix(name, "party-") || has_generation_prefix(name, "campaigns-")
        })
}

fn has_generation_prefix(name: &str, prefix: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() > prefix.len()
        && bytes[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
        && bytes[prefix.len()..]
            .iter()
            .all(|byte| byte.is_ascii_digit())
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorityRecord {
    version: u8,
    pub token: Token,
    pub pid: u32,
    pub session: String,
    pub status: SocketAddr,
    pub game: SocketAddr,
    pub certificate: Option<String>,
    #[serde(
        default = "legacy_player_count",
        skip_serializing_if = "is_legacy_party"
    )]
    pub player_count: usize,
    pub saved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invitations: Option<Vec<String>>,
}

impl AuthorityRecord {
    pub fn running(
        token: Token,
        pid: u32,
        session: String,
        status: SocketAddr,
        game: SocketAddr,
        certificate: Option<String>,
        player_count: usize,
    ) -> Result<Self, String> {
        let record = Self {
            version: RECORD_VERSION,
            token,
            pid,
            session,
            status,
            game,
            certificate,
            player_count,
            saved: false,
            invitations: None,
        };
        record.validate()?;
        Ok(record)
    }

    pub fn with_session_invitations(mut self, invitations: Vec<String>) -> Result<Self, String> {
        self.version = SESSION_INVITATIONS_VERSION;
        self.invitations = Some(invitations);
        self.validate()?;
        Ok(self)
    }

    pub fn session_invitations(&self) -> Option<&[String]> {
        self.invitations.as_deref()
    }

    pub fn with_live_invitations(mut self, supports_disconnect: bool) -> Result<Self, String> {
        self.version = if supports_disconnect {
            DISCONNECT_GUEST_VERSION
        } else {
            LIVE_INVITATIONS_VERSION
        };
        self.validate()?;
        Ok(self)
    }

    pub fn live_invitations(&self) -> bool {
        matches!(
            self.version,
            LIVE_INVITATIONS_VERSION | DISCONNECT_GUEST_VERSION
        )
    }

    pub fn can_disconnect_guest(&self) -> bool {
        self.version == DISCONNECT_GUEST_VERSION
    }

    pub fn stop_path(&self, user_root: &Path) -> Result<PathBuf, String> {
        self.validate()?;
        manifest::confined(
            user_root,
            &format!("game-sessions/{}/{}", self.session, STOP_FILE),
        )
    }

    fn validate(&self) -> Result<(), String> {
        let session = self
            .session
            .strip_prefix("module-")
            .and_then(|value| value.split_once('-'));
        let digits = |value: &str| {
            !value.is_empty()
                && value.len() <= 20
                && value.bytes().all(|byte| byte.is_ascii_digit())
        };
        let Some((owner, attempt)) = session else {
            return Err(invalid_record());
        };
        let IpAddr::V4(game_ip) = self.game.ip() else {
            return Err(invalid_record());
        };
        let valid_certificate = match &self.certificate {
            None => game_ip == Ipv4Addr::LOCALHOST,
            Some(pin) => {
                (game_ip.is_private() || game_ip == Ipv4Addr::LOCALHOST)
                    && (2..=4096).contains(&pin.len())
                    && pin.len().is_multiple_of(2)
                    && pin.bytes().all(|byte| byte.is_ascii_hexdigit())
            }
        };
        let valid_invitations = match (self.version, self.invitations.as_ref()) {
            (RECORD_VERSION, None) => true,
            (LIVE_INVITATIONS_VERSION | DISCONNECT_GUEST_VERSION, None) => !self.saved,
            (SESSION_INVITATIONS_VERSION, Some(keys)) if !self.saved => {
                keys.len() == self.player_count
                    && keys.iter().enumerate().all(|(seat, key)| {
                        key.len() == 32
                            && key.bytes().all(|byte| byte.is_ascii_hexdigit())
                            && !keys[..seat].contains(key)
                    })
            }
            _ => false,
        };
        if !valid_invitations
            || self.pid == 0
            || self.token == [0; 16]
            || !digits(owner)
            || !digits(attempt)
            || !valid_certificate
            || self.game.port() == 0
            || !valid_player_count(self.player_count)
            || self.status.ip() != Ipv4Addr::LOCALHOST
            || self.status.port() == 0
        {
            return Err(invalid_record());
        }
        Ok(())
    }
}

pub enum AuthorityState {
    Idle(Option<AuthorityRecord>),
    Held(Option<AuthorityRecord>),
}

pub fn read_authority(campaign: &Path) -> Result<AuthorityState, String> {
    let directory = record_directory(campaign)?;
    if !directory.try_exists().map_err(|error| error.to_string())? {
        return Ok(AuthorityState::Idle(None));
    }
    match DocumentStore::open(&directory) {
        Ok(_lock) => read_record(&directory).map(AuthorityState::Idle),
        Err(StoreError::Busy) => read_record(&directory).map(AuthorityState::Held),
        Err(error) => Err(error.to_string()),
    }
}

pub struct AuthorityLease {
    store: DocumentStore,
    revision: ContentHash,
    record: AuthorityRecord,
}

impl AuthorityLease {
    pub fn session_invitations(&self) -> Option<&[String]> {
        self.record.session_invitations()
    }

    pub fn register(campaign: &Path, record: AuthorityRecord) -> Result<Self, String> {
        record.validate()?;
        let directory = record_directory(campaign)?;
        fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        manifest::safe_chain(&directory)?;
        let store = DocumentStore::open(&directory).map_err(|error| error.to_string())?;
        let revision = store
            .load()
            .map_err(|error| error.to_string())?
            .map(|old| old.hash);
        let bytes = serde_json::to_vec(&record).map_err(|error| error.to_string())?;
        let revision = store
            .save(revision, &bytes)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            store,
            revision,
            record,
        })
    }

    pub fn saved(mut self) -> Result<(), String> {
        self.record.saved = true;
        self.record.invitations = None;
        self.record.version = RECORD_VERSION;
        let bytes = serde_json::to_vec(&self.record).map_err(|error| error.to_string())?;
        self.store
            .save(Some(self.revision), &bytes)
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

fn record_directory(campaign: &Path) -> Result<PathBuf, String> {
    manifest::confined(campaign, "authority")
}

fn read_record(directory: &Path) -> Result<Option<AuthorityRecord>, String> {
    let path = manifest::confined(directory, "authoring.json")?;
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_file() || metadata.len() > MAX_RECORD_BYTES {
        return Err(invalid_record());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_RECORD_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_RECORD_BYTES {
        return Err(invalid_record());
    }
    let record: AuthorityRecord = serde_json::from_slice(&bytes).map_err(|_| invalid_record())?;
    record.validate()?;
    Ok(Some(record))
}

fn invalid_record() -> String {
    "État local du serveur illisible.".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(name: &str) -> Result<AuthorityRecord, String> {
        AuthorityRecord::running(
            [5; 16],
            123,
            name.into(),
            "127.0.0.1:5000".parse().unwrap(),
            "127.0.0.1:8000".parse().unwrap(),
            None,
            TWO_PLAYERS,
        )
    }

    #[test]
    fn supported_campaign_sizes_share_the_same_authority_scope() {
        let scope = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "forge-authority-party-{}",
            crate::attempt().unwrap(),
        ));
        let two = party_campaign(&scope, TWO_PLAYERS).unwrap();
        let four = party_campaign(&scope, FOUR_PLAYERS).unwrap();
        assert_eq!(two, scope);
        assert_eq!(authority_scope(&two, TWO_PLAYERS).unwrap(), scope);
        for count in 3..=8 {
            let campaign = party_campaign(&scope, count).unwrap();
            assert_eq!(campaign, scope.join(format!("party-{count}")));
            assert_eq!(authority_scope(&campaign, count).unwrap(), scope);
        }
        assert!(authority_scope(&two, FOUR_PLAYERS).is_err());
        assert!(party_campaign(&scope, 1).is_err());
        assert!(party_campaign(&scope, 9).is_err());

        let two_record = route("module-27-910").unwrap();
        let legacy = serde_json::to_value(&two_record).unwrap();
        assert!(legacy.get("player_count").is_none());
        assert_eq!(
            serde_json::from_value::<AuthorityRecord>(legacy)
                .unwrap()
                .player_count,
            TWO_PLAYERS
        );
        let lease = AuthorityLease::register(&scope, two_record).unwrap();
        let mut other = route("module-27-911").unwrap();
        other.player_count = FOUR_PLAYERS;
        assert!(
            AuthorityLease::register(authority_scope(&four, FOUR_PLAYERS).unwrap(), other).is_err()
        );
        lease.saved().unwrap();
        let directory = scope.join("authority");
        fs::remove_file(directory.join("authoring.json")).unwrap();
        fs::remove_file(directory.join("authoring.lock")).unwrap();
        fs::remove_dir(directory).unwrap();
        fs::remove_dir(scope).unwrap();
    }

    #[test]
    fn campaign_capacity_cannot_select_a_second_authority_scope() {
        let scope = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "forge-authority-named-{}",
            crate::attempt().unwrap(),
        ));
        let four_series = campaign_series(&scope, FOUR_PLAYERS).unwrap();
        let four_campaign = named_campaign(&four_series, &"a".repeat(32)).unwrap();
        assert_eq!(
            authority_scope(&four_campaign, FOUR_PLAYERS).unwrap(),
            scope
        );
        let two_series = campaign_series(&scope, TWO_PLAYERS).unwrap();
        let two_campaign = named_campaign(&two_series, &"b".repeat(32)).unwrap();
        assert_eq!(authority_scope(&two_campaign, TWO_PLAYERS).unwrap(), scope);
        assert!(authority_scope(&two_campaign, FOUR_PLAYERS).is_err());
        let four_legacy = party_campaign(&scope, FOUR_PLAYERS).unwrap();
        assert!(authority_scope(&four_legacy, TWO_PLAYERS).is_err());
        assert!(authority_scope(&four_series, TWO_PLAYERS).is_err());
        assert!(authority_scope(&four_series.join("not-a-campaign"), TWO_PLAYERS).is_err());

        let mut four = route("module-27-920").unwrap();
        four.player_count = FOUR_PLAYERS;
        let lease = AuthorityLease::register(&scope, four).unwrap();
        let two = route("module-27-921").unwrap();
        assert!(
            authority_scope(&four_campaign, TWO_PLAYERS)
                .and_then(|scope| AuthorityLease::register(scope, two))
                .is_err(),
            "une capacité différente ne doit pas ouvrir un second verrou"
        );
        lease.saved().unwrap();
        fs::remove_dir_all(&scope).unwrap();
    }

    #[test]
    fn invalid_authority_record_does_not_create_the_authority_directory() {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "forge-authority-invalid-{}",
            crate::attempt().unwrap(),
        ));
        fs::create_dir(&root).unwrap();
        let mut record = route("module-27-930").unwrap();
        record.token = [0; 16];
        assert!(AuthorityLease::register(&root, record).is_err());
        assert!(!root.join("authority").exists());
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn lock_and_receipt_distinguish_active_shutdown_and_abandonment() {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "forge-authority-route-{}",
            crate::attempt().unwrap(),
        ));
        fs::create_dir(&root).unwrap();
        assert!(matches!(
            read_authority(&root).unwrap(),
            AuthorityState::Idle(None)
        ));
        let lease = AuthorityLease::register(&root, route("module-27-910").unwrap()).unwrap();
        assert!(
            matches!(read_authority(&root).unwrap(), AuthorityState::Held(Some(record)) if !record.saved && record.pid == 123)
        );
        assert!(AuthorityLease::register(&root, route("module-27-911").unwrap()).is_err());
        lease.saved().unwrap();
        assert!(
            matches!(read_authority(&root).unwrap(), AuthorityState::Idle(Some(record)) if record.saved)
        );
        let abandoned = AuthorityLease::register(&root, route("module-27-912").unwrap()).unwrap();
        drop(abandoned);
        assert!(
            matches!(read_authority(&root).unwrap(), AuthorityState::Idle(Some(record)) if !record.saved && record.session == "module-27-912")
        );
        let directory = root.join("authority");
        fs::remove_file(directory.join("authoring.json")).unwrap();
        fs::remove_file(directory.join("authoring.lock")).unwrap();
        fs::remove_dir(directory).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn session_invitations_are_available_only_for_the_running_authority() {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "forge-authority-invitations-{}",
            crate::attempt().unwrap(),
        ));
        let keys = vec!["a".repeat(32), "b".repeat(32)];
        assert!(
            route("module-27-910")
                .unwrap()
                .session_invitations()
                .is_none()
        );
        assert!(
            route("module-27-910")
                .unwrap()
                .with_session_invitations(vec![keys[0].clone(); TWO_PLAYERS])
                .is_err()
        );
        let record = route("module-27-910")
            .unwrap()
            .with_session_invitations(keys.clone())
            .unwrap();
        let lease = AuthorityLease::register(&root, record).unwrap();
        assert!(matches!(
            read_authority(&root).unwrap(),
            AuthorityState::Held(Some(record)) if record.session_invitations() == Some(keys.as_slice())
        ));
        lease.saved().unwrap();
        let path = root.join("authority/authoring.json");
        let completed: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(completed["version"], RECORD_VERSION);
        assert_eq!(completed["saved"], true);
        assert!(completed.get("invitations").is_none());
        fs::remove_file(path).unwrap();
        fs::remove_file(root.join("authority/authoring.lock")).unwrap();
        fs::remove_dir(root.join("authority")).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn stop_marker_cannot_escape_the_session_directory() {
        for name in [
            "../other",
            "module-13-2/other",
            "module-13--2",
            "module-13-",
        ] {
            assert!(route(name).is_err(), "{name}");
        }
    }
}
