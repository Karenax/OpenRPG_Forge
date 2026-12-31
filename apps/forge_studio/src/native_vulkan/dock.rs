//! Win32 attachment for the Bevy surface. Only the child changes its own
//! style and placement. Both HWNDs are checked on the thread that owns Bevy.
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowThreadProcessId(window: isize, pid: *mut u32) -> u32;
    fn GetWindowLongW(window: isize, index: i32) -> i32;
    fn SetWindowLongW(window: isize, index: i32, value: i32) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetParent(window: isize) -> isize;
    fn SetParent(window: isize, parent: isize) -> isize;
    fn GetClientRect(window: isize, rect: *mut Rect) -> i32;
}
pub struct Dock {
    pid: u32,
    parent: isize,
    last: std::time::Instant,
    size: Option<[i32; 4]>,
    embedded: bool,
    close: Option<std::path::PathBuf>,
}
impl Dock {
    pub fn from_env() -> bevy::prelude::Result<Option<Self>> {
        let Ok(value) = std::env::var("FORGE_VULKAN_PARENT") else {
            return Ok(None);
        };
        let (pid, hwnd) = value.split_once(':').ok_or("Fenêtre Studio invalide.")?;
        Ok(Some(Self {
            pid: pid.parse()?,
            parent: hwnd.parse()?,
            size: None,
            embedded: std::env::var_os("FORGE_VULKAN_EMBEDDED").is_some(),
            last: std::time::Instant::now(),
            close: std::env::var_os("FORGE_VULKAN_SNAPSHOT")
                .map(|p| std::path::PathBuf::from(p).with_extension("close")),
        }))
    }
    pub fn poll(&mut self, window: &impl HasWindowHandle) -> bevy::prelude::Result<bool> {
        let initial = self.size.is_none();
        if !initial && self.last.elapsed().as_millis() < 75 {
            return Ok(false);
        }
        self.last = std::time::Instant::now();
        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            return Err("Fenêtre Win32 requise.".into());
        };
        let child = handle.hwnd.get();
        let mut pid = 0;
        let mut rect = Rect::default();
        // SAFETY: Winit lends a live child handle on its owning thread. The OS
        // validates the foreign parent; out parameters are local, correctly
        // sized and never retained. Never mutate the parent or attach blindly.
        unsafe {
            if GetWindowThreadProcessId(self.parent, &mut pid) == 0
                || pid != self.pid
                || pid == 0
                || GetClientRect(self.parent, &mut rect) == 0
            {
                return Err("Fenêtre Studio fermée.".into());
            }
            // Showing a Winit window can rewrite GWL_STYLE from its cached
            // top-level flags. Re-establish the child style before GetParent.
            const STYLE: i32 = -16;
            const CHILD: i32 = 0x4000_0000;
            const POPUP: i32 = i32::MIN;
            const FRAME: i32 = 0x00cf_0000;
            let old = GetWindowLongW(child, STYLE);
            let reattach = initial || old & CHILD == 0 || GetParent(child) != self.parent;
            if reattach {
                if old == 0 || SetWindowLongW(child, STYLE, (old & !(POPUP | FRAME)) | CHILD) == 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                if GetParent(child) != self.parent {
                    SetParent(child, self.parent);
                }
            }
            if GetParent(child) != self.parent {
                return Err("Rattachement au Studio refusé.".into());
            }
            let [x, y, w, h] = if self.embedded {
                self.close
                    .as_ref()
                    .and_then(|p| std::fs::read_to_string(p.with_extension("bounds")).ok())
                    .and_then(|s| {
                        s.split_whitespace()
                            .map(str::parse::<i32>)
                            .collect::<Result<Vec<_>, _>>()
                            .ok()?
                            .try_into()
                            .ok()
                    })
                    .or(self.size)
                    .unwrap_or_default()
            } else {
                [0, 0, rect.right, rect.bottom]
            };
            let x = x.clamp(0, rect.right.max(0));
            let y = y.clamp(0, rect.bottom.max(0));
            let w = w.clamp(0, (rect.right - x).max(0));
            let h = h.clamp(0, (rect.bottom - y).max(0));
            let size = Some([x, y, w, h]);
            let hidden = w == 0 || h == 0;
            if reattach || size != self.size {
                // SWP_HIDEWINDOW suspends Winit's redraw loop and prevents the
                // next layout from being read. Park the child outside its
                // clipped parent, keeping the swapchain and event loop live.
                let (left, top, flags) = if hidden {
                    (-65536, 0, 0x11) // NOSIZE | NOACTIVATE
                } else if initial {
                    (x, y, 0x30)
                } else {
                    (x, y, 0x70)
                };
                if SetWindowPos(child, 0, left, top, w, h, flags) == 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                self.size = size;
            }
        }
        Ok(self
            .close
            .as_ref()
            .is_some_and(|p| std::fs::remove_file(p).is_ok()))
    }
}
