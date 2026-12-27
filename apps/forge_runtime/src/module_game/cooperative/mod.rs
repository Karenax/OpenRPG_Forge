//! Native transport and gameplay protocol for the installed cooperative game.
mod campaign;
pub(super) mod client;
mod motion;
mod party_wire;
mod quic;
pub(super) mod scene_switch;
pub(super) mod server;
mod status;
mod zone;
#[cfg(test)]
pub(super) use zone::tests::{solo_test_package, solo_test_package_with_return};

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
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 16 * 1024;
const MAX_CONFIG_BYTES: usize = 8 * 1024;
const CAMPAIGN_IDENTITY_VERSION: u16 = 1;
// Wire 7/8 predate cooperative door intents and durable door-state messages.
// Campaign saves keep CAMPAIGN_IDENTITY_VERSION; only the live protocol moves.
// The previous 7/8 bases occupy versions through 37/38 with movement offsets.
const TWO_PLAYER_WIRE_VERSION: u16 = 39;
const PARTY_WIRE_VERSION: u16 = 40;
const HOST_DISCONNECTED_REASON: &str = "L’hôte vous a déconnecté. Demandez-lui un nouveau code.";
const PARTY_CLOSED_SAVED_REASON: &str = "Partie fermée. Campagne enregistrée.";
const PARTY_CLOSED_UNCONFIRMED_REASON: &str = "Arrêt avant confirmation. La campagne n’est peut-être pas enregistrée. Rouvrez la partie pour vérifier.";
/// Bounded wait for the final notice to leave the local transport at party close.
const CLOSE_NOTICE_DEADLINE: Duration = Duration::from_millis(1_200);
const COOPERATIVE_ACCELERATION_MPS2: f32 = 96.0;

/// Final host notices. The wire keeps the existing refusal field, so the exact
/// constant text is the only discriminant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartyClose {
    Saved,
    Unconfirmed,
}

impl PartyClose {
    const fn reason(self) -> &'static str {
        match self {
            Self::Saved => PARTY_CLOSED_SAVED_REASON,
            Self::Unconfirmed => PARTY_CLOSED_UNCONFIRMED_REASON,
        }
    }

    fn from_reason(reason: &str) -> Option<Self> {
        [Self::Saved, Self::Unconfirmed]
            .into_iter()
            .find(|notice| notice.reason() == reason)
    }
}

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

fn feature_wire_version(player_count: usize, extended: bool) -> u16 {
    wire_version(player_count) + if extended { 128 } else { 0 }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
struct Identity {
    version: u16,
    manifest: ContentHash,
    area: forge_core::AreaId,
    head: ContentHash,
    #[serde(skip)]
    extended: bool,
}

impl PartialEq for Identity {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
            && self.manifest == other.manifest
            && self.area == other.area
            && self.head == other.head
    }
}
impl Eq for Identity {}

impl Identity {
    fn on_wire(self, player_count: usize) -> Self {
        Self {
            version: feature_wire_version(player_count, self.extended),
            extended: false,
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
        extended: head
            .corrections
            .gameplay
            .as_deref()
            .is_some_and(|document| {
                document.items.iter().any(|item| item.equipment().is_some())
                    || document
                        .simulation
                        .as_ref()
                        .is_some_and(|simulation| !simulation.door_gestures.is_empty())
            }),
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
    CancelDoor {
        sequence: u64,
        door: EntityId,
        open: bool,
    },
    Journal {
        index: u32,
    },
    Party(party_wire::PartyRequest),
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    door: Option<DoorIntent>,
    motion_started_us: u64,
}

#[derive(Clone, Copy)]
enum Intent {
    Pickup(EntityId),
    Attack(EntityId),
    Talk(EntityId),
    ChooseDialogue(DialogueChoice),
    SetDoor { door: EntityId, open: bool },
    CancelDoor { door: EntityId, open: bool },
    Cross(EntityId),
    Party(party_wire::PartyIntent),
}

impl Input {
    fn intent(self) -> Option<Intent> {
        match (
            self.pickup,
            self.attack,
            self.talk,
            self.dialogue_choice,
            self.door,
        ) {
            (Some(object), None, None, None, None) => Some(Intent::Pickup(object)),
            (None, Some(target), None, None, None) => Some(Intent::Attack(target)),
            (None, None, Some(speaker), None, None) => Some(Intent::Talk(speaker)),
            (None, None, None, Some(choice), None) => Some(Intent::ChooseDialogue(choice)),
            (None, None, None, None, Some(door)) => Some(Intent::SetDoor {
                door: door.object,
                open: door.open,
            }),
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
    Party(party_wire::PartyReply),
    /// Open state in the admitted module's authored door order. Kept outside
    /// `Snapshot` so the bounded frame test cannot be inflated by door count.
    Doors {
        revision: u64,
        states: DoorStates,
    },
    Refused {
        reason: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DoorIntent {
    object: EntityId,
    open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
struct DoorStates(Vec<u8>);

impl DoorStates {
    fn from_states(states: impl Iterator<Item = bool>) -> Self {
        Self(states.map(u8::from).collect())
    }

    fn into_states(self) -> Option<Vec<bool>> {
        self.0
            .into_iter()
            .map(|value| match value {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            })
            .collect()
    }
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

/// Wire form of an entity identifier: 32 lowercase hex digits, no hyphens.
/// Documents and campaign saves keep the hyphenated UUID. Reading accepts both
/// forms, so a compact list still belongs to the same `EntityId` type.
mod compact_ids {
    use super::EntityId;
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

    pub(super) fn serialize<S: Serializer>(
        ids: &[EntityId],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if ids.len() <= 64 {
            serializer.collect_seq(ids)
        } else {
            serializer.collect_seq(ids.iter().map(Compact))
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<EntityId>, D::Error> {
        Vec::<CompactId>::deserialize(deserializer)
            .map(|ids| ids.into_iter().map(|id| id.0).collect())
    }

    struct Compact<'a>(&'a EntityId);

    impl Serialize for Compact<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(&self.0.as_uuid().simple())
        }
    }

    struct CompactId(EntityId);

    impl<'de> Deserialize<'de> for CompactId {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserializer.deserialize_str(IdVisitor).map(Self)
        }
    }

    struct IdVisitor;

    impl de::Visitor<'_> for IdVisitor {
        type Value = EntityId;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("an entity identifier, hyphenated or compact")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<EntityId, E> {
            value.parse().map_err(E::custom)
        }
    }
}

/// Large enemy rosters use five hexadecimal digits per vitality, enough for
/// the authored maximum of one million. Small messages keep the JSON array.
mod compact_vitality {
    use serde::{Deserialize, Deserializer, Serializer, de, ser};
    use std::fmt::Write as _;

    const DIGITS: usize = 5;
    const MAX: u32 = 1_000_000;

    pub(super) fn serialize<S: Serializer>(
        values: &[u32],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if values.len() <= 128 {
            return serializer.collect_seq(values);
        }
        let mut packed = String::with_capacity(values.len() * DIGITS);
        for value in values {
            if *value > MAX {
                return Err(ser::Error::custom(
                    "enemy vitality exceeds its authored limit",
                ));
            }
            write!(packed, "{value:05x}").map_err(ser::Error::custom)?;
        }
        serializer.serialize_str(&packed)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u32>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Array(Vec<u32>),
            Packed(String),
        }
        let values = match Wire::deserialize(deserializer)? {
            Wire::Array(values) => values,
            Wire::Packed(packed) => {
                if !packed.len().is_multiple_of(DIGITS)
                    || packed.len() / DIGITS > forge_gameplay::MAX_GAMEPLAY_ENTRIES
                    || !packed.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(de::Error::custom("invalid packed enemy vitality"));
                }
                packed
                    .as_bytes()
                    .as_chunks::<DIGITS>()
                    .0
                    .iter()
                    .map(|chunk| {
                        let text = std::str::from_utf8(chunk).map_err(de::Error::custom)?;
                        u32::from_str_radix(text, 16).map_err(de::Error::custom)
                    })
                    .collect::<Result<Vec<_>, D::Error>>()?
            }
        };
        if values.len() > forge_gameplay::MAX_GAMEPLAY_ENTRIES
            || values.iter().any(|value| *value > MAX)
        {
            return Err(de::Error::custom(
                "enemy vitality exceeds its authored limit",
            ));
        }
        Ok(values)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    tick: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    presence_revision: Option<u64>,
    players: Vec<Player>,
    /// The only list that grows with the authored object count, hence the
    /// compact per-id wire form.
    #[serde(with = "compact_ids")]
    taken: Vec<EntityId>,
    /// Present on admission and when durable combat state changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    combat: Option<CombatView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quests: Option<QuestStates>,
    /// The receiving seat's confirmed progression. Never another seat's totals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    progression: Option<ProgressionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    journal: Option<JournalStamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ProgressionView {
    experience: u32,
    rank: u32,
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

    fn code_at(&self, index: usize) -> Option<u8> {
        self.0.get(index).copied()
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
    /// Confirmed vitality in the admitted party's seat order.
    #[serde(default)]
    vitality: Vec<u32>,
    /// Enemies in the admitted module's authored actor order. Zero is inactive.
    #[serde(with = "compact_vitality")]
    enemy_vitality: Vec<u32>,
    /// First confirmed enemy threatening each seat when the threat rules are active.
    #[serde(default)]
    targets: Vec<Option<EntityId>>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    door: Option<DoorResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_door: Option<DoorIntent>,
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

/// Wire-only discriminant for the action behind `ActionResult`. It is not part
/// of the campaign save, so existing saves keep their schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DoorResult {
    object: EntityId,
    open: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    cancelled: bool,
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

    /// Stops the link after the frames already queued. Reports whether the last
    /// frame left the local transport before `deadline`; a lost network remains
    /// outside that guarantee.
    fn finish_notice(&mut self, deadline: Instant) -> bool {
        match self {
            Self::Tcp(link) => link.finish_notice(deadline),
            Self::Quic(link) => link.finish_notice(deadline),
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

    fn finish_notice(&mut self, deadline: Instant) -> bool {
        while self.sent < self.outgoing.len() {
            if self.flush().is_err() {
                return false;
            }
            if self.sent < self.outgoing.len() {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return false;
                }
                std::thread::sleep(remaining.min(Duration::from_millis(2)));
            }
        }
        self.socket.shutdown(std::net::Shutdown::Write).is_ok()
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
    fn optional_coop_features_preserve_campaign_identity_and_separate_wire_versions() {
        let legacy = Identity {
            version: CAMPAIGN_IDENTITY_VERSION,
            manifest: ContentHash::from_bytes([1; 32]),
            area: AreaId::deterministic("wire/area"),
            head: ContentHash::from_bytes([2; 32]),
            extended: false,
        };
        let extended = Identity {
            extended: true,
            ..legacy
        };
        assert_eq!(
            serde_json::to_vec(&legacy).unwrap(),
            serde_json::to_vec(&extended).unwrap()
        );
        assert_ne!(legacy.on_wire(2).version, extended.on_wire(2).version);
        assert_ne!(legacy.on_wire(8).version, extended.on_wire(8).version);
        assert_eq!(
            serde_json::from_slice::<Identity>(&serde_json::to_vec(&extended).unwrap()).unwrap(),
            extended
        );
    }

    #[test]
    fn legacy_door_and_player_packets_omit_new_optional_fields() {
        let player = Player {
            door: Some(DoorResult {
                object: EntityId::deterministic("legacy-door"),
                open: true,
                cancelled: false,
            }),
            ..Default::default()
        };
        let value = serde_json::to_value(player).unwrap();
        assert!(value.get("pending_door").is_none());
        assert!(value["door"].get("cancelled").is_none());
        let decoded: Player = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    }

    #[test]
    fn party_close_notices_stay_distinct_and_recognizable() {
        assert_eq!(PartyClose::Saved.reason(), PARTY_CLOSED_SAVED_REASON);
        assert_eq!(
            PartyClose::Unconfirmed.reason(),
            PARTY_CLOSED_UNCONFIRMED_REASON
        );
        assert_ne!(PARTY_CLOSED_SAVED_REASON, PARTY_CLOSED_UNCONFIRMED_REASON);
        assert_ne!(PARTY_CLOSED_SAVED_REASON, HOST_DISCONNECTED_REASON);
        assert_eq!(
            PartyClose::from_reason(PARTY_CLOSED_SAVED_REASON),
            Some(PartyClose::Saved)
        );
        assert_eq!(
            PartyClose::from_reason(PARTY_CLOSED_UNCONFIRMED_REASON),
            Some(PartyClose::Unconfirmed)
        );
        assert_eq!(PartyClose::from_reason(HOST_DISCONNECTED_REASON), None);
        assert_eq!(PartyClose::from_reason(""), None);
        assert!(CLOSE_NOTICE_DEADLINE <= Duration::from_secs(2));
    }

    #[test]
    fn tcp_final_notice_is_flushed_before_the_write_side_closes() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (socket, _) = listener.accept().unwrap();
        let mut link = TcpLink::new(socket).unwrap();
        link.queue(b"closed").unwrap();
        assert!(link.finish_notice(Instant::now() + Duration::from_secs(1)));
        peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut notice = String::new();
        peer.read_to_string(&mut notice).unwrap();
        assert_eq!(notice, "closed\n");
    }

    #[test]
    fn door_states_round_trip_in_authored_order() {
        let states = DoorStates::from_states([true, false, true, false, true].into_iter());
        assert_eq!(
            states.clone().into_states(),
            Some(vec![true, false, true, false, true])
        );
        assert_eq!(DoorStates(vec![0, 1, 2]).into_states(), None);
        assert_eq!(DoorStates(vec![2]).into_states(), None);
    }

    #[test]
    fn complete_door_state_message_fits_one_wire_frame() {
        let message = Response::Doors {
            revision: u64::MAX,
            states: DoorStates::from_states(std::iter::repeat_n(true, MAX_GAMEPLAY_ENTRIES)),
        };
        assert!(serde_json::to_vec(&message).unwrap().len() < LIMIT);
    }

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
            door: Some(DoorResult {
                object: id,
                open: false,
                cancelled: false,
            }),
            pending_door: None,
        };
        for count in [2, 4, forge_gameplay::MAX_COOPERATIVE_PLAYERS] {
            let snapshot = Response::Snapshot(Snapshot {
                tick: u64::MAX,
                presence_revision: Some(u64::MAX),
                players: vec![player; count],
                taken: vec![id; 128],
                combat: Some(CombatView {
                    stamina: vec![u32::MAX; count],
                    vitality: vec![u32::MAX; count],
                    enemy_vitality: vec![1_000_000; MAX_GAMEPLAY_ENTRIES - count],
                    targets: vec![Some(id); count],
                }),
                quests: Some(QuestStates::from_statuses(std::iter::repeat_n(
                    QuestStatus::Completed,
                    MAX_GAMEPLAY_ENTRIES,
                ))),
                progression: Some(ProgressionView {
                    experience: u32::MAX,
                    rank: u32::MAX,
                }),
                journal: Some(JournalStamp {
                    revision: u64::MAX,
                    total: u32::MAX,
                }),
            });
            let frame = serde_json::to_vec(&snapshot).unwrap();
            assert!(frame.len() < LIMIT, "{count} seats: {} bytes", frame.len());
            let Response::Snapshot(decoded) = serde_json::from_slice(&frame).unwrap() else {
                panic!("expected a snapshot");
            };
            assert_eq!(decoded.players.len(), count);
            assert_eq!(decoded.taken, vec![id; 128]);
            assert_eq!(
                decoded.combat.unwrap().enemy_vitality,
                vec![1_000_000; MAX_GAMEPLAY_ENTRIES - count]
            );
        }
    }

    #[test]
    fn taken_ids_use_the_compact_wire_form_and_round_trip() {
        let id = EntityId::deterministic("compact-wire");
        let message = Response::Snapshot(Snapshot {
            tick: 1,
            presence_revision: None,
            players: vec![Player::default(); 2],
            taken: vec![id; 65],
            combat: None,
            quests: None,
            progression: None,
            journal: None,
        });
        let frame = serde_json::to_vec(&message).unwrap();
        let text = std::str::from_utf8(&frame).unwrap();
        let compact = id.as_uuid().simple().to_string();
        assert!(text.contains(&format!("\"{compact}\"")));
        assert!(!text.contains(&id.to_string()));
        let Response::Snapshot(decoded) = serde_json::from_slice(&frame).unwrap() else {
            panic!("expected a snapshot");
        };
        assert_eq!(decoded.taken, vec![id; 65]);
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
            door: None,
            pending_door: None,
        };
        let mut snapshot = Snapshot {
            tick: 10,
            presence_revision: Some(3),
            players: vec![player; 2],
            taken: vec![EntityId::deterministic("durable-pickup")],
            combat: None,
            quests: None,
            progression: None,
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
