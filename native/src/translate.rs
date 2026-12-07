//! Ephemeral WebView2 translator tab (`Terjemah`) hosted on a raw Win32 child HWND.
//!
//! Zero idle RAM overhead: WebView2 is NEVER initialized at startup. The child HWND,
//! WebView2 environment and controller are created only when `TAB_TRANSLATE` is active
//! in `IslandMode::Expanded`, and destroyed immediately when the user switches tabs,
//! collapses the island, or closes the app.

use std::{
    ffi::c_void,
    iter::once,
    path::PathBuf,
    sync::Once,
};

use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    FocusChangedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    },
};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::HBRUSH,
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, IsWindow,
                RegisterClassExW, SetWindowLongPtrW, SetWindowPos, CS_HREDRAW, CS_VREDRAW,
                GWL_EXSTYLE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
                SWP_SHOWWINDOW, WINDOW_EX_STYLE, WM_ERASEBKGND, WNDCLASSEXW, WS_CHILD,
                WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
            },
        },
    },
};

use crate::{
    island::Island,
    layout::Size,
    paths,
    settings::Language,
    strings::{t, tv},
    RailTab, TranslateView,
};

/// Rail tab ID for Terjemah (Music=0, Clipboard=1, Shelf=2, Calendar=3, Weather=4, Notify=5, Timer=6, Convert=7, Claude=8).
pub const TAB_TRANSLATE: i32 = 9;

/// Stroke SVG path (24x24 grid) for the Translate tab icon.
pub const RAIL_ICON: &str =
    "M4 6h9M8.5 4v2M5.5 6c0 4 2.5 7 6 8.5M11.5 6c-.8 3-3 6-6.5 8.5M13.5 20l3.5-9 3.5 9M14.7 17h4.6";

/// Roomy expanded panel size for the web translator (matches Calendar; fits `window_size()` up to 1.5x).
pub const PANEL_SIZE: Size = Size { width: 620.0, height: 416.0 };

/// Layout constants matching `pill.slint` and `translate.slint` (logical px).
pub const PANEL_PAD_X: f64 = 16.0;
pub const PANEL_TOP: f64 = 46.0;
pub const PANEL_PAD_BOTTOM: f64 = 16.0;
pub const TOOLBAR_HEIGHT: f64 = 30.0;
pub const TOOLBAR_GAP: f64 = 8.0;
pub const VIEWPORT_TOP_OFFSET: f64 = PANEL_TOP + TOOLBAR_HEIGHT + TOOLBAR_GAP;

/// `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)` — returned by WebView2 loader when Runtime is missing.
const HRESULT_FILE_NOT_FOUND: i32 = 0x8007_0002_u32 as i32;

static REGISTER_CLASS: Once = Once::new();

pub fn panel_size(k: f64) -> Size {
    Size { width: (PANEL_SIZE.width * k).round(), height: (PANEL_SIZE.height * k).round() }
}

pub fn rail_tab(lang: Language) -> RailTab {
    RailTab {
        id: TAB_TRANSLATE,
        label: t(lang, "island.tab.translate").into(),
        icon: RAIL_ICON.into(),
    }
}

/// WebView2 profile folder kept locally under Keby's data directory.
pub fn user_data_dir() -> PathBuf {
    paths::data_dir().join("webview2-translate")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Engine {
    #[default]
    Google,
    DeepL,
}

impl Engine {
    pub fn id(self) -> &'static str {
        match self {
            Engine::Google => "google",
            Engine::DeepL => "deepl",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Engine::Google => "Google Translate",
            Engine::DeepL => "DeepL",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Engine::Google => "https://translate.google.com/",
            Engine::DeepL => "https://www.deepl.com/translator",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "google" => Some(Engine::Google),
            "deepl" => Some(Engine::DeepL),
            _ => None,
        }
    }
}

/// Validates that `url` is a clean `http://` or `https://` URL before navigating or opening externally.
pub fn validate_url(url: &str) -> Result<&str, &'static str> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err("invalid url");
    }
    if let Some(rest) = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://")) {
        if !rest.is_empty() && !rest.starts_with('/') {
            return Ok(trimmed);
        }
    }
    Err("unsupported url scheme")
}

/// Opens a validated `http(s)` URL in the user's default browser via `explorer.exe`.
pub fn open_external(url: &str) -> Result<(), String> {
    let valid = validate_url(url).map_err(str::to_string)?;
    std::process::Command::new("explorer.exe")
        .arg(valid)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Physical client-area rectangle for the child HWND inside the island window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Computes the physical client rectangle of the Translate viewport inside `IslandWindow`.
pub fn viewport_rect(win_width: f64, panel: Size, top_gap: f64, dpi_scale: f64) -> ChildRect {
    let scale = if dpi_scale.is_finite() && dpi_scale > 0.0 { dpi_scale } else { 1.0 };
    let body_x = (win_width - panel.width) / 2.0;
    let log_x = body_x + PANEL_PAD_X;
    let log_y = top_gap + VIEWPORT_TOP_OFFSET;
    let log_w = (panel.width - 2.0 * PANEL_PAD_X).max(1.0);
    let log_h = (panel.height - VIEWPORT_TOP_OFFSET - PANEL_PAD_BOTTOM).max(1.0);
    ChildRect {
        x: (log_x * scale).round() as i32,
        y: (log_y * scale).round() as i32,
        width: (log_w * scale).round().max(1.0) as i32,
        height: (log_h * scale).round().max(1.0) as i32,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Loading,
    Ready,
    Error,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Idle => "idle",
            Status::Loading => "loading",
            Status::Ready => "ready",
            Status::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    RuntimeMissing,
    InitFailed,
    NavigationFailed,
}

pub fn classify_init_hresult(code: i32) -> ErrorKind {
    if code == HRESULT_FILE_NOT_FOUND {
        ErrorKind::RuntimeMissing
    } else {
        ErrorKind::InitFailed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    None,
    Mount { generation: u64, rect: ChildRect },
    Resize { rect: ChildRect },
    Destroy,
}

/// Live Win32 child HWND + WebView2 controller. Exists ONLY while `TAB_TRANSLATE` is open & expanded.
pub struct WebViewHost {
    child_hwnd: HWND,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    visible: bool,
}

impl WebViewHost {
    fn create_child(parent: HWND, rect: ChildRect) -> Result<Self, String> {
        register_host_class();
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("KebyTranslateHost"),
                w!(""),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                Some(parent),
                None,
                None,
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        Ok(Self { child_hwnd: hwnd, controller: None, webview: None, visible: false })
    }

    pub fn child_hwnd(&self) -> HWND {
        self.child_hwnd
    }

    pub fn resize(&self, rect: ChildRect) {
        unsafe {
            if !self.child_hwnd.is_invalid() && IsWindow(Some(self.child_hwnd)).as_bool() {
                let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
                flags |= if self.visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
                let _ = SetWindowPos(self.child_hwnd, None, rect.x, rect.y, rect.width, rect.height, flags);
            }
            if let Some(ctrl) = &self.controller {
                let _ = ctrl.SetBounds(RECT { left: 0, top: 0, right: rect.width, bottom: rect.height });
            }
        }
    }

    pub fn navigate(&self, url: &str) -> bool {
        let Ok(valid) = validate_url(url) else { return false };
        let Some(wv) = &self.webview else { return false };
        unsafe { wv.Navigate(&HSTRING::from(valid)).is_ok() }
    }

    pub fn reload(&self) -> bool {
        let Some(wv) = &self.webview else { return false };
        unsafe { wv.Reload().is_ok() }
    }

    pub fn has_controller(&self) -> bool {
        self.controller.is_some()
    }

    pub fn destroy(&mut self) {
        if let Some(ctrl) = self.controller.take() {
            unsafe {
                let _ = ctrl.SetIsVisible(false);
                let _ = ctrl.Close();
            }
        }
        self.webview = None;
        self.visible = false;
        if !self.child_hwnd.is_invalid() {
            unsafe {
                if IsWindow(Some(self.child_hwnd)).as_bool() {
                    let _ = SetWindowPos(
                        self.child_hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW,
                    );
                    let _ = DestroyWindow(self.child_hwnd);
                }
            }
            self.child_hwnd = HWND(std::ptr::null_mut());
        }
    }
}

impl Drop for WebViewHost {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Ephemeral state for the Translate tab. Starts completely idle with zero WebView2 allocations.
#[derive(Default)]
pub struct TranslateState {
    pub engine: Engine,
    pub status: Status,
    pub error: Option<ErrorKind>,
    pub error_detail: String,
    pub generation: u64,
    pub mounted: bool,
    pub focused: bool,
    pub last_rect: Option<ChildRect>,
    host: Option<WebViewHost>,
}

impl TranslateState {
    /// Plans the next lifecycle action based on whether the Translate tab is currently open & expanded.
    pub fn plan_sync(&mut self, active: bool, rect: ChildRect) -> SyncAction {
        if !active {
            if self.mounted || self.status != Status::Idle || self.focused || self.host.is_some() {
                self.generation = self.generation.wrapping_add(1);
                self.mounted = false;
                self.focused = false;
                self.status = Status::Idle;
                self.error = None;
                self.error_detail.clear();
                self.last_rect = None;
                return SyncAction::Destroy;
            }
            return SyncAction::None;
        }
        if !self.mounted {
            self.generation = self.generation.wrapping_add(1);
            self.mounted = true;
            self.focused = false;
            self.status = Status::Loading;
            self.error = None;
            self.error_detail.clear();
            self.last_rect = Some(rect);
            return SyncAction::Mount { generation: self.generation, rect };
        }
        if self.last_rect != Some(rect) {
            self.last_rect = Some(rect);
            return SyncAction::Resize { rect };
        }
        SyncAction::None
    }

    /// Forces a fresh mount on retry (for example after an initialization error).
    pub fn force_remount(&mut self, rect: ChildRect) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.mounted = true;
        self.focused = false;
        self.status = Status::Loading;
        self.error = None;
        self.error_detail.clear();
        self.last_rect = Some(rect);
        self.generation
    }

    pub fn set_engine(&mut self, engine: Engine) -> bool {
        if self.engine == engine {
            return false;
        }
        self.engine = engine;
        if self.mounted && self.status != Status::Error {
            self.status = Status::Loading;
        }
        true
    }

    pub fn current_url(&self) -> &'static str {
        self.engine.url()
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.mounted && self.generation == generation
    }

    /// Guard for async controller creation completion. Returns `false` if stale (caller must close controller).
    pub fn on_controller_ready(&mut self, generation: u64) -> bool {
        self.is_current(generation)
    }

    pub fn on_navigation_starting(&mut self, generation: u64) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        self.status = Status::Loading;
        self.error = None;
        self.error_detail.clear();
        true
    }

    pub fn on_navigation_completed(&mut self, generation: u64, success: bool, err_code: Option<i32>) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        if success {
            self.status = Status::Ready;
            self.error = None;
            self.error_detail.clear();
        } else {
            self.status = Status::Error;
            self.error = Some(ErrorKind::NavigationFailed);
            self.error_detail = err_code.map(|c| format!("code {c}")).unwrap_or_else(|| "network".into());
        }
        true
    }

    pub fn on_init_failed(&mut self, generation: u64, kind: ErrorKind, detail: String) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        self.status = Status::Error;
        self.error = Some(kind);
        self.error_detail = detail;
        true
    }

    pub fn on_focus_changed(&mut self, generation: u64, focused: bool) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        self.focused = focused;
        true
    }

    pub fn is_focused(&self) -> bool {
        self.mounted && self.focused
    }

    pub fn set_host(&mut self, host: WebViewHost) {
        self.host = Some(host);
    }

    pub fn host(&self) -> Option<&WebViewHost> {
        self.host.as_ref()
    }

    pub fn take_host(&mut self) -> Option<WebViewHost> {
        self.host.take()
    }
}

/// Builds the localized Slint `TranslateView` for the current state.
pub fn view(lang: Language, state: &TranslateState) -> TranslateView {
    let status_key = match state.status {
        Status::Idle => "translate.status.idle",
        Status::Loading => "translate.status.loading",
        Status::Ready => "translate.status.ready",
        Status::Error => "translate.status.error",
    };
    let (error_title, error_hint) = match state.error {
        Some(ErrorKind::RuntimeMissing) => (
            t(lang, "translate.errRuntimeTitle").to_string(),
            t(lang, "translate.errRuntimeHint").to_string(),
        ),
        Some(ErrorKind::InitFailed) => (
            t(lang, "translate.errInitTitle").to_string(),
            tv(
                lang,
                "translate.errInitHint",
                &[("reason", if state.error_detail.is_empty() { "unknown" } else { &state.error_detail })],
            ),
        ),
        Some(ErrorKind::NavigationFailed) => (
            t(lang, "translate.errNavTitle").to_string(),
            tv(
                lang,
                "translate.errNavHint",
                &[("reason", if state.error_detail.is_empty() { "network" } else { &state.error_detail })],
            ),
        ),
        None => (String::new(), String::new()),
    };
    TranslateView {
        engine: state.engine.id().into(),
        status: state.status.as_str().into(),
        status_label: t(lang, status_key).into(),
        error_title: error_title.into(),
        error_hint: error_hint.into(),
        loading_hint: tv(lang, "translate.loadingHint", &[("name", state.engine.display_name())]).into(),
        l_google: t(lang, "translate.google").into(),
        l_deepl: t(lang, "translate.deepl").into(),
        l_reload: t(lang, "translate.reload").into(),
        l_open_browser: t(lang, "translate.openBrowser").into(),
        l_retry: t(lang, "translate.retry").into(),
    }
}

// ---------- Win32 & WebView2 mounting ----------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(once(0)).collect()
}

unsafe extern "system" fn host_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn register_host_class() {
    REGISTER_CLASS.call_once(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(host_wnd_proc),
            hbrBackground: HBRUSH::default(),
            lpszClassName: w!("KebyTranslateHost"),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });
}

/// Toggles `WS_EX_NOACTIVATE` without stealing foreground focus, so clicking inside WebView2 activates
/// the island naturally for typing while hovering the tab does not steal focus from the user's app.
pub fn set_activatable_passive(island: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(island, GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        let want = if on { ex & !bit } else { ex | bit };
        if want != ex {
            SetWindowLongPtrW(island, GWL_EXSTYLE, want);
        }
    }
}

/// Returns the DPI scale factor of `hwnd` (1.0 at 96 DPI).
pub fn dpi_scale(hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 }
}

/// Creates the child HWND and kicks off asynchronous WebView2 environment/controller creation.
/// Call on the UI thread without holding any `RefCell` borrow on `TranslateState`.
pub fn mount(parent: HWND, rect: ChildRect, generation: u64) -> Result<WebViewHost, (ErrorKind, String)> {
    let host = WebViewHost::create_child(parent, rect).map_err(|e| (ErrorKind::InitFailed, e))?;
    let child_raw = host.child_hwnd().0 as isize;

    let data_dir = user_data_dir();
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        log::warn!("translate user-data dir failed: {e}");
    }
    let wide_dir = wide(&data_dir.to_string_lossy());

    let env_handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |res, env| {
        if let Err(e) = res {
            let code = e.code().0;
            Island::with(|i| i.translate_init_failed(generation, classify_init_hresult(code), format!("0x{:08x}", code as u32)));
            return Ok(());
        }
        let Some(env) = env else {
            Island::with(|i| i.translate_init_failed(generation, ErrorKind::InitFailed, "null environment".into()));
            return Ok(());
        };
        let mut still_current = false;
        Island::with(|i| still_current = i.translate_is_current(generation));
        let child_hwnd = HWND(child_raw as *mut c_void);
        if !still_current || !unsafe { IsWindow(Some(child_hwnd)).as_bool() } {
            return Ok(());
        }
        let ctrl_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |res, ctrl| {
            if let Err(e) = res {
                let code = e.code().0;
                Island::with(|i| i.translate_init_failed(generation, classify_init_hresult(code), format!("0x{:08x}", code as u32)));
                return Ok(());
            }
            let Some(ctrl) = ctrl else {
                Island::with(|i| i.translate_init_failed(generation, ErrorKind::InitFailed, "null controller".into()));
                return Ok(());
            };
            Island::with(|i| i.translate_controller_ready(generation, ctrl));
            Ok(())
        }));
        if let Err(e) = unsafe { env.CreateCoreWebView2Controller(child_hwnd, &ctrl_handler) } {
            let code = e.code().0;
            Island::with(|i| i.translate_init_failed(generation, classify_init_hresult(code), format!("0x{:08x}", code as u32)));
        }
        Ok(())
    }));

    if let Err(e) = unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(wide_dir.as_ptr()),
            None,
            &env_handler,
        )
    } {
        let code = e.code().0;
        return Err((classify_init_hresult(code), format!("0x{:08x}", code as u32)));
    }

    Ok(host)
}

/// Attaches a newly created `ICoreWebView2Controller` to `host`, wires events, navigates to `url`,
/// and reveals the child HWND. Returns `Err` if setting up the controller failed.
pub fn attach_controller(
    host: &mut WebViewHost,
    controller: ICoreWebView2Controller,
    rect: ChildRect,
    url: &str,
    generation: u64,
) -> Result<(), (ErrorKind, String)> {
    unsafe {
        let _ = controller.SetBounds(RECT { left: 0, top: 0, right: rect.width, bottom: rect.height });

        let mut token = 0i64;
        let got_focus = FocusChangedEventHandler::create(Box::new(move |_, _| {
            Island::with(|i| i.translate_focus_changed(generation, true));
            Ok(())
        }));
        let _ = controller.add_GotFocus(&got_focus, &mut token);

        let lost_focus = FocusChangedEventHandler::create(Box::new(move |_, _| {
            Island::with(|i| i.translate_focus_changed(generation, false));
            Ok(())
        }));
        let _ = controller.add_LostFocus(&lost_focus, &mut token);

        let webview = controller.CoreWebView2().map_err(|e| (ErrorKind::InitFailed, e.to_string()))?;
        if let Ok(settings) = webview.Settings() {
            let _ = settings.SetIsStatusBarEnabled(false);
            let _ = settings.SetAreDevToolsEnabled(false);
            let _ = settings.SetAreDefaultContextMenusEnabled(true);
        }

        let nav_start = NavigationStartingEventHandler::create(Box::new(move |_, _| {
            Island::with(|i| i.translate_nav_starting(generation));
            Ok(())
        }));
        let _ = webview.add_NavigationStarting(&nav_start, &mut token);

        let nav_done = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            let (ok, err_code) = if let Some(a) = args {
                let mut success = windows::core::BOOL(0);
                let _ = a.IsSuccess(&mut success);
                if success.as_bool() {
                    (true, None)
                } else {
                    let mut status = webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS(0);
                    let _ = a.WebErrorStatus(&mut status);
                    (false, Some(status.0))
                }
            } else {
                (false, None)
            };
            Island::with(|i| i.translate_nav_completed(generation, ok, err_code));
            Ok(())
        }));
        let _ = webview.add_NavigationCompleted(&nav_done, &mut token);

        // Redirect popups (target="_blank") to the user's browser instead of spawning extra WebView2 windows.
        let new_win = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                let _ = a.SetHandled(true);
                let mut uri = PWSTR::null();
                if a.Uri(&mut uri).is_ok() && !uri.is_null() {
                    let s = webview2_com::take_pwstr(uri);
                    let _ = open_external(&s);
                }
            }
            Ok(())
        }));
        let _ = webview.add_NewWindowRequested(&new_win, &mut token);

        let valid = validate_url(url).map_err(|e| (ErrorKind::InitFailed, e.to_string()))?;
        webview.Navigate(&HSTRING::from(valid)).map_err(|e| (ErrorKind::InitFailed, e.to_string()))?;
        let _ = controller.SetIsVisible(true);

        host.visible = true;
        if !host.child_hwnd.is_invalid() && IsWindow(Some(host.child_hwnd)).as_bool() {
            let _ = SetWindowPos(
                host.child_hwnd,
                None,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        host.controller = Some(controller);
        host.webview = Some(webview);
    }
    Ok(())
}

/// Safely closes and drops a stale controller that arrived after the tab closed.
pub fn close_stale_controller(controller: ICoreWebView2Controller) {
    unsafe {
        let _ = controller.SetIsVisible(false);
        let _ = controller.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{window_size, FLOAT_TOP};
    use crate::settings::Language::{En, Id};

    #[test]
    fn viewport_rect_scales_across_dpi_and_notch_vs_floating() {
        let win_w = window_size().width; // 1130.0
        let p1 = panel_size(1.0); // 620 x 416
        assert_eq!(p1, Size { width: 620.0, height: 416.0 });

        // Notch (top_gap = 0), 100% DPI:
        // body_x = (1130 - 620) / 2 = 255; x = 255 + 16 = 271; y = 84; w = 588; h = 316.
        let r_notch = viewport_rect(win_w, p1, 0.0, 1.0);
        assert_eq!(r_notch, ChildRect { x: 271, y: 84, width: 588, height: 316 });

        // Floating (top_gap = 8), 125% DPI:
        // y_log = 92 -> 92 * 1.25 = 115; x_log = 271 -> 338.75 -> 339; w = 735; h = 395.
        let r_float = viewport_rect(win_w, p1, FLOAT_TOP, 1.25);
        assert_eq!(r_float, ChildRect { x: 339, y: 115, width: 735, height: 395 });

        // 1.5x scale factor at 150% DPI:
        let p15 = panel_size(1.5); // 930 x 624
        let r_big = viewport_rect(win_w, p15, 0.0, 1.5);
        // body_x = (1130 - 930) / 2 = 100; log_x = 116 -> 174; log_y = 84 -> 126;
        // log_w = 898 -> 1347; log_h = 524 -> 786.
        assert_eq!(r_big, ChildRect { x: 174, y: 126, width: 1347, height: 786 });

        // Zero / NaN DPI falls back safely to 1.0.
        assert_eq!(viewport_rect(win_w, p1, 0.0, 0.0), r_notch);
        assert_eq!(viewport_rect(win_w, p1, 0.0, f64::NAN), r_notch);
    }

    #[test]
    fn engine_switching_and_url_validation() {
        assert_eq!(Engine::parse("google"), Some(Engine::Google));
        assert_eq!(Engine::parse("DeepL"), Some(Engine::DeepL));
        assert_eq!(Engine::parse("unknown"), None);
        assert!(validate_url(Engine::Google.url()).is_ok());
        assert!(validate_url(Engine::DeepL.url()).is_ok());
        assert!(validate_url("http://localhost:8080/").is_ok());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_url("https://example.com/a b").is_err());
        assert!(validate_url("https://").is_err());
        assert!(validate_url("").is_err());

        let mut st = TranslateState::default();
        assert_eq!(st.engine, Engine::Google);
        assert!(!st.set_engine(Engine::Google));
        assert!(st.set_engine(Engine::DeepL));
        assert_eq!(st.current_url(), "https://www.deepl.com/translator");
    }

    #[test]
    fn ephemeral_lifecycle_mounts_resizes_and_destroys_cleanly() {
        let mut st = TranslateState::default();
        let r1 = ChildRect { x: 271, y: 84, width: 588, height: 316 };
        let r2 = ChildRect { x: 339, y: 115, width: 735, height: 395 };

        // Idle at startup: zero WebView2 work when inactive.
        assert_eq!(st.status, Status::Idle);
        assert_eq!(st.plan_sync(false, r1), SyncAction::None);

        // Opening Translate tab in Expanded mode mounts with generation 1.
        assert_eq!(st.plan_sync(true, r1), SyncAction::Mount { generation: 1, rect: r1 });
        assert_eq!(st.status, Status::Loading);
        assert!(st.mounted);

        // Same rect while active is a no-op.
        assert_eq!(st.plan_sync(true, r1), SyncAction::None);

        // DPI / floating change triggers Resize without remounting.
        assert_eq!(st.plan_sync(true, r2), SyncAction::Resize { rect: r2 });
        assert_eq!(st.generation, 1);

        // Collapsing island or switching away from TAB_TRANSLATE destroys immediately and bumps generation.
        assert_eq!(st.plan_sync(false, r2), SyncAction::Destroy);
        assert_eq!(st.status, Status::Idle);
        assert!(!st.mounted);
        assert!(!st.focused);
        assert_eq!(st.generation, 2);

        // Repeated inactive sync is a no-op.
        assert_eq!(st.plan_sync(false, r2), SyncAction::None);

        // Re-opening mounts fresh with generation 3.
        assert_eq!(st.plan_sync(true, r1), SyncAction::Mount { generation: 3, rect: r1 });
    }

    #[test]
    fn generation_guard_ignores_stale_async_callbacks() {
        let mut st = TranslateState::default();
        let rect = ChildRect { x: 271, y: 84, width: 588, height: 316 };
        let SyncAction::Mount { generation: gen1, .. } = st.plan_sync(true, rect) else {
            panic!("expected Mount");
        };

        // Tab closes before WebView2 finishes initializing.
        assert_eq!(st.plan_sync(false, rect), SyncAction::Destroy);

        // Stale callbacks from gen1 must all be rejected.
        assert!(!st.on_controller_ready(gen1));
        assert!(!st.on_navigation_completed(gen1, true, None));
        assert!(!st.on_init_failed(gen1, ErrorKind::RuntimeMissing, "missing".into()));
        assert!(!st.on_focus_changed(gen1, true));
        assert_eq!(st.status, Status::Idle);
        assert!(!st.is_focused());

        // Re-open with gen3: gen1 is still stale, gen3 is accepted.
        let SyncAction::Mount { generation: gen3, .. } = st.plan_sync(true, rect) else {
            panic!("expected Mount");
        };
        assert!(!st.on_controller_ready(gen1));
        assert!(st.on_controller_ready(gen3));
        assert!(st.on_focus_changed(gen3, true));
        assert!(st.is_focused());
        assert!(st.on_navigation_completed(gen3, true, None));
        assert_eq!(st.status, Status::Ready);
        assert!(st.on_navigation_starting(gen3));
        assert_eq!(st.status, Status::Loading);
        assert!(st.on_navigation_completed(gen3, false, Some(15)));
        assert_eq!(st.status, Status::Error);
        assert_eq!(st.error, Some(ErrorKind::NavigationFailed));
    }

    #[test]
    fn classifies_missing_runtime_and_formats_en_id_views() {
        assert_eq!(classify_init_hresult(HRESULT_FILE_NOT_FOUND), ErrorKind::RuntimeMissing);
        assert_eq!(classify_init_hresult(-1), ErrorKind::InitFailed);

        assert_eq!(rail_tab(En).label.as_str(), "Translate");
        assert_eq!(rail_tab(Id).label.as_str(), "Terjemah");
        assert_eq!(rail_tab(Id).id, TAB_TRANSLATE);
        assert!(user_data_dir().ends_with("webview2-translate"));

        let mut st = TranslateState::default();
        let rect = ChildRect { x: 271, y: 84, width: 588, height: 316 };
        let SyncAction::Mount { generation, .. } = st.plan_sync(true, rect) else {
            panic!("expected Mount");
        };

        let loading_en = view(En, &st);
        assert_eq!(loading_en.status, "loading");
        assert_eq!(loading_en.status_label, "Loading…");
        assert!(loading_en.loading_hint.contains("Google Translate"));

        st.set_engine(Engine::DeepL);
        let loading_id = view(Id, &st);
        assert_eq!(loading_id.engine, "deepl");
        assert!(loading_id.loading_hint.contains("DeepL"));

        st.on_init_failed(generation, ErrorKind::RuntimeMissing, "0x80070002".into());
        let err_en = view(En, &st);
        assert_eq!(err_en.status, "error");
        assert!(err_en.error_title.contains("WebView2 Runtime"));
        let err_id = view(Id, &st);
        assert!(err_id.error_title.contains("WebView2 Runtime"));
        assert!(err_id.error_hint.contains("browser"));

        st.on_init_failed(generation, ErrorKind::InitFailed, "0x80004005".into());
        assert!(view(En, &st).error_hint.contains("0x80004005"));

        st.on_navigation_completed(generation, false, Some(5));
        assert!(view(Id, &st).error_hint.contains("code 5"));

        st.on_navigation_completed(generation, true, None);
        let ready = view(Id, &st);
        assert_eq!(ready.status, "ready");
        assert_eq!(ready.status_label, "Siap");
        assert!(ready.error_title.is_empty());
    }
}
