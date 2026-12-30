//! An independently stepped, authoritative physics and gameplay world.
use super::campaign::{PendingDoorRequest, SeatProgress};
use super::party_wire::PartyIntent;
use super::{
    ActionResult, CombatView, DialogueOffer, DoorResult, DoorStates, Input, Intent, QuestStates,
};
use bevy::{asset::AssetPlugin, prelude::*, time::TimeUpdateStrategy, transform::TransformPlugin};
use bevy_rapier3d::prelude::{
    Collider, ColliderDisabled, KinematicCharacterController, KinematicCharacterControllerOutput,
    PhysicsSet, QueryFilter, RapierContext, ReadRapierContext,
};
use forge_core::{CommandId, EntityId};
use forge_delivery::module_runtime::LoadedModuleZone;
use forge_engine::PlayerControlCommand;
use forge_engine::gameplay::{npc_collider, observe_character_target};
use forge_engine::player_controller::{PlayerMotionState, character_controller};
use forge_gameplay::{
    ActionObservation, ActorObservation, ActorRole, EncounterPresence, GameAction, GameRequest,
    GameSession, GameplayEvent, MAX_COOPERATIVE_PLAYERS, ObjectKind, PartyCombatEvent,
    PhysicsFrame, QuestStatus,
};
use forge_project::PlayerControllerProfileDocument;
use forge_world::cell_streaming::{CellDetail, CellKey, CellStreamingPolicy, SampledCellSource};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

pub(super) const PERIOD: Duration = Duration::from_nanos(16_666_667);
const INPUT_TIMEOUT: Duration = Duration::from_millis(250);

pub(super) struct Seat {
    pub(super) actor: EntityId,
    pub(super) body: Option<Entity>,
    pub(super) online: bool,
    pub(super) input: Input,
    pub(super) action: Option<ActionResult>,
    pub(super) last_door: Option<DoorResult>,
    pub(super) pending_door: Option<PendingDoorRequest>,
    pub(super) pending_action: Option<(u64, Intent)>,
    pub(super) dialogue_reply: Option<(u64, Option<DialogueOffer>)>,
    pub(super) seen: Instant,
    pub(super) arrival: bool,
    pub(super) frozen: bool,
    pub(super) passage: Option<PassageCheck>,
    /// Authoritative party mutation result consumed by the hosting server.
    pub(super) party: Option<PartyResult>,
    /// Canonical return waiting for its campaign checkpoint. The body keeps the
    /// last published pose until the commit, and the observation must not
    /// overwrite the canonical anchor in the meantime.
    pub(super) return_pending: Option<ReturnPending>,
}

pub(super) struct PartyResult {
    pub(super) sequence: u64,
    pub(super) accepted: bool,
    /// Other seat that must be notified even when its party panel is closed.
    pub(super) notify: Option<usize>,
}

pub(super) struct ReturnPending {
    /// Last pose published before the canonical return.
    pub(super) position: forge_core::Vec3,
}

pub(super) struct PassageCheck {
    pub(super) sequence: u64,
    pub(super) door: EntityId,
    pub(super) permitted: bool,
}

impl Seat {
    pub(super) fn progress(&self) -> SeatProgress {
        SeatProgress {
            applied: self.input.sequence,
            heading: self.input.heading,
            action: self.action,
            arrival: self.arrival,
            pending_door: self.pending_door,
        }
    }
}

struct Enemy {
    actor: EntityId,
    body: Entity,
}

struct DoorBody {
    body: Entity,
    open: bool,
}

pub(super) struct DurableView {
    /// Projected only from the same confirmed gameplay checkpoint as door effects.
    pub(super) gesture_clock_ns: Option<u64>,
    pub(super) gestures: Vec<Option<super::gesture_phase::Sample<EntityId>>>,
    pub(super) inventory: Vec<u64>,
    pub(super) action: Vec<Option<ActionResult>>,
    pub(super) door_action: Vec<Option<DoorResult>>,
    pub(super) taken: Vec<EntityId>,
    pub(super) doors: DoorStates,
    pub(super) combat: CombatView,
    /// Confirmed quests projected for each seat. A personal quest never exposes
    /// another seat's status.
    pub(super) quests: Vec<QuestStates>,
    /// Confirmed (experience, rank) per seat.
    pub(super) progression: Vec<(u32, u32)>,
}

impl DurableView {
    fn read(session: &GameSession, seats: &[Seat], enemies: &[Enemy]) -> Self {
        let state = session.state();
        let rules = session.document().party_combat_rules();
        let combat_state = state
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.party_combat.as_ref());
        let candidates = seats
            .iter()
            .filter(|seat| seat.online && seat.body.is_some())
            .map(|seat| seat.actor)
            .collect::<Vec<_>>();
        let mut targets = vec![None; seats.len()];
        if let (Some(rules), Some(combat)) = (rules, combat_state) {
            for enemy in enemies {
                if let Some(player) =
                    session.select_threat_target(state, combat, rules, enemy.actor, &candidates)
                    && combat.threat_of(enemy.actor, player) > 0
                    && let Some(index) = seats.iter().position(|seat| seat.actor == player)
                {
                    targets[index].get_or_insert(enemy.actor);
                }
            }
        }
        Self {
            gesture_clock_ns: state
                .simulation
                .as_ref()
                .map(|simulation| simulation.elapsed_ns),
            gestures: seats
                .iter()
                .map(|seat| {
                    super::gesture_server::confirmed_projection(session, seat.actor, state.tick)
                })
                .collect(),
            inventory: inventory_counts(session, seats),
            action: seats.iter().map(|seat| seat.action).collect(),
            door_action: seats.iter().map(|seat| seat.last_door).collect(),
            taken: state
                .objects
                .iter()
                .filter_map(|(id, state)| state.consumed.then_some(*id))
                .collect(),
            doors: DoorStates::from_states(
                session
                    .document()
                    .objects
                    .iter()
                    .filter(|object| matches!(object.kind, ObjectKind::Door { .. }))
                    .map(|object| state.objects[&object.id].open),
            ),
            combat: CombatView {
                stamina: seats
                    .iter()
                    .map(|seat| state.actors[&seat.actor].stamina)
                    .collect(),
                vitality: seats
                    .iter()
                    .map(|seat| state.actors[&seat.actor].vitality)
                    .collect(),
                enemy_vitality: enemies
                    .iter()
                    .map(|enemy| {
                        let actor = &state.actors[&enemy.actor];
                        if actor.active { actor.vitality } else { 0 }
                    })
                    .collect(),
                targets,
            },
            quests: seats
                .iter()
                .map(|seat| projected_quests(session, seat.actor))
                .collect(),
            progression: seats
                .iter()
                .map(|seat| {
                    (
                        session.actor_experience(seat.actor).unwrap_or_default(),
                        session.actor_rank(seat.actor).unwrap_or(1),
                    )
                })
                .collect(),
        }
    }
}

fn projected_quests(session: &GameSession, actor: EntityId) -> QuestStates {
    QuestStates::from_statuses(session.document().quests.iter().map(|quest| {
        session
            .quest_status_for(actor, quest.id)
            .unwrap_or(QuestStatus::Available)
    }))
}

fn inventory_counts(session: &GameSession, seats: &[Seat]) -> Vec<u64> {
    seats
        .iter()
        .map(|seat| {
            session.state().actors[&seat.actor]
                .inventory
                .values()
                .map(|&quantity| u64::from(quantity))
                .sum()
        })
        .collect()
}

#[derive(Resource)]
pub(super) struct ZoneState {
    pub(super) seats: Vec<Seat>,
    pub(super) session: GameSession,
    enemies: Vec<Enemy>,
    doors: BTreeMap<EntityId, DoorBody>,
    profile: PlayerControllerProfileDocument,
    allow_actions: bool,
    pub(super) actions_changed: bool,
    frame_refusal: Option<String>,
}

impl ZoneState {
    /// Cancel an unconfirmed gesture before the returning seat can issue input.
    pub(super) fn interrupt_reconnecting_door(&mut self, index: usize) -> Result<bool, String> {
        let seat = self.seats.get(index).ok_or("Place coopérative absente.")?;
        let actor = seat.actor;
        let Some(pending) = seat.pending_door else {
            return Ok(false);
        };
        let gesture = self
            .session
            .state()
            .simulation
            .as_ref()
            .and_then(|simulation| simulation.door_gesture.as_ref())
            .ok_or("Geste de porte absent de la partie.")?
            .clone();
        if gesture.actor != actor
            || gesture.door != pending.door
            || gesture.open != pending.open
            || gesture.cause
                != CommandId::deterministic(format!("coop:{actor}:{}", pending.sequence))
        {
            return Err("Geste de porte et place coopérative incohérents.".into());
        }
        let request = GameRequest {
            actor,
            command_id: CommandId::deterministic(format!("coop-reconnect-door:{}", gesture.cause)),
            expected_sequence: self.session.state().sequence,
            action: GameAction::InterruptDoorGesture,
        };
        self.session
            .execute(
                &request,
                ActionObservation {
                    line_of_sight: true,
                    ..default()
                },
            )
            .map_err(|error| error.to_string())?;
        let seat = &mut self.seats[index];
        seat.pending_door = None;
        seat.action = Some(ActionResult {
            sequence: pending.sequence,
            accepted: false,
            attack_target: None,
            dialogue_speaker: None,
        });
        seat.last_door = Some(DoorResult {
            object: pending.door,
            open: pending.open,
            cancelled: true,
        });
        Ok(true)
    }

    pub(super) fn tick(&self) -> u64 {
        self.session.state().tick
    }

    pub(super) fn positions(&self) -> impl Iterator<Item = forge_core::Vec3> + '_ {
        self.seats
            .iter()
            .map(|seat| self.session.state().actors[&seat.actor].position)
    }

    pub(super) fn durable_view(&self) -> DurableView {
        DurableView::read(&self.session, &self.seats, &self.enemies)
    }

    pub(super) fn inventory_counts(&self) -> Vec<u64> {
        inventory_counts(&self.session, &self.seats)
    }

    pub(super) fn awaits_physics_revalidation(&self) -> bool {
        self.session.state().requires_physics_revalidation
    }
}

pub(super) struct Zone {
    app: App,
    name: String,
    terrain: TerrainCollisions,
}

#[cfg(any(test, feature = "qualification"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ContactTarget {
    Actor { id: EntityId },
    Terrain { cell: CellKey },
    Building { building: EntityId, part: EntityId },
    UnidentifiedCollider,
}

#[cfg(any(test, feature = "qualification"))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct SeatContacts {
    actor: EntityId,
    resident: bool,
    grounded: Option<bool>,
    collisions: Vec<ContactTarget>,
}

pub(super) struct PreparedTerrain {
    name: String,
    collisions: TerrainCollisions,
}

impl Zone {
    pub(super) fn new(
        loaded: &LoadedModuleZone,
        session: GameSession,
        roster: Vec<EntityId>,
        saved: &[SeatProgress],
        residence: &[forge_core::AreaId],
    ) -> Result<Self, String> {
        let terrain = Self::prepare_terrain(loaded)?;
        Self::from_prepared(loaded, session, roster, saved, residence, terrain)
    }

    pub(super) fn prepare_terrain(loaded: &LoadedModuleZone) -> Result<PreparedTerrain, String> {
        prepare_terrain(loaded)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Builds the zone, seats and derived caches in one ordered pass."
    )]
    pub(super) fn from_prepared(
        loaded: &LoadedModuleZone,
        session: GameSession,
        roster: Vec<EntityId>,
        saved: &[SeatProgress],
        residence: &[forge_core::AreaId],
        terrain: PreparedTerrain,
    ) -> Result<Self, String> {
        if roster.len() != saved.len() || roster.len() != residence.len() {
            return Err("Les places de la zone ne correspondent pas à la campagne.".into());
        }
        let head = loaded.zone.head();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(PERIOD));
        forge_engine::sampled_terrain_physics::register(&mut app);
        let PreparedTerrain { name, collisions } = terrain;
        let mut buildings = forge_engine::authoring_buildings::BuildingProjection::default();
        buildings.replace(app.world_mut(), head, false)?;
        let mut profile = forge_world::embedded_visual_valley_player_controller_profile()
            .map_err(|error| error.to_string())?;
        let mut motion = super::super::motion_profile()?;
        motion.standing_height_m = session.document().player_standing_height_m();
        motion.eye_height_m *=
            motion.standing_height_m / forge_engine::amphibious_locomotion::WALK_HEIGHT;
        profile.camera.pivot_height_m *=
            motion.standing_height_m / forge_engine::amphibious_locomotion::WALK_HEIGHT;
        forge_engine::amphibious_player::configure_player_profile_with_motion(&mut profile, motion);
        super::configure_motion_start(&mut profile, "authority")?;
        let seats = roster
            .into_iter()
            .zip(saved)
            .zip(residence)
            .map(|((actor, saved), area)| {
                let position = if saved.arrival {
                    session
                        .document()
                        .actor(actor)
                        .expect("authored seat")
                        .position
                } else {
                    session.state().actors[&actor].position
                };
                Seat {
                    actor,
                    body: (*area == session.document().area_id)
                        .then(|| spawn_player(app.world_mut(), &profile, position)),
                    online: false,
                    input: Input {
                        sequence: saved.applied,
                        heading: saved.heading,
                        ..default()
                    },
                    action: saved.action,
                    last_door: None,
                    pending_door: saved.pending_door,
                    pending_action: None,
                    dialogue_reply: None,
                    seen: Instant::now(),
                    arrival: saved.arrival && *area == session.document().area_id,
                    frozen: false,
                    passage: None,
                    party: None,
                    return_pending: None,
                }
            })
            .collect::<Vec<_>>();
        let doors = session
            .document()
            .objects
            .iter()
            .filter(|object| matches!(object.kind, ObjectKind::Door { .. }))
            .map(|object| {
                let current = &session.state().objects[&object.id];
                let half = object.physics.body_half_extents_m;
                let mut body = app.world_mut().spawn((
                    Collider::cuboid(half.x, half.y, half.z),
                    Transform::from_xyz(current.position.x, current.position.y, current.position.z)
                        .with_rotation(Quat::from_array(current.rotation_xyzw)),
                ));
                if current.open {
                    body.insert(ColliderDisabled);
                }
                (
                    object.id,
                    DoorBody {
                        body: body.id(),
                        open: current.open,
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        let enemies = session
            .document()
            .actors
            .iter()
            .filter(|actor| actor.role == ActorRole::Enemy)
            .map(|actor| {
                let current = &session.state().actors[&actor.id];
                let position = current.position;
                let mut body = app.world_mut().spawn((
                    npc_collider(),
                    Transform::from_xyz(position.x, position.y, position.z),
                ));
                if !current.active || current.vitality == 0 {
                    body.insert(ColliderDisabled);
                }
                Enemy {
                    actor: actor.id,
                    body: body.id(),
                }
            })
            .collect::<Vec<_>>();
        app.insert_resource(ZoneState {
            seats,
            session,
            enemies,
            doors,
            profile,
            allow_actions: false,
            actions_changed: false,
            frame_refusal: None,
        })
        .add_systems(
            FixedUpdate,
            (
                drive.before(PhysicsSet::SyncBackend),
                observe.after(PhysicsSet::Writeback),
            ),
        );
        let mut zone = Self {
            app,
            name,
            terrain: collisions,
        };
        zone.sync_terrain()?;
        zone.install_boundaries();
        Ok(zone)
    }

    /// Install the same finite-map planes as the client. Normal motion then
    /// stays inside the sampled grid and never retires every resident cell.
    fn install_boundaries(&mut self) {
        let limits =
            forge_engine::cell_streaming::physical_boundary_colliders(&self.terrain.policy);
        let world = self.app.world_mut();
        for (collider, transform) in limits {
            world.spawn((collider, transform, BoundaryCollider));
        }
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn depart(&mut self, seat: usize) -> bool {
        let mut interrupted = false;
        let body = {
            let mut state = self.state_mut();
            let actor = state.seats[seat].actor;
            if let Some(cast) = state
                .session
                .pending_casts()
                .into_iter()
                .find(|cast| cast.actor == actor)
            {
                let request = GameRequest {
                    command_id: CommandId::deterministic(format!(
                        "coop-depart-interrupt:{}:{}",
                        cast.id,
                        state.session.state().sequence
                    )),
                    expected_sequence: state.session.state().sequence,
                    actor,
                    action: GameAction::CancelEffect { instance: cast.id },
                };
                match state.session.execute(
                    &request,
                    ActionObservation {
                        line_of_sight: true,
                        ..default()
                    },
                ) {
                    Ok(_) => interrupted = true,
                    Err(error) => {
                        warn!(%error, "Cooperative cast could not be interrupted on departure");
                    }
                }
            }
            if let Some(gesture) = state
                .session
                .state()
                .simulation
                .as_ref()
                .and_then(|simulation| simulation.door_gesture.as_ref())
                .filter(|gesture| gesture.actor == actor)
                .cloned()
            {
                let request = GameRequest {
                    command_id: CommandId::deterministic(format!(
                        "coop-depart-door:{}",
                        gesture.cause
                    )),
                    expected_sequence: state.session.state().sequence,
                    actor,
                    action: GameAction::InterruptDoorGesture,
                };
                match state.session.execute(
                    &request,
                    ActionObservation {
                        line_of_sight: true,
                        ..default()
                    },
                ) {
                    Ok(_) => {
                        interrupted = true;
                        state.seats[seat].pending_door = None;
                    }
                    Err(error) => {
                        warn!(%error, "Cooperative door gesture could not be interrupted on departure");
                    }
                }
            }
            let seat = &mut state.seats[seat];
            seat.online = false;
            seat.pending_action = None;
            seat.dialogue_reply = None;
            seat.passage = None;
            seat.frozen = false;
            seat.arrival = false;
            seat.party = None;
            seat.return_pending = None;
            seat.body.take().expect("departing resident")
        };
        self.app.world_mut().despawn(body);
        interrupted
    }

    pub(super) fn arrive(&mut self, index: usize, progress: SeatProgress) {
        self.app
            .world_mut()
            .resource_scope(|world, mut state: Mut<ZoneState>| {
                let actor = state.seats[index].actor;
                let position = state
                    .session
                    .document()
                    .actor(actor)
                    .expect("authored seat")
                    .position;
                let body = spawn_player(world, &state.profile, position);
                let seat = &mut state.seats[index];
                assert!(seat.body.is_none());
                seat.body = Some(body);
                seat.input = Input {
                    sequence: progress.applied,
                    heading: progress.heading,
                    ..default()
                };
                seat.action = progress.action;
                seat.last_door = None;
                seat.pending_door = progress.pending_door;
                seat.online = false;
                seat.frozen = false;
                seat.arrival = progress.arrival;
                seat.party = None;
                seat.return_pending = None;
            });
    }

    pub(super) fn state(&self) -> &ZoneState {
        self.app.world().resource()
    }

    pub(super) fn state_mut(&mut self) -> Mut<'_, ZoneState> {
        self.app.world_mut().resource_mut()
    }

    #[cfg(test)]
    pub(super) fn door_collider_disabled(&self, object: EntityId) -> Option<bool> {
        let body = self.state().doors.get(&object)?.body;
        Some(self.app.world().get::<ColliderDisabled>(body).is_some())
    }

    #[cfg(any(test, feature = "qualification"))]
    pub(super) fn prime_qualification_clock(&mut self) {
        // Bevy's first real-time update initializes its clock without advancing time.
        // Prime that clock before injecting a numbered step, without running a frame.
        let mut time = self
            .app
            .world_mut()
            .resource_mut::<Time<bevy::time::Real>>();
        if time.last_update().is_none() {
            let startup = time.startup();
            time.update_with_instant(startup);
        }
    }

    #[cfg(any(test, feature = "qualification"))]
    pub(super) fn qualification_contacts(&self) -> Vec<SeatContacts> {
        use forge_engine::authoring_buildings::BuildingPartIdentity;

        let world = self.app.world();
        let state = self.state();
        let mut targets = BTreeMap::new();
        for seat in &state.seats {
            if let Some(body) = seat.body {
                targets.insert(body, ContactTarget::Actor { id: seat.actor });
            }
        }
        for enemy in &state.enemies {
            targets.insert(enemy.body, ContactTarget::Actor { id: enemy.actor });
        }
        for (&cell, &body) in &self.terrain.resident {
            targets.insert(body, ContactTarget::Terrain { cell });
        }
        state
            .seats
            .iter()
            .map(|seat| {
                let output = seat
                    .body
                    .and_then(|body| world.get::<KinematicCharacterControllerOutput>(body));
                let mut collisions = Vec::new();
                if let Some(output) = output {
                    for collision in &output.collisions {
                        let target = targets.get(&collision.entity).copied().unwrap_or_else(|| {
                            world.get::<BuildingPartIdentity>(collision.entity).map_or(
                                ContactTarget::UnidentifiedCollider,
                                |part| ContactTarget::Building {
                                    building: part.building,
                                    part: part.part,
                                },
                            )
                        });
                        collisions.push(target);
                    }
                }
                // Preserve repeated contacts, but ignore transient ECS identities and order.
                collisions.sort_unstable();
                SeatContacts {
                    actor: seat.actor,
                    resident: seat.body.is_some(),
                    grounded: output.map(|output| output.grounded),
                    collisions,
                }
            })
            .collect()
    }

    pub(super) fn step(&mut self, allow_actions: bool) -> Result<Option<bool>, String> {
        if self.state().awaits_physics_revalidation() {
            self.app
                .world_mut()
                .resource_scope(|world, zone: Mut<ZoneState>| {
                    for enemy in &zone.enemies {
                        let position = zone.session.state().actors[&enemy.actor].position;
                        if let Some(mut transform) = world.get_mut::<Transform>(enemy.body) {
                            transform.translation = Vec3::new(position.x, position.y, position.z);
                        }
                    }
                });
        }
        self.sync_terrain()?;
        let previous_tick = self.state().tick();
        let presence = {
            let mut state = self.state_mut();
            let state = &mut *state;
            state.allow_actions = allow_actions;
            state.actions_changed = false;
            let seats = state
                .seats
                .iter()
                .filter(|seat| seat.online && seat.body.is_some())
                .map(|seat| seat.actor)
                .collect();
            state
                .session
                .declare_zone_presence(EncounterPresence::from_seats(seats))
        };
        presence.map_err(|error| {
            format!(
                "Présence de zone refusée pour la zone {}. {error}",
                self.name
            )
        })?;
        self.app.update();
        let state = self.state();
        if let Some(refusal) = &state.frame_refusal {
            return Err(format!(
                "Observation physique refusée pour la zone {}. {refusal}",
                self.name
            ));
        }
        Ok((state.tick() != previous_tick).then_some(state.actions_changed))
    }

    fn sync_terrain(&mut self) -> Result<(), String> {
        let world = self.app.world_mut();
        let mut centers = [None; MAX_COOPERATIVE_PLAYERS];
        for (seat, center) in world.resource::<ZoneState>().seats.iter().zip(&mut centers) {
            *center = seat
                .body
                .and_then(|body| world.get::<Transform>(body))
                .and_then(|body| {
                    let point = body.translation;
                    self.terrain
                        .policy
                        .cell_at([f64::from(point.x), f64::from(point.z)])
                        .ok()
                });
        }
        if self.terrain.centers == centers {
            return Ok(());
        }
        let mut needed = BTreeSet::new();
        for center in centers.into_iter().flatten() {
            self.terrain.include_neighbours(center, &mut needed);
        }
        self.terrain.synchronize(world, &needed)?;
        self.terrain.centers = centers;
        Ok(())
    }

    pub(super) fn confirm_combat(&mut self, previous: &CombatView, current: &CombatView) {
        self.app
            .world_mut()
            .resource_scope(|world, zone: Mut<ZoneState>| {
                for ((enemy, previous), next) in zone
                    .enemies
                    .iter()
                    .zip(&previous.enemy_vitality)
                    .zip(&current.enemy_vitality)
                {
                    match (*previous == 0, *next == 0) {
                        (false, true) => {
                            world.entity_mut(enemy.body).insert(ColliderDisabled);
                        }
                        (true, false) => {
                            world.entity_mut(enemy.body).remove::<ColliderDisabled>();
                        }
                        _ => {}
                    }
                }
            });
    }

    pub(super) fn confirm_doors(&mut self) {
        self.app
            .world_mut()
            .resource_scope(|world, mut zone: Mut<ZoneState>| {
                let zone = &mut *zone;
                for (object, door) in &mut zone.doors {
                    let open = zone.session.state().objects[object].open;
                    if open == door.open {
                        continue;
                    }
                    door.open = open;
                    if open {
                        world.entity_mut(door.body).insert(ColliderDisabled);
                    } else {
                        world.entity_mut(door.body).remove::<ColliderDisabled>();
                    }
                }
            });
    }

    /// Project a canonical return once its campaign checkpoint is confirmed.
    /// Until then the body keeps the last published pose and the observation
    /// reports the canonical anchor, so no frame can overwrite the return.
    pub(super) fn commit_returns(&mut self) {
        self.app
            .world_mut()
            .resource_scope(|world, mut zone: Mut<ZoneState>| {
                for index in 0..zone.seats.len() {
                    if zone.seats[index].return_pending.is_none() {
                        continue;
                    }
                    let actor = zone.seats[index].actor;
                    let position = zone.session.state().actors[&actor].position;
                    let seat = &mut zone.seats[index];
                    seat.return_pending = None;
                    seat.frozen = false;
                    let Some(body) = seat.body else { continue };
                    if let Some(mut transform) = world.get_mut::<Transform>(body) {
                        transform.translation = Vec3::new(position.x, position.y, position.z);
                    }
                    if let Some(mut motion) = world.get_mut::<PlayerMotionState>(body) {
                        motion.horizontal_velocity = Vec3::ZERO;
                        motion.vertical_velocity_mps = 0.0;
                        motion.grounded = false;
                        motion.last_desired_translation = Vec3::ZERO;
                    }
                }
            });
    }
}

#[cfg(test)]
pub(in crate::module_game::cooperative) mod tests;

fn spawn_player(
    world: &mut World,
    profile: &PlayerControllerProfileDocument,
    position: forge_core::Vec3,
) -> Entity {
    world
        .spawn((
            Collider::capsule_y(
                profile.controller.capsule_half_segment_m,
                profile.controller.capsule_radius_m,
            ),
            character_controller(&profile.controller),
            PlayerMotionState::default(),
            Transform::from_xyz(position.x, position.y, position.z),
        ))
        .id()
}

struct TerrainCollisions {
    source: SampledCellSource,
    policy: CellStreamingPolicy,
    resident: BTreeMap<CellKey, Entity>,
    centers: [Option<CellKey>; MAX_COOPERATIVE_PLAYERS],
}

/// The four authoritative half-spaces closing the finite streamed grid.
#[derive(Component)]
struct BoundaryCollider;

impl TerrainCollisions {
    fn include_neighbours(&self, center: CellKey, needed: &mut BTreeSet<CellKey>) {
        for z in center.z.saturating_sub(1)..=(center.z + 1).min(self.policy.dimensions[1] - 1) {
            for x in center.x.saturating_sub(1)..=(center.x + 1).min(self.policy.dimensions[0] - 1)
            {
                needed.insert(CellKey { x, z });
            }
        }
    }

    fn synchronize(&mut self, world: &mut World, needed: &BTreeSet<CellKey>) -> Result<(), String> {
        let additions = needed
            .iter()
            .filter(|key| !self.resident.contains_key(key))
            .map(|&key| {
                let mesh = self.source.build(key, CellDetail::Full)?;
                let vertices = mesh.positions_m.into_iter().map(Vec3::from_array).collect();
                let collider =
                    Collider::trimesh(vertices, mesh.indices.as_chunks::<3>().0.to_vec())
                        .map_err(|error| error.to_string())?;
                Ok((key, collider))
            })
            .collect::<Result<Vec<_>, String>>()?;
        self.resident.retain(|key, entity| {
            if needed.contains(key) {
                true
            } else {
                world.despawn(*entity);
                false
            }
        });
        for (key, collider) in additions {
            let entity = world.spawn((collider, Transform::IDENTITY)).id();
            self.resident.insert(key, entity);
        }
        Ok(())
    }
}

fn prepare_terrain(loaded: &LoadedModuleZone) -> Result<PreparedTerrain, String> {
    let (terrain, _) = forge_world::river_projection::effective_terrain(loaded.zone.head())?;
    let prepared = super::super::streamed::prepare_with_imported(loaded, &terrain, None, None)?
        .ok_or("La coopération requiert un terrain échantillonné.")?;
    let source = SampledCellSource::new(prepared.plan, prepared.policy.clone(), 8)?;
    Ok(PreparedTerrain {
        name: terrain.name,
        collisions: TerrainCollisions {
            source,
            policy: prepared.policy,
            resident: BTreeMap::new(),
            centers: [None; MAX_COOPERATIVE_PLAYERS],
        },
    })
}

fn drive(
    mut zone: ResMut<ZoneState>,
    mut bodies: Query<(
        &mut PlayerMotionState,
        &mut KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
) {
    let zone = &mut *zone;
    for seat in &mut zone.seats {
        let Some(body) = seat.body else { continue };
        let (mut motion, mut controller, result) = bodies.get_mut(body).expect("resident player");
        motion.grounded = result.is_some_and(|output| output.grounded);
        let control = if seat.online && !seat.frozen && seat.seen.elapsed() <= INPUT_TIMEOUT {
            PlayerControlCommand {
                move_axis: Vec2::from_array(seat.input.axis),
                sprint: seat.input.sprint,
                jump: seat.input.jump,
                ..default()
            }
        } else {
            PlayerControlCommand {
                jump: seat.online && !seat.frozen && seat.input.jump,
                ..default()
            }
        };
        motion.drive(
            &mut controller,
            &zone.profile.controller,
            control,
            Quat::from_rotation_y(seat.input.heading),
            PERIOD.as_secs_f32(),
            false,
        );
        seat.input.jump = false;
    }
}

/// One authoritative observation per authored actor: physics owns the pose of an
/// active actor with a body; every other actor keeps the canonical session pose.
fn observed_position(
    canonical: forge_core::Vec3,
    active: bool,
    pose: Option<Vec3>,
) -> forge_core::Vec3 {
    match pose {
        Some(pose) if active => forge_core::Vec3::new(pose.x, pose.y, pose.z),
        _ => canonical,
    }
}

fn observe(
    mut zone: ResMut<ZoneState>,
    poses: Query<&Transform>,
    controllers: Query<(
        &KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
    rapier: ReadRapierContext,
) {
    let zone = &mut *zone;
    let Ok(context) = rapier.single() else { return };
    let actors: Vec<ActorObservation> = {
        let state = zone.session.state();
        zone.session
            .document()
            .actors
            .iter()
            .map(|authored| {
                let current = &state.actors[&authored.id];
                let body = zone
                    .seats
                    .iter()
                    .find(|seat| seat.actor == authored.id)
                    .and_then(|seat| seat.body)
                    .or_else(|| {
                        zone.enemies
                            .iter()
                            .find(|enemy| enemy.actor == authored.id)
                            .map(|enemy| enemy.body)
                    });
                let pose = if zone
                    .seats
                    .iter()
                    .any(|seat| seat.actor == authored.id && seat.return_pending.is_some())
                {
                    None
                } else {
                    body.and_then(|body| poses.get(body).ok())
                        .map(|pose| pose.translation)
                };
                ActorObservation {
                    actor: authored.id,
                    position: observed_position(current.position, current.active, pose),
                }
            })
            .collect()
    };
    let frame = PhysicsFrame {
        source_hash: zone.session.source_hash(),
        tick: zone.tick() + 1,
        simulation_step_ns: zone
            .session
            .document()
            .simulation
            .as_ref()
            .map(|_| 16_666_667),
        actors,
        objects: Vec::new(),
        contacts: Vec::new(),
        heat: Vec::new(),
        danger: Vec::new(),
    };
    if !guard_cinematic_closure(zone, &context, &frame) {
        return;
    }
    let receipt = match zone.session.advance_frame(&frame) {
        Ok(receipt) => receipt,
        Err(error) => {
            error!(%error, "Cooperative physics frame refused");
            zone.frame_refusal = Some(error.to_string());
            return;
        }
    };
    zone.frame_refusal = None;
    zone.actions_changed |= !receipt.events.is_empty();
    for seat in &mut zone.seats {
        if seat.body.is_some() {
            seat.arrival = false;
        }
    }
    if zone.allow_actions && !zone.awaits_physics_revalidation() {
        zone.actions_changed |= recover_defeated(zone, &poses);
        zone.actions_changed |= execute_actions(zone, &poses, &controllers, &context);
        zone.actions_changed |= complete_due_doors(zone, &poses, &controllers, &context);
        zone.actions_changed |= complete_due_casts(zone, &poses, &context);
    }
}

fn guard_cinematic_closure(
    zone: &mut ZoneState,
    context: &RapierContext,
    frame: &PhysicsFrame,
) -> bool {
    if let Some(playback) = zone.session.state().cinematic.clone()
        && zone
            .session
            .document()
            .cinematics
            .as_ref()
            .is_some_and(|cinematics| {
                cinematics.sequences.iter().any(|sequence| {
                    sequence.id == playback.sequence && sequence.finish_script.is_some()
                })
            })
    {
        let clearance = closing_door_clearance(zone, context);
        let mut candidate = zone.session.clone();
        if candidate.advance_frame(frame).is_ok()
            && !forge_engine::gameplay::door_closures_are_clear(&zone.session, &candidate, |door| {
                clearance.get(&door).copied().unwrap_or(false)
            })
        {
            let request = GameRequest {
                command_id: CommandId::deterministic(format!(
                    "coop-door-safety/cinematic/{}",
                    playback.cause
                )),
                expected_sequence: zone.session.state().sequence,
                actor: zone.session.document().player,
                action: GameAction::InterruptCinematic,
            };
            if let Err(error) = zone.session.execute(
                &request,
                ActionObservation {
                    line_of_sight: true,
                    ..default()
                },
            ) {
                zone.frame_refusal = Some(error.to_string());
                return false;
            }
            zone.actions_changed = true;
        }
    }
    true
}

#[expect(
    clippy::too_many_lines,
    reason = "The ordered action dispatch operates on one authoritative zone and campaign transaction."
)]
fn execute_actions(
    zone: &mut ZoneState,
    poses: &Query<&Transform>,
    controllers: &Query<(
        &KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
    context: &RapierContext,
) -> bool {
    let door_clearance = closing_door_clearance(zone, context);
    let online_bodies = zone
        .seats
        .iter()
        .filter(|seat| seat.body.is_some() && seat.online)
        .map(|seat| (seat.actor, seat.body.expect("online body")))
        .collect::<BTreeMap<EntityId, Entity>>();
    let seat_of = zone
        .seats
        .iter()
        .enumerate()
        .map(|(index, seat)| (seat.actor, index))
        .collect::<BTreeMap<EntityId, usize>>();
    let mut changed = false;
    let mut returned = Vec::new();
    for seat in &mut zone.seats {
        let Some(body) = seat.body else { continue };
        if seat.frozen || returned.contains(&seat.actor) {
            continue;
        }
        if let Some((sequence, intent)) = seat.pending_action.take() {
            if let Intent::SetDoor { door, open } = &intent
                && !open
                && !door_clearance.get(door).copied().unwrap_or(false)
            {
                seat.action = Some(ActionResult {
                    sequence,
                    accepted: false,
                    attack_target: None,
                    dialogue_speaker: None,
                });
                seat.last_door = Some(DoorResult {
                    object: *door,
                    open: *open,
                    cancelled: false,
                });
                changed = true;
                continue;
            }
            if let Intent::CancelDoor { door, open } = intent
                && seat
                    .pending_door
                    .is_none_or(|pending| pending.door != door || pending.open != open)
            {
                seat.action = Some(ActionResult {
                    sequence,
                    accepted: false,
                    attack_target: None,
                    dialogue_speaker: None,
                });
                seat.last_door = Some(DoorResult {
                    object: door,
                    open,
                    cancelled: true,
                });
                changed = true;
                continue;
            }
            let (action, observation, attack_target, dialogue_speaker, door_action) = match intent {
                Intent::Pickup(object) => {
                    let pose = poses.get(body).expect("resident player").translation;
                    let visible = zone
                        .session
                        .state()
                        .objects
                        .get(&object)
                        .is_some_and(|target| {
                            line_of_sight(context, pose, target.position, body, None)
                        });
                    (
                        GameAction::Pickup { object },
                        ActionObservation {
                            line_of_sight: visible,
                            ..default()
                        },
                        None,
                        None,
                        None,
                    )
                }
                Intent::Attack(target) => {
                    let observation = zone
                        .enemies
                        .iter()
                        .find(|enemy| enemy.actor == target)
                        .and_then(|enemy| {
                            let position = poses.get(enemy.body).ok()?.translation;
                            let (controller, output) = controllers.get(body).ok()?;
                            Some(observe_character_target(
                                context, body, enemy.body, position, controller, output,
                            ))
                        })
                        .unwrap_or_default();
                    (
                        GameAction::Attack { target },
                        observation,
                        Some(target),
                        None,
                        None,
                    )
                }
                Intent::Talk(speaker) => {
                    let visible = speaker_visible(
                        &zone.session,
                        &zone.enemies,
                        body,
                        speaker,
                        poses,
                        context,
                    );
                    let offer = if visible && zone.session.state().actors[&seat.actor].vitality > 0
                    {
                        zone.session
                            .dialogue_view(seat.actor, speaker)
                            .ok()
                            .map(|view| DialogueOffer {
                                speaker,
                                node: view.node,
                                choices: view.choices.into_iter().map(|choice| choice.id).collect(),
                            })
                    } else {
                        None
                    };
                    seat.dialogue_reply = Some((sequence, offer));
                    continue;
                }
                Intent::ChooseDialogue(choice) => (
                    GameAction::ChooseDialogue {
                        speaker: choice.speaker,
                        node: choice.node,
                        choice: choice.choice,
                    },
                    ActionObservation {
                        line_of_sight: speaker_visible(
                            &zone.session,
                            &zone.enemies,
                            body,
                            choice.speaker,
                            poses,
                            context,
                        ),
                        ..default()
                    },
                    None,
                    Some(choice.speaker),
                    None,
                ),
                Intent::SetDoor { door, open } => {
                    let pose = poses.get(body).expect("resident player").translation;
                    let expected = zone.doors.get(&door).map(|door| door.body);
                    let visible = zone
                        .session
                        .state()
                        .objects
                        .get(&door)
                        .is_some_and(|target| {
                            line_of_sight(context, pose, target.position, body, expected)
                        });
                    (
                        GameAction::SetDoor { object: door, open },
                        ActionObservation {
                            line_of_sight: visible,
                            ..default()
                        },
                        None,
                        None,
                        Some(DoorResult {
                            object: door,
                            open,
                            cancelled: false,
                        }),
                    )
                }
                Intent::CancelDoor { door, open } => (
                    GameAction::InterruptDoorGesture,
                    ActionObservation {
                        line_of_sight: true,
                        ..default()
                    },
                    None,
                    None,
                    Some(DoorResult {
                        object: door,
                        open,
                        cancelled: true,
                    }),
                ),
                Intent::Cross(door) => {
                    if seat.pending_door.is_some() {
                        seat.passage = Some(PassageCheck {
                            sequence,
                            door,
                            permitted: false,
                        });
                        continue;
                    }
                    let origin = poses.get(body).expect("resident player").translation;
                    let expected = zone.doors.get(&door).map(|door| door.body);
                    let actor = &zone.session.state().actors[&seat.actor];
                    let permitted =
                        actor.active
                            && actor.vitality > 0
                            && zone.session.document().object(door).is_some_and(|object| {
                                matches!(object.kind, ObjectKind::Door { .. })
                            })
                            && zone
                                .session
                                .state()
                                .objects
                                .get(&door)
                                .is_some_and(|object| {
                                    let target = Vec3::new(
                                        object.position.x,
                                        object.position.y,
                                        object.position.z,
                                    );
                                    !object.destroyed
                                        && !object.in_motion
                                        && (origin - target).length()
                                            <= zone.session.document().profile.interaction_range_m
                                        && line_of_sight(
                                            context,
                                            origin,
                                            object.position,
                                            body,
                                            expected,
                                        )
                                });
                    seat.passage = Some(PassageCheck {
                        sequence,
                        door,
                        permitted,
                    });
                    continue;
                }
                Intent::Party(intent) => {
                    let actor = seat.actor;
                    let origin = poses.get(body).expect("resident player").translation;
                    let observation = party_observation(
                        &zone.session,
                        &online_bodies,
                        &zone.enemies,
                        poses,
                        context,
                        actor,
                        body,
                        origin,
                        intent,
                    );
                    let notify = party_other_seat(&zone.session, &seat_of, actor, intent);
                    let expected_sequence = zone.session.state().sequence;
                    let request = intent.request(actor, sequence, expected_sequence);
                    let result = zone.session.execute(&request, observation);
                    let accepted = result.is_ok();
                    if let Ok(receipt) = &result {
                        collect_returns(&mut returned, &receipt.events);
                    }
                    seat.party = Some(PartyResult {
                        sequence,
                        accepted,
                        notify: accepted.then_some(notify).flatten(),
                    });
                    changed |= accepted;
                    continue;
                }
            };
            let request = GameRequest {
                actor: seat.actor,
                command_id: CommandId::deterministic(format!("coop:{}:{}", seat.actor, sequence)),
                expected_sequence: zone.session.state().sequence,
                action,
            };
            let mut candidate = zone.session.clone();
            if candidate.execute(&request, observation).is_ok()
                && !forge_engine::gameplay::door_closures_are_clear(
                    &zone.session,
                    &candidate,
                    |door| door_clearance.get(&door).copied().unwrap_or(false),
                )
            {
                seat.action = Some(ActionResult {
                    sequence,
                    accepted: false,
                    attack_target,
                    dialogue_speaker,
                });
                seat.last_door = door_action;
                changed = true;
                continue;
            }
            let result = zone.session.execute(&request, observation);
            let accepted = result.is_ok();
            if let (GameAction::SetDoor { object, open }, Ok(receipt)) = (&request.action, &result)
                && receipt.events.is_empty()
                && zone
                    .session
                    .document()
                    .simulation
                    .as_ref()
                    .is_some_and(|simulation| simulation.door_gestures.contains_key(object))
            {
                seat.pending_door = Some(PendingDoorRequest {
                    sequence,
                    door: *object,
                    open: *open,
                });
                seat.action = None;
                seat.last_door = None;
                changed = true;
                continue;
            }
            if accepted && matches!(intent, Intent::CancelDoor { .. }) {
                seat.pending_door = None;
            }
            if let Ok(receipt) = &result {
                collect_returns(&mut returned, &receipt.events);
            }
            seat.action = Some(ActionResult {
                sequence,
                accepted,
                attack_target,
                dialogue_speaker,
            });
            seat.last_door = door_action;
            changed = true;
        }
    }
    mark_returns(&mut zone.seats, poses, &returned);
    changed
}

fn closing_door_clearance(zone: &ZoneState, context: &RapierContext) -> BTreeMap<EntityId, bool> {
    let mut requested = zone
        .seats
        .iter()
        .filter_map(|seat| match seat.pending_action {
            Some((_, Intent::SetDoor { door, open: false })) => Some(door),
            _ => seat
                .pending_door
                .filter(|pending| !pending.open)
                .map(|pending| pending.door),
        })
        .collect::<BTreeSet<_>>();
    if zone.session.state().cinematic.is_some()
        || zone
            .seats
            .iter()
            .any(|seat| matches!(seat.pending_action, Some((_, Intent::ChooseDialogue(_)))))
    {
        requested.extend(zone.doors.keys().copied());
    }
    if requested.is_empty() {
        return BTreeMap::new();
    }
    let actors = zone
        .seats
        .iter()
        .filter_map(|seat| seat.body.map(|body| (seat.actor, body)))
        .chain(zone.enemies.iter().map(|enemy| (enemy.actor, enemy.body)))
        .filter(|(id, _)| {
            zone.session
                .state()
                .actors
                .get(id)
                .is_some_and(|actor| actor.active && actor.vitality > 0)
        })
        .collect::<Vec<_>>();
    requested
        .iter()
        .map(|id| {
            let clear = (|| {
                let definition = zone.session.document().object(*id)?;
                let state = zone.session.state().objects.get(id)?;
                let half = definition.physics.body_half_extents_m;
                let mut door =
                    bevy_rapier3d::rapier::prelude::ColliderBuilder::cuboid(half.x, half.y, half.z)
                        .build();
                door.set_translation(Vec3::new(
                    state.position.x,
                    state.position.y,
                    state.position.z,
                ));
                door.set_rotation(Quat::from_array(state.rotation_xyzw));
                Some(
                    actors.iter().all(|(_, entity)| {
                        context
                            .colliders
                            .entity2collider()
                            .get(entity)
                            .and_then(|handle| context.colliders.colliders.get(*handle))
                            .is_some_and(|actor| {
                                forge_engine::gameplay::door_shape_is_clear(actor, &door)
                            })
                    }) && friendly_door_clearance(&zone.session, &door),
                )
            })()
            .unwrap_or(false);
            (*id, clear)
        })
        .collect()
}

/// Friendly NPCs have no server collider; compare the confirmed domain pose
/// to the same virtual NPC capsule used by the cooperative physics adapter.
fn friendly_door_clearance(
    session: &GameSession,
    door: &bevy_rapier3d::rapier::prelude::Collider,
) -> bool {
    session
        .document()
        .actors
        .iter()
        .filter(|actor| actor.role == ActorRole::Friendly)
        .all(|actor| {
            let Some(state) = session.state().actors.get(&actor.id) else {
                return false;
            };
            if !state.active || state.vitality == 0 {
                return true;
            }
            let shape = forge_engine::gameplay::npc_collider().raw;
            let mut capsule = bevy_rapier3d::rapier::prelude::ColliderBuilder::new(shape).build();
            capsule.set_translation(Vec3::new(
                state.position.x,
                state.position.y,
                state.position.z,
            ));
            forge_engine::gameplay::door_shape_is_clear(&capsule, door)
        })
}

fn complete_due_doors(
    zone: &mut ZoneState,
    poses: &Query<&Transform>,
    controllers: &Query<(
        &KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
    context: &RapierContext,
) -> bool {
    let Some(simulation) = zone.session.state().simulation.as_ref() else {
        return false;
    };
    let Some(gesture) = simulation.door_gesture.clone() else {
        return false;
    };
    let Some(index) = zone
        .seats
        .iter()
        .position(|seat| seat.actor == gesture.actor)
    else {
        return false;
    };
    let Some(pending) = zone.seats[index].pending_door else {
        return false;
    };
    if pending.door != gesture.door || pending.open != gesture.open {
        return false;
    }
    let Some(definition) = zone
        .session
        .document()
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.door_gestures.get(&gesture.door))
    else {
        return false;
    };
    let elapsed = simulation.elapsed_ns.saturating_sub(gesture.started_at_ns);
    let interrupted = !zone.seats[index].online
        || zone.seats[index].body.is_none()
        || elapsed > u64::from(definition.duration_ms) * 1_000_000;
    if !interrupted && elapsed < u64::from(definition.contact_ms) * 1_000_000 {
        return false;
    }
    let observation = if interrupted {
        ActionObservation {
            line_of_sight: true,
            ..default()
        }
    } else {
        let Some(observation) =
            door_contact_observation(zone, index, &gesture, poses, controllers, context)
        else {
            return false;
        };
        observation
    };
    let request = GameRequest {
        actor: gesture.actor,
        command_id: CommandId::deterministic(format!(
            "coop-door-finish:{}:{interrupted}",
            gesture.cause
        )),
        expected_sequence: zone.session.state().sequence,
        action: if interrupted {
            GameAction::InterruptDoorGesture
        } else {
            GameAction::SetDoor {
                object: gesture.door,
                open: gesture.open,
            }
        },
    };
    let Ok(receipt) = zone.session.execute(&request, observation) else {
        return false;
    };
    let confirmed = !interrupted && receipt.events.iter().any(|event| matches!(event, GameplayEvent::DoorChanged { object, open } if *object == gesture.door && *open == gesture.open));
    let seat = &mut zone.seats[index];
    seat.pending_door = None;
    seat.action = Some(ActionResult {
        sequence: pending.sequence,
        accepted: confirmed,
        attack_target: None,
        dialogue_speaker: None,
    });
    seat.last_door = Some(DoorResult {
        object: gesture.door,
        open: gesture.open,
        cancelled: interrupted,
    });
    true
}

fn door_contact_observation(
    zone: &ZoneState,
    index: usize,
    gesture: &forge_gameplay::DoorGesturePlayback,
    poses: &Query<&Transform>,
    controllers: &Query<(
        &KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
    context: &RapierContext,
) -> Option<ActionObservation> {
    let body = zone.seats[index].body?;
    let (Ok(pose), Ok((controller, output))) = (poses.get(body), controllers.get(body)) else {
        return None;
    };
    let door = zone.doors.get(&gesture.door)?;
    let target = zone.session.state().objects.get(&gesture.door)?;
    let definition = zone.session.document().object(gesture.door)?;
    let visible = line_of_sight(
        context,
        pose.translation,
        target.position,
        body,
        Some(door.body),
    );
    let mut observation = observe_character_target(
        context,
        body,
        door.body,
        Vec3::new(target.position.x, target.position.y, target.position.z),
        controller,
        output,
    );
    if target.open && !gesture.open {
        let actor = context
            .colliders
            .entity2collider()
            .get(&body)
            .and_then(|handle| context.colliders.colliders.get(*handle))?;
        let half = definition.physics.body_half_extents_m;
        let mut shape =
            bevy_rapier3d::rapier::prelude::ColliderBuilder::cuboid(half.x, half.y, half.z).build();
        shape.set_translation(Vec3::new(
            target.position.x,
            target.position.y,
            target.position.z,
        ));
        shape.set_rotation(Quat::from_array(target.rotation_xyzw));
        observation.confirmed_contact =
            forge_engine::gameplay::actor_near_door_shape(actor, &shape, controller)
                && closing_door_clearance(zone, context)
                    .get(&gesture.door)
                    .copied()
                    .unwrap_or(false);
    }
    observation.line_of_sight = visible;
    if !(observation.line_of_sight && observation.confirmed_contact) {
        return None;
    }
    Some(observation)
}

fn collect_returns(returned: &mut Vec<EntityId>, events: &[GameplayEvent]) {
    returned.extend(events.iter().filter_map(|event| match event {
        GameplayEvent::PartyCombat {
            event: PartyCombatEvent::ActorReturned { actor, .. },
        } => Some(*actor),
        _ => None,
    }));
}

/// Freeze every seat whose transaction returned its avatar. The body keeps the old
/// pose for publication until the campaign checkpoint commits the anchor.
fn mark_returns(seats: &mut [Seat], poses: &Query<&Transform>, returned: &[EntityId]) {
    for seat in seats {
        if !returned.contains(&seat.actor) || seat.return_pending.is_some() {
            continue;
        }
        let Some(body) = seat.body else { continue };
        let previous = poses.get(body).expect("resident player").translation;
        seat.return_pending = Some(ReturnPending {
            position: forge_core::Vec3::new(previous.x, previous.y, previous.z),
        });
        seat.frozen = true;
    }
}

fn recover_defeated(zone: &mut ZoneState, poses: &Query<&Transform>) -> bool {
    let mut returned = Vec::new();
    let mut changed = false;
    for actor in zone.session.defeated_players_requiring_recovery() {
        let request = zone.session.defeat_recovery_request(actor);
        if let Ok(receipt) = zone.session.execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                ..default()
            },
        ) {
            collect_returns(&mut returned, &receipt.events);
            changed = true;
        }
    }
    mark_returns(&mut zone.seats, poses, &returned);
    changed
}

/// Real line of sight and effective presence for one party mutation. The host,
/// never the client, derives every target from its authenticated seat.
#[expect(
    clippy::too_many_arguments,
    reason = "One observation needs the session, the present bodies, the enemy bodies, physics and the authenticated actor."
)]
fn party_observation(
    session: &GameSession,
    bodies: &BTreeMap<EntityId, Entity>,
    enemies: &[Enemy],
    poses: &Query<&Transform>,
    context: &RapierContext,
    actor: EntityId,
    body: Entity,
    origin: Vec3,
    intent: PartyIntent,
) -> ActionObservation {
    let visible = match intent {
        PartyIntent::UseAbility { target, .. }
        | PartyIntent::Stabilize { target }
        | PartyIntent::Raise { target } => party_target_visible(
            session, bodies, enemies, poses, context, body, origin, actor, target,
        ),
        PartyIntent::ProposeTrade { recipient, .. } => party_target_visible(
            session, bodies, enemies, poses, context, body, origin, actor, recipient,
        ),
        PartyIntent::AcceptTrade { offer } => party_offer_sender(session, actor, offer)
            .is_some_and(|sender| {
                party_target_visible(
                    session, bodies, enemies, poses, context, body, origin, actor, sender,
                )
            }),
        PartyIntent::SetEquipment { .. }
        | PartyIntent::CancelEffect { .. }
        | PartyIntent::CancelTrade { .. } => true,
    };
    ActionObservation {
        line_of_sight: visible,
        ..default()
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "The visibility check binds the observer, its physics body, the target and the physics context."
)]
fn party_target_visible(
    session: &GameSession,
    bodies: &BTreeMap<EntityId, Entity>,
    enemies: &[Enemy],
    poses: &Query<&Transform>,
    context: &RapierContext,
    body: Entity,
    origin: Vec3,
    viewer: EntityId,
    target: EntityId,
) -> bool {
    if target == viewer {
        return true;
    }
    if let Some(&target_body) = bodies.get(&target) {
        return poses.get(target_body).is_ok_and(|pose| {
            let position =
                forge_core::Vec3::new(pose.translation.x, pose.translation.y, pose.translation.z);
            line_of_sight(context, origin, position, body, Some(target_body))
        });
    }
    if let Some(enemy) = enemies.iter().find(|enemy| enemy.actor == target) {
        return session.state().actors.get(&target).is_some_and(|actor| {
            line_of_sight(context, origin, actor.position, body, Some(enemy.body))
        });
    }
    false
}

fn party_offer_sender(
    session: &GameSession,
    viewer: EntityId,
    offer: CommandId,
) -> Option<EntityId> {
    session
        .trade_offers_for(viewer)
        .ok()?
        .into_iter()
        .find(|view| view.offer.id == offer)
        .map(|view| view.offer.sender)
}

fn party_other_seat(
    session: &GameSession,
    seat_of: &BTreeMap<EntityId, usize>,
    actor: EntityId,
    intent: PartyIntent,
) -> Option<usize> {
    let other = match intent {
        PartyIntent::ProposeTrade { recipient, .. } => recipient,
        PartyIntent::Stabilize { target } | PartyIntent::Raise { target } => target,
        PartyIntent::AcceptTrade { offer } => party_offer_sender(session, actor, offer)?,
        PartyIntent::CancelTrade { offer } => {
            let view = session
                .trade_offers_for(actor)
                .ok()?
                .into_iter()
                .find(|view| view.offer.id == offer)?;
            if view.offer.sender == actor {
                view.offer.recipient
            } else {
                view.offer.sender
            }
        }
        PartyIntent::UseAbility { .. }
        | PartyIntent::CancelEffect { .. }
        | PartyIntent::SetEquipment { .. } => return None,
    };
    seat_of.get(&other).copied()
}

/// Finish the casts whose explicit end the committed frame reached, after the
/// seats' queued actions. The completion re-enters the common transaction with
/// the deterministic completion identity; an absent caster or an occluded target
/// is interrupted by the self cancellation transaction, without any debit.
fn complete_due_casts(
    zone: &mut ZoneState,
    poses: &Query<&Transform>,
    context: &RapierContext,
) -> bool {
    let mut changed = false;
    for cast in zone.session.due_pending_casts() {
        let body = zone
            .seats
            .iter()
            .find(|seat| {
                seat.actor == cast.actor && seat.body.is_some() && seat.online && !seat.frozen
            })
            .and_then(|seat| seat.body);
        let visible = body
            .is_some_and(|body| cast_visible(zone, poses, context, body, cast.actor, cast.target));
        if body.is_some() {
            let request = zone.session.pending_cast_completion_request(&cast);
            if zone
                .session
                .execute(
                    &request,
                    ActionObservation {
                        line_of_sight: visible,
                        ..default()
                    },
                )
                .is_ok()
            {
                changed = true;
                continue;
            }
        }
        let request = GameRequest {
            actor: cast.actor,
            command_id: CommandId::deterministic(format!(
                "coop-cast-interrupt:{}:{}",
                cast.id,
                zone.session.state().sequence
            )),
            expected_sequence: zone.session.state().sequence,
            action: GameAction::CancelEffect { instance: cast.id },
        };
        if zone
            .session
            .execute(
                &request,
                ActionObservation {
                    line_of_sight: true,
                    ..default()
                },
            )
            .is_ok()
        {
            changed = true;
        }
    }
    changed
}

fn cast_visible(
    zone: &ZoneState,
    poses: &Query<&Transform>,
    context: &RapierContext,
    body: Entity,
    caster: EntityId,
    target: EntityId,
) -> bool {
    if target == caster {
        return true;
    }
    let origin = poses.get(body).ok().map(|pose| pose.translation);
    let Some(origin) = origin else {
        return false;
    };
    if let Some(target_body) = zone
        .seats
        .iter()
        .find(|seat| seat.actor == target && seat.body.is_some() && seat.online)
        .and_then(|seat| seat.body)
    {
        return poses.get(target_body).is_ok_and(|pose| {
            let position =
                forge_core::Vec3::new(pose.translation.x, pose.translation.y, pose.translation.z);
            line_of_sight(context, origin, position, body, Some(target_body))
        });
    }
    if let Some(enemy) = zone.enemies.iter().find(|enemy| enemy.actor == target) {
        return zone
            .session
            .state()
            .actors
            .get(&target)
            .is_some_and(|actor| {
                line_of_sight(context, origin, actor.position, body, Some(enemy.body))
            });
    }
    zone.session
        .state()
        .actors
        .get(&target)
        .is_some_and(|actor| line_of_sight(context, origin, actor.position, body, None))
}

fn line_of_sight(
    context: &RapierContext,
    origin: Vec3,
    target: forge_core::Vec3,
    exclude: Entity,
    expected: Option<Entity>,
) -> bool {
    let delta = Vec3::new(target.x, target.y, target.z) - origin;
    let distance = delta.length();
    distance <= 0.001
        || context
            .cast_ray(
                origin,
                delta / distance,
                distance,
                true,
                QueryFilter::default().exclude_collider(exclude),
            )
            .is_none_or(|(hit, _)| Some(hit) == expected)
}

fn speaker_visible(
    session: &GameSession,
    enemies: &[Enemy],
    body: Entity,
    speaker: EntityId,
    poses: &Query<&Transform>,
    context: &RapierContext,
) -> bool {
    let expected = enemies
        .iter()
        .find(|enemy| enemy.actor == speaker)
        .map(|enemy| enemy.body);
    let origin = poses.get(body).expect("resident player").translation;
    session
        .state()
        .actors
        .get(&speaker)
        .is_some_and(|actor| line_of_sight(context, origin, actor.position, body, expected))
}
