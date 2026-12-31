//! Only the primary Studio owns the project. Its child surface can return a
//! proposal, never a project path, a replacement archive or an Apply command.
#[cfg(windows)]
mod session;
#[cfg(windows)]
mod snapshot;
pub fn request_return() -> bool {
    #[cfg(windows)]
    {
        session::request_return()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
#[tauri::command]
pub async fn edit_vulkan(
    window: tauri::WebviewWindow,
    expected: String,
    viewport: Option<[i32; 4]>,
    cursor: Option<String>,
) -> Result<Option<String>, String> {
    if window.label() != "main" {
        return Err("Ouvrez la carte dans la fenêtre principale.".into());
    }
    #[cfg(windows)]
    {
        if let Some(rect) = viewport {
            return session::position(&expected, rect).map(|()| None);
        }
        let handle = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let expected = forge_core::ContentHash::parse(&expected).map_err(|e| e.to_string())?;
        if let Some(after) = cursor.as_deref().filter(|s| *s != "start") {
            return session::advance(expected, after);
        }
        let page = window.as_ref().clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            session::run(handle, expected, page, cursor.is_some())
        })
        .await
        .map_err(|e| e.to_string())?;
        let _ = window.set_focus();
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (expected, viewport, cursor);
        Err("La vue Vulkan du Studio est disponible sous Windows.".into())
    }
}
