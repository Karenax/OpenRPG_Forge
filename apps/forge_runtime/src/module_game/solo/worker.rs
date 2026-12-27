//! Winit permits one event loop per process. The installed game waits for
//! scene A to close, then owns a single fresh renderer for B. Reuse the exact
//! launcher arguments: the child discovers its zone only in the locked save.
use forge_core::ContentHash;
use std::{
    error::Error,
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(in crate::module_game) const NEXT_MARKER: &str = "FORGE_SOLO_NEXT_V2:";

const ARRIVAL_ERROR: &str =
    "Impossible d’afficher la destination. Reprenez la sauvegarde depuis le lanceur.";

pub(in crate::module_game) fn receive() -> io::Result<ContentHash> {
    let revision = read_revision(io::stdin().lock())?;
    std::thread::Builder::new()
        .name("forge-solo-scene-owner".into())
        .spawn(|| {
            // The parent's only remaining byte stream is its lifetime signal.
            // Closing the parent must not strand a second independently writable game.
            let _ = io::stdin().read(&mut [0]);
            std::process::exit(1);
        })?;
    Ok(revision)
}

fn read_revision(mut input: impl Read) -> io::Result<ContentHash> {
    let mut bytes = [0; 64];
    input.read_exact(&mut bytes)?;
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|hash| *hash != ContentHash::from_bytes([0; 32]))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Révision de passage invalide."))
}

fn arrival_report(original: &Path) -> Result<PathBuf, String> {
    let parent = original
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or(ARRIVAL_ERROR)?;
    let directory = parent.join("solo-arrival");
    forge_delivery::manifest::safe_chain(&directory)?;
    // ReportSink opens its create_new file during preparation, before the
    // scene's own evidence adapter has had a chance to create the directory.
    std::fs::create_dir(&directory).map_err(|error| format!("{ARRIVAL_ERROR} ({error})"))?;
    Ok(directory.join("game-report.json"))
}

pub(in crate::module_game) fn run(
    args: &[OsString],
    revision: ContentHash,
) -> Result<(), Box<dyn Error>> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("--solo-zone-worker")
        .args(args)
        .stdin(Stdio::piped());
    // Reports and native observations are create_new, including the fixed
    // module-runtime-report.json resident in the report's parent directory.
    if let Some(report) = std::env::var_os("FORGE_GAME_REPORT_PATH") {
        command.env(
            "FORGE_GAME_REPORT_PATH",
            arrival_report(Path::new(&report))?,
        );
    }
    if let Some(observations) = std::env::var_os("FORGE_GAME_OBSERVATIONS") {
        let mut path = observations;
        path.push(".solo-arrival");
        command.env("FORGE_GAME_OBSERVATIONS", path);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("{ARRIVAL_ERROR} ({error})"))?;
    let Some(mut owner) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ARRIVAL_ERROR.into());
    };
    if let Err(error) = owner.write_all(revision.to_string().as_bytes()) {
        drop(owner);
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("{ARRIVAL_ERROR} ({error})").into());
    }
    let result = child.wait();
    drop(owner);
    match result {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{ARRIVAL_ERROR} ({status})").into()),
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(format!("{ARRIVAL_ERROR} ({error})").into())
        }
    }
}

/// The original process remains the coordinator: exactly one scene worker runs
/// at a time, and each validated hand-off replaces it instead of nesting workers.
pub(in crate::module_game) fn run_roundtrip(
    args: &[OsString],
    mut revision: ContentHash,
) -> Result<(), Box<dyn Error>> {
    for index in 0_u32..64 {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg("--solo-zone-worker")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if std::env::var_os("FORGE_NATIVE_GAMEPLAY_SCENARIO_PATH").is_some() {
            command.env(
                "FORGE_NATIVE_GAMEPLAY_SCENARIO_LEG",
                (index + 1).to_string(),
            );
        }
        if let Some(report) = std::env::var_os("FORGE_GAME_REPORT_PATH") {
            let original = Path::new(&report);
            let parent = original
                .parent()
                .filter(|path| path.is_absolute())
                .ok_or(ARRIVAL_ERROR)?;
            let directory = parent.join(format!("solo-arrival-{index}"));
            forge_delivery::manifest::safe_chain(&directory)?;
            std::fs::create_dir(&directory)?;
            command.env("FORGE_GAME_REPORT_PATH", directory.join("game-report.json"));
        }
        if let Some(observations) = std::env::var_os("FORGE_GAME_OBSERVATIONS") {
            let mut path = observations;
            path.push(format!(".solo-arrival-{index}"));
            command.env("FORGE_GAME_OBSERVATIONS", path);
        }
        let mut child = command.spawn()?;
        let result = (|| -> Result<Option<ContentHash>, Box<dyn Error>> {
            let mut owner = child.stdin.take().ok_or(ARRIVAL_ERROR)?;
            owner.write_all(revision.to_string().as_bytes())?;
            owner.flush()?;
            let mut output = child.stdout.take().ok_or(ARRIVAL_ERROR)?;
            let mut tail = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                let count = output.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                io::stdout().write_all(&buffer[..count])?;
                tail.extend_from_slice(&buffer[..count]);
                if tail.len() > 256 {
                    tail.drain(..tail.len() - 256);
                }
            }
            let status = child.wait()?;
            drop(owner);
            if !status.success() {
                return Err(format!("{ARRIVAL_ERROR} ({status})").into());
            }
            next_revision(&tail).map_err(Into::into)
        })();
        match result {
            Ok(Some(next)) => revision = next,
            Ok(None) => return Ok(()),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    }
    Err("La limite de passages de cette partie est atteinte. Reprenez depuis le lanceur.".into())
}

fn next_revision(tail: &[u8]) -> Result<Option<ContentHash>, String> {
    let line = tail
        .rsplit(|byte| *byte == b'\n')
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let Some(value) = line.strip_prefix(NEXT_MARKER.as_bytes()) else {
        return Ok(None);
    };
    let text = std::str::from_utf8(value).map_err(|_| ARRIVAL_ERROR)?;
    let hash: ContentHash = text.parse().map_err(|_| ARRIVAL_ERROR)?;
    if hash == ContentHash::from_bytes([0; 32]) {
        return Err(ARRIVAL_ERROR.into());
    }
    Ok(Some(hash))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrival_preserves_the_original_scene_reports() {
        let fixture = crate::module_game::installed_fixture::Fixture::new();
        let original = fixture.root.join("game-report.json");
        std::fs::write(&original, b"entry report").unwrap();
        let next = arrival_report(&original).unwrap();
        assert!(next.parent().unwrap().is_dir());
        std::fs::File::create_new(next).unwrap();
        assert_eq!(std::fs::read(&original).unwrap(), b"entry report");
        assert!(arrival_report(&original).is_err());
        assert!(arrival_report(Path::new("relative.json")).is_err());
    }

    #[test]
    fn only_a_full_nonzero_revision_can_start_a_resident() {
        let hash = forge_core::bytes_sha256(b"committed solo slot");
        let text = hash.to_string();
        let mut frame = text.as_bytes().to_vec();
        frame.push(7);
        let mut pipe = frame.as_slice();
        assert_eq!(read_revision(&mut pipe).unwrap(), hash);
        assert_eq!(pipe, [7]);
        assert!(read_revision(&text.as_bytes()[..63]).is_err());
        assert!(read_revision([b'0'; 64].as_slice()).is_err());
        assert!(read_revision([b'!'; 64].as_slice()).is_err());
    }
    #[test]
    fn roundtrip_handoff_accepts_only_a_complete_nonzero_final_revision() {
        let hash = forge_core::bytes_sha256(b"roundtrip checkpoint");
        let frame = format!("ordinary log\n{NEXT_MARKER}{hash}\n");
        assert_eq!(next_revision(frame.as_bytes()).unwrap(), Some(hash));
        assert_eq!(next_revision(b"ordinary log\n").unwrap(), None);
        assert_eq!(
            next_revision(format!("prefix{NEXT_MARKER}{hash}\n").as_bytes()).unwrap(),
            None
        );
        assert!(next_revision(format!("{NEXT_MARKER}short\n").as_bytes()).is_err());
        assert!(next_revision(format!("{NEXT_MARKER}{}\n", "0".repeat(64)).as_bytes()).is_err());
    }
}
