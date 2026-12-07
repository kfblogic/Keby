import type { Sky } from "../lib/weather";

// Authored line icons, one stroke weight, matching the island's glyphs.
const sun = (
  <>
    <circle cx="12" cy="12" r="4" />
    <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
  </>
);
const moon = <path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" />;
const cloud = <path d="M17.5 19a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.3 2A3.5 3.5 0 0 0 6.5 19z" />;

export function WeatherIcon({ sky, isDay = true, className = "size-5" }: { sky: Sky; isDay?: boolean; className?: string }) {
  let body;
  switch (sky) {
    case "clear":
      body = isDay ? sun : moon;
      break;
    case "partly":
      body = (
        <>
          <path d="M8 3.5v1M3.5 8h1M4.8 4.8l.7.7M11.2 4.8l-.7.7" />
          <path d="M5.6 10.2A3 3 0 1 1 10.8 7" />
          <path d="M17 20a4 4 0 0 0 0-8 5.3 5.3 0 0 0-10 1.8A3.1 3.1 0 0 0 7.2 20z" />
        </>
      );
      break;
    case "cloudy":
      body = cloud;
      break;
    case "fog":
      body = <path d="M4 9h16M4 13h16M7 17h10M9 5h6" />;
      break;
    case "drizzle":
      body = (
        <>
          <path d="M17.5 15a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.3 2A3.5 3.5 0 0 0 6.5 15z" />
          <path d="M8 19v.01M12 18v.01M16 19v.01" />
        </>
      );
      break;
    case "rain":
      body = (
        <>
          <path d="M17.5 14a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.3 2A3.5 3.5 0 0 0 6.5 14z" />
          <path d="M8 17l-1 3M12 17l-1 3M16 17l-1 3" />
        </>
      );
      break;
    case "snow":
      body = (
        <>
          <path d="M17.5 14a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.3 2A3.5 3.5 0 0 0 6.5 14z" />
          <path d="M8 18h.01M12 20h.01M16 18h.01M10 22h.01M14 22h.01" />
        </>
      );
      break;
    case "storm":
      body = (
        <>
          <path d="M17.5 14a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.3 2A3.5 3.5 0 0 0 6.5 14z" />
          <path d="M13 14l-2.5 4h3L11 22" />
        </>
      );
      break;
  }
  return (
    <svg viewBox="0 0 24 24" className={className} fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      {body}
    </svg>
  );
}
