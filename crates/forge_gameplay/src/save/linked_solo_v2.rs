//! Versioned, bounded two-way solo passage. V1 is intentionally separate.
use super::{
    GameSave, MAX_SAVE_BYTES, SaveKind,
    linked_solo::{Rules, Scope},
};
#[cfg(not(target_arch = "wasm32"))]
pub use crate::native_storage::linked::StorageV2;
use crate::{
    CampaignInventoryTransfer, CampaignProgressionTransfer, GameSession, GameplayError, ObjectKind,
};
use forge_core::{AreaId, CommandId, ContentHash, EntityId, bytes_sha256, canonical_json_bytes};
use serde::{Deserialize, Serialize};
use serde_json::Value;

type Result<T> = std::result::Result<T, GameplayError>;
pub(crate) const SCHEMA: &str = "forge.solo-linked-roundtrip";
pub(crate) const VERSION: u32 = 2;
const MAX_PASSAGES: usize = 64;
fn bad(reason: &str) -> GameplayError {
    GameplayError::IncompatibleSave(reason.into())
}
fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let bytes =
        canonical_json_bytes(value).map_err(|error| GameplayError::Codec(error.to_string()))?;
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(bad("roundtrip checkpoint exceeds 4 MiB"));
    }
    Ok(bytes)
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(bad("roundtrip checkpoint exceeds 4 MiB"));
    }
    serde_json::from_slice(bytes).map_err(|error| GameplayError::Codec(error.to_string()))
}

/// Destination pose carried by a verified passage. Units match the module contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArrivalV2 {
    pub position_mm: [i32; 3],
    pub facing_millidegrees: i32,
}

/// The two pinned documents and explicitly authored reverse door.
#[derive(Clone, Debug)]
pub struct RulesV2 {
    pub forward: Rules,
    pub return_door: EntityId,
    pub return_required_quest: Option<EntityId>,
    /// Arrival at target for the forward edge, then at entry for the return edge.
    pub arrivals: [Option<ArrivalV2>; 2],
}

/// A request is tied to the exact prior checkpoint and its resident area.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrossV2 {
    pub id: CommandId,
    pub owner: Scope,
    pub return_door: EntityId,
    pub origin: AreaId,
    pub expected: ContentHash,
    pub passage: u64,
    pub after_action: u64,
}
impl CrossV2 {
    fn identity(&self) -> Result<CommandId> {
        #[derive(Serialize)]
        struct Material<'a> {
            domain: &'static str,
            version: u32,
            owner: &'a Scope,
            return_door: EntityId,
            origin: AreaId,
            expected: ContentHash,
            passage: u64,
            after_action: u64,
        }
        Ok(CommandId::deterministic(encode(&Material {
            domain: "forge.solo-roundtrip.passage",
            version: VERSION,
            owner: &self.owner,
            return_door: self.return_door,
            origin: self.origin,
            expected: self.expected,
            passage: self.passage,
            after_action: self.after_action,
        })?))
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiptV2 {
    command: CrossV2,
    /// Only the active zone changes between passages; the idle zone is reconstructed.
    before_live: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before_facing_millidegrees: Option<i32>,
    transfer: Option<CampaignInventoryTransfer>,
    progression: Option<CampaignProgressionTransfer>,
}
fn no_arrivals(arrivals: &[Option<ArrivalV2>; 2]) -> bool {
    arrivals.iter().all(Option::is_none)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameV2 {
    schema: String,
    version: u32,
    owner: Scope,
    return_door: EntityId,
    #[serde(default, skip_serializing_if = "no_arrivals")]
    arrivals: [Option<ArrivalV2>; 2],
    resident: AreaId,
    zones: [Value; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    facing_millidegrees: Option<i32>,
    history: Vec<ReceiptV2>,
}
#[derive(Clone)]
pub struct PairV2 {
    entry: GameSession,
    target: GameSession,
    resident: AreaId,
    facing_millidegrees: Option<i32>,
}
impl PairV2 {
    #[must_use]
    pub fn resident(&self) -> &GameSession {
        if self.resident == self.entry.document.area_id {
            &self.entry
        } else {
            &self.target
        }
    }
    #[must_use]
    pub fn scenes(&self) -> (&GameSession, &GameSession) {
        (&self.entry, &self.target)
    }
}
pub enum DecisionV2 {
    Commit(Vec<u8>),
    Duplicate,
}

impl RulesV2 {
    pub(crate) fn check(&self) -> Result<()> {
        self.forward.check()?;
        if self.arrivals.iter().flatten().any(|arrival| {
            arrival
                .position_mm
                .iter()
                .any(|v| v.unsigned_abs() > 1_000_000_000)
                || arrival.facing_millidegrees.unsigned_abs() > 360_000
        }) {
            return Err(bad("invalid arrival pose"));
        }
        if self
            .return_required_quest
            .is_some_and(|quest| self.forward.to.quest(quest).is_none())
        {
            return Err(bad("invalid reverse quest"));
        }
        if !matches!(
            self.forward
                .to
                .object(self.return_door)
                .map(|object| &object.kind),
            Some(ObjectKind::Door { .. })
        ) {
            return Err(bad("invalid reverse door"));
        }
        Ok(())
    }
    fn zone_value(session: &GameSession) -> Result<Value> {
        let bytes = session.save_for(SaveKind::LinkedSolo)?;
        let value: Value = decode(&bytes)?;
        Ok(value)
    }
    fn values(pair: &PairV2) -> Result<[Value; 2]> {
        Ok([
            Self::zone_value(&pair.entry)?,
            Self::zone_value(&pair.target)?,
        ])
    }
    fn zones(
        &self,
        values: &[Value; 2],
        resident: AreaId,
        facing_millidegrees: Option<i32>,
    ) -> Result<PairV2> {
        if facing_millidegrees.is_some_and(|angle| angle.unsigned_abs() > 360_000) {
            return Err(bad("invalid saved facing"));
        }
        let rules = &self.forward;
        if resident != rules.scope.entry && resident != rules.scope.target {
            return Err(bad("invalid resident"));
        }
        let load = |document: &crate::GameplayDocument, hash, value: &Value| {
            let bytes = encode(value)?;
            let _: GameSave = decode(&bytes)?;
            GameSession::resume_for(document.clone(), hash, &bytes, false, SaveKind::LinkedSolo)
        };
        Ok(PairV2 {
            entry: load(&rules.from, rules.scope.entry_head, &values[0])?,
            target: load(&rules.to, rules.scope.target_head, &values[1])?,
            resident,
            facing_millidegrees,
        })
    }
    fn frame(&self, pair: &PairV2, history: Vec<ReceiptV2>) -> Result<FrameV2> {
        Ok(FrameV2 {
            schema: SCHEMA.into(),
            version: VERSION,
            owner: self.forward.scope.clone(),
            return_door: self.return_door,
            arrivals: self.arrivals,
            resident: pair.resident,
            zones: Self::values(pair)?,
            facing_millidegrees: pair.facing_millidegrees,
            history,
        })
    }
    /// A new V2 slot starts independently; old V1 bytes are never upgraded here.
    pub fn checkpoint(&self, entry: GameSession) -> Result<Vec<u8>> {
        self.check()?;
        if entry.document != self.forward.from || entry.source_hash != self.forward.scope.entry_head
        {
            return Err(bad("wrong entry session"));
        }
        let pair = PairV2 {
            entry,
            target: GameSession::new(self.forward.to.clone(), self.forward.scope.target_head)?,
            resident: self.forward.scope.entry,
            facing_millidegrees: None,
        };
        let bytes = encode(&self.frame(&pair, Vec::new())?)?;
        self.read(&bytes)?;
        Ok(bytes)
    }
    fn guard(&self, pair: &PairV2) -> Result<()> {
        let (source, target, door) = if pair.resident == self.forward.scope.entry {
            (&pair.entry, &pair.target, self.forward.scope.door)
        } else {
            (&pair.target, &pair.entry, self.return_door)
        };
        let required = if pair.resident == self.forward.scope.entry {
            self.forward.required_quest
        } else {
            self.return_required_quest
        };
        if required.is_some_and(|quest| {
            source.quest_status_for(source.document.player, quest)
                != Some(crate::QuestStatus::Completed)
        }) {
            return Err(bad("required source quest is not completed"));
        }
        let hero = &source.state.actors[&source.document.player];
        let arrival = &target.state.actors[&target.document.player];
        let door = source
            .state
            .objects
            .get(&door)
            .ok_or_else(|| bad("door absent"))?;
        if !hero.active
            || hero.vitality == 0
            || !arrival.active
            || arrival.vitality == 0
            || !door.open
            || door.destroyed
            || door.consumed
            || door.in_motion
            || source.state.cinematic.is_some()
        {
            return Err(bad("actor or door unavailable"));
        }
        GameSession::within(
            &source.state,
            source.document.player,
            door.position,
            source.document.profile.interaction_range_m,
        )
    }
    fn advance(previous: &GameSession, next: &GameSession) -> bool {
        next.document == previous.document
            && next.source_hash == previous.source_hash
            && next.state.tick >= previous.state.tick
            && next.state.receipts.starts_with(&previous.state.receipts)
            && next.state.inventory_transfers == previous.state.inventory_transfers
            && next.state.progression_transfers == previous.state.progression_transfers
            && previous
                .state
                .contacts
                .iter()
                .all(|(id, receipt)| next.state.contacts.get(id) == Some(receipt))
    }
    fn place_arrival(&self, pair: &mut PairV2) -> Result<()> {
        let (index, target) = if pair.resident == self.forward.scope.entry {
            (0, &mut pair.target)
        } else {
            (1, &mut pair.entry)
        };
        pair.facing_millidegrees = self.arrivals[index].map(|arrival| arrival.facing_millidegrees);
        if let Some(arrival) = self.arrivals[index] {
            #[allow(clippy::cast_precision_loss)]
            let [x, y, z] = arrival.position_mm.map(|v| v as f32 / 1000.0);
            let player = target.document.player;
            target
                .state
                .actors
                .get_mut(&player)
                .ok_or_else(|| bad("arrival player absent"))?
                .position = forge_core::Vec3::new(x, y, z);
        }
        Ok(())
    }

    /// Reconstruct the exact inactive scene and candidate pose without changing the save.
    pub fn arrival_candidate(&self, bytes: &[u8]) -> Result<GameSession> {
        let mut pair = self.read(bytes)?;
        self.place_arrival(&mut pair)?;
        Ok(if pair.resident == self.forward.scope.entry {
            pair.target
        } else {
            pair.entry
        })
    }

    fn step(
        &self,
        pair: &mut PairV2,
        command: &CrossV2,
    ) -> Result<(
        Option<CampaignInventoryTransfer>,
        Option<CampaignProgressionTransfer>,
    )> {
        self.guard(pair)?;
        self.place_arrival(pair)?;
        let (source, target) = if pair.resident == self.forward.scope.entry {
            (&mut pair.entry, &mut pair.target)
        } else {
            (&mut pair.target, &mut pair.entry)
        };
        let from = source.document.player;
        let to = target.document.player;
        let transfer = source.carry_linked_solo_v2(target, command.passage)?;
        let progression =
            source.carry_campaign_progression_to(target, from, to, command.passage)?;
        pair.resident = if pair.resident == self.forward.scope.entry {
            self.forward.scope.target
        } else {
            self.forward.scope.entry
        };
        Ok((transfer, progression))
    }
    /// Verify the full bounded history before exposing the current resident.
    pub fn read(&self, bytes: &[u8]) -> Result<PairV2> {
        self.check()?;
        let frame: FrameV2 = decode(bytes)?;
        if frame.schema != SCHEMA
            || frame.version != VERSION
            || frame.owner != self.forward.scope
            || frame.return_door != self.return_door
            || frame.arrivals != self.arrivals
            || frame.history.len() > MAX_PASSAGES
            || encode(&frame)? != bytes
        {
            return Err(bad("invalid roundtrip checkpoint"));
        }
        let mut previous: Option<PairV2> = None;
        let mut prefix = Vec::new();
        for (index, receipt) in frame.history.iter().enumerate() {
            // The dormant zone is exactly the previous post-transition snapshot.
            // Store only the changed resident snapshot and rebuild the pair here.
            let values = if let Some(prior) = &previous {
                if prior.resident != receipt.command.origin {
                    return Err(bad("roundtrip history is not contiguous"));
                }
                let mut values = Self::values(prior)?;
                let active = usize::from(prior.resident == self.forward.scope.target);
                values[active] = receipt.before_live.clone();
                values
            } else {
                if receipt.command.origin != self.forward.scope.entry {
                    return Err(bad("invalid initial resident"));
                }
                let fresh =
                    GameSession::new(self.forward.to.clone(), self.forward.scope.target_head)?;
                [receipt.before_live.clone(), Self::zone_value(&fresh)?]
            };
            let mut pair = self.zones(
                &values,
                receipt.command.origin,
                receipt.before_facing_millidegrees,
            )?;
            if let Some(prior) = &previous {
                if !Self::advance(prior.resident(), pair.resident()) {
                    return Err(bad("roundtrip history is not contiguous"));
                }
            } else if !pair.entry.state.inventory_transfers.is_empty()
                || !pair.entry.state.progression_transfers.is_empty()
            {
                return Err(bad("invalid initial snapshots"));
            }
            let before_frame = self.frame(&pair, prefix.clone())?;
            let c = &receipt.command;
            if c.owner != self.forward.scope
                || c.return_door != self.return_door
                || c.origin != pair.resident
                || c.expected != bytes_sha256(&encode(&before_frame)?)
                || c.passage
                    != (u64::try_from(index).map_err(|_| bad("passage index overflow"))? + 1)
                || c.after_action != pair.resident().state.sequence
                || c.id != c.identity()?
            {
                return Err(bad("roundtrip passage does not match checkpoint"));
            }
            let (transfer, progression) = self.step(&mut pair, c)?;
            if transfer != receipt.transfer || progression != receipt.progression {
                return Err(bad("roundtrip transfer replay differs"));
            }
            prefix.push(receipt.clone());
            previous = Some(pair);
        }
        let current = self.zones(&frame.zones, frame.resident, frame.facing_millidegrees)?;
        if let Some(prior) = previous {
            let (prior_live, prior_idle, current_live, current_idle) =
                if prior.resident == self.forward.scope.entry {
                    (&prior.entry, &prior.target, &current.entry, &current.target)
                } else {
                    (&prior.target, &prior.entry, &current.target, &current.entry)
                };
            if prior.resident != current.resident
                || !Self::advance(prior_live, current_live)
                || Self::zone_value(prior_idle)? != Self::zone_value(current_idle)?
            {
                return Err(bad("resident differs from the passage history"));
            }
        } else {
            let fresh = GameSession::new(self.forward.to.clone(), self.forward.scope.target_head)?;
            if current.resident != self.forward.scope.entry
                || current.target.state != fresh.state
                || !current.entry.state.inventory_transfers.is_empty()
                || !current.entry.state.progression_transfers.is_empty()
            {
                return Err(bad("invalid initial checkpoint"));
            }
        }
        if Self::values(&current)? != frame.zones {
            return Err(bad("noncanonical roundtrip zones"));
        }
        Ok(current)
    }
    /// Restore the admitted or last-saved heading after verifying the checkpoint.
    pub fn arrival_facing_degrees(&self, bytes: &[u8]) -> Result<Option<f32>> {
        let pair = self.read(bytes)?;
        #[allow(clippy::cast_precision_loss)]
        Ok(pair.facing_millidegrees.map(|angle| angle as f32 / 1000.0))
    }

    pub fn checkpoint_live(&self, previous: &[u8], live: GameSession) -> Result<Vec<u8>> {
        self.checkpoint_live_with_facing(previous, live, None)
    }

    /// Capture the player's current camera heading together with the live state.
    pub fn checkpoint_live_with_facing(
        &self,
        previous: &[u8],
        live: GameSession,
        facing: Option<i32>,
    ) -> Result<Vec<u8>> {
        if facing.is_some_and(|angle| angle.unsigned_abs() > 360_000) {
            return Err(bad("invalid saved facing"));
        }
        let mut pair = self.read(previous)?;
        if facing.is_some() {
            pair.facing_millidegrees = facing;
        }
        let prior = pair.resident();
        if !Self::advance(prior, &live) {
            return Err(bad("stale or foreign resident"));
        }
        if pair.resident == self.forward.scope.entry {
            pair.entry = live;
        } else {
            pair.target = live;
        }
        let frame: FrameV2 = decode(previous)?;
        let bytes = encode(&self.frame(&pair, frame.history)?)?;
        self.read(&bytes)?;
        Ok(bytes)
    }
    pub fn prepare(&self, bytes: &[u8]) -> Result<CrossV2> {
        let pair = self.read(bytes)?;
        self.guard(&pair)?;
        let frame: FrameV2 = decode(bytes)?;
        if frame.history.len() >= MAX_PASSAGES {
            return Err(bad("roundtrip passage quota reached"));
        }
        let mut c = CrossV2 {
            id: CommandId::deterministic("roundtrip-placeholder"),
            owner: self.forward.scope.clone(),
            return_door: self.return_door,
            origin: pair.resident,
            expected: bytes_sha256(bytes),
            passage: u64::try_from(frame.history.len())
                .map_err(|_| bad("passage index overflow"))?
                + 1,
            after_action: pair.resident().state.sequence,
        };
        c.id = c.identity()?;
        Ok(c)
    }
    pub fn plan(
        &self,
        bytes: &[u8],
        command: &CrossV2,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<()>,
    ) -> Result<DecisionV2> {
        let mut pair = self.read(bytes)?;
        let mut frame: FrameV2 = decode(bytes)?;
        if let Some(last) = frame.history.last()
            && last.command.id == command.id
        {
            return if &last.command == command {
                Ok(DecisionV2::Duplicate)
            } else {
                Err(bad("reused passage identity"))
            };
        }
        if *command != self.prepare(bytes)? {
            return Err(bad("stale or foreign passage"));
        }
        let mut preview = pair.clone();
        self.place_arrival(&mut preview)?;
        let (source, target) = if preview.resident == self.forward.scope.entry {
            (&preview.entry, &preview.target)
        } else {
            (&preview.target, &preview.entry)
        };
        admit(source, target)?;
        let before_live = Self::zone_value(pair.resident())?;
        let before_facing_millidegrees = pair.facing_millidegrees;
        let (transfer, progression) = self.step(&mut pair, command)?;
        frame.history.push(ReceiptV2 {
            command: command.clone(),
            before_live,
            before_facing_millidegrees,
            transfer,
            progression,
        });
        let next = encode(&self.frame(&pair, frame.history)?)?;
        self.read(&next)?;
        Ok(DecisionV2::Commit(next))
    }
}
