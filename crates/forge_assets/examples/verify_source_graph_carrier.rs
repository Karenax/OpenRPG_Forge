//! Reopen a pinned source carrier and all declared geometry/material payloads.
//! Does not register shaders/images or qualify a rendered frame.
use forge_assets::{
    source_graph_attributes::read_source_graph_primitive_geometry,
    source_graph_glb::{SourceGraphGlbReadBudget, read_source_graph_glb_with_budget},
};
use forge_core::{ContentHash, bytes_sha256};
use std::{
    error::Error,
    fs::File,
    io::{Read, Write},
    path::Path,
};

fn parse_budget(args: &[String]) -> Result<SourceGraphGlbReadBudget, Box<dyn Error>> {
    match args {
        [_, _, _] => Ok(SourceGraphGlbReadBudget::Standard),
        [_, _, _, flag] if flag == "--large-desktop" => Ok(SourceGraphGlbReadBudget::LargeDesktop),
        _ => Err(
            "Usage: verify_source_graph_carrier GLB SHA256 FRESH_REPORT [--large-desktop]".into(),
        ),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let budget = parse_budget(&args)?;
    let expected: ContentHash = args[1].parse()?;
    let path = Path::new(&args[0]);
    let file = File::open(path)?;
    let byte_length = usize::try_from(file.metadata()?.len())?;
    budget.validate_byte_length(byte_length)?;
    let mut raw = Vec::new();
    file.take(
        u64::try_from(byte_length)?
            .checked_add(1)
            .ok_or("carrier length overflow")?,
    )
    .read_to_end(&mut raw)?;
    if raw.len() != byte_length || bytes_sha256(&raw) != expected {
        return Err("carrier length or SHA differs".into());
    }
    let glb = read_source_graph_glb_with_budget(&raw, budget)?
        .ok_or("source graph declaration absent")?;
    let mut geometry = Vec::new();
    for (mesh, m) in glb.document()["meshes"]
        .as_array()
        .ok_or("meshes missing")?
        .iter()
        .enumerate()
    {
        for primitive in 0..m["primitives"]
            .as_array()
            .ok_or("primitives missing")?
            .len()
        {
            let decoded = read_source_graph_primitive_geometry(&glb, mesh, primitive)?;
            geometry.push(serde_json::json!({"mesh":mesh,"primitive":primitive,
                "vertices":decoded.positions.len(),"triangles":decoded.indices.len()/3,
                "material":decoded.source.material_index}));
        }
    }
    let materials: Vec<_>=glb.materials.iter().map(|(index,c)|{
        let scalars=c.read_scalar_parameters(&glb.views).map_err(|e|format!("{e:?}"))?;
        Ok::<_,String>(serde_json::json!({"material":index,"schema_version":c.schema_version,
            "authored_textures":c.textures.len(),"scene_textures":c.scene_textures,
            "total_texture_bindings":c.texture_binding_count(),
            "native_mips":c.textures.iter().filter_map(|t|t.imported_storage.as_ref()).map(|t|t.mips.len()).sum::<usize>(),
            "uniform_bytes":scalars.as_ref().map(|s|s.little_endian_uniform_bytes().len()),
            "binary_word_lanes":c.scalar_parameters.as_ref().map(|s|&s.word_lanes)}))
    }).collect::<Result<_,_>>()?;
    let output = serde_json::json!({"schema":"forge.source-graph.carrier-reopen","version":1,
        "carrier_sha256":expected,"geometry":geometry,"materials":materials,
        "renderer_registration_executed":false,"GPU_executed":false,"Studio_qualified":false});
    File::create_new(&args[2])?.write_all(&serde_json::to_vec_pretty(&output)?)?;
    println!("{}", serde_json::to_string(&output)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn source_graph_verifier_defaults_to_standard_budget() {
        assert_eq!(
            parse_budget(&args(&["model.glb", "sha256", "report.json"])).unwrap(),
            SourceGraphGlbReadBudget::Standard
        );
    }

    #[test]
    fn source_graph_verifier_requires_the_explicit_large_desktop_flag() {
        assert_eq!(
            parse_budget(&args(&[
                "model.glb",
                "sha256",
                "report.json",
                "--large-desktop"
            ]))
            .unwrap(),
            SourceGraphGlbReadBudget::LargeDesktop
        );
        assert!(parse_budget(&args(&["model.glb", "sha256", "report.json", "--large"])).is_err());
        assert!(
            parse_budget(&args(&[
                "model.glb",
                "sha256",
                "report.json",
                "--large-desktop",
                "extra"
            ]))
            .is_err()
        );
    }
}
