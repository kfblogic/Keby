// Line glyphs on a 24px grid, one stroke weight, drawn for the sidebar tiles.
import type { ReactNode } from "react";

const Svg = ({ children, sw = 2 }: { children: ReactNode; sw?: number }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={sw} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    {children}
  </svg>
);

export const icons = {
  // Island silhouette hanging from the top edge.
  appearance: <Svg><path d="M3 4h18" /><path d="M7 4v3a4 4 0 0 0 4 4h2a4 4 0 0 0 4-4V4" /><path d="M5 16h14M8 20h8" /></Svg>,
  behavior: <Svg><path d="M5 12h4l2-6 2 12 2-6h4" /></Svg>,
  shortcuts: <Svg><rect x="3" y="6" width="18" height="12" rx="2" /><path d="M7 10h.01M11 10h.01M15 10h.01M8 14h8" /></Svg>,
  music: <Svg><path d="M9 18V5l11-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="17" cy="16" r="3" /></Svg>,
  weather: <Svg><path d="M17.5 19a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.3 2A3.5 3.5 0 0 0 6.5 19z" /></Svg>,
  clipboard: <Svg><rect x="7" y="4" width="10" height="4" rx="1" /><path d="M7 6H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-1" /></Svg>,
  lyrics: <Svg><path d="M4 6h16M4 11h11M4 16h7" /><path d="M17 14v6" /><circle cx="15.5" cy="20" r="1.5" /></Svg>,
  claude: <Svg><path d="M12 3.5 13.6 9a2 2 0 0 0 1.4 1.4l5.5 1.6-5.5 1.6a2 2 0 0 0-1.4 1.4L12 20.5 10.4 15A2 2 0 0 0 9 13.6L3.5 12 9 10.4A2 2 0 0 0 10.4 9z" /></Svg>,
  about: <Svg><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></Svg>,
  search: <Svg sw={2.2}><circle cx="11" cy="11" r="6.5" /><path d="m20 20-4.2-4.2" /></Svg>,
  close: <Svg sw={3}><path d="M7 7l10 10M17 7 7 17" /></Svg>,
  minimize: <Svg sw={3}><path d="M6 12h12" /></Svg>,
  maximize: <Svg sw={3}><path d="M8 16 16 8M10 8h6v6" /></Svg>,
};
