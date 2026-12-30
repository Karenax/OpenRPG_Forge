use super::super::visuals::{FallbackDoorHandle, fallback_door_dimensions};
use super::*;
use bevy::asset::{AssetApp, AssetPlugin};
use forge_core::{ContentHash, EntityId, ModuleId};
use forge_gameplay::{ActorDefinition, ActorRole, ObjectDefinition, ObjectPhysics, RulesProfile};

fn document(open: bool) -> GameplayDocument {
    let player = EntityId::deterministic("art13/player");
    GameplayDocument {
        narrative: None,
        factions: None,
        simulation: None,
        scripting: None,
        cinematics: None,
        audio: None,
        creator: None,
        schema: forge_gameplay::GAMEPLAY_SCHEMA.into(),
        version: forge_gameplay::GAMEPLAY_VERSION,
        module_id: ModuleId::deterministic("art13/module"),
        area_id: forge_core::AreaId::deterministic("art13/area"),
        player,
        profile: RulesProfile {
            id: "forge.gate3-minimal".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 20,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 512,
            max_events_per_tick: 128,
            environment: None,
        },
        actors: vec![ActorDefinition {
            id: player,
            name: "Player".into(),
            role: ActorRole::Player,
            position: forge_core::Vec3::new(0.0, 1.0, 0.0),
            max_vitality: 100,
            protection: 0,
            inventory_capacity: 12,
            dialogue: None,
            patrol: vec![],
            flees_danger: false,
        }],
        objects: vec![
            ObjectDefinition {
                id: EntityId::deterministic("art13/door"),
                name: "Door".into(),
                position: forge_core::Vec3::new(1.0, 1.0, 1.0),
                kind: ObjectKind::Door {
                    initially_open: open,
                },
                physics: ObjectPhysics::default(),
            },
            ObjectDefinition {
                id: EntityId::deterministic("art13/prop"),
                name: "Prop".into(),
                position: forge_core::Vec3::new(2.0, 1.0, 1.0),
                kind: ObjectKind::Prop,
                physics: ObjectPhysics::default(),
            },
        ],
        items: vec![],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    }
}

#[test]
fn fallback_door_is_bilateral_inside_physics_and_follows_confirmed_visibility() {
    for initially_open in [false, true] {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_resource::<crate::navigation::NavigationRuntime>()
            .init_resource::<super::super::visuals::GameplayVisualPlan>()
            .insert_resource(
                GameplayRuntime::new(
                    document(initially_open),
                    ContentHash::from_bytes([7; 32]),
                    None,
                    false,
                )
                .unwrap(),
            )
            .add_systems(Startup, spawn);
        app.update();
        let world = app.world_mut();
        let door_id = EntityId::deterministic("art13/door");
        let mut bodies = world.query::<(Entity, &DomainEntityId, &Visibility, &Collider)>();
        let (door, visibility, collider) = bodies
            .iter(world)
            .find_map(|(e, id, visibility, collider)| {
                (id.0 == door_id).then_some((e, *visibility, collider.clone()))
            })
            .unwrap();
        assert_eq!(
            visibility,
            if initially_open {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            }
        );
        let cuboid = collider.raw.as_cuboid().unwrap();
        assert_eq!(cuboid.half_extents.x.to_bits(), 0.5_f32.to_bits());
        assert_eq!(cuboid.half_extents.y.to_bits(), 0.5_f32.to_bits());
        assert_eq!(cuboid.half_extents.z.to_bits(), 0.5_f32.to_bits());
        let mut handles = world
            .query_filtered::<(&ChildOf, &Transform, Has<Collider>), With<FallbackDoorHandle>>();
        let parts: Vec<_> = handles
            .iter(world)
            .map(|(parent, transform, collider)| (parent.parent(), transform.translation, collider))
            .collect();
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(|(parent, p, collider)| *parent == door
            && !*collider
            && p.x > 0.0
            && p.z.abs() < 0.5));
        assert!(parts[0].1.z * parts[1].1.z < 0.0);
        assert_eq!(world.query::<&Collider>().iter(world).count(), 2); // door and unrelated prop
    }
}

#[test]
fn fallback_shape_stays_inside_narrow_and_deep_authored_envelopes() {
    for half in [
        Vec3::new(0.7, 1.1, 0.05),
        Vec3::splat(0.5),
        Vec3::new(0.1, 0.2, 2.0),
    ] {
        let (leaf, radius, z) = fallback_door_dimensions(half);
        assert!(leaf > 0.0 && radius > 0.0 && z + radius <= half.z);
        assert!(half.x * 0.55 + radius <= half.x && radius <= half.y);
    }
}

#[test]
fn governed_door_keeps_its_own_model_without_fallback_handles() {
    use forge_project::module_gameplay_visuals::{GameplayVisualBinding, VisualAssetPin};
    let source = document(false);
    let pin = VisualAssetPin {
        asset_id: forge_core::AssetId::deterministic("art13/model"),
        sha256: ContentHash::from_bytes([9; 32]),
    };
    let binding = GameplayVisualBinding {
        contact_anchor: None,
        area_id: source.area_id,
        entity_id: EntityId::deterministic("art13/door"),
        asset: pin,
        local_transform: forge_core::Transform::IDENTITY,
        animation: None,
    };
    let model = super::super::visuals::GameplayVisualModel {
        pin,
        asset_path: "models/door.glb".into(),
    };
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<bevy::world_serialization::WorldAsset>()
        .init_resource::<crate::navigation::NavigationRuntime>();
    super::super::visuals::install(&mut app, &source, &[binding], &[model]).unwrap();
    app.insert_resource(
        GameplayRuntime::new(source, ContentHash::from_bytes([7; 32]), None, false).unwrap(),
    )
    .add_systems(Startup, spawn);
    app.update();
    let world = app.world_mut();
    assert_eq!(world.query::<&FallbackDoorHandle>().iter(world).count(), 0);
    let door_id = EntityId::deterministic("art13/door");
    let mut query = world.query::<(&DomainEntityId, &Collider)>();
    let collider = query
        .iter(world)
        .find_map(|(id, body)| (id.0 == door_id).then_some(body))
        .unwrap();
    assert_eq!(
        collider.raw.as_cuboid().unwrap().half_extents.z.to_bits(),
        0.5_f32.to_bits()
    );
}
