//! Wire format for replaceable cooperative motion on the authenticated QUIC connection.
//!
//! Reliable messages carry admission, presence, actions and durable gameplay state.

use forge_gameplay::{MAX_COOPERATIVE_PLAYERS, MIN_COOPERATIVE_PLAYERS};

const INPUT_TAG: u8 = 1;
const STATE_TAG: u8 = 2;

#[derive(Clone, Copy)]
#[expect(
    clippy::large_enum_variant,
    reason = "Both wire variants use fixed-size storage so the latest-state channel stays allocation-free."
)]
pub(super) enum MotionDatagram {
    Input(MotionInput),
    State(MotionState),
}

impl MotionDatagram {
    pub fn sequence(&self) -> u64 {
        match self {
            Self::Input(input) => input.sequence,
            Self::State(state) => state.tick,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Input(input) => input.encode(),
            Self::State(state) => state.encode(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MotionInput {
    pub sequence: u64,
    pub axis: [f32; 2],
    pub heading: f32,
    pub sprint: bool,
    pub motion_started_us: u64,
}

impl MotionInput {
    pub const WIRE_LEN: usize = 30;

    pub fn encode(self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(Self::WIRE_LEN);
        bytes.push(INPUT_TAG);
        bytes.extend_from_slice(&self.sequence.to_le_bytes());
        for value in self.axis {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&self.heading.to_le_bytes());
        bytes.push(u8::from(self.sprint));
        bytes.extend_from_slice(&self.motion_started_us.to_le_bytes());
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::WIRE_LEN || bytes.first() != Some(&INPUT_TAG) {
            return None;
        }
        let mut reader = Reader(&bytes[1..]);
        let sequence = reader.u64()?;
        let axis = [reader.finite_f32()?, reader.finite_f32()?];
        let heading = reader.finite_f32()?;
        let sprint = match reader.take::<1>()? {
            [0] => false,
            [1] => true,
            _ => return None,
        };
        if sequence == 0 || axis[0].mul_add(axis[0], axis[1] * axis[1]) > 1.01 {
            return None;
        }
        Some(Self {
            sequence,
            axis,
            heading,
            sprint,
            motion_started_us: reader.u64()?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct MotionPlayer {
    pub position: [f32; 3],
    pub heading: f32,
    pub applied: u64,
    pub motion_started_us: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MotionState {
    pub tick: u64,
    pub presence_revision: u64,
    players: [MotionPlayer; MAX_COOPERATIVE_PLAYERS],
    player_count: usize,
}

impl MotionState {
    const HEADER_LEN: usize = 17;
    const PLAYER_LEN: usize = 32;
    pub const MAX_WIRE_LEN: usize = Self::HEADER_LEN + Self::PLAYER_LEN * MAX_COOPERATIVE_PLAYERS;

    pub fn new(
        tick: u64,
        presence_revision: u64,
        players: impl ExactSizeIterator<Item = MotionPlayer>,
    ) -> Option<Self> {
        let player_count = players.len();
        if !(MIN_COOPERATIVE_PLAYERS..=MAX_COOPERATIVE_PLAYERS).contains(&player_count) {
            return None;
        }
        let mut slots = [MotionPlayer::default(); MAX_COOPERATIVE_PLAYERS];
        for (slot, player) in slots.iter_mut().zip(players) {
            *slot = player;
        }
        Some(Self {
            tick,
            presence_revision,
            players: slots,
            player_count,
        })
    }

    pub fn players(&self) -> &[MotionPlayer] {
        &self.players[..self.player_count]
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(Self::HEADER_LEN + self.player_count * Self::PLAYER_LEN);
        bytes.push(STATE_TAG);
        bytes.extend_from_slice(&self.tick.to_le_bytes());
        bytes.extend_from_slice(&self.presence_revision.to_le_bytes());
        for player in self.players() {
            for coordinate in player.position {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
            bytes.extend_from_slice(&player.heading.to_le_bytes());
            bytes.extend_from_slice(&player.applied.to_le_bytes());
            bytes.extend_from_slice(&player.motion_started_us.to_le_bytes());
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let payload_len = bytes.len().checked_sub(Self::HEADER_LEN)?;
        let player_count = payload_len / Self::PLAYER_LEN;
        if !payload_len.is_multiple_of(Self::PLAYER_LEN)
            || !(MIN_COOPERATIVE_PLAYERS..=MAX_COOPERATIVE_PLAYERS).contains(&player_count)
            || bytes.first() != Some(&STATE_TAG)
        {
            return None;
        }
        let mut reader = Reader(&bytes[1..]);
        let tick = reader.u64()?;
        let presence_revision = reader.u64()?;
        let mut players = [MotionPlayer::default(); MAX_COOPERATIVE_PLAYERS];
        for player in &mut players[..player_count] {
            *player = reader.player()?;
        }
        Some(Self {
            tick,
            presence_revision,
            players,
            player_count,
        })
    }
}

/// Keep the newest update even when the transport delivers packets out of order.
pub(super) fn replace_with_newer<T>(
    slot: &mut Option<T>,
    candidate: T,
    sequence: impl Fn(&T) -> u64,
) -> bool {
    if slot
        .as_ref()
        .is_some_and(|value| sequence(value) >= sequence(&candidate))
    {
        return false;
    }
    *slot = Some(candidate);
    true
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (field, remaining) = self.0.split_first_chunk()?;
        self.0 = remaining;
        Some(*field)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }

    fn finite_f32(&mut self) -> Option<f32> {
        let value = self.take().map(f32::from_le_bytes)?;
        value.is_finite().then_some(value)
    }

    fn player(&mut self) -> Option<MotionPlayer> {
        Some(MotionPlayer {
            position: [self.finite_f32()?, self.finite_f32()?, self.finite_f32()?],
            heading: self.finite_f32()?,
            applied: self.u64()?,
            motion_started_us: self.u64()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> MotionInput {
        MotionInput {
            sequence: 42,
            axis: [0.6, -0.8],
            heading: -3.0,
            sprint: true,
            motion_started_us: 500_000,
        }
    }

    fn state() -> MotionState {
        MotionState::new(
            3000,
            4,
            [
                MotionPlayer {
                    position: [1.25, -45.0, 4.5],
                    heading: 0.2,
                    applied: 42,
                    motion_started_us: 500_000,
                },
                MotionPlayer {
                    position: [-0.5, 500.0, 0.0],
                    heading: -2.0,
                    applied: 0,
                    motion_started_us: 0,
                },
            ]
            .into_iter(),
        )
        .unwrap()
    }

    #[test]
    fn complete_motion_round_trips_with_a_fixed_wire_size() {
        let input = input();
        let frame = input.encode();
        assert_eq!(frame.len(), MotionInput::WIRE_LEN);
        assert_eq!(MotionInput::decode(&frame), Some(input));
        let state = state();
        let frame = state.encode();
        assert_eq!(frame.len(), 81);
        assert_eq!(MotionState::decode(&frame), Some(state));
    }

    #[test]
    fn larger_motion_rosters_are_bounded_and_round_trip() {
        for count in [4, MAX_COOPERATIVE_PLAYERS] {
            let player = state().players()[0];
            let state = MotionState::new(
                42,
                7,
                [player; MAX_COOPERATIVE_PLAYERS][..count].iter().copied(),
            )
            .unwrap();
            let frame = state.encode();
            assert_eq!(frame.len(), 17 + 32 * count);
            assert_eq!(MotionState::decode(&frame), Some(state));
        }
        let mut oversized = state().encode();
        oversized.resize(MotionState::MAX_WIRE_LEN + 32, 0);
        assert!(MotionState::decode(&oversized).is_none());
        assert!(MotionState::new(1, 1, [MotionPlayer::default(); 1].into_iter()).is_none());
    }

    #[test]
    fn rejects_partial_oversize_and_wrong_direction_datagrams() {
        let input = input().encode();
        let state = state().encode();
        assert!(MotionInput::decode(&state).is_none());
        assert!(MotionState::decode(&input).is_none());
        assert!((0..input.len()).all(|end| MotionInput::decode(&input[..end]).is_none()));
        assert!((0..state.len()).all(|end| MotionState::decode(&state[..end]).is_none()));
        let mut input = input;
        input.push(0);
        let mut state = state;
        state.push(0);
        assert!(MotionInput::decode(&input).is_none());
        assert!(MotionState::decode(&state).is_none());
    }

    #[test]
    fn rejects_invalid_analog_values_and_flag() {
        assert!(
            MotionInput::decode(
                &MotionInput {
                    axis: [1.0, 1.0],
                    ..input()
                }
                .encode()
            )
            .is_none()
        );
        assert!(
            MotionInput::decode(
                &MotionInput {
                    heading: f32::NAN,
                    ..input()
                }
                .encode()
            )
            .is_none()
        );
        assert!(
            MotionInput::decode(
                &MotionInput {
                    sequence: 0,
                    ..input()
                }
                .encode()
            )
            .is_none()
        );
        let mut frame = input().encode();
        frame[21] = 2;
        assert!(MotionInput::decode(&frame).is_none());
        let mut state = state();
        state.players[1].position[2] = f32::INFINITY;
        assert!(MotionState::decode(&state.encode()).is_none());
    }

    #[test]
    fn keeps_latest_motion_across_reorder_and_duplicates() {
        let mut slot = None;
        let input = input();
        assert!(replace_with_newer(&mut slot, input, |value| value.sequence));
        assert!(!replace_with_newer(
            &mut slot,
            MotionInput {
                sequence: 41,
                ..input
            },
            |value| value.sequence
        ));
        assert!(!replace_with_newer(
            &mut slot,
            MotionInput {
                axis: [-1.0, 0.0],
                ..input
            },
            |value| value.sequence
        ));
        assert_eq!(slot, Some(input));
        let next = MotionInput {
            sequence: 43,
            ..input
        };
        assert!(replace_with_newer(&mut slot, next, |value| value.sequence));
        assert_eq!(slot, Some(next));
    }
}
