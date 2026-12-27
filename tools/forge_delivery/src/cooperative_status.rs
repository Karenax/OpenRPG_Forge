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

/// Campaign recovery outcomes a host may need to act on. The runtime returns
/// them as its launch error and the launcher only echoes these exact messages.
pub mod recovery {
    pub const CHANGED: &str =
        "Les fichiers de campagne ont changé. Vérifiez la sauvegarde avant de reprendre.";
    pub const INTERRUPTED: &str = "Une écriture de campagne a été interrompue. Examinez le fichier en attente avant de reprendre.";
    pub const INCOMPATIBLE: &str =
        "Campagne incompatible avec le module, les places ou leur état enregistré.";
    pub const FORMAT: &str = "Format de campagne coopérative invalide.";
    pub const INTACT: &str = "La sauvegarde validée est intacte. Reprenez-la plutôt que la copie interrompue ; aucune copie n’a été modifiée.";
    pub const INCOMPATIBLE_KEPT: &str = "La sauvegarde validée ne correspond pas à cette partie. La copie interrompue ne la remplace pas ; aucune copie n’a été modifiée.";
    pub const PENDING_INCOMPATIBLE: &str =
        "La copie interrompue ne correspond pas à cette partie. Aucune copie n’a été modifiée.";
    pub const BOTH_DAMAGED: &str = "Les deux copies de la campagne sont endommagées. Aucune n’a été modifiée ; vérifiez les archives de reprise.";
    pub const MESSAGES: [&str; 8] = [
        CHANGED,
        INTERRUPTED,
        INCOMPATIBLE,
        FORMAT,
        INTACT,
        INCOMPATIBLE_KEPT,
        PENDING_INCOMPATIBLE,
        BOTH_DAMAGED,
    ];
}

/// The exact committed and interrupted writes selected by the host.
///
/// Each hash pins the corresponding inspected file. Older requests omit the
/// restoration choice and keep the committed generation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignRecovery {
    pub committed: ContentHash,
    pub interrupted: ContentHash,
    #[serde(default, skip_serializing_if = "CampaignRestore::is_committed")]
    pub restore: CampaignRestore,
}

/// Which exact campaign copy the host chose to restore.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CampaignRestore {
    /// Keep the validated generation and archive the interrupted write.
    #[default]
    Committed,
    /// Replace a damaged validated generation with the interrupted write.
    Interrupted,
}

impl CampaignRestore {
    #[must_use]
    pub const fn is_committed(&self) -> bool {
        matches!(self, Self::Committed)
    }
}

impl CampaignRecovery {
    /// Keep the file identities fixed and record the explicit host choice.
    #[must_use]
    pub const fn selecting(self, restore: CampaignRestore) -> Self {
        Self { restore, ..self }
    }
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
