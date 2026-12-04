use super::{
    ActionResult, CampaignQuest, CombatView, DialogueChoice, DialogueOffer,
    HOST_DISCONNECTED_REASON, Identity, Input, Intent, JournalPage, JournalStamp, Link, Player,
    Request, Response, Snapshot, default_player_count, identity,
    motion::{MotionDatagram, MotionInput},
    quic, valid_key, wall_us, wire_version,
};
use bevy::{
    input::InputSystems,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use bevy_rapier3d::prelude::ColliderDisabled;
use forge_core::EntityId;
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::gameplay::npc_collider;
use forge_engine::{
    PendingPlayerControlCommand, PlayerControlCommand, PlayerControllerSet, PlayerRuntimeSnapshot,
    PlayerSimulationReady,
    player_controller::{ForgePlayerCharacter, PlayerMotionState},
};
use forge_gameplay::{
    ActorRole, MAX_COOPERATIVE_PLAYERS, MIN_COOPERATIVE_PLAYERS, ObjectKind, QuestStatus,
};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    fs::OpenOptions,
    io::Write,
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    time::{Duration, Instant},
};

mod avatars;
mod story;
mod timing;

use super::scene_switch::Destination;

const MAX_REMOTE_PROJECTIONS: usize = 256;
const MAX_LOCAL_CORRECTIONS: usize = 256;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    address: SocketAddr,
    seat: usize,
    key: String,
    replay: Option<Replay>,
    #[serde(default)]
    replay_by_area: std::collections::BTreeMap<forge_core::AreaId, Replay>,
    quic_certificate: Option<String>,
    quic_certificate_pin: Option<[u8; 16]>,
    #[serde(default = "default_player_count")]
    player_count: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replay {
    report: PathBuf,
    capture: Option<PathBuf>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Step {
    Move {
        at_ms: u64,
        world_axis: [f32; 2],
    },
    MoveTo {
        at_ms: u64,
        position_xz: [f32; 2],
    },
    Pickup {
        at_ms: u64,
    },
    Cross {
        at_ms: u64,
    },
    Attack {
        at_ms: u64,
    },
    Talk {
        at_ms: u64,
    },
    ChooseDialogue {
        at_ms: u64,
        choice: usize,
    },
    Journal {
        at_ms: u64,
        #[serde(default)]
        index: usize,
    },
    Reconnect {
        at_ms: u64,
    },
    Capture {
        at_ms: u64,
    },
    Exit {
        at_ms: u64,
    },
}

impl Step {
    fn at(&self) -> u64 {
        match self {
            Self::Move { at_ms, .. }
            | Self::MoveTo { at_ms, .. }
            | Self::Pickup { at_ms }
            | Self::Cross { at_ms }
            | Self::Attack { at_ms }
            | Self::Talk { at_ms }
            | Self::ChooseDialogue { at_ms, .. }
            | Self::Journal { at_ms, .. }
            | Self::Reconnect { at_ms }
            | Self::Capture { at_ms }
            | Self::Exit { at_ms } => *at_ms,
        }
    }
}

#[derive(Clone, Copy)]
struct Object {
    id: EntityId,
    position: Vec3,
    half_extents: Vec3,
}

struct Npc {
    id: EntityId,
    name: String,
    position: Vec3,
    enemy_index: Option<usize>,
    max_vitality: u32,
    dialogue: Option<EntityId>,
}

#[derive(Resource)]
pub(in crate::module_game) struct Client {
    config: Config,
    identity: Identity,
    link: Option<Link>,
    quic: Option<quic::Client>,
    attempt: Option<quic::Attempt>,
    next_connect: Instant,
    last_snapshot_at: Instant,
    snapshot: Option<Snapshot>,
    sequence: u64,
    joined: u32,
    pending_action: Option<(Intent, Instant)>,
    awaiting_action: Option<(u64, Instant)>,
    last_action: Option<ActionResult>,
    objects: Vec<Object>,
    doors: Vec<Object>,
    passage_range_squared: f32,
    destination: Option<Destination>,
    replay_in_area: bool,
    npcs: Vec<Npc>,
    avatar_models: Vec<String>,
    enemy_count: usize,
    attack_range_squared: f32,
    combat: Option<CombatView>,
    story: story::Story,
    status: String,
    disconnected_by_host: bool,
    started: Instant,
    replay_started: Option<Instant>,
    step: usize,
    replay_axis: Vec2,
    replay_goal: Option<Vec2>,
    local_motion: Option<Motion>,
    motion_started_us: u64,
    samples: Vec<Measurement>,
    motion_confirmations: Vec<MotionConfirmation>,
    remote_projections: Vec<RemoteProjection>,
    remote_projections_truncated: bool,
    corrections: LocalCorrections,
    presentation_times: Option<timing::PresentationTimes>,
    events: Vec<Event>,
}

struct Motion {
    replay_step: usize,
    at: Instant,
    anchor: Vec3,
    sequence: Option<u64>,
    input_queued_at: Option<Instant>,
    displaced: bool,
    projected: bool,
    confirmed: bool,
}

#[derive(Serialize)]
struct Measurement {
    kind: &'static str,
    milliseconds: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    replay_step: Option<usize>,
}

impl Measurement {
    fn motion(kind: &'static str, motion: &Motion) -> Self {
        Self {
            kind,
            milliseconds: motion.at.elapsed().as_secs_f64() * 1000.0,
            replay_step: Some(motion.replay_step),
        }
    }
}

#[derive(Serialize)]
struct MotionConfirmation {
    replay_step: usize,
    input_sequence: u64,
    zone_tick: u64,
    applied_input: u64,
    elapsed_ms: f64,
    quic_rtt_ms: Option<f64>,
}

#[derive(Serialize)]
struct RemoteProjection {
    source_seat: usize,
    tick: u64,
    motion_started_unix_us: u64,
    projection_unix_us: u64,
}

impl RemoteProjection {
    fn elapsed_on_shared_clock_us(&self) -> Option<u32> {
        u32::try_from(
            self.projection_unix_us
                .checked_sub(self.motion_started_unix_us)?,
        )
        .ok()
        .filter(|elapsed| *elapsed < 2_000_000)
    }
}

#[derive(Default, Serialize)]
struct LocalCorrections {
    applied: Vec<LocalCorrection>,
    truncated: bool,
}

#[derive(Serialize)]
struct LocalCorrection {
    replay_elapsed_ms: f64,
    zone_tick: u64,
    applied_input: u64,
    displacement_m: f32,
}

#[derive(Serialize)]
struct Event {
    kind: &'static str,
    tick: u64,
    local: [f32; 3],
    remote: [f32; 3],
    inventory: Vec<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party_positions: Option<Vec<[f32; 3]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party_online: Option<Vec<bool>>,
    taken: usize,
    accepted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    combat: Option<CombatView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quests: Option<Vec<QuestStatus>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_quest: Option<CampaignQuest>,
}

#[derive(Component)]
struct RemotePlayer {
    seat: usize,
    motion_started_us: u64,
    anchor: Vec3,
    measured: bool,
}
#[derive(Component)]
struct SharedObject(EntityId);
#[derive(Component)]
struct SharedEnemy(usize);
#[derive(Component)]
struct Status;

impl Client {
    #[expect(
        clippy::too_many_lines,
        reason = "Admission validates connection, replay and presentation configuration before inserting state."
    )]
    pub(in crate::module_game) fn open(
        config: &[u8],
        module: &LoadedModuleZone,
        destination: Option<Destination>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut config: Config = serde_json::from_slice(config)?;
        let identity = identity(module)?;
        let replay_in_area = !config.replay_by_area.is_empty();
        if replay_in_area {
            if config.replay.is_some() || destination.is_none() {
                return Err("Le rejeu par carte exige une partie avec passages.".into());
            }
            config.replay = Some(
                config
                    .replay_by_area
                    .remove(&identity.area)
                    .ok_or("Scénario coopératif absent pour cette carte.")?,
            );
        }
        if (config.quic_certificate.is_none()
            && config.quic_certificate_pin.is_none()
            && !config.address.ip().is_loopback())
            || (config.quic_certificate.is_some() && config.quic_certificate_pin.is_some())
            || config.address.ip().is_unspecified()
            || config.address.port() == 0
            || !(MIN_COOPERATIVE_PLAYERS..=MAX_COOPERATIVE_PLAYERS).contains(&config.player_count)
            || config.seat >= config.player_count
            || !valid_key(&config.key)
        {
            return Err("Adresse, place et clé valides requises. Une adresse hors boucle locale exige un certificat de partie.".into());
        }
        let quic = match config.quic_certificate_pin {
            Some(pin) => Some(quic::Client::with_pin(pin)?),
            None => config
                .quic_certificate
                .as_deref()
                .map(quic::Client::new)
                .transpose()?,
        };
        if let Some(replay) = &config.replay {
            if !cfg!(feature = "qualification")
                || std::env::var_os("FORGE_COOPERATIVE_ROLE").is_some()
            {
                return Err("Le rejeu instrumenté est réservé aux essais du runtime.".into());
            }
            validate_replay(replay)?;
        }
        let document = module
            .zone
            .head()
            .corrections
            .gameplay
            .as_deref()
            .ok_or("La zone coopérative exige des règles de jeu.")?;
        let vec3 = |value: forge_core::Vec3| Vec3::new(value.x, value.y, value.z);
        let objects = document
            .objects
            .iter()
            .filter_map(|object| {
                matches!(object.kind, ObjectKind::Pickup { .. }).then_some(Object {
                    id: object.id,
                    position: vec3(object.position),
                    half_extents: vec3(object.physics.body_half_extents_m),
                })
            })
            .collect();
        let doors = document
            .objects
            .iter()
            .filter(|object| {
                module
                    .manifest
                    .passages
                    .iter()
                    .any(|passage| passage.source == identity.area && passage.door == object.id)
            })
            .map(|object| Object {
                id: object.id,
                position: vec3(object.position),
                half_extents: Vec3::new(0.60, 1.0, 0.08),
            })
            .collect();
        let mut enemy_count = 0;
        let npcs = document
            .actors
            .iter()
            .filter(|actor| actor.role != ActorRole::Player)
            .map(|actor| {
                let enemy_index = (actor.role == ActorRole::Enemy).then(|| {
                    let index = enemy_count;
                    enemy_count += 1;
                    index
                });
                Npc {
                    id: actor.id,
                    name: actor.name.clone(),
                    position: vec3(actor.position),
                    enemy_index,
                    max_vitality: actor.max_vitality,
                    dialogue: actor.dialogue,
                }
            })
            .collect();
        Ok(Self {
            config,
            identity,
            link: None,
            quic,
            attempt: None,
            next_connect: Instant::now(),
            last_snapshot_at: Instant::now(),
            snapshot: None,
            sequence: 0,
            joined: 0,
            pending_action: None,
            awaiting_action: None,
            last_action: None,
            objects,
            doors,
            passage_range_squared: document.profile.interaction_range_m.powi(2),
            destination,
            replay_in_area,
            npcs,
            avatar_models: avatars::models(module),
            enemy_count,
            attack_range_squared: document.profile.attack_range_m.powi(2),
            combat: None,
            story: story::Story::new(document),
            status: "Connexion…".into(),
            disconnected_by_host: false,
            started: Instant::now(),
            replay_started: None,
            step: 0,
            replay_axis: Vec2::ZERO,
            replay_goal: None,
            local_motion: None,
            motion_started_us: 0,
            samples: Vec::new(),
            motion_confirmations: Vec::new(),
            remote_projections: Vec::new(),
            remote_projections_truncated: false,
            corrections: LocalCorrections::default(),
            presentation_times: None,
            events: Vec::new(),
        })
    }

    pub(in crate::module_game) fn install(mut self, app: &mut App) {
        self.presentation_times = timing::install(app, self.config.replay.is_some());
        forge_engine::gameplay::visuals::project_replicas(app);
        if !self.avatar_models.is_empty() {
            avatars::install(app);
        }
        app.insert_resource(self)
            .add_systems(Startup, spawn)
            .add_systems(PreUpdate, (receive_state, project_combat).chain())
            .add_systems(
                Update,
                (project_remote, show_status, story::render_story).chain(),
            )
            .add_systems(
                FixedUpdate,
                replay_input
                    .after(super::super::scene::cancel_blocked_player_input)
                    .before(PlayerControllerSet::Drive),
            )
            .add_systems(FixedUpdate, send_input.after(PlayerControllerSet::Observe));
        if cfg!(feature = "qualification")
            && std::env::var_os("FORGE_COOP_QUALIFY_LATE_CONTROLS").as_deref()
                == Some(std::ffi::OsStr::new("1"))
        {
            app.add_systems(Update, controls.before(project_remote));
        } else {
            app.add_systems(
                PreUpdate,
                controls.after(InputSystems).after(project_combat),
            );
        }
    }

    fn connect(&mut self, now: Instant) -> std::io::Result<Option<Link>> {
        if self.disconnected_by_host {
            return Ok(None);
        }
        let mut link = if let Some(attempt) = self.attempt.as_mut() {
            match attempt.try_recv() {
                Ok(link) => {
                    self.attempt = None;
                    Link::Quic(link)
                }
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => return Ok(None),
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                    self.attempt = None;
                    return Err(std::io::Error::other("Connexion QUIC indisponible"));
                }
            }
        } else {
            if now < self.next_connect {
                return Ok(None);
            }
            self.next_connect = now + Duration::from_millis(400);
            if let Some(quic) = &self.quic {
                self.attempt = Some(quic.connect(self.config.address)?);
                return Ok(None);
            }
            let socket =
                TcpStream::connect_timeout(&self.config.address, Duration::from_millis(20))?;
            Link::new(socket)?
        };
        link.queue(&Request::Join {
            identity: self.identity.on_wire(self.config.player_count),
            seat: self.config.seat,
            key: self.config.key.clone(),
            player_count: (self.config.player_count > 2).then_some(self.config.player_count),
            follow_passages: self.destination.is_some(),
            campaign_journal: self.destination.is_some(),
        })?;
        self.last_snapshot_at = Instant::now();
        Ok(Some(link))
    }

    fn pickup_nearest(&mut self) {
        if self.pending_action.is_some() || self.awaiting_action.is_some() {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        let pickup = self
            .objects
            .iter()
            .filter(|object| self.config.replay.is_some() || !snapshot.taken.contains(&object.id))
            .filter(|object| position.distance_squared(object.position) <= 16.0)
            .min_by(|a, b| {
                position
                    .distance_squared(a.position)
                    .total_cmp(&position.distance_squared(b.position))
            })
            .map(|object| object.id);
        if let Some(object) = pickup {
            self.pending_action = Some((Intent::Pickup(object), Instant::now()));
        } else {
            self.status = "Aucun objet à portée.".into();
        }
    }

    fn nearest_passage(&self) -> Option<EntityId> {
        let snapshot = self.snapshot.as_ref()?;
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        self.doors
            .iter()
            .map(|door| (door.id, position.distance_squared(door.position)))
            .filter(|(_, distance)| *distance <= self.passage_range_squared)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(door, _)| door)
    }

    fn cross_nearest(&mut self) {
        if self.destination.is_none()
            || self.doors.is_empty()
            || self.pending_action.is_some()
            || self.awaiting_action.is_some()
        {
            return;
        }
        if let Some(door) = self.nearest_passage() {
            self.replay_axis = Vec2::ZERO;
            self.replay_goal = None;
            self.pending_action = Some((Intent::Cross(door), Instant::now()));
            self.status = "Passage en cours…".into();
        } else {
            self.status = "Approchez-vous de la porte.".into();
        }
    }

    fn nearest_enemy(&self) -> Option<(&Npc, u32)> {
        let combat = self.combat.as_ref()?;
        let snapshot = self.snapshot.as_ref()?;
        let position = Vec3::from_array(snapshot.players[self.config.seat].position);
        self.npcs
            .iter()
            .filter_map(|npc| {
                let vitality = *combat.enemy_vitality.get(npc.enemy_index?)?;
                let distance = npc.position.distance_squared(position);
                (vitality > 0 && distance <= self.attack_range_squared)
                    .then_some((npc, vitality, distance))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(npc, vitality, _)| (npc, vitality))
    }

    fn attack_nearest(&mut self) {
        if self.pending_action.is_some() || self.awaiting_action.is_some() || self.combat.is_none()
        {
            return;
        }
        if let Some((npc, _)) = self.nearest_enemy() {
            self.pending_action = Some((Intent::Attack(npc.id), Instant::now()));
            self.status = "Attaque en cours…".into();
        } else {
            self.status = "Aucun adversaire à portée.".into();
        }
    }

    fn event(&mut self, kind: &'static str, accepted: Option<bool>) {
        if self.config.replay.is_none() || self.events.len() >= 256 {
            return;
        }
        if let Some(snapshot) = &self.snapshot {
            self.events.push(Event {
                kind,
                tick: snapshot.tick,
                local: snapshot.players[self.config.seat].position,
                remote: snapshot.players[(self.config.seat + 1) % self.config.player_count]
                    .position,
                inventory: snapshot
                    .players
                    .iter()
                    .map(|player| player.inventory)
                    .collect(),
                party_positions: (self.config.player_count > 2).then(|| {
                    snapshot
                        .players
                        .iter()
                        .map(|player| player.position)
                        .collect()
                }),
                party_online: (self.config.player_count > 2).then(|| {
                    snapshot
                        .players
                        .iter()
                        .map(|player| player.online)
                        .collect()
                }),
                taken: snapshot.taken.len(),
                accepted,
                combat: self.combat.clone(),
                quests: self.story.states.clone(),
                campaign_quest: if kind == "campaign_quest" {
                    self.story.campaign_entry.clone()
                } else {
                    None
                },
            });
        }
    }
}

impl Client {
    pub(in crate::module_game) fn is_admitted(&self) -> bool {
        self.snapshot.is_some()
    }

    pub(in crate::module_game) fn blocks_player_movement(
        &self,
        keys: &ButtonInput<KeyCode>,
    ) -> bool {
        !self.is_admitted()
            || self.story.blocks_movement()
            || (keys.just_pressed(KeyCode::KeyT) && self.has_speakers())
            || (keys.just_pressed(KeyCode::KeyJ) && self.story.quest_count() > 0)
    }
}

fn validate_replay(replay: &Replay) -> Result<(), &'static str> {
    if replay.steps.is_empty()
        || replay.steps.len() > 100
        || !replay.report.is_absolute()
        || replay.report.exists()
        || replay
            .capture
            .as_ref()
            .is_some_and(|path| !path.is_absolute() || path.exists())
        || replay
            .steps
            .windows(2)
            .any(|pair| pair[0].at() > pair[1].at())
        || !matches!(replay.steps.last(), Some(Step::Exit { at_ms: 1..=120_000 }))
        || replay.steps.iter().any(|step| match step {
            Step::Move { world_axis, .. } => {
                let axis = Vec2::from_array(*world_axis);
                !axis.is_finite() || axis.length_squared() > 1.01
            }
            Step::MoveTo { position_xz, .. } => !Vec2::from_array(*position_xz).is_finite(),
            _ => false,
        })
    {
        return Err("Scénario coopératif invalide.");
    }
    Ok(())
}

fn spawn(
    mut commands: Commands,
    client: Res<Client>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fonts: ResMut<Assets<Font>>,
) {
    let capsule = meshes.add(Capsule3d::new(0.35, 1.10));
    let material = |materials: &mut Assets<StandardMaterial>, color| {
        materials.add(StandardMaterial {
            base_color: color,
            unlit: true,
            ..default()
        })
    };
    let remote = material(&mut materials, Color::srgb(0.14, 0.72, 0.55));
    for seat in (0..client.config.player_count).filter(|seat| *seat != client.config.seat) {
        let body = commands
            .spawn((
                RemotePlayer {
                    seat,
                    motion_started_us: 0,
                    anchor: Vec3::ZERO,
                    measured: true,
                },
                Mesh3d(capsule.clone()),
                MeshMaterial3d(remote.clone()),
                Visibility::Hidden,
            ))
            .id();
        if let Some(model) = client.avatar_models.get(seat) {
            avatars::spawn(&mut commands, body, &asset_server, model);
        }
    }
    let friendly = material(&mut materials, Color::srgb(0.31, 0.57, 0.90));
    let enemy = material(&mut materials, Color::srgb(0.70, 0.20, 0.16));
    for npc in &client.npcs {
        let material = if npc.enemy_index.is_some() {
            &enemy
        } else {
            &friendly
        };
        let mut body = commands.spawn((
            forge_engine::DomainEntityId(npc.id),
            forge_engine::gameplay::GameplayBody::default(),
            Mesh3d(capsule.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(npc.position),
        ));
        if let Some(index) = npc.enemy_index {
            body.insert((
                SharedEnemy(index),
                npc_collider(),
                ColliderDisabled,
                Visibility::Hidden,
            ));
        }
    }
    let stone = material(&mut materials, Color::srgb(0.90, 0.69, 0.25));
    for object in &client.objects {
        commands.spawn((
            SharedObject(object.id),
            forge_engine::DomainEntityId(object.id),
            forge_engine::gameplay::GameplayBody::default(),
            Mesh3d(meshes.add(Cuboid::from_size(object.half_extents * 2.0))),
            MeshMaterial3d(stone.clone()),
            Transform::from_translation(object.position),
        ));
    }
    if !client.doors.is_empty() {
        let timber = material(&mut materials, Color::srgb(0.48, 0.32, 0.17));
        for door in &client.doors {
            commands.spawn((
                forge_engine::DomainEntityId(door.id),
                forge_engine::gameplay::GameplayBody::default(),
                Mesh3d(meshes.add(Cuboid::from_size(door.half_extents * 2.0))),
                MeshMaterial3d(timber.clone()),
                Transform::from_translation(door.position),
            ));
        }
    }
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    commands.spawn((
        Status,
        Text::new("Connexion…"),
        TextFont {
            font: font.clone(),
            font_size: FontSize::Px(17.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: px(18.0),
            left: px(18.0),
            padding: UiRect::all(px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.92)),
    ));
    story::spawn_panel(&mut commands, font);
}

fn controls(
    mut commands: Commands,
    mut client: ResMut<Client>,
    keys: Res<ButtonInput<KeyCode>>,
    player: Res<PlayerRuntimeSnapshot>,
    graphics: Option<Res<super::super::graphics::GraphicsUi>>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::F2) || graphics.as_ref().is_some_and(|graphics| graphics.open) {
        client.story.close();
    } else if client.is_admitted() && !client.story_input(&keys) {
        if keys.just_pressed(KeyCode::KeyE) {
            client.pickup_nearest();
        }
        if keys.just_pressed(KeyCode::KeyF) {
            client.attack_nearest();
        }
        if keys.just_pressed(KeyCode::KeyP) {
            client.cross_nearest();
        }
    }
    if keys.just_pressed(KeyCode::KeyR) && !client.disconnected_by_host {
        reconnect(&mut client);
    }
    if client.config.replay.is_none() {
        return;
    }
    if client.started.elapsed() > Duration::from_secs(160) {
        error!("Cooperative replay deadline reached");
        exit.write(AppExit::error());
        return;
    }
    if client.replay_started.is_none()
        && client.snapshot.as_ref().is_some_and(|s| {
            if client.replay_in_area {
                s.players[client.config.seat].online
            } else {
                s.players.iter().all(|p| p.online)
            }
        })
    {
        client.replay_started = Some(Instant::now());
        if !client.replay_in_area {
            client.event("both_online", None);
        }
    }
    let Some(start) = client.replay_started else {
        return;
    };
    let index = client.step;
    let replay = client.config.replay.as_ref().expect("checked replay");
    let Some(step) = replay.steps.get(index) else {
        return;
    };
    if start.elapsed().as_millis() < u128::from(step.at()) {
        return;
    }
    match *step {
        Step::Move { world_axis, .. } => {
            let axis = Vec2::from_array(world_axis);
            client.replay_goal = None;
            if axis != Vec2::ZERO && client.replay_axis == Vec2::ZERO {
                client.local_motion = Some(Motion {
                    replay_step: index,
                    at: Instant::now(),
                    anchor: player.player_position,
                    sequence: None,
                    input_queued_at: None,
                    displaced: false,
                    projected: false,
                    confirmed: false,
                });
                client.motion_started_us = wall_us();
            }
            client.replay_axis = axis;
        }
        Step::MoveTo { position_xz, .. } => {
            client.replay_goal = Some(Vec2::from_array(position_xz));
            client.replay_axis = Vec2::ZERO;
        }
        Step::Pickup { .. } => client.pickup_nearest(),
        Step::Cross { .. } => client.cross_nearest(),
        Step::Attack { .. } => client.attack_nearest(),
        Step::Talk { .. } => client.open_dialogue(),
        Step::ChooseDialogue { choice, .. } => client.choose_dialogue(choice),
        Step::Journal { index, .. } => client.open_journal(index),
        Step::Reconnect { .. } => reconnect(&mut client),
        Step::Capture { .. } => {
            if let Some(path) = replay.capture.clone() {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
            }
        }
        Step::Exit { .. } => {
            client.event("exit", None);
            if let Err(error) = write_report(&client) {
                error!(%error, "Could not write cooperative replay");
                exit.write(AppExit::error());
            } else {
                exit.write(AppExit::Success);
            }
        }
    }
    client.step += 1;
}

fn reconnect(client: &mut Client) {
    client.event("disconnect", None);
    client.link = None;
    client.attempt = None;
    client.snapshot = None;
    client.next_connect = Instant::now() + Duration::from_millis(400);
    client.status = "Reconnexion…".into();
    client.combat = None;
    client.story.reset_connection();
    client.pending_action = None;
    client.awaiting_action = None;
}

fn replay_input(
    client: Res<Client>,
    snapshot: Res<PlayerRuntimeSnapshot>,
    mut pending: ResMut<PendingPlayerControlCommand>,
) {
    if client.config.replay.is_none() || client.snapshot.is_none() || client.story.blocks_movement()
    {
        return;
    }
    let axis = client.replay_goal.map_or(client.replay_axis, |goal| {
        let delta = goal - snapshot.player_position.xz();
        if delta.length_squared() > 0.12_f32.powi(2) {
            delta.normalize_or_zero()
        } else {
            Vec2::ZERO
        }
    });
    let local =
        Quat::from_rotation_y(-snapshot.camera_yaw_radians) * Vec3::new(axis.x, 0.0, axis.y);
    let _ = pending.submit(PlayerControlCommand {
        move_axis: Vec2::new(local.x, -local.z),
        ..default()
    });
}

// Extract the most recent authority state before this frame's fixed steps.
// Reading only in FixedUpdate makes a rendered frame wait for the next tick
// even when the transport already holds a newer snapshot.
#[expect(
    clippy::too_many_lines,
    reason = "Preserve the order of reliable state, motion datagrams and scene transitions within one receive pass."
)]
fn receive_state(
    mut client: ResMut<Client>,
    ready: Res<PlayerSimulationReady>,
    player: Res<PlayerRuntimeSnapshot>,
    visuals: Res<forge_engine::gameplay::visuals::GameplayVisualStatus>,
    mut local: Query<(&mut Transform, &mut PlayerMotionState), With<ForgePlayerCharacter>>,
    mut exit: MessageWriter<AppExit>,
) {
    let client = &mut *client;
    if !ready.0 || player.fixed_tick == 0 || visuals.ready < visuals.expected {
        return;
    }
    let now = Instant::now();
    let Some(mut link) = client.link.take() else {
        match client.connect(now) {
            Ok(link) => client.link = link,
            Err(error) => {
                debug!(%error, "Cooperative connection attempt failed");
                if matches!(client.status.as_str(), "Connexion…" | "Reconnexion…") {
                    client.status =
                        "Serveur injoignable. Vérifiez le réseau et le code d’invitation.".into();
                }
            }
        }
        return;
    };
    let Ok(replies) = link.receive::<Response>() else {
        reconnect(client);
        return;
    };
    let mut last = None;
    let mut combat = None;
    let mut quests = None;
    let mut journal_stamp = None;
    let mut journal_page = None;
    let mut dialogue = None;
    for response in replies {
        match response {
            Response::Snapshot(mut snapshot) => {
                if snapshot.players.len() != client.config.player_count {
                    reconnect(client);
                    client.status =
                        "Le nombre de places ne correspond pas à cette invitation.".into();
                    return;
                }
                if snapshot.combat.is_some() {
                    combat = snapshot.combat.take();
                }
                if snapshot.quests.is_some() {
                    quests = snapshot.quests.take();
                }
                if snapshot.journal.is_some() {
                    journal_stamp = snapshot.journal.take();
                }
                last = Some(snapshot);
            }
            Response::Dialogue { sequence, offer } => dialogue = Some((sequence, offer)),
            Response::Journal(page) => journal_page = Some(page),
            Response::Passage {
                sequence,
                destination,
            } => {
                if let Some(destination) = destination
                    && destination.manifest == client.identity.manifest
                    && destination.area != client.identity.area
                    && destination.version == wire_version(client.config.player_count)
                    && let Some(change) = client.destination.clone()
                {
                    if client.config.replay.is_some() && client.snapshot.is_some() {
                        client.event("passage", Some(true));
                        if let Err(error) = write_report(client) {
                            error!(%error, "Cooperative passage report failed");
                            exit.write(AppExit::error());
                            return;
                        }
                    }
                    change.select(destination);
                    exit.write(AppExit::Success);
                    return;
                }
                if client
                    .awaiting_action
                    .is_some_and(|(pending, _)| pending == sequence)
                {
                    client.awaiting_action = None;
                    client.status = "Passage refusé. Réessayez.".into();
                }
            }
            Response::Refused { reason } => {
                reconnect(client);
                client.disconnected_by_host = reason == HOST_DISCONNECTED_REASON;
                client.status = reason;
                return;
            }
        }
    }
    let quests_changed = quests.is_some();
    if let Some(states) = quests {
        let Some(states) = states
            .into_statuses()
            .filter(|states| states.len() == client.story.local_quest_count())
        else {
            reconnect(client);
            client.status = "Journal incompatible avec cette zone.".into();
            return;
        };
        client.story.states = Some(states);
    }
    let motion = match link.receive_motion() {
        Some(MotionDatagram::State(state)) => Some(state),
        _ => None,
    };
    if let Some(mut snapshot) = last {
        if !snapshot.players[client.config.seat].online {
            reconnect(client);
            return;
        }
        if combat.as_ref().is_some_and(|view| {
            view.enemy_vitality.len() != client.enemy_count
                || view.stamina.len() != client.config.player_count
        }) || (client.combat.is_none() && combat.is_none())
            || client.story.states.is_none()
        {
            reconnect(client);
            client.status = "État du combat incompatible avec cette zone.".into();
            return;
        }
        let changed = combat.is_some();
        if let Some(view) = combat {
            client.combat = Some(view);
        }
        if let Some(previous) = client.snapshot.as_ref().and_then(Snapshot::motion_state) {
            snapshot.apply_motion(&previous);
        }
        if let Some(motion) = motion {
            snapshot.apply_motion(&motion);
        }
        client.last_snapshot_at = now;
        accept_snapshot(client, snapshot, &link, &mut local);
        if changed {
            client.event("combat_state", None);
        }
    } else if let Some(motion) = motion
        && let Some(snapshot) = client.snapshot.as_mut()
        && snapshot.apply_motion(&motion)
    {
        let own = snapshot.players[client.config.seat];
        let tick = snapshot.tick;
        client.last_snapshot_at = now;
        apply_authoritative_motion(client, own, tick, false, &link, &mut local);
    }
    if quests_changed {
        client.event("quest_state", None);
    }
    if let Some(stamp) = journal_stamp {
        client.story.receive_stamp(stamp);
    }
    if let Some(page) = journal_page
        && client.story.receive_journal(page)
    {
        client.event("campaign_quest", None);
    }
    if let Some((sequence, offer)) = dialogue {
        client.receive_dialogue(sequence, offer);
    }
    if client.last_snapshot_at.elapsed() > Duration::from_secs(3) {
        reconnect(client);
        return;
    }
    client.link = Some(link);
}

fn send_input(
    mut client: ResMut<Client>,
    ready: Res<PlayerSimulationReady>,
    player: Res<PlayerRuntimeSnapshot>,
    visuals: Res<forge_engine::gameplay::visuals::GameplayVisualStatus>,
) {
    let client = &mut *client;
    if client.snapshot.is_none()
        || !ready.0
        || player.fixed_tick == 0
        || visuals.ready < visuals.expected
    {
        return;
    }
    let Some(mut link) = client.link.take() else {
        return;
    };
    if let Some(index) = client.story.journal_request.take()
        && link.queue(&Request::Journal { index }).is_err()
    {
        reconnect(client);
        return;
    }
    let command = player.applied_command;
    client.sequence += 1;
    if client.config.replay.is_some() {
        track_local(client, &player);
    }
    let pending = client.pending_action.take();
    let mut input = Input {
        sequence: client.sequence,
        axis: command.move_axis.to_array(),
        heading: player.camera_yaw_radians,
        sprint: command.sprint,
        jump: command.jump,
        motion_started_us: client.motion_started_us,
        ..default()
    };
    let mut crossing = None;
    if let Some((intent, _)) = pending {
        match intent {
            Intent::Pickup(object) => input.pickup = Some(object),
            Intent::Attack(target) => input.attack = Some(target),
            Intent::Talk(speaker) => input.talk = Some(speaker),
            Intent::ChooseDialogue(choice) => input.dialogue_choice = Some(choice),
            Intent::Cross(door) => crossing = Some(door),
        }
    }
    let queued = if let Some(door) = crossing {
        link.queue(&Request::Cross {
            sequence: input.sequence,
            door,
        })
    } else if link.supports_motion_datagrams() && pending.is_none() && !input.jump {
        link.queue_motion(&MotionDatagram::Input(MotionInput {
            sequence: input.sequence,
            axis: input.axis,
            heading: input.heading,
            sprint: input.sprint,
            motion_started_us: input.motion_started_us,
        }))
    } else {
        link.queue(&Request::Input(input))
    };
    if queued.is_ok() {
        if let Some((_, requested)) = pending {
            client.awaiting_action = Some((input.sequence, requested));
            if client.config.replay.is_some() {
                client.samples.push(Measurement {
                    kind: "action_intent_to_queue",
                    milliseconds: requested.elapsed().as_secs_f64() * 1000.0,
                    replay_step: None,
                });
            }
        }
        if let Some(motion) = &mut client.local_motion
            && motion.sequence == Some(input.sequence)
        {
            motion.input_queued_at = Some(Instant::now());
        }
        client.link = Some(link);
    } else {
        reconnect(client);
    }
}

fn accept_snapshot(
    client: &mut Client,
    snapshot: Snapshot,
    link: &Link,
    local: &mut Query<(&mut Transform, &mut PlayerMotionState), With<ForgePlayerCharacter>>,
) {
    let own = snapshot.players[client.config.seat];
    let joined = client.snapshot.is_none();
    let remote_transition = client.snapshot.as_ref().and_then(|previous| {
        previous
            .players
            .iter()
            .zip(&snapshot.players)
            .enumerate()
            .find_map(|(seat, (before, after))| {
                (seat != client.config.seat && before.online != after.online).then_some(
                    if after.online {
                        "remote_online"
                    } else {
                        "remote_offline"
                    },
                )
            })
    });
    apply_authoritative_motion(client, own, snapshot.tick, joined, link, local);
    client.snapshot = Some(snapshot);
    if let Some(event) = remote_transition {
        client.event(event, None);
    }
    if joined {
        #[cfg(feature = "qualification")]
        if client.destination.is_some() {
            println!("FORGE_COOP_AREA_READY {}", client.identity.area);
        }
        client.joined += 1;
        if client.joined == 1 {
            client.last_action = own.action;
        }
        client.status = "Partie rejointe".into();
        info!(
            seat = client.config.seat + 1,
            "Cooperative server admitted player"
        );
        client.event(if client.joined == 1 { "join" } else { "resume" }, None);
    }
    if let Some(action) = own.action
        && client
            .last_action
            .is_none_or(|previous| action.sequence > previous.sequence)
    {
        client.last_action = Some(action);
        let (kind, confirmation, message) = if action.dialogue_speaker.is_some() {
            (
                "dialogue_choice",
                "dialogue_confirmation",
                if action.accepted {
                    "Choix enregistré."
                } else {
                    "Choix indisponible. Parlez de nouveau au personnage."
                },
            )
        } else if action.attack_target.is_some() {
            (
                "attack",
                "attack_confirmation",
                if action.accepted {
                    "Coup porté."
                } else {
                    "Attaque refusée."
                },
            )
        } else {
            (
                "pickup",
                "pickup_confirmation",
                if action.accepted {
                    "Objet ramassé"
                } else {
                    "Ramassage refusé"
                },
            )
        };
        if let Some((sequence, requested)) = client.awaiting_action
            && action.sequence == sequence
        {
            client.awaiting_action = None;
            if client.config.replay.is_some() {
                client.samples.push(Measurement {
                    kind: confirmation,
                    milliseconds: requested.elapsed().as_secs_f64() * 1000.0,
                    replay_step: None,
                });
            }
        }
        client.status = message.into();
        client.event(kind, Some(action.accepted));
    }
}

fn apply_authoritative_motion(
    client: &mut Client,
    own: Player,
    zone_tick: u64,
    joined: bool,
    link: &Link,
    local: &mut Query<(&mut Transform, &mut PlayerMotionState), With<ForgePlayerCharacter>>,
) {
    client.sequence = client.sequence.max(own.applied);
    let authoritative = Vec3::from_array(own.position);
    if let Ok((mut transform, mut motion)) = local.single_mut() {
        let displacement = authoritative - transform.translation;
        if joined {
            transform.translation = authoritative;
            motion.horizontal_velocity = Vec3::ZERO;
            motion.vertical_velocity_mps = 0.0;
        } else if displacement.length_squared() > 0.75 * 0.75 {
            transform.translation = authoritative;
            if let Some(started) = client.replay_started {
                if client.corrections.applied.len() < MAX_LOCAL_CORRECTIONS {
                    client.corrections.applied.push(LocalCorrection {
                        replay_elapsed_ms: started.elapsed().as_secs_f64() * 1_000.0,
                        zone_tick,
                        applied_input: own.applied,
                        displacement_m: displacement.length(),
                    });
                } else {
                    client.corrections.truncated = true;
                }
            }
        }
    }
    if let Some(motion) = &mut client.local_motion
        && !motion.confirmed
        && let Some(input_sequence) = motion.sequence
        && own.applied >= input_sequence
    {
        motion.confirmed = true;
        let confirmed = Instant::now();
        let elapsed_ms = confirmed.duration_since(motion.at).as_secs_f64() * 1_000.0;
        client.samples.push(Measurement {
            kind: "server_confirmation",
            milliseconds: elapsed_ms,
            replay_step: Some(motion.replay_step),
        });
        let quic_rtt_ms = match link {
            Link::Quic(wire) => Some(wire.connection().rtt().as_secs_f64() * 1_000.0),
            Link::Tcp(_) => None,
        };
        client.motion_confirmations.push(MotionConfirmation {
            replay_step: motion.replay_step,
            input_sequence,
            zone_tick,
            applied_input: own.applied,
            elapsed_ms,
            quic_rtt_ms,
        });
        if let Some(queued) = motion.input_queued_at {
            client.samples.push(Measurement {
                kind: "input_queue_to_confirmation",
                milliseconds: confirmed.duration_since(queued).as_secs_f64() * 1_000.0,
                replay_step: Some(motion.replay_step),
            });
        }
    }
}

fn project_combat(
    mut commands: Commands,
    client: Res<Client>,
    mut enemies: Query<(Entity, &SharedEnemy, &mut Visibility, Has<ColliderDisabled>)>,
) {
    for (entity, enemy, mut visibility, disabled) in &mut enemies {
        let alive = client
            .combat
            .as_ref()
            .and_then(|view| view.enemy_vitality.get(enemy.0))
            .is_some_and(|vitality| *vitality > 0);
        let state = if alive {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != state {
            *visibility = state;
        }
        if alive && disabled {
            commands.entity(entity).remove::<ColliderDisabled>();
        } else if !alive && !disabled {
            commands.entity(entity).insert(ColliderDisabled);
        }
    }
}

fn track_local(client: &mut Client, player: &PlayerRuntimeSnapshot) {
    let Some(motion) = &mut client.local_motion else {
        return;
    };
    if player.applied_command.move_axis != Vec2::ZERO && motion.sequence.is_none() {
        motion.sequence = Some(client.sequence);
        client
            .samples
            .push(Measurement::motion("first_fixed_step", motion));
    }
    if motion.sequence.is_none() {
        return;
    }
    let displacement = player.player_position - motion.anchor;
    if !motion.displaced && displacement.xz().length_squared() >= 0.0005_f32.powi(2) {
        motion.displaced = true;
        client
            .samples
            .push(Measurement::motion("first_horizontal_displacement", motion));
    }
    if !motion.projected && displacement.length_squared() >= 0.015_f32.powi(2) {
        motion.projected = true;
        client
            .samples
            .push(Measurement::motion("local_projection", motion));
    }
}

fn project_remote(
    mut client: ResMut<Client>,
    time: Res<Time>,
    mut remote: Query<(
        &mut RemotePlayer,
        &mut Transform,
        &mut Visibility,
        Option<&mut avatars::Motion>,
    )>,
    mut objects: Query<(&SharedObject, &mut Visibility), Without<RemotePlayer>>,
) {
    let client = &mut *client;
    let Some(snapshot) = client.snapshot.as_ref() else {
        for (_, _, mut visible, motion) in &mut remote {
            *visible = Visibility::Hidden;
            if let Some(mut motion) = motion {
                *motion = avatars::Motion::default();
            }
        }
        return;
    };
    for (object, mut visibility) in &mut objects {
        *visibility = if snapshot.taken.contains(&object.0) {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
    let weight = (time.delta_secs() * 30.0).clamp(0.0, 1.0);
    for (mut observation, mut transform, mut visible, motion) in &mut remote {
        let player = snapshot.players[observation.seat];
        if !player.online {
            *visible = Visibility::Hidden;
            if let Some(mut motion) = motion {
                *motion = avatars::Motion::default();
            }
            continue;
        }
        let position = Vec3::from_array(player.position);
        if *visible == Visibility::Hidden {
            transform.translation = position;
            observation.motion_started_us = player.motion_started_us;
            observation.anchor = position;
            observation.measured = true;
        }
        if player.motion_started_us != observation.motion_started_us
            && player.motion_started_us != 0
        {
            observation.motion_started_us = player.motion_started_us;
            observation.anchor = transform.translation;
            observation.measured = false;
        }
        *visible = Visibility::Visible;
        let previous = transform.translation;
        transform.translation = previous.lerp(position, weight);
        if let Some(mut motion) = motion {
            motion.update(transform.translation - previous, time.delta_secs());
        }
        transform.rotation = Quat::from_rotation_y(player.heading);
        if !observation.measured
            && transform.translation.distance_squared(observation.anchor) >= 0.015_f32.powi(2)
        {
            if client.config.replay.is_some() {
                let projection_unix_us = wall_us();
                if projection_unix_us != 0 {
                    if client.remote_projections.len() == MAX_REMOTE_PROJECTIONS {
                        client.remote_projections_truncated = true;
                    } else {
                        let projection = RemoteProjection {
                            source_seat: observation.seat,
                            tick: snapshot.tick,
                            motion_started_unix_us: observation.motion_started_us,
                            projection_unix_us,
                        };
                        if let Some(elapsed) = projection.elapsed_on_shared_clock_us() {
                            client.samples.push(Measurement {
                                kind: "remote_projection",
                                milliseconds: f64::from(elapsed) / 1_000.0,
                                replay_step: None,
                            });
                        }
                        client.remote_projections.push(projection);
                    }
                }
            }
            observation.measured = true;
        }
    }
}

fn show_status(client: Res<Client>, mut label: Query<&mut Text, With<Status>>) {
    let Ok(mut label) = label.single_mut() else {
        return;
    };
    let Some(snapshot) = &client.snapshot else {
        let mut value = format!("Multijoueur · Hors connexion\n{}", client.status);
        if !client.disconnected_by_host {
            value.push_str("\nR Réessayer");
        }
        if label.0 != value {
            label.0 = value;
        }
        return;
    };
    let online = snapshot
        .players
        .iter()
        .filter(|player| player.online)
        .count();
    let inventory = snapshot.players[client.config.seat].inventory;
    let mut value = if client.destination.is_some() {
        let players = if online > 1 { "joueurs" } else { "joueur" };
        format!("{online} {players} dans la zone · Inventaire {inventory}")
    } else {
        format!(
            "Multijoueur · Connecté · {online}/{} · Inventaire {inventory}",
            client.config.player_count
        )
    };
    if let Some(combat) = &client.combat
        && client.enemy_count > 0
    {
        let _ = write!(value, " · Endurance {}", combat.stamina[client.config.seat]);
        if let Some((enemy, vitality)) = client.nearest_enemy() {
            let _ = write!(
                value,
                "\n{} · Vitalité {vitality}/{}",
                enemy.name, enemy.max_vitality
            );
        }
    }
    let _ = write!(value, "\n{} · E Ramasser", client.status);
    if client.nearest_passage().is_some() {
        value.push_str(" · P Franchir");
    }
    if client.enemy_count > 0 {
        value.push_str(" · F Attaquer");
    }
    if let Some(npc) = client.nearest_speaker() {
        let _ = write!(value, "\nT Parler à {}", npc.name);
    }
    if client.story.quest_count() > 0 {
        value.push_str(" · J Journal");
    }
    value.push_str(" · R Reconnecter");
    if label.0 != value {
        label.0 = value;
    }
}

fn write_report(client: &Client) -> std::io::Result<()> {
    let replay = client.config.replay.as_ref().expect("checked replay");
    let presentations = client
        .presentation_times
        .as_ref()
        .map(timing::PresentationTimes::take);
    let samples: Vec<_> = client
        .samples
        .iter()
        .chain(presentations.iter().flatten())
        .collect();
    let mut stream = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&replay.report)?;
    serde_json::to_writer_pretty(
        &mut stream,
        &serde_json::json!({
            "schema": "forge.cooperative-client-replay.v1",
            "pid": std::process::id(),
            "seat": client.config.seat,
            "identity": client.identity,
            "wire_version": wire_version(client.config.player_count),
            "joins": client.joined,
            "events": client.events,
            "samples": samples,
            "motion_confirmations": client.motion_confirmations,
            "remote_projections": client.remote_projections,
            "remote_projections_truncated": client.remote_projections_truncated,
            "replay_elapsed_ms": client.replay_started.map(|started| started.elapsed().as_secs_f64() * 1_000.0),
            "local_corrections": client.corrections,
        }),
    )?;
    stream.write_all(b"\n")
}

#[cfg(test)]
mod tests {
    use super::RemoteProjection;

    #[test]
    fn remote_projection_with_ahead_source_clock_does_not_report_zero_latency() {
        let mut projection = RemoteProjection {
            source_seat: 1,
            tick: 124,
            motion_started_unix_us: 2_000_000,
            projection_unix_us: 1_990_000,
        };
        assert_eq!(projection.elapsed_on_shared_clock_us(), None);
        projection.projection_unix_us = 2_039_203;
        assert_eq!(projection.elapsed_on_shared_clock_us(), Some(39_203));
        projection.projection_unix_us = 4_000_000;
        assert_eq!(projection.elapsed_on_shared_clock_us(), None);
    }
}
