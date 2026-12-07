// Keby mascot generator. viewBox 0 0 32 28 (drop-in for the existing KebyFace).
export const C = {
  body: "#34d399",
  shade: "#1f9e72",   // feet, inner ear (body darkened)
  leaf: "#a7f3d0",    // sprout (body lightened)
  leafDark: "#10b981",
  ink: "#0b0b0c",
  cheek: "#ffa3bd",
  tongue: "#ff6f96",
  drop: "#7dd3fc",
  spark: "#fde68a",
};

const sprout = {
  up: `<path d="M16 7.6V4.4" stroke="${C.leafDark}" stroke-width="1.1" stroke-linecap="round"/>
  <path d="M16 4.9C14.9 3 13.1 2.4 11.6 2.9C12.4 4.6 14.2 5.4 16 4.9Z" fill="${C.leaf}"/>
  <path d="M16 4.5C16.6 2.3 18.5 1.1 20.6 1.3C20.1 3.4 18.2 4.7 16 4.5Z" fill="${C.leaf}"/>`,
  droop: `<path d="M16 7.6V3.4" stroke="${C.leafDark}" stroke-width="1.1" stroke-linecap="round"/>
  <path d="M16 3.6C14.4 3.2 12.8 4.2 12.4 6.2C14.4 6.2 15.6 5.2 16 3.6Z" fill="${C.leaf}"/>
  <path d="M16 3.4C17.8 2.8 19.4 3.9 19.8 5.9C17.8 6.1 16.4 5.1 16 3.4Z" fill="${C.leaf}"/>`,
};

function base({ ears = 0, sproutKind = "up", cheeks = 0.85 } = {}) {
  const ey = 8.8 + ears;
  return `
  <g class="keby-feet" fill="${C.shade}">
    <ellipse class="keby-foot-l" cx="10.6" cy="25.7" rx="2.7" ry="1.7"/>
    <ellipse class="keby-foot-r" cx="21.4" cy="25.7" rx="2.7" ry="1.7"/>
  </g>
  <g class="keby-sprout">${sprout[sproutKind]}</g>
  <g class="keby-body">
    <circle cx="8.6" cy="${ey}" r="4" fill="${C.body}"/>
    <circle cx="23.4" cy="${ey}" r="4" fill="${C.body}"/>
    <circle cx="8.6" cy="${ey}" r="1.9" fill="${C.shade}"/>
    <circle cx="23.4" cy="${ey}" r="1.9" fill="${C.shade}"/>
    <rect x="3" y="7" width="26" height="18.6" rx="9.3" fill="${C.body}"/>
    <path d="M5.6 14.2C5.9 11.4 7.6 9.4 10 8.8" stroke="#fff" stroke-opacity=".45" stroke-width="1.2" stroke-linecap="round" fill="none"/>
  </g>
  <ellipse cx="7.6" cy="20.2" rx="2.3" ry="1.4" fill="${C.cheek}" opacity="${cheeks}"/>
  <ellipse cx="24.4" cy="20.2" rx="2.3" ry="1.4" fill="${C.cheek}" opacity="${cheeks}"/>`;
}

const ink = (d, w = 1.5) => `<path d="${d}" stroke="${C.ink}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" fill="none"/>`;
const capsuleEyes = (dy = 0, dx = 0) => `<g class="keby-eyes">
    <rect x="${10 + dx}" y="${12.4 + dy}" width="3.3" height="5.6" rx="1.65" fill="${C.ink}"/>
    <rect x="${18.7 + dx}" y="${12.4 + dy}" width="3.3" height="5.6" rx="1.65" fill="${C.ink}"/>
    <circle cx="${12.3 + dx}" cy="${13.9 + dy}" r=".75" fill="#fff"/>
    <circle cx="${21 + dx}" cy="${13.9 + dy}" r=".75" fill="#fff"/>
  </g>`;
const happyEyes = ink("M9.9 16.6L11.65 14.6L13.4 16.6M18.6 16.6L20.35 14.6L22.1 16.6", 1.6);
const openSmile = `<path d="M13.6 19.6H18.4C18.4 21.6 17.3 22.8 16 22.8C14.7 22.8 13.6 21.6 13.6 19.6Z" fill="${C.ink}"/>
  <path d="M14.6 22.2C15.2 21.4 16.8 21.4 17.4 22.2C16.9 22.6 15.1 22.6 14.6 22.2Z" fill="${C.tongue}"/>`;
const smile = ink("M14.4 20.4Q16 21.8 17.6 20.4", 1.4);

const star = (x, y, s = 1, fill = C.spark) =>
  `<path transform="translate(${x} ${y}) scale(${s})" d="M0 -2.4C.3 -.6 .6 -.3 2.4 0C.6 .3 .3 .6 0 2.4C-.3 .6 -.6 .3 -2.4 0C-.6 -.3 -.3 -.6 0 -2.4Z" fill="${fill}"/>`;

export const MOODS = {
  idle: {
    label: "Idle", id: "Santai", when: "Notch diam: cuaca + jam. Jalan-jalan, kedip, lirik kiri-kanan.",
    svg: () => base() + capsuleEyes() + smile,
  },
  vibe: {
    label: "Vibe", id: "Asyik", when: "Lagu sedang diputar. Pakai headphone, goyang ikut irama.",
    svg: () => base({ cheeks: 0.95 }) +
      `<path d="M6.2 10.4C6.2 3.2 25.8 3.2 25.8 10.4" stroke="${C.ink}" stroke-width="1.5" fill="none" stroke-linecap="round"/>
      <rect x="3.9" y="8.2" width="4" height="6.4" rx="2" fill="${C.ink}"/>
      <rect x="24.1" y="8.2" width="4" height="6.4" rx="2" fill="${C.ink}"/>
      <rect x="4.9" y="9.4" width="1.2" height="3.6" rx=".6" fill="${C.body}" opacity=".7"/>` +
      happyEyes + openSmile,
    props: `<g class="keby-note" fill="${C.leaf}"><ellipse cx="27.3" cy="5.6" rx="1.35" ry="1.05" transform="rotate(-20 27.3 5.6)"/><rect x="28.1" y="0.4" width=".75" height="5.3"/><path d="M28.85 .4C29.4 1.6 31 1.9 30.6 3.6C30.4 2.6 29.6 2.3 28.85 2.2Z"/></g>`,
  },
  nom: {
    label: "Nom", id: "Lapar", when: "File diseret ke notch. Mulut terbuka, siap 'makan' file ke shelf.",
    svg: () => base({ ears: -0.6 }) +
      `<circle cx="11.6" cy="14.6" r="2.2" fill="${C.ink}"/><circle cx="20.4" cy="14.6" r="2.2" fill="${C.ink}"/>
      <circle cx="12.4" cy="13.8" r=".8" fill="#fff"/><circle cx="21.2" cy="13.8" r=".8" fill="#fff"/>
      <ellipse cx="16" cy="20.9" rx="2.6" ry="2.4" fill="${C.ink}"/>
      <ellipse cx="16" cy="22.3" rx="1.6" ry=".9" fill="${C.tongue}"/>`,
    props: `<g transform="translate(25.2 0.4) rotate(14)"><path d="M0 0h3.4l1.6 1.6v4.4H0z" fill="#f4f4f5"/><path d="M3.4 0v1.6H5" fill="#d4d4d8"/><path d="M1 2.6h2.6M1 3.8h3" stroke="#a1a1aa" stroke-width=".5"/></g>`,
  },
  yay: {
    label: "Yay", id: "Hore", when: "Teks ke-copy / file masuk shelf. Muncul bareng toast 2,4 detik.",
    svg: () => base({ cheeks: 1, ears: -0.4 }) + happyEyes + openSmile,
    props: star(4, 3, 0.9) + star(28.4, 4.6, 0.7) + star(26.6, 0.9, 0.45),
  },
  whoa: {
    label: "Whoa", id: "Kaget", when: "Caps Lock, volume, kecerahan, Bluetooth atau Wi-Fi berubah.",
    svg: () => base({ ears: -1 }) +
      `<circle cx="11.6" cy="15" r="1.9" fill="${C.ink}"/><circle cx="20.4" cy="15" r="1.9" fill="${C.ink}"/>
      <circle cx="12.3" cy="14.3" r=".7" fill="#fff"/><circle cx="21.1" cy="14.3" r=".7" fill="#fff"/>
      <ellipse cx="16" cy="21" rx="1.2" ry="1.5" fill="${C.ink}"/>` +
      ink("M9.8 11.4Q11.6 9.8 13.4 11M22.2 11.4Q20.4 9.8 18.6 11", 1.2),
    props: `<g fill="${C.spark}"><rect x="27.6" y="0.6" width="1.8" height="5" rx=".9"/><circle cx="28.5" cy="7.4" r="1"/></g>`,
  },
  hmm: {
    label: "Hmm", id: "Mikir", when: "Loading: cuaca diambil, lirik dicari, thumbnail dibuat.",
    svg: () => base() + capsuleEyes(-1.2, 0.9) + ink("M14.6 20.8H17.4", 1.4),
    props: `<g fill="${C.leaf}"><circle cx="25" cy="3" r=".9" opacity=".5"/><circle cx="27.6" cy="3" r=".9" opacity=".75"/><circle cx="30.2" cy="3" r=".9"/></g>`,
  },
  oops: {
    label: "Oops", id: "Waduh", when: "Error / offline / butuh setup. Jujur bilang ada yang salah.",
    svg: () => base({ sproutKind: "droop", cheeks: 0.6, ears: 0.8 }) +
      `<rect x="10" y="14.2" width="3.3" height="4" rx="1.65" fill="${C.ink}"/>
      <rect x="18.7" y="14.2" width="3.3" height="4" rx="1.65" fill="${C.ink}"/>` +
      ink("M9.8 13.2L13.2 11.9M22.2 13.2L18.8 11.9", 1.2) +
      ink("M14.4 21.6Q16 20.3 17.6 21.6", 1.4),
    props: `<path d="M27.4 9.4C27.4 9.4 25.8 11.4 25.8 12.4A1.6 1.6 0 0 0 29 12.4C29 11.4 27.4 9.4 27.4 9.4Z" fill="${C.drop}"/>`,
  },
  sleep: {
    label: "Sleep", id: "Tidur", when: "Lama tidak ada aktivitas. Diam di pojok, mengeluarkan z.",
    svg: () => base({ sproutKind: "droop", ears: 0.6 }) +
      ink("M9.6 16.2Q11.65 17.8 13.7 16.2M18.3 16.2Q20.35 17.8 22.4 16.2", 1.5) +
      `<ellipse cx="16" cy="21" rx=".9" ry=".7" fill="${C.ink}"/>`,
    props: `<g fill="${C.leaf}" font-family="system-ui,sans-serif" font-weight="700"><text x="25" y="6" font-size="5">z</text><text x="28.4" y="2.8" font-size="3.4">z</text></g>`,
  },
};

export function kebySVG(mood = "idle", { props = true, size, pad = 0 } = {}) {
  const m = MOODS[mood];
  const vb = pad ? `${-pad} ${-pad} ${32 + 2 * pad} ${28 + 2 * pad}` : "0 0 32 28";
  const sz = size ? ` width="${size}" height="${Math.round((size * 28) / 32)}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}"${sz} overflow="visible">${m.svg()}${props && m.props ? m.props : ""}</svg>`;
}

export function inner(mood, props = true) {
  const m = MOODS[mood];
  return m.svg() + (props && m.props ? m.props : "");
}

// App icon: aurora squircle, the island pill at the top, Keby peeking up under it.
export function iconSVG({ bg = "aurora" } = {}) {
  const fill = bg === "black" ? `#000` : `url(#bg)`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0f4a48"/><stop offset="1" stop-color="#1b1f4a"/></linearGradient>
    <radialGradient id="glow" cx=".5" cy=".62" r=".5"><stop offset="0" stop-color="#34d399" stop-opacity=".28"/><stop offset="1" stop-color="#34d399" stop-opacity="0"/></radialGradient>
  </defs>
  <rect width="1024" height="1024" rx="230" fill="${fill}"/>
  ${bg === "black" ? "" : `<rect width="1024" height="1024" rx="230" fill="url(#glow)"/>`}
  <rect x="312" y="96" width="400" height="92" rx="46" fill="${bg === "black" ? "#1f1f22" : "#000"}" opacity=".9"/>
  <g transform="translate(144 236) scale(23)">${inner("idle", false)}</g>
</svg>`;
}
