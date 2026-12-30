//! A public report is a projection of a witnessed action, never a second
//! mutation of the personal opinion used for pursuit. No interpolation from v1.
use crate::{GameAction, GameSession, GameplayDocument, GameplayError};
use forge_core::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const REPUTATION_AXES: [&str; 5] = [
    "Réputation publique",
    "Confiance interne",
    "Peur inspirée",
    "Dette",
    "Hostilité",
];

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicReaction {
    pub initial: [Option<i16>; 5],
    pub assault: [i16; 5],
    pub delay_seconds: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReputationProfile {
    pub version: u32,
    pub public: BTreeMap<EntityId, PublicReaction>,
}

impl Default for ReputationProfile {
    fn default() -> Self {
        Self {
            version: 1,
            public: BTreeMap::new(),
        }
    }
}

impl ReputationProfile {
    pub fn validate(&self, doc: &GameplayDocument) -> Result<(), GameplayError> {
        if self.version != 1
            || self.public.iter().any(|(id, rule)| {
                doc.factions.as_ref().and_then(|f| f.faction(*id)).is_none()
                    || rule.delay_seconds > 86_400
                    || (rule.delay_seconds > 0 && doc.simulation.is_none())
                    || rule
                        .initial
                        .iter()
                        .flatten()
                        .chain(&rule.assault)
                        .any(|v| !(-100..=100).contains(v))
                    || rule
                        .initial
                        .iter()
                        .zip(rule.assault)
                        .any(|(v, delta)| v.is_none() && delta != 0)
            })
        {
            return Err(GameplayError::InvalidDocument(
                "Vérifiez les factions publiques et les axes de −100 à 100. Un délai demande une horloge et une variation demande une valeur initiale.".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReputationView {
    pub current: [Option<i16>; 5],
    pub changes: Vec<[i16; 5]>,
}

impl GameSession {
    /// Each receipt contributes at most once to each faction, even if several
    /// witnesses reported it. Rebuilding the projection never consumes a report.
    #[must_use]
    pub fn public_reputation(&self, subject: EntityId) -> BTreeMap<EntityId, ReputationView> {
        let doc = self.document();
        let Some((profile, factions)) = doc
            .creator
            .as_ref()
            .and_then(|c| c.reputation.as_ref())
            .zip(doc.factions.as_ref())
        else {
            return BTreeMap::new();
        };
        let now = self.state().simulation.as_ref().map_or(0, |s| s.elapsed_ns);
        let mut result = profile
            .public
            .iter()
            .map(|(id, rule)| {
                (
                    *id,
                    ReputationView {
                        current: rule.initial,
                        changes: Vec::new(),
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut reported = BTreeSet::new();
        for receipt in &self.state().receipts {
            if receipt.request.actor != subject
                || !matches!(receipt.request.action, GameAction::Attack { .. })
            {
                continue;
            }
            for witness in &receipt.faction_witnesses {
                let Some(&id) = factions.memberships.get(&witness.observer) else {
                    continue;
                };
                let Some(rule) = profile.public.get(&id) else {
                    continue;
                };
                if rule.delay_seconds > 0
                    && receipt.simulation_time_ns.is_none_or(|start| {
                        start.saturating_add(u64::from(rule.delay_seconds) * 1_000_000_000) > now
                    })
                {
                    continue;
                }
                if !reported.insert((receipt.sequence, id)) {
                    continue;
                }
                let Some(view) = result.get_mut(&id) else {
                    continue;
                };
                let mut delta = [0; 5];
                for (i, axis) in view.current.iter_mut().enumerate() {
                    if let Some(value) = axis {
                        let after = (*value + rule.assault[i]).clamp(-100, 100);
                        delta[i] = after - *value;
                        *value = after;
                    }
                }
                if delta != [0; 5] {
                    view.changes.push(delta);
                }
            }
        }
        result
    }
}
