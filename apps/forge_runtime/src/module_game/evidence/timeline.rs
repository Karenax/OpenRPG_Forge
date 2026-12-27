//! Sparse, opt-in observations aligned to the existing main-frame trace.
//! No measurement feeds back into the renderer or the gameplay clock.
use bevy::{diagnostic::DiagnosticsStore, prelude::*};
use forge_delivery::module_runtime::{ModuleAdmission, ModuleLoadOrigin};
use forge_engine::cell_streaming::{
    CellStreamingStats, PlayerCellStreamingStatus, TerrainHlodStats,
};
use serde::Serialize;

const LIMIT: usize = 512;
const HEARTBEAT: u32 = 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Terrain {
    cells: usize,
    detailed: usize,
    coarse: usize,
    triangles: usize,
    cpu_mesh_bytes: u64,
    transitions: u64,
    discarded_jobs: u64,
    pending: bool,
    last_preparation_ms: Option<f64>,
    physics_ready: Option<bool>,
    protected_cells: Option<usize>,
    distant_tiles: Option<usize>,
    distant_cpu_mesh_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct ObjectProjection {
    generation: u64,
    source_objects: usize,
    source_triangles: usize,
    selected_triangles: usize,
    rendered_batches: usize,
    derived_mesh_bytes: u64,
    discarded_jobs: u64,
    pending: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Residency {
    terrain: Option<Terrain>,
    objects: Option<ObjectProjection>,
    projection_ready: bool,
    simulation_ready: Option<bool>,
}

impl Residency {
    fn read(world: &World, ready: bool) -> Self {
        let physics = world.get_resource::<PlayerCellStreamingStatus>();
        let distant = world.get_resource::<TerrainHlodStats>();
        let terrain = world
            .get_resource::<CellStreamingStats>()
            .map(|stats| Terrain {
                cells: stats.resident_cells,
                detailed: stats.detailed_cells,
                coarse: stats.coarse_cells,
                triangles: stats.resident_triangles,
                cpu_mesh_bytes: stats.cpu_mesh_bytes,
                transitions: stats.committed_transitions,
                discarded_jobs: stats.discarded_jobs,
                pending: stats.pending,
                last_preparation_ms: usable(stats.last_preparation_ms),
                physics_ready: physics.map(|v| v.ready),
                protected_cells: physics.map(|v| v.protected_cells),
                distant_tiles: distant.map(|v| v.tiles),
                distant_cpu_mesh_bytes: distant.map(|v| v.cpu_mesh_bytes),
            });
        let objects = world
            .get_resource::<forge_engine::static_hlod::StaticHlodStats>()
            .filter(|stats| stats.enabled)
            .map(|stats| ObjectProjection {
                generation: stats.generation,
                source_objects: stats.source_objects,
                source_triangles: stats.source_triangles,
                selected_triangles: stats.selected_triangles,
                rendered_batches: stats.rendered_batches,
                derived_mesh_bytes: stats.derived_mesh_bytes,
                discarded_jobs: stats.discarded_jobs,
                pending: stats.pending,
            });
        Self {
            terrain,
            objects,
            projection_ready: ready,
            simulation_ready: world
                .get_resource::<forge_engine::PlayerSimulationReady>()
                .map(|v| v.0),
        }
    }
}

fn usable(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

#[derive(Clone, Debug, Serialize)]
struct Reading {
    value: f64,
    unit: String,
    age_ms: f64,
}

fn reading(world: &World, path: &str) -> Option<Reading> {
    let store = world.get_resource::<DiagnosticsStore>()?;
    let item = store
        .iter()
        .find(|d| d.is_enabled && d.path().as_str() == path)?;
    let sample = item.measurement()?;
    Some(Reading {
        value: usable(Some(sample.value))?,
        unit: item.suffix.to_string(),
        age_ms: sample.time.elapsed().as_secs_f64() * 1000.0,
    })
}

#[derive(Clone, Debug, Serialize)]
struct Sample {
    frame: u32,
    tick: u64,
    since_load_ms: f64,
    last_frame_ms: Option<f64>,
    main_elapsed_ms: Option<f64>,
    opaque_gpu: Option<Reading>,
    opaque_cpu: Option<Reading>,
    opaque_clipper_primitives: Option<Reading>,
    pipelines: Option<usize>,
    pipelines_pending: Option<usize>,
    pipelines_failed: Option<usize>,
    pipeline_observation_frame: Option<u32>,
    player_position_m: Option<[f32; 3]>,
    state: Residency,
}

#[derive(Clone, Default, Serialize)]
pub(super) struct Timeline {
    samples: Vec<Sample>,
    truncated: bool,
    first_projection_ready_ms: Option<f64>,
    first_simulation_ready_ms: Option<f64>,
    first_horizontal_motion_ms: Option<f64>,
    #[serde(skip)]
    first_position: Option<Vec3>,
}

impl Timeline {
    pub(super) fn observe(
        &mut self,
        world: &World,
        observed: &super::ProjectionObservation,
        ready: bool,
        since_load_ms: f64,
    ) {
        let state = Residency::read(world, ready);
        let frame = observed.frame;
        let player = world
            .get_resource::<forge_engine::PlayerRuntimeSnapshot>()
            .map(|player| player.player_position)
            .filter(|position| position.is_finite());
        if ready {
            self.first_projection_ready_ms.get_or_insert(since_load_ms);
            if state.simulation_ready == Some(true) {
                self.first_simulation_ready_ms.get_or_insert(since_load_ms);
                if let Some(position) = player {
                    let initial = self.first_position.get_or_insert(position);
                    if (position.xz() - initial.xz()).length_squared() >= 0.01 {
                        self.first_horizontal_motion_ms.get_or_insert(since_load_ms);
                    }
                }
            }
        }
        if self
            .samples
            .last()
            .is_some_and(|last| state == last.state && frame.saturating_sub(last.frame) < HEARTBEAT)
        {
            return;
        }
        if self.samples.len() >= LIMIT {
            self.truncated = true;
            return;
        }
        let renderer = &observed.renderer;
        let pipelines = renderer.observed.then_some(renderer);
        self.samples.push(Sample {
            frame,
            tick: observed.tick,
            since_load_ms,
            last_frame_ms: world
                .get_resource::<Time<Real>>()
                .and_then(|clock| usable(Some(clock.delta_secs_f64() * 1000.0)))
                .filter(|ms| *ms > 0.0),
            main_elapsed_ms: world
                .get_resource::<forge_engine::render_timing::MainClock>()
                .and_then(|clock| usable(clock.elapsed_ms())),
            opaque_gpu: reading(world, "render/main_opaque_pass_3d/elapsed_gpu"),
            opaque_cpu: reading(world, "render/main_opaque_pass_3d/elapsed_cpu"),
            opaque_clipper_primitives: reading(
                world,
                "render/main_opaque_pass_3d/clipper_primitives_out",
            ),
            pipelines: pipelines.map(|r| r.pipelines),
            pipelines_pending: pipelines.map(|r| r.pending),
            pipelines_failed: pipelines.map(|r| r.failed),
            pipeline_observation_frame: pipelines.map(|r| r.frame),
            player_position_m: player.map(|p| p.to_array()),
            state,
        });
    }

    pub(super) fn summary(&self, admission: ModuleAdmission) -> serde_json::Value {
        let origin = match admission.origin {
            ModuleLoadOrigin::InstalledDirectory => "installed_directory",
            ModuleLoadOrigin::CachedArchive => "verified_existing_archive",
            ModuleLoadOrigin::ExtractedArchive => "new_archive_extraction",
            ModuleLoadOrigin::ConcurrentExtraction => "concurrent_archive_extraction",
        };
        serde_json::json!({
            "schema": "forge.module-load-timeline.v1",
            "scope": "Since the start of module admission. Observations at state changes and every 60 main frames. First motion is a horizontal displacement of at least 0.1 m after readiness, irrespective of cause. Mesh sizes estimate CPU storage. Opaque readings are asynchronous and do not measure total GPU time or display latency.",
            "origin": origin,
            "package_ms": admission.package.as_secs_f64()*1000.0,
            "zone_ms": admission.zone.as_secs_f64()*1000.0,
            "source_blobs_ms": admission.source_blobs.as_secs_f64()*1000.0,
            "gpu_draw_calls": null,
            "gpu_draw_call_status": "unavailable_bevy_0_19_no_global_counter",
            "maximum_samples": LIMIT,
            "observations": self,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::ProjectionObservation;
    use super::*;
    use std::time::{Duration, Instant};

    fn observed_at(frame: u32) -> ProjectionObservation {
        serde_json::from_value(serde_json::json!({
            "pid": 1, "frame": frame, "module_id": null, "area_id": null,
            "source_hash": null, "functional_hash": null, "gameplay_ready": true,
            "tick": 2, "simulation_error": null, "visual_error": null,
            "visual_expected": 0, "visual_spawned": 0, "visual_ready": 0,
            "manual_projection_ready": true, "visuals": [], "manual": [],
            "renderer": {"observed": false, "frame": 0, "pipelines": 0, "pending": 0, "failed": 0}
        }))
        .unwrap()
    }

    fn admission() -> ModuleAdmission {
        ModuleAdmission {
            origin: ModuleLoadOrigin::CachedArchive,
            started: Instant::now(),
            package: Duration::from_millis(6),
            zone: Duration::from_millis(7),
            source_blobs: Duration::from_millis(8),
        }
    }

    #[test]
    fn readiness_does_not_fabricate_graphics_or_input_or_vertical_motion() {
        let mut world = World::new();
        let mut timeline = Timeline::default();
        timeline.observe(&world, &observed_at(1), false, 15.0);
        world.insert_resource(forge_engine::PlayerRuntimeSnapshot::default());
        timeline.observe(&world, &observed_at(2), true, 21.0);
        world.insert_resource(forge_engine::PlayerSimulationReady(true));
        timeline.observe(&world, &observed_at(3), true, 23.0);
        world
            .resource_mut::<forge_engine::PlayerRuntimeSnapshot>()
            .player_position += Vec3::Y;
        timeline.observe(&world, &observed_at(4), true, 37.0);
        assert!(timeline.first_horizontal_motion_ms.is_none());
        world
            .resource_mut::<forge_engine::PlayerRuntimeSnapshot>()
            .player_position += Vec3::X;
        timeline.observe(&world, &observed_at(5), true, 56.0);
        timeline.observe(&world, &observed_at(63), true, 613.0);
        let report = timeline.summary(admission());
        assert_eq!(report["origin"], "verified_existing_archive");
        assert_eq!(report["package_ms"], 6.0);
        assert!(report["gpu_draw_calls"].is_null());
        let observations = &report["observations"];
        assert_eq!(observations["first_projection_ready_ms"], 21.0);
        assert_eq!(observations["first_simulation_ready_ms"], 23.0);
        assert_eq!(observations["first_horizontal_motion_ms"], 56.0);
        let samples = observations["samples"].as_array().unwrap();
        assert_eq!(samples.len(), 4);
        assert!(samples.iter().all(|sample| sample["opaque_gpu"].is_null()
            && sample["pipelines"].is_null()
            && sample["state"]["terrain"].is_null()));
        assert!(observations.get("first_position").is_none());
    }

    #[test]
    fn observations_are_bounded_and_zero_is_distinct_from_an_invalid_measurement() {
        assert_eq!(usable(Some(0.0)), Some(0.0));
        assert_eq!(usable(Some(f64::NAN)), None);
        assert_eq!(usable(Some(f64::INFINITY)), None);
        assert_eq!(usable(Some(-1.0)), None);
        let world = World::new();
        let mut timeline = Timeline::default();
        let mut observation = observed_at(0);
        for i in 0..=u32::try_from(LIMIT).unwrap() {
            observation.frame = i;
            timeline.observe(&world, &observation, i % 2 == 0, f64::from(i));
        }
        assert!(timeline.truncated);
        assert_eq!(timeline.samples.len(), LIMIT);
    }
}
