// Installer artwork for the Tauri NSIS bundle: installer icon, sidebar (164x314), header (150x57).
import { createRequire } from "module"; const require = createRequire(import.meta.url); const { chromium } = require("playwright");
import fs from "fs";
import { inner } from "../keby.mjs";
const out = new URL("./out/installer/", import.meta.url).pathname;
fs.mkdirSync(out, { recursive: true });

const defs = `<defs>
  <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0f4a48"/><stop offset="1" stop-color="#1b1f4a"/></linearGradient>
  <linearGradient id="bgv" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0f4a48"/><stop offset="1" stop-color="#1b1f4a"/></linearGradient>
  <radialGradient id="glow" cx=".5" cy=".55" r=".5"><stop offset="0" stop-color="#34d399" stop-opacity=".28"/><stop offset="1" stop-color="#34d399" stop-opacity="0"/></radialGradient>
</defs>`;

// Installer icon: the app icon (squircle, notch, Keby) + an emerald "install" badge with a down arrow.
export function installerIconSVG({ badge = true } = {}) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">${defs}
  <rect width="1024" height="1024" rx="230" fill="url(#bg)"/>
  <rect width="1024" height="1024" rx="230" fill="url(#glow)"/>
  <rect x="312" y="96" width="400" height="92" rx="46" fill="#000" opacity=".9"/>
  <g transform="translate(${badge ? 104 : 144} ${badge ? 214 : 236}) scale(${badge ? 21.5 : 23})">${inner("yay", false)}</g>
  ${badge ? `<circle cx="790" cy="790" r="214" fill="#0b0b0c"/>
  <circle cx="790" cy="790" r="178" fill="#34d399"/>
  <path d="M790 676V884M706 808L790 892L874 808" stroke="#0b0b0c" stroke-width="58" stroke-linecap="round" stroke-linejoin="round" fill="none"/>` : ""}
</svg>`;
}

// NSIS welcome/finish sidebar, 164x314.
function sidebarSVG() {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 164 314" width="164" height="314">${defs}
  <rect width="164" height="314" fill="url(#bgv)"/>
  <ellipse cx="82" cy="140" rx="96" ry="96" fill="url(#glow)"/>
  <rect x="42" y="-14" width="80" height="34" rx="17" fill="#000"/>
  <g transform="translate(18 84) scale(4)">${inner("yay", true)}</g>
  <text x="82" y="238" text-anchor="middle" font-family="Inter Display" font-weight="900" font-size="21" fill="#fff" letter-spacing="-.4">Keby Island</text>
  <text x="82" y="257" text-anchor="middle" font-family="Inter" font-weight="500" font-size="9.5" fill="#a7f3d0">Dynamic Island untuk Windows</text>
</svg>`;
}

// NSIS inner-page header, 150x57, sits on the white header strip (right side).
function headerSVG() {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 150 57" width="150" height="57">
  <rect width="150" height="57" fill="#fff"/>
  <rect x="78" y="-10" width="60" height="18" rx="9" fill="#0b0b0c"/>
  <g transform="translate(88 14) scale(1.25)">${inner("idle", false)}</g>
</svg>`;
}

const b = await chromium.launch(); const p = await b.newPage();
async function shot(svg, w, h, file, scale = 1, transparent = false) {
  await p.setViewportSize({ width: w * scale, height: h * scale });
  const s = svg.replace(/<svg ([^>]*?)(width="\d+" height="\d+")?>/, (m, a) => `<svg ${a.replace(/ ?width="\d+" height="\d+"/, "")} width="${w * scale}" height="${h * scale}">`);
  await p.setContent(`<html><body style="margin:0;background:transparent">${s}</body></html>`);
  await p.waitForTimeout(50);
  await p.screenshot({ path: out + file, omitBackground: transparent });
}
fs.writeFileSync(out + "installer-icon.svg", installerIconSVG());
fs.writeFileSync(out + "sidebar.svg", sidebarSVG());
fs.writeFileSync(out + "header.svg", headerSVG());
await shot(installerIconSVG(), 1024, 1024, "installer-icon-1024.png", 1, true);
await shot(installerIconSVG({ badge: false }), 1024, 1024, "installer-icon-small-1024.png", 1, true);
await shot(sidebarSVG(), 164, 314, "sidebar@4x.png", 4);
await shot(headerSVG(), 150, 57, "header@4x.png", 4);
await b.close();
console.log("done");
