#!/usr/bin/env node
// Draws the illustrations of README.md as SVG: banner, problem, idea (docs/images/*-light.svg and *-dark.svg) and
// the source of the social preview (docs/images/social-preview.svg; the PNG is made by scripts/make-social.mjs).
// The pictures are written by hand as geometry (no external tools): one drawing function per picture, one palette
// per theme. Run from the repository root: `node scripts/make-diagrams.mjs`.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT = path.join(ROOT, 'docs', 'images');

const SANS = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif";
const MONO = "ui-monospace, SFMono-Regular, 'SF Mono', Menlo, Consolas, 'Liberation Mono', monospace";

// the colours of the icon: teal #2BC6D1 -> #0F7F8C, white, dark grey
const THEMES = {
  light: {
    panel: '#F3FAFB', panelEdge: '#C9E6EA', ink: '#1F2933', muted: '#52606D', card: '#FFFFFF', cardEdge: '#C5D3D9',
    teal: '#0F7F8C', tealSoft: '#E0F4F6', tealLine: '#2BC6D1', leak: '#C62F3E', leakSoft: '#FDECEE', leakEdge: '#F1B5BC',
    code: '#EEF3F5', ok: '#1B7F4B',
  },
  dark: {
    panel: '#0B1D21', panelEdge: '#16424B', ink: '#E6EDF3', muted: '#9FB3BC', card: '#12262B', cardEdge: '#27505A',
    teal: '#2BC6D1', tealSoft: '#0F3A41', tealLine: '#2BC6D1', leak: '#FF7B86', leakSoft: '#3A1A1F', leakEdge: '#7A3640',
    code: '#0A171A', ok: '#56D364',
  },
};

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** The application icon (assets/icon/icon.svg) placed at x, y with the given side. */
function icon(x, y, size, id) {
  const k = size / 256;
  return `<g transform="translate(${x} ${y}) scale(${k})">
    <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2BC6D1"/><stop offset="1" stop-color="#0F7F8C"/></linearGradient></defs>
    <rect x="8" y="8" width="240" height="240" rx="56" fill="url(#${id})"/>
    <path d="M104 118V100a24 24 0 0 1 48 0v18" fill="none" stroke="#fff" stroke-width="20"/>
    <rect x="68" y="118" width="120" height="88" rx="18" fill="#fff"/>
    <circle cx="128" cy="152" r="12" fill="#0F7F8C"/>
    <rect x="122" y="156" width="12" height="28" rx="5" fill="#0F7F8C"/>
  </g>`;
}

const t = (x, y, s, o = {}) =>
  `<text x="${x}" y="${y}" font-family="${o.mono ? MONO : SANS}" font-size="${o.size ?? 16}" font-weight="${o.weight ?? 400}" fill="${o.fill}" text-anchor="${o.anchor ?? 'start'}"${o.ls ? ` letter-spacing="${o.ls}"` : ''}>${esc(s)}</text>`;

const box = (x, y, w, h, o = {}) =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${o.r ?? 14}" fill="${o.fill}" stroke="${o.stroke ?? 'none'}" stroke-width="${o.sw ?? 1.5}"${o.dash ? ` stroke-dasharray="${o.dash}"` : ''}/>`;

const svg = (w, h, title, body) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="${esc(title)}">\n<title>${esc(title)}</title>\n${body}\n</svg>\n`;

/** An arrow head at (x, y) pointing in the direction `dir` (right, left, down). */
function head(x, y, dir, fill) {
  const p = { right: `${x},${y} ${x - 12},${y - 7} ${x - 12},${y + 7}`, left: `${x},${y} ${x + 12},${y - 7} ${x + 12},${y + 7}`, down: `${x},${y} ${x - 7},${y - 12} ${x + 7},${y - 12}` }[dir];
  return `<polygon points="${p}" fill="${fill}"/>`;
}

// ---------------------------------------------------------------- banner

function banner(P, id) {
  const body = `
  <defs><linearGradient id="bn-${id}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${P.panel}"/><stop offset="1" stop-color="${P.tealSoft}"/></linearGradient></defs>
  ${box(1, 1, 1278, 318, { r: 28, fill: `url(#bn-${id})`, stroke: P.panelEdge, sw: 2 })}
  ${icon(56, 56, 208, `ic-${id}`)}
  ${t(300, 136, 'vaultwarden-mcp-broker', { size: 46, weight: 700, fill: P.ink })}
  ${t(300, 186, 'AI agents use the passwords and tokens', { size: 25, fill: P.muted })}
  ${t(300, 220, 'from your vault without ever seeing them.', { size: 25, fill: P.muted })}
  ${t(300, 266, 'Open source  ·  Rust  ·  MIT or Apache-2.0', { size: 17, fill: P.teal, weight: 600 })}
  ${box(880, 70, 340, 56, { fill: P.card, stroke: P.cardEdge })}
  ${t(1050, 105, '{{vw:GitHub token}}', { mono: true, size: 20, weight: 600, fill: P.teal, anchor: 'middle' })}
  <line x1="1050" y1="134" x2="1050" y2="176" stroke="${P.tealLine}" stroke-width="3" stroke-dasharray="2 7" stroke-linecap="round"/>
  ${head(1050, 186, 'down', P.tealLine)}
  ${box(880, 194, 340, 56, { fill: P.card, stroke: P.cardEdge })}
  ${t(1050, 229, 'Bearer ••••••••••••', { mono: true, size: 20, weight: 600, fill: P.ink, anchor: 'middle' })}
  ${t(1050, 280, 'substituted outside the model', { size: 15, fill: P.muted, anchor: 'middle' })}`;
  return svg(1280, 320, 'vaultwarden-mcp-broker: AI agents use the passwords and tokens from your vault without ever seeing them', body);
}

// ---------------------------------------------------------------- the problem

function problem(P) {
  const cards = [
    { y: 20, title: 'Chat transcript', line: 'use ghp_9xK2… for the API' },
    { y: 120, title: 'Session logs', line: 'Authorization: Bearer ghp_9xK2…' },
    { y: 220, title: 'Tool output', line: 'TOKEN=ghp_9xK2…' },
    { y: 320, title: 'Files and shell history', line: 'export GH_TOKEN=ghp_9xK2…' },
  ];
  const X = 700;
  const W = 480;
  const H = 80;
  let body = `
  ${box(20, 110, 340, 200, { fill: P.card, stroke: P.cardEdge, r: 18 })}
  ${t(44, 144, 'Model context', { size: 16, weight: 700, fill: P.muted, ls: 0.5 })}
  ${box(44, 162, 292, 128, { fill: P.code, r: 12 })}
  ${t(60, 192, 'You: call the GitHub API', { size: 16, fill: P.ink })}
  ${t(60, 216, 'with my token:', { size: 16, fill: P.ink })}
  ${box(58, 230, 264, 40, { fill: P.leakSoft, stroke: P.leakEdge, r: 8 })}
  ${t(190, 256, 'ghp_9xK2m4Qz7vB1…', { mono: true, size: 17, weight: 700, fill: P.leak, anchor: 'middle' })}`;
  for (const [i, c] of cards.entries()) {
    const cy = c.y + H / 2;
    const sx = 360;
    const sy = 172 + i * 25;
    const mx = 530;
    body += `
  <path d="M${sx} ${sy} C ${mx} ${sy}, ${mx} ${cy}, ${X - 14} ${cy}" fill="none" stroke="${P.leak}" stroke-width="3" stroke-dasharray="7 6" stroke-linecap="round"/>
  ${head(X - 2, cy, 'right', P.leak)}
  ${box(X, c.y, W, H, { fill: P.card, stroke: P.cardEdge, r: 14 })}
  ${t(X + 20, c.y + 30, c.title, { size: 17, weight: 700, fill: P.ink })}
  ${box(X + 16, c.y + 40, W - 32, 30, { fill: P.leakSoft, stroke: P.leakEdge, r: 7 })}
  ${t(X + 32, c.y + 61, c.line, { mono: true, size: 14, weight: 600, fill: P.leak })}`;
  }
  body += `
  ${t(600, 438, 'Once a value is in the context, it is copied wherever the session goes.', { size: 18, fill: P.muted, anchor: 'middle' })}`;
  return svg(1200, 460, 'A password pasted to an agent ends up in the transcript, the logs, tool output and files', body);
}

// ---------------------------------------------------------------- the idea

function idea(P) {
  const step = (y, n, a, b) => `
  <circle cx="470" cy="${y}" r="16" fill="${P.teal}"/>
  ${t(470, y + 6, String(n), { size: 17, weight: 700, fill: P === THEMES.dark ? '#06262B' : '#FFFFFF', anchor: 'middle' })}
  ${t(498, y - 2, a, { size: 17, weight: 700, fill: P.ink })}
  ${t(498, y + 20, b, { size: 14.5, fill: P.muted })}`;
  const arrow = (x1, x2, y, color) => {
    const dir = x2 > x1 ? 'right' : 'left';
    const tip = dir === 'right' ? x2 : x2;
    const end = dir === 'right' ? x2 - 12 : x2 + 12;
    return `<path d="M${x1} ${y} H${end}" stroke="${color}" stroke-width="3.5" fill="none" stroke-linecap="round"/>${head(tip, y, dir, color)}`;
  };
  const body = `
  ${t(175, 40, 'THE MODEL’S SIDE', { size: 14, weight: 700, fill: P.muted, anchor: 'middle', ls: 1.5 })}
  ${t(605, 40, 'THE BROKER, OUTSIDE THE MODEL', { size: 14, weight: 700, fill: P.teal, anchor: 'middle', ls: 1.5 })}
  ${t(1040, 40, 'THE SERVICE', { size: 14, weight: 700, fill: P.muted, anchor: 'middle', ls: 1.5 })}
  ${box(20, 60, 310, 330, { fill: P.card, stroke: P.cardEdge, r: 18 })}
  ${t(44, 98, 'Agent', { size: 19, weight: 700, fill: P.ink })}
  ${t(44, 122, 'writes a placeholder, not a password', { size: 14, fill: P.muted })}
  ${box(44, 140, 262, 112, { fill: P.code, r: 12 })}
  ${t(60, 168, 'http_request', { mono: true, size: 14, weight: 700, fill: P.teal })}
  ${t(60, 192, 'GET api.github.com/user', { mono: true, size: 13, fill: P.ink })}
  ${t(60, 214, 'Authorization: Bearer', { mono: true, size: 13, fill: P.ink })}
  ${t(60, 236, '{{vw:GitHub token}}', { mono: true, size: 14, weight: 700, fill: P.teal })}
  ${t(44, 288, 'Sees back:', { size: 14.5, fill: P.muted })}
  ${box(44, 298, 262, 62, { fill: P.code, r: 12 })}
  ${t(58, 324, '200 OK {"token": "[REDACTED:', { mono: true, size: 12, fill: P.ink })}
  ${t(58, 345, 'GitHub token:password]"}', { mono: true, size: 12, fill: P.ink })}

  ${box(420, 60, 370, 330, { fill: P.tealSoft, stroke: P.tealLine, r: 18, sw: 2 })}
  ${t(470, 98, 'Broker', { size: 19, weight: 700, fill: P.ink })}
  ${step(146, 1, 'Look up the item', 'exact name, in the unlocked vault')}
  ${step(206, 2, 'Check or ask you', 'item’s address, or a click in the window')}
  ${step(266, 3, 'Substitute at the last step', 'into the request, env or file')}
  ${step(326, 4, 'Scrub the answer', '~40 encodings of the value removed')}

  ${box(880, 60, 320, 330, { fill: P.card, stroke: P.cardEdge, r: 18 })}
  ${t(904, 98, 'api.github.com', { size: 19, weight: 700, fill: P.ink })}
  ${t(904, 122, 'receives the real value', { size: 14, fill: P.muted })}
  ${box(904, 140, 272, 112, { fill: P.code, r: 12 })}
  ${t(920, 168, 'GET /user', { mono: true, size: 14, weight: 700, fill: P.teal })}
  ${t(920, 192, 'Authorization: Bearer', { mono: true, size: 13, fill: P.ink })}
  ${box(916, 204, 248, 34, { fill: P.leakSoft, stroke: P.leakEdge, r: 8 })}
  ${t(1040, 227, 'ghp_9xK2m4Qz7vB1…', { mono: true, size: 14, weight: 700, fill: P.leak, anchor: 'middle' })}
  ${t(904, 288, 'The value exists only here', { size: 14.5, weight: 700, fill: P.leak })}
  ${t(904, 310, 'and inside the broker.', { size: 14.5, fill: P.muted })}

  <line x1="375" y1="52" x2="375" y2="400" stroke="${P.muted}" stroke-width="1.5" stroke-dasharray="3 6" opacity="0.7"/>
  ${arrow(330, 420, 190, P.teal)}
  ${arrow(790, 880, 190, P.leak)}
  ${arrow(880, 790, 340, P.leak)}
  ${arrow(420, 330, 340, P.teal)}
  ${t(375, 176, 'placeholder', { size: 12.5, fill: P.teal, anchor: 'middle', weight: 600 })}
  ${t(835, 176, 'value', { size: 12.5, fill: P.leak, anchor: 'middle', weight: 600 })}
  ${t(835, 366, 'answer', { size: 12.5, fill: P.leak, anchor: 'middle', weight: 600 })}
  ${t(375, 366, 'scrubbed', { size: 12.5, fill: P.teal, anchor: 'middle', weight: 600 })}
  ${t(610, 432, 'The value never enters the model’s context, the transcript, the logs or the audit trail.', { size: 17, fill: P.muted, anchor: 'middle' })}`;
  return svg(1220, 460, 'The agent writes a placeholder; the broker substitutes the value outside the model and scrubs the answer', body);
}

// ---------------------------------------------------------------- social preview (1280x640, dark)

function social() {
  const P = THEMES.dark;
  const body = `
  <defs>
    <linearGradient id="sp-bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0B1D21"/><stop offset="1" stop-color="#071012"/></linearGradient>
    <radialGradient id="sp-glow" cx="0.82" cy="0.2" r="0.6"><stop offset="0" stop-color="#2BC6D1" stop-opacity="0.28"/><stop offset="1" stop-color="#2BC6D1" stop-opacity="0"/></radialGradient>
  </defs>
  <rect width="1280" height="640" fill="url(#sp-bg)"/>
  <rect width="1280" height="640" fill="url(#sp-glow)"/>
  ${icon(96, 110, 220, 'ic-social')}
  ${t(364, 192, 'vaultwarden-', { size: 64, weight: 800, fill: '#FFFFFF' })}
  ${t(364, 262, 'mcp-broker', { size: 64, weight: 800, fill: '#FFFFFF' })}
  ${t(364, 328, 'AI agents use your passwords and tokens', { size: 30, fill: '#B5C7CE' })}
  ${t(364, 370, 'without ever seeing them.', { size: 30, fill: '#B5C7CE' })}
  ${box(96, 470, 1088, 96, { fill: '#0A171A', stroke: '#27505A', r: 18, sw: 2 })}
  ${t(136, 530, 'Authorization: Bearer', { mono: true, size: 28, fill: '#E6EDF3' })}
  ${t(476, 530, '{{vw:GitHub token}}', { mono: true, size: 28, weight: 700, fill: P.teal })}
  ${t(796, 530, '→', { size: 32, fill: '#B5C7CE' })}
  ${t(850, 530, '••••••••••••', { mono: true, size: 28, weight: 700, fill: '#E6EDF3' })}`;
  return svg(1280, 640, 'vaultwarden-mcp-broker', body);
}

fs.mkdirSync(OUT, { recursive: true });
for (const [name, P] of Object.entries(THEMES)) {
  fs.writeFileSync(path.join(OUT, `banner-${name}.svg`), banner(P, name));
  fs.writeFileSync(path.join(OUT, `problem-${name}.svg`), problem(P));
  fs.writeFileSync(path.join(OUT, `idea-${name}.svg`), idea(P));
}
fs.writeFileSync(path.join(OUT, 'social-preview.svg'), social());
console.log('written to docs/images');
