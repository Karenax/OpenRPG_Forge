//! Windows client adapter. No paths, URLs or system mixer changes.
use std::time::{Duration, Instant};
use windows::{
    Foundation::TimeSpan,
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer},
    },
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    core::{HSTRING, Result as WinResult},
};

pub(super) struct Clip {
    stream: InMemoryRandomAccessStream,
    mime: HSTRING,
}

impl Clip {
    pub(super) fn from_bytes(bytes: &[u8], mime: &str) -> Result<Self, String> {
        Self::new(bytes, mime).map_err(|error| error.to_string())
    }

    fn new(bytes: &[u8], mime: &str) -> WinResult<Self> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
        writer.WriteBytes(bytes)?;
        let written = writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        if usize::try_from(written).ok() != Some(bytes.len()) {
            return Err(windows::core::Error::from(windows::core::HRESULT(
                0x8000_4005_u32.cast_signed(),
            )));
        }
        stream.Seek(0)?;
        Ok(Self {
            stream,
            mime: HSTRING::from(mime),
        })
    }

    pub(super) fn play(&self, repeat: bool, offset_ns: Option<u64>) -> Result<Player, String> {
        self.start(repeat, offset_ns)
            .map_err(|error| error.to_string())
    }

    fn start(&self, repeat: bool, offset_ns: Option<u64>) -> WinResult<Player> {
        let stream = self.stream.CloneStream()?;
        stream.Seek(0)?;
        let source = MediaSource::CreateFromStream(&stream, &self.mime)?;
        let player = MediaPlayer::new()?;
        player.CommandManager()?.SetIsEnabled(false)?;
        player.SetAutoPlay(false)?;
        player.SetVolume(0.0)?;
        player.SetIsLoopingEnabled(repeat)?;
        player.SetSource(&source)?;
        let playback = Player {
            output: player,
            source,
            requested_seek: offset_ns.is_some_and(|ns| ns > 0),
            started: Instant::now(),
            heard: false,
            repeat,
        };
        playback.output.Play()?;
        Ok(playback)
    }
}

pub(super) struct Player {
    output: MediaPlayer,
    source: MediaSource,
    requested_seek: bool,
    started: Instant,
    heard: bool,
    repeat: bool,
}

impl Player {
    pub(super) fn mix(
        &mut self,
        gain: f32,
        pan: f32,
        offset_ns: Option<u64>,
    ) -> Result<super::Status, String> {
        self.apply(gain, pan, offset_ns)
            .map_err(|error| error.to_string())
    }

    fn apply(&mut self, gain: f32, pan: f32, offset_ns: Option<u64>) -> WinResult<super::Status> {
        let session = self.output.PlaybackSession()?;
        let state = session.PlaybackState()?;
        if state != MediaPlaybackState::Playing {
            if self.heard && !self.repeat && state == MediaPlaybackState::Paused {
                return Ok(super::Status::Finished);
            }
            if self.started.elapsed() > Duration::from_secs(5)
                && state != MediaPlaybackState::Buffering
            {
                return Ok(super::Status::Unavailable);
            }
            return Ok(super::Status::Waiting);
        }
        if let Some(position_ns) = offset_ns {
            let ticks = i64::try_from(position_ns / 100).unwrap_or(i64::MAX);
            // The common simulation clock is the only cue cursor, including on resume.
            if self.requested_seek || session.Position()?.Duration.abs_diff(ticks) > 1_500_000 {
                if !session.CanSeek()? {
                    return Ok(super::Status::Unavailable);
                }
                if session.NaturalDuration()?.Duration > 0
                    && ticks >= session.NaturalDuration()?.Duration
                {
                    return Ok(super::Status::Finished);
                }
                session.SetPosition(TimeSpan { Duration: ticks })?;
                self.requested_seek = false;
            }
        }
        self.output
            .SetAudioBalance(f64::from(pan.clamp(-1.0, 1.0)))?;
        self.output.SetVolume(f64::from(gain.clamp(0.0, 1.0)))?;
        self.heard = true;
        Ok(if gain > 0.0 && !self.output.IsMuted()? {
            super::Status::Playing
        } else {
            super::Status::Waiting
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.output.Pause();
        let _ = self.output.Close();
        let _ = self.source.Close();
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = self.stream.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Layer, Mixer, Request, Status, approach};
    use super::*;
    use forge_core::{EntityId, bytes_sha256};
    use forge_gameplay::{MAX_ACTIVE_SOUND_LAYERS, SoundLevel, SoundTarget};

    /// Two seconds of silent mono PCM, authored for media transport/clock assertions only.
    fn silent_wav() -> Vec<u8> {
        let frames = 16_000_u32;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + 2 * frames).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(8000_u32.to_le_bytes());
        bytes.extend(16000_u32.to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend((frames * 2).to_le_bytes());
        bytes.resize(44 + 32_000, 0);
        bytes
    }

    #[test]
    fn fades_reach_exact_targets_without_overshoot() {
        let half = approach(0.0, 1.0, 0.25, 500);
        assert!((half - 0.5).abs() < 0.0001);
        assert!((approach(half, 1.0, 2.0, 500) - 1.0).abs() < 0.0001);
        assert!(approach(half, 0.0, 2.0, 500).abs() < 0.0001);
        assert!(approach(1.0, 0.0, 0.0, 0).abs() < 0.0001);
    }

    fn wait_for_playback(player: &mut Player, offset: Option<u64>) -> u64 {
        let start = Instant::now();
        loop {
            match player.mix(0.45, 0.6, offset).unwrap() {
                Status::Playing => {
                    let session = player.output.PlaybackSession().unwrap();
                    let elapsed = session.Position().unwrap().Duration.unsigned_abs() * 100;
                    if offset.is_none_or(|ns| elapsed.abs_diff(ns) <= 150_000_000) {
                        return elapsed;
                    }
                }
                Status::Waiting => {}
                _ => panic!("The decoder stopped before the selected position"),
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "No playback within 8 s"
            );
            std::thread::sleep(Duration::from_millis(12));
        }
    }

    /// Requires a live Windows media session. No system mixer's volume or mute state is changed.
    #[test]
    #[ignore = "explicit Windows media qualification using a silent PCM fixture"]
    fn native_silent_clips_resume_at_the_requested_cursor_and_release_independently() {
        let clip = Clip::from_bytes(&silent_wav(), "audio/wav").unwrap();
        let mut ambience = clip.play(true, None).unwrap();
        wait_for_playback(&mut ambience, None);
        let mut voice = clip.play(false, Some(850_000_000)).unwrap();
        let elapsed = wait_for_playback(&mut voice, Some(850_000_000));
        eprintln!(
            "native PCM offset={} ns, drift={} ns",
            elapsed,
            elapsed.abs_diff(850_000_000)
        );
        assert!((voice.output.AudioBalance().unwrap() - 0.6).abs() < 0.01);
        assert!((voice.output.Volume().unwrap() - 0.45).abs() < 0.01);
        assert!(matches!(
            voice.mix(0.0, -0.6, None).unwrap(),
            Status::Waiting
        ));
        assert!(voice.output.Volume().unwrap().abs() < 0.001);
        assert!((voice.output.AudioBalance().unwrap() + 0.6).abs() < 0.01);
        drop(voice);
        assert!(matches!(
            ambience.mix(0.5, 0.0, None).unwrap(),
            Status::Playing
        ));
        let mut late = clip.play(false, Some(3_000_000_000)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            match late.mix(0.5, 0.0, Some(3_000_000_000)).unwrap() {
                Status::Finished => break,
                Status::Waiting => assert!(Instant::now() < deadline),
                _ => panic!("An expired line must not start from zero"),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn unloaded_tracks_leave_no_active_layer_or_stale_voice() {
        let mut mixer = Mixer::default();
        for index in 0..MAX_ACTIVE_SOUND_LAYERS {
            mixer.layers.insert(
                SoundTarget::Music {
                    place: EntityId::deterministic(format!("place/{index}")),
                },
                Layer {
                    hash: bytes_sha256(b"missing"),
                    cause: None,
                    player: None,
                    gain: 0.6,
                    pan: 0.0,
                    fade_ms: 1000,
                },
            );
        }
        let missing = Request {
            target: SoundTarget::Cue {
                cue: EntityId::deterministic("line"),
            },
            hash: bytes_sha256(b"missing-voice"),
            cause: None,
            level: SoundLevel {
                gain: 1.0,
                pan: 0.0,
            },
            fade_ms: 0,
            offset: None,
            restart: false,
        };
        assert!(mixer.update(&[missing], 0.5).is_none());
        assert!(mixer.layers.is_empty());
    }
}
