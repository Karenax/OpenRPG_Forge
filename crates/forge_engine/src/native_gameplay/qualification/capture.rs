//! A scenario may own one pending PNG. Keep the final name invisible until
//! encoding succeeds and the scenario is still waiting for that exact step.
use bevy::{
    prelude::*,
    render::view::screenshot::ScreenshotCaptured,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Export(Option<Task<Result<Staged, String>>>);

struct Staged {
    directory: PathBuf,
}

impl Staged {
    fn file(&self) -> PathBuf {
        self.directory.join("frame.png")
    }

    fn encode(image: Image, destination: &Path) -> Result<Self, String> {
        let start = std::time::Instant::now();
        let pixels = image
            .try_into_dynamic()
            .map_err(|e| e.to_string())?
            .to_rgb8();
        let directory = destination.with_extension(format!("{}.pending", std::process::id()));
        fs::create_dir(&directory).map_err(|e| format!("Cannot stage scenario capture: {e}"))?;
        let staged = Self { directory };
        let file = staged.file();
        pixels
            .save(&file)
            .map_err(|e| format!("Cannot encode scenario capture: {e}"))?;
        let mut header = [0; 32];
        fs::File::open(&file)
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|e| format!("Cannot read scenario capture: {e}"))?;
        if !header.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Native screenshot export is invalid".into());
        }
        tracing::debug!(target: "forge::capture", elapsed_ms = start.elapsed().as_secs_f64()*1000., "encoded scenario PNG");
        Ok(staged)
    }

    fn publish(self, destination: &Path) -> Result<(), String> {
        if destination.exists() {
            return Err("Scenario capture already exists".into());
        }
        fs::rename(self.file(), destination)
            .map_err(|e| format!("Cannot publish scenario capture: {e}"))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.file());
        let _ = fs::remove_dir(&self.directory);
    }
}

impl Export {
    pub(super) fn receive(
        path: PathBuf,
    ) -> impl Fn(On<ScreenshotCaptured>, ResMut<super::Scenario>) {
        move |event, mut scenario| {
            if scenario.finished || scenario.capture.0.is_some() {
                return;
            }
            let image = event.image.clone();
            let destination = path.clone();
            scenario.capture.0 = Some(
                AsyncComputeTaskPool::get()
                    .spawn(async move { Staged::encode(image, &destination) }),
            );
        }
    }

    pub(super) fn poll(&mut self, destination: &Path) -> Result<bool, String> {
        let Some(result) = self.0.as_mut().and_then(check_ready) else {
            return Ok(false);
        };
        self.0 = None;
        result?.publish(destination)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_completed_capture_is_published() {
        let root = std::env::temp_dir().join(format!("forge-capture-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("view.png");
        let encode = || Staged::encode(Image::default(), &path).unwrap();
        drop(encode());
        assert!(!path.exists());
        let pending = encode();
        assert!(!path.exists());
        pending.publish(&path).unwrap();
        let expected = fs::read(&path).unwrap();
        assert!(expected.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(encode().publish(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), expected);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
