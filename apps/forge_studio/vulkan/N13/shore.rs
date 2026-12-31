//! Keep a continuous joining strip even where the flood mesh ends between
//! land samples. Derive every frame from the original mesh to avoid drift.
use super::*;
use bevy::mesh::VertexAttributeValues;
pub(super) struct Strip {
    base: Vec<[f32; 4]>,
    anchors: Vec<[f32; 2]>,
    indices: Vec<usize>,
}
impl Strip {
    pub(super) fn new(m: &Mesh, uv: &[[f32; 2]]) -> Answer<Self> {
        let Some(VertexAttributeValues::Float32x4(colors)) = m.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            return Err("Teinte des berges absente.".into());
        };
        let mut anchors = vec![];
        let mut keys = std::collections::BTreeMap::new();
        let indices = uv
            .iter()
            .map(|&p| {
                *keys
                    .entry(p.map(|x| (x * 1000.).round() as i32))
                    .or_insert_with(|| {
                        anchors.push(p);
                        anchors.len() - 1
                    })
            })
            .collect();
        Ok(Self {
            base: colors.clone(),
            anchors,
            indices,
        })
    }
    pub(super) fn finish(
        &self,
        m: &mut Mesh,
        model: &hydraulic::Model,
        restore: bool,
    ) -> Answer<()> {
        let grid = model.plain.as_ref().ok_or("Sol absent.")?;
        let Some(VertexAttributeValues::Float32x4(colors)) = m.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        else {
            return Err("Berge absente.".into());
        };
        colors.copy_from_slice(&self.base);
        if restore {
            return Ok(());
        }
        let weight = self
            .anchors
            .iter()
            .map(|&p| {
                let x = (grid.shore_depth(p) / 0.065).clamp(0., 1.);
                x * x * (3. - 2. * x)
            })
            .collect::<Vec<_>>();
        for (c, &k) in colors.iter_mut().zip(&self.indices) {
            let t = weight[k];
            for (v, tone) in c[..3].iter_mut().zip([0.025, 0.158, 0.175]) {
                *v += (tone - *v) * t;
            }
            c[3] *= 1. - 0.26 * t;
            #[cfg(swim)]
            {
                c[3] *= 1. - 0.96 * t;
            }
        }
        let Some(VertexAttributeValues::Float32x3(pos)) = m.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("Rive absente.".into());
        };
        for (row, keys) in pos
            .as_chunks_mut::<24>()
            .0
            .iter_mut()
            .zip(self.indices.as_chunks::<24>().0)
        {
            // Both stations of every quad share exactly the same inner edge.
            let surface = [row[0][1], row[1][1]];
            for (j, p) in row.iter_mut().enumerate() {
                let side = usize::from(matches!(j % 6, 1 | 4 | 5));
                let band = j / 6 + usize::from(matches!(j % 6, 2 | 3 | 5));
                let mix = [0., 0.92, 0.72, 0.32, 0.][band] * weight[keys[j]];
                p[1] += mix * (surface[side] - p[1] - 0.006);
            }
        }
        Ok(())
    }
}
