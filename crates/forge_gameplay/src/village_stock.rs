//! Production at the authored hour; deliveries and consumption settle at 21:00.
//! No simulation loop proportional to the age of a save.
use crate::{
    GameSession, SimulationClockDefinition, VILLAGE_CLOSING_HOUR, VillageDefinition, VillageWork,
};
use forge_core::EntityId;
use std::collections::BTreeMap;

const CLOSE: u64 = (VILLAGE_CLOSING_HOUR as u64) * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VillageStock {
    pub initial: u64,
    pub produced: u64,
    pub delivered: u64,
    pub received: u64,
    pub consumed: u64,
    pub unmet: u64,
    pub reserved: u64,
    pub remaining: u64,
}

impl VillageStock {
    fn open(job: &VillageWork) -> Self {
        Self {
            initial: u64::from(job.initial),
            reserved: u64::from(job.quest_reserve),
            remaining: u64::from(job.initial),
            ..Self::default()
        }
    }

    /// The first, possibly partial day is settled separately. Full days then
    /// have a constant balance, so the floor can be applied once to the sum.
    fn settle(&mut self, job: &VillageWork, produced: bool, incoming: u64, days: u64) {
        let production = if produced {
            u64::from(job.produce) * days
        } else {
            0
        };
        let delivery = if produced {
            u64::from(job.deliver) * days
        } else {
            0
        };
        let demand = u64::from(job.need) * days;
        self.produced += production;
        self.delivered += delivery;
        self.received += incoming * days;
        self.remaining += production + incoming * days - delivery;
        let spent = demand.min(self.remaining.saturating_sub(self.reserved));
        self.consumed += spent;
        self.unmet += demand - spent;
        self.remaining -= spent;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageEvent {
    Quiet,
    Shortage { resident: EntityId },
    Market { resident: EntityId },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VillageDay {
    pub day: u64,
    pub closed_days: u64,
    pub stocks: BTreeMap<EntityId, VillageStock>,
    pub event: VillageEvent,
}

impl VillageDefinition {
    fn incoming(&self, customer: EntityId, after: Option<u64>) -> u64 {
        self.residents
            .values()
            .filter_map(|resident| resident.work.as_ref())
            .filter(|job| {
                job.customer == Some(customer)
                    && after.is_none_or(|minute| u64::from(job.hour) * 60 > minute)
            })
            .map(|job| u64::from(job.deliver))
            .sum()
    }

    /// Evaluate an authored schedule at the same time of day without playing a save.
    #[must_use]
    pub fn after_days(&self, clock: &SimulationClockDefinition, days: u16) -> Option<VillageDay> {
        if self.residents.len() > crate::MAX_VILLAGERS
            || self
                .residents
                .values()
                .filter_map(|p| p.work.as_ref())
                .any(|j| j.deliver > j.produce || j.initial < j.quest_reserve)
        {
            return None;
        }
        let elapsed = clock
            .nanoseconds_per_minute()?
            .checked_mul(u64::from(days) * 1440)?;
        self.day_at(clock, elapsed)
    }

    /// All quantities are bounded by u16 per activity, 16 jobs and at most
    /// `u64::MAX / 1_000_000` elapsed minutes, even with the fastest legal clock.
    pub(crate) fn day_at(
        &self,
        clock: &SimulationClockDefinition,
        elapsed_ns: u64,
    ) -> Option<VillageDay> {
        let moment = clock.moment_at(elapsed_ns)?;
        let start = u64::from(clock.start_minute);
        let minute = u64::from(moment.hour) * 60 + u64::from(moment.minute);
        let days = moment.day.checked_sub(u64::from(clock.start_day))?;
        let closed_days =
            (days + u64::from(minute >= CLOSE)).checked_sub(u64::from(start >= CLOSE))?;
        let partial = closed_days > 0 && start < CLOSE;
        let mut stocks = BTreeMap::new();
        let mut shortages = Vec::new();
        let mut sellers = Vec::new();
        for (&actor, profile) in &self.residents {
            let Some(job) = &profile.work else { continue };
            let mut stock = VillageStock::open(job);
            let shift = u64::from(job.hour) * 60;
            let full_days = closed_days - u64::from(partial);
            if partial {
                stock.settle(job, shift > start, self.incoming(actor, Some(start)), 1);
            }
            let missing_before = if full_days > 0 { stock.unmet } else { 0 };
            stock.settle(job, true, self.incoming(actor, None), full_days);
            if minute < CLOSE && minute >= shift && (days > 0 || start < shift) {
                stock.produced += u64::from(job.produce);
                stock.remaining += u64::from(job.produce);
            }
            if stock.unmet > missing_before {
                shortages.push(actor);
            } else if job.deliver > 0 && (full_days > 0 || (partial && shift > start)) {
                sellers.push(actor);
            }
            stocks.insert(actor, stock);
        }
        let pick = |candidates: &[EntityId]| {
            let count = u64::try_from(candidates.len()).ok()?;
            let index = (u64::from(self.seed) + closed_days).checked_rem(count)?;
            candidates.get(usize::try_from(index).ok()?).copied()
        };
        // One dispatch at most per closing, with an explicit priority and a
        // quiet fallback. It never writes to the item or quest ledgers.
        let event = if let Some(resident) = pick(&shortages) {
            VillageEvent::Shortage { resident }
        } else if let Some(resident) = pick(&sellers) {
            VillageEvent::Market { resident }
        } else {
            VillageEvent::Quiet
        };
        Some(VillageDay {
            day: moment.day,
            closed_days,
            stocks,
            event,
        })
    }
}

impl GameSession {
    #[must_use]
    pub fn village_day(&self) -> Option<VillageDay> {
        let definitions = self.document.simulation.as_ref()?;
        definitions.village.as_ref()?.day_at(
            &definitions.clock,
            self.state.simulation.as_ref()?.elapsed_ns,
        )
    }
}

impl GameSession {
    /// Public settlement news. Individual knowledge, private stock and author
    /// observations never enter this projection.
    #[must_use]
    pub fn village_notice(&self) -> Option<String> {
        let day = self.village_day()?;
        let (resident, news) = match day.event {
            VillageEvent::Quiet => return None,
            VillageEvent::Market { resident } => (resident, "Marché"),
            VillageEvent::Shortage { resident } => (resident, "Pénurie"),
        };
        let resource = self.document.item(self.document.village()?.resource)?;
        let actor = self.document.actor(resident)?;
        Some(format!("{news} · {} · {}", actor.name, resource.name))
    }
}
