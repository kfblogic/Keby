import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { useT, type Key } from "../lib/i18n";

export type View = "music" | "notify" | "calendar" | "shelf" | "clipboard" | "convert" | "weather" | "claude" | "timer";
const TABS: View[] = ["music", "clipboard", "notify", "calendar", "shelf", "claude", "timer", "convert", "weather"];

const Glyph = ({ children }: { children: ReactNode }) => (
  <svg viewBox="0 0 24 24" className="size-[18px]" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    {children}
  </svg>
);

const ICONS: Record<View | "settings", ReactNode> = {
  music: <Glyph><path d="M9 18V5l11-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="17" cy="16" r="3" /></Glyph>,
  shelf: <Glyph><path d="M3 7.5 12 3l9 4.5-9 4.5z" /><path d="m3 12 9 4.5 9-4.5M3 16.5 12 21l9-4.5" /></Glyph>,
  clipboard: <Glyph><rect x="7" y="4" width="10" height="4" rx="1" /><path d="M7 6H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-1" /></Glyph>,
  notify: <Glyph><path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0" /></Glyph>,
  calendar: <Glyph><rect x="4" y="5" width="16" height="15" rx="2" /><path d="M4 10h16M8.5 3v4M15.5 3v4" /></Glyph>,
  convert: <Glyph><path d="M4 9h13l-3.5-3.5M20 15H7l3.5 3.5" /></Glyph>,
  weather: <Glyph><path d="M12 3v1.5M5.6 5.6l1 1M3 12h1.5M17.4 6.6l1-1" /><path d="M8.5 11.5a3.5 3.5 0 0 1 6.6-1.6" /><path d="M17 20a3.5 3.5 0 0 0 0-7 4.6 4.6 0 0 0-8.7 1.5A2.8 2.8 0 0 0 8.6 20z" /></Glyph>,
  claude: <Glyph><path d="M12 3.5 13.6 9a2 2 0 0 0 1.4 1.4l5.5 1.6-5.5 1.6a2 2 0 0 0-1.4 1.4L12 20.5 10.4 15A2 2 0 0 0 9 13.6L3.5 12 9 10.4A2 2 0 0 0 10.4 9z" /></Glyph>,
  timer: <Glyph><circle cx="12" cy="13.5" r="7.5" /><path d="M12 9.5v4l2.5 1.5M9.5 2.5h5" /></Glyph>,
  settings: (
    <Glyph>
      <path d="M4 7h10M18 7h2M4 17h4M12 17h8" />
      <circle cx="16" cy="7" r="2" />
      <circle cx="10" cy="17" r="2" />
    </Glyph>
  ),
};

type Props = {
  view: View;
  onSelect: (v: View) => void;
  onSettings: () => void;
  /** After the items, pushed to the row's end (V2: Keby). */
  head?: ReactNode;
};

/** Icon-only navigation row at the top of the expanded panel; labels on hover/focus. */
export function Rail({ view, onSelect, onSettings, head }: Props) {
  const t = useT();
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  const onKey = (e: KeyboardEvent, i: number) => {
    const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = (i + d + TABS.length) % TABS.length;
    onSelect(TABS[n]);
    refs.current[n]?.focus();
  };

  const tab = (v: View, i: number) =>
    item(t(`island.tab.${v}` as Key), ICONS[v], view === v, () => onSelect(v), i, {
      role: "tab",
      "aria-selected": view === v,
      tabIndex: view === v ? 0 : -1,
      onKeyDown: (e: KeyboardEvent) => onKey(e, i),
    });

  const item = (label: string, icon: ReactNode, active: boolean, onClick: () => void, i: number, extra?: object) => (
    <button
      key={label}
      ref={(el) => void (refs.current[i] = el)}
      aria-label={label}
      onClick={onClick}
      className={`rail-item ${active ? "rail-active" : ""}`}
      style={{ ["--i" as string]: i }}
      {...extra}
    >
      {icon}
      <span className="rail-label" aria-hidden>{label}</span>
    </button>
  );

  return (
    <nav aria-label={t("island.rail")} className="rail">
      <div role="tablist" aria-orientation="horizontal" className="flex gap-0.5">
        {TABS.map(tab)}
      </div>
      <span className="rail-divider" aria-hidden />
      {item(t("island.settings"), ICONS.settings, false, onSettings, TABS.length, { "data-end": "" })}
      {head}
    </nav>
  );
}
