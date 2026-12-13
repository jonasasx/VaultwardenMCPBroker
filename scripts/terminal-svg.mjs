#!/usr/bin/env node
// Draws a terminal window as SVG from the text a command printed, colours included (ANSI SGR codes).
//
//   node scripts/terminal-svg.mjs <transcript.txt> <out.svg> --title "vaultwarden-mcp-broker watch" --command "vaultwarden-mcp-broker watch"
//
// With no arguments it rebuilds the pictures of README.md from docs/images/terminal/*.txt (the transcripts of the real
// commands, written by `CAPTURE_DIR=docs/images/terminal cargo test -p cli --test capture -- --ignored`).
// The window is dark in both themes of GitHub, so there is one file per picture.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const MONO = "ui-monospace, SFMono-Regular, 'SF Mono', Menlo, Consolas, 'Liberation Mono', monospace";

const FG = '#E6EDF3';
const COLORS = { 30: '#6E7681', 31: '#FF7B72', 32: '#56D364', 33: '#E3B341', 34: '#79C0FF', 35: '#D2A8FF', 36: '#2BC6D1', 37: '#E6EDF3' };
const CHAR_W = 8.6;
const LINE_H = 21;
const FONT = 14.5;

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** Splits a line with ANSI codes into runs of text with a style. */
function runs(line) {
  const out = [];
  let st = { bold: false, dim: false, color: null };
  let last = 0;
  const re = /\x1b\[([0-9;]*)m/g;
  let m;
  const push = (text) => text && out.push({ text, ...st });
  while ((m = re.exec(line))) {
    push(line.slice(last, m.index));
    last = re.lastIndex;
    for (const code of (m[1] || '0').split(';').map(Number)) {
      if (code === 0) st = { bold: false, dim: false, color: null };
      else if (code === 1) st = { ...st, bold: true };
      else if (code === 2) st = { ...st, dim: true };
      else if (code === 22) st = { ...st, bold: false, dim: false };
      else if (COLORS[code]) st = { ...st, color: COLORS[code] };
      else if (code >= 90 && code <= 97 && COLORS[code - 60]) st = { ...st, color: COLORS[code - 60] };
      else if (code === 39) st = { ...st, color: null };
    }
  }
  push(line.slice(last));
  return out;
}

const visible = (line) => line.replace(/\x1b\[[0-9;]*m/g, '');

export function terminalSvg(text, { title, command }) {
  const lines = text.replace(/\r/g, '').replace(/\x07/g, '').split('\n');
  while (lines.length && !visible(lines[lines.length - 1]).trim()) lines.pop();
  const cols = Math.max(60, ...lines.map((l) => [...visible(l)].length), command ? command.length + 2 : 0);
  const padX = 26;
  const top = 46;
  const width = Math.round(cols * CHAR_W + padX * 2);
  const rows = lines.length + (command ? 1 : 0);
  const height = top + rows * LINE_H + 30;
  let y = top + 16;
  let body = '';
  if (command) {
    body += `<text x="${padX}" y="${y}" xml:space="preserve" font-family="${MONO}" font-size="${FONT}"><tspan fill="#56D364" font-weight="700">$ </tspan><tspan fill="${FG}">${esc(command)}</tspan></text>\n`;
    y += LINE_H;
  }
  for (const line of lines) {
    const parts = runs(line)
      .map((r) => {
        const fill = r.color ?? (r.dim ? '#8B949E' : FG);
        return `<tspan fill="${fill}"${r.bold ? ' font-weight="700"' : ''}>${esc(r.text)}</tspan>`;
      })
      .join('');
    body += `<text x="${padX}" y="${y}" xml:space="preserve" font-family="${MONO}" font-size="${FONT}">${parts}</text>\n`;
    y += LINE_H;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="${esc(title)}">
<title>${esc(title)}</title>
<rect x="0.5" y="0.5" width="${width - 1}" height="${height - 1}" rx="12" fill="#0D1117" stroke="#30363D"/>
<path d="M0.5 12.5a12 12 0 0 1 12-12h${width - 25}a12 12 0 0 1 12 12V38H0.5z" fill="#161B22"/>
<line x1="0.5" y1="38" x2="${width - 0.5}" y2="38" stroke="#30363D"/>
<circle cx="24" cy="20" r="6" fill="#FF5F57"/><circle cx="46" cy="20" r="6" fill="#FEBC2E"/><circle cx="68" cy="20" r="6" fill="#28C840"/>
<text x="${width / 2}" y="25" text-anchor="middle" font-family="${MONO}" font-size="13" fill="#8B949E">${esc(title)}</text>
${body}</svg>
`;
}

function main() {
  const argv = process.argv.slice(2);
  const opt = (name) => {
    const i = argv.indexOf(`--${name}`);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  if (argv.length >= 2 && !argv[0].startsWith('--')) {
    const svg = terminalSvg(fs.readFileSync(argv[0], 'utf8'), { title: opt('title') ?? 'terminal', command: opt('command') });
    fs.writeFileSync(argv[1], svg);
    return;
  }
  const dir = path.join(ROOT, 'docs', 'images', 'terminal');
  const pictures = [
    { name: 'unlock', title: 'terminal: vaultwarden-mcp-broker unlock', command: 'vaultwarden-mcp-broker unlock' },
    { name: 'watch', title: 'terminal: vaultwarden-mcp-broker watch', command: 'vaultwarden-mcp-broker watch' },
  ];
  for (const p of pictures) {
    const src = path.join(dir, `${p.name}.txt`);
    if (!fs.existsSync(src)) continue;
    const out = path.join(ROOT, 'docs', 'images', `terminal-${p.name}.svg`);
    // the message printed when the scripted terminal is closed is not part of a normal session: cut it
    const text = fs.readFileSync(src, 'utf8').split(/\nТерминал закрыт/)[0];
    fs.writeFileSync(out, terminalSvg(text, p));
    console.log(path.relative(ROOT, out));
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
