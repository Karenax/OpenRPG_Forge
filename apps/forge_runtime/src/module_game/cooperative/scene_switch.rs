//! The installed client keeps its process identity while each area owns a renderer.
use super::{Identity, LIMIT, MAX_CONFIG_BYTES, identity, read_config_bytes};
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

pub(in crate::module_game) fn receive_config() -> io::Result<Vec<u8>> {
    let config = read_scene_config(io::stdin().lock())?;
    std::thread::Builder::new()
        .name("forge-coop-scene-owner".into())
        .spawn(|| {
            // Only the supervising client owns the other end. On a forced stop,
            // closing the pipe also closes the scene and its connection.
            let _ = io::stdin().read(&mut [0u8]);
            std::process::exit(1);
        })?;
    Ok(config)
}

fn read_scene_config(mut input: impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0; 2];
    input.read_exact(&mut length)?;
    let length = usize::from(u16::from_le_bytes(length));
    if length > MAX_CONFIG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Cooperative configuration exceeds limit",
        ));
    }
    let mut config = vec![0; length];
    input.read_exact(&mut config)?;
    Ok(config)
}

pub(in crate::module_game) fn run(
    config: &Path,
    arguments: &[OsString],
    admitted: PreparedModuleStart,
) -> Result<(), Box<dyn Error>> {
    // The launcher invitation is consumed once. Each scene receives it through
    // the same private pipe that signals the supervisor's lifetime.
    let config = read_config_bytes(config)?;
    let length = u16::try_from(config.len())?.to_le_bytes();
    let mut current = identity(&admitted.loaded)?;
    let zones = admitted.loaded.manifest.zones;
    let executable = std::env::current_exe()?;
    let mut arguments = arguments.to_vec();
    loop {
        let mut child = Command::new(&executable)
            .arg("--coop-zone-worker")
            .args(&arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        #[cfg(feature = "qualification")]
        println!("FORGE_COOP_AREA_LOADING {} {}", current.area, child.id());
        let mut parent_presence = child.stdin.take().expect("piped scene lifetime");
        if let Err(error) = parent_presence
            .write_all(&length)
            .and_then(|()| parent_presence.write_all(&config))
        {
            drop(parent_presence);
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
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
        for pair in arguments.as_chunks_mut::<2>().0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_scene_config_without_consuming_the_lifetime_channel() {
        let payload = br#"{"seat":1}"#;
        let mut frame = u16::try_from(payload.len()).unwrap().to_le_bytes().to_vec();
        frame.extend_from_slice(payload);
        frame.push(7);
        let mut input = frame.as_slice();
        assert_eq!(read_scene_config(&mut input).unwrap(), payload);
        assert_eq!(input, &[7]);
    }

    #[test]
    fn rejects_oversized_and_truncated_scene_configs() {
        let oversized = u16::try_from(MAX_CONFIG_BYTES + 1).unwrap().to_le_bytes();
        assert_eq!(
            read_scene_config(oversized.as_slice()).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
        );
        assert_eq!(
            read_scene_config([2, 0, 7].as_slice()).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof,
        );
    }
}
