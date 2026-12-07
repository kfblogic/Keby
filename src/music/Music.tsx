import type { ReactNode } from "react";
import { settingsApi, type NowPlaying } from "../lib/ipc";
import { formatTime, livePosition, useTick, type useMedia } from "../lib/useMedia";
import { useVolume } from "../lib/useVolume";
import { useEffect, useLayoutEffect, useRef } from "react";
import { currentLine, lineWords, sungWords, type LyricsState } from "../lib/useLyrics";
import { useT } from "../lib/i18n";
import { KebyBadge, MascotSpot, useMascot, type Mood } from "../island/Keby";

type Media = ReturnType<typeof useMedia>;

const Glyph = ({ children, className = "size-4" }: { children: ReactNode; className?: string }) => (
  <svg viewBox="0 0 24 24" className={className} fill="currentColor" aria-hidden>
    {children}
  </svg>
);
// Play is nudged left (box spans x 6.5..18.8) so it reads centred in the disc.
const PlayIcon = ({ className }: { className?: string }) => <Glyph className={className}><path d="M6.5 5.5v13a1 1 0 0 0 1.5.86l10.4-6.5a1 1 0 0 0 0-1.72L8 4.64A1 1 0 0 0 6.5 5.5z" /></Glyph>;
const PauseIcon = ({ className }: { className?: string }) => <Glyph className={className}><rect x="6" y="5" width="4" height="14" rx="1" /><rect x="14" y="5" width="4" height="14" rx="1" /></Glyph>;
// Prev/next are exact mirrors spanning x 5..19, so both sit dead-centre in their buttons.
const PrevIcon = () => <Glyph className="size-5"><path d="M5 5h2.2v14H5zM19 6.2v11.6a1 1 0 0 1-1.55.83L8.6 13a1.2 1.2 0 0 1 0-2l8.85-5.63A1 1 0 0 1 19 6.2z" /></Glyph>;
const NextIcon = () => <Glyph className="size-5"><path d="M16.8 5H19v14h-2.2zM5 6.2v11.6a1 1 0 0 0 1.55.83L15.4 13a1.2 1.2 0 0 0 0-2L6.55 5.37A1 1 0 0 0 5 6.2z" /></Glyph>;

/** `size` is any CSS length, so the expanded cover can follow the panel (container units). */
function Cover({ src, size, rounded }: { src: string | null; size: number | string; rounded: string }) {
  return src ? (
    <img src={src} alt="" draggable={false} className={`shrink-0 object-cover ${rounded}`} style={{ width: size, height: size }} />
  ) : (
    <div className={`grid shrink-0 place-items-center bg-current/10 ${rounded}`} style={{ width: size, height: size }} aria-hidden>
      <svg viewBox="0 0 24 24" className="size-1/2 opacity-50" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round">
        <path d="M9 18V5l11-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="17" cy="16" r="3" />
      </svg>
    </div>
  );
}

/** Three bars that bounce while playing and rest flat when paused. */
export function Bars({ playing }: { playing: boolean }) {
  return (
    <span className={`eq ${playing ? "eq-on" : ""}`} aria-hidden>
      <i /><i /><i />
    </span>
  );
}

/**
 * One line of text that never gets cut: when it's wider than its box it slides
 * slowly to its end and back. ponytail: measured when the text changes; a pill
 * resized mid-song re-measures on the next line.
 */
function Marquee({ text, className = "" }: { text: string; className?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const inner = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const b = box.current, el = inner.current;
    if (!b || !el) return;
    const over = el.scrollWidth - b.clientWidth;
    el.classList.toggle("marquee", over > 1);
    el.style.setProperty("--d", `${-Math.max(0, over)}px`);
    el.style.animationDuration = `${5 + over / 25}s`;
  }, [text]);
  return (
    <span ref={box} className={`block overflow-hidden whitespace-nowrap ${className}`} title={text}>
      <span ref={inner} className="inline-block">{text}</span>
    </span>
  );
}

/**
 * The whole line being sung: sung words bright, the rest dim. A line wider than
 * the pill slides along so the newest sung word stays in view.
 */
function KaraokeLine({ words, sung, lineKey }: { words: string[]; sung: number; lineKey: number }) {
  const box = useRef<HTMLSpanElement>(null);
  const inner = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const b = box.current, el = inner.current;
    if (!b || !el) return;
    const over = el.scrollWidth - b.clientWidth;
    const last = el.children[Math.max(0, sung - 1)] as HTMLElement | undefined;
    const want = last ? last.offsetLeft + last.offsetWidth - b.clientWidth * 0.7 : 0;
    el.style.transform = `translateX(${-Math.min(Math.max(0, over), Math.max(0, want))}px)`;
  });
  return (
    <span ref={box} className="block overflow-hidden whitespace-nowrap" title={words.join(" ")}>
      <span key={lineKey} ref={inner} className="karaoke lyric-swap relative inline-block">
        {words.map((w, k) => (
          <span key={k} className={k < sung ? "karaoke-sung" : "karaoke-next"}>
            {w}{" "}
          </span>
        ))}
      </span>
    </span>
  );
}

/** Resting pill content while something is playing: the line being sung (else the title) over the artist. */
export function CompactNowPlaying({ now, cover, lyrics }: { now: NowPlaying; cover: string | null; lyrics: LyricsState | null }) {
  const synced = lyrics?.status === "found" ? lyrics.synced : [];
  useTick(now.playing && synced.length > 0, 120);
  const pos = livePosition(now);
  const i = synced.length ? currentLine(synced, pos) : -1;
  const words = i >= 0 ? lineWords(synced, i) : [];
  const mascot = useMascot();
  const artist = now.artist || now.album || now.app;
  return (
    <div className="np-row island-content flex h-full items-center gap-2.5 pl-3 pr-4">
      <Cover src={cover} size={28} rounded="rounded-md" />
      <span key={now.trackKey} className="lyric-swap flex h-full min-w-0 flex-1 flex-col justify-center leading-tight">
        {words.length ? (
          <span className="text-[13px] font-medium">
            <KaraokeLine words={words} sung={sungWords(synced, i, pos).length} lineKey={i} />
          </span>
        ) : (
          <Marquee text={now.title} className="text-[13px] font-medium" />
        )}
        <Marquee text={words.length ? `${artist} · ${now.title}` : artist} className="text-[11px] opacity-60" />
      </span>
      <Bars playing={now.playing} />
      {/* Hidden under 200px (see .np-keby). */}
      {mascot && <KebyBadge mood="vibe" size={22} className="np-keby" />}
    </div>
  );
}

/** Shown for instrumental breaks and before the first sung line. */
const NoteIcon = () => (
  <svg viewBox="0 0 24 24" className="inline size-[1em]" fill="currentColor" aria-hidden>
    <path d="M10 17.5a3 3 0 1 1-2-2.83V5l10-2v11.5a3 3 0 1 1-2-2.83V6.2l-6 1.2z" />
  </svg>
);

/**
 * All the lyrics beside the player. The line being sung is highlighted (its
 * sung words tinted) and kept in the middle of the list as the song goes on.
 */
function FullLyrics({ now, lyrics }: { now: NowPlaying; lyrics: LyricsState }) {
  const t = useT();
  const synced = lyrics.status === "found" ? lyrics.synced : [];
  useTick(now.playing && synced.length > 0, 120);
  const list = useRef<HTMLOListElement>(null);
  const pos = livePosition(now);
  const i = synced.length ? currentLine(synced, pos) : -1;
  const placed = useRef<typeof now.trackKey | null>(null);
  useEffect(() => {
    const l = list.current;
    if (!l) return;
    const cur = l.querySelector<HTMLElement>(".lyric-current");
    // The first lines can't reach the middle (no top padding) and stay at the top; before the first sung line, too.
    const top = cur ? cur.offsetTop - l.clientHeight / 2 + cur.offsetHeight / 2 : 0;
    // A new list or track jumps into place; only following the song glides.
    l.scrollTo({ top, behavior: placed.current === now.trackKey ? "smooth" : "auto" });
    placed.current = now.trackKey;
  }, [i, now.trackKey, lyrics.status]);

  const note = (text: ReactNode, cls = "opacity-50") => <div className={`grid h-full place-items-center px-2 text-center text-xs ${cls}`}>{text}</div>;
  if (lyrics.status === "loading") return note(t("lyrics.loading"));
  if (lyrics.status === "error") return note(t("lyrics.error", { message: lyrics.message }), "text-red-400");
  if (lyrics.status === "notFound" || lyrics.status === "disabled") return note(t("lyrics.notFound"));
  if (lyrics.status === "instrumental") return note(<span className="flex items-center gap-1.5"><NoteIcon /> {t("lyrics.instrumental")}</span>, "opacity-60");

  // Untimed lyrics are listed as they are, with a note that they can't follow the song.
  const lines = synced.length ? synced.map((l) => l.text) : lyrics.plain.split("\n");
  const sung = i >= 0 ? sungWords(synced, i, pos).length : 0;
  const credit = lyrics.source === "lrclib" ? t("lyrics.fromLrclib") : t("lyrics.fromLocal");
  return (
    <ol ref={list} className="lyrics-full soft-scroll relative h-full overflow-y-auto pr-1" aria-label={t("lyrics.show")}>
      {!synced.length && <li className="lyric-meta">{t("lyrics.noSync")}</li>}
      {lines.map((text, k) =>
        k === i ? (
          <li key={k} className="lyric-current" aria-current="true">
            {lineWords(synced, k).map((w, j) => (
              <span key={j} className={j < sung ? "karaoke-sung" : "karaoke-next"}>{w} </span>
            ))}
            {!text.trim() && <NoteIcon />}
          </li>
        ) : (
          <li key={k} className={k < i ? "lyric-past" : "lyric-line"}>{text.trim() || <NoteIcon />}</li>
        ),
      )}
      <li className="lyric-meta">{credit}</li>
    </ol>
  );
}

type Props = {
  media: Media;
  enabled: boolean;
  lyrics: LyricsState | null;
  /** Full lyrics open beside the player; the island widens by `lyricsWidth` for them. */
  showLyrics: boolean;
  onShowLyrics: (on: boolean) => void;
  lyricsWidth: number;
};

export function Music({ media, enabled, lyrics, showLyrics, onShowLyrics, lyricsWidth }: Props) {
  const t = useT();
  const { now, cover, loaded, error, control } = media;
  useTick(!!now?.playing);

  if (!enabled) {
    return (
      <Empty title={t("music.off")} mood="hmm">
        <button className="rounded-full px-3 py-1 text-xs hover:bg-current/10" onClick={() => settingsApi.open()}>
          {t("common.turnOnInSettings")}
        </button>
      </Empty>
    );
  }
  if (!loaded) return <p className="text-xs opacity-40">{t("music.looking")}</p>;
  if (!now) {
    return (
      <Empty title={t("music.nothing")} mood="hmm">
        <span className="max-w-64 text-center text-xs opacity-50">{t("music.nothingHint")}</span>
      </Empty>
    );
  }

  const pos = livePosition(now);
  const pct = now.durationMs > 0 ? (pos / now.durationMs) * 100 : 0;
  const btn = "music-btn grid place-items-center rounded-full transition-colors hover:bg-current/10 disabled:opacity-40 disabled:hover:bg-transparent";

  return (
    <div className="flex h-full min-h-0 gap-4">
    <div className="music-view flex min-w-0 flex-1 items-stretch gap-4">
      <div className="relative isolate shrink-0 self-center">
        <Cover src={cover} size="var(--cover)" rounded="rounded-2xl" />
        {/* Soft glow in the song's colour behind the cover. */}
        <span className="cover-glow" aria-hidden />
      </div>
      <div className="flex min-w-0 flex-1 flex-col justify-between gap-2 py-1">
        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <div className="music-title min-w-0 flex-1 truncate font-semibold leading-tight" title={now.title}>{now.title}</div>
            {lyrics && (
              <button
                aria-label={showLyrics ? t("lyrics.hide") : t("lyrics.show")}
                aria-pressed={showLyrics}
                title={showLyrics ? t("lyrics.hide") : t("lyrics.show")}
                onClick={() => onShowLyrics(!showLyrics)}
                className={`grid size-7 shrink-0 place-items-center rounded-full transition-colors hover:bg-current/10 ${showLyrics ? "bg-current/10 text-[rgb(var(--tint))]" : "opacity-60"}`}
              >
                <svg viewBox="0 0 24 24" className="size-4" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
                  <path d="M4 6h11M4 11h11M4 16h7" />
                  <path d="M19 13v6" />
                  <circle cx="17.5" cy="19" r="1.5" />
                </svg>
              </button>
            )}
          </div>
          <div className="truncate text-xs opacity-60" title={`${now.artist} · ${now.app}`}>
            {now.artist || now.album || t("music.unknownArtist")} <span className="opacity-60">· {now.app}</span>
          </div>
        </div>
        {now.durationMs > 0 && (
          <div className="music-time flex items-center gap-2.5 font-medium tabular-nums">
            <span className="w-10 opacity-80">{formatTime(pos)}</span>
            <div className="h-[5px] flex-1 overflow-hidden rounded-full bg-current/15" role="progressbar" aria-label={t("music.position")} aria-valuemin={0} aria-valuemax={now.durationMs} aria-valuenow={pos}>
              <div className="h-full rounded-full bg-[rgb(var(--tint))] transition-[width] duration-500 ease-linear" style={{ width: `${pct}%` }} />
            </div>
            <span className="w-10 text-right opacity-60">-{formatTime(now.durationMs - pos)}</span>
          </div>
        )}
        <div className="flex items-center">
          <div className="flex items-center gap-1">
          <button aria-label={t("music.previous")} className={btn} disabled={!now.canPrevious} onClick={() => control("previous")}><PrevIcon /></button>
          <button
            aria-label={now.playing ? t("music.pause") : t("music.play")}
            className="music-play grid place-items-center rounded-full bg-current shadow-[0_2px_8px_rgb(0_0_0/0.35)] transition-transform active:scale-95 disabled:opacity-40"
            disabled={!now.canPlayPause}
            onClick={() => control("toggle")}
          >
            <span className="play-ink">{now.playing ? <PauseIcon className="size-[45%]" /> : <PlayIcon className="size-[45%]" />}</span>
          </button>
          <button aria-label={t("music.next")} className={btn} disabled={!now.canNext} onClick={() => control("next")}><NextIcon /></button>
          </div>
          <VolumeControl />
        </div>
        {error && <span className="truncate text-[11px] text-red-400" title={error}>{error}</span>}
      </div>
    </div>
    {lyrics && showLyrics && (
      // The island grew by lyricsWidth; the gap comes out of it so the player keeps its size.
      <div className="lyrics-box min-h-0 shrink-0" style={{ width: lyricsWidth - 16 }}>
        <FullLyrics now={now} lyrics={lyrics} />
      </div>
    )}
    </div>
  );
}

function Empty({ title, mood, children }: { title: string; mood: Mood; children?: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-current/15 px-4 text-sm">
      <MascotSpot mood={mood} />
      <span className="opacity-60">{title}</span>
      {children}
    </div>
  );
}

const SpeakerIcon = ({ level, muted }: { level: number; muted: boolean }) => (
  <svg viewBox="0 0 24 24" className="size-[18px]" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    <path d="M11 5 6 9H3v6h3l5 4z" fill="currentColor" />
    {muted || level === 0 ? (
      <path d="M16 9l5 6M21 9l-5 6" />
    ) : (
      <>
        <path d="M15.5 9.5a3.5 3.5 0 0 1 0 5" />
        {level > 0.5 && <path d="M18.5 7a7 7 0 0 1 0 10" />}
      </>
    )}
  </svg>
);

/** System volume (Windows output device), like the volume flyout. */
function VolumeControl() {
  const t = useT();
  const { vol, error, set, setDragging } = useVolume();
  if (!vol) return error ? <span className="ml-auto truncate text-[11px] opacity-50" title={error}>{t("music.noAudio")}</span> : null;
  const level = vol.muted ? 0 : vol.level;
  return (
    <div className="ml-auto flex min-w-[96px] max-w-[180px] flex-1 items-center gap-1 pl-2" title={error ?? t("music.volumeValue", { n: Math.round(vol.level * 100) })}>
      <button
        aria-label={vol.muted ? t("music.unmute") : t("music.mute")}
        className="grid size-7 shrink-0 place-items-center rounded-full hover:bg-current/10"
        onClick={() => set({ muted: !vol.muted })}
      >
        <SpeakerIcon level={vol.level} muted={vol.muted} />
      </button>
      <input
        type="range"
        min={0}
        max={100}
        value={Math.round(level * 100)}
        aria-label={t("music.volume")}
        aria-valuetext={`${Math.round(level * 100)}%`}
        className="island-range min-w-0 flex-1"
        style={{ ["--fill" as string]: `${level * 100}%` }}
        onPointerDown={() => setDragging(true)}
        onPointerUp={() => setDragging(false)}
        onBlur={() => setDragging(false)}
        onChange={(e) => set({ level: Number(e.target.value) / 100 })}
      />
    </div>
  );
}
