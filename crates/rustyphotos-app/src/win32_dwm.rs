//! Native Windows 11 DWM titlebar theme, caption color, and backdrop integration.
//!
//! Zero external crates: uses `dwmapi.dll` and `user32.dll` directly so the window
//! titlebar always matches Light/Dark mode and active theme presets (never stays black
//! in Light mode!).

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod imp {
    use core::ffi::c_void;

    const DWMWA_USE_IMMUTABLE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

    const DWMWCP_ROUND: u32 = 2;
    const DWMWCP_ROUNDSMALL: u32 = 3;

    type Hwnd = isize;
    type EnumProc = unsafe extern "system" fn(Hwnd, isize) -> i32;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, val: *const c_void, size: u32) -> i32;
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(cb: EnumProc, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
        fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn RedrawWindow(hwnd: Hwnd, rect: *const Rect, hrgn: isize, flags: u32) -> i32;
        fn MessageBeep(utype: u32) -> i32;
    }

    pub fn beep_warning() {
        // SAFETY: `MessageBeep` takes a plain integer flag and has no pointer arguments.
        unsafe {
            let _ = MessageBeep(0x0000_0030);
        }
    }

    const RDW_FRAME: u32 = 0x0400;
    const RDW_INVALIDATE: u32 = 0x0001;

    struct SearchCtx {
        pid: u32,
        found: Hwnd,
    }

    unsafe extern "system" fn find_proc(hwnd: Hwnd, lparam: isize) -> i32 {
        // SAFETY: `lparam` points to stack-allocated `SearchCtx` for the duration of `EnumWindows`.
        let ctx = unsafe { &mut *(lparam as *mut SearchCtx) };
        let mut pid = 0_u32;
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: valid OS window handle from `EnumWindows`.
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut pid);
            if pid == ctx.pid
                && IsWindowVisible(hwnd) != 0
                && GetWindowTextLengthW(hwnd) > 0
                && GetWindowRect(hwnd, &raw mut rect) != 0
                && (rect.right - rect.left) > 300
                && (rect.bottom - rect.top) > 200
            {
                ctx.found = hwnd;
                return 0;
            }
        }
        1
    }

    fn find_our_hwnd() -> Hwnd {
        let mut ctx = SearchCtx {
            pid: std::process::id(),
            found: 0,
        };
        // SAFETY: `ctx` lives for the entire synchronous `EnumWindows` call.
        unsafe {
            EnumWindows(find_proc, (&raw mut ctx) as isize);
        }
        ctx.found
    }

    fn rgb_to_colorref(rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        (b << 16) | (g << 8) | r
    }

    /// Synchronizes the native Windows 11 titlebar dark/light flag, exact caption color,
    /// rounded corner preference, and optional Mica/Acrylic backdrop.
    pub fn apply(dark: bool, caption_rgb: u32, text_rgb: u32, glass_mode: i32, corner_px: i32) {
        let hwnd = find_our_hwnd();
        if hwnd == 0 {
            return;
        }
        let use_dark: i32 = i32::from(dark);
        let cap = rgb_to_colorref(caption_rgb);
        let txt = rgb_to_colorref(text_rgb);
        // Win11 DWMWA_SYSTEMBACKDROP_TYPE: 1=None, 2=Mica, 3=Acrylic
        let backdrop: i32 = match glass_mode {
            1 => 2, // Tinted Glass -> Mica
            2 => 3, // Frosted Glass -> Acrylic
            _ => 1, // Solid
        };
        let corners: u32 = if corner_px <= 4 {
            DWMWCP_ROUNDSMALL
        } else {
            DWMWCP_ROUND
        };

        // SAFETY: `hwnd` is a valid visible window owned by this process; all pointers reference stack primitives.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMUTABLE_DARK_MODE,
                (&raw const use_dark).cast(),
                u32::try_from(size_of::<i32>()).unwrap_or(4),
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&raw const cap).cast(),
                u32::try_from(size_of::<u32>()).unwrap_or(4),
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                (&raw const txt).cast(),
                u32::try_from(size_of::<u32>()).unwrap_or(4),
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corners).cast(),
                u32::try_from(size_of::<u32>()).unwrap_or(4),
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const backdrop).cast(),
                u32::try_from(size_of::<i32>()).unwrap_or(4),
            );
            let _ = RedrawWindow(hwnd, core::ptr::null(), 0, RDW_FRAME | RDW_INVALIDATE);
        }
    }
}

/// Applies native Windows 11 titlebar theme, caption color, rounded corners, and backdrop.
pub fn apply_window_chrome(
    dark: bool,
    caption_rgb: u32,
    text_rgb: u32,
    glass_mode: i32,
    corner_px: i32,
) {
    #[cfg(target_os = "windows")]
    imp::apply(dark, caption_rgb, text_rgb, glass_mode, corner_px);
    #[cfg(not(target_os = "windows"))]
    let _ = (dark, caption_rgb, text_rgb, glass_mode, corner_px);
}

/// Plays the native Windows alert sound when clicking outside an active modal dialog.
pub fn play_alert_beep() {
    #[cfg(target_os = "windows")]
    imp::beep_warning();
}
