import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { chooseLocale, tText } from '@/i18n/runtime';
import { ApiError, api } from '@/lib/api';
import { filterRows, presetRange, toCsv, type Row } from '@/pages/JournalPage';
import { describeEvent } from '@/lib/format';
import { lockedRefusals } from '@/lib/locked';
import { loadPrefs, savePrefs } from '@/lib/notify';
import { needsSupport, supportDetails } from '@/lib/support';
import { RadioGroup } from './RadioGroup';
import { requestsWord } from './GlobalBanners';
import { RiskDialog, spacedCode } from './RiskDialog';

function Radios() {
  const [v, setV] = useState<'authenticator' | 'email'>('authenticator');
  return (
    <RadioGroup
      ariaLabel="Confirmation method"
      value={v}
      onChange={setV}
      options={[
        { value: 'authenticator', label: 'Authenticator app' },
        { value: 'email', label: 'Code by email' },
      ]}
    />
  );
}

describe('RadioGroup', () => {
  it('every radio has aria-checked, Tab reaches only the selected one, the arrows switch', async () => {
    const user = userEvent.setup();
    render(<Radios />);
    const [a, b] = screen.getAllByRole('radio');
    expect(a).toHaveAttribute('aria-checked', 'true');
    expect(b).toHaveAttribute('aria-checked', 'false');
    expect(a).toHaveAttribute('tabindex', '0');
    expect(b).toHaveAttribute('tabindex', '-1');
    a?.focus();
    await user.keyboard('{ArrowRight}');
    expect(b).toHaveFocus();
    expect(b).toHaveAttribute('aria-checked', 'true');
    expect(a).toHaveAttribute('aria-checked', 'false');
    await user.keyboard('{ArrowRight}');
    expect(a).toHaveFocus();
    await user.keyboard('{ArrowUp}');
    expect(b).toHaveFocus();
  });
});

describe('RiskDialog', () => {
  afterEach(() => vi.restoreAllMocks());

  it('shows the code from the daemon, the button is disabled until the code is typed correctly, then sends the code', async () => {
    vi.spyOn(api, 'settingsConfirm').mockResolvedValue({ code: '482917', expires_in: 120 });
    const apply = vi.fn().mockResolvedValue(null);
    const user = userEvent.setup();
    render(<RiskDialog kind="bind_host" onCancel={() => {}} apply={apply} />);
    expect(await screen.findByTestId('risk-code')).toHaveTextContent('482 917');
    const confirm = screen.getByRole('button', { name: 'Turn off anyway' });
    expect(confirm).toBeDisabled();
    await user.type(screen.getByLabelText('Enter the code'), '482 916');
    expect(confirm).toBeDisabled();
    await user.clear(screen.getByLabelText('Enter the code'));
    await user.type(screen.getByLabelText('Enter the code'), '482 917');
    expect(confirm).toBeEnabled();
    await user.click(confirm);
    await waitFor(() => expect(apply).toHaveBeenCalledWith('482917'));
  });

  it('the daemon refused the code (an agent opened the window): the daemon text, confirming is impossible', async () => {
    vi.spyOn(api, 'settingsConfirm').mockRejectedValue(new ApiError(403, 'session_opened_by_agent', 'This window was opened by an agent, not by you'));
    render(<RiskDialog kind="ask_on_first_use" onCancel={() => {}} apply={vi.fn()} />);
    expect(await screen.findByText('This window was opened by an agent, not by you')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Turn off anyway' })).toBeDisabled();
  });

  it('a wrong or expired code: a new one is requested and the user is told so', async () => {
    const spy = vi.spyOn(api, 'settingsConfirm').mockResolvedValueOnce({ code: '111111', expires_in: 120 }).mockResolvedValueOnce({ code: '222222', expires_in: 120 });
    const apply = vi.fn().mockResolvedValue(new ApiError(403, 'invalid_confirm_code', 'The confirmation code is wrong or has expired. Ask for a new one'));
    const user = userEvent.setup();
    render(<RiskDialog kind="bind_host" onCancel={() => {}} apply={apply} />);
    await screen.findByText('111 111');
    await user.type(screen.getByLabelText('Enter the code'), '111111');
    await user.click(screen.getByRole('button', { name: 'Turn off anyway' }));
    expect(await screen.findByText('222 222')).toBeInTheDocument();
    expect(screen.getByText(/The previous code expired or was entered wrongly/)).toBeInTheDocument();
    expect(spy).toHaveBeenCalledTimes(2);
  });

  it('the code is read in blocks', () => {
    expect(spacedCode('482917')).toBe('482 917');
    expect(spacedCode('12')).toBe('12');
  });
});

describe('log: filters, presets, CSV', () => {
  const ev = (over: Record<string, unknown>) => ({ t: '2026-12-12T10:00:00Z', tool: 'http_request', client: 'claude-code', ...over });
  const rows: Row[] = [
    ev({ host: 'tracker.example.test', path: '/a', placeholders: ['Tracker:password'], decision: 'uri_match', status: 'ok', http_status: 200 }),
    ev({ client: 'codex', host: 'evil.example', decision: 'deny', status: 'denied' }),
    ev({ status: 'error', error: 'secret locked', ref: 'Git:token' }),
  ].map((e) => ({ e: e as never, v: describeEvent(e as never) }));
  const f = { agent: '__all__', toDay: '', outcome: '__all__', query: '' };

  it('by agent, outcome and search words', () => {
    expect(filterRows(rows, f)).toHaveLength(3);
    expect(filterRows(rows, { ...f, agent: 'Codex' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, outcome: 'denied' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, outcome: 'locked' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, query: 'TRACKER 200' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, query: 'no such thing' })).toHaveLength(0);
  });
  it('presets by local days', () => {
    const now = new Date(2026, 11, 13, 15, 0);
    expect(presetRange('today', now)).toEqual(['2026-12-13', '2026-12-13']);
    expect(presetRange('yesterday', now)).toEqual(['2026-12-12', '2026-12-12']);
    expect(presetRange('week', now)).toEqual(['2026-12-07', '2026-12-13']);
    expect(presetRange('month', now)).toEqual(['2026-11-14', '2026-12-13']);
  });
  it('CSV: the header, the quotes escaped, the BOM, the site status', () => {
    const csv = toCsv(rows);
    expect(csv.charCodeAt(0)).toBe(0xfeff);
    const head = ['time', 'agent', 'item', 'address', 'action', 'result', 'http', 'details'].map((k) => `"${tText(`journal.csv.${k}`)}"`).join(',');
    expect(head).not.toContain('journal.csv');
    expect(csv).toContain(head);
    expect(csv).toContain('"200"');
    expect(csv.split('\r\n').filter(Boolean)).toHaveLength(4);
  });
});

describe('small helpers', () => {
  it('"vault is locked" refusals: fresh ones, no repeats', () => {
    const now = Date.parse('2026-12-12T10:10:00Z');
    const e = (t: string, ref: string, client = 'claude-code') => ({ t, tool: 'http_request', client, status: 'error', error: 'secret locked', ref });
    const out = lockedRefusals([e('2026-12-12T10:09:00Z', 'Tracker PAT:password'), e('2026-12-12T10:08:00Z', 'Tracker PAT:password'), e('2026-12-12T09:50:00Z', 'Old:password'), e('2026-12-12T10:07:00Z', 'Git token:token', 'codex')], now);
    expect(out.map((r) => `${r.agent}/${r.item}`)).toEqual(['Claude Code/Tracker PAT', 'Codex/Git token']);
  });
  it('details for support without secrets, the button only when the user cannot help themselves', () => {
    const e = new ApiError(500, 'internal', 'Internal broker error. Repeat the action', null, null, 'POST /unlock');
    expect(needsSupport(e)).toBe(true);
    expect(needsSupport(new ApiError(0, 'network', 'x'))).toBe(true);
    expect(needsSupport(new ApiError(400, 'invalid_field', 'x'))).toBe(false);
    const text = supportDetails(e, '0.1.0');
    expect(text).toContain('Vaultwarden MCP Broker 0.1.0');
    expect(text).toContain('Code: internal');
    expect(text).toContain('Request: POST /unlock');
    expect(text).toContain('Message: Internal broker error. Repeat the action');
  });
  it('the plural of "request"', async () => {
    expect([1, 2, 5, 11, 21].map(requestsWord)).toEqual(['1 request', '2 requests', '5 requests', '11 requests', '21 requests']);
    await chooseLocale('ru');
    try {
      expect([1, 2, 5, 11, 21, 22].map(requestsWord)).toEqual(['1 запрос', '2 запроса', '5 запросов', '11 запросов', '21 запрос', '22 запроса']);
    } finally {
      await chooseLocale(null);
    }
  });
  it('signal preferences: the sound is on by default, notifications are off, the values are saved', () => {
    localStorage.removeItem('sb-signals');
    expect(loadPrefs()).toEqual({ notification: false, sound: true });
    savePrefs({ notification: true, sound: false });
    expect(loadPrefs()).toEqual({ notification: true, sound: false });
    localStorage.removeItem('sb-signals');
  });
});
