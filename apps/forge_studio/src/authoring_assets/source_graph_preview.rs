//! Disposable source-material previews in the same authoring world/renderer.
//! Source mounting never falls back to ordinary PBR.
use super::source_graph_draw_probe as probe;
use super::source_graph_runtime::{self, RuntimePolicy, SourceClock};
use crate::asset_library_protocol::{
    VaultAttestationReport, VaultAttestationReportState, VaultAttestedAnchorReport,
    VaultTrustedAnchorWire,
};
use bevy::{camera::Exposure, diagnostic::FrameCount, ecs as bevy_ecs, prelude::*};
use forge_engine::source_graph::SourceGraphDerivedRecordAnchor;
use forge_engine::{source_graph_context, source_graph_mount, source_graph_route};
use std::{cell::RefCell, collections::BTreeMap};

/// The asset preview keeps the authored environment but applies an optional
/// inspection exposure offset. The former 30 klx editor key needed +0.75 EV100
/// to tame the windows; the calibrated 3.2 klx rig no longer clips, so the
/// offset is neutral and the offset mechanism remains available and reversible.
const PREVIEW_EXPOSURE_OFFSET_EV: f32 = 0.0;
const PREVIEW_FRAMING_TOLERANCE_M: f32 = 0.05;
const PREVIEW_FRAMING_TIMEOUT_FRAMES: u32 = 300;

enum Request {
    Show(
        String,
        Vec<u8>,
        Option<super::source_graph_physics::SourcePhysicsPayload>,
        Option<Box<super::source_graph_particles::SourceParticlePayload>>,
        Option<VaultAttestationReport>,
    ),
    Clear,
}
thread_local! {static REQUEST:RefCell<Option<Request>>=const{RefCell::new(None)};}
#[derive(Resource, Default)]
struct State {
    active: Option<Active>,
}
struct Active {
    root: Entity,
    parts: Option<Vec<Entity>>,
    started: u32,
    probe: Option<probe::Probe>,
    visible: bool,
    camera: Option<Entity>,
    framed_eye: Option<Vec3>,
    framed: bool,
    exposure: Option<PreviewExposure>,
    attested: bool,
}

/// Reversible inspection exposure owned by one active preview.
struct PreviewExposure {
    camera: Entity,
    original: Exposure,
}

impl PreviewExposure {
    fn apply(world: &mut World, camera: Entity) -> Option<Self> {
        let original = *world.get::<Exposure>(camera)?;
        let mut adjusted = original;
        adjusted.ev100 = (adjusted.ev100 + PREVIEW_EXPOSURE_OFFSET_EV).clamp(-16.0, 32.0);
        *world.get_mut::<Exposure>(camera)? = adjusted;
        Some(Self { camera, original })
    }

    fn restore(self, world: &mut World) {
        if let Some(mut exposure) = world.get_mut::<Exposure>(self.camera) {
            *exposure = self.original;
        }
    }
}

fn editor_camera(world: &mut World) -> Option<Entity> {
    let mut cameras = world.query_filtered::<(&Camera, Entity), (
        With<Camera3d>,
        Without<forge_engine::scene_camera::OffscreenSceneCamera>,
        Without<forge_engine::ForgePlayerCamera>,
    )>();
    cameras
        .iter(world)
        .find(|(camera, _)| camera.is_active)
        .map(|(_, entity)| entity)
}
pub(super) fn current_root(world: &World) -> Option<Entity> {
    world
        .get_resource::<State>()?
        .active
        .as_ref()
        .map(|a| a.root)
}

pub(super) fn submit(
    id: String,
    bytes: Vec<u8>,
    physics: Option<super::source_graph_physics::SourcePhysicsPayload>,
    particles: Option<super::source_graph_particles::SourceParticlePayload>,
    attestations: Option<VaultAttestationReport>,
) {
    REQUEST.with(|r| {
        r.replace(Some(Request::Show(
            id,
            bytes,
            physics,
            particles.map(Box::new),
            attestations,
        )))
    });
}
pub(super) fn cancel() {
    REQUEST.with(|r| r.replace(Some(Request::Clear)));
}
pub(super) fn register(app: &mut App) {
    app.init_resource::<State>();
    app.add_systems(
        PostUpdate,
        update
            .after(super::preview::PreviewSystems::Requests)
            .after(source_graph_runtime::update)
            .after(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
    );
}

/// The carrier declares its source-to-author coordinate conversion. The
/// presentation translation never becomes authored world coordinates.
fn policy(basis: source_graph_context::ObjectBasis, offset: Vec3) -> Result<RuntimePolicy, String> {
    let mapping = source_graph_context::world_mapping(basis.source_from_target, offset)?;
    Ok(RuntimePolicy {
        source_world_from_target_world: mapping,
        source_absolute_world_from_target_world: mapping,
        global_mip_bias: 0.,
        source_float_min: f32::MIN_POSITIVE,
    })
}

fn mount(
    world: &mut World,
    id: &str,
    bytes: &[u8],
    physics: Option<&super::source_graph_physics::SourcePhysicsPayload>,
    particles: Option<&super::source_graph_particles::SourceParticlePayload>,
    attestations: Option<&VaultAttestationReport>,
) -> Result<Active, String> {
    let offset = Vec3::new(0., 1024., 0.);
    let transform = Transform::from_translation(offset);
    // Admit the declaration before creating any disposable entity. Source
    // carriers can use different reflection axes; no Unity-wide default applies.
    let glb =
        source_graph_route::read(bytes)?.ok_or("Scène sans déclaration de matériau source")?;
    let basis = source_graph_context::ObjectBasis::from_document(glb.document())?
        .ok_or("Conversion de coordonnées source absente de l’aperçu")?;
    let policy = policy(basis, offset)?;
    let anchors = admitted_record_anchors(id, bytes, attestations)?;
    let mask_sampler = if anchors.is_some() {
        source_graph_mount::attested_mask_sampler(&glb)?
    } else {
        None
    };
    let clock = world
        .get_resource::<SourceClock>()
        .copied()
        .ok_or("Horloge de l’aperçu indisponible")?;
    let frame = policy.frame(clock)?;
    let contacts = if physics.is_some() {
        Some(
            world
                .get_resource::<super::source_graph_physics::SceneContactSettings>()
                .ok_or("Paramètres physiques explicites de la scène absents")?
                .resolved()?,
        )
    } else {
        None
    };
    let root = world
        .spawn((
            Visibility::Hidden,
            transform,
            GlobalTransform::from(transform),
            Name::new(format!("Aperçu temporaire source · {id}")),
        ))
        .id();
    let request = source_graph_mount::SourceSceneMount {
        root,
        carrier: bytes,
        selected_scene: None,
        target_world_from_root: transform.to_matrix(),
        frame: &frame,
        ordinary: BTreeMap::new(),
        physics,
        particles,
        contacts: contacts.as_ref(),
        shadow_layer: 31,
    };
    let mounted = match anchors {
        Some(ref anchors) => {
            source_graph_mount::mount_with_derived_anchors(world, request, anchors, mask_sampler)
        }
        None => source_graph_mount::mount(world, request),
    };
    let result = mounted
        .and_then(|host| host.ok_or_else(|| "Déclaration source absente au montage".to_owned()))
        .and_then(|host| {
            // A camera-driven LOD may hide every level at the current overview
            // distance. Probe the declared highest-detail level instead, so the
            // first reveal is independent of the camera position. The visible
            // scene still follows the LOD driver after it is revealed.
            let probe_parts = host.probe_primitives(world);
            let parts = (!probe_parts.is_empty()).then_some(probe_parts);
            source_graph_runtime::retain(world, host, policy).map_err(|failure| {
                failure.host.rollback_unpublished(world);
                failure.reason
            })?;
            Ok(parts)
        });
    let parts = result.inspect_err(|_| {
        world.despawn(root);
    })?;
    Ok(Active {
        root,
        parts,
        started: world.resource::<FrameCount>().0,
        probe: None,
        visible: false,
        camera: None,
        framed_eye: None,
        framed: false,
        exposure: None,
        attested: anchors.is_some(),
    })
}

/// Bind native-admitted anchors to the exact previewed card and carrier.
///
/// A report from another card, another model hash or another contract revision
/// is refused instead of falling back to the legacy route. An absent report
/// keeps the existing route unchanged.
fn admitted_record_anchors(
    id: &str,
    bytes: &[u8],
    attestations: Option<&VaultAttestationReport>,
) -> Result<Option<Vec<SourceGraphDerivedRecordAnchor>>, String> {
    let Some(report) = attestations else {
        return Ok(None);
    };
    match report.state {
        VaultAttestationReportState::Absent => Ok(None),
        VaultAttestationReportState::AttestedByRegistryPin => {
            if report.schema_version
                != crate::asset_library_protocol::VAULT_ATTESTATION_REPORT_SCHEMA_VERSION
            {
                return Err("Version de projection d’attestations inattendue".into());
            }
            if report.asset_id != id {
                return Err("Ancres attestées liées à une autre fiche".into());
            }
            if report.model_sha256 != Some(forge_core::bytes_sha256(bytes)) {
                return Err("Ancres attestées liées à un autre modèle".into());
            }
            if report.contract_revision != crate::asset_attestation_contract::CONTRACT_REVISION {
                return Err(
                    "Contrat d’attestation différent de celui attendu par le Studio".into(),
                );
            }
            if report.entries.is_empty() {
                return Err("Attestation admise sans ancre".into());
            }
            report
                .entries
                .iter()
                .map(record_anchor)
                .collect::<Result<Vec<_>, _>>()
                .map(Some)
        }
    }
}

fn record_anchor(
    entry: &VaultAttestedAnchorReport,
) -> Result<SourceGraphDerivedRecordAnchor, String> {
    use forge_assets::source_graph_bundle::derived_texture_bindings::DerivedTextureFamily;
    match (entry.family, &entry.anchor) {
        (DerivedTextureFamily::NormalPair, VaultTrustedAnchorWire::NormalPair(anchor)) => {
            Ok(SourceGraphDerivedRecordAnchor::NormalPair {
                record_index: entry.record_index,
                anchor: anchor.clone(),
            })
        }
        (DerivedTextureFamily::Mask, VaultTrustedAnchorWire::Mask(anchor)) => {
            Ok(SourceGraphDerivedRecordAnchor::Mask {
                record_index: entry.record_index,
                anchor: anchor.clone(),
            })
        }
        _ => Err("Famille et ancre attestées incohérentes".into()),
    }
}

impl Active {
    fn retire(self, world: &mut World) {
        world.entity_mut(self.root).insert(Visibility::Hidden);
        if let Some(probe) = self.probe {
            probe.finish(world);
        }
        if let Some(exposure) = self.exposure {
            exposure.restore(world);
        }
        source_graph_runtime::release(world, self.root);
        world.despawn(self.root);
        if self.visible {
            crate::authoring_camera::leave_preview();
        }
    }

    fn update(&mut self, world: &mut World) -> Result<(), String> {
        match world.get::<source_graph_runtime::SourceFrameStatus>(self.root) {
            Some(source_graph_runtime::SourceFrameStatus::Refused(reason)) => {
                return Err(reason.clone());
            }
            Some(source_graph_runtime::SourceFrameStatus::Updated) => {}
            None => return Ok(()),
        }
        if self.visible {
            if !self.framed {
                self.confirm_framed(world);
            }
            return Ok(());
        }
        let Some(parts) = &self.parts else {
            return Ok(());
        };
        if self.probe.is_none() {
            self.probe = probe::Probe::start(world, self.root, parts, probe::PREVIEW_LAYER, true)?;
            if self.probe.is_none()
                && world.resource::<FrameCount>().0.wrapping_sub(self.started) > 180
            {
                return Err("Dimensions du modèle indisponibles".into());
            }
            return Ok(());
        }
        let probe = self
            .probe
            .as_mut()
            .ok_or("Caméra de contrôle indisponible")?;
        match probe.poll(world) {
            probe::Outcome::Pending => {}
            probe::Outcome::Empty => {
                return Err(format!(
                    "Aucun dessin stable sous les deux angles de contrôle : {}",
                    probe.diagnostics(world)
                ));
            }
            probe::Outcome::Drawn => {
                let probe = self.probe.take().ok_or("Caméra de contrôle indisponible")?;
                let (pivot, eye) = probe.framing();
                probe.finish(world);
                world.entity_mut(self.root).insert(Visibility::Inherited);
                crate::authoring_camera::frame_preview_from(pivot, eye);
                self.camera = editor_camera(world);
                if let Some(camera) = self.camera {
                    self.exposure = PreviewExposure::apply(world, camera);
                }
                self.framed_eye = Some(eye);
                self.framed = false;
                self.started = world.resource::<FrameCount>().0;
                self.visible = true;
            }
        }
        Ok(())
    }

    /// Publish the drawn status only once the editor camera actually reached the
    /// framing requested by the probe. The status used to be published in the
    /// same frame as the camera request, before the low-power navigation system
    /// consumed it, so a capture could still see the overview or a transient
    /// unframed view.
    fn confirm_framed(&mut self, world: &mut World) {
        let Some(eye) = self.framed_eye else {
            self.framed = true;
            return;
        };
        let reached = self.camera.is_some_and(|camera| {
            world
                .get::<GlobalTransform>(camera)
                .is_some_and(|transform| {
                    transform.translation().distance(eye) <= PREVIEW_FRAMING_TOLERANCE_M
                })
        });
        let timed_out = world.resource::<FrameCount>().0.wrapping_sub(self.started)
            >= PREVIEW_FRAMING_TIMEOUT_FRAMES;
        if reached || timed_out {
            self.framed = true;
            super::preview_status(if self.attested {
                "Aperçu source dessiné avec les ancres attestées du Vault ; rendu non qualifié."
            } else {
                "Aperçu source dessiné. Inspectez le modèle avec la rotation et le zoom."
            });
        }
    }
}

pub(super) fn update(world: &mut World) {
    let mut active = world.resource_mut::<State>().active.take();
    if let Some(request) = REQUEST.with(|r| r.borrow_mut().take()) {
        if let Some(previous) = active.take() {
            previous.retire(world);
        }
        if let Request::Show(id, bytes, physics, particles, attestations) = request {
            let particles = particles.map(|payload| *payload);
            match mount(
                world,
                &id,
                &bytes,
                physics.as_ref(),
                particles.as_ref(),
                attestations.as_ref(),
            ) {
                Ok(preview) => {
                    super::preview_status(if preview.attested {
                        "Ancres attestées admises ; vérification du rendu de l’aperçu…"
                    } else if preview.parts.is_some() {
                        "Vérification du rendu de l’aperçu…"
                    } else {
                        "Scène source chargée ; l’aperçu de cette scène requiert un contrôle des niveaux de détail ou des effets."
                    });
                    active = Some(preview);
                }
                Err(reason) => super::preview_status(&format!("Aperçu refusé : {reason}")),
            }
        }
    }
    if let Some(mut preview) = active {
        match preview.update(world) {
            Ok(()) => world.resource_mut::<State>().active = Some(preview),
            Err(reason) => {
                preview.retire(world);
                super::preview_status(&format!("Aperçu refusé : {reason}"));
            }
        }
    }
}
