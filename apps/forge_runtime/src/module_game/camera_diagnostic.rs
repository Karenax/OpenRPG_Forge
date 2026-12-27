//! Opt-in one-shot observation of the actual player camera after propagation.
use bevy::prelude::*;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

type PlayerCameras<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Camera,
        &'static GlobalTransform,
        &'static Projection,
    ),
    With<forge_engine::ForgePlayerCamera>,
>;

#[derive(Resource)]
struct ScenarioDestination {
    root: PathBuf,
    last_step: Option<usize>,
}

#[derive(Resource)]
struct Destination {
    path: std::path::PathBuf,
    frame: u32,
    elapsed: u32,
    done: bool,
    on_capture: bool,
}

pub(super) fn install(app: &mut App) {
    if let Some(path) = std::env::var_os("FORGE_GAME_CAMERA_DIAGNOSTIC_SCENARIO_DIR") {
        let requested = PathBuf::from(path);
        let output = std::env::var_os("FORGE_NATIVE_GAMEPLAY_OUTPUT_ROOT").map(PathBuf::from);
        let root = requested.canonicalize().ok();
        let allowed = output.and_then(|path| path.canonicalize().ok());
        if root.is_some()
            && root == allowed
            && requested
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
        {
            if let Some(root) = root {
                app.insert_resource(ScenarioDestination {
                    root,
                    last_step: None,
                });
                app.add_systems(
                    PostUpdate,
                    capture_scenario.after(bevy::transform::TransformSystems::Propagate),
                );
            }
        } else {
            error!("Scenario camera diagnostic directory is invalid");
        }
    }
    if let Some(path) = std::env::var_os("FORGE_GAME_CAMERA_DIAGNOSTIC") {
        let frame = std::env::var("FORGE_GAME_CAMERA_DIAGNOSTIC_FRAME")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| (1..=36_000).contains(value))
            .unwrap_or(600);
        let on_capture =
            std::env::var("FORGE_GAME_CAMERA_DIAGNOSTIC_ON_CAPTURE").as_deref() == Ok("1");
        app.insert_resource(Destination {
            path: path.into(),
            frame,
            elapsed: 0,
            done: false,
            on_capture,
        });
        if on_capture {
            app.add_systems(
                PostUpdate,
                capture
                    .run_if(capture_issued)
                    .after(bevy::transform::TransformSystems::Propagate),
            );
        } else {
            app.add_systems(
                PostUpdate,
                capture.after(bevy::transform::TransformSystems::Propagate),
            );
        }
    }
}

fn capture_issued(world: &World) -> bool {
    forge_engine::issued_capture_frame(world)
        == world
            .get_resource::<bevy::diagnostic::FrameCount>()
            .map(|frame| frame.0)
        && forge_engine::issued_capture_frame(world).is_some()
}

fn capture(
    keys: Res<ButtonInput<KeyCode>>,
    frame: Res<bevy::diagnostic::FrameCount>,
    mut destination: ResMut<Destination>,
    cameras: PlayerCameras,
    lighting: forge_engine::source_graphics::LightingProbe,
    environment: Option<Res<forge_engine::source_environment::host::Status>>,
) {
    if destination.done {
        return;
    }
    destination.elapsed += 1;
    if !destination.on_capture
        && destination.elapsed < destination.frame
        && !keys.just_pressed(KeyCode::F8)
    {
        return;
    }
    destination.done = true;
    let document = match camera_document(frame.0, &cameras, &lighting, environment.as_deref()) {
        Ok(document) => document,
        Err(reason) => {
            error!("{reason}");
            return;
        }
    };
    match serde_json::to_vec_pretty(&document)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            std::fs::write(&destination.path, bytes).map_err(|error| error.to_string())
        }) {
        Ok(()) => info!(path = %destination.path.display(), "Camera diagnostic saved"),
        Err(error) => error!(%error, "Camera diagnostic failed"),
    }
}

fn camera_document(
    frame: u32,
    cameras: &PlayerCameras<'_, '_>,
    lighting: &forge_engine::source_graphics::LightingProbe<'_, '_>,
    environment: Option<&forge_engine::source_environment::host::Status>,
) -> Result<serde_json::Value, &'static str> {
    let active: Vec<_> = cameras
        .iter()
        .filter(|(_, camera, _, _)| camera.is_active)
        .collect();
    let [(entity, camera, transform, Projection::Perspective(projection))] = active.as_slice()
    else {
        return Err("Camera diagnostic requires exactly one active perspective player camera");
    };
    let Some(viewport) = camera.physical_viewport_size() else {
        return Err("Camera diagnostic has no physical viewport yet");
    };
    let (_, rotation, position) = transform.to_scale_rotation_translation();
    let hours = environment
        .and_then(|status| status.solar_hours_bits)
        .map(f64::from_bits)
        .filter(|value| value.is_finite());
    let document = serde_json::json!({
        "schema": "forge-game-camera-diagnostic-v1",
        "observed_frame": frame,
        "lighting": lighting.camera(*entity),
        "position": position.to_array(),
        "rotation_xyzw": rotation.to_array(),
        "fov_y_radians": projection.fov,
        "near": projection.near,
        "far": projection.far,
        "aspect_ratio": projection.aspect_ratio,
        "world_from_view": transform.to_matrix().to_cols_array(),
        "clip_from_view": camera.clip_from_view().to_cols_array(),
        "viewport_physical": viewport.to_array(),
        "solar_hours": hours,
        "solar_ready": environment.map(|status| status.solar_ready),
        "environment_ready": environment.map(|status| status.ready),
    });
    Ok(document)
}

fn fresh_marker(
    marker: &forge_engine::ScenarioCaptureMarker,
    frame: u32,
    last_step: Option<usize>,
) -> bool {
    marker.frame == frame && last_step != Some(marker.step)
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)
}

fn capture_scenario(
    frame: Res<bevy::diagnostic::FrameCount>,
    marker: Option<Res<forge_engine::ScenarioCaptureMarker>>,
    mut destination: ResMut<ScenarioDestination>,
    cameras: PlayerCameras,
    lighting: forge_engine::source_graphics::LightingProbe,
    environment: Option<Res<forge_engine::source_environment::host::Status>>,
) {
    let Some(marker) = marker else {
        return;
    };
    if !fresh_marker(&marker, frame.0, destination.last_step) {
        return;
    }
    destination.last_step = Some(marker.step);
    let Some(name) = Path::new(&marker.name)
        .file_name()
        .and_then(|name| name.to_str())
    else {
        return;
    };
    if name != marker.name.as_str()
        || !Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        return;
    }
    let mut document = match camera_document(frame.0, &cameras, &lighting, environment.as_deref()) {
        Ok(document) => document,
        Err(reason) => {
            error!("{reason}");
            return;
        }
    };
    document["scenario_capture"] = serde_json::json!({"name":name,"step":marker.step,"scenario_sha256":marker.scenario_hash,"scope":"main-world screenshot request, not GPU presentation"});
    let path = destination.root.join(format!("{name}.camera.json"));
    match serde_json::to_vec_pretty(&document)
        .map_err(|error| error.to_string())
        .and_then(|bytes| write_new(&path, &bytes).map_err(|error| error.to_string()))
    {
        Ok(()) => info!(path = %path.display(), "Scenario camera diagnostic saved"),
        Err(error) => error!(%error, "Scenario camera diagnostic failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_frames_and_repeated_steps_are_refused() {
        let marker = forge_engine::ScenarioCaptureMarker {
            frame: 42,
            step: 3,
            name: "view.png".into(),
            scenario_hash: forge_core::bytes_sha256(b"plan"),
        };
        assert!(fresh_marker(&marker, 42, None));
        assert!(!fresh_marker(&marker, 43, None));
        assert!(!fresh_marker(&marker, 42, Some(3)));
        assert!(fresh_marker(&marker, 42, Some(2)));
    }
    #[test]
    fn existing_diagnostic_is_never_overwritten() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "forge-camera-exclusive-{}-{nonce}",
            std::process::id()
        ));
        write_new(&path, b"ancien").unwrap();
        assert!(write_new(&path, b"nouveau").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"ancien");
        std::fs::remove_file(path).unwrap();
    }
}
