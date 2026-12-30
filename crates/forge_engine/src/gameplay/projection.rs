use super::{
    DangerMotionActor, DangerMotionState, GameplayBody, GameplayRuntime, danger_motion, engine,
};
use crate::{
    DomainEntityId,
    physics::ReservedBodyMotion,
    player_controller::{ForgePlayerCharacter, PlayerMotionState},
};
use bevy::prelude::*;
use bevy_rapier3d::prelude::{
    ActiveEvents, Ccd, Collider, ColliderDisabled, ColliderMassProperties, ExternalImpulse,
    RapierColliderHandle, RigidBody, Sleeping, Velocity,
};
use forge_gameplay::{
    ActorRole, GameplayDocument, GameplayEvent, ObjectDefinition, ObjectKind, ObjectState,
    PartyCombatEvent,
};

type ReturnedPlayer<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut PlayerMotionState),
    With<ForgePlayerCharacter>,
>;

#[derive(Resource, Default)]
pub struct GameplayProjectionStatus {
    pub ready: bool,
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are borrowed by the scheduler"
)]
pub(super) fn spawn(
    mut commands: Commands,
    mut runtime: ResMut<GameplayRuntime>,
    mut navigation: ResMut<crate::navigation::NavigationRuntime>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    visuals: Res<super::visuals::GameplayVisualPlan>,
) {
    let document = runtime.session.document().clone();
    let profile = super::npc_navigation_profile(&document);
    *navigation = crate::navigation::NavigationRuntime::with_profile(profile);
    let state = runtime.session.state().clone();
    for actor in &document.actors {
        if actor.role == ActorRole::Player {
            continue;
        }
        let actor_state = &state.actors[&actor.id];
        let color = if actor.role == ActorRole::Enemy {
            Color::srgb(0.65, 0.12, 0.10)
        } else {
            Color::srgb(0.12, 0.38, 0.65)
        };
        let entity = commands
            .spawn((
                Name::new(format!("Gameplay actor · {}", actor.name)),
                DomainEntityId(actor.id),
                GameplayBody::default(),
                DangerMotionActor,
                DangerMotionState::default(),
                Mesh3d(meshes.add(Capsule3d::new(
                    profile.radius_m,
                    profile.height_m - profile.radius_m * 2.0,
                ))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: color,
                    // These provisional markers must stay readable with custom scene lighting.
                    unlit: true,
                    ..default()
                })),
                Transform::from_translation(engine(actor_state.position)),
                super::npc_collider_for_document(&document),
                danger_motion::npc_controller_for(profile),
                RigidBody::KinematicPositionBased,
                ActiveEvents::COLLISION_EVENTS,
                Velocity::default(),
            ))
            .id();
        if !actor_state.active || actor_state.vitality == 0 {
            commands
                .entity(entity)
                .insert((Visibility::Hidden, ColliderDisabled));
        }
        runtime.entities.insert(actor.id, entity);
    }
    for object in &document.objects {
        let current = &state.objects[&object.id];
        let h = engine(object.physics.body_half_extents_m);
        let body = RigidBody::Fixed;
        let fallback_door =
            matches!(object.kind, ObjectKind::Door { .. }) && !visuals.contains(object.id);
        let (leaf_half_depth, _, _) = super::visuals::fallback_door_dimensions(h);
        let visual_half_depth = if fallback_door { leaf_half_depth } else { h.z };
        let entity = commands
            .spawn((
                Name::new(format!("Gameplay object · {}", object.name)),
                DomainEntityId(object.id),
                GameplayBody::default(),
                Mesh3d(meshes.add(Cuboid::new(h.x * 2.0, h.y * 2.0, visual_half_depth * 2.0))),
                Visibility::Inherited,
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: object_color(&object.kind, current.burning),
                    unlit: true,
                    ..default()
                })),
                Transform::from_translation(engine(current.position))
                    .with_rotation(Quat::from_array(current.rotation_xyzw)),
                Collider::cuboid(h.x, h.y, h.z),
                body,
                ActiveEvents::COLLISION_EVENTS,
                Velocity::default(),
                Sleeping::default(),
                Ccd::enabled(),
                ColliderMassProperties::Mass(object.physics.mass_kg.max(0.01)),
            ))
            .id();
        if fallback_door {
            super::visuals::spawn_fallback_door_handles(
                &mut commands,
                &mut meshes,
                &mut materials,
                entity,
                h,
            );
        }
        if current.consumed || current.destroyed || current.open {
            commands
                .entity(entity)
                .insert((Visibility::Hidden, ColliderDisabled));
        } else if body_kind(&document, object, current) == RigidBody::Dynamic {
            commands.entity(entity).insert(ReservedBodyMotion);
        }
        runtime.entities.insert(object.id, entity);
    }
    commands.insert_resource(GameplayProjectionStatus::default());
}

fn object_color(kind: &ObjectKind, burning: bool) -> Color {
    if burning {
        // Unlit materials skip PBR emission; HDR base color still reaches bloom/postprocessing.
        return Color::linear_rgb(4.0, 0.5, 0.05);
    }
    match kind {
        ObjectKind::Pickup { .. } => Color::srgb(0.9, 0.7, 0.10),
        ObjectKind::Door { .. } => Color::srgb(0.35, 0.20, 0.10),
        ObjectKind::Container { .. } => Color::srgb(0.45, 0.28, 0.12),
        ObjectKind::Prop => Color::srgb(0.4, 0.4, 0.4),
    }
}

fn body_kind(
    document: &GameplayDocument,
    object: &ObjectDefinition,
    state: &ObjectState,
) -> RigidBody {
    let supported = document
        .objects
        .iter()
        .any(|parent| parent.physics.supports.contains(&object.id));
    if object.physics.mass_kg > 0.0
        && (state.released || (!supported && (object.physics.pushable || object.physics.throwable)))
    {
        RigidBody::Dynamic
    } else {
        RigidBody::Fixed
    }
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy borrows the projection resources, the disjoint component query and the optional locomotion provider"
)]
pub(super) fn synchronize(
    mut commands: Commands,
    mut runtime: ResMut<GameplayRuntime>,
    mut status: ResMut<GameplayProjectionStatus>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bodies: Query<
        (
            Entity,
            &DomainEntityId,
            &mut Visibility,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&crate::source_lighting::surfaces::host::Origin>,
            Option<&RapierColliderHandle>,
            &mut RigidBody,
            Has<ReservedBodyMotion>,
        ),
        With<GameplayBody>,
    >,
    mut sounds: MessageWriter<super::audio::SoundEffect>,
    mut returned_players: ReturnedPlayer,
    mut amphibious: Option<ResMut<crate::amphibious_player::AmphibiousPlayerState>>,
    visuals: Option<Res<super::visuals::GameplayVisualStatus>>,
) {
    let events = std::mem::take(&mut runtime.effects);
    for event in &events {
        let doc = runtime.session.document();
        if doc.audio.is_some()
            && let Some(sound) = super::audio::SoundEffect::from_event(doc.area_id, event)
        {
            sounds.write(sound);
        }
        apply_effect(
            &mut commands,
            &runtime,
            event,
            &mut returned_players,
            amphibious.as_deref_mut(),
        );
    }
    let mut expected = 0;
    let mut ready = 0;
    for (entity, id, mut visibility, material, origin, backend, mut body, reserved) in &mut bodies {
        let Some(material) = material
            .map(|material| &material.0)
            .or_else(|| origin.and_then(crate::source_lighting::surfaces::host::Origin::standard))
        else {
            continue;
        };
        let unavailable = runtime.session.state().objects.get(&id.0).map_or_else(
            || {
                runtime
                    .session
                    .state()
                    .actors
                    .get(&id.0)
                    .is_none_or(|a| !a.active || a.vitality == 0)
            },
            |o| o.consumed || o.destroyed || o.open,
        );
        *visibility = if unavailable {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if unavailable {
            commands.entity(entity).insert(ColliderDisabled);
        } else {
            commands.entity(entity).remove::<ColliderDisabled>();
            expected += 1;
            ready += usize::from(backend.is_some());
        }
        if let Some(current) = runtime.session.state().objects.get(&id.0) {
            let document = runtime.session.document();
            let color = document
                .object(id.0)
                .map(|definition| object_color(&definition.kind, current.burning));
            refresh_object_surface(&mut materials, material, color, current.burning);
            if let Some(definition) = document.object(id.0) {
                let active = body_kind(document, definition, current);
                // A temporary hold must not discard the ground needed to resume.
                let needs_ground = !unavailable && active == RigidBody::Dynamic;
                if needs_ground && !reserved {
                    commands.entity(entity).insert(ReservedBodyMotion);
                } else if !needs_ground && reserved {
                    commands.entity(entity).remove::<ReservedBodyMotion>();
                }
                let desired = if runtime.enabled {
                    active
                } else {
                    RigidBody::Fixed
                };
                if *body != desired {
                    *body = desired;
                }
            }
        }
    }
    status.ready = visuals.is_none_or(|v| v.error.is_none() && v.ready == v.expected)
        && expected == ready
        && runtime.entities.len()
            == runtime.session.document().objects.len() + runtime.session.document().actors.len();
}

fn refresh_object_surface(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    color: Option<Color>,
    burning: bool,
) {
    let emissive = if burning {
        LinearRgba::rgb(4.0, 0.5, 0.05)
    } else {
        LinearRgba::BLACK
    };
    let changed = materials.get(handle).is_some_and(|material| {
        color.is_some_and(|color| material.base_color != color) || material.emissive != emissive
    });
    if changed {
        let mut material = materials
            .get_mut(handle)
            .expect("Compared gameplay material still exists");
        if let Some(color) = color {
            material.base_color = color;
        }
        material.emissive = emissive;
    }
}

#[cfg(test)]
mod material_tests;

fn apply_effect(
    commands: &mut Commands,
    runtime: &GameplayRuntime,
    event: &GameplayEvent,
    returned_players: &mut ReturnedPlayer,
    amphibious: Option<&mut crate::amphibious_player::AmphibiousPlayerState>,
) {
    match event {
        GameplayEvent::EncounterActivated { activation } => {
            for actor in activation.previous_vitality.keys() {
                if let (Some(entity), Some(state)) = (
                    runtime.entities.get(actor),
                    runtime.session.state().actors.get(actor),
                ) {
                    commands.entity(*entity).insert((
                        Transform::from_translation(engine(state.position)),
                        Velocity::default(),
                        danger_motion::npc_controller_for(super::npc_navigation_profile(
                            runtime.session.document(),
                        )),
                        DangerMotionState::default(),
                    ));
                }
            }
        }
        GameplayEvent::Impulse { object, impulse } => {
            if let Some(entity) = runtime.entities.get(object) {
                commands.entity(*entity).insert((
                    RigidBody::Dynamic,
                    ExternalImpulse {
                        impulse: engine(*impulse),
                        ..Default::default()
                    },
                    Sleeping::default(),
                ));
            }
        }
        GameplayEvent::Released { object } => {
            if let Some(entity) = runtime.entities.get(object) {
                commands
                    .entity(*entity)
                    .insert((RigidBody::Dynamic, Sleeping::default()));
            }
        }
        GameplayEvent::Destroyed { object } => {
            if let Some(entity) = runtime.entities.get(object) {
                commands
                    .entity(*entity)
                    .insert((Visibility::Hidden, ColliderDisabled));
            }
        }
        // The authored death return moved the actor in the shared state. Put the
        // body at that anchor now, so the next physics observation reads the
        // returned pose instead of overwriting it with the pre-return body.
        GameplayEvent::PartyCombat {
            event: PartyCombatEvent::ActorReturned { actor, .. },
        } => {
            let (Some(entity), Some(current)) = (
                runtime.entities.get(actor).copied(),
                runtime.session.state().actors.get(actor),
            ) else {
                return;
            };
            let position = engine(current.position);
            if *actor == runtime.session.document().player {
                // Keep the camera rig, controller and collider: only the pose and
                // stored velocities change, so play resumes at the authored anchor.
                if let Ok((mut transform, mut motion)) = returned_players.get_mut(entity) {
                    // The optional locomotion provider owns its own foot anchor
                    // and republishes the capsule from it every tick. Move that
                    // anchor by the same offset before the death pose can return.
                    if let Some(provider) = amphibious {
                        let half_height = transform.translation.y - provider.motion.position.y;
                        if half_height.is_finite() {
                            provider.motion.position =
                                Vec3::new(position.x, position.y - half_height, position.z);
                            provider.motion.velocity = Vec3::ZERO;
                            provider.motion.grounded = false;
                        }
                    }
                    transform.translation = position;
                    motion.horizontal_velocity = Vec3::ZERO;
                    motion.vertical_velocity_mps = 0.0;
                    motion.last_desired_translation = Vec3::ZERO;
                    motion.grounded = false;
                } else {
                    commands
                        .entity(entity)
                        .insert(Transform::from_translation(position));
                }
            } else {
                commands.entity(entity).insert((
                    Transform::from_translation(position),
                    Velocity::default(),
                    danger_motion::npc_controller_for(super::npc_navigation_profile(
                        runtime.session.document(),
                    )),
                    DangerMotionState::default(),
                ));
            }
        }
        _ => (),
    }
}

#[cfg(test)]
#[path = "projection/door_tests.rs"]
mod door_tests;
