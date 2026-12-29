//! The software backend exits on WM_CLOSE before egui can cancel it.
//! Watch only our main window, and only while an image is on screen.
use egui::Context;
use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{WM_CLOSE, WM_NCDESTROY},
    },
};

thread_local! {
    static WATCH: RefCell<Option<(HWND, Context)>>=const {RefCell::new(None)};
    static REQUESTED: Cell<bool>=const {Cell::new(false)};
}

pub fn take_request() -> bool {
    REQUESTED.replace(false)
}

pub fn watch(ctx: &Context, active: bool) {
    let current = WATCH.with_borrow(|v| v.as_ref().map(|v| v.0));
    if active
        && current.is_none()
        && let Some(hwnd) = crate::yandex::parent()
    {
        // parent() enumerates windows on this thread. The callback holds no App pointer.
        if unsafe { SetWindowSubclass(hwnd, Some(handle), 1, 0) }.as_bool() {
            WATCH.set(Some((hwnd, ctx.clone())));
        }
    } else if !active && let Some(hwnd) = current {
        detach(hwnd);
    }
}
fn detach(hwnd: HWND) {
    WATCH.set(None);
    REQUESTED.set(false);
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(handle), 1);
    }
}
unsafe extern "system" fn handle(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_CLOSE
        && let Some((_, ctx)) = WATCH.with_borrow(Clone::clone)
    {
        REQUESTED.set(true);
        ctx.request_repaint();
        return LRESULT(0);
    }
    if msg == WM_NCDESTROY {
        detach(hwnd);
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
    #[test]
    fn native_close_only_intercepted_while_viewing() {
        let ctx = Context::default();
        unsafe {
            let hwnd = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("Framebird"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                800,
                600,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            watch(&ctx, true);
            SendMessageW(hwnd, WM_CLOSE, None, None);
            assert!(IsWindow(Some(hwnd)).as_bool());
            assert!(take_request());
            assert!(!take_request());
            watch(&ctx, false);
            SendMessageW(hwnd, WM_CLOSE, None, None);
            assert!(!IsWindow(Some(hwnd)).as_bool());
        }
    }
}
