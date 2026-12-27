use forge_core::CommandId;
use forge_project::{
    TerrainDocument,
    authoring::new_terrain,
    terrain_edit::{TerrainAction, TerrainEdit, TerrainEditRequest, TerrainEditSession},
};
use forge_world::{
    GeneratedTerrain, TERRAIN_CHUNK_VERTICES_PER_AXIS, TerrainChunkCoordinate,
    TerrainGenerationPlan, TerrainPartialUpdateRequest,
    terrain_brush::{BrushOperation, TerrainBrush},
    terrain_brush_stroke::TerrainBrushStroke,
    terrain_material_brush::{MaterialBrushOperation, TerrainMaterialBrushStroke},
};

fn command(session: &mut TerrainEditSession, action: TerrainAction, key: &str) {
    session
        .execute(&TerrainEditRequest {
            command_id: CommandId::deterministic(key),
            expected_revision: session.document().revision,
            expected_hash: session.document().content_hash().unwrap(),
            action,
        })
        .unwrap();
}

fn transition(source: &TerrainDocument, target: &TerrainDocument, cache: &mut GeneratedTerrain) {
    let plan = TerrainGenerationPlan::from_document(source).unwrap();
    let update = plan
        .apply_authoring_snapshot(
            cache,
            TerrainPartialUpdateRequest {
                base_revision: source.revision,
                base_document_hash: plan.document_hash(),
                target_document: target.clone(),
            },
        )
        .unwrap();
    for x in [3, 4] {
        assert!(
            update
                .mesh_chunks()
                .iter()
                .any(|chunk| chunk.coordinate == TerrainChunkCoordinate { x, z: 3 })
        );
    }
    update.apply_to_cache(cache).unwrap();
    let full = TerrainGenerationPlan::from_document(target)
        .unwrap()
        .generate()
        .unwrap();
    assert_eq!(*cache, full);
    let chunks = &cache.chunks;
    let chunk = |x| {
        chunks
            .iter()
            .find(|c| c.coordinate == TerrainChunkCoordinate { x, z: 3 })
            .unwrap()
    };
    let left = chunk(3);
    let right = chunk(4);
    let side = usize::from(TERRAIN_CHUNK_VERTICES_PER_AXIS);
    for row in 0..side {
        let a = row * side + side - 1;
        let b = row * side;
        assert_eq!(
            left.positions_m[a].map(f32::to_bits),
            right.positions_m[b].map(f32::to_bits)
        );
        assert_eq!(
            left.normals[a].map(f32::to_bits),
            right.normals[b].map(f32::to_bits)
        );
        assert_eq!(left.material_weights[a], right.material_weights[b]);
    }
}

#[test]
fn brush_crosses_two_chunks_and_undo_redo_preserve_seam() {
    let mut original = new_terrain("border", "zone", "Zone").unwrap();
    original.schema_version = 3;
    let mut session = TerrainEditSession::new(original.clone()).unwrap();
    let mut cache = TerrainGenerationPlan::from_document(&original)
        .unwrap()
        .generate()
        .unwrap();
    let untouched = cache.chunks[0].clone();
    let points = vec![[-12.0, -32.0], [12.0, -32.0]];
    let brush = TerrainBrush {
        x_m: -12.0,
        z_m: -32.0,
        radius_m: 8.0,
        strength: 1.0,
        operation: BrushOperation::RaiseLower { metres: 3.0 },
    };
    let raise = TerrainBrushStroke {
        brush,
        points: points.clone(),
    }
    .prepare(&original)
    .unwrap();
    command(&mut session, TerrainAction::Edit(raise), "raise");
    let raised = session.document().clone();
    transition(&original, &raised, &mut cache);
    let plan = TerrainGenerationPlan::from_document(&raised).unwrap();
    assert!(plan.height_at(-4.0, -32.0).unwrap() > 0.0);
    assert!(plan.height_at(4.0, -32.0).unwrap() > 0.0);
    command(&mut session, TerrainAction::Undo, "undo-raise");
    let undone = session.document().clone();
    transition(&raised, &undone, &mut cache);
    assert_eq!(undone.height_deltas, original.height_deltas);
    command(&mut session, TerrainAction::Redo, "redo-raise");
    let redone = session.document().clone();
    transition(&undone, &redone, &mut cache);
    let smooth = TerrainBrushStroke {
        brush: TerrainBrush {
            operation: BrushOperation::Smooth,
            ..brush
        },
        points: points.clone(),
    }
    .prepare(&redone)
    .unwrap();
    command(&mut session, TerrainAction::Edit(smooth), "smooth");
    let smoothed = session.document().clone();
    transition(&redone, &smoothed, &mut cache);
    let paint = TerrainMaterialBrushStroke {
        radius_m: 8.0,
        strength: 1.0,
        points,
        operation: MaterialBrushOperation::Paint(smoothed.material_layers[1].id.clone()),
    }
    .prepare(&smoothed)
    .unwrap();
    assert!(matches!(paint, TerrainEdit::SetMaterialOverrides { .. }));
    command(&mut session, TerrainAction::Edit(paint), "paint");
    let painted = session.document().clone();
    transition(&smoothed, &painted, &mut cache);
    command(&mut session, TerrainAction::Undo, "undo-paint");
    let unpainted = session.document().clone();
    transition(&painted, &unpainted, &mut cache);
    assert_eq!(unpainted.material_overrides, smoothed.material_overrides);
    command(&mut session, TerrainAction::Redo, "redo-paint");
    let repainted = session.document().clone();
    transition(&unpainted, &repainted, &mut cache);
    assert_eq!(repainted.material_overrides, painted.material_overrides);
    assert_eq!(cache.chunks[0], untouched);
    let reopened =
        TerrainEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    assert_eq!(reopened.document(), session.document());
}
