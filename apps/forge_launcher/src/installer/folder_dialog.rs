//! Windows folder picker owned by the installer window.
use std::path::{Component, Path, Prefix};
use winsafe::{self as w, co, prelude::*};

pub(crate) async fn browse_folder(
    window: &tauri::WebviewWindow,
    destination: String,
) -> Result<Option<String>, String> {
    let (sender, mut receiver) = tauri::async_runtime::channel(1);
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            let result = show(&owner, &destination);
            let _ = sender.try_send(result);
        })
        .map_err(|error| format!("Impossible d’ouvrir le sélecteur de dossiers ({error})."))?;
    receiver
        .recv()
        .await
        .ok_or("Le sélecteur de dossiers a été fermé.")?
}

fn show(window: &tauri::WebviewWindow, destination: &str) -> Result<Option<String>, String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let result = (|| -> w::HrResult<Option<String>> {
        let _apartment = w::CoInitializeEx(co::COINIT::APARTMENTTHREADED)?;
        let dialog = w::CoCreateInstance::<w::IFileOpenDialog>(
            &co::CLSID::FileOpenDialog,
            None::<&w::IUnknown>,
            co::CLSCTX::INPROC_SERVER,
        )?;
        dialog.SetTitle("Choisir le dossier d’installation")?;
        dialog
            .SetOptions(dialog.GetOptions()? | co::FOS::PICKFOLDERS | co::FOS::FORCEFILESYSTEM)?;
        if let Some(folder) = initial_folder(destination)
            && let Ok(item) =
                w::SHCreateItemFromParsingName::<w::IShellItem>(folder, None::<&w::IBindCtx>)
        {
            dialog.SetFolder(&item)?;
        }
        // SAFETY: Tauri returned this live window handle on its UI thread.
        // The WinSafe wrapper borrows the handle for Show and does not destroy it.
        #[allow(unsafe_code)]
        let owner = unsafe { w::HWND::from_ptr(hwnd.0) };
        if dialog.Show(&owner)? {
            dialog
                .GetResult()?
                .GetDisplayName(co::SIGDN::FILESYSPATH)
                .map(Some)
        } else {
            Ok(None)
        }
    })();
    result.map_err(|error| format!("Impossible de choisir le dossier d’installation ({error})."))
}

fn initial_folder(destination: &str) -> Option<&str> {
    let path = Path::new(destination);
    if destination.len() > 4096
        || !path.is_absolute()
        || !matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
    {
        return None;
    }
    path.ancestors().find(|folder| folder.is_dir())?.to_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_non_drive_initial_locations() {
        assert_eq!(initial_folder("relative"), None);
        assert_eq!(initial_folder(r"\\server\share"), None);
    }
}
