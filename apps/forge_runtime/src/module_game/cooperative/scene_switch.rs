//! The installed client keeps its process identity while each area owns a renderer.
use super::{Identity, LIMIT, identity};
use crate::module_game::PreparedModuleStart;
use std::{
    error::Error,
    ffi::OsString,
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

const DESTINATION: &[u8] = b"FORGE_COOP_DESTINATION ";

#[derive(Clone, Default)]
pub(in crate::module_game) struct Destination(Arc<Mutex<Option<Identity>>>);

impl Destination {
    pub(super) fn select(&self, destination: Identity) {
        *self.0.lock().expect("cooperative destination") = Some(destination);
    }

    pub(in crate::module_game) fn report(self) -> Result<(), Box<dyn Error>> {
        if let Some(destination) = *self.0.lock().expect("cooperative destination") {
            let mut output = io::stdout().lock();
            output.write_all(DESTINATION)?;
            serde_json::to_writer(&mut output, &destination)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
        Ok(())
    }
}

pub(in crate::module_game) fn exit_with_parent() -> io::Result<()> {
    std::thread::Builder::new()
        .name("forge-coop-scene-owner".into())
        .spawn(|| {
            // Only the supervising client owns the other end. On a forced stop,
            // closing the pipe also closes the scene and its connection.
            let _ = io::stdin().read(&mut [0u8]);
            std::process::exit(1);
        })?;
    Ok(())
}

pub(in crate::module_game) fn run(
    config: &Path,
    arguments: &[OsString],
    admitted: PreparedModuleStart,
) -> Result<(), Box<dyn Error>> {
    let mut current = identity(&admitted.loaded)?;
    let zones = admitted.loaded.manifest.zones;
    let executable = std::env::current_exe()?;
    let mut arguments = arguments.to_vec();
    loop {
        let mut child = Command::new(&executable)
            .arg("--coop-zone-worker")
            .arg(config)
            .args(&arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        #[cfg(feature = "qualification")]
        println!("FORGE_COOP_AREA_LOADING {} {}", current.area, child.id());
        let parent_presence = child.stdin.take().expect("piped scene lifetime");
        let output = child.stdout.take().expect("piped scene output");
        let destination = read_destination(BufReader::new(output), &mut io::stdout());
        let status = child.wait()?;
        drop(parent_presence);
        if !status.success() {
            return Err(format!("La carte coopérative s’est fermée ({status}).").into());
        }
        let Some(destination) = destination? else {
            return Ok(());
        };
        let zone = zones
            .iter()
            .find(|zone| {
                destination.manifest == current.manifest
                    && destination.area != current.area
                    && zone.area_id == destination.area
                    && zone.head_hash == destination.head
            })
            .ok_or("La destination ne correspond pas au module installé.")?;
        for pair in arguments.chunks_exact_mut(2) {
            let replacement = if pair[0] == "--zone" {
                Some(zone.area_id.to_string())
            } else if pair[0] == "--expected-head" {
                Some(zone.head_hash.to_string())
            } else if pair[0] == "--expected-archive-sha256" {
                Some(zone.archive_sha256.to_string())
            } else {
                None
            };
            if let Some(value) = replacement {
                pair[1] = value.into();
            }
        }
        current = destination;
    }
}

fn read_destination(
    mut input: impl BufRead,
    diagnostics: &mut impl Write,
) -> Result<Option<Identity>, Box<dyn Error>> {
    let mut line = Vec::new();
    let mut destination = None;
    while input.read_until(b'\n', &mut line)? != 0 {
        if let Some(frame) = line.strip_prefix(DESTINATION) {
            if frame.len() >= LIMIT || destination.is_some() {
                return Err(
                    "Le chargement de la destination a produit une réponse invalide.".into(),
                );
            }
            destination = Some(serde_json::from_slice(frame)?);
        } else {
            diagnostics.write_all(&line)?;
        }
        line.clear();
    }
    Ok(destination)
}
