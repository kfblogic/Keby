//! File drops onto the island (Windows).
//!
//! WebView2 paints the page in windows owned by its *browser process*. OLE only
//! walks up to drop targets registered in the same process as the window under
//! the cursor, so wry's target on the host window is never reached and Explorer
//! shows "no drop" (tauri-apps/wry#1639). We register our own `IDropTarget` on
//! every window under the island root, including the browser-process ones.
//!
//! Only paths are read. Nothing is opened, copied, moved or executed here.

use std::{cell::Cell, cell::RefCell, collections::HashSet, ffi::OsString, os::windows::ffi::OsStringExt};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::{
    core::{implement, w, BOOL, Ref, Result},
    Win32::{
        Foundation::{HWND, LPARAM, POINTL},
        System::{
            Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::{
                IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Shell::{DragQueryFileW, HDROP},
            WindowsAndMessaging::{EnumChildWindows, GetPropW},
        },
    },
};

pub const EVENT: &str = "island://drag";

/// `right`: the cursor is on the island's right half (the convert zone, when shown).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DragEvent {
    Enter { paths: Vec<String>, right: bool },
    Over { right: bool },
    Leave,
    Drop { paths: Vec<String>, right: bool },
}

#[implement(IDropTarget)]
struct Target {
    app: AppHandle,
    // Non-file drags (text, links) are refused and produce no events.
    active: Cell<bool>,
    // Last half reported, so DragOver only emits when it changes.
    right: Cell<bool>,
}

impl Target {
    /// Whether screen point `pt` is right of the island's centre (the pill is centred in its window).
    fn is_right(&self, pt: &POINTL) -> bool {
        crate::island::window(&self.app)
            .and_then(|w| Ok((w.outer_position()?, w.outer_size()?)))
            .map(|(pos, size)| pt.x > pos.x + size.width as i32 / 2)
            .unwrap_or(false)
    }

    fn emit(&self, e: DragEvent) {
        if let Err(err) = self.app.emit_to(crate::island::LABEL, EVENT, e) {
            log::warn!("drag event emit failed: {err}");
        }
    }
}

fn file_paths(data: Ref<'_, IDataObject>) -> Option<Vec<String>> {
    let data = data.as_ref()?;
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let mut medium = data.GetData(&fmt).ok()?;
        let hdrop = HDROP(medium.u.hGlobal.0 as _);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let paths = (0..count)
            .map(|i| {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                OsString::from_wide(&buf[..len]).to_string_lossy().into_owned()
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        Some(paths)
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // Ignore our own drag-out passing back over the island.
        let ours = crate::shell::DRAGGING_OUT.load(std::sync::atomic::Ordering::SeqCst);
        let paths = file_paths(data).filter(|_| !ours);
        self.active.set(paths.is_some());
        unsafe { *effect = if paths.is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        if let Some(paths) = paths {
            let right = self.is_right(pt);
            self.right.set(right);
            self.emit(DragEvent::Enter { paths, right });
        }
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = if self.active.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        if self.active.get() {
            let right = self.is_right(pt);
            if self.right.replace(right) != right {
                self.emit(DragEvent::Over { right });
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.active.replace(false) {
            self.emit(DragEvent::Leave);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let paths = file_paths(data).filter(|_| self.active.replace(false));
        unsafe { *effect = if paths.is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        if let Some(paths) = paths {
            self.emit(DragEvent::Drop { paths, right: self.is_right(pt) });
        }
        Ok(())
    }
}

thread_local! {
    // HWNDs that got our target at least once. Main (UI) thread only.
    static ARMED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static WALKING: Cell<bool> = const { Cell::new(false) };
}

struct Walk<'a> {
    app: &'a AppHandle,
}

unsafe extern "system" fn visit(hwnd: HWND, lp: LPARAM) -> BOOL {
    let walk = &*(lp.0 as *const Walk);
    let first_time = ARMED.with(|a| a.borrow_mut().insert(hwnd.0 as isize));
    // OLE stores the registered target in this window property.
    let has_target = !GetPropW(hwnd, w!("OleDropTargetInterface")).0.is_null();
    if first_time || !has_target {
        // First time: replace WebView2/wry's refusing target. Later: re-register
        // only if someone (Chromium) revoked ours, never mid-drag.
        let _ = RevokeDragDrop(hwnd);
        let target: IDropTarget = Target { app: walk.app.clone(), active: Cell::new(false), right: Cell::new(false) }.into();
        let r = RegisterDragDrop(hwnd, &target);
        log::debug!("drop target {:?} first={first_time} had={has_target} -> {r:?}", hwnd.0);
    }
    true.into()
}

/// Register drop targets under `root`. Must run on the UI thread. Idempotent.
pub fn arm(app: &AppHandle, root: isize) {
    // RegisterDragDrop on a cross-process window can pump messages; don't recurse.
    if WALKING.with(|w| w.replace(true)) {
        return;
    }
    let walk = Walk { app };
    unsafe {
        let _ = EnumChildWindows(Some(HWND(root as _)), Some(visit), LPARAM(&walk as *const _ as isize));
    }
    WALKING.with(|w| w.set(false));
}

/// WebView2 attaches (and Chromium re-registers) its windows asynchronously, so
/// re-check periodically.
// ponytail: 2s poll; a SetWinEventHook(EVENT_OBJECT_CREATE) on the browser pid if
// drops right after a WebView2 GPU/renderer restart must work instantly.
pub fn watch(app: AppHandle, root: isize) {
    std::thread::spawn(move || loop {
        let a = app.clone();
        if app.run_on_main_thread(move || arm(&a, root)).is_err() {
            break; // event loop gone: app is shutting down
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    });
}
