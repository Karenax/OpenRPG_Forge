use forge_core::{EntityId, Vec3};
use forge_project::{
    VegetationDensityMask,
    authoring::new_terrain,
    building::RoomDimensions,
    zone_authoring::{
        buildings::AuthoredBuilding,
        paths::{AuthoredPath, PathPoint},
    },
};
use forge_world::{VegetationGenerationPlan, editor_vegetation};

#[test]
fn reserved_path_building_and_zero_density_band_survive_replay() {
    let terrain = new_terrain("reserved", "zone", "Zone").unwrap();
    let vegetation = editor_vegetation::prepare(&terrain, 42).unwrap();
    let path = AuthoredPath {
        id: EntityId::deterministic("reserved-path"),
        name: "Sentier".into(),
        width_m: 64.0,
        shoulder_m: 8.0,
        profile: None,
        locked: false,
        points: vec![
            PathPoint {
                x_m: -190.0,
                z_m: 0.0,
            },
            PathPoint {
                x_m: 190.0,
                z_m: 0.0,
            },
        ],
    };
    let building = reserved_building();
    let in_path = |x: f32, z: f32| (x - x.clamp(-190.0, 190.0)).hypot(z) <= 40.0;
    let in_building = |x: f32, z: f32| x.abs() <= 64.0 && z.abs() <= 64.0;
    let in_band = |x: f32, z: f32| (110.0..150.0).contains(&x) && (90.0..150.0).contains(&z);
    let baseline = VegetationGenerationPlan::from_documents(&terrain, &vegetation)
        .unwrap()
        .generate()
        .unwrap();
    let positions = |generated: &forge_world::GeneratedVegetation| {
        generated
            .chunks
            .iter()
            .flat_map(|chunk| &chunk.instances)
            .map(|p| (p.position_m.x, p.position_m.z))
            .collect::<Vec<_>>()
    };
    let before = positions(&baseline);
    assert!(before.iter().any(|&(x, z)| in_path(x, z)));
    assert!(
        before
            .iter()
            .any(|&(x, z)| in_building(x, z) && !in_path(x, z))
    );
    assert!(before.iter().any(|&(x, z)| in_band(x, z)));
    let plan = VegetationGenerationPlan::from_documents_with_buildings(
        &terrain,
        &vegetation,
        std::slice::from_ref(&path),
        &[],
        std::slice::from_ref(&building),
    )
    .unwrap();
    let first = plan.generate().unwrap();
    assert_eq!(first, plan.generate().unwrap());
    let after = positions(&first);
    assert!(
        after
            .iter()
            .all(|&(x, z)| !in_path(x, z) && !in_building(x, z))
    );
    assert!(!after.is_empty());

    // A flat zero-density strip on the existing two-metre mask grid.
    let mut painted = vegetation.clone();
    let mask = reserved_band_mask();
    for layer in &mut painted.layers {
        layer.density_mask = Some(mask.clone());
    }
    let painted_plan = VegetationGenerationPlan::from_documents_with_buildings(
        &terrain,
        &painted,
        std::slice::from_ref(&path),
        &[],
        std::slice::from_ref(&building),
    )
    .unwrap();
    let result = painted_plan.generate().unwrap();
    assert_eq!(result, painted_plan.generate().unwrap());
    let final_positions = positions(&result);
    assert!(
        final_positions
            .iter()
            .all(|&(x, z)| !in_path(x, z) && !in_building(x, z) && !in_band(x, z))
    );
    assert!(!final_positions.is_empty());
}

fn reserved_band_mask() -> VegetationDensityMask {
    let mut mask = VegetationDensityMask {
        vertices_per_axis: 257,
        samples_u8: vec![255; 257 * 257],
    };
    for z in 0..257 {
        for x in 0..257 {
            let wx = f32::from(u16::try_from(x).unwrap()) * 2.0 - 256.0;
            let wz = f32::from(u16::try_from(z).unwrap()) * 2.0 - 256.0;
            if (100.0..=160.0).contains(&wx) && (80.0..=160.0).contains(&wz) {
                mask.samples_u8[z * 257 + x] = 0;
            }
        }
    }
    mask
}

fn reserved_building() -> AuthoredBuilding {
    AuthoredBuilding {
        id: EntityId::deterministic("reserved-building"),
        name: "Moulin".into(),
        generator_version: 1,
        origin_m: Vec3::ZERO,
        yaw_degrees: 0.0,
        locked: false,
        door_offset_override_m: None,
        dimensions: RoomDimensions {
            width_m: 128.0,
            depth_m: 128.0,
            clear_height_m: 3.0,
            wall_m: 0.25,
            slab_m: 0.2,
            door_width_m: 1.4,
            door_height_m: 2.2,
            door_offset_x_m: 0.0,
        },
    }
}
