//! Read-only diagnostic probe for a governed Asset Vault.
//! Opens the same native library the Studio uses; never writes to the Vault.
use forge_studio_frontend::{
    asset_library_native::Library,
    asset_library_protocol::{LibraryQuery, LibraryRequest, LibraryResponse},
};

fn search(library: &mut Library, text: &str) -> Result<serde_json::Value, String> {
    let LibraryResponse::Page { page } = library.execute(LibraryRequest::Search {
        query: LibraryQuery {
            text: text.to_owned(),
            limit: 48,
            ..LibraryQuery::default()
        },
    })?
    else {
        return Err("Library page absent".into());
    };
    let ids: Vec<String> = page.assets.iter().map(|asset| asset.id.clone()).collect();
    let mut details_ok = 0_usize;
    let mut details_errors = Vec::new();
    for id in &ids {
        match library.execute(LibraryRequest::Details {
            id: id.clone(),
            revision: page.revision.clone(),
        }) {
            Ok(_) => details_ok += 1,
            Err(error) => details_errors.push(format!("{id}: {error}")),
        }
    }
    Ok(serde_json::json!({
        "query": text,
        "revision": page.revision,
        "total_assets": page.total_assets,
        "matched_assets": page.matched_assets,
        "returned": page.assets.len(),
        "ids": ids,
        "details_ok": details_ok,
        "details_errors": details_errors,
    }))
}

fn details(library: &mut Library, id: &str) -> Result<serde_json::Value, String> {
    let LibraryResponse::Page { page } = library.execute(LibraryRequest::Search {
        query: LibraryQuery::default(),
    })?
    else {
        return Err("Library page absent".into());
    };
    match library.execute(LibraryRequest::Details {
        id: id.to_owned(),
        revision: page.revision,
    }) {
        Ok(LibraryResponse::Details { detail }) => Ok(serde_json::json!({
            "id": id,
            "ok": true,
            "availability": detail.card.availability,
            "model_path": detail.model_path,
            "source_path": detail.source_path,
            "preview_path": detail.preview_path,
        })),
        Ok(_) => Ok(serde_json::json!({"id": id, "ok": false, "error": "unexpected response"})),
        Err(error) => Ok(serde_json::json!({"id": id, "ok": false, "error": error})),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "The probe exercises the library from setup through report generation in one run."
)]
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err("usage: library_probe <vault> search <text> | details <id> | batch-search <json> | batch-details <json>".into());
    }
    if args[1] == "hybrid-search" {
        return hybrid_search(&args);
    }
    let mut library = Library::new(std::path::Path::new(&args[0]))?;
    match args[1].as_str() {
        "search" => {
            let text = args.get(2).cloned().unwrap_or_default();
            println!("{}", search(&mut library, &text)?);
        }
        "details" => {
            let id = args.get(2).ok_or("details requires an id")?;
            println!("{}", details(&mut library, id)?);
        }
        "batch-search" => {
            let raw = std::fs::read_to_string(args.get(2).ok_or("batch file required")?)
                .map_err(|e| e.to_string())?;
            let queries: Vec<String> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut rows = Vec::new();
            for query in queries {
                rows.push(search(&mut library, &query)?);
            }
            println!("{}", serde_json::Value::Array(rows));
        }
        "batch-thumbnails" => {
            let raw = std::fs::read_to_string(args.get(2).ok_or("batch file required")?)
                .map_err(|e| e.to_string())?;
            let ids: Vec<String> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let LibraryResponse::Page { page } = library.execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })?
            else {
                return Err("Library page absent".into());
            };
            let mut rows = Vec::new();
            for id in ids {
                match library.execute(LibraryRequest::Thumbnail {
                    id: id.clone(),
                    revision: page.revision.clone(),
                }) {
                    Ok(LibraryResponse::Thumbnail { bytes }) => rows.push(serde_json::json!({
                        "id": id, "ok": true, "bytes": bytes.len()
                    })),
                    Ok(_) => rows.push(
                        serde_json::json!({"id": id, "ok": false, "error": "unexpected response"}),
                    ),
                    Err(error) => {
                        rows.push(serde_json::json!({"id": id, "ok": false, "error": error}));
                    }
                }
            }
            println!("{}", serde_json::Value::Array(rows));
        }
        "batch-models" => {
            let raw = std::fs::read_to_string(args.get(2).ok_or("batch file required")?)
                .map_err(|e| e.to_string())?;
            let ids: Vec<String> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let LibraryResponse::Page { page } = library.execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })?
            else {
                return Err("Library page absent".into());
            };
            let mut rows = Vec::new();
            for id in ids {
                match library.execute(LibraryRequest::Model {
                    id: id.clone(),
                    revision: page.revision.clone(),
                }) {
                    Ok(LibraryResponse::Model { model }) => rows.push(serde_json::json!({
                        "id": id,
                        "ok": true,
                        "bytes": model.bytes.len(),
                        "sha256": model.sha256.to_string(),
                        "glb": model.bytes.starts_with(b"glTF"),
                    })),
                    Ok(_) => rows.push(
                        serde_json::json!({"id": id, "ok": false, "error": "unexpected response"}),
                    ),
                    Err(error) => {
                        rows.push(serde_json::json!({"id": id, "ok": false, "error": error}));
                    }
                }
            }
            println!("{}", serde_json::Value::Array(rows));
        }
        "physics" => {
            let id = args.get(2).ok_or("physics requires an id")?;
            let revision = args.get(3).ok_or("physics requires a revision")?;
            let carrier = forge_core::ContentHash::parse(
                args.get(4).ok_or("physics requires carrier sha256")?,
            )
            .map_err(|e| e.to_string())?;
            let manifest = forge_core::ContentHash::parse(
                args.get(5).ok_or("physics requires manifest sha256")?,
            )
            .map_err(|e| e.to_string())?;
            match library.read_physics_package(
                forge_studio_frontend::asset_library_protocol::LibraryPhysicsRequest {
                    schema_version: 1,
                    id: id.clone(),
                    revision: revision.clone(),
                    carrier_sha256: carrier,
                    manifest_sha256: manifest,
                },
            ) {
                Ok(wire) => println!(
                    "{}",
                    serde_json::json!({"id": id, "bytes": wire.len(), "ok": true})
                ),
                Err(error) => {
                    println!(
                        "{}",
                        serde_json::json!({"id": id, "ok": false, "error": error})
                    );
                }
            }
        }
        "batch-details" => {
            let raw = std::fs::read_to_string(args.get(2).ok_or("batch file required")?)
                .map_err(|e| e.to_string())?;
            let ids: Vec<String> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut rows = Vec::new();
            for id in ids {
                rows.push(details(&mut library, &id)?);
            }
            println!("{}", serde_json::Value::Array(rows));
        }
        other => return Err(format!("unknown mode {other}")),
    }
    Ok(())
}

fn hybrid_search(args: &[String]) -> Result<(), String> {
    use forge_studio_frontend::asset_library_protocol::SearchCoverage;
    let [root, _, previous, cache, pack, queries] = args else {
        return Err(
            "usage: library_probe VAULT hybrid-search PREVIOUS_VAULT CACHE PACK QUERIES_JSON"
                .into(),
        );
    };
    let mut library =
        Library::with_previous_root(std::path::Path::new(root), Some(previous.into()))?;
    library.enable_semantic_search(std::path::Path::new(cache));
    let queries: Vec<String> =
        serde_json::from_slice(&std::fs::read(queries).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
    let wait = std::env::var("FORGE_ASSET_INDEX_WAIT_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .map_or(90, |seconds| seconds.clamp(1, 14_400));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    for text in queries {
        loop {
            let LibraryResponse::Page { page } = library.execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: text.clone(),
                    pack: pack.clone(),
                    limit: 12,
                    ..LibraryQuery::default()
                },
            })?
            else {
                return Err("Library page absent".into());
            };
            if page.search_coverage == Some(SearchCoverage::Hybrid) {
                let ids: Vec<_> = page.assets.iter().map(|card| &card.id).collect();
                let names: Vec<_> = page.assets.iter().map(|card| &card.name).collect();
                println!(
                    "{}",
                    serde_json::json!({
                        "query": text, "matched": page.matched_assets, "names": names, "ids": ids,
                        "total": page.total_assets, "revision": page.revision, "coverage": "hybrid",
                    })
                );
                break;
            }
            if page.search_coverage.is_none() || std::time::Instant::now() >= deadline {
                return Err(format!(
                    "Hybrid search unavailable ({:?})",
                    page.search_coverage
                ));
            }
            std::thread::sleep(std::time::Duration::from_secs(if pack.is_empty() {
                8
            } else {
                1
            }));
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
