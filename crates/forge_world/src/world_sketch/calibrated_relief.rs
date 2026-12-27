//! Explicit image coordinates and absolute elevations for sparse terrain authoring.
use super::{WorldSketchCalibration, WorldSketchPoint2};
use crate::{TERRAIN_HALF_EXTENT_M, TERRAIN_SAMPLE_SPACING_M, TerrainGenerationPlan};
use forge_project::{
    TERRAIN_DOCUMENT_SCHEMA_VERSION, TerrainDocument, TerrainHeightDelta, terrain_edit::TerrainEdit,
};
use std::collections::{BTreeMap, BTreeSet};

/// A point in image pixels and its explicitly authored absolute Y elevation in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalibratedReliefSample {
    pub pixel: [f32; 2],
    pub elevation_m: f32,
}

impl WorldSketchCalibration {
    /// Image U grows right and V grows down. North is -Z in the right-handed
    /// world. The angle measures clockwise from image-up to image-north.
    pub fn pixel_to_world(&self, pixel: [f32; 2]) -> Result<WorldSketchPoint2, String> {
        self.validate().map_err(|error| error.to_string())?;
        if pixel.iter().any(|value| !value.is_finite() || *value < 0.0) {
            return Err("Coordonnées de croquis invalides".into());
        }
        let [u, v] = [
            (pixel[0] - self.origin_pixel[0]) * self.metres_per_pixel,
            (pixel[1] - self.origin_pixel[1]) * self.metres_per_pixel,
        ];
        let (sin, cos) = self.north_degrees_clockwise.to_radians().sin_cos();
        let point = WorldSketchPoint2 {
            x_m: u * cos + v * sin,
            z_m: -u * sin + v * cos,
        };
        if !point.x_m.is_finite() || !point.z_m.is_finite() {
            return Err("Coordonnées métriques hors plage".into());
        }
        Ok(point)
    }

    /// Inverse of `pixel_to_world`. A point outside the image may be returned.
    pub fn world_to_pixel(&self, point: WorldSketchPoint2) -> Result<[f32; 2], String> {
        self.validate().map_err(|error| error.to_string())?;
        let (sin, cos) = self.north_degrees_clockwise.to_radians().sin_cos();
        let pixel = [
            self.origin_pixel[0] + (point.x_m * cos - point.z_m * sin) / self.metres_per_pixel,
            self.origin_pixel[1] + (point.x_m * sin + point.z_m * cos) / self.metres_per_pixel,
        ];
        if pixel.iter().any(|value| !value.is_finite()) {
            return Err("Coordonnées du croquis hors plage".into());
        }
        Ok(pixel)
    }

    /// Prepare a normal, undoable terrain edit. Each sample targets the nearest
    /// 2 m vertex; collisions are rejected. Unmentioned corrections are preserved.
    /// Raster-backed terrain requires its own verified source and is not accepted.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Coordinates are checked against the bounded 257-vertex terrain grid"
    )]
    pub fn prepare_relief(
        &self,
        document: &TerrainDocument,
        samples: &[CalibratedReliefSample],
    ) -> Result<TerrainEdit, String> {
        if document.sampled_source.is_some() {
            return Err("Le relief échantillonné nécessite sa source vérifiée".into());
        }
        if document.schema_version < TERRAIN_DOCUMENT_SCHEMA_VERSION {
            return Err("Migrer explicitement le document avant de modifier son relief".into());
        }
        if samples.is_empty() || samples.len() > 4096 {
            return Err("Fournir entre 1 et 4096 repères de relief".into());
        }
        let plan =
            TerrainGenerationPlan::from_document(document).map_err(|error| error.to_string())?;
        let mut corrections: BTreeMap<_, _> = document
            .height_deltas
            .iter()
            .map(|sample| (sample.sort_key(), sample.delta_m))
            .collect();
        let mut occupied = BTreeSet::new();
        for sample in samples {
            if !sample.elevation_m.is_finite() {
                return Err("Altitude de repère invalide".into());
            }
            let point = self.pixel_to_world(sample.pixel)?;
            if [point.x_m, point.z_m]
                .iter()
                .any(|value| !(-TERRAIN_HALF_EXTENT_M..=TERRAIN_HALF_EXTENT_M).contains(value))
            {
                return Err("Repère hors du terrain".into());
            }
            let x = ((point.x_m + TERRAIN_HALF_EXTENT_M) / TERRAIN_SAMPLE_SPACING_M).round() as u16;
            let z = ((point.z_m + TERRAIN_HALF_EXTENT_M) / TERRAIN_SAMPLE_SPACING_M).round() as u16;
            if !occupied.insert((z, x)) {
                return Err("Deux repères ciblent le même sommet du terrain".into());
            }
            let wx = f32::from(x) * TERRAIN_SAMPLE_SPACING_M - TERRAIN_HALF_EXTENT_M;
            let wz = f32::from(z) * TERRAIN_SAMPLE_SPACING_M - TERRAIN_HALF_EXTENT_M;
            let old = corrections.get(&(z, x)).copied().unwrap_or(0.0);
            let current = plan.height_at(wx, wz).map_err(|error| error.to_string())?;
            let delta = old + (sample.elevation_m - current);
            if delta == 0.0 {
                corrections.remove(&(z, x));
            } else {
                corrections.insert((z, x), delta);
            }
        }
        let samples: Vec<_> = corrections
            .into_iter()
            .map(|((z, x), delta)| TerrainHeightDelta::new(x, z, delta))
            .collect();
        let mut candidate = document.clone();
        candidate.height_deltas.clone_from(&samples);
        candidate.validate().map_err(|error| error.to_string())?;
        Ok(TerrainEdit::SetHeightDeltas { samples })
    }
}
