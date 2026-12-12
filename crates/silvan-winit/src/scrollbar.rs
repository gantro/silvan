//! Native scrollbar dimensions in logical pixels and the desktop gutter preference.
#[cfg(windows)]
pub(crate) fn metrics() -> (f32, bool) {
    use windows_sys::{
        Win32::{
            System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            UI::{HiDpi::GetSystemMetricsForDpi, WindowsAndMessaging::SM_CXVSCROLL},
        },
        core::w,
    };
    let mut dynamic = 0u32;
    let mut bytes = 4;
    // Both registry strings are static and the DWORD buffer lives through the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Accessibility"),
            w!("DynamicScrollbars"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut dynamic).cast(),
            &mut bytes,
        )
    };
    // The 96-DPI metric expresses the system setting in logical pixels.
    let width = unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, 96) };
    (width.max(1) as f32, status == 0 && dynamic != 0)
}

#[cfg(target_os = "macos")]
pub(crate) fn metrics() -> (f32, bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSControlSize, NSScroller, NSScrollerStyle};
    let main = MainThreadMarker::new().expect("Winit dispatches window events on the main thread");
    let style = NSScroller::preferredScrollerStyle(main);
    (
        NSScroller::scrollerWidthForControlSize_scrollerStyle(NSControlSize::Regular, style, main)
            as f32,
        style == NSScrollerStyle::Overlay,
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn metrics() -> (f32, bool) {
    // GTK_OVERLAY_SCROLLING is an explicit per-process override on X11 and Wayland.
    let overlay = std::env::var_os("GTK_OVERLAY_SCROLLING").map_or_else(
        || crate::portal::overlay_scrollbars().unwrap_or(true),
        |value| value != "0",
    );
    (12., overlay)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(crate) fn metrics() -> (f32, bool) {
    (8., true)
}
