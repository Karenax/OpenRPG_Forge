//! Native transport and gameplay protocol for the installed cooperative game.
mod campaign;
pub(super) mod client;
mod motion;
mod quic;
pub(super) mod scene_switch;
pub(super) mod server;
mod status;
mod zone;

use forge_core::{AreaId, ContentHash, EntityId};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_gameplay::QuestStatus;
use motion::{MotionDatagram, MotionPlayer, MotionState};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::File,
    io::{self, Read, Write},
    net::TcpStream,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 16 * 1024;
const MAX_CONFIG_BYTES: usize = 8 * 1024;
const CAMPAIGN_IDENTITY_VERSION: u16 = 1;
const TWO_PLAYER_WIRE_VERSION: u16 = 7;
const PARTY_WIRE_VERSION: u16 = 8;
const HOST_DISCONNECTED_REASON: &str = "L’hôte vous a déconnecté. Demandez-lui un nouveau code.";
const COOPERATIVE_ACCELERATION_MPS2: f32 = 96.0;

pub(super) fn configure_motion_start(
    profile: &mut forge_project::PlayerControllerProfileDocument,
    #[cfg_attr(not(feature = "qualification"), allow(unused_variables))] endpoint: &str,
) -> Result<(), String> {
    #[cfg(feature = "qualification")]
    if let Some(variant) = std::env::var_os("FORGE_COOP_QUALIFY_MOTION_START") {
        let controller = &mut profile.controller;
        match variant.to_str() {
            Some("baseline") => {}
            Some("responsive") => controller.acceleration_mps2 = COOPERATIVE_ACCELERATION_MPS2,
            _ => {
                return Err(
                    "FORGE_COOP_QUALIFY_MOTION_START expects baseline or responsive".into(),
                );
            }
        }
        eprintln!(
            "Cooperative motion qualification endpoint={endpoint} variant={} acceleration_mps2={} walk_speed_mps={} braking_mps2={}",
            variant.to_string_lossy(),
            controller.acceleration_mps2,
            controller.walk_speed_mps,
            controller.braking_mps2,
        );
        return profile.validate().map_err(|error| error.to_string());
    }
    profile.controller.acceleration_mps2 = COOPERATIVE_ACCELERATION_MPS2;
    profile.validate().map_err(|error| error.to_string())
}

const fn default_player_count() -> usize {
    2
}

fn wire_version(player_count: usize) -> u16 {
    // Qualification can still compare the former trajectory. It cannot
    // join a session that predicts movement with the new acceleration.
    #[cfg(feature = "qualification")]
    if std::env::var_os("FORGE_COOP_QUALIFY_MOTION_START").is_some_and(|mode| mode == "baseline") {
        return if player_count == 2 { 3 } else { 4 };
    }
    let base = if player_count == 2 {
        TWO_PLAYER_WIRE_VERSION
    } else {
        PARTY_WIRE_VERSION
    };
    let movement = super::configured_movement().unwrap_or_default();
    // Campaign identity stays stable. Clients must share the host's motion settings.
    base + 2
        * (u16::from(movement.sprint_speed - 1)
            * u16::from(forge_project::workspace::launcher::PlayerMovement::MAX_MULTIPLIER)
            + u16::from(movement.jump_height - 1))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
struct Identity {
    version: u16,
    manifest: ContentHash,
    area: forge_core::AreaId,
    head: ContentHash,
}

impl Identity {
    fn on_wire(self, player_count: usize) -> Self {
        Self {
            version: wire_version(player_count),
            ..self
        }
    }
}

fn identity(module: &LoadedModuleZone) -> Result<Identity, String> {
    let manifest =
        forge_core::canonical_json_sha256(&module.manifest).map_err(|error| error.to_string())?;
    let head = module.zone.head();
    Ok(Identity {
        version: CAMPAIGN_IDENTITY_VERSION,
        manifest,
        area: head.base.terrain.area_id,
        head: head.content_hash()?,
    })
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Request {
    Join {
        identity: Identity,
        seat: usize,
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player_count: Option<usize>,
        #[serde(default, skip_serializing_if = "is_false")]
        follow_passages: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        campaign_journal: bool,
    },
    Input(Input),
    Cross {
        sequence: u64,
        door: EntityId,
    },
    Journal {
        index: u32,
    },
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde passes a field reference to skip_serializing_if."
)]
fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Input {
    sequence: u64,
    axis: [f32; 2],
    heading: f32,
    sprint: bool,
    jump: bool,
    pickup: Option<EntityId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attack: Option<EntityId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    talk: Option<EntityId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dialogue_choice: Option<DialogueChoice>,
    motion_started_us: u64,
}

#[derive(Clone, Copy)]
enum Intent {
    Pickup(EntityId),
    Attack(EntityId),
    Talk(EntityId),
    ChooseDialogue(DialogueChoice),
    Cross(EntityId),
}

impl Input {
    fn intent(self) -> Option<Intent> {
        match (self.pickup, self.attack, self.talk, self.dialogue_choice) {
            (Some(object), None, None, None) => Some(Intent::Pickup(object)),
            (None, Some(target), None, None) => Some(Intent::Attack(target)),
            (None, None, Some(speaker), None) => Some(Intent::Talk(speaker)),
            (None, None, None, Some(choice)) => Some(Intent::ChooseDialogue(choice)),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Response {
    Snapshot(Snapshot),
    Dialogue {
        sequence: u64,
        offer: Option<DialogueOffer>,
    },
    Passage {
        sequence: u64,
        destination: Option<Identity>,
    },
    Journal(JournalPage),
    Refused {
        reason: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DialogueChoice {
    speaker: EntityId,
    node: EntityId,
    choice: EntityId,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DialogueOffer {
    speaker: EntityId,
    node: EntityId,
    choices: Vec<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct JournalStamp {
    revision: u64,
    total: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CampaignQuest {
    area: AreaId,
    area_name: String,
    quest: EntityId,
    name: String,
    status: QuestStatus,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct JournalPage {
    stamp: JournalStamp,
    index: u32,
    entry: Option<CampaignQuest>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    tick: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    presence_revision: Option<u64>,
    players: Vec<Player>,
    taken: Vec<EntityId>,
    /// Present on admission and when durable combat state changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    combat: Option<CombatView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quests: Option<QuestStates>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    journal: Option<JournalStamp>,
}

impl Snapshot {
    fn motion_state(&self) -> Option<MotionState> {
        MotionState::new(
            self.tick,
            self.presence_revision?,
            self.players.iter().copied().map(Player::motion),
        )
    }

    fn apply_motion(&mut self, motion: &MotionState) -> bool {
        if self.presence_revision != Some(motion.presence_revision)
            || self.tick >= motion.tick
            || self.players.len() != motion.players().len()
        {
            return false;
        }
        self.tick = motion.tick;
        for (player, position) in self.players.iter_mut().zip(motion.players()) {
            player.position = position.position;
            player.heading = position.heading;
            player.applied = position.applied;
            player.motion_started_us = position.motion_started_us;
        }
        true
    }
}

/// Compact progress in the admitted module's quest order.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
struct QuestStates(Vec<u8>);

impl QuestStates {
    fn from_statuses(states: impl Iterator<Item = QuestStatus>) -> Self {
        Self(
            states
                .map(|state| match state {
                    QuestStatus::Available => 0,
                    QuestStatus::Active => 1,
                    QuestStatus::Completed => 2,
                    QuestStatus::Failed => 3,
                })
                .collect(),
        )
    }

    fn into_statuses(self) -> Option<Vec<QuestStatus>> {
        self.0.into_iter().map(Self::decode).collect()
    }

    fn status_at(&self, index: usize) -> Option<QuestStatus> {
        Self::decode(*self.0.get(index)?)
    }

    fn decode(value: u8) -> Option<QuestStatus> {
        match value {
            0 => Some(QuestStatus::Available),
            1 => Some(QuestStatus::Active),
            2 => Some(QuestStatus::Completed),
            3 => Some(QuestStatus::Failed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CombatView {
    stamina: Vec<u32>,
    /// Enemies in the admitted module's authored actor order. Zero is inactive.
    enemy_vitality: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Player {
    online: bool,
    position: [f32; 3],
    heading: f32,
    applied: u64,
    motion_started_us: u64,
    inventory: u64,
    action: Option<ActionResult>,
}

impl Player {
    fn motion(self) -> MotionPlayer {
        MotionPlayer {
            position: self.position,
            heading: self.heading,
            applied: self.applied,
            motion_started_us: self.motion_started_us,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ActionResult {
    sequence: u64,
    accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attack_target: Option<EntityId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dialogue_speaker: Option<EntityId>,
}

enum Link {
    Tcp(TcpLink),
    Quic(quic::Link),
}

impl Link {
    fn complete_admission(&mut self) -> bool {
        match self {
            Self::Tcp(_) => true,
            Self::Quic(link) => link.complete_admission(),
        }
    }

    fn disconnect_by_host(&mut self) {
        let _ = self.queue(&Response::Refused {
            reason: HOST_DISCONNECTED_REASON.into(),
        });
    }

    fn new(socket: TcpStream) -> io::Result<Self> {
        TcpLink::new(socket).map(Self::Tcp)
    }

    fn queue(&mut self, message: &impl Serialize) -> io::Result<()> {
        let frame = serde_json::to_vec(message)?;
        if frame.len() >= LIMIT {
            return Err(io::Error::other("Cooperative message exceeds limit"));
        }
        match self {
            Self::Tcp(link) => link.queue(&frame),
            Self::Quic(link) => link.queue(frame),
        }
    }

    fn receive<T: DeserializeOwned>(&mut self) -> io::Result<Vec<T>> {
        match self {
            Self::Tcp(link) => link.receive(),
            Self::Quic(link) => link
                .drain()?
                .into_iter()
                .map(|frame| serde_json::from_slice(&frame).map_err(Into::into))
                .collect(),
        }
    }

    fn supports_motion_datagrams(&self) -> bool {
        matches!(self, Self::Quic(link) if link.supports_motion_datagrams())
    }

    fn queue_motion(&self, datagram: &MotionDatagram) -> io::Result<()> {
        match self {
            Self::Quic(link) => link.queue_motion(datagram),
            Self::Tcp(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    fn receive_motion(&mut self) -> Option<MotionDatagram> {
        match self {
            Self::Quic(link) => link.receive_motion(),
            Self::Tcp(_) => None,
        }
    }
}

struct TcpLink {
    socket: TcpStream,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    sent: usize,
}

impl TcpLink {
    fn new(socket: TcpStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        socket.set_nodelay(true)?;
        Ok(Self {
            socket,
            incoming: Vec::new(),
            outgoing: Vec::new(),
            sent: 0,
        })
    }

    fn queue(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() + 1 + (self.outgoing.len() - self.sent) > LIMIT {
            return Err(io::Error::other("Cooperative send queue full"));
        }
        if self.sent > 0 {
            self.outgoing.drain(..self.sent);
            self.sent = 0;
        }
        self.outgoing.extend_from_slice(bytes);
        self.outgoing.push(b'\n');
        self.flush()
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.outgoing.len() == self.sent {
            return Ok(());
        }
        match self.socket.write(&self.outgoing[self.sent..]) {
            Ok(0) => Err(io::Error::from(io::ErrorKind::WriteZero)),
            Ok(count) => {
                self.sent += count;
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn receive<T: DeserializeOwned>(&mut self) -> io::Result<Vec<T>> {
        self.flush()?;
        let mut chunk = [0; 4096];
        let permitted = (LIMIT - self.incoming.len()).min(chunk.len());
        match self.socket.read(&mut chunk[..permitted]) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(count) => self.incoming.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
            Err(error) => return Err(error),
        }
        let Some(end) = self.incoming.iter().rposition(|byte| *byte == b'\n') else {
            if self.incoming.len() == LIMIT {
                return Err(io::Error::other("Cooperative message exceeds limit"));
            }
            return Ok(Vec::new());
        };
        self.incoming.drain(..=end).collect::<Vec<_>>()[..end]
            .split(|byte| *byte == b'\n')
            .map(|line| serde_json::from_slice(line).map_err(Into::into))
            .collect()
    }
}

fn read_config<T: DeserializeOwned>(path: &Path) -> Result<T, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&read_config_bytes(path)?)?)
}

pub(super) fn read_config_bytes(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let transient =
        std::env::var_os("FORGE_COOPERATIVE_CONFIG").as_deref() == Some(path.as_os_str());
    if transient {
        let expected = std::env::current_dir()?.join("cooperative-launch.json");
        forge_delivery::manifest::safe_chain(path)?;
        if path.canonicalize()? != expected.canonicalize()? {
            return Err("Configuration temporaire hors session.".into());
        }
    }
    let mut data = Vec::new();
    let read = File::open(path)?
        .take((MAX_CONFIG_BYTES + 1) as u64)
        .read_to_end(&mut data);
    if transient {
        std::fs::remove_file(path)?;
    }
    read?;
    if data.len() > MAX_CONFIG_BYTES {
        return Err("Cooperative configuration exceeds limit".into());
    }
    Ok(data)
}

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn wall_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_micros()).ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_gameplay::MAX_GAMEPLAY_ENTRIES;

    #[test]
    fn complete_cooperative_snapshot_fits_one_wire_frame() {
        let id = EntityId::deterministic("cooperative-frame");
        let player = Player {
            online: true,
            position: [f32::MIN; 3],
            heading: f32::MIN,
            applied: u64::MAX,
            motion_started_us: u64::MAX,
            inventory: u64::MAX,
            action: Some(ActionResult {
                sequence: u64::MAX,
                accepted: false,
                attack_target: Some(id),
                dialogue_speaker: Some(id),
            }),
        };
        let snapshot = Response::Snapshot(Snapshot {
            tick: u64::MAX,
            presence_revision: Some(u64::MAX),
            players: vec![player; 2],
            taken: vec![id; 128],
            combat: Some(CombatView {
                stamina: vec![u32::MAX; 2],
                enemy_vitality: vec![1_000_000; MAX_GAMEPLAY_ENTRIES - 2],
            }),
            quests: Some(QuestStates::from_statuses(std::iter::repeat_n(
                QuestStatus::Completed,
                MAX_GAMEPLAY_ENTRIES,
            ))),
            journal: Some(JournalStamp {
                revision: u64::MAX,
                total: u32::MAX,
            }),
        });
        assert!(serde_json::to_vec(&snapshot).unwrap().len() < LIMIT);
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "The snapshot must copy the exact received coordinates."
    )]
    fn newer_motion_cannot_replace_presence_or_durable_state() {
        let player = Player {
            online: true,
            position: [0.0; 3],
            heading: 1.0,
            applied: 2,
            motion_started_us: 0,
            inventory: 1,
            action: Some(ActionResult {
                sequence: 2,
                accepted: true,
                attack_target: None,
                dialogue_speaker: None,
            }),
        };
        let mut snapshot = Snapshot {
            tick: 10,
            presence_revision: Some(3),
            players: vec![player; 2],
            taken: vec![EntityId::deterministic("durable-pickup")],
            combat: None,
            quests: None,
            journal: None,
        };
        let mut moved = player.motion();
        moved.position[0] = 2.0;
        moved.applied = 5;
        let motion = MotionState::new(12, 3, [moved, player.motion()].into_iter()).unwrap();
        let wrong_roster = MotionState::new(12, 3, [moved; 4].into_iter()).unwrap();
        assert!(!snapshot.apply_motion(&wrong_roster));
        let mut old_presence = motion;
        old_presence.presence_revision = 2;
        assert!(!snapshot.apply_motion(&old_presence));
        assert!(snapshot.apply_motion(&motion));
        let mut old_motion = motion;
        old_motion.tick = 11;
        assert!(!snapshot.apply_motion(&old_motion));
        assert_eq!(snapshot.players[0].position, [2.0, 0.0, 0.0]);
        assert_eq!(snapshot.players[0].applied, 5);
        assert!(snapshot.players[0].online);
        assert_eq!(snapshot.players[0].inventory, 1);
        assert_eq!(snapshot.players[0].action.unwrap().sequence, 2);
        assert_eq!(snapshot.taken.len(), 1);
    }
}
