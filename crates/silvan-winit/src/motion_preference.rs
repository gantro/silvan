//! Desktop animation preference, read at window creation and on focus.
#[cfg(windows)]
pub(super) fn reduced() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = 1i32;
    // SPI_GETCLIENTAREAANIMATION writes a BOOL to the supplied address.
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) != 0
            && enabled == 0
    }
}
#[cfg(target_os = "macos")]
pub(super) fn reduced() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
#[cfg(target_os = "linux")]
pub(super) fn reduced() -> bool {
    crate::portal::interface_bool("enable-animations") == Some(false)
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(super) fn reduced() -> bool {
    false
}
