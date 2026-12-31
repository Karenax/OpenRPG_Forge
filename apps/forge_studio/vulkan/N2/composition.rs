//! Windows only. Winit 0.30.13 sets WS_CLIPCHILDREN by default, while the
//! original Tao host paints the swap chain behind the transparent WebView.
//! Bevy 0.19.1 doesn't expose WindowAttributesExtWindows::with_clip_children.
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
const GWL_STYLE: i32 = -16;
const WS_CLIPCHILDREN: i32 = 0x0200_0000;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
    fn SetWindowLongW(hwnd: isize, index: i32, value: i32) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
}

pub fn allow_underlay(window: &impl HasWindowHandle) -> bevy::prelude::Result {
    let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
        return Err("Fenêtre Win32 requise".into());
    };
    let hwnd = handle.hwnd.get();
    // SAFETY: the owner thread holds the live Winit window borrow throughout.
    // Only GWL_STYLE (32 bits) is changed. No HWND crosses a frame or thread.
    // SWP_FRAMECHANGED | NOMOVE | NOSIZE | NOZORDER | NOACTIVATE.
    unsafe {
        let old = GetWindowLongW(hwnd, GWL_STYLE);
        if old == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        if old & WS_CLIPCHILDREN == 0 {
            return Ok(());
        }
        let desired = old & !WS_CLIPCHILDREN;
        if SetWindowLongW(hwnd, GWL_STYLE, desired) == 0
            || SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x37) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        let actual = GetWindowLongW(hwnd, GWL_STYLE);
        println!("N2 style {old:08x} -> {actual:08x}");
        if actual != desired {
            return Err("Style Win32 non appliqué".into());
        }
    }
    Ok(())
}
