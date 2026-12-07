// Installer artwork for V2 (Keby the night-light): writes src-tauri/icons/installer/{installer.ico,sidebar.bmp,header.bmp}
// and SVG sources next to this file. Run: node assets/mascot/v2/installer.mjs
// Needs Playwright: PLAYWRIGHT_CORE = path to playwright-core (else "playwright"), CHROME_EXE = optional browser path.
import { createRequire } from "node:module";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE || "playwright");
const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const OUT = here("../../../src-tauri/icons/installer/");

const LAMP = "#717df4"; // the default preset's light (Aurora), see src/v2/lamp.ts
const ROOM = "#16111d";
const INK = "#2a1830";
const font = (w) => fs.readFileSync(here(`../../../src/v2/fonts/rounded-${w}.woff2`)).toString("base64");
const fonts = `<style>@font-face{font-family:KR;font-weight:800;src:url(data:font/woff2;base64,${font(800)})}@font-face{font-family:KR;font-weight:500;src:url(data:font/woff2;base64,${font(500)})}</style>`;
const BODY = "M12 34C12 26 14 21 17 18C14 13 16 7 21 7C25 7 27 10 28 13C30.5 12.4 33.5 12.4 36 13C37 10 39 7 43 7C48 7 50 13 47 18C50 21 52 26 52 34C52 47 44 56 32 56C20 56 12 47 12 34Z";
const eye = (x) => `<rect x="${x - 3.5}" y="26" width="7" height="12" rx="3.5" fill="${INK}"/><circle cx="${x + 1.4}" cy="29" r="1.2" fill="#fff"/>`;
const defs = `<defs>
  <radialGradient id="body" cx="50%" cy="60%" r="62%"><stop offset="0" stop-color="#fff"/><stop offset=".38" stop-color="#b8bef9"/><stop offset="1" stop-color="${LAMP}"/></radialGradient>
  <radialGradient id="pool" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="${LAMP}" stop-opacity=".55"/><stop offset=".72" stop-color="${LAMP}" stop-opacity=".1"/><stop offset="1" stop-color="${LAMP}" stop-opacity="0"/></radialGradient>
</defs>`;
/** Same geometry as src/v2/KebyLamp.tsx (idle). (x, y) = top-left of the 48x56 body box, h = its height. */
const lamp = (x, y, h, { detail = true } = {}) => {
  const s = h / 56;
  return `<g transform="translate(${x - 8 * s} ${y - 3 * s}) scale(${s})">
    <path d="${BODY}" fill="url(#body)"/>
    ${detail ? `<path d="M19 15c1-3 4-4 6-3M41 13c2 0 4 1 5 3" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" opacity=".7"/>
    <g fill="#ff8fb1" opacity=".75"><ellipse cx="19.5" cy="40" rx="3.6" ry="2.3"/><ellipse cx="44.5" cy="40" rx="3.6" ry="2.3"/></g>` : ""}
    ${eye(25)}${eye(39)}
    <path d="M29 42q3 2.4 6 0" fill="none" stroke="${INK}" stroke-width="2.2" stroke-linecap="round"/>
  </g>`;
};

function iconSVG({ badge }) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">${defs}
  <rect width="1024" height="1024" rx="230" fill="${ROOM}"/>
  <circle cx="${badge ? 440 : 512}" cy="${badge ? 470 : 530}" r="${badge ? 470 : 520}" fill="url(#pool)"/>
  ${badge ? lamp(136, 130, 700) : lamp(120, 72, 880)}
  ${badge ? `<circle cx="790" cy="790" r="214" fill="#0b0a0d"/><circle cx="790" cy="790" r="178" fill="${LAMP}"/>
  <path d="M790 676V884M706 808L790 892L874 808" stroke="#1d1020" stroke-width="58" stroke-linecap="round" stroke-linejoin="round" fill="none"/>` : ""}
</svg>`;
}
const sidebarSVG = () => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 164 314" width="164" height="314">${fonts}${defs}
  <rect width="164" height="314" fill="${ROOM}"/>
  <circle cx="82" cy="136" r="118" fill="url(#pool)"/>
  <rect x="42" y="-14" width="80" height="30" rx="15" fill="#0b0a0d"/>
  ${lamp(36, 84, 108)}
  <text x="82" y="232" text-anchor="middle" font-family="KR" font-weight="800" font-size="20" fill="#f7eef6">Keby Island</text>
  <text x="82" y="251" text-anchor="middle" font-family="KR" font-weight="500" font-size="9.5" fill="#cfc4d4">Dynamic Island untuk Windows</text>
</svg>`;
const headerSVG = () => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 150 57" width="150" height="57">${defs}
  <rect width="150" height="57" fill="#fff"/>
  <rect x="100" y="0" width="50" height="57" fill="#fff"/>
  <path d="M84 0h66v57H84a28 28 0 0 1-28-28.500A28 28 0 0 1 84 0z" fill="${ROOM}"/>
  <circle cx="108" cy="28.5" r="38" fill="url(#pool)"/>
  ${lamp(89, 7, 43)}
</svg>`;

const browser = await chromium.launch({ executablePath: process.env.CHROME_EXE, args: ["--no-sandbox"] });
const page = await browser.newPage();
/** Renders an SVG at w x h and returns { png, rgba }. */
async function render(svg, w, h, transparent) {
  await page.setViewportSize({ width: w, height: h });
  const sized = svg.replace(/<svg ([^>]*?)>/, (m, a) => `<svg ${a.replace(/ ?width="\d+" height="\d+"/, "")} width="${w}" height="${h}" style="display:block">`);
  await page.setContent(`<!doctype html><html><body style="margin:0;background:transparent">${sized}</body></html>`);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(80);
  const png = await page.screenshot({ omitBackground: transparent });
  const rgba = await page.evaluate(async ([b64, w, h]) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = w; c.height = h;
    const x = c.getContext("2d", { willReadFrequently: true });
    x.drawImage(img, 0, 0);
    return Array.from(x.getImageData(0, 0, w, h).data);
  }, [png.toString("base64"), w, h]);
  return { png, rgba: Buffer.from(rgba) };
}
/** 24-bit bottom-up BMP, the format makensis requires. */
function bmp(rgba, w, h) {
  const stride = (w * 3 + 3) & ~3, size = 54 + stride * h, b = Buffer.alloc(size);
  b.write("BM"); b.writeUInt32LE(size, 2); b.writeUInt32LE(54, 10); b.writeUInt32LE(40, 14);
  b.writeInt32LE(w, 18); b.writeInt32LE(h, 22); b.writeUInt16LE(1, 26); b.writeUInt16LE(24, 28); b.writeUInt32LE(stride * h, 34);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const s = (y * w + x) * 4, d = 54 + (h - 1 - y) * stride + x * 3;
    b[d] = rgba[s + 2]; b[d + 1] = rgba[s + 1]; b[d + 2] = rgba[s];
  }
  return b;
}
/** Classic 32-bit DIB icon entry (NSIS handles these at every size; 256 is stored as PNG, like Windows does). */
function dibEntry(rgba, n) {
  const mask = ((n + 31) >> 5) * 4 * n, b = Buffer.alloc(40 + n * n * 4 + mask);
  b.writeUInt32LE(40, 0); b.writeInt32LE(n, 4); b.writeInt32LE(n * 2, 8); b.writeUInt16LE(1, 12); b.writeUInt16LE(32, 14); b.writeUInt32LE(n * n * 4 + mask, 20);
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const s = (y * n + x) * 4, d = 40 + (n - 1 - y) * n * 4 + x * 4;
    b[d] = rgba[s + 2]; b[d + 1] = rgba[s + 1]; b[d + 2] = rgba[s]; b[d + 3] = rgba[s + 3];
  }
  return b;
}
const SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const entries = [];
for (const n of SIZES) {
  const { png, rgba } = await render(iconSVG({ badge: n > 20 }), n, n, true);
  entries.push({ n, data: n === 256 ? png : dibEntry(rgba, n) });
}
const dir = Buffer.alloc(6 + 16 * entries.length);
dir.writeUInt16LE(1, 2); dir.writeUInt16LE(entries.length, 4);
let off = dir.length;
entries.forEach(({ n, data }, i) => {
  const e = 6 + 16 * i;
  dir[e] = n === 256 ? 0 : n; dir[e + 1] = n === 256 ? 0 : n;
  dir.writeUInt16LE(1, e + 4); dir.writeUInt16LE(32, e + 6); dir.writeUInt32LE(data.length, e + 8); dir.writeUInt32LE(off, e + 12);
  off += data.length;
});
fs.writeFileSync(`${OUT}installer.ico`, Buffer.concat([dir, ...entries.map((e) => e.data)]));
const side = await render(sidebarSVG(), 164, 314, false);
fs.writeFileSync(`${OUT}sidebar.bmp`, bmp(side.rgba, 164, 314));
const head = await render(headerSVG(), 150, 57, false);
fs.writeFileSync(`${OUT}header.bmp`, bmp(head.rgba, 150, 57));

// Sources and a large preview, kept beside the generator.
fs.writeFileSync(here("./installer-icon.svg"), iconSVG({ badge: true }));
fs.writeFileSync(here("./installer-icon-small.svg"), iconSVG({ badge: false }));
fs.writeFileSync(here("./sidebar.svg"), sidebarSVG().replace(fonts, ""));
fs.writeFileSync(here("./header.svg"), headerSVG());
const prev = async (svg, w, h, name, t) => fs.writeFileSync(process.argv[2] ? `${process.argv[2]}/${name}.png` : here(`./${name}.png`), (await render(svg, w, h, t)).png);
// App icon source for `npx tauri icon assets/mascot/v2/keby-icon.png -o src-tauri/icons`.
const appIcon = iconSVG({ badge: false }).replace("{detail:false}", "");
fs.writeFileSync(here("./keby-icon.svg"), appIcon);
fs.writeFileSync(here("./keby-icon.png"), (await render(appIcon, 1024, 1024, true)).png);
await prev(iconSVG({ badge: true }), 512, 512, "installer-icon-512", true);
await prev(iconSVG({ badge: false }), 64, 64, "installer-icon-20-preview", true);
await prev(sidebarSVG(), 328, 628, "sidebar-2x", false);
await prev(headerSVG(), 300, 114, "header-2x", false);
await browser.close();
console.log("installer art written");
