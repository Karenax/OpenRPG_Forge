//! An attachment only reuses a packaged pickup model. It has no body or game ID.
use super::{GameplayVisualPlan, GovernedGameplayVisual};
use crate::gameplay::GameplayRuntime;
use bevy::{prelude::*, world_serialization::WorldAssetRoot};
use forge_core::EntityId;
use std::collections::BTreeSet;

#[derive(Component)]
struct Worn(EntityId);

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, (sync, fit_player));
}

#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    reason = "Read-only projections of the admitted player skeleton and equipment"
)]
fn sync(
    mut commands: Commands,
    runtime: Option<Res<GameplayRuntime>>,
    plan: Res<GameplayVisualPlan>,
    roots: Query<(Entity, &GovernedGameplayVisual)>,
    skins: Query<&bevy::mesh::skinning::SkinnedMesh>,
    children: Query<&Children>,
    names: Query<&Name>,
    worn: Query<(Entity, &Worn, &ChildOf)>,
) {
    let Some(runtime) = runtime else {
        return;
    };
    let session = runtime.session();
    let doc = session.document();
    let Some(player) = session.state().actors.get(&doc.player) else {
        return;
    };
    let mut existing = BTreeSet::new();
    for (entity, item, parent) in &worn {
        if player.equipped.values().any(|id| *id == item.0) && names.contains(parent.parent()) {
            existing.insert(item.0);
        } else {
            commands.entity(entity).despawn();
        }
    }
    let Some(interface) = doc.game_interface() else {
        return;
    };
    if interface.attachments.is_empty() || player.equipped.is_empty() {
        return;
    }
    let Some((avatar, _)) = roots.iter().find(|(_, v)| v.target == doc.player) else {
        return;
    };
    for &id in player
        .equipped
        .values()
        .filter(|id| !existing.contains(*id))
    {
        let Some(binding) = interface.attachments.get(&id) else {
            continue;
        };
        let Some(model) = plan.entries.get(&binding.pickup) else {
            continue;
        };
        if model.animation.is_some() {
            continue;
        }
        if let Some(required) = &binding.silhouette
            && session
                .state()
                .characters
                .get(&doc.player)
                .is_none_or(|c| c.draft.silhouette != *required)
        {
            continue;
        }
        let mut joints = BTreeSet::new();
        for mesh in children
            .iter_descendants(avatar)
            .filter_map(|entity| skins.get(entity).ok())
        {
            for &joint in &mesh.joints {
                if names
                    .get(joint)
                    .is_ok_and(|name| name.as_str() == binding.joint)
                {
                    joints.insert(joint);
                }
            }
        }
        if joints.len() != 1 {
            continue;
        }
        let Some(joint) = joints.pop_first() else {
            continue;
        };
        let [x, y, z] = binding.offset_mm.map(|v| f32::from(v) * 0.001);
        let [pitch, yaw, roll] = binding.degrees.map(|v| f32::from(v).to_radians());
        let local = Transform::from_xyz(x, y, z)
            .with_rotation(Quat::from_euler(EulerRot::XYZ, pitch, yaw, roll))
            .with_scale(Vec3::splat(f32::from(binding.scale_percent) * 0.01));
        commands.spawn((
            Worn(id),
            WorldAssetRoot(model.scene.clone()),
            ChildOf(joint),
            local,
            Visibility::Inherited,
        ));
    }
}

// Apply only to the player's visual subtree. Capsule, speed and reach stay unchanged.
#[derive(Component)]
struct Fitted;
#[derive(Component)]
struct Tinted;

pub(crate) fn tint(
    materials: &mut Assets<StandardMaterial>,
    source: &MeshMaterial3d<StandardMaterial>,
    rgb: [u8; 3],
) -> Option<MeshMaterial3d<StandardMaterial>> {
    let mut copy = materials.get(&source.0)?.clone();
    let [red, green, blue] = rgb;
    let alpha = copy.base_color.alpha();
    copy.base_color = Color::srgba_u8(red, green, blue, 255).with_alpha(alpha);
    Some(MeshMaterial3d(materials.add(copy)))
}

#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    reason = "Only fit the player's admitted render subtree after creation"
)]
fn fit_player(
    mut commands: Commands,
    runtime: Option<Res<GameplayRuntime>>,
    mut roots: Query<(
        Entity,
        &GovernedGameplayVisual,
        &mut Transform,
        Option<&Fitted>,
    )>,
    children: Query<&Children>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    meshes: Query<(&Name, &MeshMaterial3d<StandardMaterial>), Without<Tinted>>,
) {
    let Some(runtime) = runtime else {
        return;
    };
    let session = runtime.session();
    let doc = session.document();
    let Some(character) = session.state().characters.get(&doc.player) else {
        return;
    };
    let Some(fit) = doc.game_interface().and_then(|cfg| {
        cfg.avatar_fit(
            &character.draft.silhouette,
            character
                .draft
                .appearance
                .get("variante")
                .map(String::as_str),
        )
    }) else {
        return;
    };
    let Some((root, _, mut transform, fitted)) =
        roots.iter_mut().find(|(_, v, ..)| v.target == doc.player)
    else {
        return;
    };
    if fitted.is_none() {
        let width = f32::from(fit.build_percent) / 100.;
        transform.scale *= Vec3::new(width, f32::from(fit.height_percent) / 100., width);
        commands.entity(root).insert(Fitted);
    }
    if fit.mesh_name.is_empty() {
        return;
    }
    let Some(mut materials) = materials else {
        return;
    };
    for child in children.iter_descendants(root) {
        if let Ok((name, material)) = meshes.get(child)
            && name.as_str() == fit.mesh_name
            && let Some(colored) = tint(&mut materials, material, fit.tint)
        {
            commands.entity(child).insert((Tinted, colored));
        }
    }
}
