//! Ephemeral viewport overlays. These controls never submit document commands.
use bevy::prelude::{App, Camera, Entity, First, GlobalTransform, Query, Res, ResMut, Vec3};
use forge_engine::{
    navigation::{EditorNavigationInspectionPlugin, NavigationRuntime, NavigationStatus},
    scene_geometry_diagnostics::{
        DiagnosticCameraFilter, SceneGeometryDiagnostics, SceneGeometryDiagnosticsPlugin,
        SceneGeometryObservation, diagnostic_camera,
    },
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
use std::cell::Cell;

type Summary = (Option<NavigationStatus>, usize, usize, usize, bool);
thread_local! {
    static SETTINGS: Cell<SceneGeometryDiagnostics> = Cell::new(SceneGeometryDiagnostics::default());
    static PROFILE: Cell<forge_engine::navigation::AgentProfile> = Cell::new(forge_engine::navigation::AgentProfile::default());
    static SUMMARY: Cell<Option<RwSignal<Summary>>> = const { Cell::new(None) };
    static LAST: Cell<Option<Summary>> = const { Cell::new(None) };
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins((
        SceneGeometryDiagnosticsPlugin,
        EditorNavigationInspectionPlugin,
    ))
    .add_systems(First, synchronize);
}

fn synchronize(
    mut settings: ResMut<SceneGeometryDiagnostics>,
    observation: Res<SceneGeometryObservation>,
    mut navigation: ResMut<NavigationRuntime>,
    camera: Query<
        (
            Entity,
            &GlobalTransform,
            &Camera,
            Option<&bevy::camera::RenderTarget>,
        ),
        DiagnosticCameraFilter,
    >,
) {
    *settings = SETTINGS.with(Cell::get);
    let profile = PROFILE.with(Cell::get);
    if navigation.set_inspection_profile(profile).is_err() {
        navigation.inspect_at(None);
        return;
    }
    let point = settings
        .navigation
        .then(|| {
            diagnostic_camera(&camera)
                .map(|camera| camera.transform_point(Vec3::new(0.0, 0.0, -40.0)))
        })
        .flatten();
    navigation.inspect_at(point);
    let summary = (
        observation.navigation_status,
        observation.visible_meshes,
        observation.solid_colliders,
        observation.navigation_triangles,
        observation.truncated,
    );
    if LAST.with(Cell::get) != Some(summary) {
        LAST.with(|last| last.set(Some(summary)));
        SUMMARY.with(|signal| {
            if let Some(signal) = signal.get() {
                signal.set(summary);
            }
        });
    }
}

#[component]
pub(super) fn Controls(state: RwSignal<Option<AuthoringState>>) -> impl IntoView {
    let settings = RwSignal::new(SceneGeometryDiagnostics::default());
    let summary = RwSignal::new((None, 0, 0, 0, false));
    let selection = super::authoring_assets::placements::selection::bind();
    SUMMARY.with(|slot| slot.set(Some(summary)));
    LAST.with(|slot| slot.set(None));
    Effect::new(move |_| {
        let mut current = settings.get();
        current.selected = selection.get();
        SETTINGS.with(|slot| slot.set(current));
    });
    Effect::new(move |_| {
        let profile = state
            .get()
            .and_then(|state| state.zone_head)
            .and_then(|head| head.corrections.gameplay)
            .map_or_else(
                forge_engine::navigation::AgentProfile::default,
                |document| forge_engine::gameplay::npc_navigation_profile(&document),
            );
        PROFILE.with(|slot| slot.set(profile));
    });
    on_cleanup(move || {
        SETTINGS.with(|slot| slot.set(SceneGeometryDiagnostics::default()));
        PROFILE.with(|slot| slot.set(forge_engine::navigation::AgentProfile::default()));
        SUMMARY.with(|slot| slot.set(None));
        LAST.with(|slot| slot.set(None));
    });
    view! {
        <fieldset class="authoring-physics-fields">
            <legend>"Superpositions de géométrie"</legend>
            <label><input type="checkbox" prop:checked=move || settings.get().visible_mesh
                on:change=move |ev| settings.update(|s| s.visible_mesh = event_target_checked(&ev))/>
                "Maillage visible · bleu"</label>
            <label><input type="checkbox" prop:checked=move || settings.get().colliders
                on:change=move |ev| settings.update(|s| s.colliders = event_target_checked(&ev))/>
                "Volumes solides · orange"</label>
            <label><input type="checkbox" prop:checked=move || settings.get().navigation
                on:change=move |ev| settings.update(|s| s.navigation = event_target_checked(&ev))/>
                "Sol navigable publié · vert"</label>
            <output aria-live="polite">{move || {
                let (navigation, visible, solid, nav, truncated) = summary.get();
                let settings = settings.get();
                let mut labels = Vec::new();
                if settings.visible_mesh { labels.push(format!("{visible} maillage(s)")); }
                if settings.colliders { labels.push(format!("{solid} collision(s)")); }
                if settings.navigation {
                    labels.push(match navigation {
                        Some(NavigationStatus::Ready) => format!("{nav} triangle(s) navigable(s)"),
                        Some(NavigationStatus::EmptySource) => "Aucune surface navigable dans cette zone".into(),
                        Some(NavigationStatus::InvalidGeometry | NavigationStatus::BudgetExceeded | NavigationStatus::Disabled) => "Navigation indisponible pour cette zone".into(),
                        Some(_) => "Calcul de navigation en cours".into(),
                        None => "Navigation indisponible dans cette vue".into(),
                    });
                }
                if truncated { labels.push("Affichage limité".into()); }
                labels.join(" · ")
            }}</output>
        </fieldset>
    }
}
