//! Claude Code sessions in the notch, fed by Claude Code hooks. Each hook runs
//! `curl` against Keby's local server (127.0.0.1:PORT): status hooks answer at
//! once; PermissionRequest waits until the user answers in the notch, or hands
//! the question back to Claude Code's own prompt in the terminal.
//! Keby not running → curl can't connect and Claude Code carries on as usual.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::error::{tr, AppError, AppResult};

pub const EVENT: &str = "claude://changed";
// ponytail: fixed port baked into the hook command; make it a setting if another app ever takes it.
const PORT: u16 = 47823;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Working,
    /// Needs the user (a permission prompt).
    Waiting,
    /// Finished its turn, waiting for the next prompt.
    Idle,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub cwd: String,
    pub state: State,
    /// Tool running right now (Working only).
    pub tool: Option<String>,
    /// Latest prompt, shortened.
    pub prompt: String,
    pub updated: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: u64,
    pub session: String,
    pub cwd: String,
    pub tool: String,
    /// Command, file path, URL… whatever says what the tool is about to touch.
    pub detail: String,
    /// AskUserQuestion's `questions` (question, header, options[{label, description}], multiSelect).
    pub questions: Option<Value>,
    pub at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Deny,
    /// Let Claude Code ask in the terminal instead.
    Terminal,
}

/// What a waiting hook thread gets back.
enum Reply {
    Decision(Decision),
    /// Question text → chosen label(s), comma-joined for multi-select.
    Answers(serde_json::Map<String, Value>),
}

#[derive(Default)]
struct Inner {
    sessions: Vec<Session>,
    requests: Vec<(Request, SyncSender<Reply>)>,
    next_id: u64,
}

static INNER: Mutex<Option<Inner>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Inner) -> R) -> R {
    let mut g = INNER.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Inner::default))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    sessions: Vec<Session>,
    requests: Vec<Request>,
}

fn snapshot() -> Snapshot {
    with(|s| {
        let cut = now_ms().saturating_sub(STALE_MS);
        s.sessions.retain(|x| x.updated >= cut);
        let mut sessions = s.sessions.clone();
        sessions.sort_by(|a, b| b.updated.cmp(&a.updated));
        Snapshot { sessions, requests: s.requests.iter().map(|(r, _)| r.clone()).collect() }
    })
}

fn emit(app: &AppHandle) {
    let _ = app.emit(EVENT, snapshot());
}

fn short(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n { s.chars().take(n - 1).collect::<String>() + "…" } else { s }
}

/// What the tool is about to touch, for the prompt card.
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

/// Hand a session's open prompts back to the terminal (its waiting hook threads return).
fn cancel(s: &mut Inner, session: &str) {
    for (r, tx) in &s.requests {
        if r.session == session {
            let _ = tx.try_send(Reply::Decision(Decision::Terminal));
        }
    }
    s.requests.retain(|(r, _)| r.session != session);
}

/// Update a session; `cancel_asks` answers its stale prompts (Claude Code moved
/// on: a new prompt, or the turn ended, e.g. the user pressed Esc in the terminal).
fn upsert(id: &str, cwd: &str, f: impl FnOnce(&mut Session), cancel_asks: bool) {
    with(|s| {
        let i = match s.sessions.iter().position(|x| x.id == id) {
            Some(i) => i,
            None => {
                s.sessions.push(Session {
                    id: id.into(),
                    cwd: cwd.into(),
                    state: State::Idle,
                    tool: None,
                    prompt: String::new(),
                    updated: 0,
                });
                s.sessions.len() - 1
            }
        };
        let x = &mut s.sessions[i];
        if !cwd.is_empty() {
            x.cwd = cwd.into();
        }
        x.updated = now_ms();
        f(x);
        if cancel_asks {
            cancel(s, id);
        }
    });
}

/// One hook call. Returns the JSON Claude Code reads from stdout (None = no output).
fn handle(app: &AppHandle, v: &Value) -> Option<Value> {
    let id = v["session_id"].as_str().unwrap_or_default();
    if id.is_empty() {
        return None;
    }
    let id = short(id, 80);
    let cwd = short(v["cwd"].as_str().unwrap_or_default(), 400);
    let tool = v["tool_name"].as_str().unwrap_or_default().to_string();
    let out = match v["hook_event_name"].as_str().unwrap_or_default() {
        "SessionStart" => {
            upsert(&id, &cwd, |_| {}, false);
            None
        }
        "UserPromptSubmit" => {
            let prompt = short(v["prompt"].as_str().unwrap_or_default(), 120);
            upsert(&id, &cwd, |x| (x.state, x.tool, x.prompt) = (State::Working, None, prompt), true);
            None
        }
        "PreToolUse" if tool == QUESTION_TOOL && v["tool_input"]["questions"].is_array() => {
            return question(app, &id, &cwd, &v["tool_input"]);
        }
        "PreToolUse" => {
            // No cancel here: parallel tool calls may still have a prompt open.
            upsert(&id, &cwd, |x| (x.state, x.tool) = (State::Working, Some(tool)), false);
            None
        }
        "Notification" if v["notification_type"] == "permission_prompt" => {
            upsert(&id, &cwd, |x| (x.state, x.tool) = (State::Waiting, None), false);
            None
        }
        "Stop" => {
            upsert(&id, &cwd, |x| (x.state, x.tool) = (State::Idle, None), true);
            None
        }
        "SessionEnd" => {
            with(|s| {
                s.sessions.retain(|x| x.id != id);
                cancel(s, &id);
            });
            None
        }
        "PermissionRequest" if TERMINAL_ONLY.contains(&tool.as_str()) => {
            upsert(&id, &cwd, |x| (x.state, x.tool) = (State::Waiting, None), false);
            None
        }
        "PermissionRequest" => return ask(app, &id, &cwd, tool, &v["tool_input"]),
        _ => None,
    };
    emit(app);
    out
}

/// Put a request up in the notch and wait for the user (or a timeout: back to the terminal).
fn wait(app: &AppHandle, session: &str, cwd: &str, tool: String, detail: String, questions: Option<Value>) -> Reply {
    let (tx, rx) = sync_channel(1);
    let req_id = with(|s| {
        s.next_id += 1;
        let req = Request { id: s.next_id, session: session.into(), cwd: cwd.into(), tool, detail, questions, at: now_ms() };
        s.requests.push((req, tx));
        s.next_id
    });
    upsert(session, cwd, |x| (x.state, x.tool) = (State::Waiting, None), false);
    emit(app);

    let reply = rx.recv_timeout(ASK_TIMEOUT).unwrap_or(Reply::Decision(Decision::Terminal));
    with(|s| s.requests.retain(|(r, _)| r.id != req_id));
    if !matches!(reply, Reply::Decision(Decision::Terminal)) {
        upsert(session, cwd, |x| x.state = State::Working, false);
    }
    emit(app);
    reply
}

/// PermissionRequest: Allow / Deny from the notch.
fn ask(app: &AppHandle, session: &str, cwd: &str, tool: String, input: &Value) -> Option<Value> {
    let behavior = match wait(app, session, cwd, tool, detail(input), None) {
        Reply::Decision(Decision::Allow) => json!({ "behavior": "allow" }),
        Reply::Decision(Decision::Deny) => json!({ "behavior": "deny", "message": "The user denied this from Keby Island." }),
        // No output: Claude Code shows its own prompt.
        _ => return None,
    };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": behavior } }))
}

/// AskUserQuestion: the options are picked in the notch, and the tool runs with
/// those answers instead of prompting (Claude Code's documented PreToolUse path:
/// "allow" plus `updatedInput` = the original questions + `answers`).
fn question(app: &AppHandle, session: &str, cwd: &str, input: &Value) -> Option<Value> {
    let questions = input["questions"].clone();
    let first = short(questions[0]["question"].as_str().unwrap_or_default(), 300);
    match wait(app, session, cwd, QUESTION_TOOL.into(), first, Some(questions.clone())) {
        Reply::Answers(answers) => Some(json!({ "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": { "questions": questions, "answers": answers },
        } })),
        _ => None,
    }
}

/// Local hook server. Only plain POSTs to PATH with a JSON body and no Origin
/// header: a web page can't send that to localhost without a CORS preflight,
/// which this server never answers.
pub fn serve(app: AppHandle) {
    upgrade_hooks();
    std::thread::spawn(move || {
        let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => l,
            Err(e) => return log::warn!("claude hook server: port {PORT} unavailable ({e})"),
        };
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = connection(&app, stream) {
                    log::debug!("claude hook connection: {e}");
                }
            });
        }
    });
}

fn connection(app: &AppHandle, mut stream: TcpStream) -> std::io::Result<()> {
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
    let out = handle(app, &v).map(|v| v.to_string()).unwrap_or_default();
    respond(&mut stream, "200 OK", &out)
}

fn respond(s: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}

#[tauri::command]
pub fn claude_state() -> Snapshot {
    snapshot()
}

#[tauri::command]
pub fn claude_decide(app: AppHandle, id: u64, decision: Decision) -> AppResult<()> {
    reply(&app, id, Reply::Decision(decision))
}

/// Answers to an AskUserQuestion request: question text → chosen label(s).
#[tauri::command]
pub fn claude_answer(app: AppHandle, id: u64, answers: serde_json::Map<String, Value>) -> AppResult<()> {
    if answers.is_empty() || answers.values().any(|v| v.as_str().is_none_or(|a| a.trim().is_empty())) {
        return Err(AppError::Invalid(tr("Pick an answer for every question", "Pilih jawaban untuk tiap pertanyaan")));
    }
    reply(&app, id, Reply::Answers(answers))
}

fn reply(app: &AppHandle, id: u64, r: Reply) -> AppResult<()> {
    let sent = with(|s| s.requests.iter().find(|(x, _)| x.id == id).map(|(_, tx)| tx.try_send(r).is_ok()));
    emit(app);
    match sent {
        Some(true) => Ok(()),
        _ => Err(AppError::Invalid(tr("Claude already moved on from this request", "Claude sudah lanjut dari permintaan ini"))),
    }
}

// ---- Installing the hooks into Claude Code's user settings ----

fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude")))?;
    Some(base.join("settings.json"))
}

fn command() -> String {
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
    group["hooks"].as_array().is_some_and(|hs| hs.iter().any(|h| h["command"].as_str().is_some_and(|c| c.contains(PATH))))
}

/// Remove Keby's hook groups (and anything left empty), then add them back if `on`.
fn rewrite(mut root: Value, on: bool) -> AppResult<Value> {
    let obj = root.as_object_mut().ok_or_else(|| AppError::Invalid(tr("settings.json is not a JSON object", "settings.json bukan objek JSON")))?;
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks_obj = hooks.as_object_mut().ok_or_else(|| AppError::Invalid(tr("\"hooks\" in settings.json is not an object", "\"hooks\" di settings.json bukan objek")))?;
    for list in hooks_obj.values_mut() {
        if let Some(a) = list.as_array_mut() {
            a.retain(|g| !is_ours(g));
        }
    }
    hooks_obj.retain(|_, list| list.as_array().is_none_or(|a| !a.is_empty()));
    if on {
        for (event, matcher, timeout) in HOOKS {
            let mut group = json!({ "hooks": [{ "type": "command", "command": command(), "timeout": timeout }] });
            if let Some(m) = matcher {
                group["matcher"] = json!(m);
            }
            match hooks_obj.entry(event).or_insert_with(|| json!([])).as_array_mut() {
                Some(a) => a.push(group),
                None => return Err(AppError::Invalid(format!("hooks.{event}: {}", tr("not a list", "bukan list")))),
            }
        }
    }
    if hooks_obj.is_empty() {
        obj.remove("hooks");
    }
    Ok(root)
}

fn read_settings(path: &PathBuf) -> AppResult<Value> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({})),
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            AppError::Invalid(format!("{} ({e})", tr("~/.claude/settings.json isn't valid JSON, left untouched", "~/.claude/settings.json bukan JSON valid, tidak diubah")))
        }),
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

/// Hooks installed by an older Keby (e.g. a shorter PreToolUse timeout) are
/// brought up to date once at startup; nothing is written when they already match.
fn upgrade_hooks() {
    let Some(path) = settings_path() else { return };
    let Ok(cur) = read_settings(&path) else { return };
    let have = ours(&cur);
    if have.is_empty() {
        return;
    }
    let want = rewrite(json!({}), true).map(|v| ours(&v)).unwrap_or_default();
    if have != want {
        if let Err(e) = claude_hooks_install(true) {
            log::warn!("updating Claude Code hooks: {e}");
        }
    }
}

#[tauri::command]
pub fn claude_hooks_installed() -> bool {
    settings_path()
        .and_then(|p| read_settings(&p).ok())
        .is_some_and(|v| v["hooks"].as_object().is_some_and(|h| h.values().flat_map(|l| l.as_array().into_iter().flatten()).any(is_ours)))
}

/// Add (or remove) Keby's hooks in ~/.claude/settings.json, keeping a backup of the old file.
#[tauri::command]
pub fn claude_hooks_install(on: bool) -> AppResult<bool> {
    let path = settings_path().ok_or(AppError::NotFound)?;
    let next = rewrite(read_settings(&path)?, on)?;
    if path.exists() {
        std::fs::copy(&path, path.with_extension("json.keby-backup"))?;
    } else if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&next).map_err(|e| AppError::Invalid(e.to_string()))?;
    std::fs::write(&path, text + "\n")?;
    Ok(claude_hooks_installed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_keeps_user_hooks_and_uninstall_restores() {
        let user = json!({ "model": "opus", "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }] } });
        let on = rewrite(user.clone(), true).unwrap();
        assert_eq!(on["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(on["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 600);
        // Installing twice doesn't duplicate.
        let twice = rewrite(on.clone(), true).unwrap();
        assert_eq!(twice["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(rewrite(twice, false).unwrap(), user);
        // Nothing of the user's: the hooks key goes away entirely.
        assert_eq!(rewrite(rewrite(json!({}), true).unwrap(), false).unwrap(), json!({}));
        assert!(rewrite(json!([1]), true).is_err());
    }

    #[test]
    fn detail_names_what_the_tool_touches() {
        assert_eq!(detail(&json!({ "command": "rm  -rf\n build" })), "rm -rf build");
        assert_eq!(detail(&json!({ "file_path": "C:\\a\\b.rs", "old_string": "x" })), "C:\\a\\b.rs");
        assert_eq!(detail(&Value::Null), "");
    }

    #[test]
    fn decision_parses_from_frontend() {
        assert_eq!(serde_json::from_str::<Decision>("\"terminal\"").unwrap(), Decision::Terminal);
    }
}
