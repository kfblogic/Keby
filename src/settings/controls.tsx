import { useState, type ReactNode } from "react";
import { recordShortcut, shortcutKeys } from "../lib/shortcut";
import { useT, type Key } from "../lib/i18n";
import { PRESET_IDS, islandColors, type ColorChoice } from "../lib/palette";

export function Row({ label, hint, error, children }: { label: string; hint?: string; error?: string | null; children?: ReactNode }) {
  return (
    <div className="row">
      <div className="min-w-0 flex-1">
        <div className="row-label">{label}</div>
        {hint && <div className="row-hint">{hint}</div>}
        {error && <div className="row-error" role="alert">{error}</div>}
      </div>
      {children}
    </div>
  );
}

type SliderProps = {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  format: (v: number) => string;
  onChange: (v: number) => void;
  /** Fired when the slider is grabbed or focused (the preview follows it). */
  onEngage?: () => void;
};

/** System Settings slider: label and value on one line, full-width track below. */
export function SliderRow({ label, value, min, max, step = 1, format, onChange, onEngage }: SliderProps) {
  const fill = `${((value - min) / (max - min)) * 100}%`;
  return (
    <div className="slider-row" onPointerDown={onEngage} onFocus={onEngage}>
      <div className="head">
        <span className="row-label">{label}</span>
        <span className="value mono">{format(value)}</span>
      </div>
      <input
        type="range"
        className="range"
        aria-label={label}
        aria-valuetext={format(value)}
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ ["--fill" as string]: fill }}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </div>
  );
}

export function Switch({ label, checked, onChange, disabled }: { label: string; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return <button type="button" role="switch" aria-label={label} aria-checked={checked} disabled={disabled} className="switch" onClick={() => onChange(!checked)} />;
}

export function Keys({ shortcut }: { shortcut: string }) {
  return (
    <span className="flex items-center gap-1">
      {shortcutKeys(shortcut).map((k) => (
        <kbd key={k} className="keycap">{k}</kbd>
      ))}
    </span>
  );
}

/** Click, then press the combination. Esc cancels; Backspace turns it off. */
export function ShortcutRecorder({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const t = useT();
  const [recording, setRecording] = useState(false);
  const [preview, setPreview] = useState("");
  const [problem, setProblem] = useState<Key | null>(null);
  const stop = () => (setRecording(false), setPreview(""));

  return (
    <div className="flex flex-col items-end gap-1">
      <button
        type="button"
        className="recorder"
        data-recording={recording}
        aria-label={recording ? t("rec.recordingLabel") : t("rec.changeLabel", { value: value || t("rec.offWord") })}
        onClick={() => (setRecording(true), setProblem(null))}
        onBlur={stop}
        onKeyDown={(e) => {
          if (!recording) return;
          e.preventDefault();
          if (e.key === "Escape") return stop();
          if (e.key === "Backspace" && !e.ctrlKey && !e.altKey && !e.metaKey) {
            onChange("");
            return stop();
          }
          const r = recordShortcut(e.nativeEvent);
          if (r.kind === "pending") return setPreview(r.modifiers);
          if (r.kind === "invalid") return setProblem(r.reason);
          onChange(r.shortcut);
          setProblem(null);
          stop();
        }}
      >
        {recording ? (
          preview ? <Keys shortcut={preview + "+…"} /> : <span style={{ color: "var(--blue)" }}>{t("rec.press")}</span>
        ) : value ? (
          <Keys shortcut={value} />
        ) : (
          <span style={{ color: "var(--muted)" }}>{t("rec.off")}</span>
        )}
      </button>
      {problem && <span className="row-error" role="alert">{t(problem)}</span>}
    </div>
  );
}

/** Visual mode picker (theme): a mini screen with the island in each style. */
export function ThemeTiles({ value, onChange }: { value: "dark" | "light"; onChange: (v: "dark" | "light") => void }) {
  const t = useT();
  const opts = [
    { v: "dark" as const, label: t("set.theme.dark"), fill: "#000" },
    { v: "light" as const, label: t("set.theme.light"), fill: "#f5f5f4" },
  ];
  return (
    <div className="tiles" role="radiogroup" aria-label={t("set.themeLabel")}>
      {opts.map((o) => (
        <button
          key={o.v}
          type="button"
          role="radio"
          aria-checked={value === o.v}
          tabIndex={value === o.v ? 0 : -1}
          className="tile-option"
          onClick={() => onChange(o.v)}
          onKeyDown={(e) => {
            if (e.key === "ArrowLeft" || e.key === "ArrowRight") onChange(value === "dark" ? "light" : "dark");
          }}
        >
          <span className="tile-thumb">
            <span className="mini" style={{ background: o.fill }} />
          </span>
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Segmented<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: { value: T; label: string }[]; onChange: (v: T) => void }) {
  return (
    <div className="segmented" role="radiogroup" aria-label={label}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={o.value === value}
          tabIndex={o.value === value ? 0 : -1}
          onClick={() => onChange(o.value)}
          onKeyDown={(e) => {
            if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
            const i = options.findIndex((x) => x.value === value);
            onChange(options[(i + (e.key === "ArrowRight" ? 1 : options.length - 1)) % options.length].value);
          }}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

const CHOICES: ColorChoice[] = [...PRESET_IDS, "custom"];

/** Gradient swatches for the island colour presets, plus the user's own pair. */
export function PresetTiles({ value, theme, custom, onChange }: { value: ColorChoice; theme: "dark" | "light"; custom: [string, string]; onChange: (v: ColorChoice) => void }) {
  const t = useT();
  return (
    <div className="tiles flex-wrap" role="radiogroup" aria-label={t("set.presets")}>
      {CHOICES.map((p, i) => {
        const [a, b] = islandColors({ theme, preset: p, custom, followMusic: false, cover: null });
        return (
          <button
            key={p}
            type="button"
            role="radio"
            aria-checked={value === p}
            tabIndex={value === p ? 0 : -1}
            className="tile-option"
            onClick={() => onChange(p)}
            onKeyDown={(e) => {
              const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
              if (d) onChange(CHOICES[(i + d + CHOICES.length) % CHOICES.length]);
            }}
          >
            <span className="preset-swatch" style={{ background: `linear-gradient(115deg, ${a}, ${b})` }}>
              <span className="mini" style={{ background: `linear-gradient(115deg, ${a}, ${b})` }} />
            </span>
            {t(`preset.${p}` as Key)}
          </button>
        );
      })}
    </div>
  );
}
