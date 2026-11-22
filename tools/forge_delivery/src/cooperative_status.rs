//! Status and recovery contracts shared by the local launcher and game authority.
pub mod authority;
pub mod invitations;
pub mod polling;

use forge_core::ContentHash;
use serde::{Deserialize, Serialize};
use std::{
    net::SocketAddr,
    time::{SystemTime, UNIX_EPOCH},
};

pub const TELEMETRY_ENV: &str = "FORGE_COOPERATIVE_TELEMETRY";
pub const TELEMETRY_VERSION: u8 = 1;
pub const MAX_DATAGRAM: usize = 1024;
pub const MAX_AGE_MS: u64 = 3500;

/// The exact committed and interrupted writes selected by the host.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignRecovery {
    pub committed: ContentHash,
    pub interrupted: ContentHash,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
    pub address: SocketAddr,
    pub nonce: [u8; 16],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationStatus {
    pub online: Vec<bool>,
    pub uptime_seconds: u64,
    pub ticks_per_second: f64,
    pub step_p95_us: u64,
    pub step_p99_us: u64,
    pub missed_deadlines: u64,
    pub saving: bool,
    pub last_save_ago_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkStatus>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkStatus {
    pub worst_rtt_us: u64,
    pub receive_bits_per_second: Option<f64>,
    pub send_bits_per_second: Option<f64>,
    pub loss_percent: Option<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Datagram {
    pub version: u8,
    pub nonce: [u8; 16],
    pub pid: u32,
    pub sampled_at_ms: u64,
    pub simulation: SimulationStatus,
}

pub fn unix_millis() -> Option<u64> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()
}
