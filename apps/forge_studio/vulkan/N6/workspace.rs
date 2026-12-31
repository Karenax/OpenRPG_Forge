//! N6. Camera controls and local preferences never mutate the zone.
use super::*;
use forge_core::{ContentHash, document_store::DocumentStore};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Navigation {
    pub distance: f32,
    velocity: Vec3,
    requested: Option<(Vec3, f32)>,
}
impl Navigation {
    pub fn new(distance: f32) -> Self {
        Self {
            distance,
            velocity: Vec3::ZERO,
            requested: None,
        }
    }
}
impl Orbit {
    pub(crate) fn frame(&mut self, center: Vec3, radius: f32) {
        // Hierarchy commands arrive in Last, after camera propagation. Apply the
        // new pivot at the next Update, before feedback clears the dirty flag.
        self.navigation.requested = Some((center, radius));
    }
    fn apply_frame(&mut self, center: Vec3, radius: f32) {
        let s = self.shots[self.selected];
        self.offset = center - s.focus;
        self.zoom = 1.;
        self.navigation =
            Navigation::new((radius * 1.28 / (s.fov * 0.5).sin()).clamp(0.7, s.far * 0.88));
        self.dirty = true;
    }
    fn rotate_view(&mut self, dx: f32, dy: f32, look: bool) {
        let eye = self.pose().translation;
        self.yaw = (self.yaw - dx * 0.005).rem_euclid(std::f32::consts::TAU);
        self.tilt = (self.tilt + dy * 0.005).clamp(-1.56, 1.56);
        if look {
            self.offset += eye - self.pose().translation;
        }
    }
    pub(super) fn navigate(&mut self, s: &str) -> bool {
        let mut words = s.split_whitespace();
        let kind = words.next();
        let mut number = || {
            words
                .next()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or_default()
                .clamp(-500., 500.)
        };
        match kind {
            Some("fly6") => {
                let direction = Vec3::new(number(), number(), number()).normalize_or_zero();
                self.navigation.velocity = direction * number().clamp(0., 120.);
                return true;
            }
            Some("look6" | "drag") => self.rotate_view(number(), number(), kind == Some("look6")),
            Some("pan") => {
                let pose = self.pose();
                let delta = pose.right().as_vec3() * -number() + pose.up().as_vec3() * number();
                self.offset += delta * self.navigation.distance * 0.001;
            }
            Some("zoom") => {
                let s = self.shots[self.selected];
                self.navigation.distance = (self.navigation.distance
                    * 1.12f32.powf(number().clamp(-3., 3.)))
                .clamp((s.near * 2.).max(0.35), s.far * 0.9);
            }
            Some("face6") => {
                self.yaw = number().to_radians();
                self.tilt = number().clamp(-89.5, 89.5).to_radians();
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }
    pub(super) fn fly(&mut self, dt: f32) {
        if let Some((center, radius)) = self.navigation.requested.take() {
            self.apply_frame(center, radius);
        }
        let v = self.navigation.velocity;
        if v == Vec3::ZERO {
            return;
        }
        let pose = self.pose();
        self.offset +=
            (pose.right().as_vec3() * v.x + Vec3::Y * v.y + pose.forward().as_vec3() * v.z)
                * dt.min(0.1);
        self.dirty = true;
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    version: u8,
    left: u16,
    right: u16,
    shelf: u16,
    speed: u8,
    folded: bool,
    inspector: bool,
    keys: BTreeMap<String, String>,
}
impl Layout {
    fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || !(214..=510).contains(&self.left)
            || !(282..=540).contains(&self.right)
            || !(205..=520).contains(&self.shelf)
            || !(1..=30).contains(&self.speed)
        {
            return Err("Dimensions ou vitesse hors limites.".into());
        }
        let mut assigned = BTreeSet::new();
        for (action, key) in &self.keys {
            if action.is_empty()
                || action.len() > 32
                || !action.bytes().all(|v| v.is_ascii_alphanumeric())
                || key.is_empty()
                || key.len() > 32
                || key.chars().any(char::is_control)
                || !assigned.insert((action.starts_with("fly"), key))
            {
                return Err("Vérifiez les touches en double dans les raccourcis.".into());
            }
        }
        Ok(())
    }
}
pub(super) struct Preferences {
    store: DocumentStore,
    hash: Option<ContentHash>,
}
impl Preferences {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        let store = DocumentStore::open(&path).map_err(|e| e.to_string())?;
        Ok(Self { store, hash: None })
    }
    fn read(&mut self) -> Result<Option<Layout>, String> {
        let doc = self.store.load().map_err(|e| e.to_string())?;
        self.hash = doc.as_ref().map(|d| d.hash);
        let Some(doc) = doc else { return Ok(None) };
        let layout: Layout = serde_json::from_slice(&doc.bytes)
            .map_err(|_| "Préférences illisibles. Rétablissez les réglages par défaut.")?;
        layout.validate()?;
        Ok(Some(layout))
    }
    fn write(&mut self, json: &str) -> Result<(), String> {
        let layout: Layout =
            serde_json::from_str(json).map_err(|_| "Préférences non reconnues.")?;
        layout.validate()?;
        let bytes = serde_json::to_vec(&layout).map_err(|e| e.to_string())?;
        self.hash = Some(
            self.store
                .save(self.hash, &bytes)
                .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
}
impl Tools {
    pub(super) fn preference_message(&mut self, msg: &str) -> bevy::prelude::Result<bool> {
        let result = if msg == "prefs6" {
            self.prefs
                .read()
                .map(|data| format!("restore6({})", serde_json::json!(data)))
        } else if let Some(payload) = msg.strip_prefix("prefs6 ") {
            self.prefs.write(payload).map(|_| "saved6()".to_owned())
        } else if let Some(error) = msg.strip_prefix("check6fail ")
            && self.check
        {
            return Err(error.to_owned().into());
        } else {
            return Ok(false);
        };
        let js = match result {
            Ok(s) => s,
            Err(e) if self.check => return Err(e.into()),
            Err(e) => format!("prefError6({})", serde_json::json!(e)),
        };
        if let Some(web) = &self.browser {
            web.evaluate_script(&js)?
        }
        Ok(true)
    }
}
