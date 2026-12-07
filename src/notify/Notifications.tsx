import { useState, type ReactNode } from "react";
import { notifyApi, type Notice, type NotifyStatus, type Settings } from "../lib/ipc";
import { useLocale, useT, type Key } from "../lib/i18n";
import { KebyBadge, MascotSpot, useMascot } from "../island/Keby";

/** App logo from Windows, else Keby (or a bell when the mascot is off). */
export function NoticeIcon({ n, size = 24 }: { n: Notice; size?: number }) {
  const mascot = useMascot();
  if (n.icon) return <img src={n.icon} alt="" draggable={false} className="shrink-0 rounded-md object-contain" style={{ width: size, height: size }} />;
  if (mascot) return <KebyBadge mood="yay" size={size} />;
  return (
    <span className="grid shrink-0 place-items-center rounded-full bg-[rgb(var(--tint)/0.2)] text-[rgb(var(--tint))]" style={{ width: size, height: size }} aria-hidden>
      <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round">
        <path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0" />
      </svg>
    </span>
  );
}

/** The line shown for a notice, honouring "hide message text". */
export function noticeText(n: Notice, hideBody: boolean, t: ReturnType<typeof useT>) {
  if (hideBody) return { title: n.app, body: t("notify.newFrom", { app: n.app }) };
  return { title: n.title || n.app, body: n.body };
}

/** A new notification in the compact pill. */
export function NoticePill({ n, hideBody }: { n: Notice; hideBody: boolean }) {
  const t = useT();
  const { title, body } = noticeText(n, hideBody, t);
  return (
    <div className="island-content flex h-full items-center gap-2.5 px-3.5 text-[13px]" role="status">
      <NoticeIcon n={n} />
      <span className="min-w-0 flex-1 truncate">
        <span className="font-medium">{title}</span>
        {body && <span className="opacity-60"> · {body.replace(/\n/g, " ")}</span>}
      </span>
    </div>
  );
}

type Props = {
  status: NotifyStatus;
  items: Notice[];
  settings: Settings;
  update: (patch: Partial<Settings>) => void;
  onDismiss: (id: number) => void;
  /** Jump to the WhatsApp chat or group of this notification. */
  onOpen: (id: number) => void;
  onClear: () => void;
  /** The notification that just opened the notch: shown in full instead of the list. */
  focus: Notice | null;
  onUnfocus: () => void;
};

/** One notification in full: what the notch opens to when it arrives. */
function NoticeDetail({ n, hideBody, onDismiss, onOpen, onMute, onAll }: { n: Notice; hideBody: boolean; onDismiss: () => void; onOpen: () => void; onMute: () => void; onAll: () => void }) {
  const t = useT();
  const locale = useLocale();
  // "Hide message text" still applies here; one click reveals this one.
  const [reveal, setReveal] = useState(false);
  const hidden = hideBody && !reveal;
  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center gap-2.5">
        <NoticeIcon n={n} size={36} />
        <div className="notice-head min-w-0 flex-1">
          <div className="truncate text-xs opacity-60">
            {n.app} · {new Date(n.at || Date.now()).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
          </div>
          <div className="truncate text-[15px] font-semibold leading-tight">{hidden ? t("notify.newFrom", { app: n.app }) : n.title || n.app}</div>
        </div>
      </div>
      <div className="soft-scroll min-h-0 flex-1 overflow-y-auto whitespace-pre-line text-[13px] leading-snug opacity-85">
        {hidden ? (
          <button onClick={() => setReveal(true)} className="rounded-full bg-current/10 px-3 py-1 text-xs hover:bg-current/20">{t("notify.reveal")}</button>
        ) : (
          n.body
        )}
      </div>
      <div className="flex items-center gap-1 text-xs">
        <button onClick={onAll} className="rounded-full px-2.5 py-1 opacity-70 hover:bg-current/10 hover:opacity-100">{t("notify.seeAll")}</button>
        <button onClick={onMute} className="ml-auto rounded-full px-2.5 py-1 opacity-70 hover:bg-current/10 hover:opacity-100">{t("notify.mute", { app: n.app })}</button>
        {n.whatsapp ? (
          <>
            <button onClick={onDismiss} className="rounded-full px-2.5 py-1 opacity-70 hover:bg-current/10 hover:opacity-100">{t("notify.close")}</button>
            <Pill onClick={onOpen}>{t("notify.openChat")}</Pill>
          </>
        ) : (
          <Pill onClick={onDismiss}>{t("notify.close")}</Pill>
        )}
      </div>
    </div>
  );
}

/** Notifications tab: recent toasts, or what's needed before they can appear. */
export function Notifications({ status, items, settings, update, onDismiss, onOpen, onClear, focus, onUnfocus }: Props) {
  const t = useT();
  const locale = useLocale();
  const muted = settings.notifyMutedApps;
  const mute = (app: string) => update({ notifyMutedApps: [...muted, app] });
  const unmute = (app: string) => update({ notifyMutedApps: muted.filter((a) => a !== app) });

  if (status !== "allowed") {
    const action =
      status === "off" ? (
        <Pill onClick={() => update({ notifyEnabled: true })}>{t("notify.turnOn")}</Pill>
      ) : status === "unknown" ? (
        <Pill onClick={() => notifyApi.requestAccess()}>{t("notify.allow")}</Pill>
      ) : status === "denied" ? (
        <Pill onClick={() => notifyApi.openSettings()}>{t("notify.openPrivacy")}</Pill>
      ) : null;
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 px-4 text-center text-sm">
        <MascotSpot mood={status === "denied" || status === "noIdentity" ? "oops" : "hmm"} />
        <span className="max-w-80 opacity-60">{t(`notify.status.${status}` as Key)}</span>
        {action}
      </div>
    );
  }

  if (focus) {
    return (
      <NoticeDetail
        key={focus.id}
        n={focus}
        hideBody={settings.notifyHideBody}
        onDismiss={() => (onDismiss(focus.id), onUnfocus())}
        onOpen={() => (onOpen(focus.id), onUnfocus())}
        onMute={() => (mute(focus.app), onUnfocus())}
        onAll={onUnfocus}
      />
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex items-center gap-2 text-xs">
        <button
          role="switch"
          aria-checked={settings.notifyHideBody}
          onClick={() => update({ notifyHideBody: !settings.notifyHideBody })}
          className="flex items-center gap-2 rounded-full py-0.5 pl-0.5 pr-2 hover:bg-current/10"
        >
          <span className={`relative h-4 w-7 rounded-full transition-colors ${settings.notifyHideBody ? "bg-[rgb(var(--tint))]" : "bg-current/20"}`} aria-hidden>
            <span className={`absolute top-0.5 size-3 rounded-full bg-white shadow transition-[left] ${settings.notifyHideBody ? "left-3.5" : "left-0.5"}`} />
          </span>
          <span className={settings.notifyHideBody ? "" : "opacity-60"}>{t("notify.hideBody")}</span>
        </button>
        {items.length > 0 && (
          <button onClick={onClear} className="ml-auto rounded-full px-2 py-0.5 opacity-60 hover:bg-current/10 hover:opacity-100">
            {t("notify.clear")}
          </button>
        )}
      </div>

      {items.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 px-4 text-center text-sm">
          <MascotSpot mood="idle" />
          <span className="opacity-50">{t("notify.empty")}</span>
        </div>
      ) : (
        <ul className="soft-scroll -mx-1 min-h-0 flex-1 overflow-y-auto">
          {items.map((n) => {
            const { title, body } = noticeText(n, settings.notifyHideBody, t);
            const content = (
              <>
                <NoticeIcon n={n} size={22} />
                <div className="min-w-0 flex-1 text-xs">
                  <div className="flex items-baseline gap-1.5">
                    <span className="min-w-0 truncate font-medium">{title}</span>
                    <span className="ml-auto shrink-0 tabular-nums opacity-40">
                      {new Date(n.at || Date.now()).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
                    </span>
                  </div>
                  {body && <div className="line-clamp-2 whitespace-pre-line opacity-60">{body}</div>}
                </div>
              </>
            );
            return (
              <li key={n.id} className="group flex items-start gap-2 rounded-lg px-1 py-1.5 hover:bg-current/10">
                {n.whatsapp ? (
                  <button onClick={() => onOpen(n.id)} title={t("notify.openChat")} className="flex min-w-0 flex-1 cursor-pointer items-start gap-2 text-left">
                    {content}
                  </button>
                ) : (
                  <div className="flex min-w-0 flex-1 items-start gap-2">{content}</div>
                )}
                <div className="hidden shrink-0 gap-0.5 group-hover:flex">
                  <RowButton label={t("notify.mute", { app: n.app })} onClick={() => mute(n.app)}>
                    <path d="M6 16V11a6 6 0 0 1 9.5-4.9M18 11v5l1.5 2H8M3 3l18 18" />
                  </RowButton>
                  <RowButton label={t("notify.dismiss")} onClick={() => onDismiss(n.id)}>
                    <path d="M6 6l12 12M18 6L6 18" />
                  </RowButton>
                </div>
              </li>
            );
          })}
        </ul>
      )}

      {muted.length > 0 && (
        <div className="flex flex-wrap items-center gap-1 text-[11px]">
          <span className="opacity-50">{t("notify.muted")}</span>
          {muted.map((app) => (
            <button key={app} onClick={() => unmute(app)} title={t("notify.unmute", { app })} className="rounded-full bg-current/10 px-2 py-0.5 hover:bg-current/20">
              {app} ×
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function Pill({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <button onClick={onClick} className="rounded-full bg-[rgb(var(--tint)/0.2)] px-3 py-1 text-xs font-medium text-[rgb(var(--tint))] hover:bg-[rgb(var(--tint)/0.3)]">
      {children}
    </button>
  );
}

function RowButton({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button aria-label={label} title={label} onClick={onClick} className="grid size-6 place-items-center rounded-full opacity-60 hover:bg-current/15 hover:opacity-100">
      <svg viewBox="0 0 24 24" className="size-3.5" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        {children}
      </svg>
    </button>
  );
}
