//! Apply only the accepted zone's wind to the common editor scene.
use bevy::prelude::*;
use forge_engine::scene_look::SceneMood;
use forge_project::zone_authoring::wind::SceneWindSettings;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Default)]
enum Request {
    #[default]
    Idle,
    Apply(Option<SceneWindSettings>),
}

thread_local! {
    static MOOD: RefCell<Option<SceneMood>> = const { RefCell::new(None) };
    static REQUEST: Cell<Request> = const { Cell::new(Request::Idle) };
}

pub(super) fn observe(settings: Option<SceneWindSettings>) {
    REQUEST.with(|request| request.set(Request::Apply(settings)));
}

pub(super) fn observe_look(head: Option<&forge_project::zone_authoring::ZoneAuthoringHead>) {
    match head.map(SceneMood::from_head).transpose() {
        Ok(mood) => MOOD.with(|s| s.replace(Some(mood.unwrap_or_default()))),
        Err(error) => {
            crate::authoring_viewport::report(format!("Ambiance indisponible. {error}"));
            MOOD.with(|s| s.replace(Some(SceneMood::default())))
        }
    };
}

pub(super) fn register(app: &mut App) {
    forge_engine::scene_look::install(app, MOOD.with(|s| s.borrow().clone()).unwrap_or_default());
    app.add_systems(PreUpdate, apply);
}

fn apply(world: &mut World) {
    if let Some(mood) = MOOD.with(RefCell::take) {
        world.insert_resource(mood);
    }
    let Request::Apply(settings) = REQUEST.with(Cell::take) else {
        return;
    };
    if let Err(error) = forge_engine::source_wind::SceneWind::publish_with_frame(world, settings) {
        crate::authoring_viewport::report(format!("Vent de la carte indisponible : {error}"));
    }
}
