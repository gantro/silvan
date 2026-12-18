//! A single apartment for the lifetime of the accessible desktop. Raising
//! UIA focus events from an STA can retain providers for retired windows.
//! Respect hosts that already own an STA and their OLE drop targets.
use super::{Event, WindowHandle};
use std::{ffi::OsString, marker::PhantomData, os::windows::ffi::OsStringExt, rc::Rc};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Com::{
        APTTYPE_MTA, COINIT_MULTITHREADED, CoGetApartmentType, CoInitializeEx, CoUninitialize,
    },
    UI::{
        Shell::{
            DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, RemoveWindowSubclass,
            SetWindowSubclass,
        },
        WindowsAndMessaging::{WM_DROPFILES, WM_NCDESTROY},
    },
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub(super) struct Apartment(PhantomData<Rc<()>>);

impl Apartment {
    pub(super) fn enter() -> Option<Self> {
        // SAFETY: Both S_OK and S_FALSE require one matching CoUninitialize.
        // An incompatible existing apartment is left alone.
        let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
        (hr >= 0).then(|| Self(PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: This guard is thread-bound and owns one successful init.
        unsafe { CoUninitialize() }
    }
}

pub(super) fn is_mta() -> bool {
    let (mut kind, mut qualifier) = (0, 0);
    // SAFETY: Both outputs are valid for the duration of the call.
    unsafe { CoGetApartmentType(&mut kind, &mut qualifier) >= 0 && kind == APTTYPE_MTA }
}

// Winit's OLE drop target requires an STA. Accept paths from the shell on
// the MTA and route them through the same DroppedFile dispatch as Winit.
pub(super) fn accept_files<M: Send + 'static>(
    window: &Window,
    handle: &WindowHandle<M>,
) -> Result<(), super::RenderError> {
    let RawWindowHandle::Win32(native) = window.window_handle()?.as_raw() else {
        return Err("Expected a Win32 window".into());
    };
    let hwnd = native.hwnd.get() as HWND;
    let target = Box::into_raw(Box::new(handle.clone()));
    // SAFETY: Install once on a new HWND on its owning thread. The subclass
    // owns the box until WM_NCDESTROY, including when a picker outlives a pane.
    unsafe {
        if SetWindowSubclass(hwnd, Some(files::<M>), 0, target as usize) == 0 {
            drop(Box::from_raw(target));
            return Err("Could not register Windows file drops".into());
        }
        DragAcceptFiles(hwnd, 1);
    }
    Ok(())
}

unsafe extern "system" fn files<M: Send + 'static>(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let target = data as *mut WindowHandle<M>;
    // SAFETY: Only accept_files installs this callback. Copy the sender
    // before dispatch, as the window can be destroyed by a nested message.
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(files::<M>), id);
            drop(Box::from_raw(target));
        } else if msg == WM_DROPFILES {
            let handle = (*target).clone();
            let drop = w as _;
            let count = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
            for i in 0..count {
                let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
                if len == 0 || len == u32::MAX {
                    continue;
                }
                let mut buf = vec![0; len as usize + 1];
                if DragQueryFileW(drop, i, buf.as_mut_ptr(), len + 1) == len {
                    let path = OsString::from_wide(&buf[..len as usize]);
                    let _ = handle
                        .proxy
                        .send_event(Event::DropFile(handle.key, path.into()));
                }
            }
            DragFinish(drop);
            return 0;
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED;

    #[test]
    fn apartment_ownership_is_balanced_and_respects_the_host() {
        std::thread::spawn(|| {
            let guard = Apartment::enter().expect("fresh UI thread");
            assert!(is_mta());
            drop(Apartment::enter().expect("nested initialization"));
            assert!(is_mta());
            drop(guard);
            // SAFETY: Use the same thread for the host's init and uninit.
            unsafe {
                assert!(CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0);
                assert!(Apartment::enter().is_none());
                assert!(!is_mta());
                CoUninitialize();
            }
        })
        .join()
        .unwrap();
    }
}
