//! Native OLE `IDropTarget` for the Slint island window (Windows).
//!
//! Attaches to the island's HWND (and any child windows) so dragging files from
//! Explorer or other apps onto the notch opens Drop mode and delivers file paths.
//! Tracks cursor `(x, y)` during `DragOver` so Feature 13 (Convert) can split the
//! drop pill into left = Shelf / right = Convert.
//!
//! Only file paths are read (`CF_HDROP`). Nothing is opened, copied, moved, or executed here.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use windows::{
    core::{implement, w, BOOL, Ref, Result},
    Win32::{
        Foundation::{HWND, LPARAM, POINTL, RECT},
        System::{
            Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::{
                IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
                RevokeDragDrop, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Shell::{DragQueryFileW, HDROP},
            WindowsAndMessaging::{EnumChildWindows, GetPropW, GetWindowRect},
        },
    },
};

/// Which half of the drop pill the cursor is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DropZone {
    #[default]
    Shelf,
    Convert,
}

/// Drag lifecycle events delivered to the UI via `slint::invoke_from_event_loop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragMsg {
    Enter { paths: Vec<String>, zone: DropZone, x: i32, y: i32 },
    Over { zone: DropZone, x: i32, y: i32 },
    Leave,
    Drop { paths: Vec<String>, zone: DropZone, x: i32, y: i32 },
}

/// Callback invoked on the Slint event loop for each drag event.
pub type DragHandler = Arc<dyn Fn(DragMsg) + Send + Sync>;

/// Determine which drop zone a screen point `(x, y)` lands in for an island window
/// spanning `[win_left, win_left + win_width)`.
///
/// When `convert_enabled` is false, the entire pill is `DropZone::Shelf`.
/// When `convert_enabled` is true, strictly right of the horizontal centre is `DropZone::Convert`.
pub fn zone_for_point(
    x: i32,
    _y: i32,
    win_left: i32,
    win_width: i32,
    convert_enabled: bool,
) -> DropZone {
    if convert_enabled && win_width > 0 && x > win_left + win_width / 2 {
        DropZone::Convert
    } else {
        DropZone::Shelf
    }
}

#[implement(IDropTarget)]
struct Target {
    root: isize,
    convert_enabled: Arc<AtomicBool>,
    handler: DragHandler,
    /// Non-file drags (text, links) are refused and produce no events.
    active: Cell<bool>,
    /// Last zone reported, so DragOver only notifies when it changes.
    zone: Cell<DropZone>,
}

impl Target {
    fn zone_at(&self, pt: &POINTL) -> DropZone {
        let convert = self.convert_enabled.load(Ordering::Relaxed);
        if !convert {
            return DropZone::Shelf;
        }
        let mut rect = RECT::default();
        let ok = unsafe { GetWindowRect(HWND(self.root as _), &mut rect).is_ok() };
        if !ok {
            return DropZone::Shelf;
        }
        zone_for_point(pt.x, pt.y, rect.left, rect.right - rect.left, true)
    }

    fn dispatch(&self, msg: DragMsg) {
        let handler = self.handler.clone();
        // Post onto Slint's event loop so re-entrant OLE drag pumps never collide with RefCells.
        let _ = slint::invoke_from_event_loop(move || handler(msg));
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
        let paths: Vec<String> = (0..count)
            .map(|i| {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                OsString::from_wide(&buf[..len]).to_string_lossy().into_owned()
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        (!paths.is_empty()).then_some(paths)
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
        let ours = crate::shell::is_dragging_out();
        let paths = file_paths(data).filter(|_| !ours);
        self.active.set(paths.is_some());
        unsafe {
            *effect = if paths.is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        if let Some(paths) = paths {
            let zone = self.zone_at(pt);
            self.zone.set(zone);
            self.dispatch(DragMsg::Enter { paths, zone, x: pt.x, y: pt.y });
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            *effect = if self.active.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        if self.active.get() {
            let zone = self.zone_at(pt);
            if self.zone.replace(zone) != zone {
                self.dispatch(DragMsg::Over { zone, x: pt.x, y: pt.y });
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.active.replace(false) {
            self.dispatch(DragMsg::Leave);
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
        unsafe {
            *effect = if paths.is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        if let Some(paths) = paths {
            let zone = self.zone_at(pt);
            self.dispatch(DragMsg::Drop { paths, zone, x: pt.x, y: pt.y });
        }
        Ok(())
    }
}

thread_local! {
    // HWNDs that received our target at least once. UI thread only.
    static ARMED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static WALKING: Cell<bool> = const { Cell::new(false) };
}

struct Walk<'a> {
    root: isize,
    convert_enabled: &'a Arc<AtomicBool>,
    handler: &'a DragHandler,
}

unsafe fn arm_hwnd(hwnd: HWND, walk: &Walk<'_>) {
    let first_time = ARMED.with(|a| a.borrow_mut().insert(hwnd.0 as isize));
    // OLE stores the registered target in this window property.
    let has_target = !GetPropW(hwnd, w!("OleDropTargetInterface")).0.is_null();
    if first_time || !has_target {
        let _ = RevokeDragDrop(hwnd);
        let target: IDropTarget = Target {
            root: walk.root,
            convert_enabled: walk.convert_enabled.clone(),
            handler: walk.handler.clone(),
            active: Cell::new(false),
            zone: Cell::new(DropZone::Shelf),
        }
        .into();
        let r = RegisterDragDrop(hwnd, &target);
        log::debug!("drop target {:?} first={first_time} had={has_target} -> {r:?}", hwnd.0);
    }
}

unsafe extern "system" fn visit(hwnd: HWND, lp: LPARAM) -> BOOL {
    let walk = &*(lp.0 as *const Walk<'_>);
    arm_hwnd(hwnd, walk);
    true.into()
}

/// Register the OLE drop target on `root` and any child HWNDs.
/// Must run on the UI thread (idempotent).
pub fn arm(root: HWND, convert_enabled: Arc<AtomicBool>, handler: DragHandler) {
    if WALKING.with(|w| w.replace(true)) {
        return;
    }
    unsafe {
        // RegisterDragDrop requires OLE on the window's STA thread; S_FALSE is fine.
        let _ = OleInitialize(None);
        let walk = Walk { root: root.0 as isize, convert_enabled: &convert_enabled, handler: &handler };
        arm_hwnd(root, &walk);
        let _ = EnumChildWindows(Some(root), Some(visit), LPARAM(&walk as *const _ as isize));
    }
    WALKING.with(|w| w.set(false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_is_always_shelf_when_convert_disabled() {
        assert_eq!(zone_for_point(0, 10, 100, 1000, false), DropZone::Shelf);
        assert_eq!(zone_for_point(600, 10, 100, 1000, false), DropZone::Shelf);
        assert_eq!(zone_for_point(950, 10, 100, 1000, false), DropZone::Shelf);
    }

    #[test]
    fn zone_splits_left_and_right_when_convert_enabled() {
        // Window [100, 1100), horizontal centre = 600.
        assert_eq!(zone_for_point(100, 20, 100, 1000, true), DropZone::Shelf);
        assert_eq!(zone_for_point(599, 20, 100, 1000, true), DropZone::Shelf);
        assert_eq!(zone_for_point(600, 20, 100, 1000, true), DropZone::Shelf);
        assert_eq!(zone_for_point(601, 20, 100, 1000, true), DropZone::Convert);
        assert_eq!(zone_for_point(1099, 20, 100, 1000, true), DropZone::Convert);
    }

    #[test]
    fn zone_handles_negative_monitor_coordinates_and_zero_width() {
        // Secondary monitor to the left of primary: [-1920, -920), centre = -1420.
        assert_eq!(zone_for_point(-1600, 0, -1920, 1000, true), DropZone::Shelf);
        assert_eq!(zone_for_point(-1420, 0, -1920, 1000, true), DropZone::Shelf);
        assert_eq!(zone_for_point(-1419, 0, -1920, 1000, true), DropZone::Convert);

        // Degenerate window width falls back safely to Shelf.
        assert_eq!(zone_for_point(500, 0, 0, 0, true), DropZone::Shelf);
        assert_eq!(zone_for_point(500, 0, 0, -100, true), DropZone::Shelf);
    }
}
