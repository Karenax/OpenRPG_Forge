use super::*;
use forge_core::{CommandId, EntityId};
use forge_project::{
    authoring::new_terrain,
    building::RoomDimensions,
    zone_authoring::{
        buildings::{AuthoredBuilding, BuildingEdit},
        look::SceneLook,
        session::ZoneEditSession,
    },
};

fn hut() -> AuthoredBuilding {
    AuthoredBuilding {
        id: EntityId::deterministic("room"),
        name: "Room".into(),
        generator_version: 1,
        origin_m: forge_core::Vec3::new(10.0, 2.0, 20.0),
        yaw_degrees: 90.0,
        locked: false,
        door_offset_override_m: Some(1.5),
        dimensions: RoomDimensions {
            width_m: 8.0,
            depth_m: 6.0,
            clear_height_m: 3.0,
            wall_m: 0.25,
            slab_m: 0.2,
            door_width_m: 1.4,
            door_height_m: 2.2,
            door_offset_x_m: 0.0,
        },
    }
}

fn head(minute: u16, weather: Weather, strength: u16) -> ZoneAuthoringHead {
    let terrain = new_terrain("room-illumination", "estuary", "Rivage").unwrap();
    let mut zone = ZoneEditSession::from_initial_terrain(terrain).unwrap();
    let insert = zone
        .head()
        .prepare_building(
            CommandId::deterministic("room"),
            BuildingEdit::Insert { building: hut() },
        )
        .unwrap();
    zone.execute(&insert).unwrap();
    let look = SceneLook {
        version: 1,
        project_id: zone.head().base.terrain.project_id,
        palette: None,
        atmosphere: Some(SceneAtmosphere {
            minute,
            weather,
            exposure_tenths: 5,
            indoor_brightness: strength,
        }),
    };
    let request = zone
        .head()
        .prepare_scene_look(Some(look), CommandId::deterministic("atmosphere"))
        .unwrap();
    zone.execute(&request).unwrap();
    let archive = zone.archive_bytes().unwrap();
    ZoneEditSession::from_archive_bytes(&archive)
        .unwrap()
        .head()
        .clone()
}

fn pose(point: Vec3) -> GlobalTransform {
    GlobalTransform::from_translation(point)
}

fn lamps(app: &mut App) -> Vec<(Vec3, f32, f32)> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(&Transform, &PointLight), With<RoomLamp>>();
    query
        .iter(world)
        .map(|(at, light)| (at.translation, light.intensity, light.range))
        .collect()
}

fn room_camera(app: &mut App, at: Vec3) -> Entity {
    app.world_mut()
        .spawn((Camera3d::default(), Exposure { ev100: 11.0 }, pose(at)))
        .id()
}

fn spawn_test_suns(app: &mut App) -> (Entity, Entity) {
    let sun = app
        .world_mut()
        .spawn((
            InspectionSun,
            DirectionalLight {
                illuminance: 55_000.0,
                ..default()
            },
            Transform::default(),
        ))
        .id();
    let unrelated = app
        .world_mut()
        .spawn((
            DirectionalLight {
                illuminance: 107.0,
                ..default()
            },
            Transform::default(),
        ))
        .id();
    (sun, unrelated)
}

#[test]
fn restored_coast_and_rotated_room_apply_midday_and_night_without_lighting_other_views() {
    use crate::scene_camera::OffscreenSceneCamera;
    let centre = Vec3::new(10.0, 3.5, 20.0);
    let shore = Vec3::new(0.0, 1.8, 0.0);
    let mut app = App::new();
    let noon = SceneMood::from_head(&head(720, Weather::Clear, 500)).unwrap();
    install(&mut app, noon);
    let camera = room_camera(&mut app, shore);
    let capture = room_camera(&mut app, centre);
    app.world_mut()
        .entity_mut(capture)
        .insert(OffscreenSceneCamera);
    let (sun, unrelated) = spawn_test_suns(&mut app);
    app.update();
    assert!(
        app.world()
            .get::<DirectionalLight>(sun)
            .unwrap()
            .illuminance
            > 40_000.0
    );
    assert!(app.world().get::<DistanceFog>(camera).is_none());
    assert_eq!(
        app.world().get::<Exposure>(camera).unwrap().ev100.to_bits(),
        10.5_f32.to_bits()
    );
    assert!(lamps(&mut app).is_empty());
    app.world_mut().entity_mut(camera).insert(pose(centre));
    app.update();
    let day = lamps(&mut app);
    assert_eq!(day.len(), 1);
    assert_eq!(day[0].0, centre);
    assert!(day[0].1 > 0.0 && day[0].2 <= 1.5);
    app.insert_resource(SceneMood::from_head(&head(0, Weather::Mist, 500)).unwrap());
    app.update();
    app.update();
    assert_eq!(lamps(&mut app), day);
    assert!(app.world().get::<DistanceFog>(camera).is_some());
    assert!(
        app.world()
            .get::<DirectionalLight>(sun)
            .unwrap()
            .illuminance
            < 25.0
    );
    assert_eq!(
        app.world()
            .get::<DirectionalLight>(unrelated)
            .unwrap()
            .illuminance
            .to_bits(),
        107_f32.to_bits()
    );
    assert!(app.world().get::<DistanceFog>(capture).is_none());
    assert_eq!(
        app.world()
            .get::<Exposure>(capture)
            .unwrap()
            .ev100
            .to_bits(),
        11_f32.to_bits()
    );
    let threshold = centre + Vec3::new(-2.70, 0.0, -1.5);
    app.world_mut().entity_mut(camera).insert(pose(threshold));
    app.update();
    let partial = lamps(&mut app);
    assert_eq!(partial.len(), 1);
    assert!(partial[0].1 > 0.0 && partial[0].1 < day[0].1);
    app.world_mut().entity_mut(camera).insert(pose(shore));
    app.update();
    assert!(lamps(&mut app).is_empty());
    app.world_mut().entity_mut(camera).insert(pose(centre));
    app.update();
    assert_eq!(lamps(&mut app), day);
    app.insert_resource(SceneMood::from_head(&head(0, Weather::Overcast, 0)).unwrap());
    app.update();
    assert!(lamps(&mut app).is_empty());
    app.insert_resource(SceneMood::default());
    app.update();
    assert!(app.world().get::<DistanceFog>(camera).is_none());
    assert_eq!(
        app.world().get::<Exposure>(camera).unwrap().ev100.to_bits(),
        11_f32.to_bits()
    );
    assert_eq!(
        app.world()
            .get::<DirectionalLight>(sun)
            .unwrap()
            .illuminance
            .to_bits(),
        55_000_f32.to_bits()
    );
    assert_eq!(
        app.world().get::<Transform>(sun).unwrap().rotation,
        Quat::IDENTITY
    );
}

#[test]
fn fixed_time_overrides_only_the_solar_target_and_respects_the_owned_sun() {
    let mut app = App::new();
    let initial = ModuleSolarClock {
        captured_minutes: 972,
        start_minutes: 600,
        azimuth_degrees: 17,
        day_length_seconds: Some(3600),
        diffuse_lighting: None,
    };
    let head = head(1217, Weather::Overcast, 250);
    install(&mut app, SceneMood::from_head(&head).unwrap());
    let expected = ModuleSolarClock {
        start_minutes: 1217,
        day_length_seconds: None,
        ..initial
    };
    assert_eq!(expected_clock(&head, Some(initial)), Some(expected));
    assert_eq!(project_clock(app.world(), Some(initial)), Some(expected));
    assert_eq!(project_clock(app.world(), None), None);
    app.insert_resource(Status {
        solar_start_minutes: Some(expected.start_minutes),
        ..default()
    });
    let sun = app
        .world_mut()
        .spawn((
            crate::visual_valley::VisualValleySun,
            DirectionalLight {
                illuminance: 4000.0,
                ..default()
            },
            Transform::default(),
        ))
        .id();
    app.update();
    assert_eq!(
        app.world()
            .get::<DirectionalLight>(sun)
            .unwrap()
            .illuminance
            .to_bits(),
        4000_f32.to_bits()
    );
    assert_eq!(grade_offset(app.world(), true).to_bits(), 0_f32.to_bits());
    app.insert_resource(SceneMood::default());
    app.update();
    assert_eq!(project_clock(app.world(), Some(initial)), Some(initial));
}
