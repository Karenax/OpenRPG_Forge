//! Invitations for one live authority. The simulation never waits on administration.

use super::authority::valid_player_count;
use forge_gameplay::MAX_COOPERATIVE_PLAYERS;
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

pub const LIVE_INVITATIONS_ENV: &str = "FORGE_COOPERATIVE_INVITATION_SECONDS";
pub const DISCONNECT_GUEST_ENV: &str = "FORGE_COOPERATIVE_DISCONNECT_GUEST";
pub const MAX_LIFETIME_SECONDS: u64 = 4 * 60 * 60;

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum InvitationCommand {
    Read,
    Replace {
        seat: usize,
        expected: String,
        key: String,
    },
    Disconnect {
        seat: usize,
        expected: String,
        key: String,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LiveInvitation {
    pub key: String,
    pub expired: bool,
}

pub type InvitationReply = Result<Vec<LiveInvitation>, String>;

#[derive(Clone)]
pub struct LiveInvitations(Arc<Control>);

struct Control {
    table: RwLock<Table>,
    admissions: [AtomicU64; MAX_COOPERATIVE_PLAYERS],
    supports_disconnect: bool,
}

struct Table {
    items: Vec<Invitation>,
    lifetime: Duration,
}

struct Invitation {
    key: String,
    until: Option<Instant>,
}

impl Invitation {
    fn expired(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now >= until)
    }
}

impl LiveInvitations {
    pub fn new(
        keys: Vec<String>,
        lifetime: Duration,
        supports_disconnect: bool,
    ) -> Result<Self, String> {
        if !valid_player_count(keys.len())
            || lifetime.is_zero()
            || lifetime > Duration::from_secs(MAX_LIFETIME_SECONDS)
            || !keys
                .iter()
                .enumerate()
                .all(|(index, key)| valid_key(key) && !keys[..index].contains(key))
        {
            return Err("Invitations de session invalides.".into());
        }
        let until = Instant::now() + lifetime;
        let items = keys
            .into_iter()
            .enumerate()
            .map(|(seat, key)| Invitation {
                key,
                until: (seat != 0).then_some(until),
            })
            .collect();
        Ok(Self(Arc::new(Control {
            table: RwLock::new(Table { items, lifetime }),
            admissions: [const { AtomicU64::new(0) }; MAX_COOPERATIVE_PLAYERS],
            supports_disconnect,
        })))
    }

    pub fn admission(&self, seat: usize, key: &str, now: Instant) -> Option<u64> {
        let table = self.0.table.try_read().ok()?;
        let item = table.items.get(seat)?;
        (!item.expired(now) && item.key == key)
            .then(|| self.0.admissions[seat].load(Ordering::Acquire))
    }

    pub fn is_current_admission(&self, seat: usize, admission: u64) -> bool {
        self.0
            .admissions
            .get(seat)
            .is_some_and(|current| current.load(Ordering::Acquire) == admission)
    }

    pub(super) fn execute(&self, command: InvitationCommand) -> InvitationReply {
        let now = Instant::now();
        let (seat, expected, key, disconnect) = match command {
            InvitationCommand::Read => {
                let table = self
                    .0
                    .table
                    .read()
                    .map_err(|_| "Invitations indisponibles.")?;
                return Ok(table.view(now));
            }
            InvitationCommand::Replace {
                seat,
                expected,
                key,
            } => (seat, expected, key, false),
            InvitationCommand::Disconnect {
                seat,
                expected,
                key,
            } => (seat, expected, key, true),
        };
        if disconnect && !self.0.supports_disconnect {
            return Err("Cette partie ne permet pas de déconnecter un invité.".into());
        }
        let mut table = self
            .0
            .table
            .write()
            .map_err(|_| "Invitations indisponibles.")?;
        if seat == 0 || seat >= table.items.len() || !valid_key(&key) || expected == key {
            return Err("Choisissez une place invitée et un nouveau code valides.".into());
        }
        if table.items[seat].key != key {
            if table.items[seat].key != expected || table.items.iter().any(|item| item.key == key) {
                return Err("Le code a changé. Actualisez la partie puis réessayez.".into());
            }
            table.items[seat] = Invitation {
                key,
                until: Some(now + table.lifetime),
            };
            if disconnect {
                self.0.admissions[seat].fetch_add(1, Ordering::Release);
            }
        }
        Ok(table.view(now))
    }
}

impl Table {
    fn view(&self, now: Instant) -> Vec<LiveInvitation> {
        self.items
            .iter()
            .map(|item| LiveInvitation {
                key: item.key.clone(),
                expired: item.expired(now),
            })
            .collect()
    }
}

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}
