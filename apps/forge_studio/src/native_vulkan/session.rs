use super::snapshot;
use crate::with_authoring_host;
use forge_core::ContentHash;
use forge_project::zone_authoring::{MAX_ZONE_HEAD_BYTES, session::ZoneRequest};
use std::collections::VecDeque;
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

struct Surface {
    path: PathBuf,
    token: String,
}
pub(super) fn position(token: &str, rect: [i32; 4]) -> Result<(), String> {
    let lock = OPEN.lock().map_err(|_| "Session indisponible.")?;
    let surface = lock
        .as_ref()
        .filter(|s| s.token == token)
        .ok_or("Session terminée.")?;
    let [x, y, w, h] = rect;
    if [x, y, w, h].iter().any(|v| !(0..=65535).contains(v)) {
        return Err("Dimensions de la carte invalides.".into());
    }
    let tmp = surface.path.with_extension("next");
    fs::write(&tmp, format!("{x} {y} {w} {h}"))
        .and_then(|_| fs::rename(tmp, surface.path.with_extension("bounds")))
        .map_err(|e| e.to_string())
}

static OPEN: Mutex<Option<Surface>> = Mutex::new(None);

pub(super) fn request_return() -> bool {
    let Ok(lock) = OPEN.lock() else {
        return false;
    };
    if let Some(path) = lock.as_ref() {
        let _ = File::create_new(path.path.with_extension("close"));
        return true;
    }
    false
}

struct Exchange(PathBuf, tauri::Webview);
impl Drop for Exchange {
    fn drop(&mut self) {
        let _ = self.1.eval("window.forgeReleaseViewport?.()");
        let Ok(mut open) = OPEN.lock() else { return };
        for ext in [
            "json", "review", "close", "ready", "bounds", "next", "samples",
        ] {
            let _ = fs::remove_file(self.0.with_extension(ext));
        }
        *open = None;
    }
}
fn begin(root: &Path, bytes: &[u8], page: tauri::Webview) -> Result<Exchange, String> {
    let mut open = OPEN.lock().map_err(|_| "Session indisponible.")?;
    if open.is_some() {
        return Err("La vue Vulkan est déjà ouverte.".into());
    }
    let path = root.join(format!(
        "studio-vulkan-{}-{}.json",
        std::process::id(),
        forge_core::bytes_sha256(bytes)
    ));
    if ["review", "close", "ready"]
        .iter()
        .any(|ext| path.with_extension(ext).exists())
    {
        return Err("Une transmission précédente reste en attente.".into());
    }
    let mut file =
        File::create_new(&path).map_err(|e| format!("Préparation de la carte impossible. {e}"))?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let token = NEXT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .to_string();
    *open = Some(Surface {
        path: path.clone(),
        token: token.clone(),
    });
    drop(open);
    let session = Exchange(path, page);
    let result = file.write_all(bytes);
    drop(file);
    result.map_err(|e| e.to_string())?;
    session
        .1
        .eval(include_str!("viewport.js").replace("__SESSION__", &token))
        .map_err(|e| e.to_string())?;
    for _ in 0..100 {
        if session.0.with_extension("bounds").exists() {
            return Ok(session);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("Impossible de situer la carte. WebGPU reste disponible.".into())
}

pub(super) fn run(
    handle: isize,
    expected: ContentHash,
    page: tauri::Webview,
    sequential: bool,
) -> Result<Option<String>, String> {
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("forge-studio-vulkan.exe");
    if !exe.is_file() {
        return Err("Le composant Vulkan est absent. WebGPU reste disponible.".into());
    }
    let root = exe.parent().ok_or("Installation absente.")?;
    let tmp = std::env::temp_dir();
    let mut cmd = Command::new(&exe);
    let home = std::env::var_os("LOCALAPPDATA").ok_or("Profil Windows indisponible.")?;
    let data = std::env::var_os("FORGE_VULKAN_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(home).join("OpenRPG Forge/Studio/Vulkan"));
    let vault = forge_studio_frontend::launch_configuration::asset_vault()?
        .map(|config| config.root)
        .unwrap_or_else(|| {
            if cfg!(debug_assertions) {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../OpenRPG_AssetVault")
            } else {
                root.join("OpenRPG_AssetVault")
            }
        });
    fs::create_dir_all(&data)
        .map_err(|e| format!("Dossier des brouillons Vulkan inaccessible. {e}"))?;
    // WebView2 must not share the Studio profile or its debugger endpoint.
    cmd.env_remove("WEBVIEW2_USER_DATA_FOLDER");
    if let Ok(args) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        cmd.env(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            args.split_whitespace()
                .filter(|s| !s.starts_with("--remote-debugging-"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    #[cfg(windows)]
    if let Some(adapter) = crate::native_webview::test_adapter()? {
        cmd.env("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", adapter);
    }
    cmd.env("OPENRPG_ASSET_VAULT", vault)
        .env("N2_PROFILE", data.join("webview"))
        .env("FORGE_VULKAN_DATA", data)
        .env("FORGE_VULKAN_EMBEDDED", "1");
    let bytes = with_authoring_host(|host| snapshot::capture(host, expected))?;
    let exchange = begin(&tmp, &bytes, page)?;
    *REVIEW.lock().map_err(|_| "Revue indisponible.")? = None;
    // A sampled document references a governed blob, not a local project path.
    let zone = forge_project::zone_authoring::session::ZoneEditSession::from_archive_bytes(&bytes)?;
    let document = zone.head().effective()?.0;
    cmd.env_remove("FORGE_VULKAN_MODULE")
        .env_remove("FORGE_VULKAN_PIN");
    if let Some(source) = &document.sampled_source {
        if let Some((module, pin)) =
            with_authoring_host(|host| host.module_origin_snapshot(expected))?
        {
            let author = forge_studio_frontend::launch_configuration::authoring_root()?
                .ok_or("Espace auteur absent.")?;
            pin.validate().map_err(|e| e.to_string())?;
            let original = author
                .join("module-imports")
                .join(module.to_string())
                .join("original.orpmod");
            if forge_delivery::file_hash(&original)? != pin.package_sha256.to_string() {
                return Err("Le module a changé depuis son import.".into());
            }
            let (_, revision) = forge_delivery::archive::inspect(&original)?;
            let cache = author.join("module-cache");
            let mut directory = cache.join(module.to_string()).join(&revision);
            if !directory.try_exists().map_err(|e| e.to_string())? {
                directory = forge_delivery::module_runtime::load(
                    &original,
                    document.area_id,
                    Some(&cache),
                )?
                .package_root;
            }
            cmd.env("FORGE_VULKAN_MODULE", directory)
                .env("FORGE_VULKAN_PIN", revision);
        }
        let hash = document.content_hash().map_err(|e| e.to_string())?;
        let total = source.byte_length().map_err(|e| e.to_string())?;
        let mut file =
            File::create_new(exchange.0.with_extension("samples")).map_err(|e| e.to_string())?;
        let mut offset = 0;
        while offset < total {
            let chunk = with_authoring_host(|host| host.read_terrain_source(hash, offset))?;
            if chunk.offset != offset
                || chunk.total_bytes != total
                || chunk.source_hash != source.samples_sha256
                || chunk.bytes.is_empty()
                || chunk.bytes.len() > total - offset
            {
                return Err("Le relief importé a changé.".into());
            }
            file.write_all(&chunk.bytes).map_err(|e| e.to_string())?;
            offset += chunk.bytes.len();
        }
    }
    let child = cmd
        .stderr(std::process::Stdio::piped())
        .creation_flags(0x0800_0000)
        .current_dir(root)
        .env_remove(forge_studio_frontend::launch_configuration::ASSET_EMBEDDING_TOKEN_ENV)
        .env_remove("N2_CHECK")
        .env_remove("N24_REOPEN")
        .env(
            "FORGE_VULKAN_PARENT",
            format!("{}:{handle}", std::process::id()),
        )
        .env("FORGE_VULKAN_SNAPSHOT", &exchange.0)
        .env("FORGE_VULKAN_TMP", tmp)
        .spawn()
        .map_err(|e| format!("Lancement impossible. {e}"))?;
    // WebView2 stays mounted. A driver failure cannot take down the editor.
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        eprintln!(
            "Vulkan {} · {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        );
        return Err("La vue Vulkan s’est arrêtée. Vérifiez la carte, le catalogue et le pilote graphique. La carte du Studio est inchangée.".into());
    }
    let path = exchange.0.with_extension("review");
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut data = Vec::new();
    file.take(MAX_ZONE_HEAD_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    let mut steps = snapshot::proposals(&bytes, &data)?;
    let Some(first) = steps.pop_front() else {
        return Ok(None);
    };
    with_authoring_host(|host| snapshot::verify_active(host, &first))?;
    if !sequential {
        if !steps.is_empty() {
            return Err("Rechargez le Studio pour examiner plusieurs retouches. Votre brouillon Vulkan est conservé.".into());
        }
        return serde_json::to_string(&first)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    present(first, steps)
}

struct Review {
    previous: forge_core::CommandId,
    steps: VecDeque<ZoneRequest>,
}

// Only the main WebView can request the next preview. This queue owns no
// document or apply permission and is superseded by a new Vulkan session.
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);

fn present(request: ZoneRequest, steps: VecDeque<ZoneRequest>) -> Result<Option<String>, String> {
    #[derive(serde::Serialize)]
    struct Step<'a> {
        request: &'a ZoneRequest,
        remaining: usize,
    }
    let payload = serde_json::to_string(&Step {
        request: &request,
        remaining: steps.len(),
    })
    .map_err(|e| e.to_string())?;
    *REVIEW.lock().map_err(|_| "Revue indisponible.")? = (!steps.is_empty()).then_some(Review {
        previous: request.command_id,
        steps,
    });
    Ok(Some(payload))
}

pub(super) fn advance(expected: ContentHash, after: &str) -> Result<Option<String>, String> {
    let mut review = {
        let mut slot = REVIEW.lock().map_err(|_| "Revue indisponible.")?;
        if !slot
            .as_ref()
            .is_some_and(|r| r.previous.to_string() == after)
        {
            return Err("Cette revue Vulkan est terminée.".into());
        }
        slot.take().ok_or("Revue absente.")?
    };
    let next = review.steps.pop_front().ok_or("Retouche absente.")?;
    if expected != next.expected_hash {
        return Err("Révision différente. La suite du brouillon Vulkan reste locale.".into());
    }
    with_authoring_host(|host| snapshot::verify_active(host, &next))?;
    present(next, review.steps)
}
