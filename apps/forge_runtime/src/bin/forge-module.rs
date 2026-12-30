//! Native entry point for any admitted Forge module.

#[cfg_attr(
    feature = "qualification",
    expect(
        clippy::too_many_lines,
        reason = "The executable dispatches native and qualification entry points in their precedence order."
    )
)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--preview-interface")
    {
        return forge_runtime::module_game::preview_interface();
    }
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--coop-zone-worker") {
        return forge_runtime::module_game::run_cooperative_zone_worker(args);
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--verify-solo-roundtrip")
    {
        println!("{}", forge_delivery::manifest::SOLO_ROUNDTRIP_RUNTIME_PROBE);
        return Ok(());
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--verify-solo-passages")
    {
        println!(
            "{}",
            forge_delivery::manifest::SOLO_PASSAGE_RUNTIME_CONTRACT
        );
        return Ok(());
    }
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--verify-local-cooperative"))
    {
        println!("{}", forge_delivery::manifest::COOPERATIVE_RUNTIME_CONTRACT);
        return Ok(());
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--verify-cooperative-capacity")
    {
        println!(
            "{}",
            forge_delivery::manifest::COOPERATIVE_CAPACITY_CONTRACT
        );
        return Ok(());
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--verify-cooperative-passages")
    {
        println!(
            "{}",
            forge_delivery::manifest::COOPERATIVE_PASSAGE_RUNTIME_CONTRACT
        );
        return Ok(());
    }
    if let Some(mode) = std::env::var_os("FORGE_COOPERATIVE_ROLE") {
        let config = std::env::var_os("FORGE_COOPERATIVE_CONFIG")
            .ok_or("Cooperative configuration path required")?;
        if mode != "server" && mode != "client" {
            return Err("Unknown cooperative role".into());
        }
        return forge_runtime::module_game::run_cooperative(
            mode == "server",
            config,
            std::env::args_os().skip(1),
        );
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--solo-zone-worker")
    {
        return forge_runtime::module_game::run_solo_zone_worker(args);
    }
    #[cfg(feature = "qualification")]
    {
        let mut args = std::env::args_os().skip(1);
        if let Some(mode) = args.next()
            && (mode == "--coop-server" || mode == "--coop-client")
        {
            let config = args
                .next()
                .ok_or("Cooperative configuration path required")?;
            return forge_runtime::module_game::run_cooperative(
                mode == "--coop-server",
                config,
                args,
            );
        }
    }
    #[cfg(feature = "qualification")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--check-server-module")
    {
        return forge_runtime::module_game::check_server_module(std::env::args_os().skip(2));
    }
    #[cfg(feature = "qualification")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--qualify-module-water")
    {
        return forge_runtime::module_game::run_water_qualification(
            std::iter::once(std::ffi::OsString::from("--module"))
                .chain(std::env::args_os().skip(2)),
        );
    }
    #[cfg(feature = "qualification")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--qualify-module-source-graph")
    {
        return forge_runtime::module_game::run_source_graph_qualification(
            std::iter::once(std::ffi::OsString::from("--module"))
                .chain(std::env::args_os().skip(2)),
        );
    }
    forge_runtime::module_game::run(std::env::args_os().skip(1))
}
