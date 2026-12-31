//! Windows child process. The Studio owns the project and the native window frame.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
include!("N2/main.rs");

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("Le composant Vulkan du Studio requiert Windows.");
    std::process::ExitCode::FAILURE
}
