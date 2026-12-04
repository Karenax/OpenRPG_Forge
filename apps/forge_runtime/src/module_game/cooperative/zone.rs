//! An independently stepped, authoritative physics and gameplay world.
use super::campaign::SeatProgress;
use super::{ActionResult, CombatView, DialogueOffer, Input, Intent, QuestStates};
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
    ActionObservation, ActorObservation, ActorRole, GameAction, GameRequest, GameSession,
    MAX_COOPERATIVE_PLAYERS, PhysicsFrame,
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
    pub(super) pending_action: Option<(u64, Intent)>,
    pub(super) dialogue_reply: Option<(u64, Option<DialogueOffer>)>,
    pub(super) seen: Instant,
    pub(super) arrival: bool,
    pub(super) frozen: bool,
    pub(super) passage: Option<PassageCheck>,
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
        }
    }
}

struct Enemy {
    actor: EntityId,
    body: Entity,
}

pub(super) struct DurableView {
    pub(super) inventory: Vec<u64>,
    pub(super) action: Vec<Option<ActionResult>>,
    pub(super) taken: Vec<EntityId>,
    pub(super) combat: CombatView,
    pub(super) quests: QuestStates,
}

impl DurableView {
    fn read(session: &GameSession, seats: &[Seat], enemies: &[Enemy]) -> Self {
        let state = session.state();
        Self {
            inventory: inventory_counts(session, seats),
            action: seats.iter().map(|seat| seat.action).collect(),
            taken: state
                .objects
                .iter()
                .filter_map(|(id, state)| state.consumed.then_some(*id))
                .collect(),
            combat: CombatView {
                stamina: seats
                    .iter()
                    .map(|seat| state.actors[&seat.actor].stamina)
                    .collect(),
                enemy_vitality: enemies
                    .iter()
                    .map(|enemy| {
                        let actor = &state.actors[&enemy.actor];
                        if actor.active { actor.vitality } else { 0 }
                    })
                    .collect(),
            },
            quests: QuestStates::from_statuses(
                session
                    .document()
                    .quests
                    .iter()
                    .map(|quest| state.quests[&quest.id]),
            ),
        }
    }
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
    profile: PlayerControllerProfileDocument,
    allow_actions: bool,
    actions_changed: bool,
}

impl ZoneState {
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
}

pub(super) struct Zone {
    app: App,
    name: String,
    terrain: TerrainCollisions,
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
        forge_engine::amphibious_player::configure_player_profile_with_motion(
            &mut profile,
            super::super::motion_profile()?,
        );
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
                    pending_action: None,
                    dialogue_reply: None,
                    seen: Instant::now(),
                    arrival: saved.arrival && *area == session.document().area_id,
                    frozen: false,
                    passage: None,
                }
            })
            .collect::<Vec<_>>();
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
            profile,
            allow_actions: false,
            actions_changed: false,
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
        Ok(zone)
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn depart(&mut self, seat: usize) {
        let body = {
            let mut state = self.state_mut();
            let seat = &mut state.seats[seat];
            seat.online = false;
            seat.pending_action = None;
            seat.dialogue_reply = None;
            seat.passage = None;
            seat.frozen = false;
            seat.arrival = false;
            seat.body.take().expect("departing resident")
        };
        self.app.world_mut().despawn(body);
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
                seat.online = false;
                seat.frozen = false;
                seat.arrival = progress.arrival;
            });
    }

    pub(super) fn state(&self) -> &ZoneState {
        self.app.world().resource()
    }

    pub(super) fn state_mut(&mut self) -> Mut<'_, ZoneState> {
        self.app.world_mut().resource_mut()
    }

    pub(super) fn step(&mut self, allow_actions: bool) -> Result<Option<bool>, String> {
        self.sync_terrain()?;
        let previous_tick = self.state().tick();
        {
            let mut state = self.state_mut();
            state.allow_actions = allow_actions;
            state.actions_changed = false;
        }
        self.app.update();
        let state = self.state();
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
    let (terrain, _) = loaded.zone.head().effective()?;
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
    let frame = PhysicsFrame {
        source_hash: zone.session.source_hash(),
        tick: zone.tick() + 1,
        simulation_step_ns: zone
            .session
            .document()
            .simulation
            .as_ref()
            .map(|_| 16_666_667),
        actors: zone
            .seats
            .iter()
            .filter_map(|seat| {
                let position = poses.get(seat.body?).expect("resident player").translation;
                Some(ActorObservation {
                    actor: seat.actor,
                    position: forge_core::Vec3::new(position.x, position.y, position.z),
                })
            })
            .collect(),
        objects: Vec::new(),
        contacts: Vec::new(),
        heat: Vec::new(),
        danger: Vec::new(),
    };
    if let Err(error) = zone.session.advance_frame(&frame) {
        error!(%error, "Cooperative physics frame refused");
        return;
    }
    for seat in &mut zone.seats {
        if seat.body.is_some() {
            seat.arrival = false;
        }
    }
    if zone.allow_actions {
        zone.actions_changed |= execute_actions(zone, &poses, &controllers, &context);
    }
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
    let mut changed = false;
    for seat in &mut zone.seats {
        let Some(body) = seat.body else { continue };
        if let Some((sequence, intent)) = seat.pending_action.take() {
            let (action, observation, attack_target, dialogue_speaker) = match intent {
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
                ),
                Intent::Cross(door) => {
                    let origin = poses.get(body).expect("resident player").translation;
                    let actor = &zone.session.state().actors[&seat.actor];
                    let permitted = actor.active
                        && actor.vitality > 0
                        && zone.session.document().object(door).is_some_and(|object| {
                            matches!(object.kind, forge_gameplay::ObjectKind::Door { .. })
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
                                    && line_of_sight(context, origin, object.position, body, None)
                            });
                    seat.passage = Some(PassageCheck {
                        sequence,
                        door,
                        permitted,
                    });
                    continue;
                }
            };
            let request = GameRequest {
                actor: seat.actor,
                command_id: CommandId::deterministic(format!("coop:{}:{}", seat.actor, sequence)),
                expected_sequence: zone.session.state().sequence,
                action,
            };
            let accepted = zone.session.execute(&request, observation).is_ok();
            seat.action = Some(ActionResult {
                sequence,
                accepted,
                attack_target,
                dialogue_speaker,
            });
            changed = true;
        }
    }
    changed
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
