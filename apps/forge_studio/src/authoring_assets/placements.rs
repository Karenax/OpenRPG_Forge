//! Derived manual objects in the same world and verified memory asset source.
//! No source mutation, automatic asset substitution, or implied collision support.
use crate::authoring_projection_diagnostics::{
    MutationObservation, ObjectObservation, PartObservation, ProjectionState, ScopeObservation,
};
use bevy::{
    ecs as bevy_ecs,
    gltf::GltfAssetLabel,
    prelude::*,
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstance, WorldInstanceSpawner},
};
use forge_engine::authoring_buildings::ProjectionRapierColliderHandle;
use forge_project::{
    authoring::AuthoringState,
    zone_authoring::placements::{DerivedTexturePlacementPin, ManualPlacement},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
};

type AssetKey = (forge_core::AssetId, forge_core::ContentHash);
type DerivedPins = BTreeMap<forge_core::EntityId, DerivedTexturePlacementPin>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CarrierKind {
    Ordinary,
    Graph,
    Decal,
    Fragment,
}

impl CarrierKind {
    const fn uses_source_route(self) -> bool {
        matches!(self, Self::Graph | Self::Decal)
    }

    const fn uses_world_asset_loader(self) -> bool {
        matches!(self, Self::Ordinary | Self::Fragment)
    }
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PlacementSystems {
    Projection,
}
type DiagnosticNodes<'world, 'state> = Query<
    'world,
    'state,
    (
        Option<&'static Mesh3d>,
        Option<&'static MeshMaterial3d<StandardMaterial>>,
        Option<&'static ProjectionRapierColliderHandle>,
    ),
>;
pub(crate) mod gizmo;
mod physics_status;
pub(crate) mod selection;
pub(super) use physics_status::imported as report_imported_collisions;
struct Prepared {
    placements: Vec<ManualPlacement>,
    assets: PreparedAssets,
    physics: BTreeMap<forge_core::EntityId, super::source_graph_physics::SourcePhysicsPayload>,
    particles: BTreeMap<forge_core::EntityId, super::source_graph_particles::SourceParticlePayload>,
    derived: BTreeMap<
        forge_core::EntityId,
        forge_engine::source_graph_placement::SourceDerivedAnchorsPayload,
    >,
}
enum Request {
    Clear,
    Show(Prepared),
}
thread_local! {
    static PREVIEW_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SOURCE_KEY: Cell<Option<(forge_core::ContentHash, u64, Option<forge_core::ContentHash>)>> = const { Cell::new(None) };
    static SOURCE_OUTPUT: Cell<Option<leptos::prelude::RwSignal<u64>>> = const { Cell::new(None) };
    static ACCEPTED_HEAD: RefCell<Option<forge_project::zone_authoring::ZoneAuthoringHead>> = const { RefCell::new(None) };
    static ACCEPTED_HASH: Cell<Option<forge_core::ContentHash>> = const { Cell::new(None) };
    static OBSERVED_SOURCE: Cell<Option<crate::module_resources_acquisition::SourceToken>> = const { Cell::new(None) };
    static ACCEPTED: RefCell<Vec<ManualPlacement>> = const { RefCell::new(Vec::new()) };
    static DESIRED: RefCell<Vec<ManualPlacement>> = const { RefCell::new(Vec::new()) };
    static DESIRED_PINS: RefCell<DerivedPins> = const { RefCell::new(BTreeMap::new()) };
    static EPOCH: Cell<u64> = const { Cell::new(0) };
    static RESIDENT: RefCell<BTreeMap<AssetKey, (usize, CarrierKind)>> = const { RefCell::new(BTreeMap::new()) };
    static READY: Cell<bool> = const { Cell::new(true) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static REQUEST: RefCell<Option<Request>> = const { RefCell::new(None) };
    static STATUS: RefCell<String> = RefCell::new("Aucun placement manuel.".into());
    static OUTPUT: RefCell<Option<leptos::prelude::WriteSignal<String>>> = const { RefCell::new(None) };
    static FOCUS: Cell<Option<forge_core::EntityId>> = const { Cell::new(None) };
}

pub(crate) fn focus(id: forge_core::EntityId) {
    if crate::authoring_viewport::can_preview_asset() {
        crate::authoring_brush_pointer::cancel();
        if let Some(head) = crate::authoring_imported_population::current_head()
            && super::objects::is_batched(&head, id)
            && let Ok(object) = super::objects::lookup(&head, id)
        {
            let t = object.transform;
            crate::authoring_camera::focus_object(
                Vec3::new(t.translation_m.x, t.translation_m.y, t.translation_m.z),
                8.0 * t.scale.x.max(t.scale.y).max(t.scale.z),
            );
            return;
        }
        if crate::authoring_module_resources::owns_source()
            && let Some(head) = accepted_head()
            && let Ok(object) = super::objects::lookup(&head, id)
            && super::imported_buildings::is_fish_props_asset(object.asset_id)
        {
            let t = object.transform;
            crate::authoring_camera::focus_object(
                Vec3::new(t.translation_m.x, t.translation_m.y, t.translation_m.z),
                3.0,
            );
            return;
        }
        if !super::imported_scene::focus(id)
            && !super::fish_stand_scene::focus(id)
            && !super::fish_props_scene::focus(id)
        {
            FOCUS.with(|slot| slot.set(Some(id)));
        }
    }
}

#[leptos::component]
pub(crate) fn ProjectionStatus() -> impl leptos::prelude::IntoView {
    use leptos::prelude::*;
    let (status, output) = signal(STATUS.with(|s| s.borrow().clone()));
    OUTPUT.with(|slot| slot.replace(Some(output)));
    on_cleanup(|| {
        OUTPUT.with(|slot| slot.replace(None));
    });
    leptos::view! {
        <physics_status::CollisionStatus/>
        <output aria-live="polite">{move || status.get()}</output>
    }
}

pub(super) fn report(message: impl Into<String>) {
    use leptos::prelude::Set;
    let message = message.into();
    STATUS.with(|s| s.replace(message.clone()));
    OUTPUT.with(|slot| {
        if let Some(output) = *slot.borrow() {
            output.set(message);
        }
    });
}
fn current(epoch: u64) -> bool {
    EPOCH.with(Cell::get) == epoch
}

fn derived_pins(head: Option<&forge_project::zone_authoring::ZoneAuthoringHead>) -> DerivedPins {
    head.and_then(|head| head.corrections.derived_texture_pins.as_deref())
        .unwrap_or_default()
        .iter()
        .cloned()
        .map(|pin| (pin.placement, pin))
        .collect()
}

pub(crate) fn observe(state: &AuthoringState) {
    super::scene_wind::observe_look(state.zone_head.as_ref());
    super::scene_wind::observe(
        state
            .zone_head
            .as_ref()
            .and_then(|head| head.corrections.wind),
    );
    super::source_graph_physics::observe(
        state
            .zone_head
            .as_ref()
            .and_then(|head| head.corrections.physics.clone()),
    );
    gizmo::cancel();
    PREVIEW_ACTIVE.with(|slot| slot.set(false));
    SOURCE_KEY.with(|slot| slot.set(None));
    ACCEPTED_HEAD.with(|slot| slot.replace(state.zone_head.clone()));
    ACCEPTED_HASH.with(|slot| {
        slot.set(
            state
                .zone_head
                .as_ref()
                .and_then(|head| head.content_hash().ok()),
        );
    });
    let source = if crate::authoring_module_resources::owns_source() {
        crate::authoring_module_resources::current_companion_scope()
            .ok()
            .filter(|token| {
                let scope = token.scope();
                Some(scope.head) == ACCEPTED_HASH.with(Cell::get)
                    && state
                        .zone_head
                        .as_ref()
                        .is_some_and(|head| scope.area == head.base.terrain.area_id)
            })
    } else {
        None
    };
    let previous_source = OBSERVED_SOURCE.with(|slot| slot.replace(source));
    let restart = crate::module_resources_acquisition::SourceToken::projection_needs_restart(
        previous_source,
        source,
        READY.with(Cell::get),
    );
    let placements = state
        .zone_head
        .as_ref()
        .and_then(|head| super::objects::list(head).ok())
        .unwrap_or_default();
    ACCEPTED.with(|slot| slot.replace(placements.clone()));
    selection::reconcile(&placements);
    let pins = derived_pins(state.zone_head.as_ref());
    show_inner(placements, pins, restart);
}

pub(crate) fn restore() {
    PREVIEW_ACTIVE.with(|slot| slot.set(false));
    let pins = ACCEPTED_HEAD.with(|head| derived_pins(head.borrow().as_ref()));
    show(ACCEPTED.with(|s| s.borrow().clone()), pins);
}

pub(super) fn desired_imports() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|p| super::imported_buildings::contains_asset(p.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_boardwalks() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_boardwalk_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_piers() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_pier_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_plaza_props() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_plaza_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_village_props() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| {
                super::imported_buildings::is_village_props_asset(placement.asset_id)
            })
            .cloned()
            .collect()
    })
}

pub(super) fn desired_beach_props() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_beach_props_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_debris() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_debris_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_fish_stands() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_fish_stand_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn desired_fish_props() -> Vec<ManualPlacement> {
    if crate::authoring_module_resources::owns_source() {
        // Managed modules use the common fish host in authoring_module_viewport.
        return Vec::new();
    }
    DESIRED.with(|slot| {
        slot.borrow()
            .iter()
            .filter(|placement| super::imported_buildings::is_fish_props_asset(placement.asset_id))
            .cloned()
            .collect()
    })
}

pub(super) fn retry_library() {
    gizmo::cancel();
    let desired = DESIRED.with(|slot| slot.borrow().clone());
    let pins = ACCEPTED_HEAD.with(|head| derived_pins(head.borrow().as_ref()));
    FAILED.with(|slot| slot.set(true)); // Force repartition after an explicit library replacement.
    show(desired, pins);
}

/// Current requested placement projection, including a non-applied proposal.
pub(crate) fn proposal_ready() -> Result<bool, String> {
    Ok(base_ready()?
        && super::imported_scene::ready()?
        && super::fish_stand_scene::ready()?
        && super::fish_props_scene::ready()?)
}

pub(crate) fn base_ready() -> Result<bool, String> {
    if FAILED.with(Cell::get) {
        return Err(STATUS.with(|s| s.borrow().clone()));
    }
    Ok(READY.with(Cell::get) && REQUEST.with(|s| s.borrow().is_none()))
}

pub(crate) fn requested_revision() -> u64 {
    EPOCH.with(Cell::get)
}
pub(crate) fn requested() -> Vec<ManualPlacement> {
    DESIRED.with(|slot| slot.borrow().clone())
}

pub(crate) fn accepted_head() -> Option<forge_project::zone_authoring::ZoneAuthoringHead> {
    ACCEPTED_HEAD.with(|slot| slot.borrow().clone())
}

pub(crate) fn accepted_hash() -> Option<forge_core::ContentHash> {
    ACCEPTED_HASH.with(Cell::get)
}

pub(crate) fn derived_pin(
    head: &forge_project::zone_authoring::ZoneAuthoringHead,
    id: forge_core::EntityId,
) -> Option<DerivedTexturePlacementPin> {
    head.corrections
        .derived_texture_pins
        .as_deref()
        .unwrap_or_default()
        .iter()
        .find(|pin| pin.placement == id)
        .cloned()
}

pub(super) fn preview_active() -> bool {
    PREVIEW_ACTIVE.with(Cell::get)
        || !DESIRED
            .with(|desired| ACCEPTED.with(|accepted| *desired.borrow() == *accepted.borrow()))
}

pub(crate) fn proposal(
    state: &AuthoringState,
    receipt: &forge_project::zone_authoring::session::ZoneReceipt,
) -> Result<(), String> {
    let head = state.zone_head.as_ref().ok_or("Aucune zone")?;
    if head.content_hash()? != receipt.request.expected_hash
        || head.revision != receipt.request.expected_revision
    {
        return Err("Proposition de placement périmée".into());
    }
    let mut candidate = head.clone();
    candidate.corrections = receipt.applied.clone();
    candidate.version = candidate.corrections.schema_version();
    let objects = super::objects::list(&candidate)?;
    PREVIEW_ACTIVE.with(|slot| slot.set(true));
    let pins = derived_pins(Some(&candidate));
    show(objects, pins);
    Ok(())
}

fn show(placements: Vec<ManualPlacement>, pins: DerivedPins) {
    show_inner(placements, pins, false);
}

fn show_inner(placements: Vec<ManualPlacement>, pins: DerivedPins, force: bool) {
    if !force
        && DESIRED.with(|slot| *slot.borrow() == placements)
        && DESIRED_PINS.with(|slot| *slot.borrow() == pins)
        && !FAILED.with(Cell::get)
    {
        return;
    }
    DESIRED.with(|slot| slot.replace(placements.clone()));
    DESIRED_PINS.with(|slot| slot.replace(pins.clone()));
    let epoch = EPOCH.with(|slot| {
        let next = slot.get().wrapping_add(1);
        slot.set(next);
        next
    });
    READY.with(|slot| slot.set(false));
    FAILED.with(|slot| slot.set(false));
    REQUEST.with(|slot| slot.replace(None));
    if placements.is_empty() {
        REQUEST.with(|slot| slot.replace(Some(Request::Clear)));
        report("Aucun placement manuel.");
        return;
    }
    report("Placements : résolution et vérification du kit local…");
    wasm_bindgen_futures::spawn_local(async move {
        match prepare(placements, pins, epoch).await {
            Ok(prepared) if current(epoch) => {
                let request = if prepared.placements.is_empty() {
                    Request::Clear
                } else {
                    Request::Show(prepared)
                };
                REQUEST.with(|slot| slot.replace(Some(request)));
                report("Placements : chargement 3D en cours…");
            }
            Err(reason) if current(epoch) => {
                FAILED.with(|slot| slot.set(true));
                report(format!("Placements non projetés : {reason}"));
            }
            _ => {}
        }
    });
}

fn ensure_preparation(
    epoch: u64,
    scope: Option<crate::module_resources_acquisition::SourceToken>,
) -> Result<(), String> {
    if !current(epoch) {
        return Err("Chargement des placements remplacé".into());
    }
    if let Some(scope) = scope {
        crate::authoring_module_resources::ensure_companion_scope(scope)?;
    }
    Ok(())
}

async fn prepare(
    placements: Vec<ManualPlacement>,
    pins: DerivedPins,
    epoch: u64,
) -> Result<Prepared, String> {
    let module_head = if crate::authoring_module_resources::owns_source() {
        Some(accepted_head().ok_or("Aucune carte ouverte")?)
    } else {
        None
    };
    let module_scope = module_head
        .as_ref()
        .map(crate::authoring_module_resources::capture_companion_scope)
        .transpose()?;
    let module_fish = if let Some(head) = &module_head {
        let acquired = crate::authoring_module_resources::for_head(head).await?;
        ensure_preparation(epoch, module_scope)?;
        Some(
            acquired
                .iter()
                .flat_map(|data| &data.fish_profiles)
                .flat_map(|profile| &profile.catalog.assets)
                .map(|asset| asset.id)
                .collect::<BTreeSet<_>>(),
        )
    } else {
        None
    };
    let placements: Vec<_> = placements
        .into_iter()
        .filter(|p| {
            !super::imported_buildings::contains_asset(p.asset_id)
                && !super::imported_buildings::is_fish_stand_asset(p.asset_id)
                && !super::imported_buildings::is_boardwalk_asset(p.asset_id)
                && !super::imported_buildings::is_pier_asset(p.asset_id)
                && !super::imported_buildings::is_plaza_asset(p.asset_id)
                && !super::imported_buildings::is_village_props_asset(p.asset_id)
                && !super::imported_buildings::is_beach_props_asset(p.asset_id)
                && !super::imported_buildings::is_debris_asset(p.asset_id)
                && !module_fish.as_ref().map_or_else(
                    || super::imported_buildings::is_fish_props_asset(p.asset_id),
                    |assets| assets.contains(&p.asset_id),
                )
        })
        .collect();
    if pins
        .keys()
        .any(|id| !placements.iter().any(|placement| placement.id == *id))
    {
        return Err(
            "Un placement attesté n’est pas projetable dans ce contexte ; aucune ancre n’est ignorée"
                .into(),
        );
    }
    let (assets, source_keys, mut total) = prepare_geometry(&placements, epoch).await?;
    ensure_preparation(epoch, module_scope)?;
    let budget = placement_budget_bytes();
    let mut physics = BTreeMap::new();
    let mut particles = BTreeMap::new();
    let mut derived = BTreeMap::new();
    let mut physics_cache = BTreeMap::new();
    let mut particle_cache = BTreeMap::new();
    for placement in &placements {
        ensure_preparation(epoch, module_scope)?;
        if let Some(pin) = pins.get(&placement.id) {
            if pin.asset_id != placement.asset_id
                || pin.reference.model_sha256 != placement.asset_hash
            {
                return Err("Ancres attestées différentes du placement sauvegardé".into());
            }
            if !source_keys.contains(&(placement.asset_id, placement.asset_hash)) {
                return Err(
                    "Les ancres attestées exigent un modèle source ; un modèle ordinaire est refusé"
                        .into(),
                );
            }
            let payload = super::vault::saved_derived_for_placement(pin)
                .await
                .map_err(|error| format!("Ancres attestées refusées : {error}"))?;
            ensure_preparation(epoch, module_scope)?;
            derived.insert(placement.id, payload);
        }
        if let Some(pin) = &placement.physics {
            if !source_keys.contains(&(placement.asset_id, placement.asset_hash)) {
                return Err("Le paquet physique sauvegardé exige son host source ; aucun remplacement par collision GLB ordinaire.".into());
            }
            let key = (
                placement.asset_id,
                placement.asset_hash,
                pin.manifest_sha256,
                pin.package_sha256,
            );
            let payload = if let Some(payload) = physics_cache.get(&key) {
                Clone::clone(payload)
            } else {
                let payload = physics_for_placement(module_scope, placement, pin).await?;
                account_companion_bytes(&mut total, payload.wire.len(), budget)?;
                physics_cache.insert(key, payload.clone());
                payload
            };
            physics.insert(placement.id, payload);
        }
        if let Some(pin) = &placement.particles {
            if !source_keys.contains(&(placement.asset_id, placement.asset_hash)) {
                return Err("Le paquet d’effet sauvegardé exige son porteur source".into());
            }
            let key = (
                placement.asset_id,
                placement.asset_hash,
                pin.manifest_sha256,
                pin.package_sha256,
            );
            let payload = if let Some(payload) = particle_cache.get(&key) {
                Clone::clone(payload)
            } else {
                let payload = particles_for_placement(module_scope, placement, pin).await?;
                account_companion_bytes(&mut total, payload.wire.len(), budget)?;
                particle_cache.insert(key, payload.clone());
                payload
            };
            particles.insert(placement.id, payload);
        }
    }
    ensure_preparation(epoch, module_scope)?;
    Ok(Prepared {
        placements,
        assets,
        physics,
        particles,
        derived,
    })
}

async fn physics_for_placement(
    scope: Option<crate::module_resources_acquisition::SourceToken>,
    placement: &ManualPlacement,
    pin: &forge_project::zone_authoring::placements::PhysicsPackageReference,
) -> Result<super::source_graph_physics::SourcePhysicsPayload, String> {
    if pin.schema_version != 1 || pin.carrier_sha256 != placement.asset_hash {
        return Err("Référence physique incompatible avec le modèle sauvegardé".into());
    }
    let saved = forge_project::zone_authoring::session::SourceCompanionPin {
        asset_id: placement.asset_id,
        carrier_sha256: pin.carrier_sha256,
        manifest_sha256: pin.manifest_sha256,
        package_sha256: pin.package_sha256,
    };
    let origin = if let Some(scope) = scope {
        crate::authoring_module_resources::placement_companion(
            scope,
            forge_project::module_package::ModulePlacementCompanionKind::Physics,
            saved,
        )
        .await?
    } else {
        None
    };
    if let Some(wire) = origin {
        Ok(super::source_graph_physics::SourcePhysicsPayload {
            wire: wire.into(),
            carrier_sha256: saved.carrier_sha256,
            manifest_sha256: saved.manifest_sha256,
            package_sha256: saved.package_sha256,
        })
    } else {
        super::vault::saved_physics_for_model(placement.asset_id, placement.asset_hash, pin).await
    }
}

async fn particles_for_placement(
    scope: Option<crate::module_resources_acquisition::SourceToken>,
    placement: &ManualPlacement,
    pin: &forge_project::zone_authoring::placements::ParticlePackageReference,
) -> Result<super::source_graph_particles::SourceParticlePayload, String> {
    if pin.schema_version != 1 || pin.carrier_sha256 != placement.asset_hash {
        return Err("Référence d'effet incompatible avec le modèle sauvegardé".into());
    }
    let saved = forge_project::zone_authoring::session::SourceCompanionPin {
        asset_id: placement.asset_id,
        carrier_sha256: pin.carrier_sha256,
        manifest_sha256: pin.manifest_sha256,
        package_sha256: pin.package_sha256,
    };
    let origin = if let Some(scope) = scope {
        crate::authoring_module_resources::placement_companion(
            scope,
            forge_project::module_package::ModulePlacementCompanionKind::Particles,
            saved,
        )
        .await?
    } else {
        None
    };
    if let Some(wire) = origin {
        Ok(super::source_graph_particles::SourceParticlePayload {
            wire: wire.into(),
            carrier_sha256: saved.carrier_sha256,
            manifest_sha256: saved.manifest_sha256,
            package_sha256: saved.package_sha256,
        })
    } else {
        super::vault::saved_particles_for_model(placement.asset_id, placement.asset_hash, pin).await
    }
}

/// The 256 MiB ceiling is a per-file import limit. Applying it to the sum of
/// expanded source-graph carriers rejects a normal multi-object placement even
/// though the Vault stores those textures once in shared packs. Measure the
/// browser's remaining heap instead, keep half for the renderer and GPU, and
/// cap it to preserve a wasm32 address-space reserve.
fn placement_budget_bytes() -> usize {
    const FALLBACK: usize = 256 * 1024 * 1024;
    const HALF_HEAP_CAP: usize = 2 * 1024 * 1024 * 1024;
    #[cfg(target_arch = "wasm32")]
    {
        let Some(window) = web_sys::window() else {
            return FALLBACK;
        };
        let Some(performance) = window.performance() else {
            return FALLBACK;
        };
        let Ok(memory) = js_sys::Reflect::get(
            performance.as_ref(),
            &wasm_bindgen::JsValue::from_str("memory"),
        ) else {
            return FALLBACK;
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "The browser reports a finite nonnegative estimate, rounded down and saturated to addressable bytes."
        )]
        let read = |key: &str| {
            js_sys::Reflect::get(&memory, &wasm_bindgen::JsValue::from_str(key))
                .ok()
                .and_then(|value| value.as_f64())
                .filter(|value| value.is_finite() && *value >= 0.)
                .map(|value| value as usize)
        };
        let (Some(limit), Some(used)) = (read("jsHeapSizeLimit"), read("usedJSHeapSize")) else {
            return FALLBACK;
        };
        limit
            .saturating_sub(used)
            .saturating_div(2)
            .min(HALF_HEAP_CAP)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        FALLBACK
    }
}

fn account_companion_bytes(total: &mut usize, bytes: usize, budget: usize) -> Result<(), String> {
    *total = total
        .checked_add(bytes)
        .ok_or_else(|| budget_message(*total, budget))?;
    if *total > budget {
        return Err(budget_message(*total, budget));
    }
    Ok(())
}

fn budget_message(total: usize, budget: usize) -> String {
    format!(
        "Budget de placements dépassé : {} Mio mesurés pour {} Mio disponibles. Libérez des objets ou réduisez le lot.",
        total.div_ceil(1024 * 1024),
        budget.div_ceil(1024 * 1024)
    )
}

struct Object {
    source: ManualPlacement,
    id: forge_core::EntityId,
    root: Entity,
    handle: Option<Handle<WorldAsset>>,
    kind: CarrierKind,
    name: String,
    layout: super::preview::SceneLayout,
    frame: Option<(Vec3, f32)>,
    parts: Vec<Entity>,
    derived: Option<Box<forge_project::zone_authoring::placements::DerivedTextureReference>>,
}

#[derive(Component)]
struct PlacementVisualReady;
struct ResidentAsset {
    name: String,
    layout: super::preview::SceneLayout,
    handle: Option<Handle<WorldAsset>>,
    source: Option<std::sync::Arc<[u8]>>,
    kind: CarrierKind,
    path: String,
    bytes: usize,
}

#[derive(Default)]
struct ProjectionMutation {
    retained: Vec<forge_core::EntityId>,
    spawned: Vec<forge_core::EntityId>,
    rebuilt: Vec<forge_core::EntityId>,
    removed: Vec<forge_core::EntityId>,
}

#[derive(Default)]
struct Projection {
    objects: Vec<Object>,
    assets: BTreeMap<AssetKey, ResidentAsset>,
    started: f64,
    ready: bool,
    epoch: u64,
    last_mutation: ProjectionMutation,
}
impl Projection {
    fn clear(&mut self, commands: &mut Commands) {
        let removed = self.objects.iter().map(|object| object.id).collect();
        for object in self.objects.drain(..) {
            super::source_graph_placement::remove(commands, object.root);
        }
        for asset in std::mem::take(&mut self.assets).into_values() {
            super::preview::remove(&asset.path);
        }
        RESIDENT.with(|slot| slot.borrow_mut().clear());
        READY.with(|slot| slot.set(false));
        self.ready = false;
        self.last_mutation = ProjectionMutation {
            removed,
            ..default()
        };
    }
    fn retain_reusable(
        &mut self,
        placements: &[ManualPlacement],
        derived: &BTreeMap<
            forge_core::EntityId,
            forge_engine::source_graph_placement::SourceDerivedAnchorsPayload,
        >,
        commands: &mut Commands,
    ) -> BTreeSet<forge_core::EntityId> {
        let previous = self.objects.iter().map(|object| object.id).collect();
        let mut mutation = ProjectionMutation::default();
        self.objects.retain(|object| {
            let same_pin = match (object.derived.as_deref(), derived.get(&object.id)) {
                (None, None) => true,
                (Some(saved), Some(payload)) => saved == payload.saved.reference.as_ref(),
                _ => false,
            };
            let decision = crate::authoring_placement_reuse::reconciliation_decision(
                &object.source,
                placements,
            );
            let decision = if same_pin {
                decision
            } else {
                match decision {
                    crate::authoring_placement_reuse::ReconciliationDecision::Remove => {
                        crate::authoring_placement_reuse::ReconciliationDecision::Remove
                    }
                    _ => crate::authoring_placement_reuse::ReconciliationDecision::Rebuild,
                }
            };
            match decision {
                crate::authoring_placement_reuse::ReconciliationDecision::Retain => {
                    mutation.retained.push(object.id);
                    true
                }
                crate::authoring_placement_reuse::ReconciliationDecision::Rebuild => {
                    super::source_graph_placement::remove(commands, object.root);
                    mutation.rebuilt.push(object.id);
                    false
                }
                crate::authoring_placement_reuse::ReconciliationDecision::Remove => {
                    super::source_graph_placement::remove(commands, object.root);
                    mutation.removed.push(object.id);
                    false
                }
            }
        });
        let needed = placements
            .iter()
            .map(|p| (p.asset_id, p.asset_hash))
            .collect::<std::collections::BTreeSet<_>>();
        self.assets.retain(|key, asset| {
            let keep = needed.contains(key);
            if !keep {
                super::preview::remove(&asset.path);
            }
            keep
        });
        self.last_mutation = mutation;
        previous
    }
    fn spawn(
        &mut self,
        mut prepared: Prepared,
        commands: &mut Commands,
        server: &AssetServer,
    ) -> Result<(), &'static str> {
        if prepared.placements.iter().any(|p| {
            let key = (p.asset_id, p.asset_hash);
            !self.assets.contains_key(&key) && !prepared.assets.contains_key(&key)
        }) {
            return Err("Cache remplacé pendant la préparation ; réexaminer la proposition");
        }
        self.epoch = EPOCH.with(Cell::get);
        let previous = self.retain_reusable(&prepared.placements, &prepared.derived, commands);
        self.adopt_assets(prepared.assets, server);
        RESIDENT.with(|slot| {
            slot.replace(
                self.assets
                    .iter()
                    .map(|(key, asset)| (*key, (asset.bytes, asset.kind)))
                    .collect(),
            )
        });
        let existing = self
            .objects
            .iter()
            .enumerate()
            .map(|(index, object)| (object.id, index))
            .collect::<BTreeMap<_, _>>();
        for placement in prepared.placements {
            if let Some(&index) = existing.get(&placement.id) {
                let object = &mut self.objects[index];
                if object.source != placement {
                    commands.entity(object.root).insert((
                        forge_engine::domain_transform_to_bevy(placement.transform),
                        gizmo::PlacementRoot(placement.id, placement.transform),
                        forge_engine::ManualPlacementProjection(placement.clone()),
                        Name::new(format!("Placement {} · {}", placement.id, placement.name)),
                    ));
                    if object.source.transform != placement.transform {
                        object.frame = None;
                        if object.kind == CarrierKind::Graph {
                            commands
                                .entity(object.root)
                                .remove::<super::source_graph_placement::DrawStatus>()
                                .remove::<PlacementVisualReady>()
                                .insert(Visibility::Hidden);
                        }
                    }
                    object.source = placement;
                }
                continue;
            }
            let Some(asset) = self.assets.get(&(placement.asset_id, placement.asset_hash)) else {
                continue;
            };
            if !previous.contains(&placement.id) {
                self.last_mutation.spawned.push(placement.id);
            }
            let t = placement.transform;
            let root = commands
                .spawn((
                    gizmo::PlacementRoot(placement.id, t),
                    forge_engine::ManualPlacementProjection(placement.clone()),
                    Visibility::Hidden,
                    forge_engine::domain_transform_to_bevy(t),
                    Name::new(format!("Placement {} · {}", placement.id, placement.name)),
                ))
                .id();
            if let Some(handle) = &asset.handle {
                commands.entity(root).insert(WorldAssetRoot(handle.clone()));
            }
            let derived = prepared.derived.remove(&placement.id);
            let derived_reference = derived
                .as_ref()
                .map(|payload| Box::new((*payload.saved.reference).clone()));
            if let Some(carrier) = &asset.source {
                if asset.kind == CarrierKind::Decal {
                    commands
                        .entity(root)
                        .insert(super::source_decal_placement::Carrier(carrier.clone()));
                } else {
                    super::source_graph_placement::submit(
                        commands,
                        root,
                        carrier.clone(),
                        prepared.physics.remove(&placement.id),
                        prepared.particles.remove(&placement.id),
                        derived,
                    );
                }
            }
            self.objects.push(Object {
                id: placement.id,
                root,
                handle: asset.handle.clone(),
                kind: asset.kind,
                name: asset.name.clone(),
                layout: asset.layout,
                source: placement,
                frame: None,
                parts: Vec::new(),
                derived: derived_reference,
            });
        }
        self.ready = false;
        Ok(())
    }
}

// Verified sources arrive asynchronously; resolve them only outside a proposal.
fn refresh_sources() {
    use leptos::prelude::Update;

    if PREVIEW_ACTIVE.with(Cell::get) {
        return;
    }
    let generation = super::imported_buildings::published_generation();
    let population_owner = crate::authoring_imported_population::ready_head_hash();
    if SOURCE_KEY
        .with(Cell::get)
        .is_some_and(|(hash, previous, ready)| {
            previous == generation && ready == population_owner.filter(|owner| *owner == hash)
        })
    {
        return;
    }
    if !DESIRED.with(|desired| ACCEPTED.with(|accepted| *desired.borrow() == *accepted.borrow())) {
        return;
    }
    let head = ACCEPTED_HEAD.with(|slot| slot.borrow().clone());
    if let Some(head) = head
        && let Ok(objects) = super::objects::list(&head)
    {
        let Ok(hash) = head.content_hash() else {
            return;
        };
        SOURCE_KEY.with(|slot| {
            slot.set(Some((
                hash,
                generation,
                population_owner.filter(|owner| *owner == hash),
            )));
        });
        if ACCEPTED.with(|slot| *slot.borrow() != objects)
            || DESIRED_PINS.with(|slot| *slot.borrow() != derived_pins(Some(&head)))
            || FAILED.with(Cell::get)
        {
            ACCEPTED.with(|slot| slot.replace(objects.clone()));
            selection::reconcile(&objects);
            let pins = derived_pins(Some(&head));
            show(objects, pins);
        }
        // Choices include edited batched instances once their population arrives.
        // Their readiness can change while static placements remain identical.
        let output = SOURCE_OUTPUT.with(Cell::get);
        if let Some(output) = output {
            output.update(|revision| *revision = revision.wrapping_add(1));
        }
    }
}

pub(super) fn bind_sources() -> leptos::prelude::RwSignal<u64> {
    let signal = leptos::prelude::RwSignal::new(0);
    SOURCE_OUTPUT.with(|slot| slot.set(Some(signal)));
    leptos::prelude::on_cleanup(move || {
        SOURCE_OUTPUT.with(|slot| {
            if slot.get() == Some(signal) {
                slot.set(None);
            }
        });
    });
    signal
}

pub(super) fn register(app: &mut App) {
    super::source_graph_placement::register(app);
    super::source_decal_placement::register(app);
    app.add_plugins(forge_engine::ManualPlacementCollisionPlugin);
    super::foliage::install(app);
    app.add_systems(PostUpdate, physics_status::report_status);
    app.add_systems(
        PostUpdate,
        (
            refresh_sources,
            update,
            sync_visibility,
            selection::pick,
            gizmo::update,
        )
            .chain()
            .in_set(PlacementSystems::Projection)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
    );
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "Bevy schedules and borrow-checks each system parameter independently"
)]
fn update(
    mut commands: Commands,
    server: Res<AssetServer>,
    time: Res<Time>,
    instances: Query<&WorldInstance>,
    spawner: Res<WorldInstanceSpawner>,
    nodes: super::preview::PreviewNodes,
    collision_extras: Query<&bevy::gltf::GltfExtras>,
    diagnostic_nodes: DiagnosticNodes,
    source_status: Query<(
        &super::source_graph_placement::Status,
        Option<&super::source_graph_runtime::SourceFrameStatus>,
        Option<&super::source_graph_placement::DrawStatus>,
    )>,
    decal_status: Query<&super::source_decal_placement::Status>,
    mut state: Local<Projection>,
) {
    if let Some(request) = REQUEST.with(|slot| slot.borrow_mut().take()) {
        match request {
            Request::Clear => {
                state.clear(&mut commands);
                READY.with(|slot| slot.set(true));
            }
            Request::Show(prepared) => {
                if let Err(reason) = state.spawn(prepared, &mut commands, &server) {
                    FAILED.with(|slot| slot.set(true));
                    report(format!("Placements non projetés : {reason}"));
                    publish_diagnostic(&state, &diagnostic_nodes);
                    return;
                }
                state.started = time.elapsed_secs_f64();
            }
        }
        // Deferred root transforms must propagate before reframing and qualification.
        publish_diagnostic(&state, &diagnostic_nodes);
        return;
    }
    if let Some(id) = FOCUS.with(Cell::take) {
        if let Some((pivot, distance)) = state
            .objects
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| o.frame)
        {
            crate::authoring_camera::focus_object(pivot, distance);
        } else {
            report("Objet non prêt pour le cadrage ; attendre sa projection puis réessayer.");
        }
    }
    if state.ready || state.objects.is_empty() || !current(state.epoch) {
        publish_diagnostic(&state, &diagnostic_nodes);
        return;
    }
    let result = qualify(
        &mut state,
        &mut commands,
        &server,
        (&instances, &spawner),
        &nodes,
        &collision_extras,
        &source_status,
        &decal_status,
    );
    match result {
        Ok(true) => {
            for object in &state.objects {
                commands.entity(object.root).insert(PlacementVisualReady);
            }
            state.ready = true;
            READY.with(|slot| slot.set(current(state.epoch)));
            physics_status::preparing(format!(
                "{} placements projetés · préparation des collisions demandée ; Jouer attend leur synchronisation.",
                state.objects.len()
            ));
            if STATUS.with(|slot| slot.borrow().as_str() == "Placements : chargement 3D en cours…")
            {
                report("Modèles de la zone chargés.");
            }
        }
        Ok(false)
            if time.elapsed_secs_f64() - state.started <= 30.0
                || (time.elapsed_secs_f64() - state.started <= 180.0
                    && state
                        .objects
                        .iter()
                        .any(|object| object.handle.is_none() && object.frame.is_none())
                    && state
                        .objects
                        .iter()
                        .all(|object| object.handle.is_none() || object.frame.is_some())) => {}
        result => {
            let deadline = if state.objects.iter().any(|object| object.handle.is_none())
                && state
                    .objects
                    .iter()
                    .all(|object| object.handle.is_none() || object.frame.is_some())
            {
                "Délai de chargement des modèles source dépassé (180 s)"
            } else {
                "Délai de chargement dépassé (30 s)"
            };
            state.clear(&mut commands);
            FAILED.with(|slot| slot.set(true));
            report(format!(
                "Placements non projetés : {}",
                result.err().as_deref().unwrap_or(deadline)
            ));
        }
    }
    publish_diagnostic(&state, &diagnostic_nodes);
}

fn sync_visibility(
    mut roots: Query<
        (
            &gizmo::PlacementRoot,
            &mut Visibility,
            Option<&super::source_graph_runtime::SourceFrameStatus>,
        ),
        With<PlacementVisualReady>,
    >,
) {
    for (placement, mut visibility, source) in &mut roots {
        let refused = matches!(
            source,
            Some(super::source_graph_runtime::SourceFrameStatus::Refused(_))
        );
        let desired =
            if !refused && crate::authoring_vegetation::promotion_placement_visible(placement.0) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        if *visibility != desired {
            *visibility = desired;
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "The Bevy system provides separate views of ordinary, source graph and decal entities."
)]
fn qualify(
    state: &mut Projection,
    commands: &mut Commands,
    server: &AssetServer,
    instance_lookup: (&Query<&WorldInstance>, &WorldInstanceSpawner),
    nodes: &super::preview::PreviewNodes,
    collision_extras: &Query<&bevy::gltf::GltfExtras>,
    source_status: &Query<(
        &super::source_graph_placement::Status,
        Option<&super::source_graph_runtime::SourceFrameStatus>,
        Option<&super::source_graph_placement::DrawStatus>,
    )>,
    decal_status: &Query<&super::source_decal_placement::Status>,
) -> Result<bool, String> {
    use super::source_graph_placement::DrawStatus;
    let (instances, spawner) = instance_lookup;
    for object in &mut state.objects {
        if object.kind == CarrierKind::Decal {
            use super::source_decal_placement::Status;
            match decal_status.get(object.root) {
                Ok(Status::Refused(reason)) => {
                    return Err(format!("Toile non projetée : {reason}"));
                }
                Ok(Status::Ready { center, radius }) => {
                    let pose = forge_engine::placement_transform(&object.source);
                    object.frame = Some((
                        pose.transform_point(*center),
                        (*radius * pose.scale.abs().max_element() * 3.4).max(0.2),
                    ));
                }
                Err(_) => {}
            }
            continue;
        }
        if object.handle.is_none() {
            if let Ok((status, frame, draw)) = source_status.get(object.root) {
                qualify_source(status, frame)?;
                match draw {
                    Some(DrawStatus::Refused(reason)) => {
                        return Err(format!("Rendu du placement source refusé : {reason}"));
                    }
                    Some(DrawStatus::Drawn {
                        parts,
                        pivot,
                        distance,
                    }) if object.frame.is_none() => {
                        object.frame = Some((*pivot, *distance));
                        object.parts.clone_from(parts);
                        for &entity in parts {
                            commands
                                .entity(entity)
                                .insert(selection::PlacementPart(object.id));
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        if object.frame.is_some() {
            continue;
        }
        if server
            .load_state(
                object
                    .handle
                    .as_ref()
                    .expect("ordinary handle checked")
                    .id(),
            )
            .is_failed()
        {
            return Err("Chargement GLB échoué".into());
        }
        let Ok(instance) = instances.get(object.root) else {
            continue;
        };
        if !spawner.instance_is_ready(**instance) {
            continue;
        }
        let frame = super::preview::configure_layout(
            object.root,
            &object.name,
            object.layout,
            spawner.iter_instance_entities(**instance),
            nodes,
            commands,
        )?;
        if frame.is_some() {
            let parts = spawner.iter_instance_entities(**instance).collect();
            register_placement_parts(object, parts, commands, nodes, collision_extras)?;
        }
        // A failed source collision declaration must be retried/refused, never
        // skipped next frame because visual framing alone was already cached.
        object.frame = frame.map(|frame| (frame.pivot, frame.distance));
    }
    Ok(state.objects.iter().all(|o| o.frame.is_some()))
}

fn register_placement_parts(
    object: &mut Object,
    parts: Vec<Entity>,
    commands: &mut Commands,
    nodes: &super::preview::PreviewNodes,
    collision_extras: &Query<&bevy::gltf::GltfExtras>,
) -> Result<(), String> {
    let mut primitives = Vec::new();
    for &entity in &parts {
        if nodes
            .get(entity)
            .is_ok_and(|(_, _, mesh, _, _)| mesh.is_some())
            && super::preview::is_collision(entity, object.root, &object.name, object.layout, nodes)
        {
            let geometry = super::preview::collision_geometry(
                entity,
                object.root,
                &object.name,
                object.layout,
                nodes,
                collision_extras,
            )?
            .ok_or("Collision refusée : rôle source non résolu.")?;
            primitives.push(entity);
            commands
                .entity(entity)
                .insert((forge_engine::ManualPlacementCollision(object.id), geometry));
        }
        if nodes
            .get(entity)
            .is_ok_and(|(_, _, mesh, _, _)| mesh.is_some())
            && super::preview::is_renderable(
                entity,
                object.root,
                &object.name,
                object.layout,
                nodes,
            )
        {
            commands
                .entity(entity)
                .insert(selection::PlacementPart(object.id));
        }
    }
    commands
        .entity(object.root)
        .insert(forge_engine::ManualPlacementCollisionExpected {
            placement: object.id,
            primitives,
        });
    object.parts = parts;
    Ok(())
}

fn object_id(id: forge_core::EntityId) -> String {
    id.to_string()
}

fn ecs_entity_id(entity: Entity) -> String {
    format!("0x{:016x}", entity.to_bits())
}

/// This only serializes facts already observed from the local derived world.
/// It neither influences the projection request nor enters the playtest barrier.
fn publish_diagnostic(state: &Projection, nodes: &DiagnosticNodes) {
    let expected_epoch = EPOCH.with(Cell::get);
    let requested_object_ids = DESIRED.with(|placements| {
        placements
            .borrow()
            .iter()
            .map(|placement| object_id(placement.id))
            .collect::<Vec<_>>()
    });
    let projection_state = if FAILED.with(Cell::get) {
        ProjectionState::Failed
    } else if state.objects.is_empty() && requested_object_ids.is_empty() {
        ProjectionState::NotRequested
    } else if state.epoch != expected_epoch {
        ProjectionState::Stale
    } else if state.ready && READY.with(Cell::get) {
        ProjectionState::Ready
    } else {
        ProjectionState::Pending
    };
    let objects = state
        .objects
        .iter()
        .map(|object| ObjectObservation {
            object_id: object_id(object.id),
            root_ecs_entity_id: Some(ecs_entity_id(object.root)),
            world_asset_handle: object
                .handle
                .as_ref()
                .map(|handle| format!("{:?}", handle.id())),
            parts: object
                .parts
                .iter()
                .map(|&entity| {
                    let (mesh_handle, material_handle, rapier_collider_handle) = nodes
                        .get(entity)
                        .map_or((None, None, None), |(mesh, material, rapier)| {
                            (
                                mesh.map(|handle| format!("{:?}", handle.0.id())),
                                material.map(|handle| format!("{:?}", handle.0.id())),
                                rapier.map(|handle| format!("{:?}", handle.0)),
                            )
                        });
                    PartObservation {
                        part_id: None,
                        role: None,
                        ecs_entity_id: ecs_entity_id(entity),
                        root_ecs_entity_id: Some(ecs_entity_id(object.root)),
                        mesh_handle,
                        material_handle,
                        rapier_collider_handle,
                    }
                })
                .collect(),
        })
        .collect();
    crate::authoring_projection_diagnostics::publish_placements(ScopeObservation {
        expected_source_hash: None,
        observed_source_hash: None,
        expected_epoch: Some(expected_epoch),
        observed_epoch: Some(state.epoch),
        state: projection_state,
        requested_object_ids,
        objects,
        mutation: MutationObservation {
            retained: state
                .last_mutation
                .retained
                .iter()
                .copied()
                .map(object_id)
                .collect(),
            spawned: state
                .last_mutation
                .spawned
                .iter()
                .copied()
                .map(object_id)
                .collect(),
            rebuilt: state
                .last_mutation
                .rebuilt
                .iter()
                .copied()
                .map(object_id)
                .collect(),
            removed: state
                .last_mutation
                .removed
                .iter()
                .copied()
                .map(object_id)
                .collect(),
            ..Default::default()
        },
    });
}

type PreparedAssets =
    BTreeMap<AssetKey, (String, Vec<u8>, super::preview::SceneLayout, CarrierKind)>;

fn layout_for_carrier(
    kind: CarrierKind,
    layout: super::preview::SceneLayout,
) -> super::preview::SceneLayout {
    if kind == CarrierKind::Fragment {
        super::preview::SceneLayout::SourceFragment
    } else {
        layout
    }
}

fn classify_carrier(bytes: &[u8]) -> Result<CarrierKind, String> {
    let budget = forge_engine::source_graph_route::carrier_budget();
    let decal = forge_assets::source_decal_glb::source_decal_declared_in_glb(bytes, budget)?;
    let fragment =
        forge_assets::source_fragment_glb::source_fragment_declared_in_glb(bytes, budget)?;
    let graph_declared =
        forge_assets::source_graph_glb::source_graph_declared_in_glb(bytes, budget)?;
    if decal && fragment {
        return Err(
            "GLB refusé : il déclare simultanément un carrier source decal et source fragment."
                .into(),
        );
    }
    if graph_declared && (decal || fragment) {
        return Err("GLB refusé : plusieurs carriers source se disputent le rendu.".into());
    }
    if decal {
        return Ok(CarrierKind::Decal);
    }
    if fragment {
        if !forge_assets::source_fragment_glb::source_fragment_has_only_lod0_in_glb(bytes, budget)?
        {
            return Err(
                "GLB source fragment refusé : les LOD non zéro ne peuvent pas être superposés."
                    .into(),
            );
        }
        return Ok(CarrierKind::Fragment);
    }
    Ok(
        if forge_engine::source_graph_route::read(bytes)?.is_some() {
            CarrierKind::Graph
        } else {
            CarrierKind::Ordinary
        },
    )
}

async fn prepare_geometry(
    placements: &[ManualPlacement],
    epoch: u64,
) -> Result<(PreparedAssets, BTreeSet<AssetKey>, usize), String> {
    let resident = RESIDENT.with(|slot| slot.borrow().clone());
    let budget = placement_budget_bytes();
    let mut catalog = None;
    let mut assets = BTreeMap::new();
    let mut total = 0;
    let mut seen = std::collections::BTreeSet::new();
    let mut source_keys = BTreeSet::new();
    for placement in placements {
        if !current(epoch) {
            return Err("Chargement remplacé".into());
        }
        let key = (placement.asset_id, placement.asset_hash);
        if !seen.insert(key) {
            continue;
        }
        if let Some((size, kind)) = resident.get(&key) {
            total += size;
            if *kind == CarrierKind::Graph {
                source_keys.insert(key);
            }
        } else {
            if catalog.is_none() {
                catalog = Some(super::load_browser().await);
            }
            let browser = catalog.as_ref().ok_or("Catalogue indisponible")?;
            let (name, bytes, layout) = match browser {
                Ok(browser) => match browser.resolve(key.0, key.1) {
                    Ok(asset) => (
                        asset.id.clone(),
                        super::verify::check(asset).await?,
                        super::preview::SceneLayout::CatalogLod0,
                    ),
                    Err(forge_assets::asset_browser::AssetResolutionError::Missing(_)) => {
                        super::vault::installed_reference(key.0, key.1).await?
                    }
                    Err(error) => return Err(error.to_string()),
                },
                Err(kit_error) => super::vault::installed_reference(key.0, key.1)
                    .await
                    .map_err(|e| format!("Catalogue : {kit_error}; Modèle installé : {e}"))?,
            };
            let bytes = super::foliage::web(bytes)?;
            let kind = classify_carrier(&bytes)?;
            let layout = layout_for_carrier(kind, layout);
            if kind.uses_source_route()
                && matches!(
                    layout,
                    super::preview::SceneLayout::ModuleStaticTriangles { .. }
                )
            {
                return Err("Le rôle statique du module ne remplace pas les rôles physiques d'un host source.".into());
            }
            if kind == CarrierKind::Graph {
                source_keys.insert(key);
            }
            total += bytes.len();
            assets.insert(key, (name, bytes, layout, kind));
        }
        if total > budget {
            return Err(budget_message(total, budget));
        }
    }
    Ok((assets, source_keys, total))
}

impl Projection {
    fn adopt_assets(&mut self, assets: PreparedAssets, server: &AssetServer) {
        for (key, (name, bytes, layout, kind)) in assets {
            if self.assets.contains_key(&key) {
                continue;
            }
            let size = bytes.len();
            let path = format!(
                "placements-{}-{}-{}.glb",
                EPOCH.with(Cell::get),
                key.0,
                key.1
            );
            let (handle, source) = if kind.uses_world_asset_loader() {
                super::preview::insert(&path, bytes);
                let handle: Handle<WorldAsset> = server.load(
                    GltfAssetLabel::Scene(0).from_asset(format!("authoring-preview://{path}")),
                );
                (Some(handle), None)
            } else {
                debug_assert!(kind.uses_source_route());
                (None, Some(std::sync::Arc::<[u8]>::from(bytes)))
            };
            self.assets.insert(
                key,
                ResidentAsset {
                    name,
                    layout,
                    handle,
                    source,
                    kind,
                    path,
                    bytes: size,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glb(document: &serde_json::Value) -> Vec<u8> {
        let mut json = serde_json::to_vec(document).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let total = 12 + 8 + json.len();
        let mut raw = Vec::with_capacity(total);
        raw.extend_from_slice(b"glTF");
        raw.extend_from_slice(&2_u32.to_le_bytes());
        raw.extend_from_slice(&u32::try_from(total).unwrap().to_le_bytes());
        raw.extend_from_slice(&u32::try_from(json.len()).unwrap().to_le_bytes());
        raw.extend_from_slice(b"JSON");
        raw.extend_from_slice(&json);
        raw
    }

    #[test]
    fn source_fragment_stays_on_world_asset_route_and_gets_own_layout() {
        assert!(!CarrierKind::Fragment.uses_source_route());
        assert!(CarrierKind::Fragment.uses_world_asset_loader());
        assert!(CarrierKind::Graph.uses_source_route());
        assert!(!CarrierKind::Graph.uses_world_asset_loader());
        assert_eq!(
            layout_for_carrier(
                CarrierKind::Fragment,
                super::super::preview::SceneLayout::CatalogLod0,
            ),
            super::super::preview::SceneLayout::SourceFragment
        );
        assert_eq!(
            layout_for_carrier(
                CarrierKind::Ordinary,
                super::super::preview::SceneLayout::CatalogLod0,
            ),
            super::super::preview::SceneLayout::CatalogLod0
        );
    }

    #[test]
    fn mixed_decal_and_fragment_carriers_are_refused_before_route_selection() {
        let mixed = glb(&serde_json::json!({
            "asset": {"version": "2.0"},
            "extensionsUsed": [
                "OPENRPG_source_decal",
                "OPENRPG_source_fragment"
            ],
            "extensionsRequired": [
                "OPENRPG_source_decal",
                "OPENRPG_source_fragment"
            ],
            "materials": [{
                "extensions": {
                    "OPENRPG_source_decal": {},
                    "OPENRPG_source_fragment": {}
                }
            }]
        }));
        let error = classify_carrier(&mixed).unwrap_err();
        assert!(error.contains("simultanément"));
    }

    #[test]
    fn source_fragment_with_nonzero_lod_is_refused_before_world_loader() {
        let fragment = glb(&serde_json::json!({
            "asset": {"version": "2.0"},
            "extensionsUsed": ["OPENRPG_source_fragment"],
            "extensionsRequired": ["OPENRPG_source_fragment"],
            "materials": [{"extensions": {"OPENRPG_source_fragment": {}}}],
            "nodes": [{"name": "sm_Anvil_01a_LOD0"}, {"name": "sm_Anvil_01a_LOD1"}],
            "meshes": [{"name": "sm_Anvil_01a_LOD0"}]
        }));
        let error = classify_carrier(&fragment).unwrap_err();
        assert!(error.contains("LOD non zéro"));
    }
}

fn qualify_source(
    status: &super::source_graph_placement::Status,
    frame: Option<&super::source_graph_runtime::SourceFrameStatus>,
) -> Result<(), String> {
    if let super::source_graph_placement::Status::Refused(reason) = status {
        return Err(format!("Montage du placement source refusé : {reason}"));
    }
    if let Some(super::source_graph_runtime::SourceFrameStatus::Refused(reason)) = frame {
        return Err(format!(
            "Mise à jour du placement source refusée : {reason}"
        ));
    }
    Ok(())
}
