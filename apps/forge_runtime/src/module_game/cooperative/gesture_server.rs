//! Projection candidate du journal gameplay ; lecture seule, sans commande.
use super::gesture_phase as phase;
use forge_core::EntityId;
use forge_gameplay::{GameAction, GameSession, GameplayEvent};
use phase::{Sample, Stage};

pub fn confirmed_projection(
    session: &GameSession,
    actor: EntityId,
    revision: u64,
) -> Option<Sample<EntityId>> {
    let simulation = session.state().simulation.as_ref()?;
    let rules = &session.document().simulation.as_ref()?.door_gestures;
    let mut confirmed = None;
    for receipt in session
        .state()
        .receipts
        .iter()
        .rev()
        .filter(|r| r.request.actor == actor)
    {
        match receipt.request.action {
            GameAction::InterruptDoorGesture => return None,
            GameAction::SetDoor { object, open } if rules.contains_key(&object) => {
                if receipt.events.iter().any(|e| matches!(e, GameplayEvent::DoorChanged { object: id, open: state } if *id == object && *state == open)) {
                    confirmed = Some((object, open));
                    continue;
                }
                if !receipt.events.is_empty()
                    || confirmed.is_some_and(|pair| pair != (object, open))
                {
                    return None;
                }
                let rule = rules.get(&object)?;
                let elapsed = simulation
                    .elapsed_ns
                    .checked_sub(receipt.simulation_time_ns?)?
                    / 1_000_000;
                let elapsed_ms = u32::try_from(elapsed).ok()?;
                if elapsed_ms >= rule.duration_ms {
                    return None;
                }
                return Some(Sample {
                    revision,
                    sequence: receipt.sequence,
                    target: object,
                    open,
                    elapsed_ms,
                    contact_ms: rule.contact_ms,
                    duration_ms: rule.duration_ms,
                    stage: if confirmed.is_some() {
                        Stage::Confirmed
                    } else {
                        Stage::Pending
                    },
                });
            }
            _ => (),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{AreaId, CommandId, ContentHash, ModuleId};
    use forge_gameplay::{
        ActionObservation, ActorObservation, DoorGestureDefinition, GameRequest, GameplayDocument,
        ObjectPhysics, PhysicsFrame, SimulationDefinition,
    };

    fn setup() -> (
        GameSession,
        GameplayDocument,
        ContentHash,
        EntityId,
        EntityId,
    ) {
        let player = EntityId::deterministic("gesture/player");
        let door = EntityId::deterministic("gesture/door");
        let source: GameplayDocument=serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1, "module_id":ModuleId::deterministic("gesture"), "area_id":AreaId::deterministic("gesture"), "player":player,
            "profile":{"id":"gesture.test", "version":1, "interaction_range_m":3.0, "attack_range_m":2.0, "attack_damage":20, "attack_stamina_cost":5, "max_stamina":100, "max_action_receipts":64, "max_events_per_tick":64},
            "actors":[{"id":player,"name":"Player","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":8,"dialogue":null,"patrol":[],"flees_danger":false}],
            "items":[],"objects":[{"id":door,"name":"Door","position":{"x":1,"y":0,"z":0},"kind":{"kind":"door","initially_open":false},"physics":ObjectPhysics::default()}],
            "places":[],"dialogues":[],"quests":[]
        })).unwrap();
        let mut rules = SimulationDefinition::default();
        rules.door_gestures.insert(
            door,
            DoorGestureDefinition {
                version: 1,
                duration_ms: 1000,
                contact_ms: 200,
            },
        );
        let source = source.with_simulation_definition(Some(rules)).unwrap();
        let hash = ContentHash::from_bytes([31; 32]);
        (
            GameSession::new(source.clone(), hash).unwrap(),
            source,
            hash,
            player,
            door,
        )
    }
    fn execute(
        game: &mut GameSession,
        player: EntityId,
        door: EntityId,
        name: &str,
        action: GameAction,
        contact: bool,
    ) {
        let request = GameRequest {
            command_id: CommandId::deterministic(name),
            expected_sequence: game.state().sequence,
            actor: player,
            action,
        };
        let _ = door;
        game.execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: contact,
                water_contact: false,
            },
        )
        .unwrap();
    }
    fn advance(game: &mut GameSession, hash: ContentHash, actor: EntityId) {
        game.advance_frame(&PhysicsFrame {
            source_hash: hash,
            tick: 1,
            simulation_step_ns: Some(200_000_000),
            actors: vec![ActorObservation {
                actor,
                position: forge_core::Vec3::ZERO,
            }],
            objects: vec![],
            contacts: vec![],
            heat: vec![],
            danger: vec![],
        })
        .unwrap();
    }
    #[test]
    fn exact_target_before_and_after_contact_and_resume() {
        let (mut game, source, hash, player, door) = setup();
        let action = GameAction::SetDoor {
            object: door,
            open: true,
        };
        execute(&mut game, player, door, "start", action.clone(), false);
        let before = confirmed_projection(&game, player, 1).unwrap();
        assert_eq!(before.target, door);
        assert_eq!(before.stage, Stage::Pending);
        assert_eq!(before.elapsed_ms, 0);
        assert!(confirmed_projection(&game, EntityId::deterministic("other"), 1).is_none());
        advance(&mut game, hash, player);
        execute(&mut game, player, door, "contact", action, true);
        let after = confirmed_projection(&game, player, 2).unwrap();
        assert_eq!(after.sequence, before.sequence);
        assert_eq!(after.stage, Stage::Confirmed);
        assert_eq!(after.elapsed_ms, 200);
        let save = game.save_bytes().unwrap();
        let resumed = GameSession::resume(source, hash, &save, false).unwrap();
        assert_eq!(confirmed_projection(&resumed, player, 2), Some(after));
    }
    #[test]
    fn interrupt_forgets_gesture_without_opening_door() {
        let (mut game, _, _, player, door) = setup();
        execute(
            &mut game,
            player,
            door,
            "start",
            GameAction::SetDoor {
                object: door,
                open: true,
            },
            false,
        );
        execute(
            &mut game,
            player,
            door,
            "cancel",
            GameAction::InterruptDoorGesture,
            false,
        );
        assert!(confirmed_projection(&game, player, 2).is_none());
        assert!(!game.state().objects[&door].open);
    }
}
