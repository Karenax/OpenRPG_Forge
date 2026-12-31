fn main() {
    // The historical native renderer is composed of cumulative editing layers.
    // Enable those switches only for the Windows viewport build.
    if cfg!(feature = "vulkan") && std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        for layer in [
            "edit", "catalog", "atelier", "scene", "batch", "land", "works", "curves",
            "simulation", "flood", "current", "swim", "dry", "detour", "studio24",
        ] {
            println!("cargo:rustc-check-cfg=cfg({layer})");
            println!("cargo:rustc-cfg={layer}");
        }
    }
    #[cfg(feature = "desktop")]
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        let app_manifest = tauri_build::AppManifest::new().commands(&[
            "execute_studio_command",
            "read_module_resources",
            "execute_assistant",
            "manage_assistant_profiles",
            "execute_mcp",
            "search_assistant_assets",
            "execute_asset_import",
            "import_module_package",
            "export_module",
            "export_game",
            "preview_interface",
            "cancel_export",
            "run_aurora_gameplay",
            "read_asset_library",
            "read_asset_model",
            "read_asset_physics",
            "read_asset_particles",
            "edit_vulkan",
            "launch_native_game",
            "launch_exported_module",
            "native_game_running",
            "native_game_diagnostics",
        ]);
        let attributes = tauri_build::Attributes::new().app_manifest(app_manifest);
        tauri_build::try_build(attributes)
            .unwrap_or_else(|error| panic!("failed to build the bounded Studio ACL: {error:#}"));
        return;
    }

    // Only the desktop build reads additional input files through tauri-build.
    println!("cargo:rerun-if-changed=build.rs");
}
