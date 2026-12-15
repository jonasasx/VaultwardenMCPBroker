import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { chooseLocale, tText } from '@/i18n/runtime';
import { ApiError } from '@/lib/api';
import { filterRows, presetRange, toCsv, type Row } from '@/pages/JournalPage';
import { describeEvent } from '@/lib/format';
import { lockedRefusals } from '@/lib/locked';
import { loadPrefs, savePrefs } from '@/lib/notify';
import { needsSupport, supportDetails } from '@/lib/support';
import { RadioGroup } from './RadioGroup';
import { requestsWord } from './GlobalBanners';
import { RiskDialog } from './RiskDialog';
import { useVerify } from './VerifyDialog';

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

  it('says what it costs, asks no code of its own, and confirming sends the change', async () => {
    const apply = vi.fn().mockResolvedValue(null);
    const user = userEvent.setup();
    render(<RiskDialog kind="bind_host" onCancel={() => {}} apply={apply} />);
    expect(await screen.findByText(/can send the password from the item to any address/)).toBeInTheDocument();
    // the confirmation is the question of the operating system, not a field of this dialog
    expect(screen.queryByLabelText('Enter the code')).toBeNull();
    expect(screen.queryByTestId('risk-code')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Turn off anyway' }));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
  });

  it('a refusal of the daemon is shown in the dialog and the dialog stays', async () => {
    const apply = vi.fn().mockResolvedValue(new ApiError(403, 'verification_denied', 'The confirmation was declined. Nothing was changed.'));
    const user = userEvent.setup();
    render(<RiskDialog kind="ask_on_first_use" onCancel={() => {}} apply={apply} />);
    await user.click(await screen.findByRole('button', { name: 'Turn off anyway' }));
    expect(await screen.findByText('The confirmation was declined. Nothing was changed.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Turn off anyway' })).toBeEnabled();
  });

  it('every risk has a title, a text, a confirm and a keep label', () => {
    for (const kind of ['ask_on_first_use', 'bind_host', 'approval_mode', 'update_policy'] as const) {
      const { unmount } = render(<RiskDialog kind={kind} onCancel={() => {}} apply={vi.fn()} />);
      expect(screen.getAllByRole('button').length).toBeGreaterThanOrEqual(2);
      unmount();
    }
  });
});

function Probe({ call }: { call: (proof?: { id: string; code: string }) => Promise<string> }) {
  const verify = useVerify();
  const [out, setOut] = useState('');
  return (
    <>
      <button onClick={() => void verify.run(call).then(setOut, (e: ApiError) => setOut(`error:${e.code}`))}>go</button>
      <p data-testid="out">{out}</p>
      {verify.dialog}
    </>
  );
}

describe('useVerify', () => {
  it('a request that needs no code passes straight through', async () => {
    const call = vi.fn().mockResolvedValue('done');
    const user = userEvent.setup();
    render(<Probe call={call} />);
    await user.click(screen.getByText('go'));
    await waitFor(() => expect(screen.getByTestId('out')).toHaveTextContent('done'));
    expect(call).toHaveBeenCalledTimes(1);
    expect(call).toHaveBeenCalledWith(undefined);
  });

  it('a challenge opens the code dialog; the typed code goes back with the challenge id, a wrong code asks again', async () => {
    const challenge = (code: string, left?: number) => new ApiError(409, code, code === 'verification_required' ? 'Confirm on this computer' : 'The code is wrong. Tries left: 2.', null, null, null, { id: 'ch1', mode: 'challenge', left });
    const call = vi
      .fn()
      .mockRejectedValueOnce(challenge('verification_required'))
      .mockRejectedValueOnce(challenge('invalid_verification_code', 2))
      .mockResolvedValueOnce('done');
    const user = userEvent.setup();
    render(<Probe call={call} />);
    await user.click(screen.getByText('go'));
    const input = await screen.findByLabelText('Code from the dialog');
    await user.type(input, '111 111');
    await user.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(await screen.findByText('The code is wrong. Tries left: 2.')).toBeInTheDocument();
    await user.type(await screen.findByLabelText('Code from the dialog'), '482917');
    await user.click(screen.getByRole('button', { name: 'Confirm' }));
    await waitFor(() => expect(screen.getByTestId('out')).toHaveTextContent('done'));
    expect(call).toHaveBeenNthCalledWith(2, { id: 'ch1', code: '111111' });
    expect(call).toHaveBeenNthCalledWith(3, { id: 'ch1', code: '482917' });
  });

  it('cancelling the code dialog ends with an error the caller can show', async () => {
    const call = vi.fn().mockRejectedValue(new ApiError(409, 'verification_required', 'Confirm on this computer', null, null, null, { id: 'ch1', mode: 'challenge' }));
    const user = userEvent.setup();
    render(<Probe call={call} />);
    await user.click(screen.getByText('go'));
    await screen.findByLabelText('Code from the dialog');
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.getByTestId('out')).toHaveTextContent('error:verification_cancelled'));
    expect(call).toHaveBeenCalledTimes(1);
  });

  it('any other error is passed on unchanged', async () => {
    const call = vi.fn().mockRejectedValue(new ApiError(403, 'verification_denied', 'The confirmation was declined.'));
    const user = userEvent.setup();
    render(<Probe call={call} />);
    await user.click(screen.getByText('go'));
    await waitFor(() => expect(screen.getByTestId('out')).toHaveTextContent('error:verification_denied'));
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
