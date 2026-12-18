//! Windows desktop integration for the wallpaper host.
//!
//! The host creates one child window per monitor, parented to the `WorkerW`
//! window that sits behind the desktop icons, so the wallpaper renders as
//! part of the desktop itself. Frames are presented through a shared GDI DIB
//! section; a GPU presenter can slot in later without changing the host loop.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC,
    ReleaseDC, SelectObject, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ, HMONITOR, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, FindWindowExW, FindWindowW,
    GetSystemMetrics, PeekMessageW, PostQuitMessage, RegisterClassW, SendMessageTimeoutW,
    ShowWindow, TranslateMessage, MSG, PM_REMOVE, SMTO_NORMAL, SM_CXSCREEN, SM_CYSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOW, WM_DESTROY, WNDCLASSW, WS_CHILD,
    WS_VISIBLE,
};

/// `SendMessageTimeoutW` message the shell uses to create a WorkerW window.
const SHELL_SPAWN_WORKERW: u32 = 0x052C;

static WORKERW_BEHIND_ICONS: AtomicIsize = AtomicIsize::new(0);
static MONITOR_RECTS: Mutex<Vec<RECT>> = Mutex::new(Vec::new());

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn find_workerw(hwnd: HWND, _lparam: LPARAM) -> i32 {
    let defview_class = wide("SHELLDLL_DefView");
    let workerw_class = wide("WorkerW");
    let defview = FindWindowExW(
        hwnd,
        std::ptr::null_mut(),
        defview_class.as_ptr(),
        std::ptr::null(),
    );
    if !defview.is_null() {
        let workerw = FindWindowExW(
            std::ptr::null_mut(),
            hwnd,
            workerw_class.as_ptr(),
            std::ptr::null(),
        );
        WORKERW_BEHIND_ICONS.store(workerw as isize, Ordering::SeqCst);
        return 0; // stop enumerating
    }
    1 // continue
}

unsafe extern "system" fn collect_monitor(
    _monitor: HMONITOR,
    _dc: HDC,
    rect: *mut RECT,
    _data: isize,
) -> i32 {
    if let Some(rect) = rect.as_ref() {
        if let Ok(mut rects) = MONITOR_RECTS.lock() {
            rects.push(*rect);
        }
    }
    1 // continue
}

/// Rectangles of the connected monitors, in virtual-screen coordinates.
fn monitor_rects() -> Vec<RECT> {
    {
        let mut rects = MONITOR_RECTS.lock().expect("monitor list lock");
        rects.clear();
    }
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect_monitor),
            0,
        );
    }
    let rects = MONITOR_RECTS.lock().expect("monitor list lock").clone();
    if rects.is_empty() {
        // Always cover at least the primary screen.
        unsafe {
            vec![RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }]
        }
    } else {
        rects
    }
}

struct MonitorWindow {
    hwnd: HWND,
    dc: HDC,
    width: i32,
    height: i32,
}

pub struct DesktopSurface {
    windows: Vec<MonitorWindow>,
    memory_dc: HDC,
    dib: HBITMAP,
    old_object: HGDIOBJ,
    bits: *mut u8,
    source_width: i32,
    source_height: i32,
    bitmap_info: BITMAPINFO,
}

impl DesktopSurface {
    /// Create wallpaper windows on every monitor, or only on
    /// `monitor_index` when given (used for per-monitor wallpapers).
    pub fn attach(monitor_index: Option<u32>) -> Result<Self, String> {
        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = wide("WispwallHostWindow");
            let window_title = wide("Wispwall Host");
            let wnd_class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            // A second registration in the same process fails harmlessly.
            RegisterClassW(&wnd_class);

            let parent = desktop_parent()?;
            let rects = monitor_rects();
            eprintln!(
                "host: {} monitor(s): {:?}",
                rects.len(),
                rects
                    .iter()
                    .map(|r| (r.left, r.top, r.right - r.left, r.bottom - r.top))
                    .collect::<Vec<_>>()
            );
            let selected: Vec<RECT> = match monitor_index {
                Some(index) => rects
                    .get(index as usize)
                    .copied()
                    .map(|rect| vec![rect])
                    .ok_or_else(|| format!("monitor {index} does not exist"))?,
                None => rects,
            };
            let origin_x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let origin_y = GetSystemMetrics(SM_YVIRTUALSCREEN);

            let mut windows = Vec::with_capacity(selected.len());
            for rect in selected {
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    window_title.as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    rect.left - origin_x,
                    rect.top - origin_y,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    parent,
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    return Err(format!(
                        "cannot create the wallpaper window: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                ShowWindow(hwnd, SW_SHOW);
                let dc = GetDC(hwnd);
                if dc.is_null() {
                    return Err("cannot get the wallpaper window device context".into());
                }
                windows.push(MonitorWindow {
                    hwnd,
                    dc,
                    width: rect.right - rect.left,
                    height: rect.bottom - rect.top,
                });
            }

            let memory_dc = CreateCompatibleDC(windows[0].dc);
            Ok(Self {
                windows,
                memory_dc,
                dib: std::ptr::null_mut(),
                old_object: std::ptr::null_mut(),
                bits: std::ptr::null_mut(),
                source_width: 0,
                source_height: 0,
                bitmap_info: std::mem::zeroed(),
            })
        }
    }

    pub fn monitor_count(&self) -> usize {
        self.windows.len()
    }

    /// Draw one RGBA frame on every monitor, scaled to fill each screen.
    pub fn present(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Err("empty frame".into());
        }
        let (width, height) = (width as i32, height as i32);
        if width != self.source_width || height != self.source_height {
            self.recreate_buffer(width, height)?;
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() < expected {
            return Err("frame buffer is smaller than its dimensions".into());
        }

        // RGBA -> BGRA, the byte order of a 32-bit Windows DIB.
        unsafe {
            let destination = std::slice::from_raw_parts_mut(self.bits, expected);
            for (src, dst) in rgba[..expected]
                .chunks_exact(4)
                .zip(destination.chunks_exact_mut(4))
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
            }

            for window in &self.windows {
                let drawn = StretchDIBits(
                    window.dc,
                    0,
                    0,
                    window.width,
                    window.height,
                    0,
                    0,
                    width,
                    height,
                    self.bits as *const c_void,
                    &self.bitmap_info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                if drawn == 0 {
                    return Err("StretchDIBits failed".into());
                }
            }
        }
        Ok(())
    }

    fn recreate_buffer(&mut self, width: i32, height: i32) -> Result<(), String> {
        unsafe {
            if !self.dib.is_null() {
                SelectObject(self.memory_dc, self.old_object);
                DeleteObject(self.dib);
                self.dib = std::ptr::null_mut();
            }

            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height; // top-down rows
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;

            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(
                self.memory_dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if dib.is_null() || bits.is_null() {
                return Err("cannot create the frame bitmap".into());
            }
            self.old_object = SelectObject(self.memory_dc, dib);
            self.dib = dib;
            self.bits = bits as *mut u8;
            self.bitmap_info = info;
            self.source_width = width;
            self.source_height = height;
        }
        Ok(())
    }

    /// Show or hide the wallpaper windows (used while a static frame stands
    /// in for the live wallpaper).
    pub fn set_visible(&mut self, visible: bool) {
        for window in &self.windows {
            unsafe {
                ShowWindow(window.hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    /// Process pending window messages so the desktop stays responsive.
    pub fn pump_messages(&mut self) {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for DesktopSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.dib.is_null() {
                SelectObject(self.memory_dc, self.old_object);
                DeleteObject(self.dib);
            }
            if !self.memory_dc.is_null() {
                DeleteDC(self.memory_dc);
            }
            for window in &self.windows {
                if !window.dc.is_null() {
                    ReleaseDC(window.hwnd, window.dc);
                }
            }
        }
    }
}

/// Find (or create) the WorkerW window behind the desktop icons.
fn desktop_parent() -> Result<HWND, String> {
    unsafe {
        let progman_class = wide("Progman");
        let progman = FindWindowW(progman_class.as_ptr(), std::ptr::null());
        if progman.is_null() {
            return Err("cannot find the desktop (Progman) window".into());
        }

        // Ask the shell to split its desktop into WorkerW windows. Windows
        // versions differ in which variant they honor, so send both.
        let mut result: usize = 0;
        SendMessageTimeoutW(
            progman,
            SHELL_SPAWN_WORKERW,
            0xD,
            0x1,
            SMTO_NORMAL,
            1000,
            &mut result,
        );
        SendMessageTimeoutW(
            progman,
            SHELL_SPAWN_WORKERW,
            0xD,
            0x0,
            SMTO_NORMAL,
            1000,
            &mut result,
        );

        WORKERW_BEHIND_ICONS.store(0, Ordering::SeqCst);
        EnumWindows(Some(find_workerw), 0);
        let workerw = WORKERW_BEHIND_ICONS.load(Ordering::SeqCst) as HWND;
        if workerw.is_null() {
            // Some Windows builds do not expose WorkerW; the desktop window
            // itself still accepts children.
            eprintln!("host: no WorkerW behind the icons, using Progman as parent");
            return Ok(progman);
        }
        eprintln!("host: WorkerW behind the icons found");
        Ok(workerw)
    }
}
