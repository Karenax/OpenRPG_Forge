#![cfg(all(feature = "module-game", not(target_arch = "wasm32")))]
//! Opt-in CPU measurement on the archived MON11 Studio export.
use bevy::{mesh::VertexAttributeValues, prelude::*};
use bevy_rapier3d::{
    parry::{
        math::Vector,
        query::{Ray, RayCast},
    },
    prelude::Collider,
};
use forge_core::{AreaId, EntityId, bytes_sha256};
use forge_delivery::module_runtime;
use forge_engine::{
    StreamedTerrainPlugin, TerrainHeightfieldCollider,
    cell_streaming::{
        CellStreamingStats, ProceduralCellStreamingPlugin, StreamedTerrainCell,
        source_is_synchronized,
    },
};
use forge_world::{TerrainGenerationPlan, cell_streaming::CellDetail};
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires the pinned Wave3 export and an isolated runtime cache"]
fn exported_landmarks_match_mesh_and_heightfield() {
    let package = PathBuf::from(env::var_os("FORGE_MON11_PACKAGE").expect("package path"));
    let cache = PathBuf::from(env::var_os("FORGE_MON11_CACHE").expect("cache path"));
    assert_eq!(
        bytes_sha256(&fs::read(&package).expect("package")).to_string(),
        "a770973fbb6da0bdb367b33d88eb93610f85954cf2bc3db82f3bec4891122735"
    );
    let area: AreaId = "5a304628-e83b-57c5-b23e-69e9492196b1".parse().unwrap();
    let loaded = module_runtime::load(&package, area, Some(&cache)).expect("admit exported area");
    assert_eq!(
        bytes_sha256(&loaded.archive).to_string(),
        "4902b5e905120548c8b7a46c6011c32af7707121ad52dc19578a9bddea28f5e3"
    );
    let terrain = loaded.zone.head().effective().expect("effective terrain").0;
    let plan =
        Arc::new(TerrainGenerationPlan::from_document(&terrain).expect("procedural terrain"));
    let policy = StreamedTerrainPlugin::procedural_policy(&plan).expect("runtime policy");
    let hash = plan.document_hash();
    let session = EntityId::deterministic(format!(
        "module-stream:{}:{area}",
        loaded.manifest.module_id
    ));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f64(1.0 / 60.0),
        ))
        .insert_resource(Assets::<Mesh>::default())
        .insert_resource(Assets::<StandardMaterial>::default())
        .add_plugins(
            ProceduralCellStreamingPlugin::new(
                plan,
                policy,
                session,
                StandardMaterial::default(),
                [0., 0.],
            )
            .unwrap(),
        );
    forge_engine::sampled_terrain_physics::register(&mut app);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.update();
        let stats = app.world().resource::<CellStreamingStats>();
        assert!(stats.last_error.is_none(), "{:?}", stats.last_error);
        if source_is_synchronized(app.world(), hash) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Terrain or colliders not synchronized"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_landmarks(&mut app);
}

fn assert_landmarks(app: &mut App) {
    let world = app.world_mut();
    let mut meshes = world.query::<(&StreamedTerrainCell, &Mesh3d, &Transform)>();
    let mut colliders = world.query::<(&TerrainHeightfieldCollider, &Collider, &Transform)>();
    let assets = world.resource::<Assets<Mesh>>();
    let mut measured = Vec::new();
    for (x, z, altitude) in [(0., 0., 12.), (20., 0., 18.), (0., -20., 24.)] {
        let mut vertices = Vec::new();
        for (cell, mesh, transform) in meshes.iter(world) {
            if cell.detail != CellDetail::Full {
                continue;
            }
            let mesh = assets.get(&mesh.0).expect("published mesh");
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing mesh positions");
            };
            for position in positions {
                let vertex = transform.transform_point(Vec3::from_array(*position));
                if (vertex.x - x).abs() < 0.0001 && (vertex.z - z).abs() < 0.0001 {
                    vertices.push(vertex);
                }
            }
        }
        assert!(!vertices.is_empty(), "no mesh at {x},{z}");
        assert!(
            vertices.iter().all(|v| (v.y - altitude).abs() < 0.0001),
            "mesh vertices {vertices:?}"
        );
        measured.push(vertices[0]);
        let mut hits = Vec::new();
        for (_, collider, transform) in colliders.iter(world) {
            assert_eq!(transform.rotation, Quat::IDENTITY);
            assert_eq!(transform.scale, Vec3::ONE);
            let origin = Vec3::new(x, 100., z) - transform.translation;
            let ray = Ray::new(
                Vector::new(origin.x, origin.y, origin.z),
                Vector::new(0., -1., 0.),
            );
            let field = collider.as_heightfield().expect("terrain collider");
            if let Some(distance) = field.raw.cast_local_ray(&ray, 200., true) {
                hits.push(100. - distance);
            }
        }
        println!("X={x} Z={z} mesh={vertices:?} Rapier={hits:?}");
        assert!(!hits.is_empty(), "no heightfield at {x},{z}");
        assert!(
            hits.iter().all(|y| (y - altitude).abs() < 0.001),
            "heightfield {hits:?}"
        );
    }
    let east = measured[1] - measured[0];
    let north = measured[2] - measured[0];
    assert!(east.xz().abs_diff_eq(Vec2::new(20., 0.), 0.0001));
    assert!(north.xz().abs_diff_eq(Vec2::new(0., -20.), 0.0001));
    assert!((east.xz().length() - 20.).abs() < 0.0001);
    assert!((north.xz().length() - 20.).abs() < 0.0001);
    assert!(east.cross(north).y > 0.);
}
