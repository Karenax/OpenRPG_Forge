//! A single solo slot: two zones, one authored outgoing edge, no implicit return.
//! A resident is the only scene allowed to take input. The dormant snapshot stays local.
use super::{GameSave, MAX_SAVE_BYTES, SaveKind};
#[cfg(not(target_arch = "wasm32"))]
pub use crate::native_storage::linked::{Storage, is_linked_slot};
use crate::{
    CampaignInventoryTransfer, CampaignProgressionTransfer, GameSession, GameplayDocument,
    GameplayError, ObjectKind,
};
use forge_core::{
    AreaId, CommandId, ContentHash, EntityId, ModuleId, bytes_sha256, canonical_json_bytes,
};
use serde::{Deserialize, Serialize};
type Result<T> = std::result::Result<T, GameplayError>;
pub(crate) const SCHEMA: &str = "forge.solo-linked";
// This product contract commits to the installed transport manifest and both
// pinned archives, not the experimental package identity. Never migrate implicitly.
pub(crate) const VERSION: u32 = 1;
fn bad(msg: &str) -> GameplayError {
    GameplayError::IncompatibleSave(msg.into())
}
fn encode<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    let b = canonical_json_bytes(v).map_err(|e| GameplayError::Codec(e.to_string()))?;
    if b.len() > MAX_SAVE_BYTES {
        return Err(bad("linked checkpoint exceeds 4 MiB"));
    }
    Ok(b)
}
fn decode<T: serde::de::DeserializeOwned>(b: &[u8]) -> Result<T> {
    if b.len() > MAX_SAVE_BYTES {
        return Err(bad("linked checkpoint exceeds 4 MiB"));
    }
    serde_json::from_slice(b).map_err(|e| GameplayError::Codec(e.to_string()))
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub game: String,
    pub profile: String,
    pub campaign: String,
    pub module: ModuleId,
    /// Digest of the admitted transport manifest, NOT of the outer package file.
    pub package_manifest_sha256: ContentHash,
    pub entry_archive_sha256: ContentHash,
    pub target_archive_sha256: ContentHash,
    pub entry: AreaId,
    pub door: EntityId,
    pub target: AreaId,
    pub entry_head: ContentHash,
    pub target_head: ContentHash,
}
/// Supplied by trusted runtime, NOT read from the campaign document.
#[derive(Clone, Debug)]
pub struct Rules {
    pub scope: Scope,
    pub from: GameplayDocument,
    pub to: GameplayDocument,
    /// Trusted source-side prerequisite bound by the package manifest revision.
    pub required_quest: Option<EntityId>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Cross {
    pub id: CommandId,
    pub scope: Scope,
    pub actor: EntityId,
    pub expected: ContentHash,
    pub after_action: u64,
    pub passage: u64,
}

impl Cross {
    // Bind identity, route, both document heads, pre-passage bytes and both counters.
    // The destination is necessarily pristine; its later local actions must NOT re-key retries.
    // Canonical structure, not separator-joined strings. This is not a signature.
    fn key(
        scope: &Scope,
        actor: EntityId,
        expected: ContentHash,
        after_action: u64,
        passage: u64,
    ) -> Result<CommandId> {
        #[derive(Serialize)]
        struct Material<'a> {
            domain: &'static str,
            version: u32,
            scope: &'a Scope,
            actor: EntityId,
            expected: ContentHash,
            after_action: u64,
            passage: u64,
        }
        let material = Material {
            domain: "forge.solo-linked.passage",
            version: VERSION,
            scope,
            actor,
            expected,
            after_action,
            passage,
        };
        Ok(CommandId::deterministic(encode(&material)?))
    }

    fn verify_key(&self) -> Result<()> {
        let key = Self::key(
            &self.scope,
            self.actor,
            self.expected,
            self.after_action,
            self.passage,
        )?;
        if self.id != key {
            return Err(bad("solo passage key mismatch"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    command: Cross,
    transfer: Option<CampaignInventoryTransfer>,
    /// Campaign experience carried by the same passage. Absent keeps every
    /// previous receipt byte-for-byte identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    progression: Option<CampaignProgressionTransfer>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    schema: String,
    version: u32,
    owner: Scope,
    resident: AreaId,
    zones: [GameSave; 2],
    receipt: Option<Receipt>,
}
#[derive(Clone)]
pub struct Pair {
    entry: GameSession,
    target: GameSession,
    receipt: Option<Receipt>,
}
pub enum Decision {
    /// Compare-and-save only against Cross.expected, then replace the live scene.
    Commit(Vec<u8>),
    /// Already present. No second write, actor move or new physics check.
    Duplicate,
}
impl Rules {
    pub(crate) fn check(&self) -> Result<()> {
        self.from.validate()?;
        self.to.validate()?;
        if self.from.player_standing_height_m().to_bits()
            != self.to.player_standing_height_m().to_bits()
        {
            return Err(bad("player height differs between linked zones"));
        }
        let s = &self.scope;
        if [&s.game, &s.profile, &s.campaign]
            .iter()
            .any(|id| id.trim().is_empty() || id.len() > 1024 || id.chars().any(char::is_control))
            || [
                s.package_manifest_sha256,
                s.entry_archive_sha256,
                s.target_archive_sha256,
                s.entry_head,
                s.target_head,
            ]
            .contains(&ContentHash::from_bytes([0; 32]))
            || self.from.module_id != s.module
            || self.to.module_id != s.module
            || self.from.area_id != s.entry
            || self.to.area_id != s.target
            || s.entry == s.target
            || self
                .required_quest
                .is_some_and(|quest| self.from.quest(quest).is_none())
            || !matches!(
                self.from.object(s.door).map(|d| &d.kind),
                Some(ObjectKind::Door { .. })
            )
        {
            return Err(bad("invalid solo route, owner or documents"));
        }
        Ok(())
    }
    /// Input is the validated, currently controlled entry session. Do not select storage by target.
    pub fn checkpoint(&self, entry: GameSession) -> Result<Vec<u8>> {
        self.check()?;
        if entry.document != self.from || entry.source_hash != self.scope.entry_head {
            return Err(bad("wrong entry session"));
        }
        let p = Pair {
            entry,
            target: GameSession::new(self.to.clone(), self.scope.target_head)?,
            receipt: None,
        };
        let b = p.pack(self)?;
        self.read(&b)?;
        Ok(b)
    }
    /// Only advance the live resident. Neither a stale snapshot nor a fresh
    /// session from the other scene can discard committed actions or a passage.
    pub fn checkpoint_live(&self, previous: &[u8], live: GameSession) -> Result<Vec<u8>> {
        let mut pair = self.read(previous)?;
        let prior = pair.resident();
        if live.document != prior.document
            || live.source_hash != prior.source_hash
            || live.state.tick < prior.state.tick
            || !live.state.receipts.starts_with(&prior.state.receipts)
            || live.state.inventory_transfers != prior.state.inventory_transfers
            || live.state.progression_transfers != prior.state.progression_transfers
            || prior
                .state
                .contacts
                .iter()
                .any(|(id, r)| live.state.contacts.get(id) != Some(r))
        {
            return Err(bad("stale or foreign resident"));
        }
        if pair.receipt.is_some() {
            pair.target = live;
        } else {
            pair.entry = live;
        }
        let next = pair.pack(self)?;
        self.read(&next)?;
        Ok(next)
    }

    /// Check all domain invariants before exposing either zone.
    pub fn read(&self, b: &[u8]) -> Result<Pair> {
        self.check()?;
        let frame: Frame = decode(b)?;
        if frame.schema != SCHEMA || frame.version != VERSION {
            return Err(bad("unsupported solo checkpoint schema or version"));
        }
        if frame.owner != self.scope
            || frame.resident
                != if frame.receipt.is_some() {
                    self.scope.target
                } else {
                    self.scope.entry
                }
            || encode(&frame)? != b
        {
            return Err(bad("solo checkpoint owner/residence/canonical form"));
        }
        let zone = |doc: &GameplayDocument, head, save: &GameSave| {
            GameSession::resume_for(
                doc.clone(),
                head,
                &encode(save)?,
                false,
                SaveKind::LinkedSolo,
            )
        };
        let pair = Pair {
            entry: zone(&self.from, self.scope.entry_head, &frame.zones[0])?,
            target: zone(&self.to, self.scope.target_head, &frame.zones[1])?,
            receipt: frame.receipt,
        };
        pair.entry.validate_linked_inventory_ledger()?;
        pair.target.validate_linked_inventory_ledger()?;
        if pair.pack(self)? != b {
            return Err(bad("not a restorable checkpoint"));
        }
        pair.verify(self)?;
        Ok(pair)
    }
    fn local_guard(&self, p: &Pair) -> Result<()> {
        if self.required_quest.is_some_and(|quest| {
            p.entry.quest_status_for(self.from.player, quest) != Some(crate::QuestStatus::Completed)
        }) {
            return Err(bad("required source quest is not completed"));
        }
        let hero = &p.entry.state.actors[&self.from.player];
        let arrival = &p.target.state.actors[&self.to.player];
        let door = &p.entry.state.objects[&self.scope.door];
        if !hero.active
            || hero.vitality == 0
            || !arrival.active
            || arrival.vitality == 0
            || !door.open
            || door.destroyed
            || door.consumed
            || door.in_motion
            || p.entry.state.cinematic.is_some()
        {
            return Err(bad("actor or door unavailable"));
        }
        GameSession::within(
            &p.entry.state,
            self.from.player,
            door.position,
            self.from.profile.interaction_range_m,
        )
    }
    /// Issue only from the validated origin snapshot, never from untrusted client fields.
    /// On retry retain the original request or recover it from a fully verified receipt.
    pub fn prepare(&self, b: &[u8]) -> Result<Cross> {
        let pair = self.read(b)?;
        if pair.receipt.is_some() {
            return Err(bad("no outgoing edge from resident"));
        }
        self.local_guard(&pair)?;
        let actor = self.from.player;
        let expected = bytes_sha256(b);
        let after_action = pair.entry.state.sequence;
        let passage = 1;
        Ok(Cross {
            id: Cross::key(&self.scope, actor, expected, after_action, passage)?,
            scope: self.scope.clone(),
            actor,
            expected,
            after_action,
            passage,
        })
    }

    /// The caller owns the physical checks. Plan never changes either
    /// session on refusal, and a verified replay does not rerun admission.
    pub fn plan(
        &self,
        b: &[u8],
        cmd: &Cross,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<()>,
    ) -> Result<Decision> {
        let mut p = self.read(b)?;
        cmd.verify_key()?;
        // A genuine replay refers to the pre-passage revision, not the current one.
        if let Some(record) = &p.receipt {
            if record.command.id == cmd.id {
                return if &record.command == cmd {
                    Ok(Decision::Duplicate)
                } else {
                    Err(bad("passage key reused with changed request"))
                };
            }
            return Err(bad("no outgoing edge from resident"));
        }
        if cmd.scope != self.scope
            || cmd.actor != self.from.player
            || cmd.after_action != p.entry.state.sequence
            || cmd.passage != 1
            || cmd.expected != bytes_sha256(b)
        {
            return Err(bad("stale or foreign passage"));
        }
        self.local_guard(&p)?;
        // Authority checks external facts (e.g. geometry and readiness) against THESE snapshots.
        admit(&p.entry, &p.target)?;
        let transfer = p.entry.carry_linked_solo(&mut p.target)?;
        // The residence zone owns the total. A gained total transfers even when
        // the destination has no simulation rules; a zero gain stays a no-op.
        let progression = p.entry.carry_campaign_progression_to(
            &mut p.target,
            self.from.player,
            self.to.player,
            1,
        )?;
        p.receipt = Some(Receipt {
            command: cmd.clone(),
            transfer,
            progression,
        });
        let next = p.pack(self)?;
        self.read(&next)?;
        Ok(Decision::Commit(next))
    }
}
impl Pair {
    #[must_use]
    pub fn recorded_command(&self) -> Option<&Cross> {
        self.receipt.as_ref().map(|r| &r.command)
    }

    #[must_use]
    pub fn scenes(&self) -> (&GameSession, &GameSession) {
        (&self.entry, &self.target)
    }
    #[must_use]
    pub fn resident(&self) -> &GameSession {
        if self.receipt.is_some() {
            &self.target
        } else {
            &self.entry
        }
    }
    fn pack(&self, r: &Rules) -> Result<Vec<u8>> {
        let inner = |z: &GameSession| decode::<GameSave>(&z.save_for(SaveKind::LinkedSolo)?);
        encode(&Frame {
            schema: SCHEMA.into(),
            version: VERSION,
            owner: r.scope.clone(),
            resident: self.resident().document.area_id,
            zones: [inner(&self.entry)?, inner(&self.target)?],
            receipt: self.receipt.clone(),
        })
    }
    fn verify(&self, r: &Rules) -> Result<()> {
        let fresh = GameSession::new(r.to.clone(), r.scope.target_head)?;
        let Some(receipt) = &self.receipt else {
            if !self.entry.state.inventory_transfers.is_empty()
                || !self.entry.state.progression_transfers.is_empty()
                || self.target.state != fresh.state
            {
                return Err(bad("pre-passage snapshots disagree"));
            }
            return Ok(());
        };
        let c = &receipt.command;
        c.verify_key()?;
        if c.scope != r.scope
            || c.actor != r.from.player
            || c.after_action != self.entry.state.sequence
            || c.passage != 1
        {
            return Err(bad("passage and entry disagree"));
        }
        for (z, after) in [(&self.entry, c.after_action), (&self.target, 0)] {
            match (z.state.inventory_transfers.as_slice(), &receipt.transfer) {
                ([], None) => (),
                ([a], Some(t)) if a.after_action == after && &a.transfer == t => (),
                _ => return Err(bad("unpaired or misplaced transfer")),
            }
        }
        for z in [&self.entry, &self.target] {
            let mut recorded = z.campaign_progression_transfers();
            match (recorded.next(), recorded.next(), &receipt.progression) {
                (None, None, None) => (),
                (Some(a), None, Some(t)) if a == t => (),
                _ => return Err(bad("unpaired or misplaced progression transfer")),
            }
        }
        // Recreate the prior revision. Destination was necessarily pristine and entry was frozen.
        // Recompute the entire compatible move, even for empty bags with no transfer receipt.
        let mut initial = Pair {
            entry: self.entry.clone(),
            target: fresh,
            receipt: None,
        };
        if let Some(t) = &receipt.transfer {
            initial.entry.state.inventory_transfers.clear();
            let a = initial
                .entry
                .state
                .actors
                .get_mut(&c.actor)
                .ok_or_else(|| bad("actor absent"))?;
            for (&item, &qty) in &t.items {
                let v = a.inventory.entry(item).or_default();
                *v = v.checked_add(qty).ok_or_else(|| bad("quantity overflow"))?;
            }
        }
        if let Some(t) = &receipt.progression {
            initial.entry.state.progression_transfers.clear();
            let a = initial
                .entry
                .state
                .actors
                .get_mut(&c.actor)
                .ok_or_else(|| bad("actor absent"))?;
            a.experience = a
                .experience
                .checked_add(t.experience)
                .ok_or_else(|| bad("experience overflow"))?;
        }
        r.local_guard(&initial)?;
        // Older passages never carried campaign experience: their receipt has
        // no progression record, so replay must leave the entry total in place.
        if bytes_sha256(&initial.pack(r)?) != c.expected
            || initial.entry.carry_linked_solo(&mut initial.target)? != receipt.transfer
            || receipt.progression.is_some()
                && initial.entry.carry_campaign_progression_to(
                    &mut initial.target,
                    c.actor,
                    r.to.player,
                    1,
                )? != receipt.progression
            || initial.entry.state != self.entry.state
        {
            return Err(bad("prior revision or transfer replay mismatch"));
        }
        Ok(())
    }
}
