//! Sélection explicite du profil d’animation pour un avatar admis.
use forge_core::{AreaId, EntityId};
use forge_project::{
    module_gameplay_visuals::{GameplayAnimationProfile, GameplayVisualBinding},
    module_package::ModuleAsset,
};

pub(super) struct AvatarModel {
    pub path: String,
    pub local: Option<forge_core::Transform>,
}

/// A seat-specific avatar wins. Otherwise only use the player's explicitly
/// animated visual, never a neighbouring actor or an unverified asset.
pub(super) fn models(
    assets: &[ModuleAsset],
    bindings: &[GameplayVisualBinding],
    area: AreaId,
    actor: EntityId,
    seats: usize,
) -> Vec<Option<AvatarModel>> {
    let authored = bindings
        .iter()
        .find(|b| b.area_id == area && b.entity_id == actor)
        .and_then(|binding| {
            let mut matching = assets.iter().filter(|asset| {
                asset.asset_id == binding.asset.asset_id && asset.sha256 == binding.asset.sha256
            });
            let path = &matching.next()?.file_path;
            if matching.next().is_some() {
                return None;
            }
            let profile = select(assets, path, bindings, area, actor)?;
            Some((path, binding.local_transform, profile))
        });
    (1..=seats)
        .map(|seat| {
            let path = format!("avatars/party-{seat:02}.glb");
            if assets.iter().any(|asset| asset.file_path == path) {
                let local = authored
                    .filter(|(file, _, _)| **file == path)
                    .map(|(_, local, _)| local);
                Some(AvatarModel { path, local })
            } else {
                authored
                    .filter(|(_, _, p)| p.idle.is_some() || p.walk.is_some() || p.run.is_some())
                    .map(|(file, local, _)| AvatarModel {
                        path: file.clone(),
                        local: Some(local),
                    })
            }
        })
        .collect()
}

/// Aucune inférence sur les noms de clips. L'absence fournit le repli historique.
pub fn select<'a>(
    assets: &[ModuleAsset],
    path: &str,
    bindings: &'a [GameplayVisualBinding],
    area: AreaId,
    actor: EntityId,
) -> Option<&'a GameplayAnimationProfile> {
    let mut matching_assets = assets.iter().filter(|asset| asset.file_path == path);
    let asset = matching_assets.next()?;
    if matching_assets.next().is_some() {
        return None;
    }
    let mut candidates = bindings
        .iter()
        .filter(|binding| binding.area_id == area && binding.entity_id == actor);
    let binding = candidates.next()?;
    if candidates.next().is_some()
        || binding.asset.asset_id != asset.asset_id
        || binding.asset.sha256 != asset.sha256
    {
        return None;
    }
    let profile = binding.animation.as_ref()?;
    if profile.validate().is_err() {
        return None;
    }
    Some(profile)
}

/// Reuse the same pin and actor checks before reading an optional hand marker.
pub fn hand(
    assets: &[ModuleAsset],
    path: &str,
    bindings: &[GameplayVisualBinding],
    area: AreaId,
    actor: EntityId,
) -> Option<(
    EntityId,
    forge_project::module_gameplay_visuals::VisualContactAnchor,
)> {
    select(assets, path, bindings, area, actor)?;
    let binding = bindings
        .iter()
        .find(|binding| binding.area_id == area && binding.entity_id == actor)?;
    let anchor = binding.contact_anchor.as_ref()?;
    matches!(
        &anchor.anchor,
        forge_project::module_gameplay_visuals::VisualContactAnchorKind::Hand { .. }
    )
    .then(|| (actor, anchor.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{AssetId, ContentHash, Transform};
    use forge_project::module_gameplay_visuals::VisualAssetPin;
    fn fixture() -> (
        Vec<ModuleAsset>,
        Vec<GameplayVisualBinding>,
        AreaId,
        EntityId,
    ) {
        let area = AreaId::deterministic("gesture/area");
        let actor = EntityId::deterministic("gesture/actor");
        let id = AssetId::deterministic("gesture/model");
        let sha = ContentHash::from_bytes([1; 32]);
        let asset = ModuleAsset {
            asset_id: id,
            file_path: "avatars/party-01.glb".into(),
            sha256: sha,
            dependencies: vec![],
        };
        let animation = GameplayAnimationProfile {
            version: 1,
            skin_index: 0,
            idle: Some("idle".into()),
            walk: None,
            run: None,
            turn: None,
            interact: Some("wave".into()),
        };
        let binding = GameplayVisualBinding {
            contact_anchor: None,
            area_id: area,
            entity_id: actor,
            asset: VisualAssetPin {
                asset_id: id,
                sha256: sha,
            },
            local_transform: Transform::IDENTITY,
            animation: Some(animation),
        };
        (vec![asset], vec![binding], area, actor)
    }
    #[test]
    fn studio_model_reaches_remote_seats_without_displacing_a_specific_avatar() {
        let (mut assets, mut bindings, area, actor) = fixture();
        assets[0].file_path = "models/actor.glb".into();
        bindings[0].local_transform.translation_m.y = -0.75;
        let shared = models(&assets, &bindings, area, actor, 2);
        assert_eq!(shared.len(), 2);
        for model in &shared {
            let model = model.as_ref().unwrap();
            assert_eq!(model.path, "models/actor.glb");
            assert_eq!(model.local, Some(bindings[0].local_transform));
            assert_eq!(
                select(&assets, &model.path, &bindings, area, actor),
                bindings[0].animation.as_ref()
            );
        }
        let mut dedicated = assets[0].clone();
        dedicated.asset_id = AssetId::deterministic("gesture/dedicated");
        dedicated.file_path = "avatars/party-02.glb".into();
        assets.push(dedicated);
        let mixed = models(&assets, &bindings, area, actor, 2);
        let second = mixed[1].as_ref().unwrap();
        assert_eq!(second.path, "avatars/party-02.glb");
        assert_eq!(second.local, None);
        assert!(select(&assets, &second.path, &bindings, area, actor).is_none());
    }

    #[test]
    fn sparse_dedicated_gesture_keeps_its_seat_and_authored_transform() {
        let (mut assets, mut bindings, area, actor) = fixture();
        assets[0].file_path = "avatars/party-02.glb".into();
        bindings[0].animation.as_mut().unwrap().idle = None;
        bindings[0].local_transform.translation_m.y = -0.75;
        let slots = models(&assets, &bindings, area, actor, 3);
        assert!(slots[0].is_none() && slots[2].is_none());
        let second = slots[1].as_ref().unwrap();
        assert_eq!(second.path, assets[0].file_path);
        assert_eq!(second.local, Some(bindings[0].local_transform));
    }
    #[test]
    fn fallback_requires_unique_pins_and_explicit_locomotion() {
        let (mut assets, mut bindings, area, actor) = fixture();
        assert_eq!(
            models(&assets, &[], area, actor, 2)
                .iter()
                .flatten()
                .count(),
            1
        );
        assets[0].file_path = "models/actor.glb".into();
        assert!(
            models(&assets, &bindings, AreaId::deterministic("other"), actor, 2)
                .iter()
                .all(Option::is_none)
        );
        assert!(
            models(
                &assets,
                &bindings,
                area,
                EntityId::deterministic("other"),
                2
            )
            .iter()
            .all(Option::is_none)
        );
        assets.push(assets[0].clone());
        assert!(
            models(&assets, &bindings, area, actor, 2)
                .iter()
                .all(Option::is_none)
        );
        assets.pop();
        bindings[0].animation.as_mut().unwrap().idle = None;
        assert!(
            models(&assets, &bindings, area, actor, 2)
                .iter()
                .all(Option::is_none)
        );
        bindings[0].animation.as_mut().unwrap().walk = Some("Walk".into());
        assets[0].sha256 = ContentHash::from_bytes([7; 32]);
        assert!(
            models(&assets, &bindings, area, actor, 2)
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn exact_pin_area_actor_selects_local_profile() {
        let (assets, bindings, area, actor) = fixture();
        assert_eq!(
            select(&assets, "avatars/party-01.glb", &bindings, area, actor)
                .unwrap()
                .interact
                .as_deref(),
            Some("wave")
        );
    }
    #[test]
    fn locomotion_does_not_require_a_gesture_but_still_requires_an_exact_pin() {
        let (mut assets, mut bindings, area, actor) = fixture();
        bindings[0].animation = None;
        assert!(select(&assets, "avatars/party-01.glb", &bindings, area, actor).is_none());
        let (new_assets, new_bindings, _, _) = fixture();
        assets = new_assets;
        bindings = new_bindings;
        bindings[0].animation.as_mut().unwrap().interact = None;
        assert!(select(&assets, "avatars/party-01.glb", &bindings, area, actor).is_some());
        bindings[0].animation.as_mut().unwrap().interact = Some("wave".into());
        assets[0].sha256 = ContentHash::from_bytes([2; 32]);
        assert!(select(&assets, "avatars/party-01.glb", &bindings, area, actor).is_none());
    }
    #[test]
    fn other_target_or_ambiguous_path_never_borrows_a_clip() {
        let (mut assets, bindings, area, actor) = fixture();
        assert!(
            select(
                &assets,
                "avatars/party-01.glb",
                &bindings,
                area,
                EntityId::deterministic("other")
            )
            .is_none()
        );
        assets.push(assets[0].clone());
        assert!(select(&assets, "avatars/party-01.glb", &bindings, area, actor).is_none());
    }
    #[test]
    fn hand_marker_is_borrowed_only_for_the_exact_admitted_model() {
        use forge_project::module_gameplay_visuals::{
            VisualContactAnchor, VisualContactAnchorKind,
        };
        let (mut assets, mut bindings, area, actor) = fixture();
        bindings[0].contact_anchor = Some(VisualContactAnchor {
            version: 1,
            anchor: VisualContactAnchorKind::Hand {
                joint_path: vec!["Root".into(), "Hand".into()],
                local_offset_m: forge_core::Vec3::ZERO,
            },
        });
        assert_eq!(
            hand(&assets, "avatars/party-01.glb", &bindings, area, actor)
                .unwrap()
                .0,
            actor
        );
        assets[0].sha256 = ContentHash::from_bytes([7; 32]);
        assert!(hand(&assets, "avatars/party-01.glb", &bindings, area, actor).is_none());
        assets[0].sha256 = bindings[0].asset.sha256;
        bindings[0].contact_anchor = Some(VisualContactAnchor {
            version: 1,
            anchor: VisualContactAnchorKind::Handle {
                local_offset_m: forge_core::Vec3::ZERO,
            },
        });
        assert!(hand(&assets, "avatars/party-01.glb", &bindings, area, actor).is_none());
    }

    #[test]
    fn invalid_version_is_not_used() {
        let (assets, mut bindings, area, actor) = fixture();
        bindings[0].animation.as_mut().unwrap().version = 2;
        assert!(select(&assets, "avatars/party-01.glb", &bindings, area, actor).is_none());
    }

    #[test]
    fn remote_avatar_with_another_pin_does_not_inherit_local_clip() {
        let (mut assets, bindings, area, actor) = fixture();
        let mut remote = assets[0].clone();
        remote.file_path = "avatars/party-02.glb".into();
        remote.asset_id = AssetId::deterministic("gesture/other-model");
        remote.sha256 = ContentHash::from_bytes([9; 32]);
        assets.push(remote);
        assert!(select(&assets, "avatars/party-01.glb", &bindings, area, actor).is_some());
        assert!(select(&assets, "avatars/party-02.glb", &bindings, area, actor).is_none());
    }
}
