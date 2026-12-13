import { describe, expect, it } from 'vitest';
import { agentTrustNote, approvalSentence, approvalWhat, describeEvent, endOfLocalDayMs, formatCountdown, formatDate, formatStamp, hostMismatchText, isLockedRefusal, lastUsed, startOfLocalDayUtc } from './format';

describe('даты', () => {
  it('«19 декабря 2026» без «г.», день двумя цифрами', () => {
    expect(formatDate(new Date(2026, 11, 19, 10, 15))).toBe('19 декабря 2026');
    expect(formatDate(new Date(2026, 10, 7))).toBe('07 ноября 2026');
    expect(formatDate('не дата')).toBe('');
  });
  it('метка времени для таблицы', () => {
    expect(formatStamp(new Date(2026, 11, 12, 18, 10, 9).toISOString())).toBe('12 дек, 18:10:09');
  });
  it('обратный отсчёт', () => {
    expect(formatCountdown(97)).toBe('1:37');
    expect(formatCountdown(5.9)).toBe('0:05');
    expect(formatCountdown(-3)).toBe('0:00');
  });
  it('границы суток для фильтра журнала', () => {
    const since = startOfLocalDayUtc('2026-12-12');
    expect(since).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00Z$/);
    expect(new Date(since as string).getTime()).toBe(new Date(2026, 11, 12).getTime());
    expect(endOfLocalDayMs('2026-12-12')).toBe(new Date(2026, 11, 12, 23, 59, 59, 999).getTime());
    expect(startOfLocalDayUtc('12.12.2026')).toBeUndefined();
  });
});

describe('запрос агента', () => {
  it('заголовок: агент просит сделать что-то с вашим паролем (U-05)', () => {
    const base = { client: 'claude-code', item: 'Tracker PAT', scope: '', fields: ['password'] };
    expect(approvalSentence({ ...base, action: 'http_request', host: 'tracker.example.test' })).toEqual({
      agent: 'Claude Code',
      rest: 'просит отправить запрос на tracker.example.test с вашим паролем «Tracker PAT»',
    });
    expect(approvalSentence({ ...base, action: 'exec' }).rest).toBe('просит запустить команду с вашим паролем «Tracker PAT»');
    expect(approvalSentence({ ...base, action: 'write_file' }).rest).toBe('просит записать файл с вашим паролем «Tracker PAT»');
    expect(approvalSentence({ ...base, action: 'mcp_tool', scope: 'mcp:search' }).rest).toBe('просит вызвать инструмент «search» с вашим паролем «Tracker PAT»');
  });
  it('безымянный агент называется по найденному демоном', () => {
    const base = { item: 'X', action: 'exec', scope: 'exec' };
    expect(approvalSentence({ ...base, client: 'unknown', agent: 'codex' }).agent).toBe('Codex');
    expect(approvalSentence({ ...base, client: 'my-script', agent: 'codex' }).agent).toBe('my-script');
    expect(approvalSentence({ ...base, client: 'unknown', agent: 'unknown' }).agent).toBe('Неизвестный агент');
    expect(approvalSentence({ ...base, client: 'unknown', agent: null }).agent).toBe('Неизвестный агент');
    expect(approvalSentence({ ...base, client: 'claude-code', agent: null }).agent).toBe('Claude Code');
  });
  it('имя агента самозаявленное: плашка, когда демон не подтвердил или нашёл другого (U-04)', () => {
    expect(agentTrustNote({ client: 'claude-code', agent: 'claude-code' })).toBeNull();
    expect(agentTrustNote({ client: 'claude-code', agent: 'claude' })).toBeNull();
    expect(agentTrustNote({ client: 'unknown', agent: 'codex' })).toBeNull();
    expect(agentTrustNote({ client: 'claude-code', agent: null })).toMatchObject({
      kind: 'unverified',
      text: expect.stringContaining('Агент назвался «Claude Code», но брокер не смог это проверить'),
    });
    expect(agentTrustNote({ client: 'unknown', agent: null })?.kind).toBe('unverified');
    expect(agentTrustNote({ client: 'my-script', agent: 'codex' })).toMatchObject({ kind: 'mismatch', text: expect.stringContaining('нашёл запущенным «Codex»') });
  });
  it('Agent Hub: он запускает брокера для сессий других агентов, это не несовпадение', () => {
    const base = { item: 'X', action: 'exec', scope: 'exec' };
    // Claude Code, Codex, Qwen Code под Agent Hub: называем обоих, плашки нет
    expect(approvalSentence({ ...base, client: 'claude-code', agent: 'agent-hub' }).agent).toBe('Claude Code (через Agent Hub)');
    expect(approvalSentence({ ...base, client: 'codex', agent: 'agent-hub' }).agent).toBe('Codex (через Agent Hub)');
    expect(agentTrustNote({ client: 'claude-code', agent: 'agent-hub' })).toBeNull();
    expect(agentTrustNote({ client: 'qwen-code', agent: 'agent-hub' })).toBeNull();
    // сам Agent Hub (проверка записи, безымянный запуск)
    expect(approvalSentence({ ...base, client: 'agent-hub-validator', agent: 'agent-hub' }).agent).toBe('Agent Hub');
    expect(approvalSentence({ ...base, client: 'unknown', agent: 'agent-hub' }).agent).toBe('Agent Hub');
    expect(agentTrustNote({ client: 'agent-hub-validator', agent: 'agent-hub' })).toBeNull();
    // чужое имя под Agent Hub и Agent Hub вместо другого агента остаются подозрительными
    expect(agentTrustNote({ client: 'my-script', agent: 'agent-hub' })).toMatchObject({ kind: 'mismatch', text: expect.stringContaining('нашёл запущенным «Agent Hub»') });
    expect(agentTrustNote({ client: 'claude-code', agent: 'codex' })?.kind).toBe('mismatch');
    expect(approvalSentence({ ...base, client: 'claude-code', agent: 'codex' }).agent).toBe('Claude Code');
    // без подтверждения демоном — по-прежнему «не смог проверить»
    expect(agentTrustNote({ client: 'agent-hub-validator', agent: null })?.kind).toBe('unverified');
  });
  it('несовпадение адреса: называет адрес запроса и адреса записи (U-06)', () => {
    expect(hostMismatchText({ host: 'evil.example', record_hosts: ['tracker.example.test'] })).toContain('не совпадает с адресом записи: tracker.example.test');
    expect(hostMismatchText({ host: 'evil.example', record_hosts: [] })).toContain('не совпадает с адресом записи.');
  });
  it('«Что именно»: запрос, команда, файл и начало содержимого', () => {
    const a = { id: '1', client: 'c', agent: null, item: 'i', fields: [], scope: '', created: '', expires_at: '', seconds_left: 1 };
    expect(approvalWhat({ ...a, action: 'http_request', host: 'tracker.example.test', method: 'DELETE', path: '/rest/{{vw:x}}' })).toEqual([
      { label: 'Запрос', text: 'DELETE tracker.example.test/rest/{{vw:x}}', mono: true },
    ]);
    expect(approvalWhat({ ...a, action: 'exec', command_preview: 'curl -H "X: {{vw:t}}" https://x' })[0]).toMatchObject({ label: 'Команда', mono: true });
    expect(approvalWhat({ ...a, action: 'write_file', file_path: 'C:/p/.env', template_preview: 'TOKEN={{vw:t}}' }).map((w) => w.label)).toEqual(['Файл', 'Начало содержимого']);
    expect(approvalWhat({ ...a, action: 'exec' })).toEqual([]);
  });
});

describe('журнал', () => {
  it('сетевой запрос', () => {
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
      record: 'Tracker example (пароль)',
      address: 'tracker.example.test/api/v1/myself',
      action: 'Запрос по сети (GET)',
      result: 'Выполнено',
      tone: 'success',
      detail: 'адрес совпал с записью',
    });
  });
  it('отказ и время вышло', () => {
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'codex', decision: 'deny', status: 'denied', error: 'denied host' })).toMatchObject({
      result: 'Отказано',
      tone: 'destructive',
    });
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'approval', client: 'codex', decision: 'timeout', status: 'timeout', note: 'exec' })).toMatchObject({
      result: 'Пользователь не ответил',
      tone: 'warning',
      outcome: 'timeout',
      address: 'запуск команд',
    });
  });
  it('события брокера: агент «Брокер», действие по-русски', () => {
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note: 'unlock retention_days=7', status: 'ok' })).toMatchObject({
      agent: 'Брокер',
      action: 'Хранилище разблокировано',
    });
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note: 'lock' }).action).toBe('Хранилище заблокировано');
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'daemon', note: 'start' }).action).toBe('Брокер запущен');
  });
  it('технические детали ошибки не показываются', () => {
    const v = describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'exec', client: 'codex', status: 'error', error: 'spawn ENOENT: C:\\secret\\path' });
    expect(JSON.stringify(v)).not.toContain('ENOENT');
    expect(v.result).toBe('Ошибка');
  });
  it('запись с двоеточием в имени', () => {
    expect(describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'exec', client: 'codex', placeholders: ['a:b:token'] }).record).toBe('a:b (поле «token»)');
  });
});

describe('журнал: результат, статус сайта, поиск, блокировка', () => {
  it('отказ из-за заблокированного хранилища: агент остановился', () => {
    const e = { t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'claude-code', status: 'error', error: 'secret locked', ref: 'Tracker PAT:password' };
    expect(isLockedRefusal(e)).toBe(true);
    expect(describeEvent(e)).toMatchObject({ outcome: 'locked', result: 'Хранилище было заблокировано', tone: 'warning', record: 'Tracker PAT (пароль)' });
  });
  it('статус ответа сайта и строка для поиска', () => {
    const v = describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/x', placeholders: ['Tracker PAT:password'], decision: 'uri_match', status: 'ok', http_status: 404 });
    expect(v.httpStatus).toBe(404);
    expect(v.outcome).toBe('ok');
    expect(v.haystack).toContain('tracker.example.test/x');
    expect(v.haystack).toContain('404');
    expect(v.haystack).toBe(v.haystack.toLowerCase());
  });
  it('отказ и ошибка различаются для фильтра', () => {
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'exec', decision: 'deny', status: 'denied' }).outcome).toBe('denied');
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'exec', status: 'error', error: 'x' }).outcome).toBe('error');
    expect(describeEvent({ t: '2026-12-12T18:10:09Z', tool: 'daemon', note: 'start' }).outcome).toBe('info');
  });
});

describe('разрешения: последнее использование (U-29)', () => {
  const d = { id: 'a', client: 'claude-code', item: 'Tracker PAT', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-01T10:00:00Z' };
  const ev = (t: string, over: Record<string, unknown> = {}) => ({ t, tool: 'http_request', client: 'claude-code', host: 'tracker.example.test', placeholders: ['Tracker PAT:password'], decision: 'allow_always_stored', ...over });
  it('берёт самое позднее событие того же агента, записи и адреса', () => {
    const events = [ev('2026-12-10T10:00:00Z'), ev('2026-12-11T10:00:00Z'), ev('2026-12-12T10:00:00Z', { client: 'codex' }), ev('2026-12-12T11:00:00Z', { host: 'other.ru' }), ev('2026-12-12T12:00:00Z', { decision: 'allow_once' })];
    expect(lastUsed(d, events)).toBe('2026-12-11T10:00:00Z');
  });
  it('нет событий: null; команды сверяются по инструменту', () => {
    expect(lastUsed(d, [])).toBeNull();
    const x = { ...d, scope: 'exec' };
    expect(lastUsed(x, [ev('2026-12-11T10:00:00Z', { tool: 'exec', host: undefined })])).toBe('2026-12-11T10:00:00Z');
  });
});

describe('журнал: единый словарь', () => {
  it('события хранилища не используют «ключ» и «мастер-пароль»', () => {
    for (const note of ['unlock retention_days=7', 'lock', 'expired', 'auth_failed', 'idle_lock', 'tampered', 'restored', 'restore_timeout', 'retention days=3', 'save_failed']) {
      const v = describeEvent({ t: '2026-12-12T09:00:00Z', tool: 'vault', note, status: 'ok' });
      expect(v.action, note).not.toMatch(/(^|[^а-яё])ключ|мастер/i);
    }
  });
});
