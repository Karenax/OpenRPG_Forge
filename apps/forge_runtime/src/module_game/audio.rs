//! Native client audio. The archive owns media, the gameplay clock owns cue position.
use bevy::prelude::*;
use forge_core::{
    CommandId, ContentHash, EntityId, Vec3 as Point, player_preferences::AudioPreferences,
};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::{
    gameplay::{
        GameplayRuntime,
        audio::{SoundEffect, SpokenLine},
    },
    player_controller::LocalPlayerPreferences,
};
use forge_gameplay::{
    GameSession, MAX_ACTIVE_SOUND_LAYERS, MAX_SOUND_CLIP_BYTES, MAX_ZONE_SOUND_BYTES, SoundBinding,
    SoundLevel, SoundTarget,
};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(windows)]
mod windows_output;

#[cfg(windows)]
use windows_output as output;

#[cfg(not(windows))]
mod output {
    pub(super) struct Clip;
    pub(super) struct Player;
    impl Clip {
        pub(super) fn from_bytes(_: &[u8], _: &str) -> Result<Self, String> {
            Err(
                "Lecteur audio absent sur cette plateforme. Les sous-titres restent disponibles."
                    .into(),
            )
        }
        pub(super) fn play(&self, _: bool, _: Option<u64>) -> Result<Player, String> {
            Err("Lecteur audio absent".into())
        }
    }
    impl Player {
        pub(super) fn mix(
            &mut self,
            _: f32,
            _: f32,
            _: Option<u64>,
        ) -> Result<super::Status, String> {
            Ok(super::Status::Unavailable)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Playing,
    Waiting,
    Finished,
    Unavailable,
}

struct Layer {
    hash: ContentHash,
    cause: Option<CommandId>,
    player: Option<output::Player>,
    gain: f32,
    pan: f32,
    fade_ms: u16,
}

#[derive(Resource)]
struct SceneSounds {
    area: forge_core::AreaId,
    audio: forge_gameplay::ZoneAudio,
    positions: BTreeMap<SoundTarget, Point>,
}

impl SceneSounds {
    fn new(doc: &forge_gameplay::GameplayDocument, audio: &forge_gameplay::ZoneAudio) -> Self {
        let positions = audio
            .bindings
            .iter()
            .filter_map(|b| {
                let p = match b.target {
                    SoundTarget::Ambience { place } | SoundTarget::Music { place } => {
                        doc.places.iter().find(|p| p.id == place)?.position
                    }
                    SoundTarget::Effect { object } => doc.object(object)?.position,
                    _ => return None,
                };
                Some((b.target, p))
            })
            .collect();
        Self {
            area: doc.area_id,
            audio: audio.clone(),
            positions,
        }
    }
}

#[derive(Default)]
struct ConfirmedEffects {
    connection: Option<u32>,
    previous: BTreeMap<EntityId, bool>,
}

impl ConfirmedEffects {
    fn observe(
        &mut self,
        connection: u32,
        values: impl Iterator<Item = (EntityId, bool)>,
    ) -> BTreeSet<EntityId> {
        if self.connection != Some(connection) {
            self.connection = Some(connection);
            self.previous.clear();
        }
        let current = values.collect::<BTreeMap<_, _>>();
        let fired = current
            .iter()
            .filter_map(|(id, value)| {
                self.previous
                    .get(id)
                    .is_some_and(|last| last != value)
                    .then_some(*id)
            })
            .collect();
        self.previous = current;
        fired
    }
}

struct Listening<'a> {
    listener: Point,
    session: Option<&'a GameSession>,
    speech: Option<Request>,
    triggers: BTreeSet<EntityId>,
}

#[derive(bevy::ecs::system::SystemParam)]
struct SourceView<'w> {
    scene: Res<'w, SceneSounds>,
    runtime: Option<Res<'w, GameplayRuntime>>,
    client: Option<Res<'w, super::cooperative::client::Client>>,
}

impl SourceView<'_> {
    fn listening(
        &self,
        dialogue: Option<EntityId>,
        settings: &AudioPreferences,
        sounds: &mut MessageReader<SoundEffect>,
        network: &mut ConfirmedEffects,
    ) -> Option<Listening<'_>> {
        if let Some(client) = self.client.as_deref() {
            sounds.clear();
            let (connection, listener, node) = client.audio_listener(self.scene.area)?;
            let triggers = network.observe(
                connection,
                self.scene.positions.keys().filter_map(|target| {
                    let SoundTarget::Effect { object } = *target else {
                        return None;
                    };
                    Some((object, client.audio_object_state(object)?))
                }),
            );
            let speech = node.and_then(|node| {
                voice(&self.scene.audio, SoundTarget::Dialogue { node }, settings)
            });
            return Some(Listening {
                listener,
                session: None,
                speech,
                triggers,
            });
        }
        let session = self.runtime.as_deref().filter(|r| r.is_ready())?.session();
        let doc = session.document();
        if doc.area_id != self.scene.area {
            return None;
        }
        let listener = session.state().actors.get(&doc.player)?.position;
        let triggers = sounds
            .read()
            .filter_map(|s| (s.area == doc.area_id).then_some(s.object))
            .collect();
        let speech = solo_voice(session, dialogue, settings);
        Some(Listening {
            listener,
            session: Some(session),
            speech,
            triggers,
        })
    }
}

#[derive(Default)]
struct Mixer {
    network: ConfirmedEffects,
    layers: BTreeMap<SoundTarget, Layer>,
    clips: BTreeMap<ContentHash, output::Clip>,
}

pub(super) fn install(app: &mut App, loaded: &LoadedModuleZone) -> Result<(), String> {
    let Some(doc) = loaded.zone.head().corrections.gameplay.as_deref() else {
        return Ok(());
    };
    let Some(audio) = doc.audio.as_ref() else {
        return Ok(());
    };
    let mut mixer = Mixer::default();
    let mut seen = BTreeSet::new();
    let mut remaining = MAX_ZONE_SOUND_BYTES;
    for pin in doc.sound_pins() {
        let asset = loaded
            .manifest
            .assets
            .iter()
            .find(|asset| asset.asset_id == pin.asset_id && asset.sha256 == pin.sha256)
            .ok_or("Enregistrement absent des ressources du module.")?;
        if !seen.insert(pin.sha256) {
            continue;
        }
        let bytes = loaded.read_payload(&asset.file_path, remaining.min(MAX_SOUND_CLIP_BYTES))?;
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or("Budget audio dépassé.")?;
        let mime = match asset
            .file_path
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "wav" => "audio/wav",
            "ogg" => "audio/ogg",
            "flac" => "audio/flac",
            _ => return Err("Format audio non admis.".into()),
        };
        match output::Clip::from_bytes(&bytes, mime) {
            Ok(clip) => {
                mixer.clips.insert(pin.sha256, clip);
            }
            Err(error) => warn!(
                "Piste {} indisponible. Texte conservé. {error}",
                pin.asset_id
            ),
        }
    }
    app.insert_resource(SceneSounds::new(doc, audio))
        .add_message::<SoundEffect>()
        .init_resource::<SpokenLine>()
        .insert_non_send(mixer)
        .add_systems(PostUpdate, update);
    Ok(())
}

#[derive(Clone, Copy)]
struct Request {
    target: SoundTarget,
    hash: ContentHash,
    cause: Option<CommandId>,
    level: SoundLevel,
    fade_ms: u16,
    offset: Option<u64>,
    restart: bool,
}

impl Request {
    fn new(binding: &SoundBinding, level: SoundLevel) -> Option<Self> {
        Some(Self {
            target: binding.target,
            hash: binding.clip?.sha256,
            cause: None,
            level,
            fade_ms: binding.fade_ms,
            offset: None,
            restart: false,
        })
    }
}

fn solo_voice(
    session: &GameSession,
    dialogue: Option<EntityId>,
    settings: &AudioPreferences,
) -> Option<Request> {
    let doc = session.document();
    let (target, offset, cause) = if let Some(cue) = session.cinematic_presentation().ok()? {
        (
            SoundTarget::Cue { cue: cue.cue },
            Some(cue.cue_elapsed_ns),
            Some(session.state().cinematic.as_ref()?.cause),
        )
    } else {
        let view = session.dialogue_view(doc.player, dialogue?).ok()?;
        (SoundTarget::Dialogue { node: view.node }, None, None)
    };
    let mut request = voice(doc.audio.as_ref()?, target, settings)?;
    request.offset = offset;
    request.cause = cause;
    Some(request)
}

fn voice(
    audio: &forge_gameplay::ZoneAudio,
    target: SoundTarget,
    settings: &AudioPreferences,
) -> Option<Request> {
    let entry = audio.binding(target, &settings.language)?;
    let gain = fraction(entry.gain_percent) * fraction(settings.voice) * fraction(settings.master);
    Request::new(entry, SoundLevel { gain, pan: 0.0 }).filter(|_| gain > 0.0)
}

fn fraction(percent: u8) -> f32 {
    f32::from(percent) / 100.0
}

fn requests(
    scene: &SceneSounds,
    listening: Listening<'_>,
    right: Point,
    settings: &AudioPreferences,
    mixer: &Mixer,
) -> Vec<Request> {
    let Listening {
        listener,
        session,
        speech,
        triggers,
    } = listening;
    let audio = &scene.audio;
    let mut output = Vec::new();
    let mut music: Option<Request> = None;
    for entry in &audio.bindings {
        let mut restart = false;
        let (source, bus) = match entry.target {
            SoundTarget::Ambience { .. } | SoundTarget::Music { .. } => {
                let Some(position) = scene.positions.get(&entry.target) else {
                    continue;
                };
                (
                    *position,
                    if matches!(entry.target, SoundTarget::Music { .. }) {
                        settings.music
                    } else {
                        settings.effects
                    },
                )
            }
            SoundTarget::Effect { object } => {
                restart = triggers.contains(&object);
                if !restart
                    && mixer
                        .layers
                        .get(&entry.target)
                        .is_none_or(|layer| layer.player.is_none())
                {
                    continue;
                }
                let source = match session {
                    Some(game) => game.state().objects.get(&object).map(|o| o.position),
                    None => scene.positions.get(&entry.target).copied(),
                };
                let Some(position) = source else { continue };
                (position, settings.effects)
            }
            _ => continue,
        };
        let mut level = entry.spatial_level(listener, right, source);
        level.gain *= fraction(bus) * fraction(settings.master);
        if level.gain <= 0.0 {
            continue;
        }
        let Some(mut req) = Request::new(entry, level) else {
            continue;
        };
        req.restart = restart;
        if matches!(req.target, SoundTarget::Music { .. }) {
            if music.is_none_or(|old| req.level.gain > old.level.gain) {
                music = Some(req);
            }
        } else {
            output.push(req);
        }
    }
    output.sort_by(|a, b| {
        b.level
            .gain
            .total_cmp(&a.level.gain)
            .then(a.target.cmp(&b.target))
    });
    let mut priority = Vec::with_capacity(MAX_ACTIVE_SOUND_LAYERS);
    priority.extend(speech.filter(|req| mixer.clips.contains_key(&req.hash)));
    priority.extend(music.filter(|req| mixer.clips.contains_key(&req.hash)));
    priority.extend(
        output
            .into_iter()
            .filter(|req| mixer.clips.contains_key(&req.hash))
            .take(MAX_ACTIVE_SOUND_LAYERS.saturating_sub(priority.len())),
    );
    priority
}

fn approach(current: f32, goal: f32, seconds: f32, fade_ms: u16) -> f32 {
    if fade_ms == 0 {
        return goal;
    }
    let step = seconds.max(0.0) * 1000.0 / f32::from(fade_ms);
    current + (goal - current).clamp(-step, step)
}

impl Mixer {
    fn update(&mut self, wanted: &[Request], dt: f32) -> Option<SoundTarget> {
        let mut audible = None;
        self.layers.retain(|&target, layer| {
            if wanted.iter().any(|req| req.target == target) {
                return true;
            }
            if !target.loops() {
                return false;
            }
            layer.gain = approach(layer.gain, 0.0, dt, layer.fade_ms);
            layer.gain > f32::EPSILON
                && layer.player.as_mut().is_some_and(|player| {
                    matches!(
                        player.mix(layer.gain, layer.pan, None),
                        Ok(Status::Playing | Status::Waiting)
                    )
                })
        });
        for request in wanted {
            if !self.layers.contains_key(&request.target)
                && self.layers.len() >= MAX_ACTIVE_SOUND_LAYERS
            {
                let retired = self
                    .layers
                    .keys()
                    .find(|target| !wanted.iter().any(|r| r.target == **target))
                    .copied();
                if let Some(key) = retired {
                    self.layers.remove(&key);
                } else {
                    continue;
                }
            }
            if self.layers.get(&request.target).is_none_or(|entry| {
                entry.hash != request.hash || entry.cause != request.cause || request.restart
            }) {
                let Some(clip) = self.clips.get(&request.hash) else {
                    continue;
                };
                let player = clip
                    .play(request.target.loops(), request.offset)
                    .map_err(|error| {
                        warn!("Lecture indisponible pour {:?}. {error}", request.target);
                    })
                    .ok();
                self.layers.insert(
                    request.target,
                    Layer {
                        hash: request.hash,
                        cause: request.cause,
                        player,
                        gain: 0.0,
                        pan: 0.0,
                        fade_ms: request.fade_ms,
                    },
                );
            }
            let Some(entry) = self.layers.get_mut(&request.target) else {
                continue;
            };
            let Some(player) = &mut entry.player else {
                continue;
            };
            entry.gain = approach(entry.gain, request.level.gain, dt, entry.fade_ms);
            entry.pan = request.level.pan;
            let gain = if audible.is_some() && !request.target.is_voice() {
                entry.gain * 0.55
            } else {
                entry.gain
            };
            match player.mix(gain, entry.pan, request.offset) {
                Ok(Status::Playing) if request.target.is_voice() => audible = Some(request.target),
                Ok(Status::Playing | Status::Waiting) => {}
                Ok(Status::Finished) => entry.player = None,
                Ok(Status::Unavailable) => {
                    warn!(
                        "Le lecteur n’a pas pu reprendre la piste {:?}.",
                        request.target
                    );
                    entry.player = None;
                }
                Err(error) => {
                    warn!("Lecture interrompue pour {:?}. {error}", request.target);
                    entry.player = None;
                }
            }
        }
        audible
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy injects system parameters by value"
)]
fn update(
    mut mixer: NonSendMut<Mixer>,
    mut spoken: ResMut<SpokenLine>,
    mut sounds: MessageReader<SoundEffect>,
    view: SourceView,
    preferences: Option<Res<LocalPlayerPreferences>>,
    camera: Query<(&GlobalTransform, &Camera), With<Camera3d>>,
    time: Res<Time>,
) {
    let right = camera.iter().find(|(_, camera)| camera.is_active).map_or(
        Point::new(1.0, 0.0, 0.0),
        |(transform, _)| {
            let axis = transform.right();
            Point::new(axis.x, axis.y, axis.z)
        },
    );
    let defaults = AudioPreferences::default();
    let settings = preferences
        .as_deref()
        .map_or(&defaults, |prefs| &prefs.get().audio);
    let Some(listening) = view.listening(
        spoken.dialogue_actor,
        settings,
        &mut sounds,
        &mut mixer.network,
    ) else {
        sounds.clear();
        mixer.layers.clear();
        mixer.network = ConfirmedEffects::default();
        spoken.audible = None;
        return;
    };
    // An explicit mute wins over any remaining fade, including retiring loops.
    mixer.layers.retain(|target, _| {
        settings.master > 0
            && match target {
                SoundTarget::Music { .. } => settings.music > 0,
                SoundTarget::Ambience { .. } | SoundTarget::Effect { .. } => settings.effects > 0,
                _ => settings.voice > 0,
            }
    });
    let list = requests(&view.scene, listening, right, settings, &mixer);
    spoken.audible = mixer.update(&list, time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receiving_a_snapshot_twice_or_rejoining_cannot_replay_an_effect() {
        let mut edges = ConfirmedEffects::default();
        let door = EntityId::deterministic("door");
        let taken = EntityId::deterministic("item");
        let frame = |open, collected| [(door, open), (taken, collected)].into_iter();
        assert!(edges.observe(1, frame(false, true)).is_empty());
        assert_eq!(edges.observe(1, frame(true, true)), BTreeSet::from([door]));
        assert!(edges.observe(1, frame(true, true)).is_empty());
        assert!(edges.observe(2, frame(false, false)).is_empty());
        assert_eq!(
            edges.observe(2, frame(true, true)),
            BTreeSet::from([door, taken])
        );
    }
}
