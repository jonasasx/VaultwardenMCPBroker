import { afterEach, describe, expect, it } from 'vitest';
import { chooseLocale } from '@/i18n/runtime';
import {
  agentTrustNote,
  approvalSentence,
  approvalWhat,
  describeEvent,
  endOfLocalDayMs,
  formatCountdown,
  formatDate,
  formatDateTime,
  formatStamp,
  formatTime,
  hostMismatchText,
  isLockedRefusal,
  lastUsed,
  OUTCOMES,
  outcomeLabel,
  splitRef,
  startOfLocalDayUtc,
} from './format';

describe('dates', () => {
  it('"19 December 2026" with the day first, no leading zero', () => {
    expect(formatDate(new Date(2026, 11, 19, 10, 15))).toBe('19 December 2026');
    expect(formatDate(new Date(2026, 10, 7))).toBe('7 November 2026');
    expect(formatDate('not a date')).toBe('');
  });
  it('the time is a 24-hour clock', () => {
    expect(formatTime(new Date(2026, 11, 12, 18, 5))).toBe('18:05');
    expect(formatTime(new Date(2026, 11, 12, 18, 5, 9), true)).toBe('18:05:09');
    expect(formatTime(new Date(2026, 11, 12, 0, 5))).toBe('00:05');
    expect(formatDateTime(new Date(2026, 11, 19, 18, 10).toISOString())).toBe('19 December 2026, 18:10');
  });
  it('the stamp for the table', () => {
    expect(formatStamp(new Date(2026, 11, 12, 18, 10, 9).toISOString())).toBe('12 Dec, 18:10:09');
  });
  it('countdown', () => {
    expect(formatCountdown(97)).toBe('1:37');
    expect(formatCountdown(5.9)).toBe('0:05');
    expect(formatCountdown(-3)).toBe('0:00');
  });
  it('day bounds for the log filter', () => {
    const since = startOfLocalDayUtc('2026-12-12');
    expect(since).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00Z$/);
    expect(new Date(since as string).getTime()).toBe(new Date(2026, 11, 12).getTime());
    expect(endOfLocalDayMs('2026-12-12')).toBe(new Date(2026, 11, 12, 23, 59, 59, 999).getTime());
    expect(startOfLocalDayUtc('12.12.2026')).toBeUndefined();
  });
});

describe('dates in other languages', () => {
  afterEach(async () => {
    await chooseLocale(null);
  });

  it('Russian: the month is a word in the genitive, no year mark, the 24-hour clock', async () => {
    await chooseLocale('ru');
    expect(formatDate(new Date(2026, 11, 19, 10, 15))).toBe('19 декабря 2026');
    expect(formatTime(new Date(2026, 11, 12, 18, 5))).toBe('18:05');
    expect(formatDateTime(new Date(2026, 11, 19, 18, 10).toISOString())).toBe('19 декабря 2026, 18:10');
  });
  it('Japanese: the order of the language, the 24-hour clock', async () => {
    await chooseLocale('ja');
    expect(formatDate(new Date(2026, 11, 19))).toBe('2026年12月19日');
    expect(formatTime(new Date(2026, 11, 19, 18, 5))).toBe('18:05');
  });
});

describe('agent request', () => {
  it('the title: the agent asks to do something with your password (U-05)', () => {
    const base = { client: 'claude-code', item: 'Tracker PAT', scope: '', fields: ['password'] };
    expect(approvalSentence({ ...base, action: 'http_request', host: 'tracker.example.test' })).toEqual({
      agent: 'Claude Code',
      rest: 'asks to send a request to tracker.example.test with your password "Tracker PAT"',
    });
    expect(approvalSentence({ ...base, action: 'http_request' }).rest).toBe('asks to send a request to a site with your password "Tracker PAT"');
    expect(approvalSentence({ ...base, action: 'exec' }).rest).toBe('asks to run a command with your password "Tracker PAT"');
    expect(approvalSentence({ ...base, action: 'write_file' }).rest).toBe('asks to write a file with your password "Tracker PAT"');
    expect(approvalSentence({ ...base, action: 'mcp_tool', scope: 'mcp:search' }).rest).toBe('asks to call the tool "search" with your password "Tracker PAT"');
  });
  it('an agent without a name is called by the one the daemon found', () => {
    const base = { item: 'X', action: 'exec', scope: 'exec' };
    expect(approvalSentence({ ...base, client: 'unknown', agent: 'codex' }).agent).toBe('Codex');
    expect(approvalSentence({ ...base, client: 'my-script', agent: 'codex' }).agent).toBe('my-script');
    expect(approvalSentence({ ...base, client: 'unknown', agent: 'unknown' }).agent).toBe('Unknown agent');
    expect(approvalSentence({ ...base, client: 'unknown', agent: null }).agent).toBe('Unknown agent');
    expect(approvalSentence({ ...base, client: 'claude-code', agent: null }).agent).toBe('Claude Code');
  });
  it('the agent name is self-declared: a note when the daemon did not confirm it or found another (U-04)', () => {
    expect(agentTrustNote({ client: 'claude-code', agent: 'claude-code' })).toBeNull();
    expect(agentTrustNote({ client: 'claude-code', agent: 'claude' })).toBeNull();
    expect(agentTrustNote({ client: 'unknown', agent: 'codex' })).toBeNull();
    expect(agentTrustNote({ client: 'claude-code', agent: null })).toMatchObject({
      kind: 'unverified',
      text: expect.stringContaining('The agent called itself "Claude Code", but the broker could not verify this'),
    });
    expect(agentTrustNote({ client: 'unknown', agent: null })?.kind).toBe('unverified');
    expect(agentTrustNote({ client: 'my-script', agent: 'codex' })).toMatchObject({ kind: 'mismatch', text: expect.stringContaining('the broker found "Codex" running') });
  });
  it('Agent Hub starts the broker for the sessions of other agents: not a mismatch', () => {
    const base = { item: 'X', action: 'exec', scope: 'exec' };
    expect(approvalSentence({ ...base, client: 'claude-code', agent: 'agent-hub' }).agent).toBe('Claude Code (via Agent Hub)');
    expect(approvalSentence({ ...base, client: 'codex', agent: 'agent-hub' }).agent).toBe('Codex (via Agent Hub)');
    expect(agentTrustNote({ client: 'claude-code', agent: 'agent-hub' })).toBeNull();
    expect(agentTrustNote({ client: 'qwen-code', agent: 'agent-hub' })).toBeNull();
    expect(approvalSentence({ ...base, client: 'agent-hub-validator', agent: 'agent-hub' }).agent).toBe('Agent Hub');
    expect(approvalSentence({ ...base, client: 'unknown', agent: 'agent-hub' }).agent).toBe('Agent Hub');
    expect(agentTrustNote({ client: 'agent-hub-validator', agent: 'agent-hub' })).toBeNull();
    // a foreign name under Agent Hub, and Agent Hub in place of another agent, stay suspicious
    expect(agentTrustNote({ client: 'my-script', agent: 'agent-hub' })).toMatchObject({ kind: 'mismatch', text: expect.stringContaining('the broker found "Agent Hub" running') });
    expect(agentTrustNote({ client: 'claude-code', agent: 'codex' })?.kind).toBe('mismatch');
    expect(approvalSentence({ ...base, client: 'claude-code', agent: 'codex' }).agent).toBe('Claude Code');
    expect(agentTrustNote({ client: 'agent-hub-validator', agent: null })?.kind).toBe('unverified');
  });
  it('an address mismatch names the request address and the item addresses (U-06)', () => {
    expect(hostMismatchText({ host: 'evil.example', record_hosts: ['tracker.example.test'] })).toContain('does not match the item address: tracker.example.test');
    expect(hostMismatchText({ host: 'evil.example', record_hosts: [] })).toContain('does not match the item address.');
  });
  it('"What exactly": the request, the command, the file and the start of the content', () => {
    const a = { id: '1', client: 'c', agent: null, item: 'i', fields: [], scope: '', created: '', expires_at: '', seconds_left: 1 };
    expect(approvalWhat({ ...a, action: 'http_request', host: 'tracker.example.test', method: 'DELETE', path: '/rest/{{vw:x}}' })).toEqual([
      { label: 'Request', text: 'DELETE tracker.example.test/rest/{{vw:x}}', mono: true },
    ]);
    expect(approvalWhat({ ...a, action: 'exec', command_preview: 'curl -H "X: {{vw:t}}" https://x' })[0]).toMatchObject({ label: 'Command', mono: true });
    expect(approvalWhat({ ...a, action: 'write_file', file_path: 'C:/p/.env', template_preview: 'TOKEN={{vw:t}}' }).map((w) => w.label)).toEqual(['File', 'Start of the content']);
    expect(approvalWhat({ ...a, action: 'exec' })).toEqual([]);
  });
});

describe('log', () => {
  it('a network request', () => {
    const v = describeEvent({
      t: '2026-12-12T18:10:09Z',
      tool: 'http_request',
      client: 'claude-code',
      agent: 'claude-code',
      method: 'GET',
      host: 'tracker.example.test',
      path: '/api/v1/myself',
      placeholders: ['Tracker example:password'],
      decision: 'uri_match',
      status: 'ok',
    });
    expect(v).toMatchObject({
      agent: 'Claude Code',
      record: 'Tracker example (password)',
      address: 'tracker.example.test/api/v1/myself',
      action: 'Network request (GET)',
      result: 'Completed',
      tone: 'success',
      detail: 'address matched the item',
    });
  });
  it('a refusal and a timeout', () => {
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'codex', decision: 'deny', status: 'denied', error: 'denied host' })).toMatchObject({
      result: 'Denied',
      tone: 'destructive',
    });
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'approval', client: 'codex', decision: 'timeout', status: 'timeout', note: 'exec' })).toMatchObject({
      result: 'The user did not respond',
      tone: 'warning',
      outcome: 'timeout',
      address: 'running commands',
    });
  });
  it('broker events: the agent is "Broker", the action is plain words', () => {
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note: 'unlock retention_days=7', status: 'ok' })).toMatchObject({
      agent: 'Broker',
      action: 'Vault unlocked',
    });
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note: 'lock' }).action).toBe('Vault locked');
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'daemon', note: 'start' }).action).toBe('Broker started');
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'custom_tool' }).action).toBe('Call of "custom_tool"');
  });
  it('technical details of an error are not shown', () => {
    const v = describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'exec', client: 'codex', status: 'error', error: 'spawn ENOENT: C:\\secret\\path' });
    expect(JSON.stringify(v)).not.toContain('ENOENT');
    expect(v.result).toBe('Error');
  });
  it('a call that names an item only for its address shows the item without a field', () => {
    const v = describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'http_request', client: 'codex', method: 'GET', host: 'metabase.corp.example', path: '/api/card/254', destination_item: 'Metabase (prod)', decision: 'uri_match', status: 'ok' });
    expect(v.record).toBe('Metabase (prod)');
    expect(v.haystack).toContain('metabase (prod)');
  });
  it('an item with a colon in its name', () => {
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'exec', client: 'codex', placeholders: ['a:b:token'] }).record).toBe('a:b (field "token")');
  });
  it('the log reads in Russian when the language is Russian', async () => {
    await chooseLocale('ru');
    try {
      expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note: 'lock' })).toMatchObject({ agent: 'Брокер', action: 'Хранилище заблокировано', result: 'Выполнено' });
      expect(outcomeLabel('locked')).toBe('Хранилище было заблокировано');
    } finally {
      await chooseLocale(null);
    }
  });
});

describe('log: refused lookups in words', () => {
  const base = { t: '2026-12-12T18:10:09Z', tool: 'exec', client: 'claude-code', status: 'error' };
  it('an item that was not found names the closest items', () => {
    const v = describeEvent({ ...base, error: 'secret item_not_found', code: 'item_not_found', ref: 'ivolynkin sudo (Hetzner…:password', options: ['ivolynkin sudo (Hetzner/corp servers)'], hint: 'Closest items: ...' });
    expect(v.detail).toBe('Item not found: "ivolynkin sudo (Hetzner…"; closest: ivolynkin sudo (Hetzner/corp servers)');
    expect(v.outcome).toBe('error');
    expect(v.record).toBe('ivolynkin sudo (Hetzner… (password)');
    expect(v.haystack).toContain('closest');
  });
  it('without a close name, a wrong field, an empty one, ambiguity and an address', () => {
    expect(describeEvent({ ...base, code: 'item_not_found', ref: 'zzz:password' }).detail).toBe('Item not found: "zzz"');
    expect(describeEvent({ ...base, code: 'field_not_found', ref: 'Git:tokn', options: ['username', 'password'] }).detail).toBe('No field "tokn" in "Git"; it has: username, password');
    expect(describeEvent({ ...base, code: 'field_empty', ref: 'Git:key' }).detail).toBe('The field "key" of "Git" is empty');
    expect(describeEvent({ ...base, code: 'item_ambiguous', ref: 'Git:password', options: ['Git', 'Git'] }).detail).toBe('Several items are named "Git": Git, Git');
    const h = describeEvent({ ...base, tool: 'http_request', status: 'denied', decision: 'deny', code: 'host_not_allowed', ref: 'Git', options: ['https://git.example.test'] });
    expect(h.detail).toBe('Address not allowed for "Git"; it allows: https://git.example.test');
    expect(h.outcome).toBe('denied');
  });
  it('the id form keeps its colon in the item', () => {
    const id = '1f6b009f-aaaa-4bbb-8ccc-000000000001';
    expect(splitRef(`id:${id}:totp`)).toEqual({ item: `id:${id}`, field: 'totp' });
    expect(splitRef('Git:field:API key')).toEqual({ item: 'Git', field: 'field:API key' });
    expect(splitRef('Git')).toEqual({ item: 'Git', field: '' });
  });
  it('a search shows its query, a lock refusal is recognised by its code or its old text', () => {
    expect(describeEvent({ t: base.t, tool: 'find_items', client: 'codex', status: 'ok', query: 'tracker', note: '2 of 2' })).toMatchObject({ action: 'Item search', detail: 'Searched for "tracker"' });
    expect(describeEvent({ t: base.t, tool: 'find_items', client: 'codex', status: 'ok' }).detail).toBe('Listed the items');
    expect(isLockedRefusal({ ...base, code: 'vault_locked' })).toBe(true);
    expect(isLockedRefusal({ ...base, error: 'secret vault_locked' })).toBe(true);
    expect(isLockedRefusal({ ...base, error: 'secret locked' })).toBe(true);
  });
  it('is worded in the language of the window', async () => {
    await chooseLocale('ru');
    try {
      expect(describeEvent({ ...base, code: 'item_not_found', ref: 'x:password', options: ['y'] }).detail).toMatch(/y/);
      expect(describeEvent({ ...base, code: 'item_not_found', ref: 'x:password', options: ['y'] }).detail).not.toMatch(/^Item not found/);
    } finally {
      await chooseLocale(null);
    }
  });
});

describe('log: result, site status, search, lock', () => {
  it('a refusal because the vault is locked: the agent stopped', () => {
    const e = { t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'claude-code', status: 'error', error: 'secret locked', ref: 'Tracker PAT:password' };
    expect(isLockedRefusal(e)).toBe(true);
    expect(describeEvent(e)).toMatchObject({ outcome: 'locked', result: 'The vault was locked', tone: 'warning', record: 'Tracker PAT (password)' });
  });
  it('the status of the site answer and the search line', () => {
    const v = describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/x', placeholders: ['Tracker PAT:password'], decision: 'uri_match', status: 'ok', http_status: 404 });
    expect(v.httpStatus).toBe(404);
    expect(v.outcome).toBe('ok');
    expect(v.haystack).toContain('tracker.example.test/x');
    expect(v.haystack).toContain('404');
    expect(v.haystack).toBe(v.haystack.toLowerCase());
  });
  it('a refusal and an error differ for the filter', () => {
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'exec', decision: 'deny', status: 'denied' }).outcome).toBe('denied');
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'exec', status: 'error', error: 'x' }).outcome).toBe('error');
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'daemon', note: 'start' }).outcome).toBe('info');
  });
  it('the outcome labels', () => {
    expect(OUTCOMES.map(outcomeLabel)).toEqual(['Completed', 'Denied', 'Error', 'The user did not respond', 'The vault was locked', 'Service events']);
  });
});

describe('permissions: the last use (U-29)', () => {
  const d = { id: 'a', client: 'claude-code', item: 'Tracker PAT', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-01T10:00:00Z' };
  const ev = (t: string, over: Record<string, unknown> = {}) => ({ t, tool: 'http_request', client: 'claude-code', host: 'tracker.example.test', placeholders: ['Tracker PAT:password'], decision: 'allow_always_stored', ...over });
  it('takes the latest event of the same agent, item and address', () => {
    const events = [ev('2026-12-10T10:00:00Z'), ev('2026-12-11T10:00:00Z'), ev('2026-12-12T10:00:00Z', { client: 'codex' }), ev('2026-12-12T11:00:00Z', { host: 'other.ru' }), ev('2026-12-12T12:00:00Z', { decision: 'allow_once' })];
    expect(lastUsed(d, events)).toBe('2026-12-11T10:00:00Z');
  });
  it('no events: null; commands are matched by the tool', () => {
    expect(lastUsed(d, [])).toBeNull();
    const x = { ...d, scope: 'exec' };
    expect(lastUsed(x, [ev('2026-12-11T10:00:00Z', { tool: 'exec', host: undefined })])).toBe('2026-12-11T10:00:00Z');
  });
});

describe('log: one glossary', () => {
  it('the vault events do not use "key" or "master password"', () => {
    for (const note of ['unlock retention_days=7', 'lock', 'expired', 'auth_failed', 'idle_lock', 'tampered', 'restored', 'restore_timeout', 'retention days=3', 'save_failed']) {
      const v = describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note, status: 'ok' });
      expect(v.action, note).not.toMatch(/(^|[^a-z])key\b|master/i);
    }
  });
});
