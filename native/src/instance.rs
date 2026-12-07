//! One running Keby at a time. The first process owns a named mutex and waits on a named event;
//! a second launch sets that event and exits, so the running one can come forward.

use windows::{
    core::w,
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE},
    },
};

/// True when this is the first instance. Otherwise the first one has been told to `on_activate`
/// and the caller should exit. `on_activate` runs on the UI thread.
pub fn first(on_activate: fn()) -> bool {
    unsafe {
        // Never closed: both handles live as long as the process does.
        let mutex = CreateMutexW(None, true, w!("Local\\KebyIslandNative"));
        if mutex.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
            if let Ok(event) = CreateEventW(None, false, false, w!("Local\\KebyIslandNative.Activate")) {
                let raw = event.0 as isize;
                std::thread::spawn(move || {
                    while WaitForSingleObject(HANDLE(raw as _), INFINITE) == WAIT_OBJECT_0 {
                        // Fails before the UI backend exists or after quit; the next signal retries.
                        let _ = slint::invoke_from_event_loop(on_activate);
                    }
                });
            }
            return true;
        }
        if mutex.is_err() {
            // Can't tell: better two islands than none.
            return true;
        }
        match OpenEventW(EVENT_MODIFY_STATE, false, w!("Local\\KebyIslandNative.Activate")) {
            Ok(event) => {
                let _ = SetEvent(event);
            }
            Err(e) => log::warn!("couldn't reach the running Keby: {e}"),
        }
        false
    }
}
