//! Authored visual bindings: gameplay identities and physics stay authoritative.
use forge_core::{AreaId, AssetId, ContentHash, EntityId, Transform};
use forge_gameplay::GameplayDocument;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_GAMEPLAY_VISUAL_BINDINGS: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisualAssetPin {
    pub asset_id: AssetId,
    pub sha256: ContentHash,
}

/// Clip names refer only to the exact GLB pinned by the containing binding.
/// Runtime loading must still verify the skin and clips; this is not a visual qualification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameplayAnimationProfile {
    pub version: u32,
    pub skin_index: u32,
    pub idle: Option<String>,
    pub walk: Option<String>,
    pub run: Option<String>,
    pub turn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interact: Option<String>,
}

impl GameplayAnimationProfile {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 || self.skin_index > 255 {
            return Err("Version ou squelette d’animation invalide.".into());
        }
        let clips = [
            &self.idle,
            &self.walk,
            &self.run,
            &self.turn,
            &self.interact,
        ];
        if clips.iter().all(|clip| clip.is_none()) {
            return Err("Choisir au moins une animation.".into());
        }
        for clip in clips.into_iter().flatten() {
            if clip.is_empty()
                || clip.len() > 128
                || clip.trim() != clip
                || clip.chars().any(char::is_control)
            {
                return Err("Nom d’animation invalide.".into());
            }
        }
        Ok(())
    }
}

/// Presentation-only authored contact markers; never a source of gameplay effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisualContactAnchor {
    pub version: u32,
    pub anchor: VisualContactAnchorKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VisualContactAnchorKind {
    Hand {
        joint_path: Vec<String>,
        local_offset_m: forge_core::Vec3,
    },
    Handle {
        local_offset_m: forge_core::Vec3,
    },
}

impl VisualContactAnchor {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("Version du repère de contact invalide.".into());
        }
        let offset = match &self.anchor {
            VisualContactAnchorKind::Hand {
                joint_path,
                local_offset_m,
            } => {
                if joint_path.is_empty()
                    || joint_path.len() > 16
                    || joint_path.iter().any(|name| {
                        name.is_empty()
                            || name.len() > 128
                            || name.trim() != name
                            || name.contains('/')
                            || name.chars().any(char::is_control)
                    })
                {
                    return Err("Chemin de l’articulation invalide.".into());
                }
                local_offset_m
            }
            VisualContactAnchorKind::Handle { local_offset_m } => local_offset_m,
        };
        if !offset.is_finite()
            || [offset.x, offset.y, offset.z]
                .into_iter()
                .any(|v| v.abs() > 10.0)
        {
            return Err("Position du repère invalide.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameplayVisualBinding {
    pub area_id: AreaId,
    pub entity_id: EntityId,
    pub asset: VisualAssetPin,
    /// Local to the existing gameplay body, never a change to its physical pose.
    pub local_transform: Transform,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<GameplayAnimationProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_anchor: Option<VisualContactAnchor>,
}

pub fn validate_catalog(
    bindings: &[GameplayVisualBinding],
    areas: &[AreaId],
    assets: &[VisualAssetPin],
) -> Result<(), String> {
    if bindings.len() > MAX_GAMEPLAY_VISUAL_BINDINGS {
        return Err("Gameplay visual binding limit exceeded".into());
    }
    let areas: BTreeSet<_> = areas.iter().copied().collect();
    let assets: BTreeSet<_> = assets.iter().copied().collect();
    let mut identities = BTreeSet::new();
    for binding in bindings {
        if !areas.contains(&binding.area_id) || binding.area_id.as_uuid().is_nil() {
            return Err(format!(
                "Gameplay visual area is absent: {}",
                binding.area_id
            ));
        }
        if binding.entity_id.as_uuid().is_nil()
            || !identities.insert((binding.area_id, binding.entity_id))
        {
            return Err(format!(
                "Duplicate or invalid gameplay visual identity: {}",
                binding.entity_id
            ));
        }
        if !assets.contains(&binding.asset) || binding.asset.asset_id.as_uuid().is_nil() {
            return Err(format!(
                "Gameplay visual asset pin is absent: {}",
                binding.asset.asset_id
            ));
        }
        binding
            .local_transform
            .validate()
            .map_err(|e| format!("Gameplay visual transform {}: {e}", binding.entity_id))?;
        if let Some(animation) = &binding.animation {
            animation.validate()?;
        }
        if let Some(anchor) = &binding.contact_anchor {
            anchor.validate()?;
        }
    }
    Ok(())
}

pub fn validate_for_document(
    bindings: &[GameplayVisualBinding],
    document: &GameplayDocument,
    assets: &[VisualAssetPin],
) -> Result<(), String> {
    document.validate().map_err(|e| e.to_string())?;
    validate_catalog(bindings, &[document.area_id], assets)?;
    if document
        .simulation
        .as_ref()
        .is_some_and(|simulation| !simulation.door_gestures.is_empty())
        && !bindings.iter().any(|binding| {
            binding.entity_id == document.player
                && binding
                    .animation
                    .as_ref()
                    .is_some_and(|profile| profile.interact.is_some())
        })
    {
        return Err("Associer d’abord au joueur un modèle avec un geste de porte avant de régler le contact.".into());
    }
    for binding in bindings {
        if let Some(anchor) = &binding.contact_anchor {
            match &anchor.anchor {
                VisualContactAnchorKind::Hand { .. }
                    if document.actor(binding.entity_id).is_some()
                        && binding
                            .animation
                            .as_ref()
                            .is_some_and(|profile| profile.interact.is_some()) => {}
                VisualContactAnchorKind::Handle { .. }
                    if document.object(binding.entity_id).is_some_and(|object| {
                        matches!(object.kind, forge_gameplay::ObjectKind::Door { .. })
                    }) => {}
                _ => return Err("Associer le repère à une main animée ou à une porte.".into()),
            }
        }
        if binding.animation.is_some() && document.actor(binding.entity_id).is_none() {
            return Err("Les animations de locomotion exigent un personnage.".into());
        }
        if document.actor(binding.entity_id).is_none()
            && document.object(binding.entity_id).is_none()
        {
            return Err(format!(
                "Gameplay visual target is absent: {}",
                binding.entity_id
            ));
        }
    }
    Ok(())
}

/// Pure reviewed replacement: failure never mutates the input or gameplay document.
pub fn replace_asset(
    bindings: &[GameplayVisualBinding],
    area: AreaId,
    entities: &[EntityId],
    expected: VisualAssetPin,
    replacement: VisualAssetPin,
    assets: &[VisualAssetPin],
) -> Result<Vec<GameplayVisualBinding>, String> {
    if entities.is_empty() || entities.len() > MAX_GAMEPLAY_VISUAL_BINDINGS {
        return Err("A bounded, nonempty visual replacement selection is required".into());
    }
    let selected: BTreeSet<_> = entities.iter().copied().collect();
    if selected.len() != entities.len() || !assets.contains(&replacement) {
        return Err("Duplicate visual target or undeclared replacement asset pin".into());
    }
    let areas = bindings.iter().map(|b| b.area_id).collect::<Vec<_>>();
    let mut prior_assets = assets.to_vec();
    prior_assets.push(expected);
    validate_catalog(bindings, &areas, &prior_assets)?;
    for id in &selected {
        if !bindings
            .iter()
            .any(|b| b.area_id == area && b.entity_id == *id && b.asset == expected)
        {
            return Err(format!(
                "Visual replacement review is stale or target is absent: {id}"
            ));
        }
    }
    let mut changed = bindings.to_vec();
    for binding in &mut changed {
        if binding.area_id == area && selected.contains(&binding.entity_id) {
            if (binding.animation.is_some() || binding.contact_anchor.is_some())
                && replacement != expected
            {
                return Err(
                    "Revoir les animations et repères avant de remplacer le modèle.".into(),
                );
            }
            binding.asset = replacement;
        }
    }
    validate_catalog(&changed, &areas, assets)?;
    Ok(changed)
}
