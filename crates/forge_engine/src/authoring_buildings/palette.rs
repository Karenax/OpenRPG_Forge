//! Derived materials for the two structural roles. Colours are authored in sRGB.
use super::{
    BuildingPartIdentity, BuildingProjection, PartRole, SourceSurfaceMaterial,
    neutral_scene_material,
};
use bevy::prelude::*;
use forge_project::zone_authoring::look::{BuildingPalette, Finish, MaterialKind};

fn standard(finish: Finish) -> StandardMaterial {
    let (perceptual_roughness, metallic) = match finish.material {
        MaterialKind::Stone => (0.86, 0.0),
        MaterialKind::Timber => (0.66, 0.0),
        MaterialKind::Metal => (0.32, 0.9),
        MaterialKind::Plaster => (0.95, 0.0),
    };
    let [red, green, blue] = finish.color_srgb;
    StandardMaterial {
        base_color: Color::srgb_u8(red, green, blue),
        perceptual_roughness,
        metallic,
        ..default()
    }
}

fn base() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgb(0.55, 0.48, 0.37),
        perceptual_roughness: 0.9,
        ..default()
    }
}

fn release<T: Asset>(world: &mut World, handle: &mut Option<Handle<T>>) {
    if let Some(old) = handle.take()
        && let Some(mut assets) = world.get_resource_mut::<Assets<T>>()
    {
        assets.remove(old.id());
    }
}

impl BuildingProjection {
    pub(super) fn palette_is_live(&self, world: &World) -> bool {
        self.lintel
            .as_ref()
            .is_some_and(|h| world.resource::<Assets<StandardMaterial>>().contains(h))
            && (self.scene_material.is_none()
                || self.scene_lintel.as_ref().is_some_and(|h| {
                    world
                        .get_resource::<Assets<SourceSurfaceMaterial>>()
                        .is_some_and(|assets| assets.contains(h))
                }))
    }

    pub(super) fn restore_palette(
        &mut self,
        world: &mut World,
        palette: Option<&BuildingPalette>,
    ) -> Result<(), String> {
        if self.palette.as_ref() == palette {
            return Ok(());
        }
        let lighting = self.scene_material.as_ref().and_then(|h| {
            world
                .get_resource::<Assets<SourceSurfaceMaterial>>()
                .and_then(|assets| assets.get(h))
                .cloned()
        });
        let wall = self
            .material
            .as_ref()
            .ok_or("Building standard surface absent")?;
        let mut assets = world.resource_mut::<Assets<StandardMaterial>>();
        *assets
            .get_mut(wall)
            .ok_or("Building standard surface absent")? =
            palette.map_or_else(base, |p| standard(p.walls));
        if let Some(p) = palette {
            let surface = standard(p.lintel);
            if let Some(mut existing) = self.lintel.as_ref().and_then(|h| assets.get_mut(h)) {
                *existing = surface;
            } else {
                self.lintel = Some(assets.add(surface));
            }
        } else if let Some(handle) = self.lintel.take() {
            assets.remove(handle.id());
        }
        self.palette = palette.cloned();
        if let Some(illumination) = lighting {
            self.use_scene_material(world, &illumination)?;
        } else {
            for &entity in &self.entities {
                let handle = self
                    .standard_for(role(world, entity))
                    .ok_or("Building finish missing")?
                    .clone();
                if let Ok(mut part) = world.get_entity_mut(entity) {
                    part.insert(MeshMaterial3d(handle));
                }
            }
        }
        Ok(())
    }

    pub(super) fn standard_for(&self, part: Option<PartRole>) -> Option<&Handle<StandardMaterial>> {
        if part == Some(PartRole::EntranceLintel) && self.palette.is_some() {
            self.lintel.as_ref()
        } else {
            self.material.as_ref()
        }
    }

    pub(super) fn scene_for(
        &self,
        part: Option<PartRole>,
    ) -> Option<&Handle<SourceSurfaceMaterial>> {
        if part == Some(PartRole::EntranceLintel) && self.palette.is_some() {
            self.scene_lintel.as_ref()
        } else {
            self.scene_material.as_ref()
        }
    }

    pub(super) fn scene_finish(
        world: &World,
        lighting: &SourceSurfaceMaterial,
        handle: Option<&Handle<StandardMaterial>>,
    ) -> Result<SourceSurfaceMaterial, String> {
        let surface = handle
            .and_then(|h| world.resource::<Assets<StandardMaterial>>().get(h))
            .ok_or("Accepted building surface absent")?;
        neutral_scene_material(lighting, surface)
    }

    pub(super) fn clear_lintel(&mut self, world: &mut World) {
        release(world, &mut self.lintel);
        release(world, &mut self.scene_lintel);
        self.palette = None;
    }

    pub(super) fn release_scene_lintel(&mut self, world: &mut World) {
        release(world, &mut self.scene_lintel);
    }
}

pub(super) fn role(world: &World, entity: Entity) -> Option<PartRole> {
    world.get::<BuildingPartIdentity>(entity).map(|id| id.role)
}

pub(super) fn publish(
    world: &mut World,
    handle: &mut Option<Handle<SourceSurfaceMaterial>>,
    material: SourceSurfaceMaterial,
) {
    let mut assets = world.resource_mut::<Assets<SourceSurfaceMaterial>>();
    if let Some(h) = handle.as_ref().filter(|h| assets.get(*h).is_some()) {
        if assets.get(h) != Some(&material)
            && let Some(mut existing) = assets.get_mut(h)
        {
            *existing = material;
        }
    } else {
        *handle = Some(assets.add(material));
    }
}
