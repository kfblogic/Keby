import { useEffect, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { CLAUDE_EVENT, claudeApi, type ClaudeQuestion, type ClaudeRequest, type ClaudeSession, type ClaudeState } from "../lib/ipc";
import { useT } from "../lib/i18n";
import { MascotSpot } from "../island/Keby";
import { ago } from "../clipboard/Clipboard";

const EMPTY: ClaudeState = { sessions: [], requests: [] };

export const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

/** Claude Code sessions + open permission prompts, pushed by Rust as hooks fire. */
export function useClaude() {
  const [state, setState] = useState<ClaudeState>(EMPTY);
  useEffect(() => {
    claudeApi.state().then(setState, () => {});
    const un = listen<ClaudeState>(CLAUDE_EVENT, ({ payload }) => setState(payload));
    return () => void un.then((f) => f());
  }, []);
  return state;
}

export const ClaudeGlyph = ({ className = "size-3.5" }: { className?: string }) => (
  <svg viewBox="0 0 24 24" className={className} fill="currentColor" aria-hidden>
    <path d="M12 2.5 13.9 9a2 2 0 0 0 1.2 1.2l6.4 1.8-6.4 1.8a2 2 0 0 0-1.2 1.2L12 21.5 10.1 15a2 2 0 0 0-1.2-1.2L2.5 12l6.4-1.8A2 2 0 0 0 10.1 9z" />
  </svg>
);

/** Compact pill while Claude waits for a permission answer. */
export function ClaudePill({ req, more }: { req: ClaudeRequest; more: number }) {
  const t = useT();
  return (
    <div className="island-content flex h-full items-center gap-2.5 px-3.5 text-[13px]" role="status">
      <span className="grid size-6 shrink-0 place-items-center rounded-full bg-[rgb(var(--tint)/0.2)] text-[rgb(var(--tint))]">
        <ClaudeGlyph />
      </span>
      <span className="min-w-0 flex-1 truncate">
        <span className="font-medium">{req.questions ? t("claude.question") : t("claude.asks", { tool: req.tool })}</span>
        <span className="opacity-60"> · {baseName(req.cwd)}</span>
      </span>
      {more > 0 && <span className="shrink-0 rounded-full bg-current/15 px-1.5 text-[11px] tabular-nums">+{more}</span>}
    </div>
  );
}

/** One of Claude's questions: pick an option (several when multi-select) or type your own. */
function QuestionField({ q, picked, other, onPick, onOther }: { q: ClaudeQuestion; picked: string[]; other: string; onPick: (labels: string[]) => void; onOther: (text: string) => void }) {
  const t = useT();
  const toggle = (label: string) =>
    onPick(q.multiSelect ? (picked.includes(label) ? picked.filter((x) => x !== label) : [...picked, label]) : [label]);
  return (
    <fieldset className="flex flex-col gap-1">
      <legend className="mb-1 text-[12.5px] leading-snug">
        {q.header && <span className="mr-1.5 rounded-full bg-current/15 px-1.5 py-px text-[10.5px] font-semibold uppercase tracking-wide opacity-80">{q.header}</span>}
        <span className="select-text">{q.question}</span>
      </legend>
      <div className="flex flex-col gap-1" role={q.multiSelect ? "group" : "radiogroup"}>
        {q.options.map((o) => {
          const on = picked.includes(o.label);
          return (
            <button
              key={o.label}
              role={q.multiSelect ? "checkbox" : "radio"}
              aria-checked={on}
              title={o.description}
              onClick={() => toggle(o.label)}
              className={`rounded-xl px-2.5 py-1 text-left text-[12px] transition-colors ${on ? "bg-[rgb(var(--tint)/0.25)] text-[rgb(var(--tint))]" : "bg-current/10 hover:bg-current/15"}`}
            >
              <span className="block font-medium">{o.label}</span>
              {o.description && <span className="line-clamp-2 block text-[11px] opacity-60">{o.description}</span>}
            </button>
          );
        })}
        <input
          value={other}
          onChange={(e) => {
            onOther(e.target.value);
            if (!q.multiSelect && e.target.value) onPick([]);
          }}
          placeholder={t("claude.other")}
          aria-label={t("claude.other")}
          className="rounded-xl bg-current/10 px-2.5 py-1 text-[12px] outline-none placeholder:opacity-50 focus:bg-current/15"
        />
      </div>
    </fieldset>
  );
}

/** Claude's multiple-choice question(s): answered here, Claude Code then carries on without prompting. */
function Questions({ req, questions }: { req: ClaudeRequest; questions: ClaudeQuestion[] }) {
  const t = useT();
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [other, setOther] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const answer = (q: ClaudeQuestion) => [...(picked[q.question] ?? []), ...(other[q.question]?.trim() ? [other[q.question].trim()] : [])].join(", ");
  const ready = questions.every((q) => answer(q));
  const send = () =>
    claudeApi.answer(req.id, Object.fromEntries(questions.map((q) => [q.question, answer(q)]))).catch((e) => setError(String(e)));
  return (
    <li className="flex flex-col gap-2 rounded-2xl bg-current/10 p-2.5">
      <div className="flex items-center gap-1.5 text-[12px]">
        <span className="text-[rgb(var(--tint))]"><ClaudeGlyph /></span>
        <span className="min-w-0 flex-1 truncate font-medium">{t("claude.question")}</span>
        <span className="shrink-0 truncate opacity-50" title={req.cwd}>{baseName(req.cwd)}</span>
      </div>
      {questions.map((q) => (
        <QuestionField
          key={q.question}
          q={q}
          picked={picked[q.question] ?? []}
          other={other[q.question] ?? ""}
          onPick={(l) => setPicked((p) => ({ ...p, [q.question]: l }))}
          onOther={(text) => setOther((o) => ({ ...o, [q.question]: text }))}
        />
      ))}
      {error && <p className="truncate text-[11px] text-red-400" title={error}>{error}</p>}
      <div className="flex gap-1.5 text-[12px] font-medium">
        <button
          disabled={!ready}
          className="flex-1 rounded-full bg-[rgb(var(--tint)/0.25)] py-1 text-[rgb(var(--tint))] hover:bg-[rgb(var(--tint)/0.35)] disabled:opacity-40"
          onClick={send}
        >
          {t("claude.send")}
        </button>
        <button className="rounded-full px-2 py-1 opacity-60 hover:bg-current/10 hover:opacity-100" title={t("claude.terminalHint")} onClick={() => claudeApi.decide(req.id, "terminal").catch((e) => setError(String(e)))}>
          {t("claude.terminal")}
        </button>
      </div>
    </li>
  );
}

function Ask({ req }: { req: ClaudeRequest }) {
  const t = useT();
  const [error, setError] = useState<string | null>(null);
  const decide = (d: "allow" | "deny" | "terminal") => claudeApi.decide(req.id, d).catch((e) => setError(String(e)));
  return (
    <li className="flex flex-col gap-1.5 rounded-2xl bg-current/10 p-2.5">
      <div className="flex items-center gap-1.5 text-[12px]">
        <span className="text-[rgb(var(--tint))]"><ClaudeGlyph /></span>
        <span className="min-w-0 flex-1 truncate font-medium">{t("claude.asks", { tool: req.tool })}</span>
        <span className="shrink-0 truncate opacity-50" title={req.cwd}>{baseName(req.cwd)}</span>
      </div>
      {req.detail && (
        <code className="line-clamp-2 select-text break-all rounded-lg bg-black/25 px-2 py-1 font-mono text-[11.5px] leading-snug" title={req.detail}>
          {req.detail}
        </code>
      )}
      {error && <p className="truncate text-[11px] text-red-400" title={error}>{error}</p>}
      <div className="flex gap-1.5 text-[12px] font-medium">
        <button className="flex-1 rounded-full bg-[rgb(var(--tint)/0.25)] py-1 text-[rgb(var(--tint))] hover:bg-[rgb(var(--tint)/0.35)]" onClick={() => decide("allow")}>
          {t("claude.allow")}
        </button>
        <button className="flex-1 rounded-full bg-current/10 py-1 hover:bg-current/20" onClick={() => decide("deny")}>
          {t("claude.deny")}
        </button>
        <button className="rounded-full px-2 py-1 opacity-60 hover:bg-current/10 hover:opacity-100" title={t("claude.terminalHint")} onClick={() => decide("terminal")}>
          {t("claude.terminal")}
        </button>
      </div>
    </li>
  );
}

function Row({ s }: { s: ClaudeSession }) {
  const t = useT();
  const status =
    s.state === "working" ? (s.tool ? t("claude.workingTool", { tool: s.tool }) : t("claude.working")) : s.state === "waiting" ? t("claude.waiting") : t("claude.idle");
  return (
    <li className="flex items-center gap-2 rounded-lg px-1 py-1.5">
      <span
        className={`size-2 shrink-0 rounded-full ${
          s.state === "working" ? "animate-pulse bg-[rgb(var(--tint))]" : s.state === "waiting" ? "bg-amber-400" : "bg-current/25"
        }`}
        aria-hidden
      />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[13px] font-medium" title={s.cwd}>{baseName(s.cwd) || s.id.slice(0, 8)}</span>
        <span className="block truncate text-[11px] opacity-55" title={s.prompt}>
          {status}
          {s.prompt && ` · ${s.prompt}`}
        </span>
      </span>
      <span className="shrink-0 text-[11px] tabular-nums opacity-40">{ago(Math.floor(s.updated / 1000), t)}</span>
    </li>
  );
}

function Empty({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 px-4 text-center text-sm">
      <MascotSpot mood="vibe" />
      {children}
    </div>
  );
}

/** Status of Claude Code sessions and their permission prompts. */
export function Claude({ state }: { state: ClaudeState }) {
  const t = useT();
  const [hooks, setHooks] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => void claudeApi.hooksInstalled().then(setHooks, () => setHooks(false)), []);

  if (!state.sessions.length && !state.requests.length) {
    return (
      <Empty>
        {hooks === false ? (
          <>
            <span className="opacity-60">{t("claude.noHooks")}</span>
            <button
              className="rounded-full bg-[rgb(var(--tint)/0.25)] px-3 py-1 text-xs font-medium text-[rgb(var(--tint))] hover:bg-[rgb(var(--tint)/0.35)]"
              onClick={() => claudeApi.installHooks(true).then(setHooks, (e) => setError(String(e)))}
            >
              {t("claude.installHooks")}
            </button>
            {error && <span className="line-clamp-2 text-[11px] text-red-400">{error}</span>}
          </>
        ) : (
          <span className="opacity-50">{t("claude.noSessions")}</span>
        )}
      </Empty>
    );
  }

  return (
    <ul className="soft-scroll -mx-1 flex h-full min-h-0 flex-col gap-1 overflow-y-auto px-1" aria-label={t("claude.sessions")}>
      {state.requests.map((r) => (r.questions?.length ? <Questions key={r.id} req={r} questions={r.questions} /> : <Ask key={r.id} req={r} />))}
      {state.sessions.map((s) => <Row key={s.id} s={s} />)}
    </ul>
  );
}
