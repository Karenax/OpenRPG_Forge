//! Explicit, transient comparison with a camera observed in an exported game.
use bevy::prelude::*;
use serde::Deserialize;
use wasm_bindgen::JsValue;

#[derive(Deserialize)]
struct Request {
    schema: String,
    position: [f32; 3],
    rotation_xyzw: [f32; 4],
    fov_y_radians: f32,
    near: f32,
    far: f32,
    aspect_ratio: f32,
    viewport_physical: [u32; 2],
    solar_hours: Option<f64>,
}

impl Request {
    fn parse(text: &str) -> Result<Self, &'static str> {
        if text.len() > 4096 {
            return Err("request too large");
        }
        let v: Self = serde_json::from_str(text).map_err(|_| "invalid request")?;
        let q = Quat::from_array(v.rotation_xyzw);
        if v.schema != "forge-game-camera-diagnostic-v1"
            || !v
                .position
                .iter()
                .all(|x| x.is_finite() && x.abs() <= 1_000_000.0)
            || !q.is_finite()
            || (q.length_squared() - 1.0).abs() > 0.001
            || !v.fov_y_radians.is_finite()
            || !(0.01..3.13).contains(&v.fov_y_radians)
            || !v.near.is_finite()
            || v.near <= 0.0
            || !v.far.is_finite()
            || v.far <= v.near
            || v.far > 1_000_000.0
            || !v.aspect_ratio.is_finite()
            || !(0.05..20.0).contains(&v.aspect_ratio)
            || v.viewport_physical.iter().any(|&x| x == 0 || x > 16384)
            || v.solar_hours
                .is_some_and(|x| !x.is_finite() || !(0.0..24.0).contains(&x))
        {
            return Err("invalid camera values");
        }
        Ok(v)
    }
}

#[derive(Default)]
struct Saved(Option<(Entity, Transform, Projection)>);

fn property(name: &str) -> Option<JsValue> {
    let window = web_sys::window()?;
    js_sys::Reflect::get(&window, &JsValue::from_str(name))
        .ok()
        .filter(|v| !v.is_null() && !v.is_undefined())
}
fn output(value: serde_json::Value) {
    if let Some(window) = web_sys::window() {
        if let Ok(value) = js_sys::JSON::parse(&value.to_string()) {
            let _ = js_sys::Reflect::set(
                &window,
                &JsValue::from_str("__forgeCameraDiagnosticObserved"),
                &value,
            );
        }
    }
}
fn request() -> Result<Option<Request>, &'static str> {
    let Some(value) = property("__forgeCameraDiagnostic") else {
        return Ok(None);
    };
    let text = js_sys::JSON::stringify(&value)
        .ok()
        .and_then(|v| v.as_string())
        .ok_or("invalid request")?;
    Request::parse(&text).map(Some)
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        apply
            .after(crate::authoring_camera::navigate)
            .before(forge_engine::cell_streaming::CellStreamingSet::Update),
    )
    .add_systems(
        PostUpdate,
        observe
            .after(bevy::camera::CameraUpdateSystems)
            .after(bevy::transform::TransformSystems::Propagate),
    );
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn apply(
    mut cameras: Query<
        (
            Entity,
            &Camera,
            &mut Transform,
            &mut Projection,
            Has<ChildOf>,
        ),
        crate::authoring_camera::EditorCameraFilter,
    >,
    mut saved: Local<Saved>,
    mut observer: Option<ResMut<forge_engine::cell_streaming::CellStreamingObserver>>,
) {
    let request = match request() {
        Ok(value) => value,
        Err(error) => {
            output(serde_json::json!({"error": error}));
            None
        }
    };
    let mut active = cameras.iter_mut().filter(|(_, c, _, _, _)| c.is_active);
    let Some((entity, _, mut transform, mut projection, parented)) = active.next() else {
        return;
    };
    if active.next().is_some() || parented {
        output(serde_json::json!({"error":"camera ambiguous or parented"}));
        return;
    }
    if let Some(request) = request {
        if !matches!(*projection, Projection::Perspective(_)) {
            output(serde_json::json!({"error":"camera is not perspective"}));
            return;
        }
        if saved.0.as_ref().is_some_and(|(id, _, _)| *id != entity) {
            output(serde_json::json!({"error":"camera replaced"}));
            return;
        }
        if saved.0.is_none() {
            saved.0 = Some((entity, *transform, projection.clone()));
        }
        if let Some(observer) = observer.as_mut() {
            observer.position_xz_m = [
                f64::from(request.position[0]),
                f64::from(request.position[2]),
            ];
        }
        *transform = Transform::from_translation(Vec3::from_array(request.position))
            .with_rotation(Quat::from_array(request.rotation_xyzw));
        if let Projection::Perspective(p) = &mut *projection {
            p.fov = request.fov_y_radians;
            p.near = request.near;
            p.far = request.far;
        }
    } else if let Some((id, old_transform, old_projection)) = saved.0.take() {
        if id == entity {
            *transform = old_transform;
            *projection = old_projection;
            output(serde_json::json!({"status":"restored"}));
        }
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn observe(
    cameras: Query<
        (Entity, &Camera, &GlobalTransform, &Projection, Has<ChildOf>),
        crate::authoring_camera::EditorCameraFilter,
    >,
    environment: Option<Res<forge_engine::source_environment::host::Status>>,
    frame: Res<bevy::diagnostic::FrameCount>,
    lighting: forge_engine::source_graphics::LightingProbe,
) {
    let Ok(Some(request)) = request() else {
        return;
    };
    let mut active = cameras.iter().filter(|(_, c, _, _, _)| c.is_active);
    let Some((entity, camera, transform, Projection::Perspective(p), false)) = active.next() else {
        return;
    };
    if active.next().is_some() {
        return;
    }
    let (scale, rotation, position) = transform.to_scale_rotation_translation();
    output(serde_json::json!({
        "schema":"forge-studio-camera-observation-v1", "observed_frame":frame.0, "position":position.to_array(), "rotation_xyzw":rotation.to_array(), "scale":scale.to_array(),
        "fov_y_radians":p.fov, "near":p.near, "far":p.far, "aspect_ratio":p.aspect_ratio,
        "viewport_physical":camera.physical_viewport_size().map(|v| v.to_array()),
        "requested_viewport_physical":request.viewport_physical, "requested_aspect_ratio":request.aspect_ratio,
        "requested_solar_hours":request.solar_hours,
        "lighting":lighting.camera(entity),
        "solar_hours":environment.as_ref().and_then(|s| s.solar_hours_bits.map(f64::from_bits)),
        "environment_error":environment.as_ref().and_then(|s| s.error.as_deref()),
        "solar_ready":environment.as_ref().map(|s| s.solar_ready), "environment_ready":environment.as_ref().map(|s| s.ready),
        "world_from_view":transform.to_matrix().to_cols_array(), "clip_from_view":camera.clip_from_view().to_cols_array(),
        "scope":"CPU observation after camera update and transform propagation; solar time and GPU presentation not verified"
    }));
}
