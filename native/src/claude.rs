//! Claude Code sessions in the notch, fed by Claude Code hooks. Each hook runs
//! `curl.exe` against Keby's local server (127.0.0.1:47823): status hooks answer
//! at once; `PermissionRequest` and `AskUserQuestion` (`PreToolUse`) wait until
//! the user answers in the notch, or hand the question back to Claude Code's own
//! prompt in the terminal. Keby not running → curl can't connect and Claude Code
//! carries on as usual.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use slint::{ModelRc, VecModel};

use crate::{
    clipboard,
    island::Island,
    settings::Language,
    strings::{t, tv},
    ClaudeOptionRow, ClaudeQuestionRow, ClaudeRequestRow, ClaudeSessionRow, ClaudeView, RailTab,
};

/// Rail tab identifier for Claude Code.
pub const TAB_CLAUDE: i32 = 8;
/// How long a newly arrived permission/question request peeks the notch open.
pub const PEEK_MS: u64 = 12_000;

/// Fixed local port baked into the hook command.
pub const PORT: u16 = 47823;
const PATH: &str = "/keby-hook";
/// Unanswered requests go back to the terminal prompt after this long.
const ASK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Sessions silent this long are gone (closed terminal, crash): no SessionEnd came.
const STALE_MS: u64 = 3 * 60 * 60 * 1000;
const MAX_BODY: usize = 1 << 20;
/// Claude's multiple-choice question: answered in the notch from PreToolUse.
const QUESTION_TOOL: &str = "AskUserQuestion";
/// Tools whose "permission" is really a question: PermissionRequest leaves them to
/// the terminal (AskUserQuestion is answered earlier, in PreToolUse).
const TERMINAL_ONLY: [&str; 2] = [QUESTION_TOOL, "ExitPlanMode"];
const RAIL_ICON: &str =
    "M12 3.5L13.6 9a2 2 0 0 0 1.4 1.4L20.5 12l-5.5 1.6a2 2 0 0 0-1.4 1.4L12 20.5L10.4 15A2 2 0 0 0 9 13.6L3.5 12L9 10.4A2 2 0 0 0 10.4 9z";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Working,
    /// Needs the user (a permission prompt or question).
    Waiting,
    /// Finished its turn, waiting for the next prompt.
    Idle,
}

impl SessionState {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionState::Working => "working",
            SessionState::Waiting => "waiting",
            SessionState::Idle => "idle",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub cwd: String,
    pub state: SessionState,
    /// Tool running right now (Working only).
    pub tool: Option<String>,
    /// Latest prompt, shortened.
    pub prompt: String,
    pub updated: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub question: String,
    pub header: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: u64,
    pub session: String,
    pub cwd: String,
    pub tool: String,
    /// Command, file path, URL… whatever says what the tool is about to touch.
    pub detail: String,
    /// Parsed `AskUserQuestion` items (empty for plain permission prompts).
    pub questions: Vec<Question>,
    /// Original `questions` JSON array echoed back in `updatedInput`.
    pub raw_questions: Option<Value>,
    pub at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    /// Let Claude Code ask in the terminal instead.
    Terminal,
}

impl Decision {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "allow" => Some(Decision::Allow),
            "deny" => Some(Decision::Deny),
            "terminal" => Some(Decision::Terminal),
            _ => None,
        }
    }
}

/// What a waiting hook thread gets back.
#[derive(Debug)]
enum Reply {
    Decision(Decision),
    /// Question text → chosen label(s), comma-joined for multi-select.
    Answers(serde_json::Map<String, Value>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub sessions: Vec<Session>,
    pub requests: Vec<Request>,
}

/// Messages dispatched back to the UI thread via `slint::invoke_from_event_loop`.
#[derive(Debug, Clone, PartialEq)]
pub enum ClaudeMsg {
    Changed(Snapshot),
}

/// Errors formatted in the user's language (EN + ID).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeError {
    NotFound,
    RequestGone,
    IncompleteAnswers,
    NotObject,
    HooksNotObject,
    HookNotList(String),
    InvalidJson(String),
    Io(String),
}

impl ClaudeError {
    pub fn message(&self, lang: Language) -> String {
        match self {
            ClaudeError::NotFound => t(lang, "claude.errNotFound").into(),
            ClaudeError::RequestGone => t(lang, "claude.errMovedOn").into(),
            ClaudeError::IncompleteAnswers => t(lang, "claude.errPickAll").into(),
            ClaudeError::NotObject => t(lang, "claude.errNotObject").into(),
            ClaudeError::HooksNotObject => t(lang, "claude.errHooksNotObject").into(),
            ClaudeError::HookNotList(event) => tv(lang, "claude.errHookNotList", &[("event", event)]),
            ClaudeError::InvalidJson(err) => tv(lang, "claude.errInvalidJson", &[("error", err)]),
            ClaudeError::Io(err) => err.clone(),
        }
    }
}

impl From<std::io::Error> for ClaudeError {
    fn from(e: std::io::Error) -> Self {
        ClaudeError::Io(e.to_string())
    }
}

#[derive(Default)]
struct Store {
    sessions: Vec<Session>,
    requests: Vec<(Request, SyncSender<Reply>)>,
    next_id: u64,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Store::default))
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn base_name(path: &str) -> &str {
    path.split(['/', '\\']).filter(|seg| !seg.is_empty()).next_back().unwrap_or(path)
}

fn short(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "…"
    } else {
        s
    }
}

/// What the tool is about to touch, for the permission card.
fn detail(input: &Value) -> String {
    let field = ["command", "file_path", "notebook_path", "url", "query", "pattern", "path"]
        .iter()
        .find_map(|k| input[*k].as_str());
    match field {
        Some(f) => short(f, 300),
        None if input.is_null() => String::new(),
        None => short(&input.to_string(), 200),
    }
}

fn parse_questions(val: &Value) -> Vec<Question> {
    let Some(arr) = val.as_array() else { return Vec::new() };
    arr.iter()
        .filter_map(|item| {
            let question = item["question"].as_str()?.trim().to_string();
            if question.is_empty() {
                return None;
            }
            let header = item["header"].as_str().unwrap_or_default().trim().to_string();
            let multi_select = item["multiSelect"].as_bool().unwrap_or(false);
            let options = item["options"]
                .as_array()
                .map(|opts| {
                    opts.iter()
                        .filter_map(|o| {
                            let label = o["label"].as_str()?.trim().to_string();
                            if label.is_empty() {
                                return None;
                            }
                            let description = o["description"].as_str().unwrap_or_default().trim().to_string();
                            Some(QuestionOption { label, description })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(Question { question, header, options, multi_select })
        })
        .collect()
}

impl Store {
    fn snapshot(&mut self, now: u64) -> Snapshot {
        let cut = now.saturating_sub(STALE_MS);
        self.sessions.retain(|x| x.updated >= cut);
        let mut sessions = self.sessions.clone();
        sessions.sort_by(|a, b| b.updated.cmp(&a.updated));
        let requests = self.requests.iter().map(|(r, _)| r.clone()).collect();
        Snapshot { sessions, requests }
    }

    /// Hand a session's open prompts back to the terminal (its waiting hook threads return).
    fn cancel(&mut self, session: &str) {
        for (r, tx) in &self.requests {
            if r.session == session {
                let _ = tx.try_send(Reply::Decision(Decision::Terminal));
            }
        }
        self.requests.retain(|(r, _)| r.session != session);
    }

    /// Update a session; `cancel_asks` answers its stale prompts (Claude Code moved
    /// on: a new prompt, or the turn ended, e.g. the user pressed Esc in the terminal).
    fn upsert(&mut self, id: &str, cwd: &str, now: u64, f: impl FnOnce(&mut Session), cancel_asks: bool) {
        let i = match self.sessions.iter().position(|x| x.id == id) {
            Some(i) => i,
            None => {
                self.sessions.push(Session {
                    id: id.into(),
                    cwd: cwd.into(),
                    state: SessionState::Idle,
                    tool: None,
                    prompt: String::new(),
                    updated: 0,
                });
                self.sessions.len() - 1
            }
        };
        let x = &mut self.sessions[i];
        if !cwd.is_empty() {
            x.cwd = cwd.into();
        }
        x.updated = now;
        f(x);
        if cancel_asks {
            self.cancel(id);
        }
    }

    fn push_request(
        &mut self,
        session: &str,
        cwd: &str,
        tool: String,
        detail: String,
        questions: Vec<Question>,
        raw_questions: Option<Value>,
        now: u64,
    ) -> (u64, std::sync::mpsc::Receiver<Reply>) {
        let (tx, rx) = sync_channel(1);
        self.next_id += 1;
        let req_id = self.next_id;
        let req = Request {
            id: req_id,
            session: session.into(),
            cwd: cwd.into(),
            tool,
            detail,
            questions,
            raw_questions,
            at: now,
        };
        self.requests.push((req, tx));
        self.upsert(session, cwd, now, |x| (x.state, x.tool) = (SessionState::Waiting, None), false);
        (req_id, rx)
    }

    fn finish_request(&mut self, req_id: u64, session: &str, cwd: &str, reply: &Reply, now: u64) {
        self.requests.retain(|(r, _)| r.id != req_id);
        if !matches!(reply, Reply::Decision(Decision::Terminal)) {
            self.upsert(session, cwd, now, |x| x.state = SessionState::Working, false);
        }
    }

    fn reply(&mut self, id: u64, r: Reply) -> Result<(), ClaudeError> {
        let sent = self.requests.iter().find(|(x, _)| x.id == id).map(|(_, tx)| tx.try_send(r).is_ok());
        match sent {
            Some(true) => Ok(()),
            _ => Err(ClaudeError::RequestGone),
        }
    }
}

/// Immediate hook events (everything except blocking PermissionRequest / AskUserQuestion).
enum HookAction {
    Done(Option<Value>),
    WaitPermission { session: String, cwd: String, tool: String, detail: String },
    WaitQuestion { session: String, cwd: String, detail: String, questions: Vec<Question>, raw_questions: Value },
}

fn process_event(store: &mut Store, v: &Value, now: u64) -> Option<HookAction> {
    let id = v["session_id"].as_str().unwrap_or_default();
    if id.is_empty() {
        return None;
    }
    let id = short(id, 80);
    let cwd = short(v["cwd"].as_str().unwrap_or_default(), 400);
    let tool = v["tool_name"].as_str().unwrap_or_default().to_string();
    match v["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => {
            store.upsert(&id, &cwd, now, |_| {}, false);
            Some(HookAction::Done(None))
        }
        "UserPromptSubmit" => {
            let prompt = short(v["prompt"].as_str().unwrap_or_default(), 120);
            store.upsert(&id, &cwd, now, |x| (x.state, x.tool, x.prompt) = (SessionState::Working, None, prompt), true);
            Some(HookAction::Done(None))
        }
        "PreToolUse" if tool == QUESTION_TOOL && v["tool_input"]["questions"].is_array() => {
            let raw = v["tool_input"]["questions"].clone();
            let parsed = parse_questions(&raw);
            if parsed.is_empty() {
                store.upsert(&id, &cwd, now, |x| (x.state, x.tool) = (SessionState::Working, Some(tool)), false);
                Some(HookAction::Done(None))
            } else {
                let first = short(&parsed[0].question, 300);
                Some(HookAction::WaitQuestion {
                    session: id,
                    cwd,
                    detail: first,
                    questions: parsed,
                    raw_questions: raw,
                })
            }
        }
        "PreToolUse" => {
            // No cancel here: parallel tool calls may still have a prompt open.
            store.upsert(&id, &cwd, now, |x| (x.state, x.tool) = (SessionState::Working, Some(tool)), false);
            Some(HookAction::Done(None))
        }
        "Notification" if v["notification_type"] == "permission_prompt" => {
            store.upsert(&id, &cwd, now, |x| (x.state, x.tool) = (SessionState::Waiting, None), false);
            Some(HookAction::Done(None))
        }
        "Stop" => {
            store.upsert(&id, &cwd, now, |x| (x.state, x.tool) = (SessionState::Idle, None), true);
            Some(HookAction::Done(None))
        }
        "SessionEnd" => {
            store.sessions.retain(|x| x.id != id);
            store.cancel(&id);
            Some(HookAction::Done(None))
        }
        "PermissionRequest" if TERMINAL_ONLY.contains(&tool.as_str()) => {
            store.upsert(&id, &cwd, now, |x| (x.state, x.tool) = (SessionState::Waiting, None), false);
            Some(HookAction::Done(None))
        }
        "PermissionRequest" => Some(HookAction::WaitPermission {
            session: id,
            cwd,
            tool,
            detail: detail(&v["tool_input"]),
        }),
        _ => Some(HookAction::Done(None)),
    }
}

fn format_permission_reply(reply: Reply) -> Option<Value> {
    let behavior = match reply {
        Reply::Decision(Decision::Allow) => json!({ "behavior": "allow" }),
        Reply::Decision(Decision::Deny) => json!({ "behavior": "deny", "message": "The user denied this from Keby Island." }),
        // No output: Claude Code shows its own prompt.
        _ => return None,
    };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": behavior } }))
}

fn format_question_reply(reply: Reply, raw_questions: Value) -> Option<Value> {
    match reply {
        Reply::Answers(answers) => Some(json!({ "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": { "questions": raw_questions, "answers": answers },
        } })),
        _ => None,
    }
}

pub fn post_ui(msg: ClaudeMsg) {
    let _ = slint::invoke_from_event_loop(move || {
        Island::with(|island| island.handle_claude_msg(msg));
    });
}

fn notify_ui() {
    post_ui(ClaudeMsg::Changed(snapshot()));
}

/// Current snapshot of active Claude Code sessions and pending requests.
pub fn snapshot() -> Snapshot {
    with_store(|s| s.snapshot(now_ms()))
}

/// Answer a permission request (Allow / Deny / hand back to Terminal).
pub fn decide(id: u64, decision: Decision) -> Result<(), ClaudeError> {
    let res = with_store(|s| s.reply(id, Reply::Decision(decision)));
    notify_ui();
    res
}

/// Submit answers to an AskUserQuestion request: question text → chosen label(s).
pub fn answer(id: u64, answers: serde_json::Map<String, Value>) -> Result<(), ClaudeError> {
    if answers.is_empty() || answers.values().any(|v| v.as_str().is_none_or(|a| a.trim().is_empty())) {
        return Err(ClaudeError::IncompleteAnswers);
    }
    let res = with_store(|s| s.reply(id, Reply::Answers(answers)));
    notify_ui();
    res
}

fn handle_hook(v: &Value, timeout: Duration, on_change: &dyn Fn()) -> Option<Value> {
    let action = with_store(|s| process_event(s, v, now_ms()))?;
    match action {
        HookAction::Done(out) => {
            on_change();
            out
        }
        HookAction::WaitPermission { session, cwd, tool, detail } => {
            let (req_id, rx) = with_store(|s| s.push_request(&session, &cwd, tool, detail, Vec::new(), None, now_ms()));
            on_change();
            let reply = rx.recv_timeout(timeout).unwrap_or(Reply::Decision(Decision::Terminal));
            with_store(|s| s.finish_request(req_id, &session, &cwd, &reply, now_ms()));
            on_change();
            format_permission_reply(reply)
        }
        HookAction::WaitQuestion { session, cwd, detail, questions, raw_questions } => {
            let (req_id, rx) = with_store(|s| {
                s.push_request(&session, &cwd, QUESTION_TOOL.into(), detail, questions, Some(raw_questions.clone()), now_ms())
            });
            on_change();
            let reply = rx.recv_timeout(timeout).unwrap_or(Reply::Decision(Decision::Terminal));
            with_store(|s| s.finish_request(req_id, &session, &cwd, &reply, now_ms()));
            on_change();
            format_question_reply(reply, raw_questions)
        }
    }
}

/// Local hook server. Only plain POSTs to `/keby-hook` with a JSON body and no `Origin`
/// header: a web page can't send that to localhost without a CORS preflight, which
/// this server never answers.
pub fn start() {
    upgrade_hooks();
    std::thread::spawn(|| {
        let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => l,
            Err(e) => return log::warn!("claude hook server: port {PORT} unavailable ({e})"),
        };
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                if let Err(e) = handle_connection(stream, ASK_TIMEOUT, &notify_ui) {
                    log::debug!("claude hook connection: {e}");
                }
            });
        }
    });
}

fn handle_connection(mut stream: TcpStream, timeout: Duration, on_change: &dyn Fn()) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut r = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    r.read_line(&mut first)?;
    let (mut len, mut json_body, mut origin) = (0usize, false, false);
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => len = v.trim().parse().unwrap_or(usize::MAX),
                "content-type" => json_body = v.trim().starts_with("application/json"),
                "origin" => origin = true,
                _ => {}
            }
        }
    }
    if !first.starts_with(&format!("POST {PATH} ")) || !json_body || origin || len > MAX_BODY {
        return respond(&mut stream, "403 Forbidden", "");
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let out = handle_hook(&v, timeout, on_change).map(|v| v.to_string()).unwrap_or_default();
    respond(&mut stream, "200 OK", &out)
}

fn respond(s: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

// ---- Installing hooks into Claude Code's user settings ----

fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude")))?;
    Some(base.join("settings.json"))
}

fn hook_command() -> String {
    // '@-' quoted: the same line must work in Git Bash and in PowerShell (Claude Code's fallback shell).
    format!("curl.exe -s -m 600 -H \"Content-Type: application/json\" --data-binary '@-' http://127.0.0.1:{PORT}{PATH}")
}

/// (event, matcher, timeout seconds)
const HOOKS: [(&str, Option<&str>, u32); 7] = [
    ("SessionStart", None, 5),
    ("UserPromptSubmit", None, 5),
    // Long: AskUserQuestion waits here for the answer from the notch.
    ("PreToolUse", Some("*"), 600),
    ("Notification", None, 5),
    ("Stop", None, 5),
    ("SessionEnd", None, 5),
    ("PermissionRequest", Some("*"), 600),
];

fn is_ours(group: &Value) -> bool {
    group["hooks"]
        .as_array()
        .is_some_and(|hs| hs.iter().any(|h| h["command"].as_str().is_some_and(|c| c.contains(PATH))))
}

/// Remove Keby's hook groups (and anything left empty), then add them back if `on`.
fn rewrite(mut root: Value, on: bool) -> Result<Value, ClaudeError> {
    let obj = root.as_object_mut().ok_or(ClaudeError::NotObject)?;
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks_obj = hooks.as_object_mut().ok_or(ClaudeError::HooksNotObject)?;
    for list in hooks_obj.values_mut() {
        if let Some(a) = list.as_array_mut() {
            a.retain(|g| !is_ours(g));
        }
    }
    hooks_obj.retain(|_, list| list.as_array().is_none_or(|a| !a.is_empty()));
    if on {
        for (event, matcher, timeout) in HOOKS {
            let mut group = json!({ "hooks": [{ "type": "command", "command": hook_command(), "timeout": timeout }] });
            if let Some(m) = matcher {
                group["matcher"] = json!(m);
            }
            match hooks_obj.entry(event).or_insert_with(|| json!([])).as_array_mut() {
                Some(a) => a.push(group),
                None => return Err(ClaudeError::HookNotList(event.into())),
            }
        }
    }
    if hooks_obj.is_empty() {
        obj.remove("hooks");
    }
    Ok(root)
}

fn read_settings(path: &Path) -> Result<Value, ClaudeError> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({})),
        Ok(text) => serde_json::from_str(&text).map_err(|e| ClaudeError::InvalidJson(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}

/// Keby's hook groups as (event, group), to compare an install with the current one.
fn ours(root: &Value) -> Vec<(String, Value)> {
    let mut v: Vec<_> = root["hooks"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(e, l)| l.as_array().into_iter().flatten().filter(|g| is_ours(g)).map(move |g| (e.clone(), g.clone())))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn hooks_installed_at(path: &Path) -> bool {
    read_settings(path).ok().is_some_and(|v| {
        v["hooks"]
            .as_object()
            .is_some_and(|h| h.values().flat_map(|l| l.as_array().into_iter().flatten()).any(is_ours))
    })
}

fn hooks_install_at(path: &Path, on: bool) -> Result<bool, ClaudeError> {
    let next = rewrite(read_settings(path)?, on)?;
    if path.exists() {
        std::fs::copy(path, path.with_extension("json.keby-backup"))?;
    } else if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&next).map_err(|e| ClaudeError::InvalidJson(e.to_string()))?;
    std::fs::write(path, text + "\n")?;
    Ok(hooks_installed_at(path))
}

fn upgrade_hooks_at(path: &Path) {
    let Ok(cur) = read_settings(path) else { return };
    let have = ours(&cur);
    if have.is_empty() {
        return;
    }
    let want = rewrite(json!({}), true).map(|v| ours(&v)).unwrap_or_default();
    if have != want {
        if let Err(e) = hooks_install_at(path, true) {
            log::warn!("updating Claude Code hooks: {e:?}");
        }
    }
}

/// Hooks installed by an older Keby (e.g. a shorter PreToolUse timeout) are
/// brought up to date once at startup; nothing is written when they already match.
fn upgrade_hooks() {
    if let Some(path) = settings_path() {
        upgrade_hooks_at(&path);
    }
}

pub fn hooks_installed() -> bool {
    settings_path().is_some_and(|p| hooks_installed_at(&p))
}

/// Add (or remove) Keby's hooks in `~/.claude/settings.json`, keeping a backup of the old file.
pub fn hooks_install(on: bool) -> Result<bool, ClaudeError> {
    let path = settings_path().ok_or(ClaudeError::NotFound)?;
    hooks_install_at(&path, on)
}

// ---- UI state & Slint view projection ----

/// Side effects produced when a new snapshot arrives on the UI thread.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ClaudeUpdate {
    /// Non-None when a brand-new permission/question request arrived: open `TAB_CLAUDE` & peek.
    pub open_tab_peek_ms: Option<u64>,
    /// Toast messages for sessions that just transitioned from `Working` to `Idle`.
    pub done_toasts: Vec<String>,
}

/// UI-thread state for the Claude tab and compact permission pill.
#[derive(Debug, Default)]
pub struct ClaudeState {
    pub snapshot: Snapshot,
    pub hooks_installed: bool,
    pub hooks_busy: bool,
    pub error: String,
    last_states: HashMap<String, SessionState>,
    last_ask_id: Option<u64>,
    picked: HashMap<(u64, usize), Vec<String>>,
    other: HashMap<(u64, usize), String>,
}

impl ClaudeState {
    pub fn new() -> Self {
        Self {
            snapshot: snapshot(),
            hooks_installed: hooks_installed(),
            ..Self::default()
        }
    }

    pub fn is_working(&self) -> bool {
        self.snapshot.sessions.iter().any(|s| s.state == SessionState::Working)
    }

    pub fn has_pending_request(&self) -> bool {
        !self.snapshot.requests.is_empty()
    }

    /// Apply a fresh snapshot from the hook server and return any peek/toast notifications.
    pub fn apply_snapshot(&mut self, snap: Snapshot, lang: Language) -> ClaudeUpdate {
        let mut update = ClaudeUpdate::default();
        let top_ask = snap.requests.first().map(|r| r.id);
        if top_ask.is_some() && top_ask != self.last_ask_id {
            update.open_tab_peek_ms = Some(PEEK_MS);
        }
        self.last_ask_id = top_ask;

        for s in &snap.sessions {
            if self.last_states.get(&s.id) == Some(&SessionState::Working) && s.state == SessionState::Idle {
                let project = base_name(&s.cwd);
                update.done_toasts.push(tv(lang, "toast.claudeDone", &[("project", project)]));
            }
        }
        self.last_states = snap.sessions.iter().map(|s| (s.id.clone(), s.state)).collect();

        // Drop draft answers for requests that have been answered or cancelled.
        self.picked.retain(|(rid, _), _| snap.requests.iter().any(|r| r.id == *rid));
        self.other.retain(|(rid, _), _| snap.requests.iter().any(|r| r.id == *rid));
        self.snapshot = snap;
        update
    }

    pub fn toggle_option(&mut self, req_id: u64, q_idx: usize, label: &str) {
        let Some(req) = self.snapshot.requests.iter().find(|r| r.id == req_id) else { return };
        let Some(q) = req.questions.get(q_idx) else { return };
        let entry = self.picked.entry((req_id, q_idx)).or_default();
        if q.multi_select {
            if let Some(pos) = entry.iter().position(|x| x == label) {
                entry.remove(pos);
            } else {
                entry.push(label.to_string());
            }
        } else {
            entry.clear();
            entry.push(label.to_string());
        }
        self.error.clear();
    }

    pub fn set_other(&mut self, req_id: u64, q_idx: usize, text: String) {
        let multi = self
            .snapshot
            .requests
            .iter()
            .find(|r| r.id == req_id)
            .and_then(|r| r.questions.get(q_idx))
            .is_some_and(|q| q.multi_select);
        if !multi && !text.is_empty() {
            self.picked.remove(&(req_id, q_idx));
        }
        self.other.insert((req_id, q_idx), text);
        self.error.clear();
    }

    fn answer_for(&self, req_id: u64, q_idx: usize) -> String {
        let mut parts: Vec<&str> = self
            .picked
            .get(&(req_id, q_idx))
            .map(|v| v.iter().map(String::as_str).collect())
            .unwrap_or_default();
        if let Some(o) = self.other.get(&(req_id, q_idx)) {
            let trimmed = o.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }
        parts.join(", ")
    }

    pub fn can_send_answers(&self, req: &Request) -> bool {
        !req.questions.is_empty()
            && (0..req.questions.len()).all(|i| !self.answer_for(req.id, i).is_empty())
    }

    pub fn build_answers(&self, req_id: u64) -> Option<serde_json::Map<String, Value>> {
        let req = self.snapshot.requests.iter().find(|r| r.id == req_id)?;
        if !self.can_send_answers(req) {
            return None;
        }
        let mut map = serde_json::Map::new();
        for (idx, q) in req.questions.iter().enumerate() {
            map.insert(q.question.clone(), Value::String(self.answer_for(req_id, idx)));
        }
        Some(map)
    }

    pub fn set_hooks_installed(&mut self, installed: bool) {
        self.hooks_installed = installed;
        self.hooks_busy = false;
        self.error.clear();
    }

    pub fn set_error(&mut self, msg: String) {
        self.hooks_busy = false;
        self.error = msg;
    }

    pub fn clear_error(&mut self) {
        self.error.clear();
    }
}

pub fn rail_tab(lang: Language) -> RailTab {
    RailTab {
        id: TAB_CLAUDE,
        label: t(lang, "island.tab.claude").into(),
        icon: RAIL_ICON.into(),
    }
}

fn request_title(lang: Language, req: &Request) -> String {
    if !req.questions.is_empty() {
        t(lang, "claude.question").into()
    } else {
        tv(lang, "claude.asks", &[("tool", &req.tool)])
    }
}

fn session_status(lang: Language, s: &Session) -> String {
    let base = match s.state {
        SessionState::Working => match &s.tool {
            Some(tool) if !tool.is_empty() => tv(lang, "claude.workingTool", &[("tool", tool)]),
            _ => t(lang, "claude.working").into(),
        },
        SessionState::Waiting => t(lang, "claude.waiting").into(),
        SessionState::Idle => t(lang, "claude.idle").into(),
    };
    if s.prompt.is_empty() {
        base
    } else {
        format!("{base} · {}", s.prompt)
    }
}

/// Build the Slint `ClaudeView` for the current state, language, and timestamp.
pub fn view(lang: Language, state: &ClaudeState, now_secs: i64) -> ClaudeView {
    let top = state.snapshot.requests.first();
    let more = state.snapshot.requests.len().saturating_sub(1);
    let requests: Vec<ClaudeRequestRow> = state
        .snapshot
        .requests
        .iter()
        .map(|req| {
            let questions: Vec<ClaudeQuestionRow> = req
                .questions
                .iter()
                .enumerate()
                .map(|(qi, q)| {
                    let picked = state.picked.get(&(req.id, qi));
                    let options: Vec<ClaudeOptionRow> = q
                        .options
                        .iter()
                        .map(|o| ClaudeOptionRow {
                            label: o.label.as_str().into(),
                            description: o.description.as_str().into(),
                            selected: picked.is_some_and(|p| p.iter().any(|x| x == &o.label)),
                        })
                        .collect();
                    ClaudeQuestionRow {
                        index: qi as i32,
                        header: q.header.as_str().into(),
                        question: q.question.as_str().into(),
                        multi_select: q.multi_select,
                        options: ModelRc::new(VecModel::from(options)),
                        other: state.other.get(&(req.id, qi)).map(String::as_str).unwrap_or_default().into(),
                    }
                })
                .collect();
            ClaudeRequestRow {
                id: req.id as i32,
                is_question: !req.questions.is_empty(),
                title: request_title(lang, req).into(),
                project: base_name(&req.cwd).into(),
                detail: req.detail.as_str().into(),
                questions: ModelRc::new(VecModel::from(questions)),
                can_send: state.can_send_answers(req),
            }
        })
        .collect();

    let sessions: Vec<ClaudeSessionRow> = state
        .snapshot
        .sessions
        .iter()
        .map(|s| {
            let proj = base_name(&s.cwd);
            let project = if proj.is_empty() {
                s.id.chars().take(8).collect::<String>()
            } else {
                proj.to_string()
            };
            ClaudeSessionRow {
                id: s.id.as_str().into(),
                project: project.into(),
                status: session_status(lang, s).into(),
                state: s.state.as_str().into(),
                ago: clipboard::ago((s.updated / 1000) as i64, lang, now_secs).into(),
            }
        })
        .collect();

    ClaudeView {
        pill_active: top.is_some(),
        pill_title: top.map(|r| request_title(lang, r)).unwrap_or_default().into(),
        pill_project: top.map(|r| base_name(&r.cwd)).unwrap_or_default().into(),
        pill_more: if more > 0 { format!("+{more}").into() } else { "".into() },
        hooks_installed: state.hooks_installed,
        hooks_busy: state.hooks_busy,
        empty: state.snapshot.requests.is_empty() && state.snapshot.sessions.is_empty(),
        error: state.error.as_str().into(),
        requests: ModelRc::new(VecModel::from(requests)),
        sessions: ModelRc::new(VecModel::from(sessions)),
        l_allow: t(lang, "claude.allow").into(),
        l_deny: t(lang, "claude.deny").into(),
        l_terminal: t(lang, "claude.terminal").into(),
        l_send: t(lang, "claude.send").into(),
        l_other: t(lang, "claude.other").into(),
        l_no_hooks: t(lang, "claude.noHooks").into(),
        l_install_hooks: t(lang, "claude.installHooks").into(),
        l_no_sessions: t(lang, "claude.noSessions").into(),
        l_sessions: t(lang, "claude.sessions").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    #[test]
    fn install_keeps_user_hooks_and_uninstall_restores() {
        let user = json!({
            "model": "opus",
            "hooks": {
                "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }]
            }
        });
        let on = rewrite(user.clone(), true).unwrap();
        assert_eq!(on["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(on["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 600);
        assert_eq!(on["hooks"]["PreToolUse"][0]["matcher"], "*");
        // Installing twice doesn't duplicate.
        let twice = rewrite(on.clone(), true).unwrap();
        assert_eq!(twice["hooks"]["Stop"].as_array().unwrap().len(), 2);
        // Uninstalling restores the user's exact object.
        assert_eq!(rewrite(twice, false).unwrap(), user);
        // Nothing of the user's: the hooks key goes away entirely.
        assert_eq!(rewrite(rewrite(json!({}), true).unwrap(), false).unwrap(), json!({}));
        assert!(matches!(rewrite(json!([1]), true), Err(ClaudeError::NotObject)));
        assert!(matches!(rewrite(json!({ "hooks": "bad" }), true), Err(ClaudeError::HooksNotObject)));
        assert!(matches!(rewrite(json!({ "hooks": { "Stop": "bad" } }), true), Err(ClaudeError::HookNotList(_))));
    }

    #[test]
    fn hooks_file_install_backup_upgrade_and_uninstall() {
        let dir = std::env::temp_dir().join(format!("keby-claude-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");

        assert!(!hooks_installed_at(&path));
        assert!(hooks_install_at(&path, true).unwrap());
        assert!(hooks_installed_at(&path));
        assert!(path.exists());

        // Simulate an older Keby hook with shorter timeout and verify upgrade_hooks_at fixes it.
        let old = json!({
            "hooks": {
                "PreToolUse": [{ "matcher": "*", "hooks": [{ "type": "command", "command": hook_command(), "timeout": 10 }] }]
            }
        });
        std::fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
        upgrade_hooks_at(&path);
        let upgraded = read_settings(&path).unwrap();
        assert_eq!(upgraded["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"], 600);
        assert!(path.with_extension("json.keby-backup").exists());

        // Uninstall cleanly.
        assert!(!hooks_install_at(&path, false).unwrap());
        assert!(!hooks_installed_at(&path));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detail_names_what_the_tool_touches() {
        assert_eq!(detail(&json!({ "command": "rm  -rf\n build" })), "rm -rf build");
        assert_eq!(detail(&json!({ "file_path": "C:\\a\\b.rs", "old_string": "x" })), "C:\\a\\b.rs");
        assert_eq!(detail(&json!({ "url": "https://example.com" })), "https://example.com");
        assert_eq!(detail(&Value::Null), "");
    }

    #[test]
    fn base_name_handles_windows_and_posix_paths() {
        assert_eq!(base_name(r"C:\Users\Kevin\Projects\keby-island"), "keby-island");
        assert_eq!(base_name(r"C:\Users\Kevin\Projects\keby-island\"), "keby-island");
        assert_eq!(base_name("/home/dev/app/"), "app");
        assert_eq!(base_name("solo"), "solo");
        assert_eq!(base_name(""), "");
    }

    #[test]
    fn session_lifecycle_transitions_and_stale_pruning() {
        let mut store = Store::default();
        let t0 = 1_000_000;

        process_event(&mut store, &json!({ "session_id": "s1", "cwd": r"D:\Proj\alpha", "hook_event_name": "SessionStart" }), t0);
        let snap = store.snapshot(t0);
        assert_eq!(snap.sessions.len(), 1);
        assert_eq!(snap.sessions[0].state, SessionState::Idle);

        process_event(
            &mut store,
            &json!({ "session_id": "s1", "cwd": r"D:\Proj\alpha", "hook_event_name": "UserPromptSubmit", "prompt": "fix   the   bug" }),
            t0 + 1000,
        );
        let snap = store.snapshot(t0 + 1000);
        assert_eq!(snap.sessions[0].state, SessionState::Working);
        assert_eq!(snap.sessions[0].prompt, "fix the bug");
        assert_eq!(snap.sessions[0].tool, None);

        process_event(
            &mut store,
            &json!({ "session_id": "s1", "hook_event_name": "PreToolUse", "tool_name": "Bash" }),
            t0 + 2000,
        );
        let snap = store.snapshot(t0 + 2000);
        assert_eq!(snap.sessions[0].state, SessionState::Working);
        assert_eq!(snap.sessions[0].tool.as_deref(), Some("Bash"));

        process_event(
            &mut store,
            &json!({ "session_id": "s1", "hook_event_name": "Notification", "notification_type": "permission_prompt" }),
            t0 + 3000,
        );
        assert_eq!(store.snapshot(t0 + 3000).sessions[0].state, SessionState::Waiting);

        process_event(&mut store, &json!({ "session_id": "s1", "hook_event_name": "Stop" }), t0 + 4000);
        let snap = store.snapshot(t0 + 4000);
        assert_eq!(snap.sessions[0].state, SessionState::Idle);
        assert_eq!(snap.sessions[0].tool, None);

        // Stale session pruned after STALE_MS.
        assert!(store.snapshot(t0 + 4000 + STALE_MS + 1).sessions.is_empty());

        // SessionEnd removes immediately.
        process_event(&mut store, &json!({ "session_id": "s2", "cwd": r"D:\Proj\beta", "hook_event_name": "SessionStart" }), t0);
        assert_eq!(store.snapshot(t0).sessions.len(), 1);
        process_event(&mut store, &json!({ "session_id": "s2", "hook_event_name": "SessionEnd" }), t0 + 100);
        assert!(store.snapshot(t0 + 100).sessions.is_empty());
    }

    #[test]
    fn permission_request_allow_deny_and_terminal_replies() {
        let mut store = Store::default();
        let t0 = 5_000;

        let action = process_event(
            &mut store,
            &json!({
                "session_id": "s1",
                "cwd": r"D:\Proj\keby",
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash",
                "tool_input": { "command": "cargo test" }
            }),
            t0,
        );
        let HookAction::WaitPermission { session, cwd, tool, detail } = action.unwrap() else {
            panic!("expected WaitPermission");
        };
        assert_eq!(tool, "Bash");
        assert_eq!(detail, "cargo test");

        // Allow
        let (id1, rx1) = store.push_request(&session, &cwd, tool.clone(), detail.clone(), Vec::new(), None, t0);
        assert_eq!(store.snapshot(t0).sessions[0].state, SessionState::Waiting);
        store.reply(id1, Reply::Decision(Decision::Allow)).unwrap();
        let r1 = rx1.recv().unwrap();
        store.finish_request(id1, &session, &cwd, &r1, t0 + 10);
        assert_eq!(store.snapshot(t0 + 10).sessions[0].state, SessionState::Working);
        let out1 = format_permission_reply(r1).unwrap();
        assert_eq!(out1["hookSpecificOutput"]["decision"]["behavior"], "allow");

        // Deny
        let (id2, rx2) = store.push_request(&session, &cwd, tool.clone(), detail.clone(), Vec::new(), None, t0 + 20);
        store.reply(id2, Reply::Decision(Decision::Deny)).unwrap();
        let r2 = rx2.recv().unwrap();
        store.finish_request(id2, &session, &cwd, &r2, t0 + 30);
        let out2 = format_permission_reply(r2).unwrap();
        assert_eq!(out2["hookSpecificOutput"]["decision"]["behavior"], "deny");

        // Terminal hands back None so Claude Code prompts in terminal
        let (id3, rx3) = store.push_request(&session, &cwd, tool, detail, Vec::new(), None, t0 + 40);
        store.reply(id3, Reply::Decision(Decision::Terminal)).unwrap();
        let r3 = rx3.recv().unwrap();
        store.finish_request(id3, &session, &cwd, &r3, t0 + 50);
        assert!(format_permission_reply(r3).is_none());
        // Already answered → RequestGone
        assert_eq!(store.reply(id3, Reply::Decision(Decision::Allow)), Err(ClaudeError::RequestGone));
    }

    #[test]
    fn ask_user_question_single_multi_other_and_reply_format() {
        let mut store = Store::default();
        let t0 = 10_000;
        let payload = json!({
            "session_id": "s1",
            "cwd": r"D:\Proj\keby",
            "hook_event_name": "PreToolUse",
            "tool_name": "AskUserQuestion",
            "tool_input": {
                "questions": [
                    {
                        "header": "Mode",
                        "question": "Which renderer?",
                        "multiSelect": false,
                        "options": [
                            { "label": "Software", "description": "Low RAM" },
                            { "label": "OpenGL", "description": "GPU" }
                        ]
                    },
                    {
                        "header": "Extras",
                        "question": "Pick features",
                        "multiSelect": true,
                        "options": [
                            { "label": "Hooks", "description": "" },
                            { "label": "Toast", "description": "" }
                        ]
                    }
                ]
            }
        });

        let HookAction::WaitQuestion { session, cwd, detail, questions, raw_questions } =
            process_event(&mut store, &payload, t0).unwrap()
        else {
            panic!("expected WaitQuestion");
        };
        assert_eq!(detail, "Which renderer?");
        assert_eq!(questions.len(), 2);

        let (req_id, rx) = store.push_request(&session, &cwd, QUESTION_TOOL.into(), detail, questions, Some(raw_questions.clone()), t0);
        let mut ui = ClaudeState::default();
        let upd = ui.apply_snapshot(store.snapshot(t0), En);
        assert_eq!(upd.open_tab_peek_ms, Some(PEEK_MS));
        assert!(ui.build_answers(req_id).is_none());

        // Pick single-select option, then toggle multi-select options + custom other text.
        ui.toggle_option(req_id, 0, "Software");
        assert!(ui.build_answers(req_id).is_none());
        ui.toggle_option(req_id, 1, "Hooks");
        ui.toggle_option(req_id, 1, "Toast");
        ui.set_other(req_id, 1, "Custom".into());

        let answers = ui.build_answers(req_id).unwrap();
        assert_eq!(answers["Which renderer?"], "Software");
        assert_eq!(answers["Pick features"], "Hooks, Toast, Custom");

        // Typing "Other" on a single-select question clears the radio pick.
        ui.set_other(req_id, 0, "Vulkan".into());
        let answers2 = ui.build_answers(req_id).unwrap();
        assert_eq!(answers2["Which renderer?"], "Vulkan");

        store.reply(req_id, Reply::Answers(answers2)).unwrap();
        let reply = rx.recv().unwrap();
        let out = format_question_reply(reply, raw_questions).unwrap();
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "allow");
        assert_eq!(out["hookSpecificOutput"]["updatedInput"]["answers"]["Which renderer?"], "Vulkan");
    }

    #[test]
    fn http_server_rejects_origin_and_bad_paths() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let _ = handle_connection(stream, Duration::from_millis(50), &|| {});
            }
        });

        // Request with Origin header must be rejected with 403.
        let mut c1 = TcpStream::connect(addr).unwrap();
        write!(
            c1,
            "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
        )
        .unwrap();
        let mut resp1 = String::new();
        c1.read_to_string(&mut resp1).unwrap();
        assert!(resp1.starts_with("HTTP/1.1 403 Forbidden"), "{resp1}");

        // Valid POST to /keby-hook with application/json returns 200 OK.
        let body = r#"{"session_id":"http-test","cwd":"D:\\Proj\\ok","hook_event_name":"SessionEnd"}"#;
        let mut c2 = TcpStream::connect(addr).unwrap();
        write!(
            c2,
            "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut resp2 = String::new();
        c2.read_to_string(&mut resp2).unwrap();
        assert!(resp2.starts_with("HTTP/1.1 200 OK"), "{resp2}");

        server.join().unwrap();
    }

    #[test]
    fn view_formats_english_and_indonesian_and_emits_done_toast() {
        let mut state = ClaudeState { hooks_installed: true, ..ClaudeState::default() };
        let snap_working = Snapshot {
            sessions: vec![Session {
                id: "s1".into(),
                cwd: r"D:\Proj\keby-island".into(),
                state: SessionState::Working,
                tool: Some("Edit".into()),
                prompt: "add claude tab".into(),
                updated: 1_000_000 * 1000,
            }],
            requests: vec![
                Request {
                    id: 1,
                    session: "s1".into(),
                    cwd: r"D:\Proj\keby-island".into(),
                    tool: "Bash".into(),
                    detail: "cargo test".into(),
                    questions: Vec::new(),
                    raw_questions: None,
                    at: 1_000_000 * 1000,
                },
                Request {
                    id: 2,
                    session: "s1".into(),
                    cwd: r"D:\Proj\keby-island".into(),
                    tool: "Write".into(),
                    detail: "foo.rs".into(),
                    questions: Vec::new(),
                    raw_questions: None,
                    at: 1_000_000 * 1000,
                },
            ],
        };
        let u1 = state.apply_snapshot(snap_working, En);
        assert_eq!(u1.open_tab_peek_ms, Some(PEEK_MS));
        assert!(u1.done_toasts.is_empty());
        assert!(state.is_working());
        assert!(state.has_pending_request());

        let v_en = view(En, &state, 1_000_005);
        assert!(v_en.pill_active);
        assert_eq!(v_en.pill_title.as_str(), "Claude wants to use Bash");
        assert_eq!(v_en.pill_project.as_str(), "keby-island");
        assert_eq!(v_en.pill_more.as_str(), "+1");
        assert_eq!(v_en.l_allow.as_str(), "Allow");
        assert_eq!(v_en.l_deny.as_str(), "Deny");
        assert_eq!(v_en.l_terminal.as_str(), "In terminal");
        assert_eq!(v_en.sessions.row_data(0).unwrap().status.as_str(), "Working · Edit · add claude tab");

        let v_id = view(Id, &state, 1_000_005);
        assert_eq!(v_id.pill_title.as_str(), "Claude mau pakai Bash");
        assert_eq!(v_id.l_allow.as_str(), "Izinkan");
        assert_eq!(v_id.l_deny.as_str(), "Tolak");
        assert_eq!(v_id.l_terminal.as_str(), "Di terminal");
        assert_eq!(v_id.sessions.row_data(0).unwrap().status.as_str(), "Lagi kerja · Edit · add claude tab");

        // Transition Working -> Idle emits the "Claude finished" toast in the active language.
        let snap_idle = Snapshot {
            sessions: vec![Session {
                id: "s1".into(),
                cwd: r"D:\Proj\keby-island".into(),
                state: SessionState::Idle,
                tool: None,
                prompt: "add claude tab".into(),
                updated: 1_000_020 * 1000,
            }],
            requests: Vec::new(),
        };
        let u2 = state.apply_snapshot(snap_idle, Id);
        assert_eq!(u2.open_tab_peek_ms, None);
        assert_eq!(u2.done_toasts, vec!["Claude selesai · keby-island"]);
        assert!(!state.is_working());
        assert!(!state.has_pending_request());
        assert_eq!(rail_tab(En).id, TAB_CLAUDE);
        assert_eq!(rail_tab(Id).label.as_str(), "Claude");
    }

    #[test]
    fn errors_format_in_both_languages() {
        assert_eq!(ClaudeError::RequestGone.message(En), "Claude already moved on from this request");
        assert_eq!(ClaudeError::RequestGone.message(Id), "Claude sudah lanjut dari permintaan ini");
        assert_eq!(ClaudeError::IncompleteAnswers.message(En), "Pick an answer for every question");
        assert_eq!(ClaudeError::IncompleteAnswers.message(Id), "Pilih jawaban untuk tiap pertanyaan");
        assert_eq!(ClaudeError::HookNotList("Stop".into()).message(En), "hooks.Stop: not a list");
        assert_eq!(ClaudeError::HookNotList("Stop".into()).message(Id), "hooks.Stop: bukan list");
    }
}
