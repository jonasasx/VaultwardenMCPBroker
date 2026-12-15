// Mock daemon for development and E2E: follows the contract of docs/daemon-api.md and serves ui/dist with the same headers.
// Run: `npm run mock` (port 4780, variable MOCK_PORT). Scenarios are set through POST /__mock/reset
// (see docs/ui.md). There are no real secrets: the mock password and the codes are test values.
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const DIST = process.env.MOCK_DIST ?? path.resolve(here, '../dist');
const PORT = Number(process.env.MOCK_PORT ?? 4780);

export const GOOD_TOKEN = 'good-token';
export const SESSION = 'a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90';
// the code that the dialog on the screen of the computer shows when the system has nothing to ask with (verification 'challenge')
export const CONFIRM_CODE = '482917';
export const PASSWORD = 'correct-horse';
export const CODE = '123456';

const CSP =
  "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const iso = (ms) => new Date(ms).toISOString().replace(/\.\d{3}Z$/, 'Z');

function defaults() {
  const now = Date.now();
  return {
    locked: false,
    lock_reason: null,
    configured: true,
    server: 'https://vault.example.com',
    email: 'user@example.com',
    retention_days: 7,
    memory_only: false,
    restore_pending: false,
    expiresAt: now + 7 * 86400_000,
    clients: 2,
    agents: [
      { id: 'claude-code', name: 'Claude Code', found: true },
      { id: 'codex', name: 'Codex', found: true },
      { id: 'qwen-code', name: 'Qwen Code', found: false },
      { id: 'agent-hub', name: 'Agent Hub', found: true },
    ],
    capabilities: undefined,
    policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: '' },
    settings: { retention_days: 7, ask_on_first_use: true, bind_host: true, idle_lock_minutes: 0, update_policy: 'notify', language: 'auto', approval_mode: 'ask', allow_all_until: null, user_verification: 'off' },
    // The default is the trusted same-user model: no verification ('off'). A scenario field `verification` of 'system' (the operating system
    // asks, the mock answers at once or after verifyDelayMs), 'challenge' (a dialog shows CONFIRM_CODE) or 'unavailable' starts the strict mode
    // (settings.user_verification 'ask') with that mechanism; `verifyHow` sets the mechanism that turning the strict mode on will use;
    // `verifyPinned`: the administrator pins the strict mode. verifyOutcome: granted | denied | timeout
    verification: 'off',
    verifyHow: 'system',
    verifyPinned: false,
    verifyOutcome: 'granted',
    verifyDelayMs: 0,
    challenge: null,
    verifiedUntil: 0,
    // broker updates (capabilities.updates): a scenario sets state/latest/forced/notes/error/last_apply;
    // onCheck: what "Check now" shows (a partial answer), checkFails: the check fails, checkMs: how long the check takes (it runs as a job: the
    // request answers 202 at once, the window reads `job` from GET /api/update), downloadMs / downloadFails: the download of an install (also a job),
    // applyMs: how long "the update is running" after the download
    update: { state: 'up_to_date', latest: null, forced: false, notes: null, checkedAt: null, error: null, lastApply: null, canRollback: false, onCheck: null, checkFails: false, checkMs: 300, downloadMs: 400, downloadFails: false, job: null, applyMs: 600, applyOutcome: 'applied' },
    windowOpenedByAgent: null, // id of the agent that opened the window of this session
    tamperNotice: null,
    approvals: [],
    approvalTimeoutSec: 300,
    decisions: [],
    audit: [],
    auditCount: 0,
    password: PASSWORD,
    twofactor: null, // { providers: ['authenticator'], code: '123456' }
    pending: null, // a started sign-in that waits for a code
    emailSent: 0,
    delays: {},
    failNext: [], // [{ path, status, code, message, field?, headers? }]
    expired: false, // every /api/* answers 401
    version: '0.1.0',
    port: 47821,
    connected: {},
    hub: 'manual', // Agent Hub: not_installed | manual | stale | foreign | connected (it is connected by hand in the hub itself)
    wrapped: {},
    calls: [],
    warning: null,
  };
}

let S = defaults();
let tokenUsed = false;
let seq = 1;

function seedAudit(n) {
  const agents = ['claude-code', 'codex', 'qwen-code'];
  const out = [];
  const base = Date.now() - 60_000;
  for (let i = 0; i < n; i += 1) {
    const agent = agents[i % agents.length];
    const t = iso(base - i * 61_000);
    if (i % 5 === 3) out.push({ t, tool: 'approval', client: agent, agent, action: 'http_request', host: 'tracker.example.test', placeholders: [`Tracker example:password`], decision: 'allow_once', status: 'ok', note: 'http:tracker.example.test' });
    else if (i % 7 === 6) out.push({ t, tool: 'exec', client: agent, agent, placeholders: ['Git token:token'], decision: 'allow_always_stored', status: 'ok', ms: 340 });
    else if (i % 11 === 10) out.push({ t, tool: 'http_request', client: agent, agent, method: 'POST', host: 'evil.example', path: '/', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' });
    else out.push({ t, tool: 'http_request', client: agent, agent, method: 'GET', host: 'tracker.example.test', path: `/api/v1/issue/PROJ-${1000 + i}`, placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200, ms: 120 + i });
  }
  return out;
}

function reset(scn) {
  S = { ...defaults(), ...scn };
  S.update = { ...defaults().update, ...(scn.update ?? {}) };
  S.settings = { ...defaults().settings, ...(scn.settings ?? {}) };
  if (['system', 'challenge', 'unavailable'].includes(scn.verification)) {
    S.verifyHow = scn.verification;
    if (!scn.settings || !('user_verification' in scn.settings)) S.settings.user_verification = 'ask';
  }
  if (S.verifyPinned) S.settings.user_verification = 'ask';
  if (scn.locked && !('lock_reason' in scn)) S.lock_reason = 'not_unlocked';
  if (S.locked) S.expiresAt = null;
  if (typeof scn.expires_at === 'string') S.expiresAt = Date.parse(scn.expires_at);
  if (S.auditCount) S.audit = [...(scn.audit ?? []), ...seedAudit(S.auditCount)];
  if (S.lockedRefusals) {
    const t = iso(Date.now() - 90_000);
    S.audit.unshift({ t, tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', status: 'error', error: 'secret locked', ref: 'Tracker PAT:password' });
  }
  tokenUsed = false;
  seq = 1;
}

/** The unattended mode as the daemon reports it; a timed mode that has run out is closed here, as the daemon does at use. */
function approval() {
  if (S.settings.approval_mode === 'allow_all' && S.settings.allow_all_until && Date.parse(S.settings.allow_all_until) <= Date.now()) {
    S.settings = { ...S.settings, approval_mode: 'ask', allow_all_until: null };
  }
  return { mode: S.settings.approval_mode ?? 'ask', until: S.settings.approval_mode === 'allow_all' ? (S.settings.allow_all_until ?? null) : null };
}

/** The strict mode: the person is asked by the operating system (user_verification 'ask'). Off by default. */
function strict() {
  return S.settings.user_verification === 'ask';
}

/** What the window sees of the verification: the mechanism only in the strict mode. */
function verification() {
  return { mode: strict() ? (S.verifyHow ?? 'system') : 'off', strict: strict(), setting: S.settings.user_verification ?? 'off', pinned: Boolean(S.verifyPinned) };
}

const ALLOW_ALL_MS = { '1h': 3_600_000, '24h': 86_400_000, '7d': 604_800_000 };

function status() {
  const unlocked = !S.locked;
  const st = {
    state: unlocked ? 'unlocked' : 'locked',
    lock_reason: unlocked ? null : (S.lock_reason ?? 'not_unlocked'),
    expires_at: unlocked && !S.memory_only && S.expiresAt ? iso(S.expiresAt) : null,
    retention_days: unlocked ? (S.memory_only ? 0 : S.retention_days) : null,
    memory_only: unlocked ? S.memory_only : false,
    restore_pending: S.restore_pending,
    server: S.server,
    email: S.email,
    configured: S.configured && Boolean(S.server) && Boolean(S.email),
    version: S.version,
    pending_approvals: liveApprovals().length,
    clients: S.clients,
    agents: S.agents,
    policy: S.policy,
    window: { port: S.port },
    window_opened_by_agent: strict() ? S.windowOpenedByAgent : null,
    tamper_notice: S.tamperNotice,
    protection: { ask_on_first_use: S.settings.ask_on_first_use, bind_host: S.settings.bind_host },
    verification: verification(),
    approval: approval(),
    approval_default: S.approvalDefault ?? 'ask',
    // the setting `language` and the language the daemon uses (the mock daemon texts are English)
    language: S.settings.language,
    language_effective: S.settings.language === 'auto' ? 'en' : S.settings.language,
  };
  if (S.capabilities) st.capabilities = S.capabilities;
  return st;
}

/** Agent Hub: the state comes from the cache of its registry, a person connects it in the hub itself (docs/agent-hub.md). */
function hubView() {
  const entry = {
    title: 'The entry to connect in Agent Hub',
    text: JSON.stringify({ server: { name: 'vaultwarden-mcp-broker', enabled: true, transport: 'stdio', mode: 'per-session', command: 'C:\\Users\\user\\AppData\\Local\\Programs\\vaultwarden-mcp-broker\\vaultwarden-mcp-broker.exe', args: ['mcp'] } }, null, 2),
  };
  const base = { id: 'agent-hub', name: 'Agent Hub', version: null };
  const reasons = {
    manual: 'Agent Hub adds connections only after a person confirms them: copy the entry below, ask the agent in Agent Hub to add it and confirm the addition in Agent Hub itself.',
    stale: 'The broker entry in Agent Hub points to another file or to other start parameters. Update it in Agent Hub with the values below and confirm the change.',
    foreign: 'The broker name in Agent Hub is taken by another server. The broker does not touch it: delete or rename it in Agent Hub.',
  };
  switch (S.hub) {
    case 'not_installed':
      return { ...base, installed: false, connected: false, reason: 'Agent Hub was not found on this computer', state: 'not_installed', manual: null };
    case 'connected':
      return { ...base, installed: true, connected: true, reason: null, state: 'connected', manual: null };
    case 'foreign':
      return { ...base, installed: true, connected: false, reason: reasons.foreign, state: 'manual', manual: null };
    case 'stale':
      return { ...base, installed: true, connected: false, reason: reasons.stale, state: 'manual', manual: entry };
    default:
      return { ...base, installed: true, connected: false, reason: reasons.manual, state: 'manual', manual: entry };
  }
}

/** Agents for the connection list (like GET /api/clients of the daemon, stage R3c). */
function clientViews() {
  const views = S.agents.filter((a) => a.id !== 'agent-hub').map((a) => {
    const connected = Boolean(S.connected[a.id]);
    const repair = S.repair?.includes(a.id);
    return {
      id: a.id,
      name: a.name,
      installed: a.found,
      connected,
      version: a.found ? '1.2.3' : null,
      reason: a.found ? null : 'Not found on this computer',
      state: !a.found ? 'not_installed' : repair && !connected ? 'repair' : connected ? 'connected' : 'not_connected',
      manual: null,
    };
  });
  views.push(hubView());
  return views;
}

function wrapServers() {
  return [
    { id: 'claude-code:playwright', agent: 'claude-code', agent_name: 'Claude Code', name: 'playwright', label: "Agent's browser", command: 'npx @playwright/mcp@latest', wrapped: Boolean(S.wrapped['claude-code:playwright']), supported: true, reason: null },
    { id: 'qwen-code:playwright', agent: 'qwen-code', agent_name: 'Qwen Code', name: 'playwright', label: "Agent's browser", command: 'npx @playwright/mcp@latest --token …', wrapped: false, supported: false, reason: 'Wrapping is not available for Qwen Code yet' },
  ];
}

function liveApprovals() {
  const now = Date.now();
  S.approvals = S.approvals.filter((a) => a.expiresMs > now);
  return S.approvals;
}

function approvalOut(a) {
  const action = a.action ?? 'http_request';
  return {
    id: a.id,
    client: a.client,
    agent: 'agent' in a ? a.agent : a.client,
    item: a.item,
    fields: a.fields ?? ['password'],
    ...(a.host ? { host: a.host } : {}),
    action,
    scope: a.scope ?? (a.host ? `http:${a.host}` : action),
    method: action === 'http_request' ? (a.method ?? 'GET') : null,
    path: action === 'http_request' ? (a.path ?? '/api/v1/myself') : null,
    command_preview: a.command_preview ?? null,
    file_path: a.file_path ?? null,
    template_preview: a.template_preview ?? null,
    always_allowed: a.always_allowed ?? action === 'http_request',
    host_mismatch: a.host_mismatch ?? false,
    record_hosts: a.record_hosts ?? (action === 'http_request' && a.host ? [a.host] : []),
    created: iso(a.createdMs),
    expires_at: iso(a.expiresMs),
    seconds_left: Math.max(0, Math.round((a.expiresMs - Date.now()) / 1000)),
    total_seconds: Math.round((a.expiresMs - a.createdMs) / 1000),
  };
}

function err(res, statusCode, code, message, field, headers = {}) {
  send(res, statusCode, { error: { code, message, ...(field ? { field } : {}) } }, headers);
}

function baseHeaders(extra = {}) {
  return {
    'content-security-policy': CSP,
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'no-referrer',
    'cache-control': 'no-store',
    'x-frame-options': 'DENY',
    ...extra,
  };
}

function send(res, statusCode, body, headers = {}) {
  res.writeHead(statusCode, baseHeaders({ 'content-type': 'application/json; charset=utf-8', ...headers }));
  res.end(JSON.stringify(body));
}

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.json': 'application/json', '.png': 'image/png' };

function serveStatic(req, res, urlPath) {
  const rel = decodeURIComponent(urlPath).replace(/^\/+/, '');
  let file = path.join(DIST, rel || 'index.html');
  if (!file.startsWith(DIST)) return err(res, 404, 'not_found', 'Not found');
  if (!fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    if (path.extname(rel)) return err(res, 404, 'not_found', 'Not found');
    file = path.join(DIST, 'index.html');
  }
  if (!fs.existsSync(file)) return err(res, 404, 'not_found', 'The interface is not built: run npm run build');
  res.writeHead(200, baseHeaders({ 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' }));
  res.end(fs.readFileSync(file));
}

function readBody(req) {
  return new Promise((resolve) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString('utf8');
      try {
        resolve(raw ? JSON.parse(raw) : {});
      } catch {
        resolve(null);
      }
    });
  });
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const LANGUAGES = ['en', 'ru', 'zh-CN', 'es', 'pt-BR', 'de', 'fr', 'ja', 'ko', 'th'];
const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

function checkServer(v) {
  if (!v.startsWith('https://') && !/^http:\/\/(localhost|127\.0\.0\.1)/.test(v)) return 'The server address must start with https://';
  try {
    new URL(v);
  } catch {
    return 'The server address is not valid';
  }
  return null;
}

function updateView() {
  const u = S.update;
  let blocked = null;
  let blockedText = null;
  if (u.state === 'available') {
    if (liveApprovals().length > 0) {
      blocked = 'approvals_pending';
      blockedText = 'Agents are waiting for your answer. Answer the requests, then the update can be installed: the broker restarts during the update.';
    } else if (!S.locked && S.memory_only) {
      blocked = 'consent_required';
      blockedText = 'The password is kept only in the memory of the broker. After the update the vault locks and you will have to enter the password again.';
    }
  }
  return {
    enabled: true,
    current: S.version,
    policy: S.settings.update_policy ?? 'notify',
    state: u.state,
    latest: u.latest,
    forced: u.forced,
    notes: u.notes,
    checked_at: u.checkedAt,
    error: u.error,
    blocked,
    blocked_text: blockedText,
    last_apply: u.lastApply,
    can_rollback: u.canRollback,
    job: u.job,
  };
}

let jobSeq = 0;
// starts the job of the update the way the daemon does: it runs, then ends with `done` or `failed`; only one runs at a time
function startUpdateJob(kind, ms, finish) {
  const u = S.update;
  const mine = S;
  const job = { id: ++jobSeq, kind, phase: 'running', started_at: iso(Date.now()), finished_at: null, error: null };
  u.job = job;
  setTimeout(() => {
    if (S !== mine) return;
    const error = finish();
    job.phase = error ? 'failed' : 'done';
    job.error = error;
    job.finished_at = iso(Date.now());
  }, ms);
  return job;
}

function settingsOut() {
  const ap = approval();
  return {
    settings: { server: S.server, email: S.email, ...S.settings },
    verification: verification(),
    approval: ap,
    policy: S.policy,
    retention_choices: [0, 1, 3, 7, 14, 30],
  };
}

function finishUnlock(days) {
  S.locked = false;
  S.lock_reason = null;
  S.pending = null;
  S.memory_only = days === 0;
  S.retention_days = days;
  S.expiresAt = days === 0 ? null : Date.now() + days * 86400_000;
  S.audit.unshift({ t: iso(Date.now()), tool: 'vault', note: `unlock retention_days=${days}`, status: 'ok' });
  return { result: 'unlocked', warning: S.warning, status: status() };
}

async function api(req, res, u, body) {
  const route = `${req.method} ${u.pathname}`;
  S.calls.push({ method: req.method, path: u.pathname + u.search, body });
  const d = S.delays[u.pathname];
  if (d) await sleep(d);
  const fi = S.failNext.findIndex((f) => f.path === u.pathname && (!f.method || f.method === req.method));
  if (fi >= 0) {
    const [f] = S.failNext.splice(fi, 1);
    if (f.drop) return req.socket.destroy();
    return err(res, f.status, f.code, f.message, f.field, f.headers);
  }

  if (route === 'POST /api/session') {
    if (body?.token === GOOD_TOKEN && !tokenUsed) {
      tokenUsed = true;
      S.expired = false;
      return send(res, 200, { result: 'ok', session: SESSION });
    }
    return err(res, 401, 'bad_token', 'The sign-in link is not valid or was already used. Open "Vaultwarden MCP Broker" from the Start menu');
  }
  // the session is only the X-Broker-Session header; a cookie is not accepted (as in the daemon, SB-07)
  if (S.expired || req.headers['x-broker-session'] !== SESSION) return err(res, 401, 'unauthorized', 'Sign-in required. Open the window: Start menu → "Vaultwarden MCP Broker"');
  if (!['GET', 'DELETE'].includes(req.method) && !String(req.headers['content-type'] ?? '').startsWith('application/json')) {
    return err(res, 415, 'unsupported_media_type', 'application/json is expected');
  }
  if (body === null) return err(res, 400, 'bad_request', 'Invalid request');

  const seg = u.pathname.replace(/^\/api\//, '').split('/');
  if (route === 'DELETE /api/session') {
    S.expired = true;
    return send(res, 200, { result: 'ok' });
  }
  if (route === 'GET /api/status') return send(res, 200, status());
  if (route === 'POST /api/server/check') {
    const m = checkServer(String(body.server ?? '').trim());
    if (m) return err(res, 400, 'invalid_field', m, 'server');
    const url = String(body.server);
    if (/down|offline/.test(url)) return send(res, 200, { result: 'ok', reachable: false, kind: null, version: null, message: 'The server does not respond. Check the address and the network connection (a server in a closed network needs a VPN)' });
    if (/weird|unknown/.test(url)) return send(res, 200, { result: 'ok', reachable: true, kind: 'unknown', version: null, message: 'The server responds but does not look like a password vault. Check the address' });
    return send(res, 200, { result: 'ok', reachable: true, kind: 'vaultwarden', version: '1.32.0', message: 'Server found: this is a Vaultwarden password vault' });
  }
  if (route === 'POST /api/unlock') return unlock(res, body);
  if (route === 'POST /api/unlock/email') {
    if (!S.pending) return err(res, 409, 'no_pending_unlock', 'The sign-in was not started or has expired. Enter the vault password again');
    S.emailSent += 1;
    return send(res, 200, { result: 'sent' });
  }
  if (route === 'POST /api/lock') {
    S.locked = true;
    S.lock_reason = 'manual';
    S.audit.unshift({ t: iso(Date.now()), tool: 'vault', note: 'lock', status: 'ok' });
    return send(res, 200, { result: 'locked', status: status() });
  }
  if (route === 'PUT /api/retention') {
    if (S.locked) return err(res, 409, 'locked', 'The vault is locked');
    const days = body.days;
    if (!S.policy.choices.includes(days)) return err(res, 400, 'invalid_field', 'There is no such retention period', 'days');
    if (S.memory_only) return err(res, 400, 'invalid_field', 'The password is kept only in memory: the period cannot be extended without entering the password', 'days');
    if (days !== 0 && days >= S.retention_days) return err(res, 400, 'invalid_field', 'The period can only be shortened; to extend it, unlock the vault again', 'days');
    S.retention_days = days;
    S.memory_only = days === 0;
    if (days !== 0) S.expiresAt = Date.now() + days * 86400_000;
    return send(res, 200, { result: 'ok', status: status() });
  }
  if (route === 'GET /api/approvals') return send(res, 200, { approvals: liveApprovals().map(approvalOut) });
  if (req.method === 'POST' && seg[0] === 'approvals' && seg[1]) {
    if (!['allow_once', 'allow_always', 'deny'].includes(body.decision)) return err(res, 400, 'invalid_field', 'The decision is allow_once, allow_always or deny', 'decision');
    const i = liveApprovals().findIndex((a) => a.id === seg[1]);
    if (i < 0) return err(res, 404, 'not_found', 'The request was already handled or has expired');
    if (body.decision !== 'deny' && (body.decision === 'allow_always' || Date.now() >= S.verifiedUntil)) {
      if (!(await verifyGate(res, body))) return;
      S.verifiedUntil = Date.now() + 300_000;
    }
    const [a] = S.approvals.splice(i, 1);
    S.audit.unshift({ t: iso(Date.now()), tool: 'approval', client: a.client, agent: a.agent ?? a.client, action: a.action ?? 'http_request', host: a.host, placeholders: [`${a.item}:${(a.fields ?? ['password'])[0]}`], decision: body.decision, status: body.decision === 'deny' ? 'denied' : 'ok', note: a.scope ?? `http:${a.host}` });
    if (body.decision === 'allow_always') S.decisions.push({ id: `d${seq++}`, client: a.client, item: a.item, scope: a.scope ?? `http:${a.host}`, decision: 'allow_always', created: iso(Date.now()) });
    return send(res, 200, { result: 'ok' });
  }
  if (route === 'GET /api/audit') {
    const limit = u.searchParams.has('limit') ? Number(u.searchParams.get('limit')) : 200;
    if (!(limit >= 1)) return err(res, 400, 'invalid_field', 'A number from 1 to 1000', 'limit');
    let ev = S.audit;
    const since = u.searchParams.get('since');
    if (since) {
      if (Number.isNaN(Date.parse(since))) return err(res, 400, 'invalid_field', 'Time in the format 2026-12-12T10:00:00Z', 'since');
      ev = ev.filter((e) => Date.parse(e.t) > Date.parse(since));
    }
    return send(res, 200, { events: ev.slice(0, Math.min(limit, 1000)) });
  }
  if (route === 'GET /api/settings') return send(res, 200, settingsOut());
  if (route === 'PUT /api/settings') {
    const fields = Object.fromEntries(Object.entries(body).filter(([k]) => !['verify', 'confirm_server_change', 'allow_all_for', 'allow_all_until'].includes(k)));
    approval();
    const next = { server: S.server, email: S.email, ...S.settings, ...fields };
    if (typeof body.server === 'string') { const m = checkServer(body.server.trim()); if (m) return err(res, 400, 'invalid_field', m, 'server'); }
    if (typeof body.email === 'string' && !EMAIL.test(body.email.trim())) return err(res, 400, 'invalid_field', 'The email address is not valid', 'email');
    if ('retention_days' in body && !S.policy.choices.includes(body.retention_days)) return err(res, 400, 'invalid_field', `Retention period: ${S.policy.choices.join(', ')}. The administrator allows at most ${S.policy.max_retention_days} days.`, 'retention_days');
    if ('idle_lock_minutes' in body && !(body.idle_lock_minutes === 0 || (body.idle_lock_minutes >= 1 && body.idle_lock_minutes <= 1440))) return err(res, 400, 'invalid_field', 'Auto-lock: from 1 to 1440 minutes, or 0 to turn it off', 'idle_lock_minutes');
    if (!S.locked && ((body.server && body.server.trim() !== S.server) || (body.email && body.email.trim() !== S.email))) return err(res, 409, 'locked_required', 'To change the server or the email, lock the vault first');
    if (S.server && typeof body.server === 'string' && body.server.trim() !== S.server) {
      const refused = weakenRefusal();
      if (refused) return err(res, 403, refused.code, refused.message);
      if (!body.confirm_server_change) return err(res, 409, 'confirmation_required', `You are changing the server address: the vault password will be sent to "${body.server.trim()}" instead of "${S.server}". Confirm the change of address`, 'server');
    }
    if ('user_verification' in body) {
      if (!['off', 'ask'].includes(body.user_verification)) return err(res, 400, 'invalid_field', 'Confirmation by the operating system: off or ask', 'user_verification');
      if (S.verifyPinned && body.user_verification !== 'ask') return err(res, 400, 'invalid_field', 'The administrator requires the confirmation by the operating system: it cannot be turned off', 'user_verification');
    }
    if ('approval_mode' in body && !['ask', 'allow_all'].includes(body.approval_mode)) return err(res, 400, 'invalid_field', 'Approval mode: ask or allow_all', 'approval_mode');
    if (body.approval_mode === 'allow_all' && body.allow_all_for && !['1h', '24h', '7d', 'forever'].includes(body.allow_all_for)) return err(res, 400, 'invalid_field', 'How long: 1h, 24h, 7d or forever', 'allow_all_for');
    const weakens =
      (strict() && body.user_verification === 'off') ||
      (S.settings.ask_on_first_use && body.ask_on_first_use === false) ||
      (S.settings.bind_host && body.bind_host === false) ||
      (body.approval_mode === 'allow_all' && S.settings.approval_mode !== 'allow_all') ||
      (body.update_policy === 'auto' && S.settings.update_policy !== 'auto') ||
      (typeof body.retention_days === 'number' && body.retention_days > S.settings.retention_days && body.retention_days > 7) ||
      (S.server && typeof body.server === 'string' && body.server.trim() !== S.server);
    if (weakens) {
      const refused = weakenRefusal();
      if (refused) return err(res, 403, refused.code, refused.message);
      if (!(await verifyGate(res, body))) return;
    }
    if ('language' in body && body.language !== 'auto' && !LANGUAGES.includes(body.language)) return err(res, 400, 'invalid_field', 'The language is auto or one of: ' + LANGUAGES.join(', '), 'language');
    S.server = next.server.trim();
    S.email = next.email.trim();
    if ('update_policy' in body && !['auto', 'notify', 'off'].includes(body.update_policy)) return err(res, 400, 'invalid_field', 'The update method is auto, notify or off', 'update_policy');
    let allowAllUntil = S.settings.allow_all_until ?? null;
    if (body.approval_mode === 'ask') allowAllUntil = null;
    if (body.approval_mode === 'allow_all') allowAllUntil = ALLOW_ALL_MS[body.allow_all_for] ? iso(Date.now() + ALLOW_ALL_MS[body.allow_all_for]) : null;
    S.settings = { retention_days: next.retention_days, ask_on_first_use: next.ask_on_first_use, bind_host: next.bind_host, idle_lock_minutes: next.idle_lock_minutes, update_policy: next.update_policy ?? 'notify', language: next.language ?? 'auto', approval_mode: next.approval_mode ?? 'ask', allow_all_until: allowAllUntil, user_verification: next.user_verification ?? 'off' };
    // an unattended mode that is switched on answers the requests that wait (the daemon's answer to the queue)
    if (body.approval_mode === 'allow_all') S.approvals = [];
    return send(res, 200, settingsOut());
  }
  if (seg[0] === 'update') {
    if (!S.capabilities?.updates) return err(res, 503, 'unavailable', 'Updates are not available in this build of the broker');
    const u = S.update;
    if (route === 'GET /api/update') return send(res, 200, updateView());
    if (route === 'POST /api/update/check') {
      if (u.job?.phase !== 'running') {
        startUpdateJob('check', u.checkMs, () => {
          if (u.checkFails) return { code: 'update_check_failed', message: 'Could not check for updates: the release server does not respond. Try again later' };
          Object.assign(u, u.onCheck ?? {}, { checkedAt: iso(Date.now()), error: null });
          return null;
        });
      }
      return send(res, 202, updateView());
    }
    if (route === 'POST /api/update/apply') {
      if (u.state !== 'available') return err(res, 409, 'no_update', 'There is no new version');
      if (strict() && S.windowOpenedByAgent) return err(res, 403, 'session_opened_by_agent', 'This window was opened by an agent, not by you: updating here is not allowed. Close the window and open it yourself');
      const v = updateView();
      if (v.blocked === 'approvals_pending') return err(res, 409, 'approvals_pending', v.blocked_text);
      if (v.blocked === 'consent_required' && body.allow_lock !== true) return err(res, 409, 'consent_required', v.blocked_text);
      if (u.job?.phase === 'running') return err(res, 409, 'update_busy', 'Another check or update is already running. Wait until it finishes');
      const from = S.version;
      const to = u.latest;
      const mine = S;
      startUpdateJob('apply', u.downloadMs, () => {
        if (u.downloadFails) return { code: 'update_download_failed', message: 'Could not download the update. Check your internet connection and try again' };
        u.state = 'applying';
        setTimeout(() => {
          if (S !== mine) return;
          const ok = u.applyOutcome === 'applied';
          if (ok) {
            S.version = to;
            if (body.allow_lock === true) { S.locked = true; S.lock_reason = 'not_unlocked'; }
          }
          Object.assign(u, { state: ok ? 'up_to_date' : 'available', error: null, forced: ok ? false : u.forced, lastApply: { at: iso(Date.now()), from, to, outcome: u.applyOutcome, detail: ok ? '' : 'The new version did not start.' }, canRollback: ok });
        }, u.applyMs);
        return null;
      });
      return send(res, 202, { result: 'started', update: updateView() });
    }
  }
  if (route === 'GET /api/decisions') return send(res, 200, { decisions: S.decisions });
  if (req.method === 'DELETE' && seg[0] === 'decisions' && seg[1]) {
    const i = S.decisions.findIndex((x) => x.id === seg[1]);
    if (i < 0) return err(res, 404, 'not_found', 'There is no such decision');
    S.decisions.splice(i, 1);
    return send(res, 200, { result: 'ok' });
  }
  if (route === 'GET /api/connections') return send(res, 200, { connections: [] });
  if (seg[0] === 'wrap') {
    if (!S.capabilities?.wrap) return err(res, 503, 'unavailable', 'Connecting agents is not available in this build of the broker');
    if (req.method === 'GET') return send(res, 200, { servers: wrapServers() });
    const w = wrapServers().find((x) => x.id === body.id);
    if (!w) return err(res, 404, 'not_found', 'There is no such entry');
    S.wrapped[w.id] = Boolean(body.enabled);
    return send(res, 200, { result: body.enabled ? 'wrapped' : 'unwrapped', message: `${w.label}: protection ${body.enabled ? 'turned on' : 'turned off'}. Restart the agent` });
  }
  if (seg[0] === 'clients') {
    if (!S.capabilities?.clients) return err(res, 503, 'unavailable', 'Connecting agents is not available in this build of the broker');
    if (req.method === 'GET' && !seg[1]) return send(res, 200, { clients: clientViews() });
    const view = clientViews().find((c) => c.id === seg[1]);
    if (!view) return err(res, 404, 'not_found', 'There is no such agent');
    if (req.method === 'POST' && seg[2] === 'connect') {
      if (view.state === 'not_installed') return err(res, 409, 'not_installed', `${view.name} was not found on this computer`);
      if (seg[1] === 'agent-hub') {
        if (view.state === 'connected') return send(res, 200, { result: 'already_connected', message: 'The broker is already in the Agent Hub connection list', client: view });
        return err(res, 409, 'manual_required', 'Agent Hub adds connections only after a person confirms them: copy the entry below');
      }
      const already = view.state === 'connected';
      S.connected[seg[1]] = true;
      return send(res, 200, { result: already ? 'already_connected' : 'connected', message: already ? `${view.name} is already connected` : `${view.name} connected. Restart the agent so that it sees the broker`, client: clientViews().find((c) => c.id === seg[1]) });
    }
    if (req.method === 'POST' && seg[2] === 'disconnect') {
      if (seg[1] === 'agent-hub') return err(res, 409, 'manual_required', 'The broker entry is removed in Agent Hub itself. The broker does not change settings of others');
      delete S.connected[seg[1]];
      return send(res, 200, { result: 'disconnected', message: `${view.name} disconnected`, client: clientViews().find((c) => c.id === seg[1]) });
    }
  }
  return err(res, 404, 'not_found', 'Not found');
}

function weakenRefusal() {
  if (strict() && S.windowOpenedByAgent) return { code: 'session_opened_by_agent', message: 'This window was opened by an agent, not by you: such changes are turned off here. Close the window and open it yourself: Start menu → "Vaultwarden MCP Broker"' };
  return null;
}

// The verification of the person (docs/user-verification.md). Returns true when the request may go on; otherwise the answer is sent.
async function verifyGate(res, body) {
  if (!strict()) return true;
  const mode = S.verifyHow ?? 'system';
  if (mode === 'unavailable') {
    err(res, 503, 'verification_unavailable', 'This needs your confirmation on the screen of this computer, and the broker cannot show one here: the computer has no screen, or the broker does not run in your session.');
    return false;
  }
  if (mode === 'system') {
    if (S.verifyDelayMs) await sleep(S.verifyDelayMs);
    if (S.verifyOutcome === 'denied') return err(res, 403, 'verification_denied', 'The confirmation was declined. Nothing was changed.'), false;
    if (S.verifyOutcome === 'timeout') return err(res, 504, 'verification_timeout', 'Nobody confirmed in time. Nothing was changed.'), false;
    return true;
  }
  const proof = body?.verify;
  const refuse = (status, code, message, extra = {}) => {
    send(res, status, { error: { code, message, verify: extra } });
    return false;
  };
  if (!proof) {
    S.challenge = { id: `ch${seq++}`, code: CONFIRM_CODE, tries: 0 };
    return refuse(409, 'verification_required', 'Confirm on this computer: a dialog with a code is open on its screen. Type the code here.', { id: S.challenge.id, mode: 'challenge' });
  }
  const c = S.challenge;
  if (!c || proof.id !== c.id) return refuse(409, 'verification_expired', 'The confirmation has expired or was used. Start the action again.');
  if (String(proof.code).replace(/\s+/g, '') !== c.code) {
    c.tries += 1;
    if (c.tries >= 3) {
      S.challenge = null;
      return refuse(409, 'verification_expired', 'The confirmation has expired or was used. Start the action again.');
    }
    return refuse(409, 'invalid_verification_code', `The code is wrong. Tries left: ${3 - c.tries}.`, { id: c.id, mode: 'challenge', left: 3 - c.tries });
  }
  S.challenge = null;
  return true;
}

function unlock(res, b) {
  if (b.password) {
    const server = b.server || S.server;
    const email = b.email || S.email;
    if (S.server && b.server && b.server.trim().replace(/\/+$/, '').toLowerCase() !== S.server.replace(/\/+$/, '').toLowerCase()) {
      if (strict() && S.windowOpenedByAgent) return err(res, 403, 'session_opened_by_agent', 'This window was opened by an agent, not by you: changing the server address is turned off in it');
      if (!b.confirm_server_change) return err(res, 409, 'confirmation_required', `The vault password will be sent to "${b.server.trim()}", and the saved server address is "${S.server}". Confirm the change of address`, 'server');
    }
    if (!server.startsWith('https://') && !/^http:\/\/(localhost|127\.0\.0\.1)/.test(server)) return err(res, 400, 'invalid_field', 'The server address must start with https://', 'server');
    if (!EMAIL.test(email)) return err(res, 400, 'invalid_field', 'The email address is not valid', 'email');
    const days = b.retention_days ?? S.settings.retention_days;
    if (!S.policy.choices.includes(days)) return err(res, 400, 'invalid_field', `The retention period is at most ${S.policy.max_retention_days} days (an administrator limit)`, 'retention_days');
    if (b.password !== S.password) return err(res, 422, 'invalid_credentials', 'The vault password or the verification code is wrong');
    S.server = server;
    S.email = email;
    if (!S.twofactor) return send(res, 200, finishUnlock(days));
    S.pending = { days, attempt: 1 };
    if (!b.twofactor) return send(res, 200, { result: 'twofactor_required', providers: S.twofactor.providers, attempt: 1, retry: false, message: 'Enter the verification code' });
  }
  if (!S.pending) return err(res, 409, 'no_pending_unlock', 'The sign-in was not started or has expired. Enter the vault password again');
  if (!b.twofactor) return err(res, 400, 'invalid_field', 'Enter the vault password', 'password');
  if (!['authenticator', 'email'].includes(b.twofactor.provider)) return err(res, 400, 'invalid_field', 'The verification method is authenticator or email', 'twofactor.provider');
  if (!S.twofactor.providers.includes(b.twofactor.provider)) return err(res, 400, 'invalid_field', 'This verification method is not turned on for the account', 'twofactor');
  if (b.twofactor.code === S.twofactor.code) return send(res, 200, finishUnlock(S.pending.days));
  S.pending.attempt += 1;
  if (S.pending.attempt > 3) {
    S.pending = null;
    return err(res, 422, 'invalid_credentials', 'The vault password or the verification code is wrong');
  }
  return send(res, 200, { result: 'twofactor_required', providers: S.twofactor.providers, attempt: S.pending.attempt, retry: true, message: 'The code did not match. Enter the code again' });
}

async function control(req, res, u, body) {
  if (u.pathname === '/__mock/reset') {
    reset(body ?? {});
    return send(res, 200, { result: 'ok' });
  }
  if (u.pathname === '/__mock/approval') {
    const now = Date.now();
    const a = { id: `ap${seq++}`, client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', action: 'http_request', fields: ['password'], ...body, createdMs: now, expiresMs: now + (body?.timeoutSec ?? S.approvalTimeoutSec) * 1000 };
    S.approvals.push(a);
    return send(res, 200, { id: a.id });
  }
  if (u.pathname === '/__mock/token') {
    // a fresh one-time sign-in link without resetting the state (to reload the window and keep the saved settings)
    tokenUsed = false;
    S.expired = false;
    return send(res, 200, { result: 'ok' });
  }
  if (u.pathname === '/__mock/expire') {
    S.expired = true;
    return send(res, 200, { result: 'ok' });
  }
  if (u.pathname === '/__mock/state') return send(res, 200, { calls: S.calls, emailSent: S.emailSent, approvals: S.approvals.length, locked: S.locked, settings: S.settings, decisions: S.decisions, challenge: S.challenge });
  if (u.pathname === '/__mock/set') {
    Object.assign(S, body);
    return send(res, 200, { result: 'ok' });
  }
  return err(res, 404, 'not_found', 'Not found');
}

export function start(port = PORT) {
  const server = http.createServer(async (req, res) => {
    const u = new URL(req.url ?? '/', 'http://localhost');
    try {
      if (u.pathname.startsWith('/__mock/')) return await control(req, res, u, await readBody(req));
      if (u.pathname.startsWith('/api/')) return await api(req, res, u, ['GET', 'DELETE'].includes(req.method ?? '') ? {} : await readBody(req));
      return serveStatic(req, res, u.pathname);
    } catch (e) {
      console.warn('mock error', e);
      res.statusCode = 500;
      res.end();
    }
  });
  return new Promise((resolve) => server.listen(port, '127.0.0.1', () => resolve(server)));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  start().then(() => console.warn(`mock daemon: http://127.0.0.1:${PORT}/#token=${GOOD_TOKEN}  (password ${PASSWORD}, 2FA code ${CODE})`));
}
