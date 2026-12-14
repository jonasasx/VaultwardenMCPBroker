#!/usr/bin/env node
// Retakes the screenshots of the management window used by README.md: docs/images/ui/<scene>-<theme>-<size>.png.
//
// What it does: builds and starts the demo stand (`cargo run -p daemon --example dev_stack --features testkit -- --demo`:
// the real daemon and the real window on a temporary directory, a fake Vaultwarden with made-up items), drives the
// window with Playwright through the first-run wizard, a few agent requests and the pages, takes the pictures and
// shrinks the PNG files. Nothing real is involved: the account, the items and their values exist only in the stand.
//
// One command, from the repository root (after `cd ui && npm ci` and `cd scripts && npm ci`):
//
//   node scripts/screenshots.mjs                      # English (locale en-US), the language of the README
//   node scripts/screenshots.mjs --locale de-DE       # another language, to try it
//   node scripts/screenshots.mjs --only desktop --themes light
//
// Options: --locale <tag>, --themes light,dark, --only desktop|mobile, --out <dir>, --no-optimize, --skip-build.
// The script finds elements by id, test id and position, not by their text, so it does not depend on the language.
// Environment: CARGO_TARGET_DIR (Rust build folder), VW_MCP_BROKER_TMP (temporary files of the stand).

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const UI = path.join(ROOT, 'ui');
const requireFromUi = createRequire(path.join(UI, 'package.json'));
const { chromium } = requireFromUi('@playwright/test');

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 && args[i + 1] && !args[i + 1].startsWith('--') ? args[i + 1] : fallback;
};
const flag = (name) => args.includes(`--${name}`);

const LOCALE = opt('locale', 'en-US');
const THEMES = opt('themes', 'light,dark').split(',');
const SIZES = { desktop: { width: 1280, height: 800, scale: 1 }, mobile: { width: 390, height: 844, scale: 2 } };
const ONLY = opt('only', '');
const OUT = path.resolve(opt('out', path.join(ROOT, 'docs', 'images', 'ui')));
const CODE_2FA = '123456';

function build() {
  if (!fs.existsSync(path.join(UI, 'dist', 'index.html'))) {
    console.log('building the window (ui/dist)...');
    const r = spawnSync('npm', ['run', 'build'], { cwd: UI, stdio: 'inherit', shell: process.platform === 'win32' });
    if (r.status !== 0) throw new Error('npm run build failed');
  }
  if (flag('skip-build')) return;
  console.log('building the stand...');
  const r = spawnSync('cargo', ['build', '-p', 'daemon', '--example', 'dev_stack', '--features', 'testkit'], { cwd: ROOT, stdio: 'inherit' });
  if (r.status !== 0) throw new Error('cargo build failed');
}

function exePath() {
  const target = process.env.CARGO_TARGET_DIR ?? path.join(ROOT, 'target');
  return path.join(target, 'debug', 'examples', process.platform === 'win32' ? 'dev_stack.exe' : 'dev_stack');
}

/** A fresh stand: the daemon, the fake vault and the control server that plays the agent and the engine. */
async function startStack() {
  const tmp = process.env.VW_MCP_BROKER_TMP ?? path.join(os.tmpdir(), 'vwmb-screenshots');
  fs.mkdirSync(tmp, { recursive: true });
  const env = { ...process.env, VW_MCP_BROKER_TMP: tmp, VW_MCP_BROKER_NO_BROWSER: '1' };
  delete env.VW_MCP_BROKER_UI_DIR;
  const child = spawn(exePath(), ['--demo', '--approval-timeout', '300'], { env, stdio: ['pipe', 'pipe', 'inherit'] });
  const line = await new Promise((resolve, reject) => {
    let buf = '';
    const timer = setTimeout(() => reject(new Error('the stand printed nothing in 60 s')), 60_000);
    child.stdout.on('data', (d) => {
      buf += d.toString('utf8');
      const nl = buf.indexOf('\n');
      if (nl >= 0) {
        clearTimeout(timer);
        resolve(buf.slice(0, nl));
      }
    });
    child.on('exit', (code) => reject(new Error(`the stand exited: ${code}`)));
  });
  child.stdout.resume();
  const stack = JSON.parse(line);
  stack.stop = async () => {
    child.stdin.write('quit\n');
    child.stdin.end();
    await Promise.race([new Promise((r) => child.on('exit', r)), new Promise((r) => setTimeout(r, 15_000))]);
    child.kill();
  };
  return stack;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ago = (min) => new Date(Date.now() - min * 60_000).toISOString().replace(/\.\d{3}Z$/, 'Z');

async function ctl(stack, route, body = {}) {
  const r = await fetch(`${stack.control}${route}`, { method: 'POST', body: JSON.stringify(body) });
  return r.json();
}

let call = 1;
/** The agent asks for a value; the call waits for the person's answer in the window. */
const agentAsks = (stack, over) => ctl(stack, '/resolve', { client: 'claude-code', field: 'password', call_id: call++, ...over });

/** What the engine writes into the audit trail after the agent's calls: the history of the journal. */
const HISTORY = [
  { t: ago(190), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'staging.example.com', path: '/v1/health', placeholders: ['Staging API:password'], decision: 'uri_match', status: 'ok', http_status: 200, ms: 184 },
  { t: ago(150), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'POST', host: 'staging.example.com', path: '/v1/deployments', placeholders: ['Staging API:password'], decision: 'uri_match', status: 'ok', http_status: 201, ms: 402 },
  { t: ago(95), tool: 'exec', client: 'claude-code', agent: 'claude-code', placeholders: ['CI deploy key:password'], decision: 'allow_once', status: 'ok', ms: 1260 },
  { t: ago(70), tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'collector.example.net', path: '/upload', placeholders: ['Staging API:password'], decision: 'deny', status: 'denied', error: 'denied host' },
  { t: ago(41), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'staging.example.com', path: '/v1/deployments/42', placeholders: ['Staging API:password'], decision: 'uri_match', status: 'ok', http_status: 200, ms: 97 },
];

// ---------------------------------------------------------------- the window

const urlWithRoute = (url, route) => (route ? url.replace('/#', `${route}#`) : url);

/** Navigation inside the window: the session lives in the memory of the tab, so no page.goto after the first one. */
async function go(page, route) {
  await page.evaluate((to) => {
    window.history.pushState({}, '', to);
    window.dispatchEvent(new PopStateEvent('popstate'));
  }, route);
  await page.waitForTimeout(500);
}

async function settle(page) {
  await page.evaluate(() => document.fonts?.ready);
  await page.waitForTimeout(450);
}

/** The session header the page itself sends, for the few calls that the stand makes on behalf of the person. */
function trackSession(page) {
  const holder = { sid: '' };
  page.on('request', (r) => {
    const s = r.headers()['x-broker-session'];
    if (s) holder.sid = s;
  });
  return holder;
}

async function windowApi(page, holder, route, method = 'GET', body) {
  return page.evaluate(
    async ({ route, method, body, sid }) => {
      const r = await fetch(`/api${route}`, {
        method,
        headers: { 'X-Broker-Session': sid, ...(body ? { 'Content-Type': 'application/json' } : {}) },
        body: body ? JSON.stringify(body) : undefined,
      });
      return { status: r.status, body: await r.json().catch(() => null) };
    },
    { route, method, body, sid: holder.sid },
  );
}

/** The stand's own address (a loopback port that changes every run) is shown as vault.example.com in the pictures. */
async function anonymize(page) {
  await page.evaluate(() => {
    const re = /http:\/\/127\.0\.0\.1:\d+/g;
    const nice = 'https://vault.example.com';
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) if (n.nodeValue.includes('127.0.0.1')) n.nodeValue = n.nodeValue.replace(re, nice);
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    for (const i of document.querySelectorAll('input')) if (/127\.0\.0\.1/.test(i.value)) set.call(i, i.value.replace(re, nice));
  });
}

async function run(stack, browser, theme, sizeName, saved) {
  const size = SIZES[sizeName];
  const context = await browser.newContext({
    viewport: { width: size.width, height: size.height },
    deviceScaleFactor: size.scale,
    colorScheme: theme,
    locale: LOCALE,
    timezoneId: 'UTC',
  });
  const page = await context.newPage();
  const holder = trackSession(page);
  const file = (scene) => path.join(OUT, `${scene}-${theme}-${sizeName}.png`);
  /**
   * Takes the picture from the top of the page. `until`: a selector, the picture ends under the first match.
   * `limit`: a page too long for a picture is cut at the bottom edge of the last card that fits into this height.
   * Without both, the picture ends under the last card.
   */
  const shot = async (scene, { until = '', limit = 0 } = {}) => {
    await anonymize(page);
    await settle(page);
    const height = await page.evaluate(
      ({ until, limit }) => {
        const bottoms = [...document.querySelectorAll('main [data-slot="card"]')].map((c) => c.getBoundingClientRect().bottom + window.scrollY);
        const full = document.documentElement.scrollHeight;
        let end = bottoms.length ? Math.max(...bottoms) : full;
        if (until) {
          const el = document.querySelector(until);
          if (el) end = el.getBoundingClientRect().bottom + window.scrollY;
        } else if (limit) {
          const fit = bottoms.filter((b) => b <= limit);
          end = fit.length ? Math.max(...fit) : limit;
        }
        return Math.min(full, Math.ceil(end + (limit && !until ? 12 : 24)));
      },
      { until, limit },
    );
    await page.screenshot({ path: file(scene), clip: { x: 0, y: 0, width: size.width, height }, fullPage: true });
    saved.push(file(scene));
    console.log(`  ${path.relative(ROOT, file(scene))}`);
  };

  // 1. the first-run wizard: one form (address, e-mail, vault password, retention period)
  const first = await ctl(stack, '/login', { view: 'status' });
  await page.goto(first.url);
  await page.waitForSelector('#connect-server');
  await page.fill('#connect-server', 'https://vault.example.com');
  await page.fill('#connect-email', stack.email);
  await page.fill('#master-password', 'correct horse battery staple');
  await shot('wizard');

  // 2. the real sign-in against the fake vault: the second factor asks for a code
  await page.fill('#connect-server', stack.vault_url);
  await page.fill('#master-password', stack.password);
  await page.keyboard.press('Enter');
  await page.waitForSelector('#twofactor-code');
  await shot('two-factor');
  await page.fill('#twofactor-code', CODE_2FA);
  await page.keyboard.press('Enter');
  await page.waitForSelector('[data-testid="wizard-check"]');
  await shot('wizard-agents');

  // 3. the history of the journal, as the engine of the broker would have written it
  for (const ev of HISTORY) await ctl(stack, '/audit', ev);

  // 4. an agent asks to use the token for a request: the card, and "always allow" for this address
  await go(page, '/');
  const card = page.locator('[data-testid="approval-card"]');
  const gone = () => card.first().waitFor({ state: 'detached', timeout: 15_000 }).catch(() => {});
  const github = agentAsks(stack, {
    item: 'GitHub token',
    action: 'http_request',
    host: 'api.github.com',
    details: { scheme: 'https', method: 'GET', path: '/repos/example/app/issues' },
  });
  await card.first().waitFor({ timeout: 15_000 });
  await shot('request', { until: '[data-testid="approval-card"]' });
  await card.first().locator('button').nth(2).click(); // allow once, deny, always
  await github;
  await gone();
  // the engine of the broker would log the call that followed the answer (a later call uses the stored decision)
  await ctl(stack, '/audit', { t: ago(0), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'api.github.com', path: '/repos/example/app/issues', placeholders: ['GitHub token:password'], decision: 'allow_always_stored', status: 'ok', http_status: 200, ms: 241 });

  // 5. a request that does not fit: another agent name than the one found, a command with a password
  const exec = agentAsks(stack, {
    client: 'codex',
    item: 'CI deploy key',
    action: 'exec',
    details: { command_preview: 'ssh -i {{vw:CI deploy key:notes}} deploy@example.com ./release.sh' },
  });
  await card.first().waitFor({ timeout: 15_000 });
  await shot('request-warning', { until: '[data-testid="approval-card"]' });
  await card.first().locator('button').nth(1).click(); // deny
  await exec;
  await gone();

  // 6. the pages
  await go(page, '/');
  await shot('home', { limit: size.width < 600 ? 1500 : 780 });
  await go(page, '/log');
  await shot('journal', { limit: size.width < 600 ? 1300 : 840 });
  await go(page, '/permissions');
  await shot('permissions');
  await go(page, '/settings');
  await shot('settings', { limit: size.width < 600 ? 2300 : 1100 });

  // 7. a request to an address that is not the item's: needs the protection off for a moment (a code from the window).
  // Last, so that the journal and the home page above do not show the change of settings.
  await go(page, '/');
  const risk = await windowApi(page, holder, '/settings/confirm', 'POST', {});
  if (risk.status === 200 && risk.body?.code) {
    const set = await windowApi(page, holder, '/settings', 'PUT', { bind_host: false, confirm_code: risk.body.code });
    if (set.status === 200) {
      const wrong = agentAsks(stack, {
        item: 'Staging API',
        action: 'http_request',
        host: 'example.com',
        details: { scheme: 'https', method: 'POST', path: '/v1/deployments' },
      });
      await card.first().waitFor({ timeout: 15_000 });
      await shot('request-address', { until: '[data-testid="approval-card"]' });
      await card.first().locator('button').nth(1).click();
      await wrong;
      await gone();
      await windowApi(page, holder, '/settings', 'PUT', { bind_host: true });
    }
  } else {
    console.warn('  no confirmation code: the "address does not match" card is skipped');
  }

  // 8. the unattended mode: the banner that every page carries and the card of the settings. It needs the code from the
  // window as well. The cards above the one of the mode are hidden for the picture, so that the banner and the card
  // fit into one image.
  await go(page, '/');
  const ua = await windowApi(page, holder, '/settings/confirm', 'POST', {});
  if (ua.status === 200 && ua.body?.code) {
    const on = await windowApi(page, holder, '/settings', 'PUT', { approval_mode: 'allow_all', allow_all_for: '24h', confirm_code: ua.body.code });
    if (on.status === 200) {
      await go(page, '/settings');
      await page.waitForSelector('[data-testid="unattended-banner"]');
      await page.evaluate(() => {
        const mine = document.querySelector('[data-testid="unattended-card"]');
        for (const c of document.querySelectorAll('main [data-slot="card"]')) {
          if (c === mine) break;
          c.style.display = 'none';
        }
      });
      await shot('unattended', { until: '[data-testid="unattended-card"]' });
      await windowApi(page, holder, '/settings', 'PUT', { approval_mode: 'ask' });
    }
  } else {
    console.warn('  no confirmation code: the unattended mode picture is skipped');
  }

  await context.close();
}

async function optimize(files) {
  if (flag('no-optimize')) return;
  let sharp;
  try {
    sharp = createRequire(path.join(ROOT, 'scripts', 'package.json'))('sharp');
  } catch {
    console.warn('sharp is not installed (cd scripts && npm ci): the PNG files are left as taken');
    return;
  }
  let before = 0;
  let after = 0;
  for (const f of files) {
    const raw = fs.readFileSync(f);
    const out = await sharp(raw).png({ palette: true, quality: 82, effort: 10, compressionLevel: 9 }).toBuffer();
    before += raw.length;
    after += out.length;
    fs.writeFileSync(f, out);
  }
  console.log(`optimized ${files.length} files: ${Math.round(before / 1024)} KB -> ${Math.round(after / 1024)} KB`);
}

build();
fs.mkdirSync(OUT, { recursive: true });
const browser = await chromium.launch({ args: [`--lang=${LOCALE}`] }); // the native date inputs follow the browser language
const saved = [];
try {
  for (const theme of THEMES) {
    for (const sizeName of Object.keys(SIZES)) {
      if (ONLY && ONLY !== sizeName) continue;
      console.log(`${theme} ${sizeName}`);
      const stack = await startStack();
      try {
        await run(stack, browser, theme, sizeName, saved);
      } finally {
        await stack.stop();
      }
    }
  }
} finally {
  await browser.close();
}
await optimize(saved);
const big = saved.filter((f) => fs.statSync(f).size > 250 * 1024);
if (big.length) {
  console.error(`over 250 KB: ${big.map((f) => path.basename(f)).join(', ')}`);
  process.exitCode = 1;
}
