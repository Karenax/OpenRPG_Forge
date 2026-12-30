//! Candidat autonome : suivi de phase visuelle issu d'une autorité confirmée.
//! Ce fichier n'est pas branché au produit gelé.
use serde::{Deserialize, Serialize};
use std::time::Duration;

const MAX_EXTRAPOLATION_MS: u64 = 250;
const MAX_GESTURE_MS: u32 = 60_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Pending,
    Confirmed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample<T> {
    pub revision: u64,
    pub sequence: u64,
    pub target: T,
    pub open: bool,
    pub elapsed_ms: u32,
    pub contact_ms: u32,
    pub duration_ms: u32,
    pub stage: Stage,
}

// Gesture sessions negotiate a separate wire version. A fixed sequence keeps
// worst-case snapshots below the existing frame limit; deserialization still
// accepts the previous object form and rejects missing or extra fields.
impl<T: Serialize> Serialize for Sample<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (
            self.revision,
            self.sequence,
            &self.target,
            self.open,
            self.elapsed_ms,
            self.contact_ms,
            self.duration_ms,
            self.stage,
        )
            .serialize(serializer)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Projection<T> {
    pub target: T,
    pub fraction: f32,
}

#[derive(Clone, Debug)]
pub struct Tracker<T> {
    last_revision: Option<u64>,
    last_sequence: Option<u64>,
    terminal_sequence: Option<u64>,
    active: Option<(Sample<T>, Duration, u32)>,
}
impl<T: Copy + Eq> Default for Tracker<T> {
    fn default() -> Self {
        Self {
            last_revision: None,
            last_sequence: None,
            terminal_sequence: None,
            active: None,
        }
    }
}
impl<T: Copy + Eq> Tracker<T> {
    /// La validation cible/modèle autorisé appartient à l'appelant.
    pub fn accept(&mut self, sample: Sample<T>, now: Duration) -> Result<bool, &'static str> {
        if sample.duration_ms == 0
            || sample.duration_ms > MAX_GESTURE_MS
            || sample.contact_ms == 0
            || sample.contact_ms > sample.duration_ms
            || sample.elapsed_ms > sample.duration_ms
            || (sample.stage == Stage::Confirmed && sample.elapsed_ms < sample.contact_ms)
        {
            return Err("invalid timing");
        }
        if self.last_revision.is_some_and(|r| sample.revision <= r)
            || self.last_sequence.is_some_and(|s| sample.sequence < s)
            || self.terminal_sequence.is_some_and(|s| sample.sequence <= s)
        {
            return Ok(false);
        }
        let mut visual_elapsed = sample.elapsed_ms;
        if let Some((old, received, visual_old)) = self.active
            && old.sequence == sample.sequence
        {
            if old.target != sample.target
                || old.open != sample.open
                || old.duration_ms != sample.duration_ms
                || old.contact_ms != sample.contact_ms
                || sample.elapsed_ms < old.elapsed_ms
                || (old.stage == Stage::Confirmed && sample.stage == Stage::Pending)
            {
                return Err("inconsistent gesture");
            }
            let advance = u64::try_from(now.saturating_sub(received).as_millis())
                .unwrap_or(u64::MAX)
                .min(MAX_EXTRAPOLATION_MS);
            let limit = if old.stage == Stage::Pending {
                old.contact_ms - 1
            } else {
                old.duration_ms
            };
            let projected = (u64::from(visual_old) + advance).min(u64::from(limit));
            visual_elapsed =
                visual_elapsed.max(u32::try_from(projected).map_err(|_| "phase overflow")?);
        }
        self.last_revision = Some(sample.revision);
        self.last_sequence = Some(sample.sequence);
        if sample.stage == Stage::Cancelled || sample.elapsed_ms == sample.duration_ms {
            self.terminal_sequence = Some(sample.sequence);
            self.active = None;
        } else {
            self.active = Some((sample, now, visual_elapsed));
        }
        Ok(true)
    }

    /// Un manque de données suspend la pose après une avance bornée ; ne change jamais le jeu.
    pub fn project(&mut self, now: Duration) -> Option<Projection<T>> {
        let (sample, received, visual_elapsed) = self.active?;
        let advance = u64::try_from(now.saturating_sub(received).as_millis())
            .unwrap_or(u64::MAX)
            .min(MAX_EXTRAPOLATION_MS);
        let mut elapsed = (u64::from(visual_elapsed) + advance).min(u64::from(sample.duration_ms));
        if sample.stage == Stage::Pending {
            elapsed = elapsed.min(u64::from(sample.contact_ms - 1));
        }
        if elapsed == u64::from(sample.duration_ms) && sample.stage == Stage::Confirmed {
            self.terminal_sequence = Some(sample.sequence);
            self.active = None;
            return None;
        }
        Some(Projection {
            target: sample.target,
            fraction: Duration::from_millis(elapsed).as_secs_f32()
                / Duration::from_millis(u64::from(sample.duration_ms)).as_secs_f32(),
        })
    }
    /// Appeler à la fermeture ou au changement d'identité de session, pas à une simple sortie de caméra.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn clear(&mut self, revision: u64) {
        if self.last_revision.is_some_and(|last| revision <= last) {
            return;
        }
        self.last_revision = Some(revision);
        self.terminal_sequence = self.last_sequence;
        self.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(stage: Stage, rev: u64, elapsed: u32) -> Sample<u32> {
        Sample {
            revision: rev,
            sequence: 4,
            target: 77,
            open: true,
            elapsed_ms: elapsed,
            contact_ms: 200,
            duration_ms: 1000,
            stage,
        }
    }
    #[test]
    fn before_contact_never_predicts_success() {
        let mut t = Tracker::default();
        t.accept(sample(Stage::Pending, 1, 150), Duration::ZERO)
            .unwrap();
        let p = t.project(Duration::from_secs(3)).unwrap();
        assert_eq!(p.target, 77);
        assert_eq!(t.active.unwrap().0.stage, Stage::Pending);
        assert_eq!(p.fraction.to_bits(), 0.199_f32.to_bits());
    }
    #[test]
    fn confirmation_reappears_at_authoritative_phase_without_action() {
        let mut t = Tracker::default();
        t.accept(sample(Stage::Confirmed, 2, 500), Duration::ZERO)
            .unwrap();
        let p = t.project(Duration::from_millis(100)).unwrap();
        assert_eq!(t.active.unwrap().0.stage, Stage::Confirmed);
        assert_eq!(p.fraction.to_bits(), 0.6_f32.to_bits());
        assert_eq!(
            t.project(Duration::from_secs(2))
                .unwrap()
                .fraction
                .to_bits(),
            0.75_f32.to_bits()
        );
    }
    #[test]
    fn cancellation_and_old_retransmission_cannot_revive_gesture() {
        let mut t = Tracker::default();
        t.accept(sample(Stage::Pending, 1, 100), Duration::ZERO)
            .unwrap();
        t.accept(sample(Stage::Cancelled, 2, 150), Duration::ZERO)
            .unwrap();
        assert!(t.project(Duration::ZERO).is_none());
        assert!(
            !t.accept(sample(Stage::Pending, 3, 150), Duration::ZERO)
                .unwrap()
        );
    }

    #[test]
    fn confirmed_clear_forgets_gesture_without_changing_other_seats() {
        let mut first = Tracker::default();
        let mut second = Tracker::default();
        first
            .accept(sample(Stage::Pending, 1, 100), Duration::ZERO)
            .unwrap();
        second
            .accept(sample(Stage::Pending, 1, 100), Duration::ZERO)
            .unwrap();
        first.clear(2);
        assert!(first.project(Duration::ZERO).is_none());
        assert!(second.project(Duration::ZERO).is_some());
        assert!(
            !first
                .accept(sample(Stage::Pending, 3, 110), Duration::ZERO)
                .unwrap()
        );
    }
    #[test]
    fn mismatch_invalid_and_regression_never_mutate() {
        let mut t = Tracker::default();
        t.accept(sample(Stage::Pending, 5, 100), Duration::ZERO)
            .unwrap();
        let mut bad = sample(Stage::Pending, 6, 110);
        bad.target = 78;
        assert!(t.accept(bad, Duration::ZERO).is_err());
        assert!(
            !t.accept(sample(Stage::Pending, 4, 50), Duration::ZERO)
                .unwrap()
        );
        assert_eq!(t.project(Duration::ZERO).unwrap().target, 77);
    }
    #[test]
    fn completed_new_gesture_and_explicit_forget() {
        let mut t = Tracker::default();
        t.accept(sample(Stage::Confirmed, 1, 990), Duration::ZERO)
            .unwrap();
        assert!(t.project(Duration::from_millis(20)).is_none());
        assert!(
            !t.accept(sample(Stage::Confirmed, 2, 990), Duration::ZERO)
                .unwrap()
        );
        let mut next = sample(Stage::Pending, 3, 0);
        next.sequence = 5;
        t.accept(next, Duration::ZERO).unwrap();
        assert!(t.project(Duration::ZERO).is_some());
        t.reset();
        assert!(t.project(Duration::ZERO).is_none());
    }
    #[test]
    fn late_confirmed_samples_do_not_move_pose_backwards() {
        let mut t = Tracker::default();
        t.accept(sample(Stage::Confirmed, 1, 300), Duration::ZERO)
            .unwrap();
        let before = t.project(Duration::from_millis(100)).unwrap().fraction;
        t.accept(sample(Stage::Confirmed, 2, 350), Duration::from_millis(100))
            .unwrap();
        assert!(t.project(Duration::from_millis(100)).unwrap().fraction >= before);
        t.accept(sample(Stage::Confirmed, 3, 360), Duration::from_millis(120))
            .unwrap();
        assert!(t.project(Duration::from_millis(120)).unwrap().fraction >= before);
    }
}
