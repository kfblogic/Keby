//! Pure native translator tab (`Terjemah`) backed by WinHTTP (`crate::http`) and Slint UI.
//!
//! Zero WebView2 / zero browser runtime: translates text via HTTPS GET on a background thread
//! and delivers results to the Slint event loop guarded by a monotonic generation counter.

use serde_json::Value;
use slint::{ModelRc, VecModel};

use crate::{
    clipboard,
    http::{encode_query, get_https, HttpError},
    island::Island,
    settings::Language,
    strings::{t, tv},
    RailTab, TranslateLangOption, TranslateView,
};

/// Rail tab ID for Terjemah (Music=0, Clipboard=1, Shelf=2, Calendar=3, Weather=4, Notify=5, Timer=6, Convert=7, Claude=8).
pub const TAB_TRANSLATE: i32 = 9;

/// Stroke SVG path (24x24 grid) for the Translate tab icon.
pub const RAIL_ICON: &str =
    "M4 6h9M8.5 4v2M5.5 6c0 4 2.5 7 6 8.5M11.5 6c-.8 3-3 6-6.5 8.5M13.5 20l3.5-9 3.5 9M14.7 17h4.6";

/// Short debounce delay before firing auto-translate after typing pauses.
pub const DEBOUNCE_MS: u64 = 450;
/// Duration of the green "Copied" flash after copying a translation.
pub const COPY_FLASH_MS: u64 = 1200;

const TRANSLATE_HOST: &str = "translate.googleapis.com";
const TRANSLATE_PATH: &str = "/translate_a/single";
const TRANSLATE_TIMEOUT_MS: i32 = 8_000;
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) KebyIsland/0.1";
/// Conservative encoded-query limit so WinHTTP GET URLs never hit OS/server URL length caps.
const MAX_QUERY_BYTES: usize = 6_000;

pub fn rail_tab(lang: Language) -> RailTab {
    RailTab {
        id: TAB_TRANSLATE,
        label: t(lang, "island.tab.translate").into(),
        icon: RAIL_ICON.into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangCode {
    Auto,
    En,
    Id,
    Ja,
    Ko,
    ZhCn,
    Ar,
    Es,
    Fr,
    De,
}

pub const SOURCE_LANGS: [LangCode; 10] = [
    LangCode::Auto,
    LangCode::En,
    LangCode::Id,
    LangCode::Ja,
    LangCode::Ko,
    LangCode::ZhCn,
    LangCode::Ar,
    LangCode::Es,
    LangCode::Fr,
    LangCode::De,
];

pub const TARGET_LANGS: [LangCode; 9] = [
    LangCode::En,
    LangCode::Id,
    LangCode::Ja,
    LangCode::Ko,
    LangCode::ZhCn,
    LangCode::Ar,
    LangCode::Es,
    LangCode::Fr,
    LangCode::De,
];

impl LangCode {
    pub fn code(self) -> &'static str {
        match self {
            LangCode::Auto => "auto",
            LangCode::En => "en",
            LangCode::Id => "id",
            LangCode::Ja => "ja",
            LangCode::Ko => "ko",
            LangCode::ZhCn => "zh-CN",
            LangCode::Ar => "ar",
            LangCode::Es => "es",
            LangCode::Fr => "fr",
            LangCode::De => "de",
        }
    }

    pub fn label(self, ui: Language) -> &'static str {
        let key = match self {
            LangCode::Auto => "translate.lang.auto",
            LangCode::En => "translate.lang.en",
            LangCode::Id => "translate.lang.id",
            LangCode::Ja => "translate.lang.ja",
            LangCode::Ko => "translate.lang.ko",
            LangCode::ZhCn => "translate.lang.zh-CN",
            LangCode::Ar => "translate.lang.ar",
            LangCode::Es => "translate.lang.es",
            LangCode::Fr => "translate.lang.fr",
            LangCode::De => "translate.lang.de",
        };
        t(ui, key)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(LangCode::Auto),
            "en" => Some(LangCode::En),
            "id" => Some(LangCode::Id),
            "ja" => Some(LangCode::Ja),
            "ko" => Some(LangCode::Ko),
            "zh-cn" | "zh" | "zh-hans" => Some(LangCode::ZhCn),
            "ar" => Some(LangCode::Ar),
            "es" => Some(LangCode::Es),
            "fr" => Some(LangCode::Fr),
            "de" => Some(LangCode::De),
            _ => None,
        }
    }

    pub fn is_target_valid(self) -> bool {
        self != LangCode::Auto
    }
}

/// Formats a detected ISO language code into a localized display name (or uppercase code if unlisted).
pub fn format_detected(code: &str, ui: Language) -> String {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(known) = LangCode::parse(trimmed).filter(|c| *c != LangCode::Auto) {
        known.label(ui).to_string()
    } else {
        trimmed.to_ascii_uppercase()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Picker {
    #[default]
    None,
    Source,
    Target,
}

impl Picker {
    pub fn as_str(self) -> &'static str {
        match self {
            Picker::None => "none",
            Picker::Source => "source",
            Picker::Target => "target",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "source" => Picker::Source,
            "target" => Picker::Target,
            _ => Picker::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Offline,
    Timeout,
    RateLimited,
    Service,
    Parse,
    TooLong,
    Clipboard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    pub text: String,
    pub detected_lang: Option<String>,
    pub transliteration: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateRequest {
    pub generation: u64,
    pub path_and_query: String,
}

/// Builds the percent-encoded request path & query for Google Translate's public JSON endpoint.
pub fn build_path_and_query(source: LangCode, target: LangCode, text: &str) -> String {
    let query = encode_query(&[
        ("client", "gtx"),
        ("sl", source.code()),
        ("tl", target.code()),
        ("dt", "t"),
        ("dt", "rm"),
        ("q", text),
    ]);
    format!("{TRANSLATE_PATH}?{query}")
}

/// Parses the JSON array returned by `translate.googleapis.com/translate_a/single`.
///
/// Layout: `root[0]` is an array of sentence segments `[translated, original, ...]` plus an
/// optional romanization/transliteration entry `[null, null, target_rm, source_rm]`;
/// `root[2]` is the detected source language code.
pub fn parse_response(body: &[u8]) -> Result<Translation, ErrorKind> {
    let root: Value = serde_json::from_slice(body).map_err(|_| ErrorKind::Parse)?;
    let arr = root.as_array().ok_or(ErrorKind::Parse)?;
    let segments = arr.first().and_then(Value::as_array).ok_or(ErrorKind::Parse)?;

    let mut translated = String::new();
    let mut target_rm = String::new();
    let mut source_rm = String::new();

    for seg in segments {
        let Some(items) = seg.as_array() else { continue };
        if let Some(piece) = items.first().and_then(Value::as_str) {
            translated.push_str(piece);
        } else {
            if let Some(rm) = items.get(2).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                if !target_rm.is_empty() {
                    target_rm.push(' ');
                }
                target_rm.push_str(rm);
            }
            if let Some(rm) = items.get(3).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                if !source_rm.is_empty() {
                    source_rm.push(' ');
                }
                source_rm.push_str(rm);
            }
        }
    }

    if translated.is_empty() {
        return Err(ErrorKind::Parse);
    }

    let detected_lang = arr
        .get(2)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let transliteration = if !target_rm.is_empty() && target_rm != translated {
        Some(target_rm)
    } else if !source_rm.is_empty() && source_rm != translated {
        Some(source_rm)
    } else {
        None
    };

    Ok(Translation { text: translated, detected_lang, transliteration })
}

/// Performs the synchronous HTTPS translation request via WinHTTP. Call on a background thread.
pub fn fetch_translation(path_and_query: &str) -> Result<Translation, ErrorKind> {
    let resp = get_https(TRANSLATE_HOST, path_and_query, USER_AGENT, TRANSLATE_TIMEOUT_MS).map_err(|e| match e {
        HttpError::Timeout => ErrorKind::Timeout,
        HttpError::Network(_) => ErrorKind::Offline,
    })?;
    if resp.status == 429 {
        return Err(ErrorKind::RateLimited);
    }
    if !(200..300).contains(&resp.status) {
        return Err(ErrorKind::Service);
    }
    parse_response(&resp.body)
}

/// Spawns a background WinHTTP request and posts the result back to the Slint event loop.
pub fn translate_async(req: TranslateRequest) {
    std::thread::spawn(move || {
        let res = fetch_translation(&req.path_and_query);
        let gen = req.generation;
        let _ = slint::invoke_from_event_loop(move || {
            Island::with(|i| i.translate_loaded(gen, res));
        });
    });
}

/// Copies translated text onto the Windows clipboard (`CF_UNICODETEXT`).
pub fn copy_to_clipboard(text: &str, lang: Language) -> Result<(), ErrorKind> {
    if text.is_empty() {
        return Err(ErrorKind::Clipboard);
    }
    clipboard::write_clipboard_text(text, lang).map_err(|_| ErrorKind::Clipboard)
}

pub struct TranslateState {
    pub source_lang: LangCode,
    pub target_lang: LangCode,
    pub source_text: String,
    pub translated_text: String,
    pub transliteration: String,
    pub detected_lang: Option<String>,
    pub status: Status,
    pub error: Option<ErrorKind>,
    pub picker: Picker,
    pub copied: bool,
    pub focused: bool,
    pub generation: u64,
}

impl Default for TranslateState {
    fn default() -> Self {
        Self {
            source_lang: LangCode::Auto,
            target_lang: LangCode::Id,
            source_text: String::new(),
            translated_text: String::new(),
            transliteration: String::new(),
            detected_lang: None,
            status: Status::Idle,
            error: None,
            picker: Picker::None,
            copied: false,
            focused: false,
            generation: 0,
        }
    }
}

impl TranslateState {
    pub fn can_swap(&self) -> bool {
        self.source_lang != LangCode::Auto
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn toggle_picker(&mut self, next: Picker) {
        self.picker = if self.picker == next { Picker::None } else { next };
    }

    pub fn close_picker(&mut self) {
        self.picker = Picker::None;
    }

    pub fn set_source_lang(&mut self, lang: LangCode) -> bool {
        self.picker = Picker::None;
        if self.source_lang == lang {
            return false;
        }
        // If user picks the same language as target, flip target to keep the pair useful.
        if lang == self.target_lang && self.source_lang != LangCode::Auto {
            self.target_lang = self.source_lang;
        }
        self.source_lang = lang;
        self.detected_lang = None;
        true
    }

    pub fn set_target_lang(&mut self, lang: LangCode) -> bool {
        self.picker = Picker::None;
        if !lang.is_target_valid() || self.target_lang == lang {
            return false;
        }
        if lang == self.source_lang {
            self.source_lang = self.target_lang;
        }
        self.target_lang = lang;
        true
    }

    /// Swaps source and target languages (no-op when source is `Auto`).
    /// If a translation is already present, moves it into `source_text` for instant back-translation.
    pub fn swap_languages(&mut self) -> bool {
        self.picker = Picker::None;
        if !self.can_swap() {
            return false;
        }
        std::mem::swap(&mut self.source_lang, &mut self.target_lang);
        self.detected_lang = None;
        self.copied = false;
        if !self.translated_text.trim().is_empty() {
            self.source_text = std::mem::take(&mut self.translated_text);
            self.transliteration.clear();
        }
        true
    }

    /// Updates `source_text`. Returns `true` if there is non-empty text ready to translate.
    pub fn set_source_text(&mut self, text: String) -> bool {
        self.source_text = text;
        self.copied = false;
        if self.source_text.trim().is_empty() {
            self.generation = self.generation.wrapping_add(1);
            self.translated_text.clear();
            self.transliteration.clear();
            self.detected_lang = None;
            self.status = Status::Idle;
            self.error = None;
            return false;
        }
        true
    }

    /// Resets text, result, and error while keeping the chosen language pair.
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.source_text.clear();
        self.translated_text.clear();
        self.transliteration.clear();
        self.detected_lang = None;
        self.status = Status::Idle;
        self.error = None;
        self.copied = false;
        self.picker = Picker::None;
    }

    /// Prepares an async translation request, bumping the generation counter to invalidate
    /// any earlier in-flight replies. Returns `None` when input is empty or too long.
    pub fn begin_translate(&mut self) -> Option<TranslateRequest> {
        let trimmed = self.source_text.trim();
        if trimmed.is_empty() {
            self.generation = self.generation.wrapping_add(1);
            self.translated_text.clear();
            self.transliteration.clear();
            self.detected_lang = None;
            self.status = Status::Idle;
            self.error = None;
            return None;
        }
        let path_and_query = build_path_and_query(self.source_lang, self.target_lang, trimmed);
        if path_and_query.len() > MAX_QUERY_BYTES {
            self.generation = self.generation.wrapping_add(1);
            self.status = Status::Error;
            self.error = Some(ErrorKind::TooLong);
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.status = Status::Loading;
        self.error = None;
        self.copied = false;
        Some(TranslateRequest { generation: self.generation, path_and_query })
    }

    /// Applies an async result only if its generation matches the latest request.
    pub fn apply_result(&mut self, generation: u64, res: Result<Translation, ErrorKind>) -> bool {
        if self.generation != generation {
            return false;
        }
        match res {
            Ok(tr) => {
                self.translated_text = tr.text;
                self.transliteration = tr.transliteration.unwrap_or_default();
                self.detected_lang = tr.detected_lang;
                self.status = Status::Ready;
                self.error = None;
            }
            Err(kind) => {
                self.status = Status::Error;
                self.error = Some(kind);
            }
        }
        true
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

    let detected_label = if state.source_lang == LangCode::Auto {
        state
            .detected_lang
            .as_deref()
            .map(|c| format_detected(c, lang))
            .filter(|s| !s.is_empty())
            .map(|name| tv(lang, "translate.detected", &[("lang", &name)]))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let (error_title, error_hint) = match state.error {
        Some(ErrorKind::Offline) => (t(lang, "translate.errOfflineTitle"), t(lang, "translate.errOfflineHint")),
        Some(ErrorKind::Timeout) => (t(lang, "translate.errTimeoutTitle"), t(lang, "translate.errTimeoutHint")),
        Some(ErrorKind::RateLimited) => (t(lang, "translate.errRateTitle"), t(lang, "translate.errRateHint")),
        Some(ErrorKind::Service) => (t(lang, "translate.errServiceTitle"), t(lang, "translate.errServiceHint")),
        Some(ErrorKind::Parse) => (t(lang, "translate.errParseTitle"), t(lang, "translate.errParseHint")),
        Some(ErrorKind::TooLong) => (t(lang, "translate.errTooLongTitle"), t(lang, "translate.errTooLongHint")),
        Some(ErrorKind::Clipboard) => (t(lang, "translate.errCopyTitle"), t(lang, "translate.errCopyHint")),
        None => ("", ""),
    };

    let picker_options: Vec<TranslateLangOption> = match state.picker {
        Picker::Source => SOURCE_LANGS
            .iter()
            .map(|&l| TranslateLangOption {
                code: l.code().into(),
                label: l.label(lang).into(),
                selected: l == state.source_lang,
            })
            .collect(),
        Picker::Target => TARGET_LANGS
            .iter()
            .map(|&l| TranslateLangOption {
                code: l.code().into(),
                label: l.label(lang).into(),
                selected: l == state.target_lang,
            })
            .collect(),
        Picker::None => Vec::new(),
    };

    TranslateView {
        source_code: state.source_lang.code().into(),
        source_label: state.source_lang.label(lang).into(),
        target_code: state.target_lang.code().into(),
        target_label: state.target_lang.label(lang).into(),
        can_swap: state.can_swap(),
        picker: state.picker.as_str().into(),
        picker_options: ModelRc::new(VecModel::from(picker_options)),
        status: state.status.as_str().into(),
        status_label: t(lang, status_key).into(),
        detected_label: detected_label.into(),
        translated_text: state.translated_text.as_str().into(),
        transliteration: state.transliteration.as_str().into(),
        has_source: !state.source_text.trim().is_empty(),
        has_result: !state.translated_text.is_empty(),
        copied: state.copied,
        error_title: error_title.into(),
        error_hint: error_hint.into(),
        l_swap: t(lang, "translate.swap").into(),
        l_translate: t(lang, "translate.action").into(),
        l_copy: t(lang, "translate.copy").into(),
        l_copied: t(lang, "translate.copied").into(),
        l_clear: t(lang, "translate.clear").into(),
        l_retry: t(lang, "translate.retry").into(),
        l_placeholder: t(lang, "translate.placeholder").into(),
        l_empty_hint: t(lang, "translate.emptyHint").into(),
        l_shortcut_hint: t(lang, "translate.shortcutHint").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    #[test]
    fn parses_multi_segment_google_response_with_detected_lang_and_transliteration() {
        let json = br#"[
            [
                ["Halo dunia.\n", "Hello world.\n", null, null, 10],
                ["Apa kabar?", "How are you?", null, null, 10],
                [null, null, "Konnichiwa sekai", "Hello world"]
            ],
            null,
            "en"
        ]"#;
        let tr = parse_response(json).unwrap();
        assert_eq!(tr.text, "Halo dunia.\nApa kabar?");
        assert_eq!(tr.detected_lang.as_deref(), Some("en"));
        assert_eq!(tr.transliteration.as_deref(), Some("Konnichiwa sekai"));
    }

    #[test]
    fn parses_source_transliteration_when_target_transliteration_missing() {
        let json = br#"[
            [
                ["Good morning", "\u304a\u306f\u3088\u3046", null, null, 10],
                [null, null, null, "Ohayou"]
            ],
            null,
            "ja"
        ]"#;
        let tr = parse_response(json).unwrap();
        assert_eq!(tr.text, "Good morning");
        assert_eq!(tr.detected_lang.as_deref(), Some("ja"));
        assert_eq!(tr.transliteration.as_deref(), Some("Ohayou"));
    }

    #[test]
    fn rejects_malformed_json_and_empty_segments() {
        assert_eq!(parse_response(b""), Err(ErrorKind::Parse));
        assert_eq!(parse_response(b"{not-json"), Err(ErrorKind::Parse));
        assert_eq!(parse_response(b"{}"), Err(ErrorKind::Parse));
        assert_eq!(parse_response(b"[[]]"), Err(ErrorKind::Parse));
        assert_eq!(parse_response(br#"[[[null, null, "rm", null]], null, "en"]"#), Err(ErrorKind::Parse));
    }

    #[test]
    fn builds_escaped_query_url_for_punctuation_unicode_and_emoji() {
        let path = build_path_and_query(LangCode::Auto, LangCode::Id, "A & B? Apa kabar こんにちは 👋");
        assert!(path.starts_with("/translate_a/single?client=gtx&sl=auto&tl=id&dt=t&dt=rm&q="));
        assert!(path.contains("A%20%26%20B%3F"));
        // UTF-8 percent-encoded Japanese and emoji.
        assert!(path.contains("%E3%81%93%E3%82%93%E3%81%AB%E3%81%A1%E3%81%AF"));
        assert!(path.contains("%F0%9F%91%8B"));
    }

    #[test]
    fn swap_is_noop_for_auto_and_swaps_languages_and_text_otherwise() {
        let mut st = TranslateState::default();
        assert_eq!(st.source_lang, LangCode::Auto);
        assert_eq!(st.target_lang, LangCode::Id);
        assert!(!st.can_swap());
        assert!(!st.swap_languages());
        assert_eq!((st.source_lang, st.target_lang), (LangCode::Auto, LangCode::Id));

        assert!(st.set_source_lang(LangCode::En));
        st.source_text = "Hello".into();
        st.translated_text = "Halo".into();
        st.transliteration = "ha-lo".into();
        assert!(st.can_swap());
        assert!(st.swap_languages());
        assert_eq!((st.source_lang, st.target_lang), (LangCode::Id, LangCode::En));
        assert_eq!(st.source_text, "Halo");
        assert!(st.translated_text.is_empty());
        assert!(st.transliteration.is_empty());
    }

    #[test]
    fn generation_guard_drops_stale_async_results_and_handles_empty_input() {
        let mut st = TranslateState::default();
        assert_eq!(st.begin_translate(), None);
        assert_eq!(st.status, Status::Idle);

        st.set_source_text("First".into());
        let req1 = st.begin_translate().unwrap();
        assert_eq!(st.status, Status::Loading);

        // User edits text and starts a second request before req1 returns.
        st.set_source_text("Second".into());
        let req2 = st.begin_translate().unwrap();
        assert!(req2.generation > req1.generation);

        // Stale reply for req1 must be rejected.
        assert!(!st.apply_result(
            req1.generation,
            Ok(Translation { text: "Pertama".into(), detected_lang: Some("en".into()), transliteration: None }),
        ));
        assert_eq!(st.status, Status::Loading);
        assert!(st.translated_text.is_empty());

        // Current reply for req2 is accepted.
        assert!(st.apply_result(
            req2.generation,
            Ok(Translation { text: "Kedua".into(), detected_lang: Some("en".into()), transliteration: None }),
        ));
        assert_eq!(st.status, Status::Ready);
        assert_eq!(st.translated_text, "Kedua");

        // Clearing text invalidates further replies and resets state.
        st.clear();
        assert_eq!(st.status, Status::Idle);
        assert!(st.source_text.is_empty());
        assert!(st.translated_text.is_empty());
        assert!(!st.apply_result(req2.generation, Err(ErrorKind::Offline)));
    }

    #[test]
    fn rejects_overlong_input_cleanly() {
        let mut st = TranslateState::default();
        st.set_source_text("a".repeat(7_000));
        assert_eq!(st.begin_translate(), None);
        assert_eq!(st.status, Status::Error);
        assert_eq!(st.error, Some(ErrorKind::TooLong));
    }

    #[test]
    fn bilingual_view_formats_status_detected_language_pickers_and_errors() {
        assert_eq!(rail_tab(En).label.as_str(), "Translate");
        assert_eq!(rail_tab(Id).label.as_str(), "Terjemah");
        assert_eq!(rail_tab(En).id, TAB_TRANSLATE);

        let mut st = TranslateState::default();
        st.set_source_text("Hello".into());
        let req = st.begin_translate().unwrap();
        st.apply_result(
            req.generation,
            Ok(Translation {
                text: "Halo".into(),
                detected_lang: Some("en".into()),
                transliteration: None,
            }),
        );

        let v_en = view(En, &st);
        let v_id = view(Id, &st);
        assert_eq!(v_en.source_label.as_str(), "Auto");
        assert_eq!(v_id.source_label.as_str(), "Otomatis");
        assert_eq!(v_en.detected_label.as_str(), "Detected: English");
        assert_eq!(v_id.detected_label.as_str(), "Terdeteksi: Inggris");
        assert_eq!(v_en.translated_text.as_str(), "Halo");
        assert!(v_en.has_result && v_en.has_source && !v_en.can_swap);

        // Source picker exposes all 10 languages including Auto; target picker excludes Auto (9).
        st.toggle_picker(Picker::Source);
        assert_eq!(view(En, &st).picker_options.row_count(), 10);
        st.toggle_picker(Picker::Target);
        assert_eq!(view(En, &st).picker_options.row_count(), 9);

        // Error view is localized in both EN and ID.
        st.status = Status::Error;
        st.error = Some(ErrorKind::Offline);
        let err_en = view(En, &st);
        let err_id = view(Id, &st);
        assert_eq!(err_en.error_title.as_str(), "No internet connection");
        assert_eq!(err_id.error_title.as_str(), "Nggak ada koneksi internet");
        assert!(!err_en.error_hint.is_empty() && !err_id.error_hint.is_empty());
    }
}
