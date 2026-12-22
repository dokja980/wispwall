//! Windows desktop integration for the wallpaper host.
//!
//! The host creates one child window per monitor and parents it into the
//! desktop itself, so the wallpaper renders behind the icons. Windows has two
//! desktop layouts and both are supported:
//!
//! * **WorkerW** (Windows 10, Windows 11 up to 23H2): asking Progman to spawn
//!   a WorkerW (message `0x052C`) creates a top-level WorkerW right behind the
//!   window that holds `SHELLDLL_DefView` (the icons). Our windows become
//!   children of that WorkerW.
//! * **Progman** (Windows 11 24H2 and later): there is no top-level WorkerW any
//!   more. `SHELLDLL_DefView` and the wallpaper WorkerW are both children of
//!   Progman. Our windows must be *layered* children of Progman, placed
//!   directly below `SHELLDLL_DefView` and above the system WorkerW. A plain
//!   child is composed to nothing there: the host runs but no wallpaper shows.
//!
//! Frames are presented through a shared GDI DIB section; a GPU presenter can
//! slot in later without changing the host loop.

use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    EnumDisplayMonitors, GetDC, ReleaseDC, ScreenToClient, SelectObject, SetStretchBltMode,
    StretchBlt, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, COLORONCOLOR, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ, HMONITOR, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GetClassNameW, GetClientRect, GetParent, GetSystemMetrics, GetWindow,
    GetWindowRect, IsWindow, IsWindowVisible, MsgWaitForMultipleObjects, PeekMessageW,
    RegisterClassW, SendMessageTimeoutW, SetLayeredWindowAttributes, SetProcessDPIAware,
    SetWindowPos, ShowWindow, TranslateMessage, GW_HWNDPREV, LWA_ALPHA, MSG, PM_REMOVE,
    QS_ALLINPUT, SMTO_NORMAL, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNA, WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_EX_LAYERED,
};

use crate::pixels::{self, PixelOrder};

/// `SendMessageTimeoutW` message the shell uses to build its WorkerW windows.
const SHELL_SPAWN_WORKERW: u32 = 0x052C;
const CLASS_NAME: &str = "WispwallHostWindow";

/// Consecutive frames in which no scan line reached the screen before the
/// host assumes its windows are no longer part of the desktop and rebuilds
/// them.
const REATTACH_AFTER_DRAW_FAILURES: u32 = 30;

/// The last presented frame, so the window procedure can repaint it whenever
/// the system invalidates a window (display change, unlock, shell redraw).
static FRAME_DC: AtomicIsize = AtomicIsize::new(0);
static FRAME_WIDTH: AtomicI32 = AtomicI32::new(0);
static FRAME_HEIGHT: AtomicI32 = AtomicI32::new(0);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Declare per-monitor DPI awareness before any window exists. Without it the
/// process sees scaled (virtualized) monitor sizes that do not match the
/// physical-pixel coordinates the shell uses, so the wallpaper would cover
/// only part of the screen on a scaled display.
pub fn init_process() {
    unsafe {
        // Looked up at run time: the call does not exist before Windows 10
        // 1703 and a static import would stop the host from starting there.
        let user32 = wide("user32.dll");
        let module = GetModuleHandleW(user32.as_ptr());
        if !module.is_null() {
            if let Some(address) =
                GetProcAddress(module, c"SetProcessDpiAwarenessContext".as_ptr().cast())
            {
                type SetContext = unsafe extern "system" fn(*mut c_void) -> i32;
                let set_context = std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    SetContext,
                >(address);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 is the handle -4.
                if set_context(-4isize as *mut c_void) != 0 {
                    return;
                }
            }
        }
        SetProcessDPIAware();
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        // Every pixel is painted from the last frame; never erase to a brush.
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            if paint_last_frame(hwnd) {
                0
            } else {
                // Let the default handler validate the region, or the
                // message would repeat forever.
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Repaint the last frame into a window that the system invalidated.
/// Returns false when no paint could be started.
unsafe fn paint_last_frame(hwnd: HWND) -> bool {
    let mut paint: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut paint);
    if dc.is_null() {
        return false;
    }
    let source = FRAME_DC.load(Ordering::SeqCst) as HDC;
    let source_width = FRAME_WIDTH.load(Ordering::SeqCst);
    let source_height = FRAME_HEIGHT.load(Ordering::SeqCst);
    if !source.is_null() && source_width > 0 && source_height > 0 {
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut client);
        SetStretchBltMode(dc, COLORONCOLOR);
        StretchBlt(
            dc,
            0,
            0,
            client.right - client.left,
            client.bottom - client.top,
            source,
            0,
            0,
            source_width,
            source_height,
            SRCCOPY,
        );
    }
    EndPaint(hwnd, &paint);
    true
}

// ------------------------------------------------------------ desktop layout

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    /// Child of the top-level WorkerW behind the icons.
    WorkerW,
    /// Layered child of Progman, directly below `SHELLDLL_DefView`.
    Progman,
}

#[derive(Clone, Copy)]
struct DesktopTarget {
    layout: Layout,
    /// The window our wallpaper windows become children of.
    parent: HWND,
    /// `SHELLDLL_DefView` (the icons); only set for the Progman layout.
    defview: HWND,
}

struct ClassicSearch {
    progman: HWND,
    workerw: HWND,
}

/// `EnumWindows` callback: find the top-level window that holds the icons and
/// take the WorkerW that follows it (the one behind the icons).
unsafe extern "system" fn find_classic_workerw(hwnd: HWND, lparam: LPARAM) -> i32 {
    let search = &mut *(lparam as *mut ClassicSearch);
    // Progman holding the icons itself is the Windows 11 24H2+ layout (or a
    // desktop the shell has not split yet): the "next WorkerW" is meaningless.
    if hwnd == search.progman {
        return 1;
    }
    let defview_class = wide("SHELLDLL_DefView");
    let defview = FindWindowExW(
        hwnd,
        std::ptr::null_mut(),
        defview_class.as_ptr(),
        std::ptr::null(),
    );
    if defview.is_null() {
        return 1; // keep enumerating
    }
    let workerw_class = wide("WorkerW");
    search.workerw = FindWindowExW(
        std::ptr::null_mut(),
        hwnd,
        workerw_class.as_ptr(),
        std::ptr::null(),
    );
    0 // stop enumerating
}

/// Work out which desktop layout the shell currently has.
unsafe fn find_layout(progman: HWND, accept_bare_progman: bool) -> Option<DesktopTarget> {
    let defview_class = wide("SHELLDLL_DefView");
    let workerw_class = wide("WorkerW");

    // Windows 11 24H2+: the icons and the wallpaper WorkerW are both inside
    // Progman.
    let progman_defview = FindWindowExW(
        progman,
        std::ptr::null_mut(),
        defview_class.as_ptr(),
        std::ptr::null(),
    );
    let progman_workerw = FindWindowExW(
        progman,
        std::ptr::null_mut(),
        workerw_class.as_ptr(),
        std::ptr::null(),
    );
    if !progman_defview.is_null() && !progman_workerw.is_null() {
        return Some(DesktopTarget {
            layout: Layout::Progman,
            parent: progman,
            defview: progman_defview,
        });
    }

    // Windows 10 and older Windows 11: a top-level WorkerW behind the icons.
    let mut search = ClassicSearch {
        progman,
        workerw: std::ptr::null_mut(),
    };
    EnumWindows(
        Some(find_classic_workerw),
        &mut search as *mut ClassicSearch as LPARAM,
    );
    if !search.workerw.is_null() {
        return Some(DesktopTarget {
            layout: Layout::WorkerW,
            parent: search.workerw,
            defview: std::ptr::null_mut(),
        });
    }

    // Last resort once the shell had time to react: icons inside Progman but
    // no WorkerW anywhere. Our window still fits between the icons and
    // Progman's own wallpaper.
    if accept_bare_progman && !progman_defview.is_null() {
        return Some(DesktopTarget {
            layout: Layout::Progman,
            parent: progman,
            defview: progman_defview,
        });
    }
    None
}

/// The shell reacts to different forms of the spawn message on different
/// builds. Send the Windows 11 form first and the others only if the layout
/// has not appeared, so a build that honors one form is not poked with a
/// second.
fn spawn_message_for(attempt: u32) -> Option<(WPARAM, LPARAM)> {
    match attempt {
        0 => Some((0xD, 1)),
        4 => Some((0, 0)),
        8 => Some((0xD, 0)),
        _ => None,
    }
}

/// Find (and if needed create) the layout wallpaper windows attach to. The
/// shell can still be starting (right after sign-in), so retry for a while.
fn locate_desktop(timeout: Duration) -> Result<DesktopTarget, String> {
    let progman_class = wide("Progman");
    let deadline = Instant::now() + timeout;
    let mut attempt = 0u32;
    loop {
        unsafe {
            let progman = FindWindowW(progman_class.as_ptr(), std::ptr::null());
            if !progman.is_null() {
                if let Some((wparam, lparam)) = spawn_message_for(attempt) {
                    let mut result: usize = 0;
                    SendMessageTimeoutW(
                        progman,
                        SHELL_SPAWN_WORKERW,
                        wparam,
                        lparam,
                        SMTO_NORMAL,
                        1000,
                        &mut result,
                    );
                }
                if let Some(target) = find_layout(progman, attempt >= 10) {
                    return Ok(target);
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(
                "cannot find the desktop window to draw behind the icons (Progman/WorkerW)".into(),
            );
        }
        attempt += 1;
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// One-line description of a window for the host log.
unsafe fn describe(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return "none".into();
    }
    let mut class = [0u16; 64];
    let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
    let mut rect: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut rect);
    format!(
        "{} {}x{} at ({}, {}), visible {}",
        String::from_utf16_lossy(&class[..length]),
        rect.right - rect.left,
        rect.bottom - rect.top,
        rect.left,
        rect.top,
        IsWindowVisible(hwnd) != 0
    )
}

// ------------------------------------------------------------------ monitors

unsafe extern "system" fn collect_monitor(
    _monitor: HMONITOR,
    _dc: HDC,
    rect: *mut RECT,
    data: LPARAM,
) -> i32 {
    if let Some(rect) = rect.as_ref() {
        let rects = &mut *(data as *mut Vec<RECT>);
        rects.push(*rect);
    }
    1 // continue
}

/// Rectangles of the connected monitors, in virtual-screen coordinates.
fn monitor_rects() -> Vec<RECT> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect_monitor),
            &mut rects as *mut Vec<RECT> as LPARAM,
        );
        if rects.is_empty() {
            // Always cover at least the primary screen.
            rects.push(RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            });
        }
    }
    rects
}

fn selected_monitors(monitor_index: Option<u32>) -> Result<Vec<RECT>, String> {
    let rects = monitor_rects();
    match monitor_index {
        Some(index) => rects
            .get(index as usize)
            .copied()
            .map(|rect| vec![rect])
            .ok_or_else(|| format!("monitor {index} does not exist")),
        None => Ok(rects),
    }
}

// ------------------------------------------------------------------- windows

struct MonitorWindow {
    hwnd: HWND,
    dc: HDC,
    width: i32,
    height: i32,
}

unsafe fn register_window_class() {
    let class_name = wide(CLASS_NAME);
    let wnd_class = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: GetModuleHandleW(std::ptr::null()),
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    // A second registration in the same process fails harmlessly.
    RegisterClassW(&wnd_class);
}

unsafe fn create_window(
    target: &DesktopTarget,
    rect: &RECT,
    hinstance: HINSTANCE,
) -> Result<MonitorWindow, String> {
    let class_name = wide(CLASS_NAME);
    let title = wide("Wispwall Host");
    let layered = target.layout == Layout::Progman;

    // Children of a hidden window are never shown.
    if target.layout == Layout::WorkerW && IsWindowVisible(target.parent) == 0 {
        eprintln!("host: the WorkerW behind the icons is hidden; showing it");
        ShowWindow(target.parent, SW_SHOWNA);
    }

    // Child coordinates are relative to the parent, whatever its origin is.
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    ScreenToClient(target.parent, &mut origin);
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;

    // Created hidden and shown once styled and placed, so nothing
    // half-configured is ever visible.
    let hwnd = CreateWindowExW(
        if layered { WS_EX_LAYERED } else { 0 },
        class_name.as_ptr(),
        title.as_ptr(),
        WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
        origin.x,
        origin.y,
        width,
        height,
        target.parent,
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
    if layered && SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0 {
        eprintln!(
            "host: SetLayeredWindowAttributes failed: {}",
            std::io::Error::last_os_error()
        );
    }
    if !target.defview.is_null() {
        // Directly below the icons, above the system wallpaper window.
        SetWindowPos(
            hwnd,
            target.defview,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    ShowWindow(hwnd, SW_SHOWNA);

    let dc = GetDC(hwnd);
    if dc.is_null() {
        DestroyWindow(hwnd);
        return Err("cannot get the wallpaper window device context".into());
    }
    // The default mode ANDs the dropped pixels together when a frame is
    // shrunk, which darkens colour images; COLORONCOLOR just drops them.
    SetStretchBltMode(dc, COLORONCOLOR);
    Ok(MonitorWindow {
        hwnd,
        dc,
        width,
        height,
    })
}

unsafe fn build_windows(
    target: &DesktopTarget,
    rects: &[RECT],
) -> Result<Vec<MonitorWindow>, String> {
    register_window_class();
    let hinstance = GetModuleHandleW(std::ptr::null());
    let mut windows = Vec::with_capacity(rects.len());
    for rect in rects {
        match create_window(target, rect, hinstance) {
            Ok(window) => windows.push(window),
            Err(error) => {
                destroy_windows(&mut windows);
                return Err(error);
            }
        }
    }
    Ok(windows)
}

unsafe fn destroy_windows(windows: &mut Vec<MonitorWindow>) {
    for window in windows.drain(..) {
        if !window.dc.is_null() {
            ReleaseDC(window.hwnd, window.dc);
        }
        DestroyWindow(window.hwnd);
    }
}

pub struct DesktopSurface {
    target: DesktopTarget,
    monitor_index: Option<u32>,
    /// The monitor rectangles the windows were built from.
    rects: Vec<RECT>,
    windows: Vec<MonitorWindow>,
    visible: bool,
    memory_dc: HDC,
    dib: HBITMAP,
    old_object: HGDIOBJ,
    bits: *mut u8,
    source_width: i32,
    source_height: i32,
    bitmap_info: BITMAPINFO,
    draw_failures: u32,
    next_attach_attempt: Instant,
}

impl DesktopSurface {
    /// Create wallpaper windows on every monitor, or only on
    /// `monitor_index` when given (used for per-monitor wallpapers).
    pub fn attach(monitor_index: Option<u32>) -> Result<Self, String> {
        unsafe {
            let target = locate_desktop(Duration::from_secs(15))?;
            eprintln!(
                "host: desktop layout {:?}; parent: {}; icons: {}",
                target.layout,
                describe(target.parent),
                describe(target.defview)
            );
            let rects = selected_monitors(monitor_index)?;
            eprintln!(
                "host: {} monitor window(s): {:?}",
                rects.len(),
                rects
                    .iter()
                    .map(|r| (r.left, r.top, r.right - r.left, r.bottom - r.top))
                    .collect::<Vec<_>>()
            );

            let mut windows = build_windows(&target, &rects)?;
            let memory_dc = CreateCompatibleDC(windows[0].dc);
            if memory_dc.is_null() {
                destroy_windows(&mut windows);
                return Err("cannot create the frame device context".into());
            }
            for (index, window) in windows.iter().enumerate() {
                eprintln!(
                    "host: wallpaper window {index}: {}; child of the desktop parent: {}",
                    describe(window.hwnd),
                    GetParent(window.hwnd) == target.parent
                );
            }
            Ok(Self {
                target,
                monitor_index,
                rects,
                windows,
                visible: true,
                memory_dc,
                dib: std::ptr::null_mut(),
                old_object: std::ptr::null_mut(),
                bits: std::ptr::null_mut(),
                source_width: 0,
                source_height: 0,
                bitmap_info: std::mem::zeroed(),
                draw_failures: 0,
                next_attach_attempt: Instant::now(),
            })
        }
    }

    pub fn monitor_count(&self) -> usize {
        self.windows.len()
    }

    /// Draw one frame on every monitor, scaled to fill each screen.
    pub fn present(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
        order: PixelOrder,
    ) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Err("empty frame".into());
        }
        let (width, height) = (width as i32, height as i32);
        if width != self.source_width || height != self.source_height {
            self.recreate_buffer(width, height)?;
        }
        let expected = width as usize * height as usize * 4;
        if pixels.len() < expected {
            return Err("frame buffer is smaller than its dimensions".into());
        }

        unsafe {
            let destination = std::slice::from_raw_parts_mut(self.bits, expected);
            pixels::to_dib(&pixels[..expected], order, destination);

            let mut drawn_everywhere = true;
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
                    drawn_everywhere = false;
                }
            }
            // A failed blit is not fatal: the window may be hidden or the
            // desktop may be rebuilding. Keep running and let `maintain`
            // re-attach if it persists, instead of exiting and leaving the
            // user with no wallpaper at all.
            if drawn_everywhere {
                self.draw_failures = 0;
            } else {
                self.draw_failures = self.draw_failures.saturating_add(1);
                if self.draw_failures == 1 || self.draw_failures % 600 == 0 {
                    eprintln!(
                        "host: StretchDIBits drew no scan lines (x{}); the wallpaper window may not be visible",
                        self.draw_failures
                    );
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
                FRAME_WIDTH.store(0, Ordering::SeqCst);
                return Err("cannot create the frame bitmap".into());
            }
            self.old_object = SelectObject(self.memory_dc, dib);
            self.dib = dib;
            self.bits = bits as *mut u8;
            self.bitmap_info = info;
            self.source_width = width;
            self.source_height = height;
            FRAME_DC.store(self.memory_dc as isize, Ordering::SeqCst);
            FRAME_WIDTH.store(width, Ordering::SeqCst);
            FRAME_HEIGHT.store(height, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Show or hide the wallpaper windows (used while a static frame stands
    /// in for the live wallpaper).
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        for window in &self.windows {
            unsafe {
                ShowWindow(window.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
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

    /// Sleep for up to `timeout`, waking early for window messages. The
    /// windows are children of the shell's desktop, so a thread that sleeps
    /// without pumping can stall the shell while it waits on one of them.
    pub fn wait(&mut self, timeout: Duration) {
        let millis = timeout.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        unsafe {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, millis, QS_ALLINPUT);
        }
        self.pump_messages();
    }

    /// Once-per-second check that the windows are still part of the desktop,
    /// rebuilding them after an Explorer restart, a display change or a
    /// shell redraw that dropped them.
    pub fn maintain(&mut self) {
        // Windows we parent into the desktop are children, and children do
        // not receive the WM_DISPLAYCHANGE broadcast, so compare the monitor
        // layout directly. It is a handful of integers once a second.
        let broken = self.draw_failures >= REATTACH_AFTER_DRAW_FAILURES
            || !self.windows_attached()
            || self.monitor_layout_changed();
        if !broken {
            self.restore_z_order();
            return;
        }
        if Instant::now() < self.next_attach_attempt {
            return;
        }
        self.next_attach_attempt = Instant::now() + Duration::from_secs(3);
        match self.reattach() {
            Ok(()) => eprintln!(
                "host: re-attached to the desktop ({} window(s))",
                self.windows.len()
            ),
            Err(error) => eprintln!("host: cannot re-attach to the desktop: {error}"),
        }
    }

    fn monitor_layout_changed(&self) -> bool {
        match selected_monitors(self.monitor_index) {
            Ok(rects) => {
                rects.len() != self.rects.len()
                    || rects.iter().zip(&self.rects).any(|(a, b)| {
                        a.left != b.left
                            || a.top != b.top
                            || a.right != b.right
                            || a.bottom != b.bottom
                    })
            }
            // The monitor this host draws on is gone.
            Err(_) => true,
        }
    }

    fn windows_attached(&self) -> bool {
        unsafe {
            if IsWindow(self.target.parent) == 0 {
                return false;
            }
            if !self.target.defview.is_null() && IsWindow(self.target.defview) == 0 {
                return false;
            }
            self.windows
                .iter()
                .all(|w| IsWindow(w.hwnd) != 0 && GetParent(w.hwnd) == self.target.parent)
        }
    }

    /// Keep our windows directly below the icons if the shell reshuffled its
    /// children (Progman layout only).
    fn restore_z_order(&self) {
        let defview = self.target.defview;
        if defview.is_null() {
            return;
        }
        unsafe {
            for window in &self.windows {
                if !self.is_below_defview(window.hwnd, defview) {
                    SetWindowPos(
                        window.hwnd,
                        defview,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    /// True when walking up from `hwnd` reaches the icons through nothing but
    /// our own windows (no WorkerW or other layer in between).
    unsafe fn is_below_defview(&self, hwnd: HWND, defview: HWND) -> bool {
        let mut above = GetWindow(hwnd, GW_HWNDPREV);
        while !above.is_null() {
            if above == defview {
                return true;
            }
            if !self.windows.iter().any(|w| w.hwnd == above) {
                return false;
            }
            above = GetWindow(above, GW_HWNDPREV);
        }
        false
    }

    fn reattach(&mut self) -> Result<(), String> {
        unsafe {
            let target = locate_desktop(Duration::from_secs(2))?;
            let rects = selected_monitors(self.monitor_index)?;
            let windows = build_windows(&target, &rects)?;
            destroy_windows(&mut self.windows);
            self.windows = windows;
            self.rects = rects;
            self.target = target;
            self.draw_failures = 0;
            if !self.visible {
                for window in &self.windows {
                    ShowWindow(window.hwnd, SW_HIDE);
                }
            }
        }
        Ok(())
    }
}

impl Drop for DesktopSurface {
    fn drop(&mut self) {
        FRAME_WIDTH.store(0, Ordering::SeqCst);
        FRAME_DC.store(0, Ordering::SeqCst);
        unsafe {
            destroy_windows(&mut self.windows);
            if !self.dib.is_null() {
                SelectObject(self.memory_dc, self.old_object);
                DeleteObject(self.dib);
            }
            if !self.memory_dc.is_null() {
                DeleteDC(self.memory_dc);
            }
        }
    }
}
