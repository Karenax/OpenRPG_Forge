use forge_core::{CommandId, EntityId, ModuleId};
use forge_project::zone_authoring::{
    gameplay::GameplayDocument,
    paths::{AuthoredPath, PathEdit, PathPoint},
    rivers::{AuthoredRiver, RiverEdit},
    session::ZoneEditSession,
    start::ZoneStart,
};

use forge_project::VegetationDocument;
use forge_world::{
    TerrainChunkCoordinate, VegetationGenerationPlan, VisualValleyTerrainRecipe,
    VisualValleyVegetationRecipe,
};

#[test]
fn reopened_vegetation_keeps_identity_in_reverse_sector_order() {
    let terrain = VisualValleyTerrainRecipe::default().build().unwrap();
    let vegetation = VisualValleyVegetationRecipe::default().build().unwrap();
    let reopened = VegetationDocument::from_json(&vegetation.to_pretty_json().unwrap()).unwrap();
    let first = VegetationGenerationPlan::from_documents(&terrain, &vegetation).unwrap();
    let replay = VegetationGenerationPlan::from_documents(&terrain, &reopened).unwrap();
    let coordinates = [
        TerrainChunkCoordinate { x: 2, z: 2 },
        TerrainChunkCoordinate { x: 3, z: 2 },
        TerrainChunkCoordinate { x: 2, z: 3 },
    ];
    let expected = coordinates.map(|coordinate| first.generate_chunk(coordinate).unwrap());
    assert!(expected.iter().any(|chunk| !chunk.instances.is_empty()));
    for (coordinate, chunk) in coordinates.into_iter().zip(expected).rev() {
        assert_eq!(replay.generate_chunk(coordinate).unwrap(), chunk);
    }
}

#[test]
fn same_recipe_replay_keeps_quest_links_and_moving_river_keeps_locked_path_and_actor() {
    let (mut session, gameplay) = prepare_vegetation_and_gameplay();
    let (path, start, moved) = edit_path_start_and_river(&mut session);
    verify_replayed_identity(&session, &gameplay, &path, start, &moved);
}

fn prepare_vegetation_and_gameplay() -> (ZoneEditSession, GameplayDocument) {
    let mut session = ZoneEditSession::from_initial_terrain(
        forge_project::authoring::new_terrain("mon31-32", "zone", "Zone").unwrap(),
    )
    .unwrap();
    let mut base = session.head().base.clone();
    let mut vegetation = forge_project::VegetationDocument::from_json(include_str!(
        "../../../examples/visual_valley/vegetation.v1.json"
    ))
    .unwrap();
    vegetation.project_id = base.terrain.project_id;
    vegetation.area_id = base.terrain.area_id;
    for layer in &mut vegetation.layers {
        layer.material_filter = None;
    }
    base.vegetation = Some(vegetation);
    let initial = session
        .head()
        .prepare_regeneration(base, CommandId::deterministic("initial"))
        .unwrap();
    session.execute(&initial).unwrap();
    let id = |name: &str| EntityId::deterministic(format!("mon31-32/{name}"));
    let area = session.head().base.terrain.area_id;
    let actor = |name: &str, role: &str, dialogue: Option<EntityId>| {
        serde_json::json!({
            "id":id(name),"name":name,"role":role,
            "position":{"x":90,"y":22,"z":162},"max_vitality":100,"protection":0,
            "inventory_capacity":20,"dialogue":dialogue,"patrol":[],"flees_danger":false
        })
    };
    let gameplay: GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("mon31-32/module"),
        "area_id":area,"player":id("player"),
        "profile":{"id":"forge.gate3-minimal","version":1,"interaction_range_m":3.0,
            "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,
            "max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "actors":[actor("player","player",None),actor("Mara","friendly",Some(id("dialogue")))],
        "items":[{"id":id("proof"),"name":"Preuve","max_stack":5},
                 {"id":id("reward"),"name":"Récompense","max_stack":5}],
        "objects":[],"places":[],
        "dialogues":[{"id":id("dialogue"),"start":id("node"),"nodes":[
            {"id":id("node"),"text":"Une quête","choices":[
                {"id":id("choice"),"text":"Accepter","condition":{"kind":"quest","quest":id("quest"),"status":"available"},
                 "effects":[{"kind":"accept_quest","quest":id("quest")}],"next":null}
            ]}
        ]}],
        "quests":[{"id":id("quest"),"name":"La rive","giver":id("Mara"),
            "required_item":id("proof"),"required_quantity":1,
            "reward_item":id("reward"),"reward_quantity":1}]
    })).unwrap();
    let edit = session
        .head()
        .prepare_gameplay(Some(gameplay.clone()), CommandId::deterministic("quest"))
        .unwrap();
    session.execute(&edit).unwrap();
    (session, gameplay)
}

fn edit_path_start_and_river(
    session: &mut ZoneEditSession,
) -> (AuthoredPath, ZoneStart, AuthoredRiver) {
    let id = |name: &str| EntityId::deterministic(format!("mon31-32/{name}"));
    let path = AuthoredPath {
        id: id("path"),
        name: "Sentier verrouillé".into(),
        points: vec![
            PathPoint {
                x_m: 80.0,
                z_m: 162.0,
            },
            PathPoint {
                x_m: 96.0,
                z_m: 162.0,
            },
        ],
        width_m: 3.0,
        shoulder_m: 1.0,
        profile: None,
        locked: true,
    };
    let edit = session
        .head()
        .prepare_path(
            CommandId::deterministic("path"),
            PathEdit::Insert { path: path.clone() },
        )
        .unwrap();
    session.execute(&edit).unwrap();
    let start = ZoneStart {
        x_m: 90.0,
        z_m: 162.0,
        facing_degrees: Some(90.0),
    };
    let edit = session
        .head()
        .prepare_start(Some(start), CommandId::deterministic("start"))
        .unwrap();
    session.execute(&edit).unwrap();
    let terrain = &session.head().base.terrain;
    let mut water: forge_project::WaterDocument = serde_json::from_str(include_str!(
        "../../../examples/visual_valley/water.v1.json"
    ))
    .unwrap();
    water.project_id = terrain.project_id;
    water.area_id = terrain.area_id;
    water.river.algorithm = forge_project::RiverPathAlgorithm::PiecewiseLinearV1;
    water.river.elevation_policy = forge_project::RiverElevationPolicy::AuthoredSurfaceV1;
    let river = AuthoredRiver {
        id: id("river"),
        water,
        maximum_cut_m: 8.0,
        locked: false,
    };
    let edit = session
        .head()
        .prepare_river(
            CommandId::deterministic("river"),
            RiverEdit::Insert {
                river: river.clone(),
            },
        )
        .unwrap();
    session.execute(&edit).unwrap();
    let mut moved = river.clone();
    for point in &mut moved.water.river.control_points {
        point.center_m.z += 2.0;
    }
    let edit = session
        .head()
        .prepare_river(
            CommandId::deterministic("move-river"),
            RiverEdit::Replace {
                river: moved.clone(),
            },
        )
        .unwrap();
    session.execute(&edit).unwrap();
    (path, start, moved)
}

fn verify_replayed_identity(
    session: &ZoneEditSession,
    gameplay: &GameplayDocument,
    path: &AuthoredPath,
    start: ZoneStart,
    moved: &AuthoredRiver,
) {
    let id = |name: &str| EntityId::deterministic(format!("mon31-32/{name}"));
    assert_eq!(
        session.head().corrections.paths.as_deref().unwrap(),
        std::slice::from_ref(path)
    );
    assert_eq!(
        session.head().corrections.gameplay.as_deref(),
        Some(gameplay)
    );
    assert_eq!(session.head().corrections.start.as_deref(), Some(&start));
    let mut changed_path = (*path).clone();
    changed_path.points[0].z_m += 1.0;
    assert!(
        session
            .head()
            .prepare_path(
                CommandId::deterministic("locked-path"),
                PathEdit::Replace { path: changed_path }
            )
            .is_err()
    );
    let archive = session.archive_bytes().unwrap();
    let mut first = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let mut second = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    for replay in [&mut first, &mut second] {
        let original = replay.head().base.clone();
        let mut alternate = original.clone();
        alternate.vegetation.as_mut().unwrap().seed ^= 1;
        for (base, command) in [(alternate, "alternate"), (original, "same-recipe")] {
            let request = replay
                .head()
                .prepare_regeneration(base, CommandId::deterministic(command))
                .unwrap();
            replay.execute(&request).unwrap();
        }
    }
    assert_eq!(first.head().base, second.head().base);
    assert_eq!(first.head().corrections, second.head().corrections);
    let doc = first.head().corrections.gameplay.as_deref().unwrap();
    assert_eq!(doc, gameplay);
    assert_eq!(
        first.head().corrections.paths.as_deref(),
        Some(std::slice::from_ref(path))
    );
    assert_eq!(first.head().corrections.start.as_deref(), Some(&start));
    assert_eq!(
        first.head().corrections.rivers.as_deref(),
        Some(std::slice::from_ref(moved))
    );
    assert_eq!(doc.quest(id("quest")).unwrap().giver, id("Mara"));
    assert_eq!(
        serde_json::to_value(&doc.dialogue(id("dialogue")).unwrap().nodes[0].choices[0].effects)
            .unwrap(),
        serde_json::json!([{"kind":"accept_quest","quest":id("quest")}])
    );
    let plan = |replay: &ZoneEditSession| {
        let (terrain, vegetation) = replay.head().effective().unwrap();
        VegetationGenerationPlan::from_documents_with_waterways(
            &terrain,
            &vegetation.unwrap(),
            replay.head().corrections.paths.as_deref().unwrap(),
            replay.head().corrections.rivers.as_deref().unwrap(),
        )
        .unwrap()
    };
    let a = plan(&first);
    let b = plan(&second);
    let coordinates = [
        TerrainChunkCoordinate { x: 2, z: 2 },
        TerrainChunkCoordinate { x: 3, z: 2 },
        TerrainChunkCoordinate { x: 2, z: 3 },
    ];
    let chunks = coordinates.map(|coordinate| a.generate_chunk(coordinate).unwrap());
    assert!(chunks.iter().any(|chunk| !chunk.instances.is_empty()));
    for (coordinate, chunk) in coordinates.into_iter().zip(chunks).rev() {
        assert_eq!(b.generate_chunk(coordinate).unwrap(), chunk);
    }
}
